//! The experimental tools, each a card in the section of the control it works with and marked as
//! such there: trigger modes, effects and the game's rumble in Triggers, Flick Stick in Sticks,
//! its gyro and the emulators' motion in Motion, the touchpad mouse in Touchpad, the button
//! filter in Buttons and light effects in Light. A Flydigi Apex 2's ABXY wheel is in Sticks too.
use crate::detail::{SWATCHES, swatch};
use crate::numbers::{heading, setting};
use crate::theme::{Theme, radius};
use crate::ui::{MainView, Section};
use crate::widgets::{self, Kind, button, caption, card, chip, strong, with_tip};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px,
    relative,
};
use open_controller_core::extras::Family;
use open_controller_core::i18n::Text;
use open_controller_core::ipc::ToTray;
use open_controller_core::lab::{Config, EffectMode, LightMode, TouchMode, TriggerMode, TriggerRumbleMode};
use open_controller_core::mapping::{axis, button as b};
use open_controller_core::number::{self, reset};
use open_controller_core::profile::{Edit, Output, StickAxis, Sticks};
use open_controller_core::wheel::{self, Mode};
use open_controller_core::{PadKey, PadView, Role};

/// One of the experimental tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    TriggerModes,
    TriggerEffects,
    TriggerRumble,
    FlickStick,
    Wheel,
    TouchpadMouse,
    ButtonFilter,
    Emulators,
    LightEffects,
}

impl Tool {
    /// The section of the control it works with.
    pub fn section(self) -> Section {
        match self {
            Tool::TriggerModes | Tool::TriggerEffects | Tool::TriggerRumble => Section::Triggers,
            Tool::FlickStick | Tool::Wheel => Section::Sticks,
            Tool::TouchpadMouse => Section::Touchpad,
            Tool::ButtonFilter => Section::Buttons,
            Tool::Emulators => Section::Motion,
            Tool::LightEffects => Section::Light,
        }
    }
}

/// Games read it directly, so nothing that changes its input reaches them.
fn native(pad: &PadView) -> bool {
    matches!(pad.role, Role::KeptNative | Role::Native { .. })
}

/// The tools that work with this controller as it is set up, where its settings are kept:
/// trigger effects need triggers that push back (a DualSense, a Flydigi Apex 3, 4 or 5), the
/// game's rumble triggers that shake, mouse output Windows, and what changes its input a
/// controller that is not native.
pub fn tools(pad: &PadView) -> Vec<Tool> {
    if pad.store.is_none() {
        return Vec::new();
    }
    let native = native(pad);
    let f = pad.features;
    [
        (Tool::TriggerModes, !native),
        (Tool::TriggerEffects, pushes_back(pad)),
        (Tool::TriggerRumble, shakes(pad)),
        (Tool::FlickStick, cfg!(windows) && !native),
        (Tool::Wheel, pad.family == Family::FlydigiApex2 && !native),
        (Tool::TouchpadMouse, cfg!(windows) && f.touchpad),
        (Tool::ButtonFilter, !native),
        (Tool::Emulators, f.motion),
        (Tool::LightEffects, f.light_bar),
    ]
    .into_iter()
    .filter_map(|(tool, shown)| shown.then_some(tool))
    .collect()
}

pub fn has(pad: &PadView, tool: Tool) -> bool {
    tools(pad).contains(&tool)
}

/// Whether the Triggers section has something for this controller: a tool, or the triggers as a
/// stick, which only a controller games see through a virtual one can have.
pub fn has_triggers(pad: &PadView) -> bool {
    tools(pad).iter().any(|t| t.section() == Section::Triggers) || (pad.store.is_some() && !native(pad))
}

