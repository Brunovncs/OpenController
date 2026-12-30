//! Every number a profile is tuned with, declared once: its name and why one would change it, its
//! unit, the values it takes, the choices offered and where in the profile it is kept. The window
//! draws them all alike, marks their defaults and puts a section back to them from here.
//!
//! A default is what a new profile has, read through the same getter, so it can't drift from the
//! profile's own `Default`.

use crate::i18n::Text;
use crate::lab::{Config, EffectMode};
use crate::profile::{Acceleration, Edit, Profile, Shape};
use std::sync::LazyLock;

/// What a value is counted in, shown once next to the setting's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Nothing to write: a count, or a place on a trigger's travel.
    None,
    Percent,
    /// Percent more than the value it adds to, written with a plus.
    MorePercent,
    /// A curve's power in hundredths, written with decimals.
    Power,
    Ms,
    Seconds,
    DegreesPerSecond,
    Hz,
}

impl Unit {
    pub fn symbol(self, text: &Text) -> &'static str {
        let u = text.tuning;
        match self {
            Unit::None | Unit::Power => "",
            Unit::Percent | Unit::MorePercent => u.percent,
            Unit::Ms => u.ms,
            Unit::Seconds => u.seconds,
            Unit::DegreesPerSecond => u.degrees_per_second,
            Unit::Hz => u.hz,
        }
    }
}

/// A value with a name of its own: off, the same as another setting, or a curve people know.
pub type Named = (u16, fn(&Text) -> &'static str);

pub struct NumberSetting {
    pub id: &'static str,
    pub label: fn(&Text) -> &'static str,
    pub tip: fn(&Text) -> &'static str,
    pub unit: Unit,
    /// The values it takes when typed in, which can hang on the profile's other settings; `side`
    /// is which stick or trigger.
    pub range: fn(&Profile, usize) -> (u16, u16),
    /// The choices offered; those outside the range of the moment are left out.
    pub presets: &'static [u16],
    pub names: &'static [Named],
    /// One most people leave alone: its tip stays behind the info mark rather than under its
    /// name, and Motion keeps its own under Advanced.
    pub advanced: bool,
    pub get: fn(&Profile, usize) -> u16,
    pub set: fn(&mut Profile, usize, u16),
    /// The edit that carries the part of the profile it is kept in.
    pub edit: fn(&Profile) -> Edit,
}

static NEW_PROFILE: LazyLock<Profile> = LazyLock::new(Profile::default);

impl NumberSetting {
    pub fn default(&self, side: usize) -> u16 {
        (self.get)(&NEW_PROFILE, side)
    }

    pub fn range(&self, p: &Profile, side: usize) -> (u16, u16) {
        let (lo, hi) = (self.range)(p, side);
        (lo.min(hi), hi)
    }

    /// Whether `v` can be set: within the range, or a value with a name of its own.
    pub fn takes(&self, p: &Profile, side: usize, v: u16) -> bool {
        let (lo, hi) = self.range(p, side);
        (lo..=hi).contains(&v) || self.names.iter().any(|n| n.0 == v)
    }

    /// The choices to offer now, the default always among them.
    pub fn choices(&self, p: &Profile, side: usize) -> Vec<u16> {
        let mut c: Vec<u16> = self.presets.iter().copied().filter(|&v| self.takes(p, side, v)).collect();
        let d = self.default(side);
        if !c.contains(&d) && self.takes(p, side, d) {
            c.insert(0, d);
        }
        c
    }

    /// The edit that sets it to `v`, held to what it takes.
    pub fn apply(&self, p: &Profile, side: usize, v: u16) -> Edit {
        let mut p = p.clone();
        let v = if self.takes(&p, side, v) {
            v
        } else {
            let (lo, hi) = self.range(&p, side);
            v.clamp(lo, hi)
        };
        (self.set)(&mut p, side, v);
        (self.edit)(&p)
    }

    /// A value as a choice shows it, its unit left to the name.
    pub fn label(&self, v: u16, text: &Text) -> String {
        if let Some((_, name)) = self.names.iter().find(|n| n.0 == v) {
            return name(text).to_string();
        }
        match self.unit {
            Unit::Power => power(v, text),
            Unit::MorePercent => format!("+{v}"),
            _ => v.to_string(),
        }
    }

    /// A value as written in the box it is typed into.
    pub fn typed(&self, v: u16, text: &Text) -> String {
        match self.unit {
            Unit::Power => power(v, text),
            _ => v.to_string(),
        }
    }

    /// A value with its unit, for the range under the box.
    pub fn with_unit(&self, v: u16, text: &Text) -> String {
        match self.unit.symbol(text) {
            "" => self.typed(v, text),
            "%" => format!("{} %", self.typed(v, text)),
            u => format!("{} {u}", self.typed(v, text)),
        }
    }

    /// What was typed, read either way round for decimals and with or without its unit; not yet
    /// held to the range.
    pub fn parse(&self, s: &str, text: &Text) -> Option<u16> {
        let mut s = s.trim().trim_start_matches('+');
        let symbol = self.unit.symbol(text);
        if !symbol.is_empty() {
            s = s.trim_end_matches(symbol);
        }
        let s = s.trim().trim_end_matches('%').trim().replace(',', ".");
        let n: f32 = s.parse().ok().filter(|n: &f32| n.is_finite() && *n >= 0.)?;
        let v = if self.unit == Unit::Power { n * 100. } else { n };
        (v <= f32::from(u16::MAX - 1)).then(|| v.round() as u16)
    }
}

/// A curve's power in hundredths as a person writes it: 150 is 1.5, 200 is 2.
pub fn power(v: u16, text: &Text) -> String {
    let s = format!("{}.{:02}", v / 100, v % 100);
    s.trim_end_matches('0').trim_end_matches('.').replace('.', text.decimal)
}

fn off(t: &Text) -> &'static str {
    t.off
}

