//! The window: a bar on top, and under it one of three screens: every controller as a tile, one
//! controller with its buttons, light and details, or the settings with what Windows needs.

use crate::keys;
use crate::requirements::{self, Component, Outcome};
use crate::theme::{FONT, Theme, icon as glyph, layout, radius};
use crate::widgets::{Reach, caption, icon_button, strong};
use crate::{Connection, Model, Moved};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Image, ImageFormat, InteractiveElement, IntoElement, KeyBinding, KeyContext,
    KeyDownEvent, ModifiersChangedEvent, MouseButton, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription,
    Window, WindowAppearance, actions, div, img, px,
};
use open_controller_core::binding::{self, Action, Buttons, Chord, Step};
use open_controller_core::ipc::ToTray;
use open_controller_core::platform::VirtualDriver;
use open_controller_core::profile::{Edit, History};
use open_controller_core::{PadKey, PadView, Snapshot};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// The theme for the window's appearance. `OPEN_CONTROLLER_THEME=light` or `dark` overrides
/// Windows, for screenshots.
fn theme(window: &Window) -> Theme {
    match std::env::var("OPEN_CONTROLLER_THEME").as_deref() {
        Ok("light") => Theme::new(WindowAppearance::Light),
        Ok("dark") => Theme::new(WindowAppearance::Dark),
        _ => Theme::new(window.appearance()),
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Screen {
    Home,
    /// A controller's page.
    Device(PadId),
    Settings,
}

/// A controller as the window follows it: its key, and where its settings are kept, so another
/// controller that takes the key (Joy-Cons split or joined) is not taken for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadId {
    pub key: PadKey,
    pub store: Option<String>,
}

impl PadId {
    pub fn of(pad: &PadView) -> PadId {
        PadId { key: pad.key, store: pad.store.clone() }
    }

    pub fn is(&self, pad: &PadView) -> bool {
        pad.key == self.key && pad.store == self.store
    }

    pub fn find<'a>(&self, snap: &'a Snapshot) -> Option<&'a PadView> {
        snap.pads.iter().find(|p| self.is(p))
    }
}

actions!(
    open_controller,
    [
        /// Escape: closes what is on top, or lets go of what is being typed or listened for.
        Cancel,
        FocusNext,
        FocusPrev,
        /// Ctrl+Z, Cmd+Z on a Mac: takes back the last change to the open controller's profiles.
        Undo,
    ]
);

/// The key contexts of the window, outermost first. What has the focus answers Escape first;
/// the root answers for the focus anywhere else.
pub const ROOT: &str = "OpenController";
/// Added to the root while a key is listened for: every key is taken as it is, Tab too.
const LISTENING: &str = "Listening";
pub const PAGE: &str = "ControllerPage";
pub const PROFILE_MENU: &str = "ProfileMenu";
pub const EDITOR: &str = "ButtonEditor";
pub const REPORT: &str = "ReportDialog";

/// The window's own keys. Bound once, at startup, next to the text fields'.
pub fn bind_keys(cx: &mut App) {
    let not_listening = format!("!{LISTENING}");
    let not_listening = Some(not_listening.as_str());
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, None),
        KeyBinding::new("tab", FocusNext, not_listening),
        KeyBinding::new("shift-tab", FocusPrev, not_listening),
        KeyBinding::new("secondary-z", Undo, not_listening),
    ]);
}

/// Whether a text box has the keyboard.
pub fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains(crate::text_field::CONTEXT))
}

/// Moves the focus to the next or the previous tab stop inside `scope`, coming round at its
/// ends, so a dialog keeps Tab to itself.
pub fn focus_within(scope: &FocusHandle, back: bool, window: &mut Window, cx: &mut App) {
    let start = window.focused(cx);
    // The tab stops of the whole window are walked; the scope's come round within a lap.
    let mut seen = Vec::new();
    for _ in 0..512 {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        if scope.contains_focused(window, cx) && !scope.is_focused(window) {
            return;
        }
        let Some(now) = window.focused(cx) else { break };
        if seen.contains(&now) {
            break;
        }
        seen.push(now);
    }
    if let Some(start) = start {
        window.focus(&start, cx);
    }
}

/// Where Escape and Tab are answered besides the root: each a focus handle on what it is set on.
pub struct Scopes {
    pub page: FocusHandle,
    pub profile_menu: FocusHandle,
    pub editor: FocusHandle,
    pub report: FocusHandle,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Buttons,
    Motion,
    Sticks,
    Triggers,
    Touchpad,
    Rumble,
    Light,
    Info,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Xbox,
    Key,
    Macro,
    /// Switches the controller's profile.
    Profile,
    /// One of the buttons every gamepad has, made to do nothing.
    Off,
    /// Not assigned: an extra button does nothing, one every gamepad has is itself.
    Nothing,
}

/// The assignment being edited: one extra button of the open controller.
pub struct Editor {
    pub button: u8,
    pub tab: Tab,
    /// Listening for keys: one shortcut on the Key tab, a sequence on the Macro tab, where the
    /// controller's Xbox buttons are listened for too.
    pub recording: bool,
    pub steps: Vec<Step>,
    pub last_key: Option<Instant>,
    /// Modifiers held right now, shown while listening.
    pub holding: u8,
    /// The modifiers held since none was, while no other key was pressed: let go of, they are the
    /// key themselves, as Ctrl alone is in some games.
    pub peak: u8,
    pub other_keys: bool,
    /// Picking Xbox buttons adds them to the ones it presses, rather than taking their place.
    pub several: bool,
    /// The Xbox buttons picked are pressed again and again while the button is held.
    pub repeat: bool,
    /// The Xbox buttons the controller held when last seen while recording; `None` until then,
    /// so buttons already held when recording starts are not steps.
    pub xbox_held: Option<Buttons>,
    /// The macro's key step clicked to be changed: the next key pressed takes its place.
    pub replacing: Option<usize>,
}