fn is_dualsense(pad: &PadView) -> bool {
    matches!(pad.family, Family::DualSense | Family::DualSenseEdge)
}
/// Triggers the effects reach.
fn pushes_back(pad: &PadView) -> bool {
    is_dualsense(pad) || pad.features.force_triggers
}
/// Triggers the game's rumble reaches: a DualSense's through a vibration effect, the others'
/// through their own motors. Games don't reach a controller kept native this way.
fn shakes(pad: &PadView) -> bool {
    (is_dualsense(pad) || pad.features.trigger_rumble) && !native(pad)
}

fn panel(t: &Theme) -> Div {
    card(t).p(px(20.)).flex().flex_col().gap(px(20.)).max_w(px(760.))
}

#[allow(clippy::too_many_arguments)]
fn choices<T: Copy + PartialEq + 'static>(
    id: &'static str,
    labels: &[&'static str],
    values: &[T],
    picked: T,
    default: T,
    key: PadKey,
    t: &Theme,
    set: impl Fn(&mut Config, T) + Copy + 'static,
    cx: &mut Context<MainView>,
) -> Div {
    widgets::segmented_marked(
        id,
        values.iter().zip(labels).map(|(&v, &label)| (v, SharedString::from(label))).collect(),
        picked,
        Some(default),
        t,
        cx,
        move |this, value, cx| this.lab_edit(key, |cfg| set(cfg, value), cx),
    )
}

/// The edit that resets a tool's card, while its settings differ from the defaults.
fn reset_edit(cfg: Config, reset: fn(Config) -> Config) -> Option<Edit> {
    let r = reset(cfg);
    (r != cfg).then(|| Edit::Lab(r.clean()))
}

/// The buttons a trigger's stages can press.
const STAGE_BUTTONS: [(&str, u32); 8] = [
    ("A / ×", b::SOUTH),
    ("B / ○", b::EAST),
    ("X / □", b::WEST),
    ("Y / △", b::NORTH),
    ("LB / L1", b::LEFT_SHOULDER),
    ("RB / R1", b::RIGHT_SHOULDER),
    ("LS / L3", b::LEFT_STICK),
    ("RS / R3", b::RIGHT_STICK),
];

fn stage_name(button: u8) -> &'static str {
    STAGE_BUTTONS.iter().find(|(_, v)| *v == u32::from(button)).map_or("?", |(name, _)| name)
}

/// A light that is on while a trigger's stage presses its button.
fn lamp(label: impl Into<SharedString>, on: bool, t: &Theme) -> Div {
    if on { chip(label, t.on_accent, t.accent) } else { chip(label, t.text2, t.control) }
}

/// How far a trigger is pressed, with where its light and full press fire and, while Hair
/// Trigger holds it down, how far to let go before it fires again.
fn trigger_bar(side: usize, travel: f32, marks: &[f32], gap: Option<(f32, f32)>, text: &'static Text, t: &Theme) -> impl IntoElement {
    let mut bar = div()
        .relative()
        .w_full()
        .h(px(10.))
        .rounded(px(radius::CHIP))
        .bg(t.control)
        .overflow_hidden()
        .child(div().absolute().left_0().top_0().h_full().w(relative(travel.clamp(0., 1.))).bg(t.accent));
    if let Some((from, to)) = gap {
        let from = from.clamp(0., 1.);
        bar = bar.child(
            div().absolute().top_0().h_full().left(relative(from)).w(relative((to.clamp(0., 1.) - from).max(0.))).bg(t.text.opacity(0.35)),
        );
    }
    for &m in marks {
        bar = bar.child(div().absolute().top_0().h_full().left(relative(m.clamp(0., 1.))).w(px(2.)).bg(t.text));
    }
    with_tip(div().id(("trigger-bar", side)).py(px(4.)).child(bar), text.tuning.trigger_bar_tip, t)
}

impl MainView {
    fn lab_edit(&mut self, key: PadKey, edit: impl FnOnce(&mut Config), cx: &mut Context<Self>) {
        if let Some(pad) = self.pad(key, cx) {
            let mut cfg = pad.profiles.active().lab;
            edit(&mut cfg);
            self.edit_now(key, Edit::Lab(cfg.clean()), cx);
        }
    }