fn stick(p: &Profile, side: usize) -> Shape {
    p.sticks.shape(side == 1)
}

fn set_stick(p: &mut Profile, side: usize, f: impl FnOnce(&mut Shape)) {
    let mut s = stick(p, side);
    f(&mut s);
    p.sticks = p.sticks.with_shape(side == 1, s);
}

fn sticks_edit(p: &Profile) -> Edit {
    Edit::Sticks(p.sticks)
}

fn gyro_edit(p: &Profile) -> Edit {
    Edit::Gyro(p.gyro)
}

fn lab_edit(p: &Profile) -> Edit {
    Edit::Lab(p.lab.clean())
}

fn pressure_edit(p: &Profile) -> Edit {
    Edit::Pressure(p.pressure)
}

/// A stick's shape, the left one's or, with one each, the right one's (`side` 1).
pub static DEADZONE: NumberSetting = NumberSetting {
    id: "deadzone",
    label: |t| t.deadzone,
    tip: |t| t.deadzone_desc,
    unit: Unit::Percent,
    range: |_, _| (0, u16::from(Shape::MAX_DEADZONE)),
    presets: &[0, 5, 10, 15, 20, 25],
    names: &[],
    advanced: false,
    get: |p, side| u16::from(stick(p, side).deadzone),
    set: |p, side, v| set_stick(p, side, |s| s.deadzone = v as u8),
    edit: sticks_edit,
};

pub static ANTI_DEADZONE: NumberSetting = NumberSetting {
    id: "anti-deadzone",
    label: |t| t.anti_deadzone,
    tip: |t| t.anti_deadzone_desc,
    unit: Unit::Percent,
    range: |_, _| (0, u16::from(Shape::MAX_ANTI_DEADZONE)),
    presets: &[0, 10, 15, 20, 30],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(stick(p, side).anti_deadzone),
    set: |p, side, v| set_stick(p, side, |s| s.anti_deadzone = v as u8),
    edit: sticks_edit,
};

pub static FULL_TILT: NumberSetting = NumberSetting {
    id: "full-tilt",
    label: |t| t.full_tilt,
    tip: |t| t.full_tilt_desc,
    unit: Unit::Percent,
    range: |_, _| (u16::from(Shape::MIN_FULL_TILT), 100),
    presets: &[100, 95, 90, 85, 80],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(stick(p, side).full_tilt),
    set: |p, side, v| set_stick(p, side, |s| s.full_tilt = v as u8),
    edit: sticks_edit,
};

pub static CURVE: NumberSetting = NumberSetting {
    id: "curve",
    label: |t| t.curve,
    tip: |t| t.curve_desc,
    unit: Unit::Power,
    range: |_, _| (Shape::MIN_CURVE, Shape::MAX_CURVE),
    presets: &[Shape::LINEAR, 150, 200, 70],
    names: &[(Shape::LINEAR, |t| t.curve_linear), (150, |t| t.curve_precise), (200, |t| t.curve_very_precise), (70, |t| t.curve_quick)],
    advanced: false,
    get: |p, side| stick(p, side).curve,
    set: |p, side, v| set_stick(p, side, |s| s.curve = v),
    edit: sticks_edit,
};

pub static STICKS: [&NumberSetting; 4] = [&DEADZONE, &ANTI_DEADZONE, &FULL_TILT, &CURVE];

pub static GYRO_SENSITIVITY: NumberSetting = NumberSetting {
    id: "gyro-sens",
    label: |t| t.gyro_sensitivity,
    tip: |t| t.tuning.gyro_sensitivity_desc,
    unit: Unit::Percent,
    range: |_, _| (25, 400),
    presets: &[50, 75, 100, 150, 200, 300],
    names: &[],
    advanced: false,
    get: |p, _| p.gyro.sensitivity,
    set: |p, _, v| p.gyro.sensitivity = v,
    edit: gyro_edit,
};

