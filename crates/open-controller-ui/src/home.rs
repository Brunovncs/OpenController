//! The first screen: every controller as a tile with its drawing, live, and a tile to connect
//! another one. Whatever keeps controllers from working shows above them.

use crate::Connection;
use crate::art;
use crate::theme::{Theme, icon as glyph, layout, radius};
use crate::ui::MainView;
use crate::widgets::{
    Kind, Reach, battery, body, button, caption, card, chip, display, icon, icon_label_button, info_tip, player_mark, strong, title,
    with_tip,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
};
use open_controller_core::binding;
use open_controller_core::device::{Link, Power};
use open_controller_core::extras::Family;
use open_controller_core::i18n::{Text, fill};
use open_controller_core::ipc::ToTray;
use open_controller_core::profile::Output;
use open_controller_core::unlisted::{self, Unlisted};
use open_controller_core::{PadKey, PadView, Role};

const TILE_MIN_W: f32 = 248.;
const TILE_H: f32 = 280.;
const GAP: f32 = 16.;

/// Where pairing a controller is done, on systems that have one page for it.
const BLUETOOTH_SETTINGS: Option<&str> = if cfg!(windows) {
    Some("ms-settings:bluetooth")
} else if cfg!(target_os = "macos") {
    Some("x-apple.systempreferences:com.apple.BluetoothSettings")
} else {
    None
};
const ART_SCALE: f32 = 0.74;

pub fn link_name(t: &Text, l: Link) -> &'static str {
    match l {
        Link::Usb => t.usb,
        Link::Bluetooth => t.bluetooth,
        Link::Dongle => t.dongle,
        Link::Wireless => t.wireless,
        Link::Unknown => "",
    }
}

/// The player number games give the controller, if any.
pub fn player(role: &Role) -> Option<u8> {
    match role {
        Role::Virtual { player } | Role::Waiting { player, .. } | Role::Native { player } => *player,
        _ => None,
    }
}

/// A controller that can trade players with another: one games see as an Xbox controller, with a
/// player number.
#[derive(Clone)]
struct Seat {
    key: PadKey,
    player: u8,
    name: SharedString,
}

fn seat(pad: &PadView) -> Option<Seat> {
    let ds4 = pad.profiles.output == Output::DualShock4 && crate::tuning::can_choose_output(pad);
    match pad.role {
        Role::Virtual { player: Some(player) } if matches!(pad.key, PadKey::Slot(_)) && !ds4 => {
            Some(Seat { key: pad.key, player, name: pad.name.clone().into() })
        }
        _ => None,
    }
}

/// What the top left corner of a tile says about the controller's player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Corner {
    /// Numbers 1 to 4 to trade players with another controller, this one's lit.
    Picker(u8),
    /// The number Windows gave an Xbox controller it hands to games itself, which only it sets.
    Fixed(u8),
    /// A pad in XInput mode, which says so and why, with the number Windows gave it.
    XInput(Option<u8>),
    /// What the controller is to games, as [`status`] words it.
    Status,
}

/// The corner for this controller, with `seats` controllers able to trade players.
fn corner(pad: &PadView, seats: usize) -> Corner {
    if crate::detail::xinput_mode(pad) {
        return Corner::XInput(player(&pad.role));
    }
    if let Some(s) = seat(pad).filter(|_| seats >= 2) {
        return Corner::Picker(s.player);
    }
    match player(&pad.role) {
        Some(n) if cfg!(windows) && crate::detail::native(pad) => Corner::Fixed(n),
        _ => Corner::Status,
    }
}

/// A chip over the top of a tile's drawing; the caller puts it on a side.
fn badge(t: &Theme) -> Div {
    div()
        .absolute()
        .top(px(12.))
        .flex()
        .items_center()
        .h(px(24.))
        .rounded(px(radius::CHIP))
        .bg(t.layer.opacity(0.85))
        .border_1()
        .border_color(t.stroke)
}

