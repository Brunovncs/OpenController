#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Printing reaches no one in a release build on Windows: `oc_log!` writes to the log instead.
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

//! The resident process: the engine, and on Windows and Linux the tray icon, a few megabytes.
//! The window is a separate program (`open-controller-ui`), started on demand and connected over
//! a pipe, so the GPU-backed interface takes no memory while you play. The window is opened from
//! the tray icon, and on Linux from the applications menu too, where the desktop shows no tray;
//! on macOS this process has no icon of its own and the window is opened from the Dock.

mod autostart;
mod foreground;
mod server;
mod settings;
#[cfg(any(windows, target_os = "linux"))]
mod tray;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod windows;

use crossbeam_channel::{Receiver, Sender, bounded};
use open_controller_core::i18n::Lang;
use open_controller_core::instance::{self, Instance};
use open_controller_core::ipc::{Prefs, ToTray, ToWindow};
use open_controller_core::oc_log;
use open_controller_core::profile::{Edit, Profiles};
use open_controller_core::report::Diagnosis;
use open_controller_core::unlisted::Unlisted;
use open_controller_core::{APP_ID, Command, Config, Engine, Live, PadKey, Snapshot, learn};
use server::Notify;
use settings::Settings;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};
#[cfg(unix)]
use unix as sys;
#[cfg(windows)]
use windows as sys;

/// Messages to the main thread, which owns the tray icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Snapshot = 1,
    Prefs = 2,
    Open = 3,
    Quit = 4,
}

impl TryFrom<u32> for Msg {
    type Error = u32;

    fn try_from(n: u32) -> Result<Msg, u32> {
        [Msg::Snapshot, Msg::Prefs, Msg::Open, Msg::Quit].into_iter().find(|&m| m as u32 == n).ok_or(n)
    }
}

/// How long the settings wait for the next change before they are written, so a value typed or
/// dragged is written once rather than at every step.
const SAVE_AFTER: Duration = Duration::from_millis(400);
/// The longest a change waits to be written while changes keep coming.
const SAVE_WITHIN: Duration = Duration::from_secs(2);
/// After this many crashes within `CRASHES_WITHIN`, a crash leaves OpenController down rather
/// than start it again, which would only crash once more, and the window says so.
const MAX_CRASHES: usize = 3;
const CRASHES_WITHIN: Duration = Duration::from_secs(10 * 60);

/// The engine, while it runs. On Windows it runs only while this session is the one at the
/// console: ViGEmBus and HidHide serve the whole machine, so with two users signed in an engine
/// in each session would plug every controller in twice, and each would undo the other's hiding.
pub struct Input {
    engine: RwLock<Option<Engine>>,
    /// Held while the engine starts or stops, so the last stop waits for one under way; true
    /// once the engine has stopped for good.
    turning: Mutex<bool>,
    on_change: Arc<dyn Fn() + Send + Sync>,
    /// What the window and the foreground watcher last said, for an engine started again.
    watching: AtomicBool,
    focused: AtomicBool,
    foreground: Mutex<Option<String>>,
    /// The programs of profiles with native mode open, as last told.
    running: Mutex<Vec<String>>,
}

impl Input {
    fn new(on_change: impl Fn() + Send + Sync + 'static) -> Input {
        Input {
            engine: RwLock::new(None),
            turning: Mutex::new(false),
            on_change: Arc::new(on_change),
            watching: AtomicBool::new(false),
            focused: AtomicBool::new(true),
            foreground: Mutex::new(None),
            running: Mutex::new(Vec::new()),
        }
    }

    pub fn send(&self, c: Command) {
        // Noted before the engine is reached, so an engine starting meanwhile gets it either way.
        match &c {
            Command::Watch(on) => {
                self.watching.store(*on, Ordering::Release);
                self.focused.store(true, Ordering::Release);
            }
            Command::Focused(on) => self.focused.store(*on, Ordering::Release),
            Command::Foreground(p) => *self.foreground.lock().unwrap_or_else(PoisonError::into_inner) = Some(p.clone()),
            Command::Running(p) => p.clone_into(&mut self.running.lock().unwrap_or_else(PoisonError::into_inner)),
            _ => {}
        }
        if let Some(e) = self.engine.read().unwrap_or_else(PoisonError::into_inner).as_ref() {
            e.send(c);
        }
    }

