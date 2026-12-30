//! One controller: a header with its profiles, and a rail of what can be set for it, a section
//! per control. Buttons, with the drawing and its extra buttons and what each does; Motion (in
//! `tuning.rs`) and Sticks (in `sticks.rs`); Triggers and Touchpad (in `lab.rs`); Light, for
//! controllers with a light bar SDL can colour; Information, what it is and what games see. The
//! experimental tools sit in the section of the control they work with.

use crate::art;
use crate::home::{banner, links, power, status};
use crate::keys;
use crate::report;
use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::{Theme, icon as glyph, radius};
use crate::ui::{MainView, Section, Tab, Undone};
use crate::widgets::Reach;
use crate::widgets::{
    Kind, body, button, caption, card, chip, display, group, icon, icon_button, keycap, labelled, row, segmented, stage, strong, switch,
    title, with_tip,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px, rgb,
};
use open_controller_core::binding::{self, Action, Buttons, Chord, Step, XboxButton};
use open_controller_core::device::{Brand, Form, Power};
use open_controller_core::extras::{self, Art, Family, HANDHELD, Hint};
use open_controller_core::handheld;
use open_controller_core::i18n::{Text, fill};
use open_controller_core::ipc::ToTray;
use open_controller_core::keyboard;
use open_controller_core::models;
use open_controller_core::number;
use open_controller_core::profile::{self, Edit, Light, MAX_PROFILES, Output};
use open_controller_core::rating::Rating;
use open_controller_core::{Driver, PadKey, PadView, Role};

/// Colours offered for the light bar.
pub const SWATCHES: [[u8; 3]; 12] = [
    [255, 0, 0],
    [255, 80, 0],
    [255, 170, 0],
    [255, 240, 0],
    [120, 255, 0],
    [0, 255, 60],
    [0, 255, 200],
    [0, 170, 255],
    [0, 60, 255],
    [120, 0, 255],
    [255, 0, 200],
    [255, 255, 255],
];

/// Where the button is or what it is: "Back left", "Touchpad click".
pub fn place_name(text: &Text, pad: &PadView, b: u8) -> String {
    let (family, art) = (pad.family, pad.art);
    match extras::kind(family, art, b) {
        // A flight stick's buttons past the gamepad's are on its base.
        extras::Kind::Share if pad.form == Form::FlightStick => text.on_base.into(),
        extras::Kind::BackLeft => text.back_left.into(),
        extras::Kind::BackRight => text.back_right.into(),
        extras::Kind::BackLeft2 => text.back_left2.into(),
        extras::Kind::BackRight2 => text.back_right2.into(),
        extras::Kind::Touchpad => text.touchpad_click.into(),
        extras::Kind::TrackpadLeft => text.trackpad_left.into(),
        extras::Kind::TrackpadRight => text.trackpad_right.into(),
        extras::Kind::StickTouchLeft => text.stick_touch_left.into(),
        extras::Kind::StickTouchRight => text.stick_touch_right.into(),
        extras::Kind::TriggerClickLeft => text.trigger_click_left.into(),
        extras::Kind::TriggerClickRight => text.trigger_click_right.into(),
        extras::Kind::Capture => text.capture.into(),
        extras::Kind::Mic => text.mic.into(),
        extras::Kind::Share => text.share.into(),
        extras::Kind::Assistant => text.assistant.into(),
        extras::Kind::EndButton => text.end_button.into(),
        extras::Kind::EndTrigger => text.end_trigger.into(),
        extras::Kind::TouchLeft => text.touch_left.into(),
        extras::Kind::TouchRight => text.touch_right.into(),
        extras::Kind::TouchTwo => text.touch_two.into(),
        extras::Kind::WheelUp => text.wheel.directions[0].into(),
        extras::Kind::WheelDown => text.wheel.directions[1].into(),
        extras::Kind::WheelLeft => text.wheel.directions[2].into(),
        extras::Kind::WheelRight => text.wheel.directions[3].into(),
        extras::Kind::Extra(_) if family == Family::Handheld => text.handheld_button.into(),
        extras::Kind::Extra(n) => fill(text.extra_n, n),
    }
}

/// The name printed on the button: SDL's families from the table, a handheld's from its machine,
/// a model with a drawing of its own from what the drawing prints on it (the Extreme 3D Pro's
/// numbers).
pub fn printed_name(pad: &PadView, b: u8) -> Option<&'static str> {
    if pad.family == Family::Handheld
        && let Some(i) = HANDHELD.iter().position(|&h| h == b)
    {
        return handheld::this_machine().and_then(|m| m.buttons.get(i)).map(|x| x.label);
    }
    extras::printed_name(pad.family, pad.art, b).or_else(|| art::printed_label(pad, b))
}

/// Whether games read this controller directly, so its buttons can only become keys and macros.
pub fn native(pad: &PadView) -> bool {
    matches!(pad.role, Role::Native { .. })
}

/// Whether it is a pad in XInput mode, which Windows hands to games as it is and another of its
/// modes would let this app read in full. A Microsoft controller has no other mode, and a
/// handheld's own pad is read where it is.
pub fn xinput_mode(pad: &PadView) -> bool {
    cfg!(windows) && native(pad) && pad.family != Family::Handheld && pad.brand != Brand::Xbox
}

/// How this model leaves XInput mode, when the models table knows it.
fn mode_hint(text: &Text, pad: &PadView) -> Option<&'static str> {
    let mode =
        |h: &Hint| matches!(h, Hint::EightBitDoDInput | Hint::EightBitDoSwitchD | Hint::FlydigiXInputMode | Hint::PlayStationInXboxMode);
    pad.hint.filter(mode).map(|h| hint_text(text, h))
}

/// At the top of an XInput pad's page, in one line: what it is and the website's page about it.
/// What it cannot get here and its model's way out of XInput mode are behind the mark.
fn xinput_notice(pad: &PadView, text: &'static Text, t: &Theme) -> Div {
    let url = text.xinput.help_url;
    let more = [Some(text.xinput.notice), mode_hint(text, pad)].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let hover = t.text;
    div().flex().mb(px(12.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w(px(0.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(radius::CHIP))
            .bg(t.accent_soft)
            .child(with_tip(icon(glyph::INFO, 14., t.accent).id("xinput-more"), more, t))
            .child(caption(text.xinput.short, t.text2).min_w(px(0.)))
            .child(
                caption(text.xinput.help, t.accent)
                    .id("xinput-help")
                    .flex_none()
                    .px(px(4.))
                    .rounded(px(radius::CHIP))
                    .cursor_pointer()
                    .hover(move |s| s.text_color(hover))
                    .reach(gpui::Role::Link, text.xinput.help, t)
                    .on_click(move |_, _, cx| cx.open_url(url)),
            ),
    )
}

/// Whether it was chosen to stay native, so games read it and nothing of its profiles applies.
pub fn kept_native(pad: &PadView) -> bool {
    pad.role == Role::KeptNative
}

/// Whether its normal buttons can do something else: games see it through a virtual controller,
/// from which a button can be taken out.
pub fn remappable(pad: &PadView) -> bool {
    pad.store.is_some() && !kept_native(pad) && !native(pad)
}

/// Nintendo's layout, B at the bottom and A on the right, where letters can follow the print. The
/// N64 and Mega Drive controllers have other letters altogether.
fn nintendo_letters(pad: &PadView) -> bool {
    match pad.family {
        // A Joy-Con on its own has its letters, or arrows, somewhere else.
        Family::JoyCons => !sideways(pad),
        Family::SwitchPro | Family::Switch2 => true,
        Family::NintendoClassic => pad.product == 0x2017,
        _ => false,
    }
}

fn sideways(pad: &PadView) -> bool {
    matches!(pad.art, Art::JoyConLeft | Art::JoyConRight)
}

/// What is printed on one of `binding::NORMAL`, on this controller.
fn normal_label(pad: &PadView, b: u8) -> &'static str {
    const XBOX: [&str; 17] = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu", "Xbox", "LS", "RS", "↑", "↓", "←", "→"];
    const NINTENDO: [&str; 17] = ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "−", "+", "⌂", "LS", "RS", "↑", "↓", "←", "→"];
    const DUALSHOCK3: [&str; 17] = ["✕", "○", "□", "△", "L1", "R1", "L2", "R2", "Select", "Start", "PS", "L3", "R3", "↑", "↓", "←", "→"];
    const DUALSHOCK4: [&str; 17] = ["✕", "○", "□", "△", "L1", "R1", "L2", "R2", "Share", "Options", "PS", "L3", "R3", "↑", "↓", "←", "→"];
    // Held sideways, the arrows point where they now do, and SL and SR are the bumpers.
    const JOYCON_LEFT: [&str; 17] = ["▼", "▶", "◀", "▲", "SL", "SR", "", "", "", "−", "Capture", "LS", "", "", "", "", ""];
    const JOYCON_RIGHT: [&str; 17] = ["A", "X", "B", "Y", "SL", "SR", "", "", "", "+", "⌂", "LS", "", "", "", "", ""];
    const DUALSENSE: [&str; 17] = ["✕", "○", "□", "△", "L1", "R1", "L2", "R2", "Create", "Options", "PS", "L3", "R3", "↑", "↓", "←", "→"];
    let names = match pad.family {
        Family::DualShock3 | Family::Ps2Adapter => &DUALSHOCK3,
        Family::DualShock4 => &DUALSHOCK4,
        Family::DualSense | Family::DualSenseEdge => &DUALSENSE,
        _ if pad.art == Art::JoyConLeft => &JOYCON_LEFT,
        _ if pad.art == Art::JoyConRight => &JOYCON_RIGHT,
        _ if nintendo_letters(pad) => &NINTENDO,
        _ => &XBOX,
    };
    binding::NORMAL.iter().position(|&n| n == b).map_or("", |i| names[i])
}