/// Player numbers 1 to 4, this controller's lit. With `seats`, a number another controller holds
/// trades players with it, as dragging one tile onto the other does; without, they only show.
fn numbers(i: usize, me: PadKey, player: u8, seats: Option<&[Seat]>, text: &'static Text, t: &Theme, cx: &mut Context<MainView>) -> Div {
    let mut row = div().flex().items_center().gap(px(2.));
    for n in 0..4u8 {
        let lit = n == player;
        let partner = seats.and_then(|s| s.iter().find(|s| s.player == n && s.key != me)).cloned();
        let label = match &partner {
            Some(p) => fill(text.players.swap_with, &p.name),
            None => fill(text.player, n + 1),
        };
        let cell = div()
            .id(("seat", i * 4 + usize::from(n)))
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.))
            .rounded(px(4.))
            .text_size(px(11.))
            .when(lit, |d| d.bg(t.accent).text_color(t.on_accent).font_weight(gpui::FontWeight::SEMIBOLD))
            .when(!lit && partner.is_some(), |d| d.text_color(t.text).hover(move |s| s.bg(t.control_hover)))
            .when(!lit && partner.is_none(), |d| d.text_color(t.text3))
            .reach(gpui::Role::Button, label.clone(), t)
            .child(format!("{}", n + 1));
        row = row.child(match partner {
            Some(p) => with_tip(cell.cursor_pointer(), label, t)
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.send(ToTray::SwapPlayers(me, p.key), cx);
                })),
            None => cell,
        });
    }
    row
}

/// "Player 2", "Reconnecting, 4 s" and the like: what the controller is to games right now.
/// Empty for a DualShock 4 shown to games as one, which its name already says.
pub fn status(pad: &PadView, text: &Text) -> String {
    match &pad.role {
        Role::Virtual { .. } if pad.profiles.output == Output::DualShock4 && crate::tuning::can_choose_output(pad) => {
            if pad.family == Family::DualShock4 { String::new() } else { text.status_ds4.to_string() }
        }
        Role::Virtual { player: Some(n) } | Role::Native { player: Some(n) } => fill(text.player, n + 1),
        Role::Virtual { player: None } => text.fifth.to_string(),
        Role::Native { player: None } => text.native.to_string(),
        Role::Waiting { remaining, .. } => fill(text.reconnecting, remaining.as_secs() + 1),
        // A flight stick or a wheel SDL has no layout for goes to games as it is.
        Role::Unmapped if pad.form.left_as_is() => text.kept_native.to_string(),
        Role::Unmapped => text.unmapped.to_string(),
        Role::Unavailable => text.unavailable.to_string(),
        Role::Idle => text.idle.to_string(),
        Role::KeptNative => text.kept_native.to_string(),
    }
}

/// The battery as a glyph and a percentage, with a bolt while it charges, or `None` when the
/// controller does not say.
pub fn power(pad: &PadView, text: &Text, t: &Theme) -> Option<Div> {
    let (level, charging) = match pad.power {
        Power::Battery(Some(p)) => (Some(p), false),
        Power::Charging(p) => (p, true),
        Power::Charged => (Some(100), true),
        _ => return None,
    };
    let low = !charging && level.is_some_and(|l| l <= 15);
    let color = if low { t.critical } else { t.text2 };
    let label = match level {
        Some(p) => format!("{p}%"),
        None => text.charging.to_string(),
    };
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .when(charging, |d| d.child(icon(glyph::BOLT, 12., t.success)))
            .when_some(level, |d, l| d.child(battery(l, low, t)))
            .child(caption(label, color)),
    )
}

/// The connections in a line, Bluetooth by its symbol, named when the pointer rests on it.
pub fn link_line(pad: &PadView, text: &Text, t: &Theme) -> Div {
    let mut line = div().flex().items_center().gap(px(4.)).min_w(px(0.));
    for (i, &l) in pad.links.iter().filter(|&&l| !link_name(text, l).is_empty()).enumerate() {
        if i > 0 {
            line = line.child(caption("+", t.text3));
        }
        line = match l {
            Link::Bluetooth => line.child(with_tip(
                div().id(SharedString::from(format!("bluetooth-{:?}", pad.key))).child(icon(glyph::BLUETOOTH, 14., t.text3)),
                text.bluetooth,
                t,
            )),
            _ => line.child(caption(link_name(text, l), t.text3).truncate()),
        };
    }
    line
}

