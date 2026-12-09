//! A controller's Motion section, aiming with the gyro with what it does live, and its
//! pressure-sensitive buttons. Both edit the chosen profile and apply as they are changed; the
//! Sticks section is in `sticks.rs`, the experimental cards in `lab.rs`.

use crate::detail::{place_name, printed_name};
use crate::numbers::{heading, setting};
use crate::theme::{Theme, icon as glyph, radius};
use crate::ui::MainView;
use crate::widgets::Reach;
use crate::widgets::{self, body, caption, card, icon, labelled, row, switch};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Bounds, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, canvas, div, point, px,
};
use open_controller_core::binding::Bindings;
use open_controller_core::i18n::Text;
use open_controller_core::mapping::{self, button};
use open_controller_core::number;
use open_controller_core::platform;
use open_controller_core::profile::{Acceleration, DpadStick, Edit, Gyro, GyroMode, Output, Pressure, StickAxis};
use open_controller_core::{PadKey, PadView, Role};

/// A row of choices that edits the controller's profile, its default marked.
#[allow(clippy::too_many_arguments)]
fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    choices: Vec<(T, SharedString)>,
    picked: T,
    default: Option<T>,
    t: &Theme,
    on_pick: impl Fn(T) -> Edit + 'static,
    key: PadKey,
    cx: &mut Context<MainView>,
) -> Div {
    widgets::segmented_marked(id, choices, picked, default, t, cx, move |this, v, cx| this.edit_now(key, on_pick(v), cx))
}

/// What the gyro does now: the dot it adds to the right stick, dim while paused, and how fast the
/// controller turns against where Steady slow movements stops calming it.
fn aim_block(pad: &PadView, g: Gyro, text: &'static Text, t: &Theme) -> Div {
    let u = text.tuning;
    let on = pad.gyro_on;
    let speed = pad.gyro.map(|[pitch, yaw, _]| pitch.hypot(yaw).to_degrees());
    let state = match speed {
        None => Some(caption(text.lab.waiting, t.text2)),
        Some(_) if !on => Some(caption(u.aim_paused, t.text2)),
        Some(_) => None,
    };
    let full = SPEED_SCALE;
    let mut bar = div().relative().w(px(200.)).h(px(8.)).rounded(px(radius::CHIP)).bg(t.control).overflow_hidden().child(
        div().absolute().left_0().top_0().h_full().w(gpui::relative((speed.unwrap_or(0.) / full).min(1.))).bg(if on {
            t.accent
        } else {
            t.text3
        }),
    );
    if g.tightening > 0 {
        let mark = (f32::from(g.tightening) / full).min(1.);
        bar = bar
            .child(div().absolute().left_0().top_0().h_full().w(gpui::relative(mark)).bg(t.text3.opacity(0.25)))
            .child(div().absolute().top_0().h_full().left(gpui::relative(mark)).w(px(2.)).bg(t.text));
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(20.))
        .child(div().rounded(px(radius::CONTROL)).bg(t.control).child(aim_view(pad.aim, on, t)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(state)
                .child(labelled(caption(u.aim_speed, t.text), u.aim_speed_tip, t))
                .child(bar)
                .child(caption(u.aim_desc, t.text2).max_w(px(260.))),
        )
}

/// Speeds the turn speed's bar shows, in degrees a second: past Steady slow movements' highest,
/// short of a flick.
const SPEED_SCALE: f32 = 60.;

/// The gyro's push on the right stick as a dot on a stick's travel, dim while paused.
fn aim_view(aim: (i16, i16), on: bool, t: &Theme) -> impl IntoElement {
    use crate::sticks::{INSET, PLOT, disc, line, ring};
    let t = *t;
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let r = PLOT / 2. - INSET;
            let c = bounds.origin + point(px(PLOT / 2.), px(PLOT / 2.));
            ring(c, r, 1., if on { t.stroke_strong } else { t.stroke }, window);
            line(c - point(px(5.), px(0.)), c + point(px(5.), px(0.)), 1., t.stroke_strong, window);
            line(c - point(px(0.), px(5.)), c + point(px(0.), px(5.)), 1., t.stroke_strong, window);
            // Xbox sticks count up as positive, the screen down.
            let v = [f32::from(aim.0) / 32767., -f32::from(aim.1) / 32767.];
            let len = v[0].hypot(v[1]);
            let k = if len > 1.08 { 1.08 / len } else { 1. };
            disc(c + point(px(v[0] * k * r), px(v[1] * k * r)), 5., if on { t.accent } else { t.text3 }, window);
        },
    )
    .w(px(PLOT))
    .h(px(PLOT))
}