fn hint_text(text: &Text, h: Hint) -> &'static str {
    match h {
        Hint::EightBitDoDInput => text.hint_8bitdo,
        Hint::EightBitDoSwitchD => text.hint_8bitdo_switch,
        Hint::EightBitDo2CBluetooth => text.hint_8bitdo_2c,
        Hint::EightBitDoForXbox => text.hint_8bitdo_xbox,
        Hint::XboxPaddlesHidden => text.hint_elite,
        Hint::SteamInput => text.hint_steam,
        Hint::FlydigiThirdParty => text.hint_flydigi,
        Hint::FlydigiXInputMode => text.hint_flydigi_xinput,
        Hint::FlydigiAppOpen => text.hint_flydigi_app,
        Hint::Switch2Unsupported => text.hint_switch2,
        Hint::PlayStationInXboxMode => text.hint_ps_xbox_mode,
    }
}

/// A question under the extra buttons, for what may be missing or wrong with this controller, and
/// its answer when the pointer rests on the mark after it. Every pad read through XInput gets one:
/// XInput carries only the Xbox buttons.
fn trouble(text: &Text, pad: &PadView) -> Option<(&'static str, &'static str)> {
    if let Some(h) = pad.hint {
        let question = match h {
            Hint::SteamInput => text.steam_question,
            Hint::Switch2Unsupported => text.switch2_question,
            _ => text.extras_missing,
        };
        return Some((question, hint_text(text, h)));
    }
    if read_directly(pad) {
        return Some((text.twice_question, text.linux_direct_read));
    }
    native(pad).then_some((text.extras_missing, text.extras_missing_xinput))
}

/// On Linux, Steam Input reads PlayStation and Nintendo controllers through `hidraw` and has it
/// open before hiding closes it to the programs that come after.
fn read_directly(pad: &PadView) -> bool {
    cfg!(target_os = "linux") && matches!(pad.vendor, 0x054C | 0x057E) && matches!(pad.role, Role::Virtual { .. } | Role::Waiting { .. })
}

pub fn profile_label(text: &Text, pad: &PadView, i: usize) -> String {
    profile_name(text, pad.profiles.list.get(i).map_or("", |p| p.name.as_str()), i)
}

/// The profile menu, open: a profile's name being typed, and the open programs offered for the
/// profile in use to switch on with. Closing the menu drops both.
#[derive(Default)]
pub struct ProfileMenu {
    pub renaming: Option<Rename>,
    pub picker: Option<Vec<String>>,
    /// How the last export or import went, and whether it failed.
    pub notice: Option<(String, bool)>,
}

/// A profile being renamed: the box its name is typed into, in its place in the list.
pub struct Rename {
    pub profile: usize,
    field: Entity<TextField>,
    _events: Subscription,
}

pub struct ColorInput {
    key: PadKey,
    /// The colour last written into the field, so a field emptied to type a new one stays empty.
    color: Option<[u8; 3]>,
    field: Entity<TextField>,
    _events: Subscription,
}

fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let s = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

fn profile_name(text: &Text, name: &str, i: usize) -> String {
    match (name.is_empty(), i) {
        (false, _) => name.to_string(),
        (true, 0) => text.default_profile.to_string(),
        (true, i) => fill(text.profile_n, i + 1),
    }
}

/// How long the chip offering Undo stays after "Restore defaults" or a profile deleted.
pub(crate) const UNDO_FOR: std::time::Duration = std::time::Duration::from_secs(10);

fn keycaps(c: Chord, t: &Theme) -> Div {
    div().flex().items_center().gap(px(4.)).children(keyboard::chord_names(c).into_iter().map(|n| keycap(n, t)))
}

/// What a button does, right-aligned in its row.
fn summary(b: u8, action: Option<&Action>, text: &Text, t: &Theme) -> Div {
    match action {
        None if binding::is_normal(b) => caption(text.tab_default, t.text3),
        None => caption(text.not_assigned, t.text3),
        Some(a @ (Action::Xbox(_) | Action::Combo(_))) => xbox_caps(a.xbox().unwrap_or_default(), t),
        Some(Action::Keys(c)) => keycaps(*c, t),
        Some(Action::Macro(steps)) => {
            caption(fill(text.macro_steps, steps.iter().filter(|s| !matches!(s, Step::Wait(_))).count()), t.text2)
        }
        Some(Action::Off) => caption(text.tab_nothing, t.text2),
        Some(Action::Repeat(b)) => xbox_caps(*b, t).child(icon(glyph::MOTION, 12., t.text2)),
        Some(Action::NextProfile) => caption(text.profiles.next, t.text2),
        Some(Action::PreviousProfile) => caption(text.profiles.previous, t.text2),
    }
}

/// Xbox buttons as keycaps, after the word Xbox.
fn xbox_caps(b: Buttons, t: &Theme) -> Div {
    div().flex().items_center().gap(px(4.)).child(caption("Xbox", t.text2).mr(px(4.))).children(b.iter().map(|x| keycap(x.label(), t)))
}

fn rgb_of([r, g, b]: [u8; 3]) -> gpui::Hsla {
    rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
}

/// `#RRGGBB`, as the colour field takes it and a screen reader names a swatch.
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A colour to pick for a light, ringed while it is the one picked; the caller says what a click does.
pub fn swatch(id: impl Into<gpui::ElementId>, c: [u8; 3], on: bool, t: &Theme) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(px(32.))
        .rounded_full()
        .p(px(3.))
        .border_2()
        .border_color(if on { t.text } else { gpui::transparent_black() })
        .cursor_pointer()
        .reach(gpui::Role::Button, hex(c), t)
        .child(div().size_full().rounded_full().bg(rgb_of(c)).border_1().border_color(t.stroke))
}

impl MainView {
    fn bind_now(&mut self, key: PadKey, button: u8, action: Option<Action>, cx: &mut Context<Self>) {
        if let Some(pad) = self.pad(key, cx) {
            self.bind(&pad, button, action, cx);
        }
        cx.notify();
    }

    fn save_steps(&mut self, key: PadKey, cx: &mut Context<Self>) {
        let Some(e) = &self.page.editor else { return };
        let (button, steps) = (e.button, e.steps.clone());
        self.bind_now(key, button, Some(Action::Macro(steps)), cx);
    }

    pub(crate) fn edit_now(&mut self, key: PadKey, edit: Edit, cx: &mut Context<Self>) {
        if let Some(pad) = self.pad(key, cx) {
            self.edit_profiles(&pad, edit, cx);
        }
        cx.notify();
    }