impl Editor {
    /// Adds a recorded step to the macro, after a wait as long as the pause before it. `false`
    /// when the macro is full and nothing was added.
    fn record(&mut self, step: Step, now: Instant) -> bool {
        let room = binding::MAX_STEPS.saturating_sub(self.steps.len());
        if room == 0 {
            self.recording = false;
            return false;
        }
        if let Some(gap) = self.last_key.map(|t| now.duration_since(t).as_millis() as u64) {
            // Tapping Xbox buttons takes a while when played; only the pause after it is a wait.
            let played = match self.steps.last() {
                Some(Step::Xbox(_)) => 2 * u64::from(binding::XBOX_TAP_MS),
                _ => 0,
            };
            // Gaps are kept to the nearest 10 ms; shorter ones are just typing.
            let ms = ((gap.saturating_sub(played) + 5) / 10 * 10).min(binding::MAX_WAIT_MS as u64) as u16;
            if ms >= 30 && room >= 2 {
                self.steps.push(Step::Wait(ms));
            }
        }
        self.steps.push(step);
        self.last_key = Some(now);
        if self.steps.len() >= binding::MAX_STEPS - 1 {
            self.recording = false;
        }
        true
    }
}

/// A controller's page while it is open: made anew when a page opens and dropped when it closes,
/// so nothing of one page shows on the next.
#[derive(Default)]
pub struct DevicePage {
    pub section: Section,
    /// Buttons held on the open controller in the last snapshot that a press can pick, to notice
    /// a new press: its extra buttons, and the others while their list is open.
    pub held: u64,
    /// With a shape for each stick, whether the right one's is being changed.
    pub stick_right: bool,
    /// Whether the gyro's advanced settings are shown.
    pub gyro_advanced: bool,
    /// The open joystick being mapped.
    pub learn: Option<crate::learn::Learn>,
    // What the section shown holds, dropped when another one is shown.
    pub editor: Option<Editor>,
    /// The open controller's profiles before each edit, by where they are kept, for Undo.
    pub history: Option<(String, History)>,
    /// What an edit just undid that cannot be seen undone, and when, while a chip offers Undo.
    pub undo_chip: Option<(Undone, Instant)>,
    /// The profile menu, while it is open.
    pub profile_menu: Option<crate::detail::ProfileMenu>,
    /// The side of the controller its drawing shows, when picked with the button on it or by the
    /// last button pressed on the controller: `None` follows the button being assigned, the back
    /// for one on the back.
    pub back: Option<bool>,
    /// The box the open controller's name is typed into, while it is being named.
    pub naming: Option<(gpui::Entity<crate::text_field::TextField>, gpui::Subscription)>,
    /// Whether the gyro's custom acceleration was picked (it stays picked when its values match a
    /// preset).
    pub gyro_custom: bool,
    /// Whether the list of every button is open; `None` until opened or closed, when it is open if a
    /// button already does something else.
    pub all_buttons: Option<bool>,
    /// The box a number setting's value is being typed into.
    pub custom: Option<crate::numbers::Custom>,
    /// The open controller's sticks being measured, or the outcome of the last time.
    pub measuring: Option<crate::sticks::Measuring>,
    pub color_input: Option<crate::detail::ColorInput>,
    pub palette: Option<crate::palette::Palette>,
    /// The bar being dragged, or the last one moved.
    pub slide: Option<crate::slider::Slide>,
    /// The lights round its sticks being changed.
    pub rings: crate::rings::Editing,
}

impl DevicePage {
    /// Shows `section`, without what the one before held.
    fn show(&mut self, section: Section) {
        *self = DevicePage {
            section,
            held: self.held,
            stick_right: self.stick_right,
            gyro_advanced: self.gyro_advanced,
            learn: self.learn.take(),
            history: self.history.take(),
            rings: self.rings.carried(),
            ..DevicePage::default()
        };
    }
}

/// An edit whose undoing has a chip of its own for a while, since nothing else on the page shows
/// what it took away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undone {
    /// "Restore defaults".
    Reset,
    /// A profile deleted.
    Delete,
    /// A card's settings put back to their defaults, by the card's id.
    Section(&'static str),
}

/// Where installing a driver from the settings stands.
#[derive(Clone, PartialEq, Eq)]
pub enum Install {
    Running,
    Done(Outcome),
    Failed(requirements::Error),
}