/// 0 is the same as the sensitivity.
pub static GYRO_AIM_SENSITIVITY: NumberSetting = NumberSetting {
    id: "gyro-aim-sens",
    label: |t| t.gyro_aim_sensitivity,
    tip: |t| t.tuning.gyro_aim_sensitivity_desc,
    unit: Unit::Percent,
    range: |_, _| (25, 400),
    presets: &[0, 50, 75, 100, 150, 200],
    names: &[(0, |t| t.gyro_same)],
    advanced: true,
    get: |p, _| p.gyro.aim_sensitivity.unwrap_or(0),
    set: |p, _, v| p.gyro.aim_sensitivity = (v != 0).then_some(v),
    edit: gyro_edit,
};

pub static GYRO_VERTICAL: NumberSetting = NumberSetting {
    id: "gyro-vertical",
    label: |t| t.gyro_vertical,
    tip: |t| t.tuning.gyro_vertical_desc,
    unit: Unit::Percent,
    range: |_, _| (25, 200),
    presets: &[50, 75, 100, 125, 150],
    names: &[],
    advanced: true,
    get: |p, _| p.gyro.y_scale,
    set: |p, _, v| p.gyro.y_scale = v,
    edit: gyro_edit,
};

pub static GYRO_TIGHTENING: NumberSetting = NumberSetting {
    id: "gyro-tightening",
    label: |t| t.gyro_tightening,
    tip: |t| t.gyro_tightening_desc,
    unit: Unit::DegreesPerSecond,
    range: |_, _| (0, 30),
    presets: &[0, 5, 10, 15],
    names: &[(0, off)],
    advanced: true,
    get: |p, _| p.gyro.tightening,
    set: |p, _, v| p.gyro.tightening = v,
    edit: gyro_edit,
};

pub static GYRO_ANTI_DEADZONE: NumberSetting = NumberSetting {
    id: "gyro-anti-deadzone",
    label: |t| t.gyro_anti_deadzone,
    tip: |t| t.gyro_anti_deadzone_desc,
    unit: Unit::Percent,
    range: |_, _| (0, 40),
    presets: &[0, 6, 12, 18, 24],
    names: &[],
    advanced: true,
    get: |p, _| u16::from(p.gyro.anti_deadzone),
    set: |p, _, v| p.gyro.anti_deadzone = v as u8,
    edit: gyro_edit,
};

/// The custom acceleration's values, read as the light one's while there is none.
fn accel(p: &Profile) -> Acceleration {
    p.gyro.acceleration.unwrap_or(Acceleration::LIGHT)
}

fn set_accel(p: &mut Profile, f: impl FnOnce(&mut Acceleration)) {
    let mut a = accel(p);
    f(&mut a);
    p.gyro.acceleration = Some(a);
}

pub static GYRO_FAST: NumberSetting = NumberSetting {
    id: "gyro-fast",
    label: |t| t.gyro_fast,
    tip: |t| t.tuning.gyro_fast_desc,
    unit: Unit::MorePercent,
    range: |_, _| (0, 300),
    presets: &[25, 50, 100, 200],
    names: &[],
    advanced: true,
    get: |p, _| accel(p).factor.saturating_sub(100),
    set: |p, _, v| set_accel(p, |a| a.factor = v + 100),
    edit: gyro_edit,
};

pub static GYRO_FROM: NumberSetting = NumberSetting {
    id: "gyro-from",
    label: |t| t.gyro_from,
    tip: |t| t.tuning.gyro_from_desc,
    unit: Unit::DegreesPerSecond,
    range: |p, _| (0, accel(p).to.saturating_sub(10).min(300)),
    presets: &[0, 20, 40, 60, 90],
    names: &[],
    advanced: true,
    get: |p, _| accel(p).from,
    set: |p, _, v| set_accel(p, |a| a.from = v),
    edit: gyro_edit,
};

pub static GYRO_TO: NumberSetting = NumberSetting {
    id: "gyro-to",
    label: |t| t.gyro_to,
    tip: |t| t.tuning.gyro_to_desc,
    unit: Unit::DegreesPerSecond,
    range: |p, _| (accel(p).from + 10, 600),
    presets: &[120, 160, 180, 240, 300],
    names: &[],
    advanced: true,
    get: |p, _| accel(p).to,
    set: |p, _, v| set_accel(p, |a| a.to = v),
    edit: gyro_edit,
};

pub static PRESSURE_START: NumberSetting = NumberSetting {
    id: "pressure-start",
    label: |t| t.pressure_start,
    tip: |t| t.pressure_start_desc,
    unit: Unit::Percent,
    range: |_, _| (0, u16::from(crate::profile::Pressure::MAX_START)),
    presets: &[0, 5, 10, 15, 20],
    names: &[],
    advanced: true,
    get: |p, _| u16::from(p.pressure.start),
    set: |p, _, v| p.pressure.start = v as u8,
    edit: pressure_edit,
};