    /// An edit that takes away what the page no longer shows, with a chip offering Undo for a
    /// while after.
    pub(crate) fn edit_with_undo(&mut self, key: PadKey, edit: Edit, what: Undone, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        if !self.edit_profiles(&pad, edit, cx) {
            return cx.notify();
        }
        let at = std::time::Instant::now();
        self.page.undo_chip = Some((what, at));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UNDO_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.page.undo_chip.is_some_and(|u| u.1 == at) {
                    this.page.undo_chip = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// What `what` took away and the way to bring it back, while its chip lasts.
    fn undo_chip(&self, what: Undone, message: &'static str, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        self.page.undo_chip.filter(|u| u.0 == what && u.1.elapsed() < UNDO_FOR)?;
        let text = self.model.read(cx).text();
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(caption(message, t.text2))
                .child(button("undo", text.undo, Kind::Standard, t).on_click(cx.listener(|this, _, _, cx| this.undo(cx)))),
        )
    }

    /// Opens a box in place of profile `i`'s name. Enter keeps what was typed, Escape does not.
    fn start_renaming(&mut self, key: PadKey, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        let text = self.model.read(cx).text();
        let current = pad.profiles.list.get(i).map(|p| p.name.clone()).unwrap_or_default();
        let field = cx.new(|cx| TextField::new(cx, false, profile::MAX_NAME).placeholder(profile_name(text, "", i)));
        field.update(cx, |f, cx| f.set_text_selected(&current, cx));
        let events = cx.subscribe_in(&field, window, move |this, field, ev, window, cx| {
            if let TextFieldEvent::Submit = ev {
                let name = field.read(cx).text();
                this.edit_now(key, Edit::Rename(i, name), cx);
                this.stop_renaming(window, cx);
            }
        });
        field.focus_handle(cx).focus(window, cx);
        if let Some(m) = self.page.profile_menu.as_mut() {
            m.renaming = Some(Rename { profile: i, field, _events: events });
        }
        cx.notify();
    }

    /// Gives a program to profile `i`. One that another profile had moves here, as a program
    /// switches on one profile only, and the menu says so.
    fn add_program(&mut self, key: PadKey, i: usize, program: &str, cx: &mut Context<Self>) {
        let text = self.model.read(cx).text();
        let name = profile::program_name(program);
        let had = self.pad(key, cx).and_then(|pad| {
            let from = pad.profiles.list.iter().position(|p| p.programs.contains(&name)).filter(|&j| j != i)?;
            Some(profile_label(text, &pad, from))
        });
        self.edit_now(key, Edit::AddProgram(i, name.clone()), cx);
        if let Some(m) = self.page.profile_menu.as_mut() {
            m.notice = had.map(|from| (fill(&fill(text.profiles.program_moved, &name), from), false));
        }
    }

    /// Adds a program to profile `i` from its file, picked in the system's file dialog, so the
    /// game need not be running. On Windows only an `.exe` is a program a profile can name.
    fn choose_program(&mut self, key: PadKey, i: usize, cx: &mut Context<Self>) {
        let text = self.model.read(cx).text();
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(m) = this.page.profile_menu.as_mut() {
                    m.picker = None;
                    m.notice = None;
                }
                if cfg!(windows) && !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                    if let Some(m) = this.page.profile_menu.as_mut() {
                        m.notice = Some((text.profiles.not_a_program.to_string(), true));
                    }
                    return cx.notify();
                }
                this.add_program(key, i, &path.to_string_lossy(), cx);
            });
        })
        .detach();
    }

    /// Offers the programs open now, listed away from the interface thread: that walks every
    /// window and asks each one's process for its name.
    fn list_programs(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let open = cx.background_executor().spawn(async { crate::programs::open() }).await;
            let _ = this.update(cx, |this, cx| {
                // Not when the menu it is in closed meanwhile.
                if let Some(m) = this.page.profile_menu.as_mut() {
                    m.picker = Some(open);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens a box in place of the controller's name. Enter keeps what was typed, and nothing
    /// typed goes back to its model's name; Escape keeps the name as it was.
    fn start_naming(&mut self, pad: &PadView, window: &mut Window, cx: &mut Context<Self>) {
        let key = pad.key;
        let field = cx.new(|cx| TextField::new(cx, false, profile::MAX_NAME).placeholder(pad.name.clone()));
        field.update(cx, |f, cx| f.set_text_selected(&pad.name, cx));
        let events = cx.subscribe_in(&field, window, move |this, field, ev, window, cx| {
            if let TextFieldEvent::Submit = ev {
                let name = field.read(cx).text();
                this.edit_now(key, Edit::Name(Some(name)), cx);
                this.stop_naming(window, cx);
            }
        });
        field.focus_handle(cx).focus(window, cx);
        self.page.naming = Some((field, events));
        cx.notify();
    }

    pub fn stop_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.naming.take().is_some() {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Saves the profile in use to a file the person picks, to share or keep.
    fn export_profile(&mut self, key: PadKey, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        let text = self.model.read(cx).text();
        let i = pad.profiles.active;
        let profile_label = profile_name(text, &pad.profiles.active().name, i);
        let suggested: String = format!("{} - {profile_label}.json", pad.name)
            .chars()
            .map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '-' } else { c })
            .collect();
        let file = profile::export(pad.profiles.active());
        let dir = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from).unwrap_or_default();
        let dir = if dir.join("Documents").is_dir() { dir.join("Documents") } else { dir };
        let picked = cx.prompt_for_new_path(&dir, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            let done = std::fs::write(&path, file);
            let _ = this.update(cx, |this, cx| {
                let notice = match done {
                    Ok(()) => (fill(text.profile_exported, path.display()), false),
                    Err(e) => (fill(text.profile_not_saved, e), true),
                };
                if let Some(m) = this.page.profile_menu.as_mut() {
                    m.notice = Some(notice);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds a profile from a file another export wrote, as the one in use.
    fn import_profile(&mut self, key: PadKey, cx: &mut Context<Self>) {
        let text = self.model.read(cx).text();
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            // A profile is a few kilobytes; anything far bigger is some other file.
            let read = match std::fs::metadata(&path) {
                Ok(m) if m.len() > 1 << 20 => Err(profile::ImportError::NotAProfile),
                _ => std::fs::read_to_string(&path).map_err(|e| profile::ImportError::File(e.to_string())),
            };
            let profile = read.and_then(|s| profile::import(&s));
            let _ = this.update(cx, |this, cx| {
                let notice = match profile {
                    Ok(p) => {
                        this.page.editor = None;
                        this.edit_now(key, Edit::Import(Box::new(p)), cx);
                        (text.profile_imported.to_string(), false)
                    }
                    Err(e) => (fill(text.profile_not_read, e.message(text)), true),
                };
                if let Some(m) = this.page.profile_menu.as_mut() {
                    m.notice = Some(notice);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.profile_menu.as_mut().and_then(|m| m.renaming.take()).is_some() {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn render_device(&mut self, pad: &PadView, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let text = self.model.read(cx).text();
        let key = pad.key;
        let kept = kept_native(pad);
        // A profile that keeps it native while in use leaves the profiles to pick from.
        let assignable = pad.store.is_some() && !pad.profiles.always_native(pad.form);
        // Any controller with a place for its name, an XInput one too (`name_store`).
        let renamable = pad.store.is_some() || pad.name_store.is_some();

        // The name, with a pencil to give it another while it has a place to keep it.
        let title_row: AnyElement = match &self.page.naming {
            Some((field, _)) => div().max_w(px(420.)).child(field.clone()).into_any_element(),
            None => {
                let shown = pad.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w(px(0.))
                    .child(display(pad.name.clone(), t.text).truncate())
                    .when(renamable, |d| {
                        d.child(with_tip(
                            icon_button("name-pad", glyph::EDIT, text.rename_controller, &t)
                                .on_click(cx.listener(move |this, _, window, cx| this.start_naming(&shown, window, cx))),
                            text.rename_controller,
                            &t,
                        ))
                    })
                    .into_any_element()
            }
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .pb(px(20.))
            .child(icon_button("back", glyph::BACK, text.a11y.back, &t).on_click(cx.listener(|this, _, _, cx| this.home(cx))))
            .child(
                div().flex().flex_col().flex_1().min_w(px(240.)).gap(px(6.)).child(title_row).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.))
                        .when(!status(pad, text).is_empty(), |d| d.child(caption(status(pad, text), t.text2)))
                        .child(links(pad, text, &t))
                        .children(power(pad, text, &t))
                        .child(with_tip(
                            div().id("rating").child(report::rating_chip(text, pad, &t)),
                            report::rating_hint(text, report::rating_of(pad)),
                            &t,
                        )),
                ),
            )
            .when(assignable, |d| d.child(self.profile_button(pad, text, cx)))
            .when((pad.features.rumble || matches!(pad.role, Role::Native { .. })) && !kept, |d| {
                d.child(
                    button("identify", text.identify, Kind::Standard, &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::Identify(key), cx))),
                )
            })
            .when(pad.can_power_off, |d| {
                d.child(
                    button("off", text.turn_off, Kind::Standard, &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::PowerOff(key), cx))),
                )
            })
            // Every pair of Joy-Cons splits, or every Joy-Con joins the other side's again.
            .when(pad.family == Family::JoyCons, |d| {
                let split = !sideways(pad);
                d.child(button("split", if split { text.split_joycons } else { text.join_joycons }, Kind::Standard, &t).on_click(
                    cx.listener(move |this, _, _, cx| this.send(ToTray::SetPref(open_controller_core::ipc::Pref::SplitJoyCons(split)), cx)),
                ))
            });

        // A section per control, where the controller has it; the experimental tools sit in the
        // section of the control they work with (see `lab::tools`).
        let gyro = pad.features.motion && assignable && !native(pad);
        let mut sections = vec![(Section::Buttons, glyph::BUTTONS, text.nav_buttons)];
        if gyro || crate::lab::has(pad, crate::lab::Tool::Emulators) {
            sections.push((Section::Motion, glyph::MOTION, text.nav_motion));
        }
        if assignable && !native(pad) {
            sections.push((Section::Sticks, glyph::STICKS, text.nav_sticks));
        }
        if crate::lab::has_triggers(pad) {
            sections.push((Section::Triggers, glyph::TRIGGER, text.tuning.nav_triggers));
        }
        if crate::lab::has(pad, crate::lab::Tool::TouchpadMouse) {
            sections.push((Section::Touchpad, glyph::TOUCHPAD, text.tuning.nav_touchpad));
        }
        if pad.features.rumble && assignable && !native(pad) {
            sections.push((Section::Rumble, glyph::RUMBLE, text.rumble));
        }
        if pad.features.light_bar && pad.store.is_some() || pad.rings.is_some() {
            sections.push((Section::Light, glyph::LIGHT, text.nav_light));
        }
        sections.push((Section::Info, glyph::INFO, text.nav_info));
        let current = if sections.iter().any(|s| s.0 == self.page.section) { self.page.section } else { Section::Buttons };
        let mut rail = div().flex().flex_col().flex_none().w(px(196.)).gap(px(4.));
        for (i, (s, g, label)) in sections.into_iter().enumerate() {
            let on = s == current;
            rail = rail.child(
                div()
                    .id(("nav", i))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .h(px(40.))
                    .px(px(12.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.layer).border_1().border_color(t.stroke))
                    .when(!on, |d| d.hover(move |st| st.bg(t.layer)))
                    .reach(gpui::Role::Tab, label, &t)
                    .aria_selected(on)
                    .child(div().w(px(3.)).h(px(16.)).rounded(px(2.)).when(on, |d| d.bg(t.accent)))
                    .child(icon(g, 16., if on { t.text } else { t.text2 }))
                    .child(body(label, if on { t.text } else { t.text2 }).when(on, |d| d.font_weight(gpui::FontWeight::SEMIBOLD)))
                    .on_click(cx.listener(move |this, _, _, cx| this.show(s, cx))),
            );
        }

        let content = match current {
            Section::Buttons => self.buttons_section(pad, text, cx),
            Section::Rumble => self.rumble_section(pad, text, cx),
            Section::Light => self.light_section(pad, text, cx),
            Section::Motion => self.motion_section(pad, text, cx),
            Section::Sticks => self.sticks_section(pad, text, cx),
            Section::Triggers => self.triggers_section(pad, text, cx),
            Section::Touchpad => self.touchpad_section(pad, text, cx),
            Section::Info => self.info_section(pad, text, cx),
        };
        let unknown = report::rating_of(pad) == Rating::Unknown;
        let needs_layout = report::needs_layout(pad);
        // A gamepad without a layout: its owner can map it here.
        let mappable = needs_layout && !pad.form.left_as_is() && pad.raw.is_some() && !pad.guid.is_empty();
        // A flight stick or a wheel SDL has no layout for: left to the games made for it, and
        // given an Xbox layout once its details come.
        let (notice_title, notice_body) = match pad.form {
            _ if pad.role != Role::Unmapped => (text.unknown_title, text.unknown_body),
            Form::FlightStick => (text.flight_stick_title, text.not_gamepad_body),
            Form::Throttle => (text.throttle_title, text.not_gamepad_body),
            Form::Wheel => (text.wheel_title, text.not_gamepad_body),
            Form::Gamepad if unknown => (text.unknown_title, text.unknown_body),
            Form::Gamepad => (text.no_layout_title, text.unknown_body),
        };

        // No virtual controller can be made: said here too, where its owner would otherwise try
        // every switch of the page to no effect. Kept while the gamepad is in native mode, the
        // only way games see it then, so the switch below does not jump as the notice comes and
        // goes.
        let snap = &self.model.read(cx).snapshot;
        let needs_bus = pad.role == Role::Unavailable || pad.role == Role::KeptNative && !pad.form.left_as_is();
        let missing =
            (needs_bus && !matches!(snap.vigem, Driver::Ready { .. })).then(|| crate::requirements::attention(snap, text)).flatten();
        let blocked = missing.map(|message| {
            let see = button("requirements", text.see_requirements, Kind::Standard, &t)
                .on_click(cx.listener(|this, _, _, cx| this.settings(cx)))
                .into_any_element();
            banner(message.to_string(), Some(see), &t)
        });

        div()
            .flex()
            .flex_col()
            .child(header)
            .children(blocked)
            .when(xinput_mode(pad), |d| d.child(xinput_notice(pad, text, &t)))
            .when(matches!(key, PadKey::Slot(_)) && pad.store.is_some(), |d| d.child(self.native_row(pad, text, cx)))
            .when(mappable, |d| d.child(self.learn_block(pad, text, cx)))
            .when((unknown || needs_layout) && !mappable, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .mb(px(16.))
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(radius::CARD))
                        .bg(t.accent_soft)
                        .child(icon(glyph::INFO, 14., t.accent))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(240.))
                                .child(strong(notice_title, t.text))
                                .child(caption(notice_body, t.text2)),
                        )
                        .child(
                            button("unknown-send", text.unknown_send, Kind::Primary, &t)
                                .on_click(cx.listener(move |this, _, w, cx| this.open_report(key, true, w, cx))),
                        ),
                )
            })
            .when(self.page.profile_menu.is_some() && assignable, |d| {
                d.child(crate::motion::enter(div().child(self.profile_menu(pad, text, cx)), "profile-menu"))
            })
            .when(pad.in_use != pad.profiles.active && !kept, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .mb(px(16.))
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(radius::CARD))
                        .bg(t.accent_soft)
                        .child(icon(glyph::INFO, 14., t.accent))
                        .child(body(fill(text.in_use_auto, profile_label(text, pad, pad.in_use)), t.text)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(24.))
                    .child(rail)
                    .child(crate::motion::enter(div().flex_1().min_w(px(0.)).child(content), ("section", self.shown.1))),
            )
            .into_any_element()
    }

    /// The switch between an Xbox controller and the controller itself, with what it changes.
    fn native_row(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let on = pad.profiles.always_native(pad.form);
        let hiding = self.model.read(cx).snapshot.hiding;
        // Native now for a profile with native mode, which this switch does not turn off.
        let by_profile = (!on && kept_native(pad)).then_some(text.profiles.native_now);
        // A flight stick or a wheel is kept native until made an Xbox controller, its own switch.
        let left_as_is = pad.form.left_as_is();
        let edit = if left_as_is { Edit::Xbox(on) } else { Edit::Native(!on) };
        let notes = [
            left_as_is.then_some(text.native_left_as_is),
            Some(text.native_close_game),
            pad.store.as_deref().is_some_and(|s| s.starts_with("model:")).then_some(text.native_all_alike),
            (!hiding).then_some(text.native_not_hidden),
        ];
        row(&t)
            .id("native")
            .mb(px(16.))
            .cursor_pointer()
            .when(on, |d| d.border_color(t.accent))
            .hover(move |s| s.bg(t.layer_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, edit.clone(), cx)))
            .reach_switch(text.keep_native, on, &t)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.))
                    .child(labelled(body(text.keep_native, t.text), notes.into_iter().flatten().collect::<Vec<_>>().join(" "), &t))
                    // In sight, not in the tip: the switch is off while the controller is native.
                    .children(by_profile.map(|n| caption(n, t.text2))),
            )
            .child(crate::widgets::switch(on, text.on, text.off, &t))
            .into_any_element()
    }

    fn profile_button(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let active = pad.profiles.active;
        let name = profile_name(text, &pad.profiles.active().name, active);
        div()
            .id("profile")
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(34.))
            .px(px(12.))
            .rounded(px(radius::CONTROL))
            .bg(t.control)
            .border_1()
            .border_color(if self.page.profile_menu.is_some() { t.accent } else { t.stroke })
            .cursor_pointer()
            .hover(move |s| s.bg(t.control_hover))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.page.profile_menu.is_some() {
                    this.stop_renaming(window, cx);
                    this.page.profile_menu = None;
                } else {
                    this.page.profile_menu = Some(ProfileMenu::default());
                    // So Tab goes on into the menu and Escape closes it.
                    this.scopes.profile_menu.focus(window, cx);
                }
                cx.notify();
            }))
            .child(caption(text.profile, t.text3))
            .child(strong(name, t.text))
            .child(icon(glyph::CHEVRON_DOWN, 10., t.text2))
            .into_any_element()
    }

    fn profile_menu(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let count = pad.profiles.list.len();
        // Only a controller with a slot can be made an Xbox controller or left as it is.
        let slot = matches!(pad.key, PadKey::Slot(_));
        let mut list = div().flex().flex_col().gap(px(2.));
        for (i, p) in pad.profiles.list.iter().enumerate() {
            let on = i == pad.profiles.active;
            let renaming = self.page.profile_menu.as_ref().and_then(|m| m.renaming.as_ref());
            let name: AnyElement = match renaming.filter(|r| r.profile == i) {
                Some(r) => div().flex_1().min_w(px(0.)).child(r.field.clone()).into_any_element(),
                None => body(profile_name(text, &p.name, i), t.text).flex_1().into_any_element(),
            };
            list = list.child(
                div()
                    .id(("profile-item", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(40.))
                    .px(px(10.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.accent_soft))
                    .when(!on, |d| d.hover(move |s| s.bg(t.control)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.page.profile_menu.as_ref().is_none_or(|m| m.renaming.is_none()) {
                            this.page.editor = None;
                            this.edit_now(key, Edit::Select(i), cx);
                        }
                    }))
                    .child(div().w(px(16.)).child(if on { icon(glyph::CHECK, 12., t.accent) } else { div() }))
                    .child(name)
                    .when(p.native && slot, |d| d.child(chip(text.kept_native, t.accent, t.accent_soft)))
                    .child(icon_button(("rename", i), glyph::EDIT, text.a11y.rename_profile, &t).size(px(28.)).on_click(cx.listener(
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.start_renaming(key, i, window, cx);
                        },
                    )))
                    .when(count > 1, |d| {
                        d.child(icon_button(("delete", i), glyph::DELETE, text.a11y.delete_profile, &t).size(px(28.)).on_click(
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.stop_renaming(window, cx);
                                this.page.editor = None;
                                this.edit_with_undo(key, Edit::Delete(i), Undone::Delete, cx);
                            }),
                        ))
                    }),
            );
        }
        card(&t)
            .key_context(crate::ui::PROFILE_MENU)
            .track_focus(&self.scopes.profile_menu)
            .on_action(cx.listener(|this, _: &crate::ui::Cancel, window, cx| this.cancel_profile_menu(window, cx)))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(8.))
            .mb(px(20.))
            .max_w(px(560.))
            .child(list)
            .children(self.undo_chip(Undone::Delete, text.profiles.deleted, &t, cx).map(|c| c.px(px(10.))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(6.))
                    .pb(px(4.))
                    .child(labelled(caption(text.profile, t.text3), text.profiles_hint, &t).flex_1())
                    .child(button("export-profile", text.export_profile, Kind::Subtle, &t).on_click(cx.listener(move |this, _, _, cx| {
                        this.export_profile(key, cx);
                    })))
                    .when(count < MAX_PROFILES, |d| {
                        d.child(
                            button("import-profile", text.import_profile, Kind::Subtle, &t)
                                .on_click(cx.listener(move |this, _, _, cx| this.import_profile(key, cx))),
                        )
                        .child(button("new-profile", text.new_profile, Kind::Standard, &t).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.page.editor = None;
                                this.edit_now(key, Edit::Add(String::new()), cx);
                            },
                        )))
                    }),
            )
            .children(
                self.page
                    .profile_menu
                    .as_ref()
                    .and_then(|m| m.notice.clone())
                    .map(|(message, failed)| caption(message, if failed { t.critical } else { t.text2 }).px(px(6.)).pb(px(4.))),
            )
            .child(self.programs(pad, text, cx))
            .into_any_element()
    }

    /// The programs that switch the chosen profile on, and the way to add one that is open.
    fn programs(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let i = pad.profiles.active;
        let programs = pad.profiles.active().programs.clone();
        let mut chips = div().flex().flex_wrap().gap(px(6.));
        for (n, p) in programs.iter().enumerate() {
            let name = p.clone();
            chips = chips.child(
                div()
                    .id(("program", n))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .rounded(px(radius::CHIP))
                    .bg(t.control)
                    .child(caption(p.clone(), t.text))
                    .child(icon_button(("unprogram", n), glyph::DELETE, text.a11y.remove_program, &t).size(px(22.)).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.edit_now(key, Edit::RemoveProgram(i, name.clone()), cx);
                        },
                    ))),
            );
        }
        let picker = self.page.profile_menu.as_ref().and_then(|m| m.picker.clone()).map(|open| {
            let mut list = div().flex().flex_wrap().gap(px(6.));
            if open.is_empty() {
                list = list.child(caption(text.no_open_programs, t.text3));
            }
            for (n, p) in open.into_iter().enumerate() {
                let name = p.clone();
                list = list.child(
                    div()
                        .id(("open-program", n))
                        .flex()
                        .items_center()
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(radius::CHIP))
                        .border_1()
                        .border_color(t.stroke_strong)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.control))
                        .child(caption(p, t.text))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(m) = this.page.profile_menu.as_mut() {
                                m.picker = None;
                            }
                            this.add_program(key, i, &name, cx);
                        })),
                );
            }
            list
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .mt(px(4.))
            .px(px(6.))
            .pt(px(12.))
            .pb(px(6.))
            .border_t_1()
            .border_color(t.stroke)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(labelled(
                        strong(format!("{} · {}", text.programs_title, profile_label(text, pad, i)), t.text),
                        text.programs_hint,
                        &t,
                    ))
                    // A profile names up to MAX_PROGRAMS: once full, one goes before another comes.
                    .when(programs.len() < profile::MAX_PROGRAMS, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    button("choose-program", text.profiles.choose_file, Kind::Subtle, &t)
                                        .on_click(cx.listener(move |this, _, _, cx| this.choose_program(key, i, cx))),
                                )
                                .child(button("add-program", text.add_program, Kind::Subtle, &t).text_color(t.accent).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        if this.page.profile_menu.as_mut().and_then(|m| m.picker.take()).is_none() {
                                            this.list_programs(cx);
                                        }
                                        cx.notify();
                                    }),
                                )),
                        )
                    }),
            )
            .when(!programs.is_empty(), |d| d.child(chips))
            .children(picker.map(|p| crate::motion::enter(p, "picker")))
            .when(matches!(pad.key, PadKey::Slot(_)), |d| d.child(self.native_profile_row(pad, text, cx)))
            .into_any_element()
    }

    /// The switch that keeps the controller native while the profile picked is in use.
    fn native_profile_row(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let on = pad.profiles.active().native;
        let hint = if self.model.read(cx).snapshot.hiding {
            text.profiles.native_hint.to_string()
        } else {
            format!("{} {}", text.profiles.native_hint, text.native_not_hidden)
        };
        div()
            .id("native-profile")
            .flex()
            .items_center()
            .gap(px(12.))
            .mt(px(4.))
            .pt(px(10.))
            .border_t_1()
            .border_color(t.stroke)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, Edit::NativeProfile(!on), cx)))
            .reach_switch(text.profiles.native, on, &t)
            .child(labelled(body(text.profiles.native, t.text), hint, &t).flex_1())
            .child(crate::widgets::switch(on, text.on, text.off, &t))
            .into_any_element()
    }

    fn buttons_section(&mut self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        // From behind while a button on the back is being assigned, or when turned over by hand.
        let has_back = art::back_view(pad).is_some();
        let back = has_back && self.page.back.unwrap_or_else(|| self.page.editor.as_ref().is_some_and(|e| art::on_back(pad, e.button)));
        let controller = self.drawing(pad, art::Place::Page, 1.1, cx);
        let turn = has_back.then(|| {
            with_tip(
                icon_button("turn-over", glyph::MOTION, if back { text.show_front } else { text.show_back }, &t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.page.back = Some(!back);
                        cx.notify();
                    },
                )),
                if back { text.show_front } else { text.show_back },
                &t,
            )
        });
        let drawing = card(&t)
            .flex()
            .flex_col()
            .flex_none()
            .overflow_hidden()
            .relative()
            .child(stage(&t).flex().justify_center().px(px(20.)).pt(px(28.)).pb(px(20.)).child(controller))
            .children(turn.map(|b| div().absolute().top(px(8.)).right(px(8.)).child(b)));
        div()
            .flex()
            .flex_col()
            .child(
                div().flex().flex_wrap().items_start().gap(px(20.)).child(drawing).child(
                    div()
                        .flex_1()
                        .min_w(px(320.))
                        .child(self.extras_column(pad, text, &t, cx))
                        .when(cfg!(windows) && matches!(pad.family, Family::DualSense | Family::DualSenseEdge), |d| {
                            d.child(self.microphone_row(pad, text, cx))
                        })
                        .when(remappable(pad), |d| d.child(self.all_buttons_column(pad, text, &t, cx)))
                        .when(pad.features.pressure && remappable(pad), |d| d.child(self.pressure_card(pad, text, cx)))
                        .children(self.button_filter_card(pad, text, cx))
                        // Its Undo stays once there is nothing left to restore.
                        .when(
                            pad.store.is_some()
                                && !kept_native(pad)
                                && (!pad.profiles.active().bindings.is_empty()
                                    || self.page.undo_chip.is_some_and(|u| u.0 == Undone::Reset)),
                            |d| d.child(self.restore_button(pad.key, text, &t, cx)),
                        ),
                ),
            )
            .into_any_element()
    }

    /// One button's row: what is printed on it, where it is, what it does. Lit while held.
    fn button_row(&self, pad: &PadView, b: u8, printed: Option<&'static str>, place: String, t: &Theme, cx: &mut Context<Self>) -> Div {
        let text = self.model.read(cx).text();
        let selected = self.page.editor.as_ref().is_some_and(|e| e.button == b);
        let pressed = b < 64 && pad.input.pressed(u32::from(b));
        // Looked up on the click, not copied for every row on every frame.
        let key = pad.key;
        let t = *t;
        let row = row(&t)
            .id(("button", b as usize))
            .cursor_pointer()
            .when(pressed, |d| d.bg(t.accent_soft).border_color(t.accent))
            .when(selected && !pressed, |d| d.border_color(t.accent))
            .hover(move |s| s.bg(t.layer_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(pad) = this.pad(key, cx) {
                    this.edit(&pad, b, cx);
                }
            }))
            .children(printed.map(|n| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .min_w(px(44.))
                    .h(px(28.))
                    .px(px(8.))
                    .rounded(px(radius::CHIP))
                    .bg(if pressed { t.accent } else { t.control })
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if pressed { t.on_accent } else { t.text })
                    .child(n)
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .when(printed.is_some(), |d| d.child(caption(place.clone(), t.text2)))
                    .when(printed.is_none(), |d| d.child(strong(place.clone(), t.text))),
            )
            .child(summary(b, pad.profiles.active().bindings.get(&b), text, &t))
            .child(icon(if selected { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 12., t.text2));
        let mut g = group().child(row);
        if selected {
            g = g.child(crate::motion::enter(div().child(self.editor_panel(pad, b, text, &t, cx)), ("editor", b as usize)));
        }
        g
    }

    fn extras_column(&self, pad: &PadView, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> Div {
        let tip = if pad.extras.is_empty() || kept_native(pad) { "" } else { text.extras_hint };
        let col = div().flex().flex_col().child(labelled(title(text.extra_buttons, t.text), tip, t).pb(px(12.)));
        let trouble = trouble(text, pad).map(|(question, answer)| labelled(caption(question, t.text2), answer, t).pt(px(8.)));
        // A Flydigi in its 360 mode can be told to switch to Android, where its extras are read.
        let key = pad.key;
        let switch = (pad.hint == Some(Hint::FlydigiXInputMode)).then(|| {
            div().pt(px(10.)).flex().child(
                button("flydigi-android", text.flydigi_android, Kind::Standard, t)
                    .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::FlydigiAndroidMode(key), cx))),
            )
        });
        if pad.extras.is_empty() || kept_native(pad) {
            let direct = matches!(pad.role, Role::Native { .. } | Role::KeptNative | Role::Unmapped);
            let message = if direct { text.no_extras_native } else { text.no_extras };
            return col.child(caption(message, t.text2)).children(trouble).children(switch);
        }
        let mut g = group();
        for &b in &pad.extras {
            g = g.child(self.button_row(pad, b, printed_name(pad, b), place_name(text, pad, b), t, cx));
        }
        col.child(g).children(trouble).children(switch)
    }

    /// The buttons every gamepad has, folded away until asked for: most people never change them.
    fn all_buttons_column(&self, pad: &PadView, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> Div {
        let key = pad.key;
        let bindings = &pad.profiles.active().bindings;
        let open = self.page.all_buttons.unwrap_or_else(|| binding::remaps_normal(bindings));
        let count = binding::NORMAL.iter().filter(|b| bindings.contains_key(b)).count();
        let tt = *t;
        let header = div()
            .id("all-buttons")
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(6.))
            .cursor_pointer()
            .child(icon(if open { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 12., t.text2))
            .child(labelled(title(text.all_buttons, t.text), text.all_buttons_hint, t))
            .when(count > 0, |d| d.child(chip(count.to_string(), t.accent, t.accent_soft)))
            .hover(move |s| s.opacity(0.85))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page.all_buttons = Some(!open);
                if this.page.editor.as_ref().is_some_and(|e| binding::is_normal(e.button)) {
                    this.page.editor = None;
                }
                cx.notify();
            }));
        let col = div().flex().flex_col().pt(px(20.)).child(header);
        if !open {
            return col;
        }
        let mut g = group();
        if nintendo_letters(pad) {
            let on = binding::uses_letters(bindings);
            g = g.child(self.toggle("letters", (text.letters, text.letters_desc), on, Edit::Letters(!on), key, cx));
        }
        for (i, &b) in binding::NORMAL.iter().enumerate() {
            g = g.child(self.button_row(pad, b, Some(normal_label(pad, b)), text.normal_buttons[i].to_string(), &tt, cx));
        }
        col.child(crate::motion::enter(g.mt(px(12.)), "all-buttons-list"))
    }

    /// Clears every assignment of the profile in use, with Undo for a while after.
    fn restore_button(&self, key: PadKey, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> Div {
        if let Some(chip) = self.undo_chip(Undone::Reset, text.reset_done, t, cx) {
            return chip.pt(px(16.));
        }
        div().flex().pt(px(16.)).child(button("reset", text.restore_defaults, Kind::Subtle, t).on_click(cx.listener(
            move |this, _, _, cx| {
                this.page.editor = None;
                this.edit_with_undo(key, Edit::ClearBindings, Undone::Reset, cx);
            },
        )))
    }

    fn microphone_row(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let status = match pad.microphone_muted {
            Some(true) => text.mic_muted,
            Some(false) => text.mic_live,
            None => text.mic_unavailable,
        };
        let on = pad.profiles.mic_control;
        div()
            .flex()
            .flex_col()
            .mt(px(16.))
            .gap(px(8.))
            .child(self.toggle("mic-sync", (text.mic_sync, text.mic_sync_hint), on, Edit::MicControl(!on), pad.key, cx))
            // Only while the button controls it: otherwise the microphone is none of its business.
            .when(on, |d| d.child(caption(status, if pad.microphone_muted == Some(true) { t.caution } else { t.text2 }).px(px(16.))))
            .into_any_element()
    }

    fn rumble_section(&mut self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        card(&t)
            .p(px(20.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(20.))
            .max_w(px(760.))
            .child(self.slider(pad, &number::GAME_RUMBLE, 0, Some(100), text, cx).w_full())
            .child(
                button("try-rumble", text.lab.try_rumble, Kind::Standard, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::TryRumble(key), cx))),
            )
            .into_any_element()
    }

    /// Gives a colour to the light its page shows: the light bar, or the lights round the sticks.
    pub(crate) fn pick_color(&mut self, key: PadKey, c: [u8; 3], cx: &mut Context<Self>) {
        if self.pad(key, cx).is_some_and(|p| p.rings.is_some()) {
            self.paint_rings(key, c, cx);
        } else {
            self.edit_now(key, Edit::Light(Light::Color(c)), cx);
        }
    }

    /// A light's colour: the ones offered, any from the palette, or its code typed.
    pub(crate) fn color_picker(&mut self, key: PadKey, current: Option<[u8; 3]>, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        if self.page.color_input.as_ref().is_none_or(|c| c.key != key) {
            let field = cx.new(|cx| TextField::new(cx, false, 7).placeholder("#RRGGBB"));
            let events = cx.subscribe(&field, move |this, field, _: &TextFieldEvent, cx| {
                if this.on_page(key)
                    && let Some(color) = parse_rgb(&field.read(cx).text())
                {
                    this.pick_color(key, color, cx);
                }
            });
            self.page.color_input = Some(ColorInput { key, color: None, field, _events: events });
        }
        let input = self.page.color_input.as_mut().unwrap();
        if input.color != current {
            input.color = current;
            let value = current.map(hex).unwrap_or_default();
            input.field.update(cx, |f, cx| f.set_text(&value, cx));
        }
        let color_field = input.field.clone();
        if let Some(c) = current {
            self.follow_palette(key, c);
        }
        let mut swatches = div().flex().flex_wrap().gap(px(8.));
        for (i, c) in SWATCHES.into_iter().enumerate() {
            swatches = swatches.child(
                swatch(("swatch", i), c, current == Some(c), &t).on_click(cx.listener(move |this, _, _, cx| this.pick_color(key, c, cx))),
            );
        }
        let palette_open = self.palette_open(key);
        let custom = current.is_some_and(|c| !SWATCHES.contains(&c));
        let start = current.unwrap_or([255; 3]);
        swatches = swatches.child(with_tip(
            div()
                .id("swatch-any")
                .size(px(32.))
                .rounded_full()
                .p(px(3.))
                .border_2()
                .border_color(if palette_open || custom { t.text } else { gpui::transparent_black() })
                .cursor_pointer()
                .reach(gpui::Role::Button, text.more_colors, &t)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_palette(key, start, cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_full()
                        .rounded_full()
                        .bg(if custom { rgb(u32::from_be_bytes([0, start[0], start[1], start[2]])).into() } else { t.control })
                        .border_1()
                        .border_color(t.stroke_strong)
                        .when(!custom, |d| d.child(icon(glyph::ADD, 14., t.text2))),
                ),
            text.more_colors,
            &t,
        ));
        div().flex().flex_col().gap(px(10.)).child(swatches).children(
            self.palette_view(key, &t, cx)
                .map(|p| div().flex().flex_col().gap(px(10.)).child(p).child(div().w(px(140.)).child(color_field))),
        )
    }

    fn light_section(&mut self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        if let Some(rings) = self.rings_section(pad, text, cx) {
            return rings;
        }
        let t = self.theme;
        let key = pad.key;
        let p = pad.profiles.active();
        let battery = match pad.power {
            Power::Battery(l) | Power::Charging(l) => l,
            _ => None,
        };
        let shown = profile::light_color(p.light, p.brightness, crate::home::player(&pad.role), battery);
        // The light at full strength, so a dim setting still reads as its colour on screen.
        let max = shown.iter().copied().max().unwrap_or(0).max(1);
        let preview = shown.map(|v| (u16::from(v) * 255 / u16::from(max)) as u8);
        let lit = shown != [0, 0, 0];

        let option = |id: &'static str, label: &'static str, desc: Option<&'static str>, on: bool, light: Light, cx: &mut Context<Self>| {
            row(&t)
                .id(id)
                .cursor_pointer()
                .when(on, |d| d.border_color(t.accent))
                .hover(move |s| s.bg(t.layer_hover))
                .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, Edit::Light(light), cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.))
                        .rounded_full()
                        .border_1()
                        .border_color(if on { t.accent } else { t.text3 })
                        .when(on, |d| d.child(div().size(px(8.)).rounded_full().bg(t.accent))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(px(2.))
                        .child(body(label, t.text))
                        .when_some(desc, |d, s| d.child(caption(s, t.text2))),
                )
        };
        let color_on = matches!(p.light, Light::Color(_));
        let current_color = match p.light {
            Light::Color(c) => c,
            _ => SWATCHES[7],
        };
        let dims = matches!(p.light, Light::Color(_) | Light::Battery);

        let light = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(20.))
            .child(
                card(&t).flex().flex_col().flex_none().items_center().gap(px(16.)).w(px(220.)).p(px(24.)).child(
                    div().size(px(112.)).rounded_full().p(px(16.)).bg(if lit { rgb_of(preview).opacity(0.18) } else { t.control }).child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(if lit { rgb_of(preview) } else { t.art_well })
                            .border_1()
                            .border_color(t.stroke_strong),
                    ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(320.))
                    .gap(px(4.))
                    .when(kept_native(pad), |d| {
                        d.child(self.toggle(
                            "native-light",
                            (text.native_light, text.native_light_hint),
                            pad.profiles.native_light,
                            Edit::NativeLight(!pad.profiles.native_light),
                            key,
                            cx,
                        ))
                        .mb(px(12.))
                    })
                    .child(option("light-player", text.light_player, None, p.light == Light::Player, Light::Player, cx))
                    .child(option("light-color", text.light_color, None, color_on, Light::Color(current_color), cx))
                    .when(color_on, |d| {
                        let colors = self.color_picker(key, Some(current_color), text, cx);
                        d.child(crate::motion::enter(div().px(px(16.)).py(px(12.)).child(colors), "colors"))
                    })
                    .child(option(
                        "light-battery",
                        text.light_battery,
                        Some(text.light_battery_desc),
                        p.light == Light::Battery,
                        Light::Battery,
                        cx,
                    ))
                    .child(option("light-off", text.light_off, None, p.light == Light::Off, Light::Off, cx))
                    .when(dims, |d| d.child(div().pt(px(16.)).child(self.slider(pad, &number::BRIGHTNESS, 0, None, text, cx))))
                    .child({
                        let on = p.low_battery_flash;
                        row(&t)
                            .id("low-battery")
                            .mt(px(16.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(t.layer_hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, Edit::LowBatteryFlash(!on), cx)))
                            .reach_switch(text.low_battery_flash, on, &t)
                            .child(labelled(body(text.low_battery_flash, t.text), text.low_battery_flash_desc, &t).flex_1())
                            .child(crate::widgets::switch(on, text.on, text.off, &t))
                    }),
            );
        let effects = self.light_effects_card(pad, text, cx);
        div().flex().flex_col().gap(px(20.)).child(light).children(effects).into_any_element()
    }

    fn info_section(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let rating = report::rating_of(pad);
        let f = pad.features;
        let features: Vec<&str> = [
            (f.touchpad, text.touchpad),
            (f.motion, text.motion),
            (f.rumble, text.rumble),
            (f.trigger_rumble, text.trigger_rumble),
            (f.force_triggers, text.force_triggers),
            (f.light_bar, text.light_bar),
            (f.player_lights, text.player_lights),
            (f.pressure, text.pressure_title),
        ]
        .into_iter()
        .filter_map(|(has, name)| has.then_some(name))
        .collect();
        let ds4 = pad.profiles.output == Output::DualShock4 && crate::tuning::can_choose_output(pad);
        let games = match &pad.role {
            Role::Virtual { .. } if ds4 => text.as_ds4.into(),
            Role::Virtual { player: Some(n) } => fill(text.as_xbox, n + 1),
            Role::Virtual { player: None } => text.as_xbox_fifth.into(),
            Role::Waiting { remaining, .. } => fill(text.waiting_slot, remaining.as_secs() + 1),
            Role::Native { player: Some(n) } => fill(text.as_xbox, n + 1),
            Role::Native { player: None } => text.native.into(),
            Role::Unmapped if pad.form.left_as_is() => text.as_native.into(),
            Role::Unmapped => text.unmapped.into(),
            Role::Unavailable => text.unavailable.into(),
            Role::Idle => text.idle_games.into(),
            Role::KeptNative => text.as_native.into(),
        };
        let note = match (&pad.role, pad.hidden) {
            (Role::Virtual { .. } | Role::Waiting { .. }, true) => Some(text.original_hidden),
            (Role::Virtual { .. } | Role::Waiting { .. }, false) => Some(text.original_visible),
            (Role::Native { .. }, _) => Some(text.as_itself),
            _ => None,
        };
        let line = |label: &'static str, value: AnyElement| {
            div()
                .flex()
                .items_start()
                .gap(px(16.))
                .px(px(16.))
                .py(px(12.))
                .border_b_1()
                .border_color(t.stroke)
                .child(caption(label, t.text2).w(px(140.)).flex_none().pt(px(2.)))
                .child(div().flex_1().min_w(px(0.)).child(value))
        };
        // A controller whose ids another model copies: its owner says which one it is.
        let aliases: Vec<&models::Alias> = models::aliases(pad.vendor, pad.product).collect();
        // Otherwise the model is the name on top of the page, not said again.
        let model = match models::lookup(pad.vendor, pad.product) {
            Some(row) if !aliases.is_empty() && pad.store.is_some() => {
                let mut choices: Vec<(Option<&'static str>, SharedString)> = vec![(None, row.3.into())];
                choices.extend(aliases.iter().map(|a| (Some(a.2), a.4.into())));
                let picked = models::alias(pad.vendor, pad.product, pad.profiles.model.as_deref()).map(|a| a.2);
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(6.))
                        .child(labelled(
                            segmented("model", choices, picked, &t, cx, move |this, m: Option<&'static str>, cx| {
                                this.edit_now(key, Edit::Model(m.map(String::from)), cx)
                            }),
                            text.model_alias_hint,
                            &t,
                        ))
                        .into_any_element(),
                )
            }
            _ => None,
        };
        let output = (crate::tuning::can_choose_output(pad) && !kept_native(pad)).then(|| {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(6.))
                .child(labelled(
                    segmented(
                        "output",
                        vec![(Output::Xbox360, text.output_xbox.into()), (Output::DualShock4, text.output_ds4.into())],
                        pad.profiles.output,
                        &t,
                        cx,
                        move |this, o, cx| this.edit_now(key, Edit::Output(o), cx),
                    ),
                    text.output_desc,
                    &t,
                ))
                .into_any_element()
        });
        card(&t)
            .flex()
            .flex_col()
            .max_w(px(720.))
            .overflow_hidden()
            .when_some(model, |d, m| d.child(line(text.info_model, m)))
            .when(pad.vendor != 0, |d| {
                d.child(line(text.info_usb_id, body(format!("{:04X}:{:04X}", pad.vendor, pad.product), t.text).into_any_element()))
            })
            .child(line(
                text.in_games,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(body(games, t.text))
                    .when_some(note, |d, n| d.child(caption(n, t.text2)))
                    .into_any_element(),
            ))
            .when_some(output, |d, o| d.child(line(text.games_see, o)))
            .when((pad.own_mapping || pad.listed_mapping) && !pad.guid.is_empty(), |d| {
                let (from, act) =
                    if pad.own_mapping { (text.learn_own, text.learn_redo) } else { (text.learn_listed, text.learn_yourself) };
                d.child(line(
                    text.learn_info,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .child(body(from, t.text))
                        .child(button("map-again", act, Kind::Standard, &t).on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(pad) = this.pad(key, cx) {
                                this.map_again(&pad, cx);
                            }
                        })))
                        .when(pad.own_mapping, |d| {
                            d.child(button("unmap", text.learn_remove, Kind::Subtle, &t).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pad) = this.pad(key, cx) {
                                    this.unmap(&pad, cx);
                                }
                            })))
                        })
                        .into_any_element(),
                ))
            })
            .when(!features.is_empty(), |d| {
                d.child(line(
                    text.features,
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(features.into_iter().map(|f| chip(f, t.text2, t.control)))
                        .into_any_element(),
                ))
            })
            .child(
                div().flex().justify_end().px(px(16.)).py(px(12.)).child(
                    button("report", text.report_problem, Kind::Standard, &t)
                        .on_click(cx.listener(move |this, _, w, cx| this.open_report(key, rating == Rating::Unknown, w, cx))),
                ),
            )
            .into_any_element()
    }

    fn editor_panel(&self, pad: &PadView, b: u8, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(e) = &self.page.editor else { return div().into_any_element() };
        let key = pad.key;
        let current = pad.profiles.active().bindings.get(&b).cloned();
        let keys_only = native(pad);
        // Without an assignment, a normal button is itself rather than nothing.
        let normal = binding::is_normal(b);

        let tab = |id: &'static str, label: &'static str, which: Tab, cx: &mut Context<Self>| {
            let on = e.tab == which;
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .h(px(30.))
                .px(px(12.))
                .rounded(px(radius::CHIP))
                .cursor_pointer()
                .when(on, |d| d.bg(t.layer).border_1().border_color(t.stroke_strong))
                .when(!on, |d| d.hover(move |s| s.bg(t.layer.opacity(0.5))))
                .child(body(label, if on { t.text } else { t.text2 }).when(on, |d| d.font_weight(gpui::FontWeight::SEMIBOLD)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let Some(e) = this.page.editor.as_mut() else { return };
                    e.tab = which;
                    e.recording = which == Tab::Key;
                    e.other_keys = false;
                    if which == Tab::Key {
                        this.focus.focus(window, cx);
                    }
                    if which == Tab::Nothing {
                        this.bind_now(key, b, None, cx);
                    }
                    if which == Tab::Off {
                        this.bind_now(key, b, Some(Action::Off), cx);
                    }
                    cx.notify();
                }))
        };
        let tabs = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(radius::CONTROL))
            .bg(t.control)
            .when(!keys_only, |d| d.child(tab("tab-xbox", text.tab_xbox, Tab::Xbox, cx)))
            .child(tab("tab-key", text.tab_key, Tab::Key, cx))
            .child(tab("tab-macro", text.tab_macro, Tab::Macro, cx))
            .child(tab("tab-profile", text.profiles.tab, Tab::Profile, cx))
            .when(normal && !keys_only, |d| d.child(tab("tab-off", text.tab_nothing, Tab::Off, cx)))
            .child(tab("tab-nothing", if normal { text.tab_default } else { text.tab_nothing }, Tab::Nothing, cx));

        let content: AnyElement = match e.tab {
            Tab::Xbox => {
                let picked = current.as_ref().and_then(|a| a.xbox().or(a.repeated())).unwrap_or_default();
                let several = e.several;
                let repeat = e.repeat;
                // What a set of picked buttons does: pressed while held, or again and again.
                let does = move |b: Buttons| match b.len() {
                    0 => None,
                    _ if repeat => Some(Action::Repeat(b)),
                    1 => b.iter().next().map(Action::Xbox),
                    _ => Some(Action::Combo(b)),
                };
                let mut grid = div().flex().flex_wrap().gap(px(6.));
                for (i, x) in XboxButton::ALL.into_iter().enumerate() {
                    let on = picked.contains(x);
                    // With several, a button joins or leaves the ones pressed. The only one picked,
                    // clicked again, is let go: the button does nothing, as on the last tab.
                    let action = if on && picked.len() == 1 {
                        None
                    } else if several {
                        does(picked.toggled(x))
                    } else {
                        does(Buttons::of(&[x]))
                    };
                    grid = grid.child(
                        div()
                            .id(("xbox", i))
                            .flex()
                            .items_center()
                            .justify_center()
                            .min_w(px(46.))
                            .h(px(34.))
                            .px(px(8.))
                            .rounded(px(radius::CONTROL))
                            .border_1()
                            .text_size(px(13.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(t.accent).border_color(t.accent).text_color(t.on_accent))
                            .when(!on, |d| d.bg(t.control).border_color(t.stroke).text_color(t.text).hover(move |s| s.bg(t.control_hover)))
                            .child(x.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if action.is_none()
                                    && let Some(e) = this.page.editor.as_mut()
                                {
                                    e.tab = Tab::Nothing;
                                }
                                this.bind_now(key, b, action.clone(), cx);
                            })),
                    );
                }
                let toggle = row(t)
                    .id("xbox-several")
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.layer_hover))
                    .reach_switch(text.xbox_several, several, t)
                    .child(labelled(body(text.xbox_several, t.text), text.xbox_several_desc, t).flex_1())
                    .child(switch(several, text.on, text.off, t))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(e) = this.page.editor.as_mut() else { return };
                        e.several = !e.several;
                        // Back to one button: the first of the ones it pressed.
                        if !e.several
                            && picked.len() > 1
                            && let Some(first) = picked.iter().next()
                        {
                            let one = if e.repeat { Action::Repeat(Buttons::of(&[first])) } else { Action::Xbox(first) };
                            this.bind_now(key, b, Some(one), cx);
                        }
                        cx.notify();
                    }));
                let repeat_toggle = row(t)
                    .id("xbox-repeat")
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.layer_hover))
                    .reach_switch(text.xbox_repeat, repeat, t)
                    .child(labelled(body(text.xbox_repeat, t.text), text.xbox_repeat_desc, t).flex_1())
                    .child(switch(repeat, text.on, text.off, t))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(e) = this.page.editor.as_mut() else { return };
                        e.repeat = !e.repeat;
                        let action = match (e.repeat, picked.len()) {
                            (_, 0) => None,
                            (true, _) => Some(Action::Repeat(picked)),
                            (false, 1) => picked.iter().next().map(Action::Xbox),
                            (false, _) => Some(Action::Combo(picked)),
                        };
                        if action.is_some() {
                            this.bind_now(key, b, action, cx);
                        }
                        cx.notify();
                    }));
                div().flex().flex_col().gap(px(10.)).child(grid).child(toggle).child(repeat_toggle).into_any_element()
            }
            Tab::Key => {
                let shown = match (&current, e.recording) {
                    (_, true) if e.holding != 0 => keycaps(Chord { mods: e.holding, key: 0 }, t),
                    (_, true) => caption(text.listening, t.accent),
                    (Some(Action::Keys(c)), false) => keycaps(*c, t),
                    _ => caption(text.press_key, t.text3),
                };
                let field = div()
                    .id("recorder")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .h(px(42.))
                    .px(px(12.))
                    .rounded(px(radius::CONTROL))
                    .bg(t.control)
                    .border_1()
                    .border_color(if e.recording { t.accent } else { t.stroke })
                    .cursor_pointer()
                    .child(shown)
                    .child(if e.recording { keycap("Esc", t) } else { caption(text.change, t.text2) })
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(e) = this.page.editor.as_mut() {
                            e.recording = !e.recording;
                            e.holding = 0;
                        }
                        this.focus.focus(window, cx);
                        cx.notify();
                    }));
                let pick = |this: &mut Self, key: PadKey, b: u8, c: Chord, cx: &mut Context<Self>| {
                    if let Some(e) = this.page.editor.as_mut() {
                        e.recording = false;
                    }
                    this.bind_now(key, b, Some(Action::Keys(c)), cx);
                };
                div().flex().flex_col().gap(px(10.)).child(field).child(self.other_keys(key, b, pick, text, t, cx)).into_any_element()
            }
            Tab::Macro => self.macro_editor(key, b, remappable(pad), text, t, cx),
            Tab::Profile => {
                let mut choices = div().flex().flex_wrap().gap(px(6.));
                for (i, (label, action)) in
                    [(text.profiles.next, Action::NextProfile), (text.profiles.previous, Action::PreviousProfile)].into_iter().enumerate()
                {
                    let on = current.as_ref() == Some(&action);
                    choices = choices.child(
                        div()
                            .id(("profile-step", i))
                            .flex()
                            .items_center()
                            .h(px(34.))
                            .px(px(12.))
                            .rounded(px(radius::CONTROL))
                            .border_1()
                            .text_size(px(13.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(t.accent).border_color(t.accent).text_color(t.on_accent))
                            .when(!on, |d| d.bg(t.control).border_color(t.stroke).text_color(t.text).hover(move |s| s.bg(t.control_hover)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| this.bind_now(key, b, Some(action.clone()), cx))),
                    );
                }
                div().flex().flex_col().gap(px(10.)).child(choices).child(caption(text.profiles.switch_desc, t.text3)).into_any_element()
            }
            Tab::Off => caption(text.off_desc, t.text3).into_any_element(),
            Tab::Nothing => div().into_any_element(),
        };

        card(t)
            .key_context(crate::ui::EDITOR)
            .track_focus(&self.scopes.editor)
            .on_action(cx.listener(|this, _: &crate::ui::Cancel, window, cx| this.cancel_editor(window, cx)))
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(16.))
            .child(div().flex().child(tabs))
            .child(content)
            .into_any_element()
    }

    /// The link to the keys that cannot be pressed to be picked, Esc among them since it stops a
    /// recording, and their list while it is open; `pick` takes the one clicked.
    fn other_keys(
        &self,
        key: PadKey,
        b: u8,
        pick: fn(&mut Self, PadKey, u8, Chord, &mut Context<Self>),
        text: &'static Text,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.page.editor.as_ref().is_some_and(|e| e.other_keys);
        let mut list = div().flex().flex_wrap().gap(px(6.));
        if open {
            for (i, vk) in keys::OTHER.into_iter().enumerate() {
                let c = Chord { mods: 0, key: vk };
                list = list.child(
                    div()
                        .id(("other", i))
                        .cursor_pointer()
                        .child(keycap(keyboard::key_name(vk), t))
                        .on_click(cx.listener(move |this, _, _, cx| pick(this, key, b, c, cx))),
                );
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().flex().child(button("other-keys", text.other_keys, Kind::Subtle, t).px(px(0.)).text_color(t.accent).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(e) = this.page.editor.as_mut() {
                        e.other_keys = !e.other_keys;
                    }
                    cx.notify();
                }),
            )))
            .when(open, |d| d.child(list))
    }

    /// `xbox`: whether games see a virtual controller, on which the macro can press Xbox buttons.
    fn macro_editor(&self, key: PadKey, b: u8, xbox: bool, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(e) = &self.page.editor else { return div().into_any_element() };
        let mut steps = div().flex().flex_wrap().items_center().gap(px(6.));
        for (i, step) in e.steps.iter().enumerate() {
            let chip = div()
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(32.))
                .pl(px(6.))
                .rounded(px(radius::CONTROL))
                .bg(t.control)
                .border_1()
                .border_color(t.stroke);
            let replacing = e.replacing == Some(i);
            let chip = match *step {
                // Clicked, it waits for the key to put in its place.
                Step::Keys(c) => chip
                    .id(("step", i))
                    .cursor_pointer()
                    .when(replacing, |d| d.border_color(t.accent))
                    .hover(move |s| s.border_color(t.accent))
                    .child(if replacing { caption(text.press_key, t.accent).into_any_element() } else { keycaps(c, t).into_any_element() })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(e) = this.page.editor.as_mut() {
                            e.replacing = if e.replacing == Some(i) { None } else { Some(i) };
                            e.recording = false;
                        }
                        this.focus.focus(window, cx);
                        cx.notify();
                    })),
                Step::Xbox(x) => chip.id(("step", i)).child(xbox_caps(x, t)),
                Step::Wait(ms) => {
                    let nudge = |id: &'static str, label: &'static str, delta: i32, cx: &mut Context<Self>| {
                        div()
                            .id((id, i))
                            .px(px(6.))
                            .text_color(t.text2)
                            .cursor_pointer()
                            .hover(move |s| s.text_color(t.text))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(Step::Wait(ms)) = this.page.editor.as_mut().and_then(|e| e.steps.get_mut(i)) {
                                    *ms = (*ms as i32 + delta).clamp(10, binding::MAX_WAIT_MS as i32) as u16;
                                }
                                this.save_steps(key, cx);
                            }))
                    };
                    chip.id(("step", i))
                        .child(icon(glyph::CLOCK, 12., t.text2))
                        .child(caption(fill(text.wait_ms, ms), t.text))
                        .child(nudge("less", "−", -50, cx))
                        .child(nudge("more", "+", 50, cx))
                }
            };
            steps = steps.child(chip.child(
                div().id(("remove", i)).px(px(6.)).cursor_pointer().child(icon(glyph::DELETE, 12., t.text3)).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(e) = this.page.editor.as_mut()
                            && i < e.steps.len()
                        {
                            e.steps.remove(i);
                        }
                        this.save_steps(key, cx);
                    },
                )),
            ));
        }
        let recording = e.recording;
        let empty = e.steps.is_empty();
        let full = e.steps.len() >= binding::MAX_STEPS;
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(if empty {
                let hint = if xbox { text.macro_empty_xbox } else { text.macro_empty };
                caption(if recording { text.listening } else { hint }, if recording { t.accent } else { t.text3 })
            } else {
                steps
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button(
                            "record",
                            if recording { text.stop } else { text.record },
                            if recording { Kind::Primary } else { Kind::Standard },
                            t,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(e) = this.page.editor.as_mut() {
                                e.recording = !e.recording;
                                e.last_key = None;
                                e.xbox_held = None;
                            }
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .when(!full, |d| {
                        d.child(button("add-wait", text.add_wait, Kind::Standard, t).on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = this.page.editor.as_mut() {
                                e.steps.push(Step::Wait(100));
                            }
                            this.save_steps(key, cx);
                        })))
                    })
                    .when(!empty, |d| {
                        d.child(button("clear", text.clear, Kind::Subtle, t).on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = this.page.editor.as_mut() {
                                e.steps.clear();
                                e.recording = false;
                            }
                            this.bind_now(key, b, None, cx);
                        })))
                    }),
            )
            .when(!full, |d| {
                // In place of the step being changed, or a step at the end, as a wait is added.
                let pick = |this: &mut Self, key: PadKey, _: u8, c: Chord, cx: &mut Context<Self>| {
                    if let Some(e) = this.page.editor.as_mut() {
                        match e.replacing.take().filter(|&i| i < e.steps.len()) {
                            Some(i) => e.steps[i] = Step::Keys(c),
                            None if e.steps.len() < binding::MAX_STEPS => e.steps.push(Step::Keys(c)),
                            None => {}
                        }
                    }
                    this.save_steps(key, cx);
                };
                d.child(self.other_keys(key, b, pick, text, t, cx))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod color_tests {
    use super::parse_rgb;

    #[test]
    fn rgb_accepts_full_colors_and_rejects_partial_or_non_hex_input() {
        assert_eq!(parse_rgb("#00aAFF"), Some([0, 170, 255]));
        assert_eq!(parse_rgb("000000"), Some([0, 0, 0]));
        assert_eq!(parse_rgb(" FFFFFF "), Some([255; 3]));
        for s in ["", "#", "#12345", "#1234567", "#GG0000", "汉字"] {
            assert_eq!(parse_rgb(s), None, "{s}");
        }
    }
}

#[cfg(test)]
mod trouble_tests {
    use super::trouble;
    use crate::demo::pad;
    use open_controller_core::PadKey;
    use open_controller_core::Role;
    use open_controller_core::device::Brand;
    use open_controller_core::extras::{Family, Hint};
    use open_controller_core::i18n::{self, Lang};

    #[test]
    fn every_xinput_pad_and_every_hint_gets_a_question() {
        let text = i18n::text(Lang::En);
        let mut p = pad(PadKey::Device(1), "Controller (Flydigi 2.4G x360)", Brand::Other, Family::Xbox, (0x045E, 0x028E));
        assert_eq!(trouble(text, &p), None, "a virtual controller without a hint");
        p.role = Role::Native { player: None };
        assert_eq!(trouble(text, &p), Some((text.extras_missing, text.extras_missing_xinput)));
        p.hint = Some(Hint::EightBitDoSwitchD);
        assert_eq!(trouble(text, &p), Some((text.extras_missing, text.hint_8bitdo_switch)));
        p.hint = Some(Hint::SteamInput);
        assert_eq!(trouble(text, &p), Some((text.steam_question, text.hint_steam)));
        p.hint = Some(Hint::Switch2Unsupported);
        assert_eq!(trouble(text, &p), Some((text.switch2_question, text.hint_switch2)));
        p.hint = Some(Hint::FlydigiThirdParty);
        assert_eq!(trouble(text, &p), Some((text.extras_missing, text.hint_flydigi)));
        p.hint = Some(Hint::FlydigiXInputMode);
        assert_eq!(trouble(text, &p), Some((text.extras_missing, text.hint_flydigi_xinput)));
        p.hint = Some(Hint::FlydigiAppOpen);
        assert_eq!(trouble(text, &p), Some((text.extras_missing, text.hint_flydigi_app)));
    }
    #[cfg(windows)]
    #[test]
    fn only_a_pad_with_another_mode_hears_about_xinput_mode() {
        use super::{mode_hint, xinput_mode};
        let text = i18n::text(Lang::Pt);
        let mut p = pad(PadKey::Device(1), "8BitDo Ultimate 2.4G", Brand::EightBitDo, Family::Xbox, (0x2DC8, 0x3106));
        assert!(!xinput_mode(&p), "a virtual controller");
        p.role = Role::Native { player: Some(0) };
        assert!(xinput_mode(&p));
        assert_eq!(mode_hint(text, &p), None, "no hint, no way out to tell");
        p.hint = Some(Hint::EightBitDoSwitchD);
        assert_eq!(mode_hint(text, &p), Some(text.hint_8bitdo_switch));
        p.hint = Some(Hint::SteamInput);
        assert_eq!(mode_hint(text, &p), None, "not about its mode");
        p.brand = Brand::Xbox;
        assert!(!xinput_mode(&p), "an Xbox controller has no other mode");
        p.brand = Brand::Other;
        p.family = Family::Handheld;
        assert!(!xinput_mode(&p), "a handheld's own pad");
    }
}