pub struct MainView {
    pub model: Entity<Model>,
    pub theme: Theme,
    /// The root's: has the keyboard when nothing else does.
    pub focus: FocusHandle,
    pub scopes: Scopes,
    pub screen: Screen,
    /// What the controller's page holds, while one is open.
    pub page: DevicePage,
    pub installs: HashMap<Component, Install>,
    /// What Programs and Features says is installed, read when the settings open.
    pub installed: HashMap<Component, Option<String>>,
    /// A DualShock 3 is plugged in that Windows cannot read without DsHidMini.
    pub ds3_unread: bool,
    /// The first screen shows the hidden controllers too, after the others.
    pub show_hidden: bool,
    /// Whether a newer version is out, and what is being done about it.
    pub update: crate::updates::Update,
    /// The report on a controller, while its dialog is open.
    pub report: Option<crate::report::Report>,
    /// A controller whose page opens once it comes back under another key, mapped or unmapped.
    pub follow: Option<crate::learn::Follow>,
    /// The GUID whose layout is set aside to be mapped again, put back unless a mapping is saved.
    pub aside: Option<String>,
    /// The box the minutes to turn unused controllers off after are typed into, in the settings.
    pub turn_off_field: Option<(Entity<crate::text_field::TextField>, Subscription)>,
    /// The app's icon, in its version drawn for small sizes, for the bar on top, made for the
    /// window's scale.
    brand: (f32, Arc<Image>),
    /// The bar on top was pressed where the window draws its own frame: moving the mouse now
    /// moves the window.
    pub moving: bool,
    pub touch_animation: crate::touch_animation::Animation,
    /// Each controller's drawing where it is shown, kept as drawn between frames.
    pub drawings: HashMap<(PadKey, crate::art::Place), Entity<crate::art::Drawing>>,
    /// Notified to redraw the window for live input without notifying the window itself.
    pulse: Entity<Pulse>,
    /// Counts the screens and sections shown, so what takes another's place plays its entrance.
    pub shown: (usize, usize),
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> MainView {
        let observe = cx.observe_in(&model, window, |this, model, window, cx| {
            this.maybe_check_updates(cx);
            this.forget_drawings(&model.read(cx).snapshot.clone());
            this.follow_snapshot(window, cx);
            cx.notify();
        });
        // Live input redraws the window without notifying it, so what is kept as drawn stays:
        // the drawings of the controllers that moved redraw themselves.
        let moved = cx.subscribe_in(&model, window, |this, _, ev: &Moved, window, cx| {
            if this.draws_live(&ev.0) {
                this.follow_snapshot(window, cx);
                this.pulse.update(cx, |_, cx| cx.notify());
            }
        });
        let theme_change = cx.observe_window_appearance(window, |this, window, cx| {
            this.theme = theme(window);
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            // Behind a game, the drawings need not follow every frame of input.
            this.send(ToTray::Focused(window.is_window_active()), cx);
            // Drop the old gesture immediately on blur; never replay it on reactivation.
            this.touch_animation = crate::touch_animation::Animation::default();
            // GPUI tells of light and dark changing but not of the accent colour, which is
            // picked in Windows' settings: coming back from them makes the window active.
            let now = theme(window);
            if now.accent != this.theme.accent {
                crate::theme::accent_changed();
                this.theme = now;
            }
            cx.notify();
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut view = MainView {
            model,
            theme: theme(window),
            focus,
            scopes: Scopes {
                page: cx.focus_handle(),
                profile_menu: cx.focus_handle(),
                editor: cx.focus_handle(),
                report: cx.focus_handle(),
            },
            screen: Screen::Home,
            page: DevicePage::default(),
            installs: HashMap::new(),
            installed: HashMap::new(),
            ds3_unread: false,
            show_hidden: false,
            update: Default::default(),
            report: None,
            follow: None,
            aside: None,
            turn_off_field: None,
            brand: brand(window.scale_factor()),
            moving: false,
            touch_animation: crate::touch_animation::Animation::default(),
            drawings: HashMap::new(),
            pulse: cx.new(|_| Pulse),
            shown: (0, 0),
            _subscriptions: vec![observe, moved, theme_change, activation],
        };
        view.show_hidden = view.model.read(cx).demo && std::env::var_os("OPEN_CONTROLLER_DEMO_HIDDEN").is_some();
        view.read_installed(cx);
        view.watch_ds3(cx);
        // `--demo` with `OPEN_CONTROLLER_PAGE` set: the first example controller's page, an extra
        // button picked, for the screenshot of a controller's page. A slot's number or `d` and a
        // device's opens that controller's page instead, `settings` the settings, and
        // `OPEN_CONTROLLER_SECTION` (motion, sticks, triggers, touchpad, rumble, light, info) one of the
        // page's sections.
        let page = std::env::var("OPEN_CONTROLLER_PAGE").ok().filter(|_| view.model.read(cx).demo);
        if page.as_deref() == Some("settings") {
            view.settings(cx);
            return view;
        }
        let chosen = page.as_deref().map(|p| match p.strip_prefix('d') {
            Some(d) => d.parse().ok().map(PadKey::Device),
            None => p.parse().ok().filter(|&n| n != 1).map(PadKey::Slot),
        });
        match chosen {
            None => {}
            Some(Some(key)) => view.open(key, cx),
            Some(None) => {
                let key = PadKey::Slot(1);
                view.open(key, cx);
                if let Some(pad) = view.pad(key, cx) {
                    view.edit(&pad, open_controller_core::extras::LEFT_PADDLE1, cx);
                }
            }
        }
        let section = match std::env::var("OPEN_CONTROLLER_SECTION").as_deref() {
            Ok("motion") => Some(Section::Motion),
            Ok("triggers") => Some(Section::Triggers),
            Ok("touchpad") => Some(Section::Touchpad),
            Ok("sticks") => Some(Section::Sticks),
            Ok("rumble") => Some(Section::Rumble),
            Ok("light") => Some(Section::Light),
            Ok("info") => Some(Section::Info),
            _ => None,
        };
        if let Some(s) = section.filter(|_| page.is_some()) {
            view.show(s, cx);
        }
        view
    }

    pub fn pad(&self, key: PadKey, cx: &Context<Self>) -> Option<PadView> {
        self.model.read(cx).snapshot.pads.iter().find(|p| p.key == key).cloned()
    }

    /// The snapshot, shared: what is drawn borrows from it instead of copying a controller with
    /// all its profiles on every frame.
    fn snapshot(&self, cx: &Context<Self>) -> Arc<Snapshot> {
        self.model.read(cx).snapshot.clone()
    }

    /// The controller whose page is open, unless it left or another one took its key.
    fn page_pad<'a>(&self, snap: &'a Snapshot) -> Option<&'a PadView> {
        let Screen::Device(id) = &self.screen else { return None };
        id.find(snap)
    }

