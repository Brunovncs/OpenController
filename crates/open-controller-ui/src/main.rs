#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Printing reaches no one in a release build on Windows: `oc_log!` writes to the log instead.
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

//! The window. It runs as its own process while it is open and talks to the resident process
//! (`open-controller.exe`) over a pipe; closing it frees the GPU-backed interface entirely
//! while the controllers keep working.

mod art;
mod demo;
mod detail;
#[cfg(test)]
mod flows;
mod frame;
mod home;
mod icons;
mod keys;
mod lab;
mod learn;
mod motion;
mod numbers;
mod palette;
mod programs;
mod report;
mod requirements;
mod rings;
mod settings;
mod slider;
mod sticks;
mod text_field;
mod theme;
mod touch_animation;
mod tuning;
mod ui;
mod updates;
mod widgets;

use gpui::{
    App, AppContext, Bounds, Context, Entity, QuitMode, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowOptions, px, size,
};
use open_controller_core::i18n::{self, Lang, Text};
use open_controller_core::instance::{self, Instance};
use open_controller_core::ipc::{PROTO, Pipe, Pref, Prefs, ToTray, ToWindow};
use open_controller_core::profile::{Edit, Profiles};
use open_controller_core::rings::Themes;
use open_controller_core::unlisted::Unlisted;
use open_controller_core::{APP_ID, Live, PadKey, Snapshot};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use ui::MainView;

const APP_NAME: &str = "io.github.brunovncs.open-controller.ui";
/// The resident process's instance name, to wait for it to quit before an update.
pub const RESIDENT: &str = APP_ID;

/// Whether the window has asked the resident process to quit, and why: its goodbye then does
/// not close the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    No,
    /// One of another version, for the one next to the window to take its place.
    Restarting,
    /// For an update's installer, which starts it again; the window quits once that runs.
    Installing,
}

static LEAVING: AtomicU8 = AtomicU8::new(Leaving::No as u8);

impl Leaving {
    pub fn now() -> Leaving {
        match LEAVING.load(Ordering::SeqCst) {
            1 => Leaving::Restarting,
            2 => Leaving::Installing,
            _ => Leaving::No,
        }
    }

    pub fn set(self) {
        LEAVING.store(self as u8, Ordering::SeqCst);
    }