    /// A tool's card heading, marked Experimental, with its Reset link.
    fn tool_heading(
        &self,
        id: &'static str,
        title: &'static str,
        tip: &'static str,
        reset: Option<Edit>,
        pad: &PadView,
        cx: &mut Context<Self>,
    ) -> Div {
        let text = self.model.read(cx).text();
        let link = self.reset_link(id, pad.key, reset, cx);
        heading(title, tip, Some(id), link, text, &self.theme)
    }

    /// The Triggers section: their modes and how far each is pressed, the triggers as a stick, and
    /// the effects and the game's rumble on triggers that have them.
    pub fn triggers_section(&mut self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let tools = tools(pad);
        let s = pad.profiles.active().sticks;
        let as_stick = (pad.store.is_some() && !native(pad)).then(|| {
            let choice = widgets::segmented_marked(
                "triggers-stick",
                crate::tuning::axis_choices(text),
                s.triggers,
                Some(StickAxis::Off),
                &t,
                cx,
                move |this, v, cx| this.edit_now(key, Edit::Sticks(Sticks { triggers: v, ..s }), cx),
            );
            card(&t).p(px(20.)).max_w(px(760.)).child(setting(text.triggers_stick, "", text.triggers_stick_desc, true, &t).child(choice))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .when(tools.contains(&Tool::TriggerModes), |d| d.child(self.trigger_modes_card(pad, text, cx)))
            .children(as_stick)
            .when(tools.contains(&Tool::TriggerEffects), |d| d.child(self.trigger_effects_card(pad, text, cx)))
            .when(tools.contains(&Tool::TriggerRumble), |d| d.child(self.trigger_rumble_card(pad, text, cx)))
            .into_any_element()
    }

    fn trigger_modes_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let mut sides = div().flex().flex_wrap().gap(px(28.));
        for side in 0..2 {
            sides = sides.child(self.trigger_input(pad, side, text, cx));
        }
        panel(&t)
            .child(self.tool_heading("trigger-modes", l.trigger_modes, l.input_note, reset_edit(cfg, reset::trigger_modes), pad, cx))
            .child(sides)
    }

    fn trigger_input(&self, pad: &PadView, side: usize, text: &'static Text, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let trig = cfg.triggers[side];
        let key = pad.key;
        let mode = choices(
            "trigger-mode",
            &l.input_modes,
            &[TriggerMode::Normal, TriggerMode::Hair, TriggerMode::TwoStage, TriggerMode::HipFire],
            trig.mode,
            TriggerMode::Normal,
            key,
            &t,
            move |c, mode| {
                if c.triggers[side].mode == TriggerMode::Normal {
                    c.triggers[side].soft_button = if side == 0 { b::LEFT_SHOULDER } else { b::RIGHT_SHOULDER } as u8;
                    c.triggers[side].full_button = if side == 0 { b::SOUTH } else { b::EAST } as u8;
                }
                c.triggers[side].mode = mode;
                if mode == TriggerMode::Hair {
                    c.triggers[side].soft = 5;
                }
            },
            cx,
        );
        let labels: Vec<&'static str> = STAGE_BUTTONS.iter().map(|(name, _)| *name).collect();
        let values: Vec<u8> = STAGE_BUTTONS.iter().map(|(_, v)| *v as u8).collect();
        let defaults = open_controller_core::lab::TriggerInput::default();
        let soft_action = choices(
            "soft-action",
            &labels,
            &values,
            trig.soft_button,
            defaults.soft_button,
            key,
            &t,
            move |c, v| c.triggers[side].soft_button = v,
            cx,
        );
        let full_action = choices(
            "full-action",
            &labels,
            &values,
            trig.full_button,
            defaults.full_button,
            key,
            &t,
            move |c, v| c.triggers[side].full_button = v,
            cx,
        );
        let mut replacement = cfg;
        replacement.triggers[side].exclusive = !trig.exclusive;

        // What the trigger does now, and what the mode makes of it.
        let a = if side == 0 { axis::LEFT_TRIGGER } else { axis::RIGHT_TRIGGER };
        let travel = f32::from(pad.input.axes[a].max(0)) / 32767.;
        let out = pad.lab_status.output;
        let soft = f32::from(trig.soft) / 100.;
        let full = f32::from(trig.full) / 100.;
        let (marks, gap, lamps): (Vec<f32>, _, Vec<Div>) = match trig.mode {
            TriggerMode::Normal => (Vec::new(), None, Vec::new()),
            TriggerMode::Hair => {
                let on = out.axes[a] > 0;
                let gap = on.then(|| (travel - f32::from(trig.hysteresis) / 100., travel));
                (vec![soft], gap, vec![lamp(l.input_modes[1], on, &t)])
            }
            TriggerMode::TwoStage | TriggerMode::HipFire => (
                vec![soft, full],
                None,
                vec![
                    lamp(stage_name(trig.soft_button), out.pressed(u32::from(trig.soft_button)), &t),
                    lamp(stage_name(trig.full_button), out.pressed(u32::from(trig.full_button)), &t),
                ],
            ),
        };
        let staged = matches!(trig.mode, TriggerMode::TwoStage | TriggerMode::HipFire);
        div()
            .id(("trigger-side", side))
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(270.))
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(strong(if side == 0 { l.left } else { l.right }, t.text))
                            .children(lamps),
                    )
                    .child(trigger_bar(side, travel, &marks, gap, text, &t)),
            )
            .child(mode)
            .when(trig.mode != TriggerMode::Normal, |d| d.child(self.number(pad, &number::TRIGGER_SOFT, side, text, cx)))
            .when(trig.mode == TriggerMode::Hair, |d| d.child(self.number(pad, &number::TRIGGER_GAP, side, text, cx)))
            .when(staged, |d| {
                d.child(self.number(pad, &number::TRIGGER_FULL, side, text, cx))
                    .child(setting(l.soft_action, "", l.soft_action_tip, false, &t).child(soft_action))
                    .child(setting(l.full_action, "", l.full_action_tip, false, &t).child(full_action))
                    .child(self.toggle(
                        "trigger-exclusive",
                        (l.exclusive, l.exclusive_tip),
                        trig.exclusive,
                        Edit::Lab(replacement),
                        key,
                        cx,
                    ))
            })
            .when(trig.mode == TriggerMode::HipFire, |d| d.child(self.number(pad, &number::TRIGGER_WAIT, side, text, cx)))
    }

    fn trigger_effects_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let key = pad.key;
        let mut sides = div().flex().flex_wrap().gap(px(28.));
        for side in 0..2 {
            let e = cfg.adaptive[side];
            let modes = choices(
                "effect-mode",
                &l.effects,
                &[EffectMode::Off, EffectMode::Resistance, EffectMode::Vibration, EffectMode::Click],
                e.mode,
                EffectMode::Off,
                key,
                &t,
                move |c, mode| c.adaptive[side].mode = mode,
                cx,
            );
            sides = sides.child(
                div()
                    .id(("effect-side", side))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(270.))
                    .gap(px(16.))
                    .child(strong(if side == 0 { l.left } else { l.right }, t.text))
                    .child(modes)
                    .when(e.mode != EffectMode::Off, |d| {
                        d.child(self.number(pad, &number::EFFECT_START, side, text, cx))
                            .when(e.mode == EffectMode::Click, |d| d.child(self.number(pad, &number::EFFECT_END, side, text, cx)))
                            .child(self.number(pad, &number::EFFECT_STRENGTH, side, text, cx))
                            .when(e.mode == EffectMode::Vibration, |d| d.child(self.number(pad, &number::EFFECT_FREQUENCY, side, text, cx)))
                    }),
            );
        }
        panel(&t)
            .child(self.tool_heading(
                "trigger-effects",
                l.trigger_effects,
                l.effects_note,
                reset_edit(cfg, reset::trigger_effects),
                pad,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("lab-try", l.test, Kind::Primary, &t)
                            .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::TriggerPreview(key, Some(cfg.adaptive)), cx))),
                    )
                    // Only while effects are on, from the test or the profile.
                    .when(pad.lab_status.testing || cfg.adaptive_enabled, |d| {
                        d.child(button("lab-stop", l.stop, Kind::Standard, &t).on_click(cx.listener(move |this, _, _, cx| {
                            this.lab_edit(key, |c| c.adaptive_enabled = false, cx);
                            this.send(ToTray::TriggerPreview(key, None), cx);
                        })))
                    })
                    .when(pad.lab_status.testing, |d| d.child(caption(l.testing, t.accent))),
            )
            .when_some(pad.lab_status.trigger_error.clone(), |d, error| d.child(caption(error, t.caution)))
            .child(self.toggle(
                "lab-effect-persist",
                (l.persist, l.persist_hint),
                cfg.adaptive_enabled,
                Edit::Lab(Config { adaptive_enabled: !cfg.adaptive_enabled, ..cfg }),
                key,
                cx,
            ))
            .child(sides)
    }

    fn trigger_rumble_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let rumble = cfg.trigger_rumble;
        let modes = choices(
            "lab-rumble-mode",
            &l.rumble_modes,
            &[TriggerRumbleMode::Off, TriggerRumbleMode::Always, TriggerRumbleMode::WhilePressed],
            rumble.mode,
            TriggerRumbleMode::Off,
            pad.key,
            &t,
            |c, mode| c.trigger_rumble.mode = mode,
            cx,
        );
        panel(&t)
            .child(self.tool_heading("trigger-rumble", l.rumble, l.rumble_tip, reset_edit(cfg, reset::trigger_rumble), pad, cx))
            .child(modes)
            .when(rumble.mode != TriggerRumbleMode::Off, |d| d.child(self.number(pad, &number::RUMBLE_STRENGTH, 0, text, cx)))
    }

    /// Flick Stick, the right stick's other mode, for the Sticks section.
    pub fn flick_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        if !has(pad, Tool::FlickStick) {
            return None;
        }
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let on = cfg.flick.enabled;
        let mode = choices(
            "right-stick-mode",
            &[text.tuning.right_stick_normal, l.flick_stick],
            &[false, true],
            on,
            false,
            pad.key,
            &t,
            |c, v| c.flick.enabled = v,
            cx,
        );
        Some(
            panel(&t)
                .child(self.tool_heading("flick", l.flick_stick, "", reset_edit(cfg, reset::flick), pad, cx))
                .child(setting(text.stick_right, "", l.flick_note, true, &t).child(mode))
                .when(on, |d| {
                    d.child(self.number(pad, &number::FLICK_COUNTS, 0, text, cx))
                        .child(self.number(pad, &number::FLICK_DURATION, 0, text, cx))
                        .child(self.number(pad, &number::FLICK_THRESHOLD, 0, text, cx))
                        .when(pad.features.motion, |d| d.child(caption(text.tuning.flick_gyro_elsewhere, t.text2)))
                }),
        )
    }

    /// What a Flydigi Apex 2's ABXY wheel moves, alone and with X, Y or B held, and how far it
    /// slides, for the Sticks section.
    pub fn wheel_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        if !has(pad, Tool::Wheel) {
            return None;
        }
        let t = self.theme;
        let w = text.wheel;
        let key = pad.key;
        let cfg = pad.profiles.active().lab;
        let c = cfg.wheel;
        let modes: Vec<(Mode, &'static str)> =
            Mode::ALL.iter().zip(w.modes).filter(|(m, _)| m.available()).map(|(&m, label)| (m, label)).collect();
        let alone = choices(
            "wheel-mode",
            &modes.iter().map(|m| m.1).collect::<Vec<_>>(),
            &modes.iter().map(|m| m.0).collect::<Vec<_>>(),
            c.mode,
            Mode::RightStick,
            key,
            &t,
            |cfg, m| cfg.wheel.mode = m,
            cx,
        );
        const HELD_IDS: [&str; 3] = ["wheel-x", "wheel-y", "wheel-b"];
        let held: Vec<Div> = (0..wheel::HOLD.len())
            .map(|i| {
                let labels: Vec<&'static str> = std::iter::once(w.same).chain(modes.iter().map(|m| m.1)).collect();
                let values: Vec<Option<Mode>> = std::iter::once(None).chain(modes.iter().map(|m| Some(m.0))).collect();
                let pick = choices(HELD_IDS[i], &labels, &values, c.held[i], None, key, &t, move |cfg, m| cfg.wheel.held[i] = m, cx);
                setting(w.held[i], "", "", false, &t).child(pick)
            })
            .collect();
        let used: Vec<Mode> = std::iter::once(c.mode).chain(c.held.iter().flatten().copied()).collect();
        let ds4 = pad.profiles.output == Output::DualShock4;
        let notes = [
            (used.contains(&Mode::Buttons), w.buttons_note),
            (used.contains(&Mode::Racing), w.racing_note),
            (used.contains(&Mode::Touchpad) && !ds4, w.touchpad_note),
        ];
        let lock = Edit::Lab(Config { wheel: wheel::Wheel { lock_stick: !c.lock_stick, ..c }, ..cfg });
        Some(
            panel(&t)
                .child(self.tool_heading("wheel", w.title, w.title_tip, reset_edit(cfg, reset::wheel), pad, cx))
                .child(setting(w.alone, "", w.alone_desc, true, &t).child(alone))
                .children(held)
                .child(caption(w.held_desc, t.text2))
                .children(notes.into_iter().filter(|n| n.0).map(|n| caption(n.1, t.text2)))
                .child(self.number(pad, &number::WHEEL_START, 0, text, cx))
                .child(self.number(pad, &number::WHEEL_FULL, 0, text, cx))
                .child(self.number(pad, &number::WHEEL_CURVE, 0, text, cx))
                .when(c.uses_mouse(), |d| d.child(self.number(pad, &number::WHEEL_MOUSE, 0, text, cx)))
                .when(c.uses(Mode::Buttons), |d| d.child(self.number(pad, &number::WHEEL_PRESS, 0, text, cx)))
                .when(c.uses(Mode::Touchpad) && Mode::Touchpad.available(), |d| {
                    d.child(self.number(pad, &number::WHEEL_TOUCH, 0, text, cx))
                })
                .child(self.toggle("wheel-lock", (w.lock, w.lock_tip), c.lock_stick, lock, key, cx)),
        )
    }

    /// The gyro moving the mouse while Flick Stick turns, for the Motion section.
    pub fn flick_gyro_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        let cfg = pad.profiles.active().lab;
        if !(has(pad, Tool::FlickStick) && cfg.flick.enabled && pad.features.motion) {
            return None;
        }
        let l = text.lab;
        let flick = cfg.flick;
        let edit = Edit::Lab(Config { flick: open_controller_core::lab::Flick { gyro_mouse: !flick.gyro_mouse, ..flick }, ..cfg });
        Some(
            panel(&self.theme)
                .child(self.tool_heading("flick-gyro", text.tuning.flick_gyro_title, "", reset_edit(cfg, reset::flick_gyro), pad, cx))
                .child(self.toggle("lab-flick-gyro", (l.gyro, l.gyro_tip), flick.gyro_mouse, edit, pad.key, cx))
                .when(flick.gyro_mouse, |d| d.child(self.number(pad, &number::FLICK_GYRO, 0, text, cx))),
        )
    }

    /// Sharing the motion with emulators, for the Motion section.
    pub fn emulators_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        if !has(pad, Tool::Emulators) {
            return None;
        }
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let status = &pad.lab_status.dsu;
        Some(
            panel(&t)
                .child(self.tool_heading("emulators", l.emulators, "", None, pad, cx))
                .child(self.toggle("lab-dsu", (l.dsu_on, l.dsu_note), cfg.dsu, Edit::Lab(Config { dsu: !cfg.dsu, ..cfg }), pad.key, cx))
                .when(cfg.dsu, |d| {
                    d.child(strong(
                        format!("127.0.0.1:{} · {}: {}", status.port.max(26760), l.clients, status.clients),
                        if status.running { t.accent } else { t.text2 },
                    ))
                    .when(pad.gyro.is_none(), |d| d.child(caption(l.waiting, t.text2)))
                    .when_some(status.error.clone(), |d, error| d.child(caption(error, t.caution)))
                }),
        )
    }

    /// The Touchpad section: the touchpad as a mouse.
    pub fn touchpad_section(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let l = text.lab;
        let key = pad.key;
        let cfg = pad.profiles.active().lab;
        let touch = cfg.touch;
        let mode = choices(
            "lab-touch-mode",
            &l.touch_modes,
            &[TouchMode::Off, TouchMode::Mouse, TouchMode::Trackball],
            touch.mode,
            TouchMode::Off,
            key,
            &t,
            |c, mode| c.touch.mode = mode,
            cx,
        );
        let with = |touch| Edit::Lab(Config { touch, ..cfg });
        panel(&t)
            .child(self.tool_heading("touchpad-mouse", l.touchpad_mouse, l.touch_note, reset_edit(cfg, reset::touch), pad, cx))
            .child(mode)
            .when(touch.mode != TouchMode::Off, |d| {
                d.child(self.number(pad, &number::TOUCH_SENSITIVITY, 0, text, cx))
                    .when(touch.mode == TouchMode::Trackball, |d| d.child(self.number(pad, &number::TOUCH_GLIDE, 0, text, cx)))
                    .child(self.toggle(
                        "lab-touch-tap",
                        (l.tap, l.tap_tip),
                        touch.tap,
                        with(open_controller_core::lab::TouchMouse { tap: !touch.tap, ..touch }),
                        key,
                        cx,
                    ))
                    .child(self.toggle(
                        "lab-touch-scroll",
                        (l.scroll, l.scroll_tip),
                        touch.scroll,
                        with(open_controller_core::lab::TouchMouse { scroll: !touch.scroll, ..touch }),
                        key,
                        cx,
                    ))
            })
            .into_any_element()
    }

    /// The button filter, for the Buttons section.
    pub fn button_filter_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        if !has(pad, Tool::ButtonFilter) {
            return None;
        }
        let cfg = pad.profiles.active().lab;
        Some(
            panel(&self.theme)
                .mt(px(20.))
                .child(self.tool_heading("button-filter", text.lab.button_filter, "", reset_edit(cfg, reset::button_filter), pad, cx))
                .child(self.number(pad, &number::DEBOUNCE, 0, text, cx)),
        )
    }

    /// Light effects, for the Light section.
    pub fn light_effects_card(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<Div> {
        if !has(pad, Tool::LightEffects) {
            return None;
        }
        let t = self.theme;
        let l = text.lab;
        let cfg = pad.profiles.active().lab;
        let mode = choices(
            "lab-light-mode",
            &l.light_modes,
            &[LightMode::Off, LightMode::Rainbow, LightMode::Breathe, LightMode::Rumble],
            cfg.dynamic.mode,
            LightMode::Off,
            pad.key,
            &t,
            |c, v| c.dynamic.mode = v,
            cx,
        );
        let rumble_color = (cfg.dynamic.mode == LightMode::Rumble).then(|| {
            let key = pad.key;
            let picked = cfg.dynamic.rumble_color;
            let mut swatches = div().flex().flex_wrap().gap(px(8.));
            for (i, c) in SWATCHES.into_iter().enumerate() {
                swatches = swatches.child(
                    swatch(("rumble-swatch", i), c, picked == c, &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.lab_edit(key, |cfg| cfg.dynamic.rumble_color = c, cx))),
                );
            }
            setting(l.rumble_color, "", l.rumble_color_tip, false, &t).child(swatches)
        });
        Some(
            panel(&t)
                .child(self.tool_heading("light-effects", l.light_effects, l.light_note, reset_edit(cfg, reset::light_effects), pad, cx))
                .child(mode)
                .when(matches!(cfg.dynamic.mode, LightMode::Rainbow | LightMode::Breathe), |d| {
                    d.child(self.number(pad, &number::LIGHT_CYCLE, 0, text, cx))
                })
                .children(rumble_color)
                .child(self.number(pad, &number::LIGHT_IDLE, 0, text, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::pad;
    use open_controller_core::PadKey;
    use open_controller_core::device::Brand;
    use open_controller_core::extras::Features;

    #[test]
    fn trigger_effects_show_for_triggers_that_push_back() {
        let mut dualsense = pad(PadKey::Slot(1), "DualSense", Brand::PlayStation, Family::DualSense, (0x054C, 0x0CE6));
        dualsense.role = Role::Virtual { player: None };
        assert!(has(&dualsense, Tool::TriggerEffects));
        let mut apex = pad(PadKey::Slot(2), "Flydigi Apex 4", Brand::Other, Family::Flydigi, (0x04B4, 0x2412));
        apex.role = Role::Virtual { player: None };
        assert!(!has(&apex, Tool::TriggerEffects), "a Flydigi until it says it is an Apex 3, 4 or 5");
        apex.features = Features { force_triggers: true, ..Features::default() };
        assert!(has(&apex, Tool::TriggerEffects));
        assert!(!shakes(&apex));
        let mut vader = pad(PadKey::Slot(3), "Flydigi Vader 5 Pro", Brand::Other, Family::Flydigi, (0x37D7, 0x2401));
        vader.role = Role::Virtual { player: None };
        vader.features = Features { trigger_rumble: true, ..Features::default() };
        assert!(has(&vader, Tool::TriggerRumble) && !pushes_back(&vader));
        assert!(shakes(&dualsense));
        dualsense.role = Role::KeptNative;
        assert!(!shakes(&dualsense));
    }

    #[test]
    fn every_tool_stays_where_the_controller_can_use_it() {
        let mut ds = pad(PadKey::Slot(1), "DualSense", Brand::PlayStation, Family::DualSense, (0x054C, 0x0CE6));
        ds.role = Role::Virtual { player: None };
        ds.features = Features { touchpad: true, motion: true, light_bar: true, ..Features::default() };
        let all = tools(&ds);
        assert!(all.contains(&Tool::TriggerModes) && all.contains(&Tool::Emulators) && all.contains(&Tool::LightEffects));
        assert_eq!(all.contains(&Tool::TouchpadMouse), cfg!(windows));
        assert!(has_triggers(&ds));
        // Kept native, games read it directly: only what does not change its input is left.
        ds.role = Role::KeptNative;
        let kept = tools(&ds);
        assert!(!kept.contains(&Tool::TriggerModes) && !kept.contains(&Tool::FlickStick) && !kept.contains(&Tool::ButtonFilter));
        assert!(kept.contains(&Tool::Emulators) && kept.contains(&Tool::LightEffects) && kept.contains(&Tool::TriggerEffects));
        ds.store = None;
        assert!(tools(&ds).is_empty() && !has_triggers(&ds), "nowhere to keep the settings");
        let sections: Vec<Section> = all.iter().map(|t| t.section()).collect();
        assert!(sections.contains(&Section::Triggers) && sections.contains(&Section::Motion) && sections.contains(&Section::Light));
    }
}