    /// Whether the screen shows what one of these controllers does: every tile on the home screen
    /// does, a controller's page and the report on one only theirs, the settings none.
    fn draws_live(&self, moved: &[PadKey]) -> bool {
        if self.report.as_ref().is_some_and(|r| moved.contains(&r.id.key)) {
            return true;
        }
        match &self.screen {
            Screen::Home => true,
            Screen::Device(id) => moved.contains(&id.key),
            Screen::Settings => false,
        }
    }

    /// Whether the page open is `key`'s.
    pub fn on_page(&self, key: PadKey) -> bool {
        matches!(&self.screen, Screen::Device(id) if id.key == key)
    }

    /// Whether something has the keyboard to itself, or keeps the controller's presses from
    /// changing what the page shows.
    pub fn busy(&self, window: &Window) -> bool {
        let p = &self.page;
        self.report.is_some()
            || p.custom.is_some()
            || p.naming.is_some()
            || p.profile_menu.as_ref().is_some_and(|m| m.renaming.is_some())
            || self.listening()
            || typing(window)
            || p.palette.as_ref().is_some_and(|p| p.dragging())
            || p.slide.as_ref().is_some_and(|s| s.dragging())
            || p.rings.dragging()
            || p.measuring.is_some()
    }

    /// Whether the next key pressed is taken as it is: one being recorded, or one taking a macro
    /// step's place.
    pub fn listening(&self) -> bool {
        self.page.editor.as_ref().is_some_and(|e| e.recording || e.replacing.is_some())
    }