/// The axes a pair can move, each stick's across and up and down.
pub fn axis_choices(text: &Text) -> Vec<(StickAxis, SharedString)> {
    vec![
        (StickAxis::Off, text.off.into()),
        (StickAxis::LeftX, format!("{} ↔", text.stick_left).into()),
        (StickAxis::LeftY, format!("{} ↕", text.stick_left).into()),
        (StickAxis::RightX, format!("{} ↔", text.stick_right).into()),
        (StickAxis::RightY, format!("{} ↕", text.stick_right).into()),
    ]
}

/// A pressure-sensitive button's name, as printed on a PlayStation controller.
fn pressure_name(text: &Text, b: u32) -> SharedString {
    match b {
        button::SOUTH => text.cross,
        button::EAST => text.circle,
        button::WEST => text.square,
        button::NORTH => text.triangle,
        button::LEFT_SHOULDER => "L1",
        button::RIGHT_SHOULDER => "R1",
        button::DPAD_UP => "↑",
        button::DPAD_DOWN => "↓",
        button::DPAD_LEFT => "←",
        _ => "→",
    }
    .into()
}

/// The button "holding a button" starts on: the first extra button with nothing assigned, as
/// games would get an assigned one's assignment every time it holds the gyro on, or the left
/// bumper.
fn first_hold(extras: &[u8], bindings: &Bindings) -> u8 {
    extras.iter().copied().find(|b| !bindings.contains_key(b)).unwrap_or(button::LEFT_SHOULDER as u8)
}

/// What a controller is shown to games as, where there is a choice: an Xbox 360 controller, or
/// a DualShock 4 that carries the motion sensors too.
pub fn can_choose_output(pad: &PadView) -> bool {
    platform::DS4_OUTPUT && matches!(pad.key, PadKey::Slot(_)) && pad.store.is_some()
}

