//! Serves the window over the pipe: the latest snapshot whenever the engine has a new one, the
//! live input in between, the preferences when they change, and the window's requests in the
//! other direction. One window at a time; while it is connected the engine follows live input.

use crate::Control;
use crossbeam_channel::{Receiver, Sender, bounded};
use open_controller_core::Command;
use open_controller_core::ipc::{PROTO, Pipe, ToTray, ToWindow};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SNAPSHOT: u8 = 1;
const PREFS: u8 = 2;
const OUTBOX: u8 = 4;
const BYE: u8 = 8;

/// What changed since the window was last told, and a wake-up for the sender.
pub struct Notify {
    pending: AtomicU8,
    /// Answers to the window's questions, sent by the same thread as everything else so no two
    /// messages interleave on the pipe.
    outbox: Mutex<Vec<ToWindow>>,
    tx: Sender<()>,
    rx: Receiver<()>,
    /// Whether a window is connected, and whether this process is on its way out.
    window: AtomicBool,
    quitting: AtomicBool,
    /// Signalled once the goodbye went out.
    said_bye: (Sender<()>, Receiver<()>),
}

impl Default for Notify {
    fn default() -> Self {
        let (tx, rx) = bounded(1);
        Notify {
            pending: AtomicU8::new(0),
            outbox: Mutex::new(Vec::new()),
            tx,
            rx,
            window: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            said_bye: bounded(1),
        }
    }
}

impl Notify {
    fn mark(&self, what: u8) {
        self.pending.fetch_or(what, Ordering::AcqRel);
        let _ = self.tx.try_send(());
    }

    pub fn snapshot(&self) {
        self.mark(SNAPSHOT);
    }

    pub fn prefs(&self) {
        self.mark(PREFS);
    }

    /// Sends the window the answer to one of its questions.
    pub fn answer(&self, m: ToWindow) {
        if let Ok(mut o) = self.outbox.lock() {
            o.push(m);
        }
        self.mark(OUTBOX);
    }

    /// Tells the window this process is quitting on purpose, so it closes rather than start it
    /// again, and waits a moment for that to go out.
    pub fn bye(&self) {
        self.quitting.store(true, Ordering::Release);
        if self.window.load(Ordering::Acquire) {
            while self.said_bye.1.try_recv().is_ok() {}
            self.mark(BYE);
            let _ = self.said_bye.1.recv_timeout(Duration::from_millis(500));
        }
    }
}

pub fn start(control: Arc<Control>, notify: Arc<Notify>) {
    std::thread::Builder::new()
        .name("window-server".into())
        .spawn(move || {
            // A previous instance's pipe can take a moment to close. One that never does (another
            // user's program holding the name) is logged now and then, not every second.
            let mut tries = 0u32;
            let pipe = loop {
                match Pipe::create() {
                    Ok(p) => break p,
                    Err(e) => {
                        if tries.is_power_of_two() || tries == 0 {
                            open_controller_core::oc_log!("no pipe for the window yet: {e}");
                        }
                        tries += 1;
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            };
            loop {
                if pipe.accept().is_err() {
                    // A client that came and went before the accept leaves the pipe closing;
                    // it takes new ones again only once disconnected.
                    pipe.disconnect();
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                control.engine.send(Command::Watch(true));
                serve(&pipe, &control, &notify);
                pipe.disconnect();
                control.engine.send(Command::Watch(false));
            }
        })
        .expect("could not start the window server");
}

fn serve(pipe: &Pipe, control: &Control, notify: &Notify) {
    // First, before anything else goes out on the pipe, so the window knows what it talks to.
    let hello = ToWindow::Hello { proto: PROTO, version: env!("CARGO_PKG_VERSION").into() };
    if pipe.send(&hello).is_err() {
        return;
    }
    let gone = AtomicBool::new(false);
    notify.window.store(true, Ordering::Release);
    let bye = if notify.quitting.load(Ordering::Acquire) { BYE } else { 0 };
    notify.mark(SNAPSHOT | PREFS | bye);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut reader = pipe.reader();
            while let Ok(req) = reader.recv::<ToTray>() {
                if req == ToTray::Quit {
                    notify.bye();
                }
                control.apply(req);
            }
            gone.store(true, Ordering::Release);
            notify.mark(0);
        });
        // What the window was sent last, kept so it is not sent again, nor freed and its
        // address taken by a newer one.
        let mut shown = None;
        let mut shown_live = None;
        while !gone.load(Ordering::Acquire) {
            let _ = notify.rx.recv_timeout(Duration::from_secs(1));
            let what = notify.pending.swap(0, Ordering::AcqRel);
            let mut sent = Ok(());
            if what & PREFS != 0 {
                sent = pipe.send(&ToWindow::Prefs {
                    prefs: control.prefs(),
                    autostart: crate::autostart::enabled(),
                    unlisted: control.unlisted(),
                    light_themes: control.light_themes(),
                });
            }
            if sent.is_ok() && what & SNAPSHOT != 0 {
                let (snapshot, live) = control.engine.published();
                // A new snapshot is a new `Arc`: the same one again only has new live input.
                if !shown.as_ref().is_some_and(|s| Arc::ptr_eq(s, &snapshot)) {
                    sent = pipe.send(&ToWindow::Snapshot(snapshot.clone()));
                    shown = Some(snapshot);
                    shown_live = None;
                }
                if let Some(l) = live.filter(|l| !shown_live.as_ref().is_some_and(|s| Arc::ptr_eq(s, l)))
                    && sent.is_ok()
                {
                    sent = pipe.send(&ToWindow::Live(l.clone()));
                    shown_live = Some(l);
                }
            }
            if sent.is_ok() && what & OUTBOX != 0 {
                let out = notify.outbox.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default();
                for m in out {
                    sent = sent.and_then(|_| pipe.send(&m));
                }
            }
            if sent.is_ok() && what & BYE != 0 {
                sent = pipe.send(&ToWindow::Bye);
                let _ = notify.said_bye.0.try_send(());
            }
            if sent.is_err() {
                // Ends the reader's pending read too.
                pipe.disconnect();
                break;
            }
        }
    });
    notify.window.store(false, Ordering::Release);
}