    pub fn send(&self, req: ToTray, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.send(req, cx));
    }

    /// A new connection to the resident process knows nothing of the window: what it was told
    /// before is told again. The snapshot and the preferences come on their own.
    pub fn linked(&self, window: &Window, cx: &mut Context<Self>) {
        self.send(ToTray::Focused(window.is_window_active()), cx);
        let m = self.model.read(cx);
        if let Some(r) = &self.report {
            if !m.diagnosis.as_ref().is_some_and(|(k, _)| *k == r.id.key) {
                self.send(ToTray::Diagnose(r.id.key), cx);
            }
            self.send(ToTray::RawInput(Some(r.id.key)), cx);
        }
    }

    pub fn open(&mut self, key: PadKey, cx: &mut Context<Self>) {
        let snap = self.snapshot(cx);
        let pad = snap.pads.iter().find(|p| p.key == key);
        if self.aside.is_some() && self.aside.as_ref() != pad.map(|p| &p.guid) {
            self.put_back(cx);
        }
        self.screen = Screen::Device(PadId { key, store: pad.and_then(|p| p.store.clone()) });
        let rings = self.page.rings.carried();
        self.page = DevicePage { held: pad.map(|p| p.input.buttons).unwrap_or(0), rings, ..DevicePage::default() };
        self.shown.0 += 1;
        cx.notify();
    }

    pub fn home(&mut self, cx: &mut Context<Self>) {
        self.leave(Screen::Home, cx);
        cx.notify();
    }

    pub fn settings(&mut self, cx: &mut Context<Self>) {
        self.leave(Screen::Settings, cx);
        self.read_installed(cx);
        cx.notify();
    }

    /// Leaves the page open, if one is, for another screen.
    fn leave(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.put_back(cx);
        self.screen = screen;
        self.page = DevicePage { rings: self.page.rings.carried(), ..DevicePage::default() };
        self.follow = None;
        self.turn_off_field = None;
        self.shown.0 += 1;
    }

    pub fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.page.section != section {
            self.shown.1 += 1;
        }
        self.page.show(section);
        cx.notify();
    }

    /// Asks what is installed away from the interface thread: on Windows it walks the registry.
    pub fn read_installed(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async { requirements::installed() }).await;
            let _ = this.update(cx, |this, cx| {
                this.installed.extend(found);
                cx.notify();
            });
        })
        .detach();
    }

    /// Looks every few seconds for a DualShock 3 that Windows cannot read, for the home screen.
    fn watch_ds3(&mut self, cx: &mut Context<Self>) {
        if !cfg!(windows) {
            return;
        }
        let demo = self.model.read(cx).demo;
        cx.spawn(async move |this, cx| {
            loop {
                let found = cx.background_executor().spawn(async move { requirements::ds3_unread(demo) }).await;
                let gone = this
                    .update(cx, |this, cx| {
                        if this.ds3_unread != found {
                            this.ds3_unread = found;
                            cx.notify();
                        }
                    })
                    .is_err();
                if gone {
                    break;
                }
                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
            }
        })
        .detach();
    }

    /// Whether something keeps controllers from working fully, for the dot on the settings
    /// button and the banner on the home screen.
    pub fn needs_attention(&self, cx: &Context<Self>) -> bool {
        let m = self.model.read(cx);
        let s = &m.snapshot;
        let off = matches!(m.connection, Connection::Lost | Connection::Down);
        off || m.other_version.is_some() || requirements::attention(s, m.text()).is_some()
    }

    /// Downloads and runs a driver's installer, away from the interface thread.
    pub fn install(&mut self, c: Component, silent: bool, cx: &mut Context<Self>) {
        self.run_setup(c, move |dir| requirements::install(c, dir, silent), cx);
    }

    /// `setup` with the folder for downloads, away from the interface thread, one at a time per
    /// driver.
    pub fn run_setup(
        &mut self,
        c: Component,
        setup: impl FnOnce(&std::path::Path) -> Result<Outcome, requirements::Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.installs.get(&c) == Some(&Install::Running) {
            return;
        }
        self.installs.insert(c, Install::Running);
        cx.notify();
        let dir = std::env::temp_dir().join("open-controller-setup");
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { setup(&dir) }).await;
            let _ = this.update(cx, |this, cx| {
                // VIIPER, chosen but missing something, is tried again with what was installed.
                // Not when it already works: choosing it again reconnects it, and games would see
                // every controller leave and come back.
                let model = this.model.read(cx);
                let driver = model.prefs.virtual_driver;
                let working = matches!(model.snapshot.viiper, open_controller_core::Driver::Ready { .. });
                if result.is_ok() && driver == VirtualDriver::Viiper && !working {
                    this.send(ToTray::SetPref(open_controller_core::ipc::Pref::VirtualDriver(driver)), cx);
                }
                this.settled(c, &result, cx);
                this.installs.insert(
                    c,
                    match result {
                        Ok(o) => Install::Done(o),
                        Err(e) => Install::Failed(e),
                    },
                );
                this.read_installed(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Changes the open controller's profiles, kept as they were for Undo. Whether it is a step
    /// of its own, which Undo takes back.
    pub fn edit_profiles(&mut self, pad: &PadView, edit: Edit, cx: &mut Context<Self>) -> bool {
        // A controller games read directly keeps a name and nothing else.
        let name_only = matches!(edit, Edit::Name(_)).then(|| pad.name_store.clone()).flatten();
        let Some(store) = pad.store.clone().or(name_only) else { return false };
        if self.page.history.as_ref().is_none_or(|(s, _)| *s != store) {
            self.page.history = Some((store.clone(), History::default()));
        }
        let step = self.page.history.as_mut().is_some_and(|(_, h)| h.record(&pad.profiles, &edit, Instant::now()));
        // Its Undo would now take back this edit instead.
        self.page.undo_chip = None;
        self.send(ToTray::Edit { store, edit }, cx);
        step
    }

    /// Takes back the last edit of the open controller's profiles. The button being assigned is
    /// shown again as it is now.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Screen::Device(PadId { key, store: Some(store) }) = self.screen.clone() else { return };
        let Some(edit) = self.page.history.as_mut().filter(|(s, _)| *s == store).and_then(|(_, h)| h.undo()) else { return };
        self.page.undo_chip = None;
        self.send(ToTray::Edit { store, edit }, cx);
        if let Some(button) = self.page.editor.take().map(|e| e.button)
            && let Some(pad) = self.pad(key, cx)
        {
            self.edit(&pad, button, cx);
        }
        cx.notify();
    }

    /// Opens the editor for `button`, on the tab of what it does now.
    pub fn edit(&mut self, pad: &PadView, button: u8, cx: &mut Context<Self>) {
        if self.page.editor.as_ref().is_some_and(|e| e.button == button) {
            self.page.editor = None;
        } else {
            let current = pad.profiles.active().bindings.get(&button);
            let keys_only = crate::detail::native(pad);
            let tab = match current {
                None if keys_only => Tab::Key,
                None if open_controller_core::binding::is_normal(button) => Tab::Nothing,
                Some(Action::Xbox(_) | Action::Combo(_) | Action::Repeat(_)) | None => Tab::Xbox,
                Some(Action::Keys(_)) => Tab::Key,
                Some(Action::Macro(_)) => Tab::Macro,
                Some(Action::Off) => Tab::Off,
                Some(Action::NextProfile | Action::PreviousProfile) => Tab::Profile,
            };
            let steps = match current {
                Some(Action::Macro(s)) => s.clone(),
                _ => Vec::new(),
            };
            let several = current.and_then(|a| a.xbox().or(a.repeated())).is_some_and(|b| b.len() > 1);
            let repeat = matches!(current, Some(Action::Repeat(_)));
            self.page.editor = Some(Editor {
                button,
                tab,
                recording: false,
                steps,
                last_key: None,
                holding: 0,
                peak: 0,
                other_keys: false,
                several,
                repeat,
                xbox_held: None,
                replacing: None,
            });
        }
        self.page.undo_chip = None;
        self.page.back = None;
        cx.notify();
    }

    pub fn bind(&mut self, pad: &PadView, button: u8, action: Option<Action>, cx: &mut Context<Self>) {
        self.edit_profiles(pad, Edit::Bind { button, action }, cx);
    }

    /// Keeps the screen in step with the controllers: a controller that left closes its page,
    /// and pressing one of its extra buttons picks that button.
    fn follow_snapshot(&mut self, window: &Window, cx: &mut Context<Self>) {
        let snap = self.snapshot(cx);
        if let Some(r) = self.report.as_mut() {
            // The controller the report is on, not another one that took its key: that one
            // counts as gone.
            if let Some(p) = r.id.find(&snap) {
                r.observe(p);
            }
            // The dialog stays over the page, which is kept as it is meanwhile.
            return;
        }
        // Mapped, or unmapped again, a controller comes back under another key.
        if self.follow(cx) {
            return;
        }
        if !matches!(self.screen, Screen::Device(..)) {
            return;
        }
        let Some(pad) = self.page_pad(&snap) else {
            self.home(cx);
            return;
        };
        if let Some(m) = self.page.measuring.as_mut().filter(|m| m.id.is(pad)) {
            m.sample(&pad.input);
        }
        self.feed_learning(pad);
        self.record_xbox(pad, cx);
        let held = pad.input.buttons;
        let newly = held & !self.page.held;
        let pressed = newly & self.pickable(pad);
        self.page.held = held;
        if let Some(button) = followed_press(self.page.section, pad.profile().lab.touch.mode, pressed)
            && !self.busy(window)
        {
            if self.page.section != Section::Buttons {
                self.show(Section::Buttons, cx);
            }
            if self.page.editor.as_ref().is_none_or(|e| e.button != button) {
                self.edit(pad, button, cx);
            }
        }
        // A button pressed on the back turns the drawing over, and one on the front turns it back.
        if let Some(back) = crate::art::side_pressed(pad, newly)
            && self.page.back != Some(back)
        {
            self.page.back = Some(back);
            cx.notify();
        }
    }

    /// The buttons whose press opens their editor: the extra ones, and while "All buttons" is open
    /// on the Buttons section, the ones every gamepad has. Pressed only to try them, those would
    /// open an editor at every press.
    fn pickable(&self, pad: &PadView) -> u64 {
        let all_open = self.page.section == Section::Buttons
            && crate::detail::remappable(pad)
            && self.page.all_buttons.unwrap_or_else(|| binding::remaps_normal(pad.bindings()));
        let normal = if all_open { binding::NORMAL.iter().fold(0u64, |m, &b| m | 1 << b) } else { 0 };
        extras_mask(pad) | normal
    }

    /// While a macro records, the Xbox buttons the controller presses are steps of it, the ones
    /// pressed together one step. Only where games see a virtual controller, which a macro can
    /// press buttons on.
    fn record_xbox(&mut self, pad: &PadView, cx: &mut Context<Self>) {
        let Some(e) = self.page.editor.as_mut().filter(|e| e.recording && e.tab == Tab::Macro) else { return };
        if !crate::detail::remappable(pad) {
            return;
        }
        let held = binding::xbox_pressed(&pad.profiles.active().bindings, &pad.input);
        let pressed = held.without(e.xbox_held.unwrap_or(held));
        e.xbox_held = Some(held);
        if !pressed.is_empty() && e.record(Step::Xbox(pressed), Instant::now()) {
            let (button, steps) = (e.button, e.steps.clone());
            self.bind(pad, button, Some(Action::Macro(steps)), cx);
            cx.notify();
        }
    }

    /// Escape with the focus outside every scope of its own: the report, then what the screen
    /// shows.
    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.report.is_some() {
            return self.close_report(window, cx);
        }
        match self.screen {
            Screen::Device(..) => self.cancel_page(window, cx),
            Screen::Settings => self.home(cx),
            Screen::Home => cx.propagate(),
        }
    }

    /// Escape on a controller's page: a box being typed in keeps its value as it was, a key being
    /// listened for is let go, then the profile menu, the button editor and the page close, in
    /// that order.
    pub fn cancel_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = &self.page;
        if p.custom.is_some() {
            self.close_custom(window, cx);
        } else if p.naming.is_some() {
            self.stop_naming(window, cx);
        } else if p.profile_menu.as_ref().is_some_and(|m| m.renaming.is_some()) {
            self.stop_renaming(window, cx);
        } else if typing(window) {
            self.focus.focus(window, cx);
        } else if self.listening() || p.profile_menu.is_none() && p.editor.is_some() {
            self.cancel_editor(window, cx);
        } else if p.profile_menu.is_some() {
            self.cancel_profile_menu(window, cx);
        } else {
            // Through `home`, so a measurement under way stops with the page.
            self.home(cx);
        }
    }

    /// Escape in the button editor: stops listening for a key, or closes it.
    pub fn cancel_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.page.editor.as_mut() else { return cx.propagate() };
        if e.replacing.take().is_none() && !std::mem::take(&mut e.recording) {
            self.page.editor = None;
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Escape in the profile menu: leaves a name being typed as it was, or closes the menu.
    pub fn cancel_profile_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.profile_menu.as_ref().is_some_and(|m| m.renaming.is_some()) {
            return self.stop_renaming(window, cx);
        }
        if self.page.profile_menu.take().is_none() {
            return cx.propagate();
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Tab and Shift+Tab: the next or the previous control, within the report while it is open.
    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.report.is_some() {
            focus_within(&self.scopes.report, back, window, cx);
        } else if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        cx.notify();
    }

    /// While a key is listened for, every key goes to it, before a focused button or binding can
    /// take it, except while a text box has the keyboard. Escape stops listening, as [`Cancel`].
    fn listen(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.listening() || self.report.is_some() || typing(window) {
            return;
        }
        let Screen::Device(PadId { key: pad_key, .. }) = self.screen else { return };
        cx.stop_propagation();
        if ev.is_held {
            return;
        }
        // A key pressed with the modifiers held: those are not a key of their own.
        if let Some(e) = self.page.editor.as_mut() {
            e.peak = 0;
        }
        match keys::chord(&ev.keystroke) {
            Some(chord) => self.take_chord(pad_key, chord, cx),
            None => cx.notify(),
        }
    }

    /// A key or shortcut heard while listening: a macro's key step being changed takes it, or
    /// the recording does.
    fn take_chord(&mut self, pad_key: PadKey, chord: Chord, cx: &mut Context<Self>) {
        if let Some(e) = self.page.editor.as_mut().filter(|e| e.replacing.is_some()) {
            if let Some(step) = e.replacing.take().and_then(|i| e.steps.get_mut(i)) {
                *step = Step::Keys(chord);
                let (button, steps) = (e.button, e.steps.clone());
                if let Some(pad) = self.pad(pad_key, cx) {
                    self.bind(&pad, button, Some(Action::Macro(steps)), cx);
                }
            }
            cx.notify();
            return;
        }
        let Some(e) = self.page.editor.as_mut().filter(|e| e.recording) else { return };
        let button = e.button;
        let action = match e.tab {
            Tab::Key => {
                e.recording = false;
                Action::Keys(chord)
            }
            _ => {
                if !e.record(Step::Keys(chord), Instant::now()) {
                    cx.notify();
                    return;
                }
                Action::Macro(e.steps.clone())
            }
        };
        if let Some(pad) = self.pad(pad_key, cx) {
            self.bind(&pad, button, Some(action), cx);
        }
        cx.notify();
    }

    fn modifiers_changed(&mut self, ev: &ModifiersChangedEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.listening() || self.report.is_some() || typing(window) {
            return;
        }
        let Screen::Device(PadId { key: pad_key, .. }) = self.screen else { return };
        let Some(e) = self.page.editor.as_mut() else { return };
        let held = keys::mods(&ev.modifiers);
        e.holding = held;
        // Win opens the Start menu, which takes the keyboard before it is let go of; it is among
        // the keys picked from a list instead.
        e.peak |= held & !binding::modifier::WIN;
        // Let go of with no other key pressed meanwhile: the modifiers are the key.
        if held == 0 && e.peak != 0 {
            let mods = std::mem::take(&mut e.peak);
            self.take_chord(pad_key, Chord { mods, key: 0 }, cx);
        }
        cx.notify();
    }

    /// The bar across the top: where you are, and the way to the settings.
    fn top_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let text = self.model.read(cx).text();
        let framed = crate::frame::custom_title_bar(window);
        let attention = self.needs_attention(cx);
        let on_settings = self.screen == Screen::Settings;
        let mark = img(self.brand.1.clone()).size(px(BRAND)).flex_none();
        let home = div()
            .id("brand")
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .py(px(4.))
            .rounded(px(radius::CONTROL))
            .cursor_pointer()
            .hover(move |s| s.bg(t.control))
            .reach(Role::Button, text.a11y.home, &t)
            .on_click(cx.listener(|this, _, _, cx| this.home(cx)))
            .when(framed, |d| d.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
            .child(mark)
            .child(strong("OpenController", t.text))
            // Left out of the screenshots, so a release needs no new ones.
            .when(std::env::var_os("OPEN_CONTROLLER_NO_VERSION").is_none(), |d| {
                d.child(caption(concat!("v", env!("CARGO_PKG_VERSION")), t.text2))
            });
        let gear =
            div()
                .relative()
                .child(icon_button("settings", glyph::SETTINGS, text.settings, &t).when(on_settings, |d| d.bg(t.control)).on_click(
                    cx.listener(|this, _, _, cx| if this.screen == Screen::Settings { this.home(cx) } else { this.settings(cx) }),
                ))
                .when(attention, |d| d.child(div().absolute().top(px(6.)).right(px(6.)).size(px(8.)).rounded_full().bg(t.caution)))
                .when(framed, |d| d.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()));
        let bar = div().flex().flex_none().justify_center().h(px(56.)).border_b_1().border_color(t.stroke);
        let row = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .when(!cfg!(windows), |d| d.max_w(px(layout::MAX_W)))
            // The brand's own padding and the gear's hit area sit in the gutter.
            .px(px(layout::GUTTER - 6.))
            .child(home)
            .when(cfg!(windows), |d| d.child(div().flex_1().h_full().window_control_area(gpui::WindowControlArea::Drag)))
            .child(gear);
        self.title_bar(bar, row, window, cx).into_any_element()
    }
}