pub static PRESSURE_FULL: NumberSetting = NumberSetting {
    id: "pressure-full",
    label: |t| t.pressure_full,
    tip: |t| t.pressure_full_desc,
    unit: Unit::Percent,
    range: |_, _| (u16::from(crate::profile::Pressure::MIN_FULL), 100),
    presets: &[100, 90, 80, 70, 60],
    names: &[],
    advanced: true,
    get: |p, _| u16::from(p.pressure.full),
    set: |p, _, v| p.pressure.full = v as u8,
    edit: pressure_edit,
};

pub static TOUCH_SENSITIVITY: NumberSetting = NumberSetting {
    id: "touch-sens",
    label: |t| t.lab.sensitivity,
    tip: |t| t.lab.sensitivity_tip,
    unit: Unit::Percent,
    range: |_, _| (10, 400),
    presets: &[50, 75, 100, 150, 200],
    names: &[],
    advanced: false,
    get: |p, _| p.lab.touch.sensitivity,
    set: |p, _, v| p.lab.touch.sensitivity = v,
    edit: lab_edit,
};

pub static TOUCH_GLIDE: NumberSetting = NumberSetting {
    id: "touch-glide",
    label: |t| t.lab.friction,
    tip: |t| t.lab.friction_tip,
    unit: Unit::Ms,
    range: |_, _| (40, 1000),
    presets: &[100, 180, 300, 500],
    names: &[],
    advanced: true,
    get: |p, _| p.lab.touch.friction_ms,
    set: |p, _, v| p.lab.touch.friction_ms = v,
    edit: lab_edit,
};

pub static FLICK_COUNTS: NumberSetting = NumberSetting {
    id: "flick-counts",
    label: |t| t.lab.counts,
    tip: |t| t.lab.counts_tip,
    unit: Unit::None,
    range: |_, _| (100, 60000),
    presets: &[1800, 3600, 7200, 16384],
    names: &[],
    advanced: false,
    get: |p, _| p.lab.flick.counts_per_turn,
    set: |p, _, v| p.lab.flick.counts_per_turn = v,
    edit: lab_edit,
};

pub static FLICK_DURATION: NumberSetting = NumberSetting {
    id: "flick-duration",
    label: |t| t.lab.duration,
    tip: |t| t.lab.duration_tip,
    unit: Unit::Ms,
    range: |_, _| (20, 300),
    presets: &[40, 80, 120, 200],
    names: &[],
    advanced: true,
    get: |p, _| p.lab.flick.duration_ms,
    set: |p, _, v| p.lab.flick.duration_ms = v,
    edit: lab_edit,
};

pub static FLICK_THRESHOLD: NumberSetting = NumberSetting {
    id: "flick-threshold",
    label: |t| t.lab.threshold,
    tip: |t| t.lab.threshold_tip,
    unit: Unit::Percent,
    range: |_, _| (50, 99),
    presets: &[70, 80, 85, 90, 95],
    names: &[],
    advanced: true,
    get: |p, _| u16::from(p.lab.flick.threshold),
    set: |p, _, v| p.lab.flick.threshold = v as u8,
    edit: lab_edit,
};

pub static FLICK_GYRO: NumberSetting = NumberSetting {
    id: "flick-gyro-sens",
    label: |t| t.lab.gyro_sens,
    tip: |t| t.lab.gyro_sens_tip,
    unit: Unit::None,
    range: |_, _| (1, 100),
    presets: &[5, 10, 20, 40],
    names: &[],
    advanced: false,
    get: |p, _| p.lab.flick.gyro_sensitivity,
    set: |p, _, v| p.lab.flick.gyro_sensitivity = v,
    edit: lab_edit,
};

/// A trigger's mode, the left one's or the right one's (`side` 1).
pub static TRIGGER_SOFT: NumberSetting = NumberSetting {
    id: "trigger-soft",
    label: |t| t.lab.soft,
    tip: |t| t.lab.soft_tip,
    unit: Unit::Percent,
    range: |_, _| (1, 90),
    presets: &[5, 15, 25, 40, 50],
    names: &[],
    advanced: false,
    get: |p, side| u16::from(p.lab.triggers[side].soft),
    set: |p, side, v| p.lab.triggers[side].soft = v as u8,
    edit: lab_edit,
};

pub static TRIGGER_FULL: NumberSetting = NumberSetting {
    id: "trigger-full",
    label: |t| t.lab.full,
    tip: |t| t.lab.full_tip,
    unit: Unit::Percent,
    range: |p, side| (u16::from(p.lab.triggers[side].soft) + 1, 100),
    presets: &[70, 80, 90, 100],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(p.lab.triggers[side].full),
    set: |p, side, v| p.lab.triggers[side].full = v as u8,
    edit: lab_edit,
};

