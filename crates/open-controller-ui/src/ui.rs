//! The window: a bar on top, and under it one of three screens: every controller as a tile, one
//! controller with its buttons, light and details, or the settings with what Windows needs.

use crate::keys;
use crate::requirements::{self, Component, Outcome};
use crate::theme::{FONT, Theme, icon as glyph, layout, radius};
use crate::widgets::{caption, icon_button, strong};
use crate::{Connection, Model, Moved};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Image, ImageFormat, InteractiveElement, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, WindowAppearance,
    div, img, px,
};
use open_controller_core::binding::{self, Action, Buttons, Step};
use open_controller_core::ipc::ToTray;
use open_controller_core::platform::VirtualDriver;
use open_controller_core::profile::Edit;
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

/// What has the keyboard to itself, or keeps a press on the controller from changing what the
/// page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    None,
    Report,
    /// A stick setting's value being typed.
    Custom,
    /// The controller's name being typed.
    Naming,
    /// A profile's name being typed.
    Renaming,
    /// The colour or a Lab value being typed.
    Typing,
    /// A macro's key step being changed: the next key takes its place.
    Replacing,
    /// Listening for keys, and on the Macro tab for the controller's Xbox buttons.
    Recording,
    Measuring,
    /// The colour palette being dragged.
    Dragging,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    Lab,
    #[default]
    Buttons,
    Motion,
    Sticks,
    Light,
    Info,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Xbox,
    Key,
    Macro,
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
    /// The assignments "Restore defaults" just cleared, and when, while Undo can bring them back.
    pub reset_undo: Option<(PadKey, open_controller_core::binding::Bindings, std::time::Instant)>,
    /// The profile menu, while it is open.
    pub profile_menu: Option<crate::detail::ProfileMenu>,
    /// The side of the controller its drawing shows, when picked with the button on it: `None`
    /// follows the button being assigned, the back for one on the back.
    pub back: Option<bool>,
    /// The box the open controller's name is typed into, while it is being named.
    pub naming: Option<(gpui::Entity<crate::text_field::TextField>, gpui::Subscription)>,
    /// Whether the gyro's custom acceleration was picked (it stays picked when its values match a
    /// preset).
    pub gyro_custom: bool,
    /// Whether the list of every button is open; `None` until opened or closed, when it is open if a
    /// button already does something else.
    pub all_buttons: Option<bool>,
    /// The box a stick setting's value is being typed into.
    pub custom: Option<crate::sticks::Custom>,
    /// The open controller's sticks being measured, or the outcome of the last time.
    pub measuring: Option<crate::sticks::Measuring>,
    pub color_input: Option<crate::detail::ColorInput>,
    pub palette: Option<crate::palette::Palette>,
    pub lab_tab: u8,
    pub lab_numbers: HashMap<&'static str, crate::lab::Number>,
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
            ..DevicePage::default()
        };
    }
}

/// Where installing a driver from the settings stands.
#[derive(Clone, PartialEq, Eq)]
pub enum Install {
    Running,
    Done(Outcome),
    Failed(String),
}