    /// Back to `No`, unless it has become something else meanwhile.
    pub fn end(self) {
        let _ = LEAVING.compare_exchange(self as u8, Leaving::No as u8, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// How the window stands with the resident process.
#[derive(Clone)]
pub enum Connection {
    /// Connecting to it as the window opens, when it is running: too quick to be worth saying.
    /// Also while an update has it quit, until the installer starts.
    Connecting,
    /// Starting it, as the window opens.
    Starting,
    /// Connected over this pipe.
    Up(Arc<Pipe>),
    /// It went away without saying goodbye: connecting again, starting it if need be.
    Lost,
    /// Not running, and it could not be started. Still looked for, should it be started.
    Down,
}

/// What the window shows, kept up to date from the pipe.
pub struct Model {
    /// Shared, so drawing a frame never copies it.
    pub snapshot: Arc<Snapshot>,
    /// As the resident process last told them, or as the window changed them since.
    pub prefs: Prefs,
    /// Whether the resident process has told the preferences yet: until then they are the
    /// defaults, which the window does not act on.
    pub prefs_known: bool,
    pub autostart: bool,
    /// The controllers taken off the list of the first screen.
    pub unlisted: Unlisted,
    pub light_themes: Themes,
    /// `OPEN_CONTROLLER_LANG`: the language shown whatever was picked, for screenshots.
    forced_lang: Option<Lang>,
    pub connection: Connection,
    /// The resident process's version, when it speaks another version of the pipe's messages.
    pub other_version: Option<String>,
    /// The resident process's answer about a controller, for the report on it.
    pub diagnosis: Option<(open_controller_core::PadKey, Option<Box<open_controller_core::report::Diagnosis>>)>,
    demo: bool,
    /// `--demo`: changes made in the window stay in it, so the example controllers never reach
    /// the settings file.
    demo_profiles: HashMap<String, Profiles>,
    demo_swaps: Vec<(open_controller_core::PadKey, open_controller_core::PadKey)>,
    /// The GUIDs of the example joysticks mapped in the window.
    demo_mapped: Vec<String>,
    demo_rings: Option<open_controller_core::rings::Lights>,
    demo_set: u8,
    last_real: Snapshot,
}

impl Model {
    /// The model as the window opens: with the preferences the resident process told, if it did
    /// in time, and with the example controllers for `--demo`.
    fn new(demo: bool, first: Option<(Prefs, bool)>, running: bool) -> Model {
        let last_real = Snapshot::default();
        let snapshot = Arc::new(if demo { demo::snapshot(&last_real, &HashMap::new(), &[], &[]) } else { Snapshot::default() });
        Model {
            snapshot,
            prefs: first.map(|f| f.0).unwrap_or_default(),
            prefs_known: first.is_some(),
            autostart: first.is_some_and(|f| f.1),
            light_themes: Themes::default(),
            unlisted: if demo { demo::unlisted() } else { Unlisted::default() },
            forced_lang: forced_lang(),
            connection: if running { Connection::Connecting } else { Connection::Starting },
            other_version: None,
            diagnosis: None,
            demo,
            demo_profiles: HashMap::new(),
            demo_swaps: Vec::new(),
            demo_mapped: Vec::new(),
            demo_rings: None,
            demo_set: 0,
            last_real,
        }
    }

    /// The example controllers of `--demo`, before any resident process is found.
    #[cfg(test)]
    pub fn demo() -> Model {
        Model::new(true, None, false)
    }

    pub fn connected(&self) -> bool {
        matches!(self.connection, Connection::Up(_))
    }

    /// The language the window is in.
    pub fn lang(&self) -> Lang {
        self.forced_lang.unwrap_or(self.prefs.language)
    }

    pub fn text(&self) -> &'static Text {
        i18n::text(self.lang())
    }

    /// Quits a resident process of another version and starts the one next to this window.
    pub fn restart_resident(&mut self, cx: &mut Context<Self>) {
        Leaving::Restarting.set();
        self.other_version = None;
        if let Connection::Up(p) = &self.connection {
            let _ = p.send(&ToTray::Quit);
        }
        cx.notify();
    }

    /// The connection dropped: what came over it is out of date.
    fn lost(&mut self, cx: &mut Context<Self>) {
        self.connection = Connection::Lost;
        if self.demo {
            self.last_real = Snapshot::default();
            self.refresh_demo(cx);
        } else {
            self.snapshot = Default::default();
        }
        cx.notify();
    }

    pub fn send(&mut self, req: ToTray, cx: &mut Context<Self>) {
        if self.demo
            && let ToTray::SwapPlayers(a, b) = req
        {
            self.demo_swaps.push((a, b));
            return self.refresh_demo(cx);
        }
        // Shown at once too, and in the demo in this window only.
        if let ToTray::LightTheme { look, keep } = &req {
            self.light_themes.set(look, *keep);
            cx.notify();
            if self.demo {
                return;
            }
        }
        if let ToTray::Unlist { key, off } = &req {
            self.unlisted.set(key.clone(), *off);
            cx.notify();
            if self.demo {
                return;
            }
        }
        // An edit is shown at once rather than when the resident process sends the controllers
        // back, so the next one, which may replace a whole group of settings, starts from it.
        if let ToTray::Edit { store, edit } = &req {
            if self.demo {
                let current = self.snapshot.pads.iter().find(|p| p.store.as_ref() == Some(store)).map(|p| p.profiles.clone());
                self.demo_profiles.entry(store.clone()).or_insert_with(|| current.unwrap_or_default()).apply(edit.clone());
                return self.refresh_demo(cx);
            }
            if self.connected() {
                apply_edit(Arc::make_mut(&mut self.snapshot), store, edit);
                cx.notify();
            }
        }
        if let ToTray::StickLights(key, _, lights) = req {
            if self.demo {
                self.demo_rings = Some(lights);
                return self.refresh_demo(cx);
            }
            for r in Arc::make_mut(&mut self.snapshot).pads.iter_mut().filter(|p| p.key == key).filter_map(|p| p.rings.as_mut()) {
                r.lights = lights;
            }
            cx.notify();
        }
        // The choice is shown at once; the lights of that set come from the controller.
        if let ToTray::OwnProfile(key, set) = req {
            if self.demo {
                self.demo_set = set;
                return self.refresh_demo(cx);
            }
            for r in Arc::make_mut(&mut self.snapshot).pads.iter_mut().filter(|p| p.key == key).filter_map(|p| p.rings.as_mut()) {
                r.set = set;
                r.kept[usize::from(set)] = true;
                r.changing = true;
            }
            cx.notify();
        }
        if self.demo
            && let ToTray::Map { guid, .. } | ToTray::Unmap(guid) | ToTray::SetAside(guid) | ToTray::PutBack(guid) = &req
        {
            match req {
                ToTray::Map { .. } | ToTray::PutBack(_) => self.demo_mapped.push(guid.clone()),
                _ => self.demo_mapped.retain(|g| g != guid),
            }
            return self.refresh_demo(cx);
        }
        if self.demo && matches!(req, ToTray::SetPref(Pref::VirtualDriver(_) | Pref::SplitJoyCons(_)) | ToTray::RawInput(_)) {
            // Shown in the window only: the resident process's controllers stay as they are.
            return;
        }
        if self.demo
            && let ToTray::Diagnose(key) = req
        {
            // The demo's controllers exist only here: what SDL would say is made up from them.
            self.diagnosis = Some((key, self.snapshot.pads.iter().find(|p| p.key == key).map(|p| Box::new(demo::diagnosis(p)))));
            return cx.notify();
        }
        if let Connection::Up(p) = &self.connection {
            let _ = p.send(&req);
        }
    }

    fn refresh_demo(&mut self, cx: &mut Context<Self>) {
        let mut snap = demo::snapshot(&self.last_real, &self.demo_profiles, &self.demo_swaps, &self.demo_mapped);
        if let Some(l) = self.demo_rings {
            snap.pads.iter_mut().filter_map(|p| p.rings.as_mut()).for_each(|r| r.lights = l);
        }
        for r in snap.pads.iter_mut().filter_map(|p| p.rings.as_mut()) {
            r.set = self.demo_set;
            r.kept[usize::from(self.demo_set)] = true;
        }
        self.snapshot = Arc::new(snap);
        cx.notify();
    }

    /// Takes in live input without telling every observer: only the screen, which redraws if it
    /// shows one of the controllers that moved. The example controllers ignore the real ones'.
    fn take_live(&mut self, live: &Live, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let snap = Arc::make_mut(&mut self.snapshot);
        let mut moved = Vec::new();
        for l in &live.pads {
            if snap.pads.iter_mut().find(|p| p.key == l.key).is_some_and(|p| p.set_live(l)) {
                moved.push(l.key);
            }
        }
        if !moved.is_empty() {
            cx.emit(Moved(moved));
        }
    }

    /// Turns the first example controller's sticks to where they are `secs` into a circle, as
    /// live input would, for `OPEN_CONTROLLER_DEMO_LIVE`.
    fn turn_demo_sticks(&mut self, secs: f32, cx: &mut Context<Self>) {
        let snap = Arc::make_mut(&mut self.snapshot);
        let Some(p) = snap.pads.iter_mut().find(|p| p.key == PadKey::Slot(1)) else { return };
        let (sin, cos) = (secs * 3.).sin_cos();
        p.input.axes[0] = (cos * 30000.) as i16;
        p.input.axes[1] = (sin * 30000.) as i16;
        p.input.axes[2] = (-sin * 30000.) as i16;
        p.input.axes[3] = (cos * 30000.) as i16;
        cx.emit(Moved(vec![p.key]));
    }
}

/// The controllers whose live input changed, told without notifying the model's observers.
pub struct Moved(pub Vec<PadKey>);

impl gpui::EventEmitter<Moved> for Model {}

/// Changes the profiles of the controllers whose settings are kept under `store`, as the
/// resident process will.
fn apply_edit(snap: &mut Snapshot, store: &str, edit: &Edit) {
    for p in snap.pads.iter_mut().filter(|p| p.store.as_deref() == Some(store)) {
        p.profiles.apply(edit.clone());
    }
}

enum Event {
    Linked(Arc<Pipe>),
    FromTray(ToWindow),
    Lost,
    Down,
    /// The resident process quit on purpose: the window goes with it.
    Bye,
    Show,
}

/// Connects to the resident process, starting it first if it is not running.
fn connect(may_start: bool) -> Option<Pipe> {
    if let Ok(Some(p)) = Pipe::connect() {
        return Some(p);
    }
    if !may_start {
        return None;
    }
    let exe = std::env::current_exe().ok()?.parent()?.join(format!("open-controller{}", std::env::consts::EXE_SUFFIX));
    open_controller_core::proc::hidden(exe).arg("--minimized").spawn().ok()?;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(Some(p)) = Pipe::connect() {
            return Some(p);
        }
    }
    None
}

/// Keeps the window connected to the resident process for as long as it is open: connects,
/// starting it when it is not running, passes on what it sends, and when the connection drops
/// connects again, unless it said goodbye.
fn keep_linked(tx: async_channel::Sender<Event>, first_prefs: std::sync::mpsc::Sender<(Prefs, bool)>, may_start: bool) {
    let mut first_prefs = Some(first_prefs);
    let mut wait = Duration::from_millis(250);
    let mut failed = 0;
    loop {
        // An update has it quit for the installer: starting it now would bring the old version
        // back.
        while Leaving::now() == Leaving::Installing {
            std::thread::sleep(Duration::from_millis(200));
        }
        if Leaving::now() == Leaving::Restarting {
            instance::wait_gone(RESIDENT, Duration::from_secs(10));
        }
        // One that fails to start a few times running is left alone, though still picked up
        // should the person start it.
        let Some(pipe) = connect(may_start && failed < 3).map(Arc::new) else {
            failed += 1;
            first_prefs = None;
            if tx.send_blocking(Event::Down).is_err() {
                return;
            }
            std::thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(5));
            continue;
        };
        failed = 0;
        Leaving::Restarting.end();
        if tx.send_blocking(Event::Linked(pipe.clone())).is_err() {
            return;
        }
        let since = std::time::Instant::now();
        let mut reader = pipe.reader();
        let mut hello = false;
        let bye = loop {
            match reader.recv::<ToWindow>() {
                Ok(ToWindow::Bye) => break true,
                Ok(msg) => {
                    hello |= matches!(msg, ToWindow::Hello { .. });
                    if let ToWindow::Prefs { prefs, autostart, .. } = &msg
                        && let Some(first) = first_prefs.take()
                    {
                        let _ = first.send((*prefs, *autostart));
                    }
                    if tx.send_blocking(Event::FromTray(msg)).is_err() {
                        return;
                    }
                }
                Err(_) => break false,
            }
        };
        // One from before the goodbye quits without saying it: its going is taken as on purpose,
        // as it always was.
        if (bye || !hello) && Leaving::now() == Leaving::No {
            let _ = tx.send_blocking(Event::Bye);
            return;
        }
        if tx.send_blocking(Event::Lost).is_err() {
            return;
        }
        // A connection that keeps dropping right away is tried again less and less often.
        wait = if since.elapsed() > Duration::from_secs(5) { Duration::from_millis(250) } else { (wait * 2).min(Duration::from_secs(5)) };
        std::thread::sleep(wait);
    }
}