pub static TRIGGER_GAP: NumberSetting = NumberSetting {
    id: "trigger-gap",
    label: |t| t.lab.hysteresis,
    tip: |t| t.lab.hysteresis_tip,
    unit: Unit::Percent,
    range: |_, _| (1, 20),
    presets: &[2, 3, 5, 10],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(p.lab.triggers[side].hysteresis),
    set: |p, side, v| p.lab.triggers[side].hysteresis = v as u8,
    edit: lab_edit,
};

pub static TRIGGER_WAIT: NumberSetting = NumberSetting {
    id: "trigger-wait",
    label: |t| t.lab.delay,
    tip: |t| t.lab.delay_tip,
    unit: Unit::Ms,
    range: |_, _| (10, 1000),
    presets: &[50, 100, 150, 250],
    names: &[],
    advanced: true,
    get: |p, side| p.lab.triggers[side].delay_ms,
    set: |p, side, v| p.lab.triggers[side].delay_ms = v,
    edit: lab_edit,
};

pub static DEBOUNCE: NumberSetting = NumberSetting {
    id: "debounce",
    label: |t| t.lab.debounce,
    tip: |t| t.lab.debounce_note,
    unit: Unit::Ms,
    range: |_, _| (0, 100),
    presets: &[0, 10, 20, 40],
    names: &[(0, off)],
    advanced: false,
    get: |p, _| p.lab.debounce_ms,
    set: |p, _, v| p.lab.debounce_ms = v,
    edit: lab_edit,
};

pub static LIGHT_CYCLE: NumberSetting = NumberSetting {
    id: "light-cycle",
    label: |t| t.lab.period,
    tip: |t| t.lab.period_tip,
    unit: Unit::Ms,
    range: |_, _| (500, 30000),
    presets: &[2000, 4000, 8000],
    names: &[],
    advanced: false,
    get: |p, _| p.lab.dynamic.period_ms,
    set: |p, _, v| p.lab.dynamic.period_ms = v,
    edit: lab_edit,
};

pub static LIGHT_IDLE: NumberSetting = NumberSetting {
    id: "light-idle",
    label: |t| t.lab.idle,
    tip: |t| t.lab.idle_tip,
    unit: Unit::Seconds,
    range: |_, _| (0, 600),
    presets: &[0, 30, 60, 300],
    names: &[(0, off)],
    advanced: true,
    get: |p, _| p.lab.dynamic.idle_seconds,
    set: |p, _, v| p.lab.dynamic.idle_seconds = v,
    edit: lab_edit,
};

fn effect_click(p: &Profile, side: usize) -> bool {
    p.lab.adaptive[side].mode == EffectMode::Click
}

/// A trigger's effect, the left one's or the right one's (`side` 1).
pub static EFFECT_START: NumberSetting = NumberSetting {
    id: "effect-start",
    label: |t| t.lab.start,
    tip: |t| t.lab.start_tip,
    unit: Unit::None,
    range: |p, side| if effect_click(p, side) { (2, 7) } else { (0, 9) },
    presets: &[0, 2, 3, 5, 7],
    names: &[],
    advanced: false,
    get: |p, side| u16::from(p.lab.adaptive[side].start),
    set: |p, side, v| p.lab.adaptive[side].start = v as u8,
    edit: lab_edit,
};

pub static EFFECT_END: NumberSetting = NumberSetting {
    id: "effect-end",
    label: |t| t.lab.end,
    tip: |t| t.lab.end_tip,
    unit: Unit::None,
    range: |p, side| (u16::from(p.lab.adaptive[side].start) + 1, 8),
    presets: &[5, 7, 8],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(p.lab.adaptive[side].end),
    set: |p, side, v| p.lab.adaptive[side].end = v as u8,
    edit: lab_edit,
};

pub static EFFECT_STRENGTH: NumberSetting = NumberSetting {
    id: "effect-strength",
    label: |t| t.lab.strength,
    tip: |t| t.lab.strength_tip,
    unit: Unit::None,
    range: |_, _| (0, 8),
    presets: &[1, 3, 5, 8],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(p.lab.adaptive[side].strength),
    set: |p, side, v| p.lab.adaptive[side].strength = v as u8,
    edit: lab_edit,
};

pub static EFFECT_FREQUENCY: NumberSetting = NumberSetting {
    id: "effect-frequency",
    label: |t| t.lab.frequency,
    tip: |t| t.lab.frequency_tip,
    unit: Unit::Hz,
    range: |_, _| (1, 100),
    presets: &[5, 10, 20, 40],
    names: &[],
    advanced: true,
    get: |p, side| u16::from(p.lab.adaptive[side].frequency),
    set: |p, side, v| p.lab.adaptive[side].frequency = v as u8,
    edit: lab_edit,
};