pub struct MainView {
    pub model: Entity<Model>,
    pub theme: Theme,
    pub focus: FocusHandle,
    pub screen: Screen,
    /// What the controller's page holds, while one is open.
    pub page: DevicePage,
    pub installs: HashMap<Component, Install>,
    /// What Programs and Features says is installed, read when the settings open.
    pub installed: HashMap<Component, Option<String>>,
    /// A DualShock 3 is plugged in that Windows cannot read without DsHidMini.
    pub ds3_unread: bool,
    /// Whether a newer version is out, and what is being done about it.
    pub update: crate::updates::Update,
    /// The report on a controller, while its dialog is open.
    pub report: Option<crate::report::Report>,
    /// A controller whose page opens once it comes back under another key, mapped or unmapped.
    pub follow: Option<crate::learn::Follow>,
    /// The app's icon, in its version drawn for small sizes, for the bar on top, made for the
    /// window's scale.
    brand: (f32, Arc<Image>),
    /// The bar on top was pressed where the window draws its own frame: moving the mouse now
    /// moves the window.
    pub moving: bool,
    pub touch_animation: crate::touch_animation::Animation,
    /// Counts the screens and sections shown, so what takes another's place plays its entrance.
    pub shown: (usize, usize),
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> MainView {
        let observe = cx.observe_in(&model, window, |this, _, window, cx| {
            this.maybe_check_updates(cx);
            this.follow_snapshot(window, cx);
            cx.notify();
        });
        let moved = cx.subscribe_in(&model, window, |this, _, ev: &Moved, window, cx| {
            if this.draws_live(&ev.0) {
                this.follow_snapshot(window, cx);
                cx.notify();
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
            screen: Screen::Home,
            page: DevicePage::default(),
            installs: HashMap::new(),
            installed: HashMap::new(),
            ds3_unread: false,
            update: Default::default(),
            report: None,
            follow: None,
            brand: brand(window.scale_factor()),
            moving: false,
            touch_animation: crate::touch_animation::Animation::default(),
            shown: (0, 0),
            _subscriptions: vec![observe, moved, theme_change, activation],
        };
        view.read_installed(cx);
        view.watch_ds3(cx);
        // `--demo` with `OPEN_CONTROLLER_PAGE` set: the first example controller's page, an extra
        // button picked, for the screenshot of a controller's page. A slot's number or `d` and a
        // device's opens that controller's page instead, `settings` the settings, and
        // `OPEN_CONTROLLER_SECTION` (lab, motion, sticks, light, info) one of the page's sections.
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
            Ok("lab") => Some(Section::Lab),
            Ok("motion") => Some(Section::Motion),
            Ok("sticks") => Some(Section::Sticks),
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

    /// What has the keyboard to itself, or keeps the controller's presses from changing the page.
    pub fn modal(&self, window: &Window, cx: &App) -> Modal {
        let p = &self.page;
        let focused = |f: &Entity<crate::text_field::TextField>| f.focus_handle(cx).is_focused(window);
        if self.report.is_some() {
            Modal::Report
        } else if p.custom.is_some() {
            Modal::Custom
        } else if p.naming.is_some() {
            Modal::Naming
        } else if p.profile_menu.as_ref().is_some_and(|m| m.renaming.is_some()) {
            Modal::Renaming
        } else if p.editor.as_ref().is_some_and(|e| e.replacing.is_some()) {
            Modal::Replacing
        } else if p.editor.as_ref().is_some_and(|e| e.recording) {
            Modal::Recording
        } else if p.color_input.as_ref().is_some_and(|c| focused(c.field())) || p.lab_numbers.values().any(|n| focused(n.field())) {
            Modal::Typing
        } else if p.palette.as_ref().is_some_and(|p| p.dragging()) {
            Modal::Dragging
        } else if p.measuring.is_some() {
            Modal::Measuring
        } else {
            Modal::None
        }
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
        self.screen = Screen::Device(PadId { key, store: pad.and_then(|p| p.store.clone()) });
        self.page = DevicePage { held: pad.map(|p| p.input.buttons).unwrap_or(0), ..DevicePage::default() };
        self.shown.0 += 1;
        cx.notify();
    }

    pub fn home(&mut self, cx: &mut Context<Self>) {
        self.leave(Screen::Home);
        cx.notify();
    }

    pub fn settings(&mut self, cx: &mut Context<Self>) {
        self.leave(Screen::Settings);
        self.read_installed(cx);
        cx.notify();
    }

    /// Leaves the page open, if one is, for another screen.
    fn leave(&mut self, screen: Screen) {
        self.screen = screen;
        self.page = DevicePage::default();
        self.follow = None;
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
        setup: impl FnOnce(&std::path::Path) -> Result<Outcome, String> + Send + 'static,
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

    /// Changes the open controller's profiles.
    pub fn edit_profiles(&self, pad: &PadView, edit: Edit, cx: &mut Context<Self>) {
        if let Some(store) = pad.store.clone() {
            self.send(ToTray::Edit { store, edit }, cx);
        }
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
                other_keys: false,
                several,
                repeat,
                xbox_held: None,
                replacing: None,
            });
        }
        self.page.reset_undo = None;
        self.page.back = None;
        cx.notify();
    }

    pub fn bind(&self, pad: &PadView, button: u8, action: Option<Action>, cx: &mut Context<Self>) {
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
        let pressed = held & !self.page.held & self.pickable(pad);
        self.page.held = held;
        if let Some(button) = followed_press(self.page.section, pad.profile().lab.touch.mode, pressed)
            && self.modal(window, cx) == Modal::None
        {
            if self.page.section != Section::Buttons {
                self.show(Section::Buttons, cx);
            }
            if self.page.editor.as_ref().is_none_or(|e| e.button != button) {
                self.edit(pad, button, cx);
            }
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

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let escape = key == "escape";
        let modal = self.modal(window, cx);
        match modal {
            Modal::Report => {
                if escape {
                    self.close_report(window, cx);
                } else if key == "tab" {
                    // Handled here, so a multi-line field does not take it as a tab character.
                    cx.stop_propagation();
                    self.report_tab(ev.keystroke.modifiers.shift, window, cx);
                }
                return;
            }
            // The box takes the typing, and Enter; Escape leaves the value as it was.
            Modal::Custom | Modal::Naming | Modal::Renaming | Modal::Typing => {
                if escape {
                    cx.stop_propagation();
                    match modal {
                        Modal::Custom => self.close_custom(window, cx),
                        Modal::Naming => self.stop_naming(window, cx),
                        Modal::Renaming => self.stop_renaming(window, cx),
                        _ => self.focus.focus(window, cx),
                    }
                }
                return;
            }
            Modal::Replacing | Modal::Recording | Modal::Measuring | Modal::Dragging | Modal::None => {}
        }
        let Screen::Device(PadId { key: pad_key, .. }) = self.screen else {
            if escape && self.screen == Screen::Settings {
                self.home(cx);
            }
            return;
        };
        // A macro's key step being changed takes the next key; Escape leaves it as it was.
        if let Some(e) = self.page.editor.as_mut().filter(|e| e.replacing.is_some()) {
            cx.stop_propagation();
            if escape {
                e.replacing = None;
            } else if !ev.is_held
                && let Some(chord) = keys::chord(&ev.keystroke)
                && let Some(step) = e.replacing.take().and_then(|i| e.steps.get_mut(i))
            {
                *step = Step::Keys(chord);
                let (button, steps) = (e.button, e.steps.clone());
                if let Some(pad) = self.pad(pad_key, cx) {
                    self.bind(&pad, button, Some(Action::Macro(steps)), cx);
                }
            }
            cx.notify();
            return;
        }
        let Some(e) = self.page.editor.as_mut().filter(|e| e.recording) else {
            if escape {
                if self.page.profile_menu.is_some() {
                    self.page.profile_menu = None;
                } else if self.page.editor.is_some() {
                    self.page.editor = None;
                } else {
                    // Through `home`, so a measurement under way stops with the page.
                    self.home(cx);
                }
                cx.notify();
            }
            return;
        };
        cx.stop_propagation();
        if escape || ev.is_held {
            e.recording = !escape && e.recording;
            cx.notify();
            return;
        }
        let Some(chord) = keys::chord(&ev.keystroke) else { return };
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

    fn modifiers_changed(&mut self, ev: &ModifiersChangedEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.page.editor.as_mut().filter(|e| e.recording) {
            e.holding = keys::mods(&ev.modifiers);
            cx.notify();
        }
    }

    /// The bar across the top: where you are, and the way to the settings.
    fn top_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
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
                .child(icon_button("settings", glyph::SETTINGS, &t).when(on_settings, |d| d.bg(t.control)).on_click(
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

/// A newly pressed button can select its editor, unless a tool owns the gesture.
fn followed_press(section: Section, touch: open_controller_core::lab::TouchMode, mut pressed: u64) -> Option<u8> {
    // Tools have their own live input. A touchpad mouse gesture must not open the mapper.
    if section == Section::Lab {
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
                Some(pad) => self.render_device(pad, window, cx),
                None => self.render_home(window, cx),
            },
        };
        let report = self.render_report(cx);
        let page = div()
            .id("root")
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.base)
            .text_color(t.text)
            .font_family(FONT)
            .child(self.top_bar(window, cx))
            .children(self.update_bar(cx))
            .child(div().id("scroll").flex_1().min_h(px(0.)).overflow_y_scroll().child(div().flex().justify_center().w_full().child(
                crate::motion::enter(
                    div().w_full().max_w(px(max_w)).px(px(layout::GUTTER)).pt(px(28.)).pb(px(40.)).child(content),
                    ("screen", self.shown.0),
                ),
            )))
            .children(report);
        crate::frame::frame(page.into_any_element(), &t, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::binding::{Chord, XboxButton};
    use std::time::Duration;

    #[test]
    fn lab_and_touch_mouse_do_not_automatically_open_the_button_mapper() {
        use open_controller_core::extras::{RIGHT_PADDLE1, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO, TOUCHPAD};
        use open_controller_core::lab::TouchMode;
        for button in [TOUCHPAD, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO, RIGHT_PADDLE1] {
            assert_eq!(followed_press(Section::Lab, TouchMode::Off, 1u64 << button), None);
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