/// Draws nothing: notified, it has the window drawn again, as live input needs, without the
/// window's observers hearing of it.
struct Pulse;

impl Render for Pulse {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// A newly pressed button can select its editor, unless a tool owns the gesture.
fn followed_press(section: Section, touch: open_controller_core::lab::TouchMode, mut pressed: u64) -> Option<u8> {
    // Where the controller is tried out live, a press is part of the trial. A touchpad mouse
    // gesture must not open the mapper either.
    if matches!(section, Section::Motion | Section::Triggers | Section::Touchpad) {
        return None;
    }
    if touch != open_controller_core::lab::TouchMode::Off {
        use open_controller_core::extras::{TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO, TOUCHPAD};
        for button in [TOUCHPAD, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO] {
            pressed &= !(1u64 << button);
        }
    }
    (pressed != 0).then(|| pressed.trailing_zeros() as u8)
}

/// The extra buttons of a controller, excluding indexes outside its 64-bit state.
fn extras_mask(pad: &PadView) -> u64 {
    pad.extras.iter().fold(0u64, |m, &b| m | 1u64.checked_shl(u32::from(b)).unwrap_or(0))
}

/// The small icon for the window's `scale`. GPUI rasterizes an SVG image at twice its own size
/// whatever the scale, and this one is 16 by 16, blurry above 100%: given a size, it comes out
/// with one pixel for each of the screen's.
fn brand(scale: f32) -> (f32, Arc<Image>) {
    let side = BRAND * scale / 2.;
    let svg = include_str!("../../../assets/icon-small.svg").replacen("<svg ", &format!("<svg width=\"{side}\" height=\"{side}\" "), 1);
    (scale, Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())))
}