/// The connections as chips: USB, Bluetooth, Receiver. They sit on the page, not on a card: raised
/// like a card, so they show on the light page too.
pub fn links(pad: &PadView, text: &Text, t: &Theme) -> Div {
    let names = pad.links.iter().map(|&l| link_name(text, l)).filter(|s| !s.is_empty());
    div().flex().flex_wrap().gap(px(6.)).children(names.map(|n| chip(n, t.text2, t.layer).border_1().border_color(t.stroke)))
}

/// Whether OpenController stayed down after crashing too often, which the window says for as
/// long as it is open. The note is taken when first asked for.
fn stopped_after_crashes() -> bool {
    static STOPPED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STOPPED.get_or_init(|| open_controller_core::log::take_stopped(&open_controller_core::paths::data_dir()))
}

pub fn banner(message: String, action: Option<AnyElement>, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .mb(px(20.))
        .rounded(px(radius::CARD))
        .bg(t.caution_layer)
        .border_1()
        .border_color(t.stroke)
        .child(icon(glyph::WARNING, 16., t.caution))
        .child(body(message, t.text).flex_1().min_w(px(0.)))
        .children(action)
}

/// A controller being dragged onto another, to trade players with it; also its drag image.
#[derive(Clone)]
pub struct DraggedPad {
    key: PadKey,
    /// Shown to games as a DualShock 4: it trades players only with another one.
    ds4: bool,
    name: String,
    theme: Theme,
}

impl Render for DraggedPad {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .h(px(36.))
            .rounded(px(radius::CONTROL))
            .bg(t.layer)
            .border_1()
            .border_color(t.accent)
            .shadow_lg()
            .text_color(t.text)
            .child(icon(glyph::BUTTONS, 14., t.accent))
            .child(caption(self.name.clone(), t.text))
    }
}

/// The controllers the first screen shows, by their place in the snapshot.
#[derive(Debug, PartialEq)]
struct Listing {
    on: Vec<usize>,
    /// The hidden ones, shown after the others when `open`.
    off: Vec<usize>,
    open: bool,
    /// Whether the button that shows and hides them has anything to do.
    toggle: bool,
}

fn listing(pads: &[PadView], unlisted: &Unlisted, asked: bool) -> Listing {
    let (off, on): (Vec<usize>, Vec<usize>) = (0..pads.len()).partition(|&i| unlisted.has(&pads[i]));
    // With every controller hidden by hand the screen would say none is connected: they show.
    let forced = on.is_empty() && off.iter().any(|&i| !unlisted::starts_off(&pads[i]));
    Listing { open: !off.is_empty() && (asked || forced), toggle: !off.is_empty() && !forced, on, off }
}

/// The eye on a tile: open on a controller in the list, closed on a hidden one.
fn eye(i: usize, pad: &PadView, off: bool, text: &'static Text, t: &Theme, cx: &mut Context<MainView>) -> impl IntoElement + use<> {
    let (glyph, label) = if off { (glyph::EYE_CLOSED, text.unlisted.show) } else { (glyph::EYE, text.unlisted.hide) };
    let key = unlisted::key(pad);
    let (hover, pressed) = (t.control, t.control_hover);
    let d = div()
        .id(("eye", i))
        .debug_selector(|| format!("eye-{i}"))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        // In line with the name's first line and the battery below, without making the row taller.
        .mt(px(-3.))
        .mr(px(-6.))
        .rounded(px(radius::CONTROL))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .reach(gpui::Role::Button, format!("{label}: {}", pad.name), t)
        .child(icon(glyph, 16., t.text2));
    with_tip(d, label, t).on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(
        move |this, _, _, cx| {
            cx.stop_propagation();
            this.send(ToTray::Unlist { key: key.clone(), off: !off }, cx);
        },
    ))
}