pub static RUMBLE_STRENGTH: NumberSetting = NumberSetting {
    id: "rumble-strength",
    label: |t| t.lab.rumble_strength,
    tip: |t| t.lab.rumble_strength_tip,
    unit: Unit::Percent,
    range: |_, _| (10, 100),
    presets: &[25, 50, 75, 100],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.lab.trigger_rumble.strength),
    set: |p, _, v| p.lab.trigger_rumble.strength = v as u8,
    edit: lab_edit,
};

pub static WHEEL_START: NumberSetting = NumberSetting {
    id: "wheel-start",
    label: |t| t.wheel.start,
    tip: |t| t.wheel.start_tip,
    unit: Unit::Percent,
    range: |_, _| (0, u16::from(crate::wheel::Wheel::MAX_START)),
    presets: &[0, 5, 10, 15, 20],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.lab.wheel.start),
    set: |p, _, v| p.lab.wheel.start = v as u8,
    edit: lab_edit,
};

pub static WHEEL_FULL: NumberSetting = NumberSetting {
    id: "wheel-full",
    label: |t| t.wheel.full,
    tip: |t| t.wheel.full_tip,
    unit: Unit::Percent,
    range: |p, _| (u16::from(crate::wheel::Wheel::MIN_FULL.max(p.lab.wheel.start + 1)), 100),
    presets: &[100, 90, 80, 70, 60],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.lab.wheel.full),
    set: |p, _, v| p.lab.wheel.full = v as u8,
    edit: lab_edit,
};

pub static WHEEL_MOUSE: NumberSetting = NumberSetting {
    id: "wheel-mouse",
    label: |t| t.wheel.mouse_speed,
    tip: |t| t.wheel.mouse_speed_tip,
    unit: Unit::None,
    range: |_, _| crate::wheel::Wheel::MOUSE_SPEED,
    presets: &[600, 1200, 2400, 4000],
    names: &[],
    advanced: false,
    get: |p, _| p.lab.wheel.mouse_speed,
    set: |p, _, v| p.lab.wheel.mouse_speed = v,
    edit: lab_edit,
};

pub static WHEEL_CURVE: NumberSetting = NumberSetting {
    id: "wheel-curve",
    label: |t| t.curve,
    tip: |t| t.wheel.curve_tip,
    unit: Unit::Power,
    range: |_, _| (Shape::MIN_CURVE, Shape::MAX_CURVE),
    presets: &[Shape::LINEAR, 150, 200, 70],
    names: &[(Shape::LINEAR, |t| t.curve_linear), (150, |t| t.curve_precise), (200, |t| t.curve_very_precise), (70, |t| t.curve_quick)],
    advanced: false,
    get: |p, _| p.lab.wheel.curve,
    set: |p, _, v| p.lab.wheel.curve = v,
    edit: lab_edit,
};

pub static WHEEL_PRESS: NumberSetting = NumberSetting {
    id: "wheel-press",
    label: |t| t.wheel.press,
    tip: |t| t.wheel.press_tip,
    unit: Unit::Percent,
    range: |_, _| (u16::from(crate::wheel::Wheel::PRESS.0), u16::from(crate::wheel::Wheel::PRESS.1)),
    presets: &[30, 50, 70, 90],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.lab.wheel.press),
    set: |p, _, v| p.lab.wheel.press = v as u8,
    edit: lab_edit,
};

pub static WHEEL_TOUCH: NumberSetting = NumberSetting {
    id: "wheel-touch",
    label: |t| t.wheel.touch_reach,
    tip: |t| t.wheel.touch_reach_tip,
    unit: Unit::Percent,
    range: |_, _| (u16::from(crate::wheel::Wheel::TOUCH_REACH.0), u16::from(crate::wheel::Wheel::TOUCH_REACH.1)),
    presets: &[100, 75, 50, 25],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.lab.wheel.touch_reach),
    set: |p, _, v| p.lab.wheel.touch_reach = v as u8,
    edit: lab_edit,
};

pub static BRIGHTNESS: NumberSetting = NumberSetting {
    id: "brightness",
    label: |t| t.brightness,
    tip: |t| t.lab.brightness_tip,
    unit: Unit::Percent,
    range: |_, _| (u16::from(crate::profile::MIN_BRIGHTNESS), 100),
    presets: &[25, 50, 75, 100],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.brightness),
    set: |p, _, v| p.brightness = v as u8,
    edit: |p| Edit::Brightness(p.brightness),
};

pub static GAME_RUMBLE: NumberSetting = NumberSetting {
    id: "game-rumble",
    label: |t| t.lab.game_rumble,
    tip: |t| t.lab.game_rumble_tip,
    unit: Unit::Percent,
    range: |_, _| (0, u16::from(crate::profile::MAX_RUMBLE)),
    presets: &[0, 50, 100, 150],
    names: &[],
    advanced: false,
    get: |p, _| u16::from(p.rumble),
    set: |p, _, v| p.rumble = v as u8,
    edit: |p| Edit::Rumble(p.rumble),
};