fn main() {
    open_controller_core::log::on_panic(&open_controller_core::paths::data_dir(), || {});
    let mut demo = false;
    let mut smoke = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--demo" => demo = true,
            "--smoke" => smoke = true,
            _ => {}
        }
    }
    // Started at sign-in by an autostart entry made from the menu's: only the tray, as with the
    // one OpenController writes. Replaced rather than left, so the entry's unit keeps running.
    #[cfg(target_os = "linux")]
    if !demo && !smoke && instance::from_autostart_entry() {
        use std::os::unix::process::CommandExt;
        let exe = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("open-controller")));
        if let Some(exe) = exe {
            let e = open_controller_core::proc::hidden(exe).arg("--minimized").exec();
            open_controller_core::oc_log!("could not start in the tray at sign-in: {e}");
        }
    }
    // Started from a terminal, where these lines are the answer.
    #[cfg(target_os = "linux")]
    #[allow(clippy::print_stderr)]
    if !has_display() {
        let running = connect(!smoke).is_some();
        eprintln!("open-controller-ui: no graphical session to open the window in (DISPLAY and WAYLAND_DISPLAY are not set).");
        if running {
            eprintln!("OpenController keeps running in the background, so your controllers keep working.");
        }
        std::process::exit(1);
    }
    let Instance::First { _mutex, show } = instance::claim(APP_NAME) else { return };
    let (tx, rx) = async_channel::unbounded::<Event>();
    let (first_prefs, first_prefs_rx) = std::sync::mpsc::channel::<(Prefs, bool)>();

    // Off the interface thread: starting the resident process can take seconds, and the window
    // shows that meanwhile.
    let link_tx = tx.clone();
    std::thread::Builder::new()
        .name("pipe-reader".into())
        .spawn(move || keep_linked(link_tx, first_prefs, !smoke))
        .expect("could not start the pipe reader");
    let show_tx = tx.clone();
    instance::on_signal(show, move || {
        let _ = show_tx.send_blocking(Event::Show);
    });

    // So the window opens in the language picked, not in English first. One not running yet is
    // not waited for: the language follows once it is up.
    let running = instance::running(RESIDENT);
    let first = if running { first_prefs_rx.recv_timeout(Duration::from_millis(500)).ok() } else { None };

    // The resident process does the work, so closing the window ends this one on macOS too, where
    // GPUI would otherwise keep it running with no window.
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        text_field::bind_keys(cx);
        ui::bind_keys(cx);
        let model = cx.new(|_| Model::new(demo, first, running));
        // The example joystick presses its parts on its own.
        if demo && std::env::var_os("OPEN_CONTROLLER_DEMO_STICKS").is_some() {
            let model = model.clone();
            cx.spawn(async move |cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    model.update(cx, |m, cx| m.refresh_demo(cx));
                }
            })
            .detach();
        }
        // `OPEN_CONTROLLER_DEMO_LIVE=16`: the first example controller's sticks go round every
        // 16 ms through the live path, to measure what live input costs the window.
        if let Some(ms) = std::env::var("OPEN_CONTROLLER_DEMO_LIVE").ok().and_then(|v| v.parse::<u64>().ok()).filter(|_| demo) {
            let model = model.clone();
            cx.spawn(async move |cx| {
                let start = std::time::Instant::now();
                loop {
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                    model.update(cx, |m, cx| m.turn_demo_sticks(start.elapsed().as_secs_f32(), cx));
                }
            })
            .detach();
        }
        let Some(window) = open_window(model.clone(), cx) else {
            open_controller_core::oc_log!("could not open a window");
            leave();
            std::process::exit(1);
        };
        cx.on_app_quit(|_| {
            leave();
            async {}
        })
        .detach();

        cx.spawn(async move |cx| {
            while let Ok(first) = rx.recv().await {
                let mut batch = vec![first];
                while let Ok(ev) = rx.try_recv() {
                    batch.push(ev);
                }
                // Snapshots and live input can come faster than frames are drawn: only the newest
                // of each waiting is worth taking in, as live input holds every controller's.
                let newest = batch.iter().rposition(|e| matches!(e, Event::FromTray(ToWindow::Snapshot(_))));
                let newest_live = batch.iter().rposition(|e| matches!(e, Event::FromTray(ToWindow::Live(_))));
                for (i, ev) in batch.into_iter().enumerate() {
                    match ev {
                        Event::FromTray(ToWindow::Snapshot(_)) if Some(i) != newest => {}
                        Event::FromTray(ToWindow::Snapshot(s)) => model.update(cx, |m, cx| {
                            if m.demo {
                                m.last_real = Arc::unwrap_or_clone(s);
                                m.refresh_demo(cx);
                            } else {
                                m.snapshot = s;
                                cx.notify();
                            }
                        }),
                        Event::FromTray(ToWindow::Live(_)) if Some(i) != newest_live => {}
                        Event::FromTray(ToWindow::Live(l)) => model.update(cx, |m, cx| m.take_live(&l, cx)),
                        Event::FromTray(ToWindow::Diagnosis(key, d)) => model.update(cx, |m, cx| {
                            m.diagnosis = Some((key, d));
                            cx.notify();
                        }),
                        Event::FromTray(ToWindow::Prefs { prefs, autostart, unlisted, light_themes }) => model.update(cx, |m, cx| {
                            m.prefs = prefs;
                            m.prefs_known = true;
                            m.autostart = autostart;
                            if !m.demo {
                                m.unlisted = unlisted;
                                m.light_themes = light_themes;
                            }
                            cx.notify();
                        }),
                        Event::FromTray(ToWindow::Hello { proto, version }) => model.update(cx, |m, cx| {
                            if proto != PROTO {
                                open_controller_core::oc_log!(
                                    "OpenController {version} speaks version {proto} of the pipe, this window {PROTO}"
                                );
                            }
                            m.other_version = (proto != PROTO).then_some(version);
                            cx.notify();
                        }),
                        // Taken by the reader, which turns it into `Event::Bye`.
                        Event::FromTray(ToWindow::Bye) => {}
                        Event::Linked(pipe) => {
                            model.update(cx, |m, cx| {
                                m.connection = Connection::Up(pipe);
                                m.other_version = None;
                                cx.notify();
                            });
                            let _ = window.update(cx, |view, w, cx| view.linked(w, cx));
                        }
                        // The update had it quit for the installer, and quits the window itself.
                        Event::Lost if Leaving::now() == Leaving::Installing => model.update(cx, |m, cx| {
                            m.connection = Connection::Connecting;
                            cx.notify();
                        }),
                        Event::Lost => model.update(cx, |m, cx| m.lost(cx)),
                        Event::Down => model.update(cx, |m, cx| {
                            m.connection = Connection::Down;
                            cx.notify();
                        }),
                        // OpenController quit from the tray or the settings: the window goes with
                        // it, unless it is the update that asked, which still has the installer
                        // to start.
                        Event::Bye if Leaving::now() == Leaving::Installing => {}
                        Event::Bye => cx.update(|cx| cx.quit()),
                        Event::Show => {
                            let _ = window.update(cx, |_, w, _| w.activate_window());
                        }
                    }
                }
            }
        })
        .detach();

        if smoke {
            // CI: the window opened and drew; that is all a smoke run checks.
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(1500)).await;
                #[allow(clippy::print_stdout)]
                {
                    println!("smoke: window drawn");
                }
                leave();
                std::process::exit(0);
            })
            .detach();
        }
        cx.activate(true);
    });
}