impl MainView {
    /// A setting that is on or off, with its name and, behind an info mark, what it does.
    pub(crate) fn toggle(
        &self,
        id: &'static str,
        (label, desc): (&'static str, &'static str),
        on: bool,
        edit: Edit,
        key: PadKey,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let text = self.model.read(cx).text();
        row(&t)
            .id(id)
            .cursor_pointer()
            .hover(move |s| s.bg(t.layer_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, edit.clone(), cx)))
            .reach_switch(label, on, &t)
            .child(labelled(body(label, t.text), desc, &t).flex_1())
            .child(switch(on, text.on, text.off, &t))
    }

    /// The Motion section: the gyro's aim, with what it does live, the gyro moving the mouse with
    /// Flick Stick, and its motion shared with emulators.
    pub fn motion_section(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let gyro =
            (pad.store.is_some() && !matches!(pad.role, Role::KeptNative | Role::Native { .. })).then(|| self.gyro_card(pad, text, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .children(gyro)
            .children(self.flick_gyro_card(pad, text, cx))
            .children(self.emulators_card(pad, text, cx))
            .into_any_element()
    }

    fn gyro_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let key = pad.key;
        let g = pad.profiles.active().gyro;
        let holding = match g.mode {
            GyroMode::Holding(b) => Some(b),
            _ => None,
        };
        let mode_of = move |m: GyroMode| Edit::Gyro(Gyro { mode: m, ..g });
        let bindings = &pad.profiles.active().bindings;
        let first_hold = first_hold(&pad.extras, bindings);
        let modes = segmented(
            "gyro-mode",
            vec![(0u8, text.gyro_off.into()), (1, text.gyro_always.into()), (2, text.gyro_aiming.into()), (3, text.gyro_holding.into())],
            match g.mode {
                GyroMode::Off => 0,
                GyroMode::Always => 1,
                GyroMode::Aiming => 2,
                GyroMode::Holding(_) => 3,
            },
            Some(0),
            &t,
            move |m| {
                mode_of(match m {
                    0 => GyroMode::Off,
                    1 => GyroMode::Always,
                    2 => GyroMode::Aiming,
                    _ => GyroMode::Holding(holding.unwrap_or(first_hold)),
                })
            },
            key,
            cx,
        );
        // Buttons that can hold the gyro on: the bumpers, the stick clicks and the extras.
        let mut holds: Vec<(u8, SharedString)> = vec![
            (button::LEFT_SHOULDER as u8, "LB".into()),
            (button::RIGHT_SHOULDER as u8, "RB".into()),
            (button::LEFT_STICK as u8, "LS".into()),
            (button::RIGHT_STICK as u8, "RS".into()),
        ];
        for &b in &pad.extras {
            let name = printed_name(pad, b).map(String::from).unwrap_or_else(|| place_name(text, pad, b));
            holds.push((b, name.into()));
        }
        // The button that pauses the gyro is any of the same, but not the one that turns it on.
        let mut pauses: Vec<(Option<u8>, SharedString)> = vec![(None, text.gyro_none.into())];
        pauses.extend(holds.iter().filter(|(b, _)| Some(*b) != holding).map(|(b, name)| (Some(*b), name.clone())));
        let hold_picker = holding
            .map(|h| segmented("gyro-hold", holds, h, None, &t, move |b| Edit::Gyro(Gyro { mode: GyroMode::Holding(b), ..g }), key, cx));
        let hold_note = holding.is_some_and(|h| bindings.contains_key(&h)).then(|| caption(text.gyro_button_assigned, t.caution));
        let press = holding.map(|_| {
            segmented(
                "gyro-press",
                vec![(false, text.gyro_press_hold.into()), (true, text.gyro_press_toggle.into())],
                g.toggle,
                Some(false),
                &t,
                move |v| Edit::Gyro(Gyro { toggle: v, ..g }),
                key,
                cx,
            )
        });
        let pause =
            segmented("gyro-pause", pauses, g.off_button, Some(None), &t, move |b| Edit::Gyro(Gyro { off_button: b, ..g }), key, cx);
        let invert = g.invert_y;
        let on = g.mode != GyroMode::Off;
        // While aiming is the only time the gyro works in that mode, so it has one sensitivity;
        // and a held button already stops it when let go.
        let aim_shown = on && g.mode != GyroMode::Aiming;
        let pause_shown = on && !(holding.is_some() && !g.toggle);
        let sixaxis = pad.features.sixaxis;
        let note = sixaxis.then(|| {
            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .p(px(12.))
                .rounded(px(radius::CARD))
                .bg(t.accent_soft)
                .child(icon(glyph::INFO, 14., t.accent).mt(px(2.)))
                .child(caption(text.ds3_motion_note, t.text).flex_1().min_w(px(0.)))
        });
        let tilt = (sixaxis && on).then(|| {
            self.toggle("gyro-tilt", (text.gyro_tilt, text.gyro_tilt_desc), g.tilt, Edit::Gyro(Gyro { tilt: !g.tilt, ..g }), key, cx)
        });
        let ds4 = pad.profiles.output == Output::DualShock4;
        let to_games = can_choose_output(pad).then(|| {
            let next = if ds4 { Output::Xbox360 } else { Output::DualShock4 };
            self.toggle("motion-to-games", (text.motion_to_games, text.motion_to_games_desc), ds4, Edit::Output(next), key, cx)
        });
        let open = self.page.gyro_advanced;
        let advanced = div()
            .id("gyro-advanced")
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .child(icon(if open { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 14., t.accent))
            .child(body(text.gyro_advanced, t.accent))
            .on_click(cx.listener(|this, _, _, cx| {
                this.page.gyro_advanced = !this.page.gyro_advanced;
                cx.notify();
            }));
        let reset = (number::reset::gyro(g) != g).then(|| Edit::Gyro(number::reset::gyro(g)));
        card(&t)
            .flex()
            .flex_col()
            .gap(px(20.))
            .p(px(20.))
            .max_w(px(760.))
            .child(heading(text.tuning.gyro_title, "", None, self.reset_link("gyro-reset", key, reset, cx), text, &t))
            .when(on, |d| d.child(aim_block(pad, g, text, &t)))
            .children(note)
            .child(setting(text.gyro_mode, "", text.gyro_desc, true, &t).child(modes))
            .when_some(hold_picker, |d, p| {
                d.child(setting(text.gyro_button, "", text.gyro_button_note, false, &t).child(p).children(hold_note))
            })
            .when_some(press, |d, p| d.child(setting(text.gyro_press, "", text.tuning.gyro_press_desc, false, &t).child(p)))
            .children(tilt)
            .children(to_games)
            .when(on, |d| {
                d.child(self.number(pad, &number::GYRO_SENSITIVITY, 0, text, cx))
                    .when(aim_shown, |d| d.child(self.number(pad, &number::GYRO_AIM_SENSITIVITY, 0, text, cx)))
                    .child(self.number(pad, &number::GYRO_VERTICAL, 0, text, cx))
                    .child(self.toggle(
                        "gyro-invert",
                        (text.gyro_invert, text.tuning.gyro_invert_desc),
                        invert,
                        Edit::Gyro(Gyro { invert_y: !invert, ..g }),
                        key,
                        cx,
                    ))
                    .when(pause_shown, |d| d.child(setting(text.gyro_pause, "", text.gyro_pause_desc, false, &t).child(pause)))
                    .child(advanced)
                    .when(open, |d| d.child(crate::motion::enter(self.gyro_advanced_settings(pad, g, text, cx), "gyro-advanced")))
            })
    }

    /// Acceleration, tightening and the gyro's anti-deadzone: settings most people leave alone.
    fn gyro_advanced_settings(&self, pad: &PadView, g: Gyro, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let key = pad.key;
        let custom = match g.acceleration {
            Some(a) => self.page.gyro_custom || (a != Acceleration::LIGHT && a != Acceleration::STRONG),
            None => false,
        };
        let kind = match g.acceleration {
            None => 0u8,
            Some(_) if custom => 3,
            Some(a) if a == Acceleration::LIGHT => 1,
            Some(_) => 2,
        };
        let accel = widgets::segmented_marked(
            "gyro-accel",
            vec![(0u8, text.off.into()), (1, text.gyro_light.into()), (2, text.gyro_strong.into()), (3, text.gyro_custom.into())],
            kind,
            Some(0),
            &t,
            cx,
            move |this, v, cx| {
                this.page.gyro_custom = v == 3;
                let acceleration = match v {
                    0 => None,
                    1 => Some(Acceleration::LIGHT),
                    2 => Some(Acceleration::STRONG),
                    _ => Some(g.acceleration.unwrap_or(Acceleration::LIGHT)),
                };
                this.edit_now(key, Edit::Gyro(Gyro { acceleration, ..g }), cx);
            },
        );
        let custom_rows = g.acceleration.filter(|_| custom).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .pl(px(16.))
                .border_l_2()
                .border_color(t.stroke)
                .child(self.number(pad, &number::GYRO_FAST, 0, text, cx))
                .child(self.number(pad, &number::GYRO_FROM, 0, text, cx))
                .child(self.number(pad, &number::GYRO_TO, 0, text, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(setting(text.gyro_acceleration, "", text.gyro_acceleration_desc, false, &t).child(accel))
            .when_some(custom_rows, |d, r| d.child(r))
            .child(self.number(pad, &number::GYRO_TIGHTENING, 0, text, cx))
            .child(self.number(pad, &number::GYRO_ANTI_DEADZONE, 0, text, cx))
    }

    /// Pressure-sensitive buttons on the triggers and the sticks, with how hard each is pressed
    /// right now.
    pub fn pressure_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let p = pad.profiles.active().pressure;
        // The face buttons and the bumpers: the d-pad senses pressure too, but nobody steers with it
        // on a trigger.
        let choices = || {
            let mut c: Vec<(Option<u8>, SharedString)> = vec![(None, text.gyro_none.into())];
            c.extend(mapping::PRESSURE[..6].iter().map(|&b| (Some(b as u8), pressure_name(text, b))));
            c
        };
        let lt = segmented(
            "pressure-lt",
            choices(),
            p.left_trigger,
            Some(None),
            &t,
            move |b| Edit::Pressure(Pressure { left_trigger: b, ..p }),
            key,
            cx,
        );
        let rt = segmented(
            "pressure-rt",
            choices(),
            p.right_trigger,
            Some(None),
            &t,
            move |b| Edit::Pressure(Pressure { right_trigger: b, ..p }),
            key,
            cx,
        );
        let dpad = segmented(
            "pressure-dpad",
            vec![(DpadStick::Off, text.off.into()), (DpadStick::Left, text.stick_left.into()), (DpadStick::Right, text.stick_right.into())],
            p.dpad,
            Some(DpadStick::Off),
            &t,
            move |v| Edit::Pressure(Pressure { dpad: v, ..p }),
            key,
            cx,
        );
        let shoulders = segmented(
            "pressure-shoulders",
            axis_choices(text),
            p.shoulders,
            Some(StickAxis::Off),
            &t,
            move |v| Edit::Pressure(Pressure { shoulders: v, ..p }),
            key,
            cx,
        );
        let used = p.left_trigger.is_some() || p.right_trigger.is_some() || p.dpad != DpadStick::Off || p.shoulders != StickAxis::Off;
        let keep = used.then(|| {
            let edit = Edit::Pressure(Pressure { keep_buttons: !p.keep_buttons, ..p });
            self.toggle("pressure-keep", (text.pressure_keep, text.pressure_keep_desc), p.keep_buttons, edit, key, cx)
        });
        let reset = (number::reset::pressure(p) != p).then(|| Edit::Pressure(number::reset::pressure(p)));
        let mut meters = div().flex().flex_wrap().gap(px(8.));
        for (i, &b) in mapping::PRESSURE.iter().enumerate() {
            // As it counts, so the range set below shows on it.
            let level = f32::from(p.counted(pad.input.pressure[i])) / 255.;
            meters = meters.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .w(px(56.))
                    .child(caption(pressure_name(text, b), if level > 0. { t.text } else { t.text2 }))
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded(px(3.))
                            .bg(t.control)
                            .child(div().h_full().w(gpui::relative(level)).rounded(px(3.)).bg(t.accent)),
                    ),
            );
        }
        card(&t)
            .flex()
            .flex_col()
            .gap(px(20.))
            .p(px(20.))
            .mt(px(20.))
            .child(heading(text.pressure_title, text.pressure_desc, None, self.reset_link("pressure-reset", key, reset, cx), text, &t))
            .child(meters)
            .child(setting(text.pressure_lt, "", text.tuning.pressure_lt_desc, false, &t).child(lt))
            .child(setting(text.pressure_rt, "", text.tuning.pressure_rt_desc, false, &t).child(rt))
            .child(setting(text.pressure_dpad, "", text.pressure_dpad_desc, false, &t).child(dpad))
            .child(setting(text.pressure_shoulders, "", text.pressure_shoulders_desc, false, &t).child(shoulders))
            .child(self.number(pad, &number::PRESSURE_START, 0, text, cx))
            .child(self.number(pad, &number::PRESSURE_FULL, 0, text, cx))
            .children(keep)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::binding::{Action, XboxButton};
    use open_controller_core::extras::{MISC1, TOUCHPAD};

    #[test]
    fn the_gyro_starts_on_an_extra_button_with_nothing_assigned() {
        let mut b = Bindings::new();
        assert_eq!(first_hold(&[MISC1, TOUCHPAD], &b), MISC1);
        b.insert(MISC1, Action::Xbox(XboxButton::X));
        assert_eq!(first_hold(&[MISC1, TOUCHPAD], &b), TOUCHPAD);
        b.insert(TOUCHPAD, Action::Xbox(XboxButton::Y));
        assert_eq!(first_hold(&[MISC1, TOUCHPAD], &b), button::LEFT_SHOULDER as u8);
        assert_eq!(first_hold(&[], &Bindings::new()), button::LEFT_SHOULDER as u8);
    }
}