    /// The program in front, as last told; empty until then.
    pub fn foreground(&self) -> String {
        self.foreground.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
    }

    pub fn published(&self) -> (Arc<Snapshot>, Option<Arc<Live>>) {
        self.engine.read().unwrap_or_else(PoisonError::into_inner).as_ref().map(Engine::published).unwrap_or_default()
    }

    pub fn diagnose(&self, key: PadKey) -> Option<Diagnosis> {
        self.engine.read().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|e| e.diagnose(key))
    }

    /// Starts the engine, unless it runs already or has stopped for good.
    fn start(&self, config: impl FnOnce() -> Config) {
        let ended = self.turning.lock().unwrap_or_else(PoisonError::into_inner);
        let mut slot = self.engine.write().unwrap_or_else(PoisonError::into_inner);
        if *ended || slot.is_some() {
            return;
        }
        let on_change = self.on_change.clone();
        let engine = Engine::start(config(), move || on_change());
        if self.watching.load(Ordering::Acquire) {
            engine.send(Command::Watch(true));
            engine.send(Command::Focused(self.focused.load(Ordering::Acquire)));
        }
        if let Some(p) = self.foreground.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            engine.send(Command::Foreground(p));
        }
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if !running.is_empty() {
            engine.send(Command::Running(running));
        }
        *slot = Some(engine);
    }

    /// Unplugs the virtual controllers, shows the hidden ones again and waits for the engine's
    /// thread. `for_good` keeps it from starting again.
    fn halt(&self, for_good: bool) {
        let mut ended = self.turning.lock().unwrap_or_else(PoisonError::into_inner);
        *ended |= for_good;
        let engine = self.engine.write().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(e) = engine {
            e.stop();
            (self.on_change)();
        }
    }

    /// Until `start`: this session has left the console.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn pause(&self) {
        self.halt(false);
    }

    pub fn stop(&self) {
        self.halt(true);
    }
}

/// What every thread shares: the engine and the preferences.
pub struct Control {
    pub engine: Input,
    settings: Mutex<Settings>,
    /// Whether the settings changed since they were last written.
    dirty: AtomicBool,
    /// Held while the settings are written, so two writes never cross.
    writing: Mutex<()>,
    save_soon: Sender<()>,
    data_dir: PathBuf,
    notify: Arc<Notify>,
    waker: sys::Waker,
}

impl Control {
    pub fn post(&self, m: Msg) {
        self.waker.post(m);
    }

    /// Starts the engine with the current settings, if it is not running.
    pub fn resume(&self) {
        self.engine.start(|| {
            let s = self.settings.lock().unwrap_or_else(PoisonError::into_inner);
            config(&self.data_dir, &s)
        });
    }

    pub fn prefs(&self) -> Prefs {
        self.settings.lock().map(|s| s.prefs).unwrap_or_default()
    }

    /// The themes kept for the stick lights.
    pub fn light_themes(&self) -> open_controller_core::rings::Themes {
        self.settings.lock().map(|s| s.light_themes.clone()).unwrap_or_default()
    }

    /// The controllers taken off the window's list.
    pub fn unlisted(&self) -> Unlisted {
        self.settings.lock().map(|s| s.unlisted.clone()).unwrap_or_default()
    }

    pub fn lang(&self) -> Lang {
        self.prefs().language
    }

    /// Changes the settings, which are written a moment later. `None`, and nothing changed, when
    /// a thread panicked while it held them.
    fn update<R>(&self, change: impl FnOnce(&mut Settings) -> R) -> Option<R> {
        let mut s = self.settings.lock().ok()?;
        let out = change(&mut s);
        drop(s);
        self.dirty.store(true, Ordering::Release);
        let _ = self.save_soon.try_send(());
        Some(out)
    }