impl MainView {
    #[allow(clippy::too_many_arguments)]
    fn tile(
        &mut self,
        i: usize,
        pad: &PadView,
        off: bool,
        seats: &[Seat],
        width: f32,
        text: &'static Text,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let away = matches!(pad.role, Role::Waiting { .. } | Role::Unmapped | Role::Unavailable | Role::Idle) || off;
        let n = player(&pad.role);
        let shown_status = status(pad, text);
        // So a button that does something else is not taken for a broken one.
        let remapped = crate::detail::remappable(pad) && binding::remaps_normal(pad.bindings());
        let corner = corner(pad, seats.len());
        // The top left corner: the player, picked here while another controller can trade, or
        // what the controller is to games.
        let corner_chip: Option<AnyElement> = match corner {
            Corner::Picker(p) => Some(
                badge(&t)
                    .left(px(12.))
                    .gap(px(6.))
                    .pl(px(8.))
                    .pr(px(3.))
                    .child(player_mark(Some(p), &t))
                    .child(numbers(i, key, p, Some(seats), text, &t, cx))
                    .into_any_element(),
            ),
            Corner::Fixed(n) => Some(
                with_tip(
                    badge(&t)
                        .id(("fixed", i))
                        .left(px(12.))
                        .gap(px(6.))
                        .pl(px(8.))
                        .pr(px(3.))
                        .child(player_mark(Some(n), &t))
                        .child(numbers(i, key, n, None, text, &t, cx)),
                    text.players.fixed,
                    &t,
                )
                .into_any_element(),
            ),
            Corner::XInput(n) => Some(
                with_tip(
                    badge(&t)
                        .id(("xinput", i))
                        .left(px(12.))
                        .gap(px(4.))
                        .px(px(8.))
                        .child(icon(glyph::INFO, 12., t.text2))
                        .child(caption(text.xinput.chip, t.text2))
                        .when_some(n, |d, n| d.child(numbers(i, key, n, None, text, &t, cx))),
                    text.xinput.notice,
                    &t,
                )
                .into_any_element(),
            ),
            Corner::Status if !shown_status.is_empty() => Some(
                badge(&t)
                    .left(px(12.))
                    .max_w(px(width - if remapped { 150. } else { 24. }))
                    .overflow_hidden()
                    .gap(px(6.))
                    .px(px(8.))
                    .when_some(n, |d, n| d.child(player_mark(Some(n), &t)))
                    .child(caption(shown_status, if away { t.text3 } else { t.text2 }).min_w(px(0.)).truncate())
                    .into_any_element(),
            ),
            Corner::Status => None,
        };
        let remapped_chip = remapped.then(|| {
            with_tip(
                badge(&t)
                    .id(("remapped", i))
                    .right(px(12.))
                    .gap(px(4.))
                    .px(px(8.))
                    .child(icon(glyph::BUTTONS, 12., t.text2))
                    .child(caption(text.remapped, t.text2)),
                text.remapped_hint,
                &t,
            )
        });
        let stage = crate::widgets::stage(&t)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(184.))
            // Clear of the player badge in the corner.
            .pt(px(22.))
            .rounded_t(px(radius::TILE))
            .relative()
            .child(div().when(away, |d| d.opacity(0.45)).child(self.drawing(pad, art::Place::Tile, ART_SCALE, cx)))
            .children(corner_chip)
            .children(remapped_chip);
        // Controllers with a virtual controller can trade players by dragging one onto another.
        let swappable = matches!(key, PadKey::Slot(_)) && pad.role != Role::KeptNative;
        let ds4 = pad.profiles.output == Output::DualShock4 && crate::tuning::can_choose_output(pad);
        let dragged = DraggedPad { key, ds4, name: pad.name.clone(), theme: t };
        div()
            .id(("tile", i))
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h(px(TILE_H))
            .overflow_hidden()
            .rounded(px(radius::TILE))
            .bg(t.layer)
            .border_1()
            .border_color(if off { t.text3 } else { t.stroke })
            .when(off, |d| d.border_2().border_dashed())
            .cursor_pointer()
            .hover(move |s| s.bg(t.layer_hover).border_color(t.stroke_strong))
            .reach(gpui::Role::Button, pad.name.clone(), &t)
            .aria_description(status(pad, text))
            .on_click(cx.listener(move |this, _, _, cx| this.open(key, cx)))
            .when(swappable, |d| {
                d.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<DraggedPad>(
                        move |s, d, _, _| if d.key != key && d.ds4 == ds4 { s.border_color(t.accent).bg(t.accent_soft) } else { s },
                    )
                    .on_drop(cx.listener(move |this, d: &DraggedPad, _, cx| {
                        if d.key != key && d.ds4 == ds4 {
                            this.send(ToTray::SwapPlayers(d.key, key), cx);
                        }
                    }))
            })
            .child(stage)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .justify_between()
                    .px(px(16.))
                    .pt(px(12.))
                    .pb(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .child(title(pad.name.clone(), if away { t.text2 } else { t.text }).flex_1().min_w(px(0.)).line_clamp(2))
                            .child(eye(i, pad, off, text, &t, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(link_line(pad, text, &t))
                            .children(power(pad, text, &t)),
                    ),
            )
            .into_any_element()
    }

