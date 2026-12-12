//! Linux and macOS: the main thread waits for the other threads' messages and for the system
//! asking it to stop (SIGTERM at shutdown, SIGINT, SIGHUP at sign-out). On Linux it keeps the
//! tray icon up to date; macOS has none, and there it turns its run loop while it waits, which
//! the workspace needs to see the application in front change.

use crate::{Args, Control, Msg, foreground, open_window};
use crossbeam_channel::{Receiver, Sender, unbounded};
use open_controller_core::i18n::{self, Lang};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

#[cfg(target_os = "linux")]
use crate::tray::Tray;

/// Where there is no tray, what it would show goes nowhere.
#[cfg(not(target_os = "linux"))]
struct Tray;

#[cfg(not(target_os = "linux"))]
impl Tray {
    fn install(_: open_controller_core::ipc::Prefs, _: Arc<Control>) -> Option<Tray> {
        None
    }
    fn sync(&mut self, _: open_controller_core::ipc::Prefs) {}
    fn set_pads(&mut self, _: &open_controller_core::Snapshot) {}
}

/// Whether the main thread has a tray to show the controllers and the preferences in.
const TRAY: bool = cfg!(target_os = "linux");

/// The bit of a message that stands for every one like it not yet taken by the main thread.
fn pending_bit(m: Msg) -> u8 {
    1 << (m as u8)
}

#[derive(Clone)]
pub struct Waker {
    tx: Sender<Msg>,
    pending: Arc<AtomicU8>,
}

impl Waker {
    /// Opening the window and quitting always reach the main thread. The snapshot and the
    /// preferences only reach it where there is a tray to update, and as one message however many
    /// come before it is taken, since they come dozens of times a second while the window is open.
    pub fn post(&self, m: Msg) {
        match m {
            Msg::Open | Msg::Quit => {
                let _ = self.tx.send(m);
                #[cfg(target_os = "macos")]
                open_controller_core::macos::run_loop::stop();
            }
            Msg::Snapshot | Msg::Prefs if TRAY => {
                let bit = pending_bit(m);
                if self.pending.fetch_or(bit, Ordering::AcqRel) & bit == 0 {
                    let _ = self.tx.send(m);
                }
            }
            Msg::Snapshot | Msg::Prefs => {}
        }
    }
}

pub struct MainLoop {
    rx: Receiver<Msg>,
    pending: Arc<AtomicU8>,
}

impl MainLoop {
    /// The next message. One that stands for others like it is taken before it is handled, so
    /// one posted meanwhile comes again and nothing newer is missed.
    fn next(&self) -> Option<Msg> {
        let m = self.wait()?;
        self.pending.fetch_and(!pending_bit(m), Ordering::AcqRel);
        Some(m)
    }

    #[cfg(not(target_os = "macos"))]
    fn wait(&self) -> Option<Msg> {
        self.rx.recv().ok()
    }

    /// The run loop turns in short spells, and messages are looked for between them, since a
    /// stop that comes between two spells is lost.
    #[cfg(target_os = "macos")]
    fn wait(&self) -> Option<Msg> {
        use crossbeam_channel::TryRecvError;
        loop {
            match self.rx.try_recv() {
                Ok(m) => return Some(m),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => open_controller_core::macos::run_loop::run_for(std::time::Duration::from_millis(500)),
            }
        }
    }
}

/// A run that was killed leaves its grabs behind as they end with the process, but on Linux not
/// the `hidraw` nodes it closed: starting the hiding opens those again.
pub fn restore(_data_dir: &std::path::Path) -> i32 {
    #[cfg(target_os = "linux")]
    if let Err(e) = open_controller_core::linux::grab::Cloak::start(std::path::Path::new("")) {
        open_controller_core::oc_log!("could not show the hidden controllers again: {e}");
        return 1;
    }
    0
}

/// Tells the user the window did not open, with a desktop notification where `notify-send`
/// exists, since a program started from the applications menu has nowhere to print.
pub fn window_failed(lang: Lang) {
    let _ = open_controller_core::proc::hidden("notify-send")
        .args([
            "--app-name=OpenController",
            &format!("--icon={}", open_controller_core::APP_ID),
            "OpenController",
            i18n::text(lang).window_failed,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Blocks the stop signals in every thread to come, and turns them into a quit message on a
/// thread that waits for them. Called before any other thread starts.
pub fn prepare() -> (Waker, MainLoop) {
    let (tx, rx) = unbounded();
    let pending = Arc::new(AtomicU8::new(0));
    let waker = Waker { tx, pending: pending.clone() };
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut set, s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        let quit = waker.clone();
        std::thread::Builder::new()
            .name("open-controller-signals".into())
            .spawn(move || {
                let mut sig = 0;
                libc::sigwait(&set, &mut sig);
                quit.post(Msg::Quit);
            })
            .expect("could not start the signal thread");
    }
    (waker, MainLoop { rx, pending })
}

pub fn run(control: &Arc<Control>, main_loop: MainLoop, args: &Args) {
    let mut tray = Tray::install(control.prefs(), control.clone());
    foreground::watch();
    // The controllers the engine found before the icon was there.
    control.post(Msg::Snapshot);
    if !args.minimized {
        open_window();
    }
    while let Some(m) = main_loop.next() {
        match m {
            Msg::Open => open_window(),
            Msg::Quit => return,
            Msg::Snapshot | Msg::Prefs => {
                let Some(t) = tray.as_mut() else { continue };
                if m == Msg::Prefs {
                    t.sync(control.prefs());
                }
                t.set_pads(&control.engine.published().0);
            }
        }
    }
}