/// Every setting, for the checks below and anyone who lists them.
pub static ALL: [&NumberSetting; 40] = [
    &BRIGHTNESS,
    &GAME_RUMBLE,
    &DEADZONE,
    &ANTI_DEADZONE,
    &FULL_TILT,
    &CURVE,
    &GYRO_SENSITIVITY,
    &GYRO_AIM_SENSITIVITY,
    &GYRO_VERTICAL,
    &GYRO_TIGHTENING,
    &GYRO_ANTI_DEADZONE,
    &GYRO_FAST,
    &GYRO_FROM,
    &GYRO_TO,
    &PRESSURE_START,
    &PRESSURE_FULL,
    &TOUCH_SENSITIVITY,
    &TOUCH_GLIDE,
    &FLICK_COUNTS,
    &FLICK_DURATION,
    &FLICK_THRESHOLD,
    &FLICK_GYRO,
    &TRIGGER_SOFT,
    &TRIGGER_FULL,
    &TRIGGER_GAP,
    &TRIGGER_WAIT,
    &DEBOUNCE,
    &LIGHT_CYCLE,
    &LIGHT_IDLE,
    &EFFECT_START,
    &EFFECT_END,
    &EFFECT_STRENGTH,
    &EFFECT_FREQUENCY,
    &RUMBLE_STRENGTH,
    &WHEEL_START,
    &WHEEL_FULL,
    &WHEEL_MOUSE,
    &WHEEL_CURVE,
    &WHEEL_PRESS,
    &WHEEL_TOUCH,
];

/// The settings of a section back to a new profile's, its choices of what is on left as they are:
/// a reset tunes, it does not turn a feature off.
pub mod reset {
    use super::*;
    use crate::profile::{Gyro, Pressure, Sticks};

    /// Both sticks' shapes and where they rest; one shape each stays one each, and the triggers'
    /// stick, set with the triggers, stays.
    pub fn sticks(s: Sticks) -> Sticks {
        Sticks { right: s.right.map(|_| Shape::default()), triggers: s.triggers, ..Sticks::default() }
    }

    pub fn gyro(g: Gyro) -> Gyro {
        Gyro { mode: g.mode, toggle: g.toggle, ..Gyro::default() }
    }

    pub fn pressure(p: Pressure) -> Pressure {
        let d = Pressure::default();
        Pressure { start: d.start, full: d.full, ..p }
    }

    pub fn touch(c: Config) -> Config {
        Config { touch: crate::lab::TouchMouse { mode: c.touch.mode, ..Default::default() }, ..c }
    }

    pub fn flick(c: Config) -> Config {
        let d = crate::lab::Flick::default();
        Config {
            flick: crate::lab::Flick {
                enabled: c.flick.enabled,
                gyro_mouse: c.flick.gyro_mouse,
                gyro_sensitivity: c.flick.gyro_sensitivity,
                ..d
            },
            ..c
        }
    }

    pub fn flick_gyro(c: Config) -> Config {
        let d = crate::lab::Flick::default();
        Config { flick: crate::lab::Flick { gyro_mouse: d.gyro_mouse, gyro_sensitivity: d.gyro_sensitivity, ..c.flick }, ..c }
    }

    pub fn trigger_modes(c: Config) -> Config {
        let triggers = c.triggers.map(|t| crate::lab::TriggerInput { mode: t.mode, ..Default::default() });
        Config { triggers, ..c }
    }

    pub fn trigger_effects(c: Config) -> Config {
        let adaptive = c.adaptive.map(|e| crate::lab::TriggerEffect { mode: e.mode, ..Default::default() });
        Config { adaptive, ..c }
    }

    pub fn trigger_rumble(c: Config) -> Config {
        Config { trigger_rumble: crate::lab::TriggerRumble { mode: c.trigger_rumble.mode, ..Default::default() }, ..c }
    }

    pub fn button_filter(c: Config) -> Config {
        Config { debounce_ms: Config::default().debounce_ms, ..c }
    }

    /// The wheel's numbers; what it moves stays, and so does the right stick letting go.
    pub fn wheel(c: Config) -> Config {
        let d = crate::wheel::Wheel::default();
        Config { wheel: crate::wheel::Wheel { mode: c.wheel.mode, held: c.wheel.held, lock_stick: c.wheel.lock_stick, ..d }, ..c }
    }