/// How big the icon is in the bar on top.
const BRAND: f32 = 28.;

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        if self.brand.0 != window.scale_factor() {
            self.brand = brand(window.scale_factor());
        }
        let max_w = if self.screen == Screen::Settings { layout::SETTINGS_W } else { layout::MAX_W };
        let snap = self.snapshot(cx);
        let content: AnyElement = match self.screen {
            Screen::Home => self.render_home(window, cx),
            Screen::Settings => self.render_settings(window, cx),
            Screen::Device(..) => match self.page_pad(&snap) {
                Some(pad) => div()
                    .key_context(PAGE)
                    .track_focus(&self.scopes.page)
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel_page(window, cx)))
                    .child(self.render_device(pad, cx))
                    .into_any_element(),
                None => self.render_home(window, cx),
            },
        };
        let report = self.render_report(cx);
        let mut context = KeyContext::new_with_defaults();
        context.add(ROOT);
        if self.listening() {
            context.add(LISTENING);
        }
        let page = div()
            .id("root")
            .relative()
            .key_context(context)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.tab(false, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrev, window, cx| this.tab(true, window, cx)))
            .on_action(cx.listener(|this, _: &Undo, window, cx| {
                // A text box keeps its own Ctrl+Z.
                let lights = match &this.screen {
                    Screen::Device(id) if this.page.section == Section::Light => Some(id.key),
                    _ => None,
                };
                if !typing(window) && !lights.is_some_and(|key| this.undo_rings(key, cx)) {
                    this.undo(cx);
                }
            }))
            .capture_key_down(cx.listener(Self::listen))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.base)
            .text_color(t.text)
            .font_family(FONT)
            .child(self.top_bar(window, cx))
            .children(self.update_bar(cx))
            // At least as tall as the window, so a page can put something in the middle of it.
            .child(
                div().id("scroll").flex_1().min_h(px(0.)).overflow_y_scroll().child(
                    div().flex().flex_col().items_center().w_full().min_h_full().child(crate::motion::enter(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .w_full()
                            .max_w(px(max_w))
                            .px(px(layout::GUTTER))
                            .pt(px(28.))
                            .pb(px(40.))
                            .child(content),
                        ("screen", self.shown.0),
                    )),
                ),
            )
            .children(report)
            .child(self.pulse.clone());
        crate::frame::frame(page.into_any_element(), &t, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::binding::{Chord, XboxButton};
    use std::time::Duration;

    #[test]
    fn live_sections_and_touch_mouse_do_not_automatically_open_the_button_mapper() {
        use open_controller_core::extras::{RIGHT_PADDLE1, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO, TOUCHPAD};
        use open_controller_core::lab::TouchMode;
        for section in [Section::Motion, Section::Triggers, Section::Touchpad] {
            for button in [TOUCHPAD, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO, RIGHT_PADDLE1] {
                assert_eq!(followed_press(section, TouchMode::Off, 1u64 << button), None);
            }
        }
        for mode in [TouchMode::Mouse, TouchMode::Trackball] {
            for button in [TOUCHPAD, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO] {
                assert_eq!(followed_press(Section::Buttons, mode, 1u64 << button), None);
            }
            assert_eq!(followed_press(Section::Info, mode, (1u64 << TOUCHPAD) | (1u64 << RIGHT_PADDLE1)), Some(RIGHT_PADDLE1));
        }
        assert_eq!(followed_press(Section::Info, TouchMode::Off, 1u64 << TOUCHPAD), Some(TOUCHPAD));
    }

    fn editor() -> Editor {
        Editor {
            button: 16,
            tab: Tab::Macro,
            recording: true,
            steps: Vec::new(),
            last_key: None,
            holding: 0,
            peak: 0,
            other_keys: false,
            several: false,
            repeat: false,
            xbox_held: None,
            replacing: None,
        }
    }

    #[test]
    fn a_recorded_pause_leaves_out_the_time_a_tap_takes() {
        let (a, key) = (Step::Xbox(Buttons::of(&[XboxButton::A])), Step::Keys(Chord { mods: 0, key: 0x41 }));
        let mut e = editor();
        let t = Instant::now();
        assert!(e.record(a, t));
        assert!(e.record(a, t + Duration::from_millis(120)), "a quick second tap");
        assert!(e.record(key, t + Duration::from_millis(520)));
        assert!(e.record(key, t + Duration::from_millis(720)));
        let tap = 2 * u64::from(binding::XBOX_TAP_MS);
        let waits: Vec<u16> = e.steps.iter().filter_map(|s| if let Step::Wait(ms) = s { Some(*ms) } else { None }).collect();
        assert_eq!(waits, [(400 - tap) as u16, 200], "only the pause after A is shortened by its tap");
        assert_eq!(e.steps.len(), 6);
    }

    #[test]
    fn recording_stops_when_the_macro_is_full() {
        let mut e = editor();
        let t = Instant::now();
        let a = Step::Xbox(Buttons::of(&[XboxButton::A]));
        let mut added = 0;
        while e.recording {
            assert!(e.record(a, t));
            added += 1;
        }
        assert_eq!(added, binding::MAX_STEPS - 1);
        e.recording = true;
        assert!(e.record(a, t), "one step of room left");
        assert!(!e.record(a, t) && !e.recording, "full");
    }
}