/// Removes this window's lock and signal socket from the user's runtime directory, on its way out.
fn leave() {
    instance::remove_files(APP_NAME, &["show"]);
}

/// Whether there is a desktop to open the window on: the same test GPUI makes on Linux.
#[cfg(target_os = "linux")]
fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|d| !d.is_empty()))
}

/// `OPEN_CONTROLLER_LANG=en`, `pt` or `zh-cn` shows the window in that language whatever was
/// picked, for screenshots.
fn forced_lang() -> Option<Lang> {
    match std::env::var("OPEN_CONTROLLER_LANG").ok()?.as_str() {
        "en" => Some(Lang::En),
        "pt" => Some(Lang::Pt),
        "zh" | "zh-cn" | "zh-CN" => Some(Lang::ZhCn),
        "ru" | "ru-ru" | "ru-RU" => Some(Lang::Ru),
        _ => None,
    }
}

fn open_window(model: Entity<Model>, cx: &mut App) -> Option<WindowHandle<MainView>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1160.), px(800.)), cx))),
        titlebar: Some(TitlebarOptions { title: Some("OpenController".into()), appears_transparent: cfg!(windows), ..Default::default() }),
        // The Wayland app id and the X11 class: the .desktop file's name, so the dock shows its icon.
        app_id: Some(APP_ID.into()),
        window_min_size: Some(size(px(720.), px(520.))),
        window_background: WindowBackgroundAppearance::Opaque,
        ..Default::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| MainView::new(model, window, cx))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_builds_on_the_one_before_it() {
        let mut snap = demo::snapshot(&Snapshot::default(), &HashMap::new(), &[], &[]);
        let pad = snap.pads.iter().find(|p| p.store.is_some()).unwrap();
        let store = pad.store.clone().unwrap();
        // Two changes to the sticks before the resident process answers, each built from what
        // the window shows.
        let mut sticks = pad.profiles.active().sticks;
        sticks.left.deadzone = 21;
        apply_edit(&mut snap, &store, &Edit::Sticks(sticks));
        let pad = snap.pads.iter().find(|p| p.store.as_deref() == Some(&store)).unwrap();
        let mut sticks = pad.profiles.active().sticks;
        sticks.left.anti_deadzone = 7;
        apply_edit(&mut snap, &store, &Edit::Sticks(sticks));
        let shown = snap.pads.iter().find(|p| p.store.as_deref() == Some(&store)).unwrap().profiles.active().sticks;
        assert_eq!((shown.left.deadzone, shown.left.anti_deadzone), (21, 7));
    }

    #[test]
    fn live_input_is_a_fraction_of_a_snapshot() {
        let snap = demo::snapshot(&Snapshot::default(), &HashMap::new(), &[], &[]);
        let live = Live {
            pads: snap
                .pads
                .iter()
                .map(|p| open_controller_core::LivePad {
                    key: p.key,
                    input: p.input,
                    gyro: p.gyro,
                    aim: p.aim,
                    gyro_on: p.gyro_on,
                    raw: p.raw.clone(),
                    output: p.lab_status.output,
                    led: p.lab_status.led,
                })
                .collect(),
        };
        let whole = serde_json::to_vec(&ToWindow::Snapshot(Arc::new(snap.clone()))).unwrap().len();
        let part = serde_json::to_vec(&ToWindow::Live(Arc::new(live.clone()))).unwrap().len();
        println!("{} controllers: snapshot {whole} bytes, live {part} bytes", snap.pads.len());
        assert!(part * 5 < whole, "snapshot {whole} bytes, live {part} bytes");
        let mut merged = snap.clone();
        merged.pads[0].input.buttons ^= 1;
        merged.apply_live(&live);
        assert_eq!(merged, snap);
    }
}