    /// Nothing connected: the two ways to connect one, and where to look when it does not show up,
    /// in the middle of the page.
    fn empty_state(&self, text: &'static Text) -> AnyElement {
        let t = self.theme;
        let e = text.empty;
        let way = |glyph: &'static str, heading: &'static str, line: &'static str| {
            card(&t)
                .flex()
                .flex_col()
                .gap(px(10.))
                .flex_1()
                .min_w(px(220.))
                .p(px(18.))
                .child(div().flex().items_center().gap(px(10.)).child(icon(glyph, 16., t.accent)).child(strong(heading, t.text)))
                .child(body(line, t.text2))
        };
        let open = |id: &'static str, label: &'static str, url: &'static str| {
            icon_label_button(id, glyph::OPEN, label, Kind::Subtle, &t).on_click(move |_, _, cx| cx.open_url(url))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(28.))
            .py(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .child(div().flex().items_center().justify_center().size(px(64.)).rounded_full().bg(t.accent_soft).child(icon(
                        glyph::BUTTONS,
                        28.,
                        t.accent,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .max_w(px(440.))
                            .child(title(e.title, t.text))
                            .child(body(e.body, t.text2).text_center()),
                    ),
            )
            .child(
                div().flex().flex_wrap().gap(px(12.)).w_full().max_w(px(560.)).child(way(glyph::PLUG, e.cable_title, e.cable_body)).child(
                    way(glyph::BLUETOOTH, e.bluetooth_title, e.bluetooth_body).children(BLUETOOTH_SETTINGS.map(|url| {
                        div().flex().mt(px(4.)).child(
                            icon_label_button("bluetooth-empty", glyph::OPEN, e.bluetooth_settings, Kind::Standard, &t)
                                .on_click(move |_, _, cx| cx.open_url(url)),
                        )
                    })),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .gap(px(4.))
                    .child(caption(e.not_showing, t.text3).mr(px(4.)))
                    .child(open("empty-help", e.help, e.help_url))
                    .child(open("empty-list", e.list, e.list_url)),
            )
            .into_any_element()
    }

    pub fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let model = self.model.read(cx);
        let text = model.text();
        let snap = model.snapshot.clone();
        let connection = model.connection.clone();
        let other_version = model.other_version.clone();

        let requirements = |cx: &mut Context<Self>| {
            button("requirements", text.see_requirements, Kind::Standard, &t)
                .on_click(cx.listener(|this, _, _, cx| this.settings(cx)))
                .into_any_element()
        };
        let problem = match connection {
            Connection::Connecting => None,
            Connection::Starting => Some((text.link_starting.to_string(), None)),
            Connection::Lost => Some((text.link_lost.to_string(), None)),
            Connection::Down => Some((text.tray_off.to_string(), None)),
            Connection::Up(_) => {
                if let Some(v) = other_version {
                    let restart = button("restart", text.restart, Kind::Standard, &t)
                        .on_click(cx.listener(|this, _, _, cx| this.model.update(cx, |m, cx| m.restart_resident(cx))))
                        .into_any_element();
                    Some((fill(text.other_version, v), Some(restart)))
                } else if let Some(e) = &snap.sdl_error {
                    Some((format!("SDL: {e}"), Some(requirements(cx))))
                } else {
                    crate::requirements::attention(&snap, text)
                        .map(|m| (m.to_string(), Some(requirements(cx))))
                        .or_else(|| self.ds3_banner(cx))
                        .or_else(|| {
                            (!self.model.read(cx).demo && stopped_after_crashes()).then(|| (text.errors.crash_stopped.to_string(), None))
                        })
                }
            }
        };
        let banner = problem.map(|(message, action)| banner(message, action, &t));

        // As many columns as fit, the tiles stretched to fill the row.
        let width = (crate::frame::inner_width(window) - 2. * layout::GUTTER).min(layout::MAX_W - 2. * layout::GUTTER);
        let cols = ((width + GAP) / (TILE_MIN_W + GAP)).floor().max(1.);
        let tile_w = ((width - GAP * (cols - 1.)) / cols).floor();
        let mut grid = div().flex().flex_wrap().gap(px(GAP));
        let seats: Vec<Seat> = snap.pads.iter().filter_map(seat).collect();
        let list = listing(&snap.pads, &self.model.read(cx).unlisted, self.show_hidden);
        for &i in &list.on {
            grid = grid.child(self.tile(i, &snap.pads[i], false, &seats, tile_w, text, cx));
        }
        for &i in list.off.iter().filter(|_| list.open) {
            grid = grid.child(self.tile(i, &snap.pads[i], true, &seats, tile_w, text, cx));
        }
        let any = !list.on.is_empty() || list.open;
        let hidden = list.toggle.then(|| {
            let glyph = if list.open { glyph::EYE } else { glyph::EYE_CLOSED };
            icon_label_button("hidden", glyph, fill(text.unlisted.hidden, list.off.len()), Kind::Subtle, &t)
                .debug_selector(|| "hidden".into())
                .aria_expanded(list.open)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_hidden = !this.show_hidden;
                    cx.notify();
                }))
        });
        let connect = BLUETOOTH_SETTINGS.filter(|_| any).map(|url| {
            icon_label_button("connect", glyph::ADD, text.connect_tile, Kind::Standard, &t).on_click(move |_, _, cx| cx.open_url(url))
        });
        let swap_hint = snap.pads.iter().filter(|p| matches!(p.key, PadKey::Slot(_)) && p.role != Role::KeptNative).count() >= 2;

        div()
            .flex()
            .flex_col()
            .flex_1()
            // With nothing connected the middle of the page says it, under no title.
            .when(any || hidden.is_some(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .pb(px(20.))
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(px(12.))
                                .flex_1()
                                .min_w(px(0.))
                                .when(any, |d| d.child(display(text.controllers, t.text)))
                                .when(swap_hint, |d| d.child(info_tip("swap-tip", text.swap_hint, &t).mb(px(7.)))),
                        )
                        .children(hidden)
                        .children(connect),
                )
            })
            .children(banner)
            .when(!any, |d| d.child(self.empty_state(text)))
            .when(any, |d| d.child(grid))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Corner, Listing, corner, listing, seat};
    use crate::demo::pad;
    use open_controller_core::device::Brand;
    use open_controller_core::extras::Family;
    use open_controller_core::profile::Output;
    use open_controller_core::unlisted::{self, Unlisted};
    use open_controller_core::{PadKey, Role};

    #[test]
    fn hidden_controllers_go_to_the_end_and_never_leave_the_screen_empty() {
        let a = pad(PadKey::Slot(1), "DualSense", Brand::PlayStation, Family::DualSense, (0x054C, 0x0CE6));
        let b = pad(PadKey::Slot(2), "8BitDo", Brand::EightBitDo, Family::EightBitDoFour, (0x2DC8, 0x6012));
        let mut touch = pad(PadKey::Device(3), "Virtual Multitouch Device", Brand::Other, Family::Other, (0x001F, 0xBA1C));
        (touch.role, touch.store) = (Role::Unmapped, None);
        let mut u = Unlisted::default();
        let pads = [a.clone(), b.clone()];
        assert_eq!(listing(&pads, &u, true), Listing { on: vec![0, 1], off: vec![], open: false, toggle: false }, "none hidden: no button");
        u.set(unlisted::key(&a), true);
        assert_eq!(listing(&pads, &u, false), Listing { on: vec![1], off: vec![0], open: false, toggle: true });
        assert_eq!(listing(&pads, &u, true), Listing { on: vec![1], off: vec![0], open: true, toggle: true });
        // The only one connected hidden: it shows, so it can be brought back.
        assert_eq!(listing(&pads[..1], &u, false), Listing { on: vec![], off: vec![0], open: true, toggle: false });
        // Only a device that is no controller: the screen says how to connect one.
        assert_eq!(listing(&[touch.clone()], &u, false), Listing { on: vec![], off: vec![0], open: false, toggle: true });
        assert_eq!(listing(&[touch, b], &u, false), Listing { on: vec![1], off: vec![0], open: false, toggle: true });
    }

    #[test]
    fn only_a_numbered_virtual_xbox_controller_takes_a_seat() {
        let mut p = pad(PadKey::Slot(3), "8BitDo Ultimate 2 Wireless", Brand::EightBitDo, Family::Xbox, (0x2DC8, 0x6012));
        p.role = Role::Virtual { player: Some(1) };
        let s = seat(&p).expect("a seat");
        assert_eq!((s.key, s.player), (PadKey::Slot(3), 1));
        p.role = Role::Virtual { player: None };
        assert!(seat(&p).is_none(), "a fifth controller has no number to trade");
        p.role = Role::Native { player: Some(1) };
        assert!(seat(&p).is_none(), "Windows numbers an XInput controller");
        p.role = Role::KeptNative;
        assert!(seat(&p).is_none());
        p.role = Role::Virtual { player: Some(1) };
        p.key = PadKey::Device(7);
        assert!(seat(&p).is_none(), "no slot to trade");
        let mut ds = pad(PadKey::Slot(4), "DualSense", Brand::PlayStation, Family::DualSense, (0x054C, 0x0CE6));
        ds.role = Role::Virtual { player: Some(2) };
        ds.profiles.output = Output::DualShock4;
        // macOS makes no virtual controllers, so there is no DualShock 4 to pick.
        if open_controller_core::platform::DS4_OUTPUT {
            assert!(seat(&ds).is_none(), "games see a DualShock 4, which XInput does not number");
        }
    }

    #[test]
    fn the_player_is_picked_on_the_tile_only_with_someone_to_trade_with() {
        // Issue 23: two controllers in their own slots trade players from the tile.
        let mut p = pad(PadKey::Slot(1), "8BitDo Ultimate 3", Brand::EightBitDo, Family::EightBitDoFour, (0x2DC8, 0x202F));
        p.role = Role::Virtual { player: Some(1) };
        assert_eq!(corner(&p, 2), Corner::Picker(1));
        assert_eq!(corner(&p, 1), Corner::Status, "alone, its status says which player it is");
        p.role = Role::Virtual { player: None };
        assert_eq!(corner(&p, 4), Corner::Status, "a fifth controller has no number to trade");
        p.role = Role::Waiting { player: Some(1), remaining: std::time::Duration::from_secs(3) };
        assert_eq!(corner(&p, 2), Corner::Status, "reconnecting says so");
    }

    #[test]
    fn a_controller_games_read_directly_shows_the_number_windows_gave_it() {
        // Issue 23: the 8BitDo pads were in XInput mode, which Windows numbers itself.
        let mut eightbitdo = pad(PadKey::Device(2), "8BitDo Pro 3", Brand::EightBitDo, Family::EightBitDoFour, (0x2DC8, 0x310B));
        eightbitdo.role = Role::Native { player: Some(0) };
        let mut xbox = pad(PadKey::Device(3), "Xbox Wireless Controller", Brand::Xbox, Family::Xbox, (0x045E, 0x0B13));
        xbox.role = Role::Native { player: Some(1) };
        if cfg!(windows) {
            assert_eq!(corner(&eightbitdo, 2), Corner::XInput(Some(0)), "says it is in XInput mode, with its number");
            assert_eq!(corner(&xbox, 2), Corner::Fixed(1), "an Xbox controller has no other mode to suggest");
        } else {
            assert_eq!(corner(&eightbitdo, 2), Corner::Status);
            assert_eq!(corner(&xbox, 2), Corner::Status);
        }
        xbox.role = Role::KeptNative;
        assert_eq!(corner(&xbox, 2), Corner::Status, "one chosen to stay as it is says so");
    }
}