    /// Writes the settings now if they changed: before the process ends or the engine stops,
    /// and a moment after a change.
    pub fn flush(&self) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return;
        }
        let Ok(s) = self.settings.lock().map(|s| s.clone()) else { return };
        s.save(&self.data_dir);
    }

    /// The same from the panic hook, without waiting for a lock the thread that panicked may hold.
    fn flush_on_crash(&self) {
        let Ok(_writing) = self.writing.try_lock() else { return };
        if !self.dirty.load(Ordering::Acquire) {
            return;
        }
        if let Ok(s) = self.settings.try_lock().map(|s| s.clone()) {
            s.save(&self.data_dir);
        }
    }

    /// Switches the controllers kept under `store` to their next profile, or the one before,
    /// from the one in use now, as a button assigned to it asks. The profile switched to stays in
    /// use while the program in front does, even when another profile names that program.
    pub fn step_profile(&self, store: &str, forward: bool) {
        let program = self.engine.foreground();
        let Some(Some(profiles)) = self.update(|s| {
            let p = s.controllers.get_mut(store)?;
            let (n, at) = (p.list.len(), p.in_use(&program));
            p.apply(Edit::Select(if forward { (at + 1) % n } else { (at + n - 1) % n }));
            p.picked_for = Some(program.into());
            Some(p.clone())
        }) else {
            return;
        };
        self.engine.send(Command::SetProfiles(store.to_string(), profiles));
    }

    /// The programs that keep a controller native while they are open: those of every profile
    /// with native mode.
    pub fn native_programs(&self) -> Vec<String> {
        let Ok(s) = self.settings.lock() else { return Vec::new() };
        let mut all: Vec<String> = s.controllers.values().flat_map(|p| p.native_programs()).cloned().collect();
        all.sort();
        all.dedup();
        all
    }

    /// The program in front changed. A profile picked with a button for the one before lets go,
    /// so a profile that names a program takes over again when it comes back to the front.
    pub fn foreground(&self, program: String) {
        self.engine.send(Command::Foreground(program.clone()));
        let released: Vec<(String, Profiles)> = self
            .settings
            .lock()
            .map(|mut s| {
                s.controllers
                    .iter_mut()
                    .filter(|(_, p)| p.picked_for.as_deref().is_some_and(|f| f != program))
                    .map(|(k, p)| {
                        p.picked_for = None;
                        (k.clone(), p.clone())
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (store, p) in released {
            self.engine.send(Command::SetProfiles(store, p));
        }
    }

    /// Changes the mappings made in the window and hands them to the engine.
    fn edit_mappings(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) {
        if let Some(m) = self.update(|s| {
            change(&mut s.mappings);
            s.mappings.clone()
        }) {
            self.engine.send(Command::SetMappings(m));
        }
    }

    pub fn apply(&self, req: ToTray) {
        match req {
            ToTray::SetPref(pref) => {
                if self.update(|s| pref.apply(&mut s.prefs)).is_some()
                    && let Some(c) = pref.command()
                {
                    self.engine.send(c);
                }
            }
            ToTray::SetAutostart(on) => {
                autostart::set(on);
            }
            ToTray::LightTheme { look, keep } => {
                self.update(|s| s.light_themes.set(&look, keep));
                return self.notify.prefs();
            }
            ToTray::Unlist { key, off } => {
                self.update(|s| s.unlisted.set(key, off));
                return self.notify.prefs();
            }
            ToTray::Focused(on) => return self.engine.send(Command::Focused(on)),
            ToTray::Identify(key) => return self.engine.send(Command::Identify(key)),
            ToTray::StickLights(key, set, lights) => return self.engine.send(Command::StickLights(key, set, lights)),
            ToTray::OwnProfile(key, set) => return self.engine.send(Command::OwnProfile(key, set)),
            ToTray::TryRumble(key) => return self.engine.send(Command::TryRumble(key)),
            ToTray::FlydigiAndroidMode(key) => return self.engine.send(Command::FlydigiAndroidMode(key)),
            ToTray::TriggerPreview(key, effects) => return self.engine.send(Command::TriggerPreview(key, effects)),
            ToTray::PowerOff(key) => return self.engine.send(Command::PowerOff(key)),
            ToTray::RawInput(key) => return self.engine.send(Command::RawInput(key)),
            ToTray::SwapPlayers(a, b) => return self.engine.send(Command::SwapPlayers(a, b)),
            ToTray::Edit { store, edit } => {
                let Some(profiles) = self.update(|s| s.edit(&store, edit)) else {
                    return;
                };
                return self.engine.send(Command::SetProfiles(store, profiles));
            }
            ToTray::Map { guid, name, fields } => {
                let Some(line) = learn::line(&guid, &name, &fields) else { return };
                return self.edit_mappings(|m| {
                    m.insert(guid, line);
                });
            }
            ToTray::Unmap(guid) => {
                return self.edit_mappings(|m| {
                    m.remove(&guid);
                });
            }
            ToTray::SetAside(guid) => return self.engine.send(Command::SetAside(guid)),
            ToTray::PutBack(guid) => return self.engine.send(Command::PutBack(guid)),
            ToTray::Quit => return self.post(Msg::Quit),
            ToTray::Diagnose(key) => {
                let d = self.engine.diagnose(key).map(Box::new);
                return self.notify.answer(ToWindow::Diagnosis(key, d));
            }
        }
        self.notify.prefs();
        self.post(Msg::Prefs);
    }
}

pub struct Args {
    pub minimized: bool,
    smoke: bool,
    restore: bool,
    after_crash: bool,
    quit: bool,
    udev_rule: bool,
    packaged_rule: bool,
    data_dir: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        minimized: false,
        smoke: false,
        restore: false,
        after_crash: false,
        quit: false,
        udev_rule: false,
        packaged_rule: false,
        data_dir: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--minimized" => args.minimized = true,
            "--smoke" => args.smoke = true,
            "--restore" => args.restore = true,
            "--after-crash" => args.after_crash = true,
            "--quit" => args.quit = true,
            "--udev-rule" => args.udev_rule = true,
            "--udev-rule-packaged" => args.packaged_rule = true,
            "--data-dir" => args.data_dir = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    args
}

/// Starts the window, which sits next to this executable, and waits for it on a thread of its
/// own, so a window that fails right away (a library missing on Linux) is reported, not left
/// as a zombie.
pub fn open_window() {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) else { return };
    let exe = dir.join(format!("open-controller-ui{}", std::env::consts::EXE_SUFFIX));
    let mut child = match open_controller_core::proc::hidden(exe).spawn() {
        Ok(c) => c,
        Err(e) => return oc_log!("could not start the window: {e}"),
    };
    let started = Instant::now();
    let _ = std::thread::Builder::new().name("window".into()).spawn(move || {
        let Ok(status) = child.wait() else { return };
        if !status.success() && started.elapsed() < Duration::from_secs(10) {
            oc_log!("the window closed right after starting ({status})");
            sys::window_failed(CONTROL.get().map(|c| c.lang()).unwrap_or_default());
        }
    });
}

/// Removes what this instance keeps in the user's runtime directory: the window's socket and
/// the signals' sockets and lock.
fn leave() {
    open_controller_core::ipc::remove_socket();
    instance::remove_files(APP_ID, &["show", "quit"]);
}

/// Writes the settings once they stop changing for a moment, on a thread of its own, so neither
/// the window's requests nor the tray wait on the disk.
fn save_when_changed(control: Arc<Control>, changed: Receiver<()>) {
    let _ = std::thread::Builder::new().name("settings".into()).spawn(move || {
        while changed.recv().is_ok() {
            let first = Instant::now();
            while first.elapsed() < SAVE_WITHIN && changed.recv_timeout(SAVE_AFTER).is_ok() {}
            control.flush();
        }
    });
}

/// What the tray shows of the controllers, as a number that changes when it does: each one's
/// name, player and profiles, the one in use, and whether it can be turned off.
fn tray_view(s: &Snapshot) -> u64 {
    use open_controller_core::Role;
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in &s.pads {
        let player = match p.role {
            Role::Virtual { player } | Role::Waiting { player, .. } | Role::Native { player } => player,
            _ => None,
        };
        (&p.name, player, &p.store, p.in_use, p.can_power_off.then_some(p.key)).hash(&mut h);
        p.profiles.list.iter().for_each(|x| x.name.hash(&mut h));
    }
    s.pads.len().hash(&mut h);
    h.finish()
}

/// Reachable from the window procedure and the foreground watcher without borrowing anything.
pub static CONTROL: OnceLock<Arc<Control>> = OnceLock::new();

fn config(data_dir: &Path, settings: &Settings) -> Config {
    Config {
        data_dir: data_dir.to_path_buf(),
        hide: settings.prefs.hide_originals,
        profiles: settings.controllers.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        driver: settings.prefs.virtual_driver,
        split_joycons: settings.prefs.split_joycons,
        mappings: settings.mappings.clone(),
        turn_off_idle: open_controller_core::ipc::idle_time(settings.prefs.turn_off_idle),
    }
}

/// Logs a panic to `crash.log`. Release builds abort right after, so an `--after-crash` of its
/// own then shows again the controllers this process hid and starts OpenController again,
/// instead of leaving the user without controllers until they start it by hand.
fn on_panic(data_dir: &Path) {
    let dir = data_dir.to_path_buf();
    open_controller_core::log::on_panic(data_dir, move || {
        if let Some(c) = CONTROL.get() {
            c.flush_on_crash();
        }
        if cfg!(panic = "abort")
            && !under_systemd()
            && let Ok(exe) = std::env::current_exe()
        {
            let _ = open_controller_core::proc::hidden(exe).arg("--after-crash").arg("--data-dir").arg(&dir).spawn();
        }
    });
}

/// Started by the systemd user service, which starts it again itself after a crash (its
/// `Restart=on-failure`) and would end a process this one left behind.
fn under_systemd() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("INVOCATION_ID").is_some()
}

/// Whether OpenController may start again after crashing `crashes` times within `CRASHES_WITHIN`.
fn may_start_again(crashes: usize) -> bool {
    crashes < MAX_CRASHES
}

/// After a crash: unless it keeps crashing, in which case it stays down, shows the controllers
/// again and leaves a note for the window.
fn stays_down(data_dir: &Path) -> bool {
    let crashes = open_controller_core::log::crashes_since(data_dir, CRASHES_WITHIN);
    if may_start_again(crashes) {
        return false;
    }
    oc_log!("{crashes} crashes in {} minutes: not starting again on its own", CRASHES_WITHIN.as_secs() / 60);
    open_controller_core::log::mark_stopped(data_dir);
    true
}

/// `--smoke`: the engine must come up (SDL initialised; drivers may be missing, as on CI).
fn smoke(engine: &Engine, data_dir: &std::path::Path) -> i32 {
    let start = Instant::now();
    loop {
        let snap = engine.snapshot();
        if (snap.running && snap.sdl_error.is_none()) || start.elapsed() > Duration::from_secs(20) {
            let ok = snap.running && snap.sdl_error.is_none();
            let line = format!(
                "smoke: running={} sdl_error={:?} vigem={:?} hidhide={:?} pads={}",
                snap.running,
                snap.sdl_error,
                snap.vigem,
                snap.hidhide,
                snap.pads.len()
            );
            #[allow(clippy::print_stdout)]
            {
                println!("{line}");
            }
            let _ = std::fs::write(data_dir.join("smoke.log"), format!("{line}\n"));
            return if ok { 0 } else { 1 };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() {
    let mut args = parse_args();
    #[cfg(target_os = "linux")]
    if instance::from_autostart_entry() {
        args.minimized = true;
    }
    let data_dir = args.data_dir.clone().unwrap_or_else(open_controller_core::paths::data_dir);
    open_controller_core::log::init(&data_dir);
    if args.quit {
        // For the uninstaller: ask the running instance to quit the clean way and wait for it. A
        // copy still starting up holds the lock before it listens for "quit", so keep asking.
        let start = Instant::now();
        let done = loop {
            if !instance::running(APP_ID) {
                break true;
            }
            if instance::signal(APP_ID, "quit") {
                break instance::wait_gone(APP_ID, Duration::from_secs(10));
            }
            if start.elapsed() > Duration::from_secs(10) {
                break false;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        std::process::exit(if done { 0 } else { 1 });
    }
    if args.after_crash {
        // The process that crashed may still be ending. An open window may have started another
        // copy meanwhile, which takes over the hidden controllers: they are its to show.
        if !instance::wait_gone(APP_ID, Duration::from_secs(10)) || instance::running(APP_ID) {
            return;
        }
        let code = sys::restore(&data_dir);
        if stays_down(&data_dir) {
            std::process::exit(code);
        }
        oc_log!("starting again after a crash");
        args.minimized = true;
    } else if args.restore {
        std::process::exit(sys::restore(&data_dir));
    } else if args.minimized && under_systemd() && stays_down(&data_dir) {
        sys::restore(&data_dir);
        // Exiting cleanly is what keeps systemd from starting it yet again.
        std::process::exit(0);
    }
    if args.udev_rule {
        // For the install script: the udev rule the window would install.
        #[cfg(target_os = "linux")]
        #[allow(clippy::print_stdout)]
        {
            print!("{}", open_controller_core::linux::setup::rule());
        }
        return;
    }
    if args.packaged_rule {
        // For packages: the same rule for whoever is at the seat, with no owner.
        #[cfg(target_os = "linux")]
        #[allow(clippy::print_stdout)]
        {
            print!("{}", open_controller_core::linux::setup::packaged_rule());
        }
        return;
    }
    let Instance::First { _mutex, show } = instance::claim(APP_ID) else { return };
    let _ = std::fs::create_dir_all(&data_dir);
    // Only the copy that runs the engine: a `--restore` that panicked would start another.
    on_panic(&data_dir);
    let settings = Settings::load(&data_dir);
    autostart::refresh();

    let (waker, main_loop) = sys::prepare();
    let notify = Arc::new(Notify::default());
    let on_change = {
        let notify = notify.clone();
        let waker = waker.clone();
        // The tray shows the controllers and their profiles: it is woken when those change, not
        // at every frame of live input, which comes with the same snapshot.
        let shown: Mutex<(Option<Arc<Snapshot>>, u64)> = Mutex::new((None, 0));
        move || {
            notify.snapshot();
            let Some(c) = CONTROL.get() else { return };
            for (store, forward) in open_controller_core::profile::take_switches() {
                c.step_profile(&store, forward);
            }
            let (snapshot, _) = c.engine.published();
            let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
            if shown.0.as_ref().is_some_and(|s| Arc::ptr_eq(s, &snapshot)) {
                return;
            }
            let view = tray_view(&snapshot);
            let changed = shown.1 != view || shown.0.is_none();
            *shown = (Some(snapshot), view);
            drop(shown);
            if changed {
                waker.post(Msg::Snapshot);
            }
        }
    };
    if args.smoke {
        let engine = Engine::start(config(&data_dir, &settings), on_change);
        let code = smoke(&engine, &data_dir);
        engine.stop();
        leave();
        std::process::exit(code);
    }
    let engine = Input::new(on_change);
    let (save_soon, changed) = bounded(1);
    let control = Arc::new(Control {
        engine,
        settings: Mutex::new(settings),
        dirty: AtomicBool::new(false),
        writing: Mutex::new(()),
        save_soon,
        data_dir,
        notify: notify.clone(),
        waker,
    });
    let _ = CONTROL.set(control.clone());
    save_when_changed(control.clone(), changed);
    foreground::watch_open();
    #[cfg(windows)]
    windows::follow_console(control.clone());
    #[cfg(not(windows))]
    control.resume();
    server::start(control.clone(), notify);
    let c = control.clone();
    instance::on_signal(show, move || c.post(Msg::Open));
    if let Some(quit) = instance::event(APP_ID, "quit") {
        let c = control.clone();
        instance::on_signal(quit, move || c.post(Msg::Quit));
    }

    sys::run(&control, main_loop, &args);
    control.flush();
    // The window closes with this process rather than start it again.
    control.notify.bye();
    // Unplugs the virtual controllers and shows the hidden ones again.
    control.engine.stop();
    leave();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_loop_stays_down() {
        assert!(may_start_again(0));
        assert!(may_start_again(MAX_CRASHES - 1));
        assert!(!may_start_again(MAX_CRASHES));
        assert!(!may_start_again(MAX_CRASHES + 5));
    }

    #[test]
    fn three_crashes_in_ten_minutes_stop_it() {
        let dir = std::env::temp_dir().join(format!("oc-crash-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Entries as the panic hook writes them, for this program.
        let program = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().into_owned();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let entry = |ago: u64| {
            format!(
                "{} {program} 0.9.13: thread 'engine' panicked at e.rs:1:1:\nboom\n\n",
                open_controller_core::log::timestamp(std::time::UNIX_EPOCH + Duration::from_secs(now - ago))
            )
        };
        std::fs::write(dir.join(open_controller_core::log::CRASH_FILE), entry(3_600) + &entry(120)).unwrap();
        assert!(!stays_down(&dir), "two recent crashes");
        assert!(!open_controller_core::log::take_stopped(&dir));
        std::fs::write(dir.join(open_controller_core::log::CRASH_FILE), entry(3_600) + &entry(300) + &entry(120) + &entry(0)).unwrap();
        assert!(stays_down(&dir), "three within ten minutes");
        assert!(open_controller_core::log::take_stopped(&dir), "the window is told");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