    pub fn light_effects(c: Config) -> Config {
        Config { dynamic: crate::lab::DynamicLight { mode: c.dynamic.mode, ..Default::default() }, ..c }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{EN, PT, ZH};

    #[test]
    fn typed_values_read_either_way() {
        assert_eq!(DEADZONE.parse(" 12 % ", &EN), Some(12));
        assert_eq!(DEADZONE.parse("7.6", &EN), Some(8));
        assert_eq!(CURVE.parse("1,5", &PT), Some(150));
        assert_eq!(CURVE.parse("2", &EN), Some(200));
        assert_eq!(CURVE.parse("0.333", &EN), Some(33));
        assert_eq!(TOUCH_GLIDE.parse("300 ms", &EN), Some(300));
        assert_eq!(LIGHT_IDLE.parse("30 秒", &ZH), Some(30));
        assert_eq!(GYRO_FAST.parse("+50", &EN), Some(50));
        for bad in ["", "-3", "abc", "inf", "1e9"] {
            assert_eq!(DEADZONE.parse(bad, &EN), None, "{bad}");
        }
    }

    #[test]
    fn values_as_people_write_them() {
        assert_eq!([power(150, &EN), power(200, &EN), power(75, &PT), power(125, &PT)], ["1.5", "2", "0,75", "1,25"]);
        assert_eq!(CURVE.label(150, &EN), EN.curve_precise);
        assert_eq!(CURVE.label(180, &PT), "1,8");
        assert_eq!(FULL_TILT.label(92, &EN), "92");
        assert_eq!(FULL_TILT.with_unit(92, &EN), "92 %");
        assert_eq!(TOUCH_GLIDE.with_unit(180, &ZH), "180 毫秒");
        assert_eq!(CURVE.typed(Shape::LINEAR, &EN), "1");
        assert_eq!(GYRO_TIGHTENING.label(0, &PT), PT.off);
        assert_eq!(GYRO_FAST.label(50, &EN), "+50");
    }

    #[test]
    fn every_default_is_offered_and_every_choice_taken() {
        let p = Profile::default();
        let mut ids = Vec::new();
        for s in ALL {
            for side in 0..2 {
                let d = s.default(side);
                assert!(s.takes(&p, side, d), "{}", s.id);
                let choices = s.choices(&p, side);
                assert!(s.presets.contains(&d), "{}: the default is among the presets", s.id);
                assert!(choices.iter().all(|&v| s.takes(&p, side, v)), "{}", s.id);
            }
            assert!(!(s.tip)(&EN).is_empty() && !(s.tip)(&PT).is_empty() && !(s.tip)(&ZH).is_empty(), "{} has a tip", s.id);
            assert!(!ids.contains(&s.id), "{} is declared once", s.id);
            ids.push(s.id);
        }
    }

    #[test]
    fn a_setting_changes_its_part_of_the_profile_and_no_other() {
        let p = Profile::default();
        let Edit::Sticks(s) = DEADZONE.apply(&p, 0, 99) else { panic!() };
        assert_eq!(s.left.deadzone, Shape::MAX_DEADZONE, "held to the range");
        let mut split = p.clone();
        split.sticks.right = Some(Shape::default());
        let Edit::Sticks(s) = CURVE.apply(&split, 1, 150) else { panic!() };
        assert_eq!((s.left.curve, s.right.unwrap().curve), (Shape::LINEAR, 150));
        let Edit::Gyro(g) = GYRO_AIM_SENSITIVITY.apply(&p, 0, 0) else { panic!() };
        assert_eq!(g.aim_sensitivity, None, "0 is the same as the sensitivity");
        let Edit::Gyro(g) = GYRO_FAST.apply(&p, 0, 100) else { panic!() };
        assert_eq!(g.acceleration, Some(Acceleration { factor: 200, ..Acceleration::LIGHT }));
        let Edit::Lab(c) = TRIGGER_FULL.apply(&p, 1, 10) else { panic!() };
        assert_eq!((c.triggers[1].full, c.triggers[0]), (26, Config::default().triggers[0]), "past the light press");
        let mut click = p.clone();
        click.lab.adaptive[0].mode = EffectMode::Click;
        assert_eq!(EFFECT_START.choices(&click, 0), [2, 3, 5, 7]);
    }

    #[test]
    fn a_reset_keeps_what_is_on() {
        let mut c = Config::default();
        c.touch.mode = crate::lab::TouchMode::Trackball;
        c.touch.friction_ms = 900;
        c.flick.enabled = true;
        c.flick.counts_per_turn = 100;
        c.flick.gyro_sensitivity = 40;
        let r = reset::touch(reset::flick(c));
        assert_eq!((r.touch.mode, r.touch.friction_ms), (crate::lab::TouchMode::Trackball, 180));
        assert_eq!((r.flick.enabled, r.flick.counts_per_turn, r.flick.gyro_sensitivity), (true, 3600, 40));
        assert_eq!(reset::flick_gyro(r).flick.gyro_sensitivity, 10);
        let g = crate::profile::Gyro { mode: crate::profile::GyroMode::Always, sensitivity: 300, ..Default::default() };
        assert_eq!(reset::gyro(g), crate::profile::Gyro { mode: crate::profile::GyroMode::Always, ..Default::default() });
    }
}
