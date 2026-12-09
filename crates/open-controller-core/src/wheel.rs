//! The Flydigi Apex 2's ABXY wheel: the face buttons slide as one, and the pad says how far in
//! bytes of its own report (`flydigi::parse`). Its firmware also adds the slide to the right
//! stick, so out of the box the wheel is a second right stick. Here it can move something else:
//! the left stick, the mouse, four buttons, the triggers and the left stick as in a racing game,
//! or a finger on a DualShock 4's touchpad. Holding X, Y or B can pick another of these while it
//! is held.
use crate::extras::{WHEEL_DOWN, WHEEL_LEFT, WHEEL_RIGHT, WHEEL_UP};
use crate::mapping::{PadState, Touch, axis, button};
use crate::profile::Shape;
use serde::{Deserialize, Deserializer, Serialize};

/// What the wheel moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Mode {
    /// The right stick, as the firmware has it.
    #[default]
    RightStick,
    LeftStick,
    /// The mouse pointer (Windows).
    Mouse,
    /// Its four directions, as buttons each assigned on its own ([`DIRECTIONS`]).
    Buttons,
    /// Up the right trigger, down the left one, and the sides the left stick, to steer.
    Racing,
    /// A finger on the touchpad, slid as the wheel is: only a DualShock 4 has one (Windows).
    Touchpad,
    /// Nothing.
    Off,
}

/// A value a newer version wrote reads as the default, not as a broken settings file.
impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match serde_json::Value::deserialize(d)?.as_str() {
            Some("LeftStick") => Mode::LeftStick,
            Some("Mouse") => Mode::Mouse,
            Some("Buttons") => Mode::Buttons,
            Some("Racing") => Mode::Racing,
            Some("Touchpad") => Mode::Touchpad,
            Some("Off") => Mode::Off,
            _ => Mode::RightStick,
        })
    }
}

impl Mode {
    pub const ALL: [Mode; 7] = [Mode::RightStick, Mode::LeftStick, Mode::Mouse, Mode::Buttons, Mode::Racing, Mode::Touchpad, Mode::Off];

    /// Whether it works here: the mouse and the touchpad only on Windows.
    pub fn available(self) -> bool {
        cfg!(windows) || !matches!(self, Mode::Mouse | Mode::Touchpad)
    }
}

/// The buttons that pick another mode while held, in the order [`Wheel::held`] keeps theirs: they
/// sit on the wheel, so a thumb holds one while it slides.
pub const HOLD: [u32; 3] = [button::WEST, button::NORTH, button::EAST];

/// The four directions as buttons, up, down, left and right.
pub const DIRECTIONS: [u8; 4] = [WHEEL_UP, WHEEL_DOWN, WHEEL_LEFT, WHEEL_RIGHT];

/// The wheel's settings, in a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheel {
    /// What it moves with none of [`HOLD`] held.
    pub mode: Mode,
    /// What it moves while X, Y or B is held; `None` is the same as with none. The first one held
    /// counts.
    pub held: [Option<Mode>; 3],
    /// The part of its travel that counts, in percent: a slide shorter than `start` is none, one
    /// from `full` on is all the way, and the rest is stretched between.
    pub start: u8,
    pub full: u8,
    /// The response curve, as the power what counts is raised to, in hundredths, as a stick's
    /// (`profile::Shape::curve`): 100 is linear, more is slower near the middle.
    pub curve: u16,
    /// How fast it moves the mouse slid all the way, in pixels a second.
    pub mouse_speed: u16,
    /// As buttons, how far a direction slides before it presses, in percent; it lets go below
    /// seven tenths of that.
    pub press: u8,
    /// On the touchpad, how far the finger goes from the middle slid all the way, in percent of
    /// the way to the edge.
    pub touch_reach: u8,
    /// The right stick is let go while the wheel slides, so the firmware's copy of the slide does
    /// not move it too. The real stick then does nothing until the wheel is back.
    pub lock_stick: bool,
}

impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            mode: Mode::RightStick,
            held: [None; 3],
            start: 10,
            full: 100,
            curve: Shape::LINEAR,
            mouse_speed: 1200,
            press: 50,
            touch_reach: 100,
            lock_stick: true,
        }
    }
}

impl Wheel {
    pub const MAX_START: u8 = 40;
    pub const MIN_FULL: u8 = 50;
    pub const MOUSE_SPEED: (u16, u16) = (100, 6000);
    pub const PRESS: (u8, u8) = (10, 95);
    pub const TOUCH_REACH: (u8, u8) = (10, 100);

    pub fn clean(mut self) -> Self {
        self.start = self.start.min(Self::MAX_START);
        self.full = self.full.clamp(Self::MIN_FULL.max(self.start + 1), 100);
        self.curve = self.curve.clamp(Shape::MIN_CURVE, Shape::MAX_CURVE);
        self.mouse_speed = self.mouse_speed.clamp(Self::MOUSE_SPEED.0, Self::MOUSE_SPEED.1);
        self.press = self.press.clamp(Self::PRESS.0, Self::PRESS.1);
        self.touch_reach = self.touch_reach.clamp(Self::TOUCH_REACH.0, Self::TOUCH_REACH.1);
        self
    }

    /// Whether any of its modes is `m`, alone or with a button held.
    pub fn uses(&self, m: Mode) -> bool {
        self.mode == m || self.held.contains(&Some(m))
    }

    /// Whether any of its modes moves the mouse.
    pub fn uses_mouse(&self) -> bool {
        cfg!(windows) && self.uses(Mode::Mouse)
    }

    /// The slide `at` (stick units, Y down) as it counts, each axis -1 to 1 and no longer than 1
    /// together: nothing within `start`, all the way from `full` on, bent by `curve` between.
    pub fn counted(self, at: [i16; 2]) -> [f32; 2] {
        let [x, y] = at.map(|v| (f32::from(v) / 32767.).clamp(-1., 1.));
        let reach = x.hypot(y);
        let (lo, hi) = (f32::from(self.start) / 100., f32::from(self.full) / 100.);
        if reach <= lo || reach == 0. {
            return [0., 0.];
        }
        let past = ((reach - lo) / (hi - lo).max(0.01)).min(1.);
        let curved = if self.curve == Shape::LINEAR { past } else { past.powf(f32::from(self.curve) / 100.) };
        let k = curved / reach;
        [x * k, y * k]
    }
}

/// A slide byte of the report as stick units, 0x80 as the middle.
pub fn from_byte(v: u8) -> i16 {
    let off = i32::from(v) - 0x80;
    (if off >= 0 { off * 32767 / 0x7F } else { off * 256 }) as i16
}

/// What the wheel holds between passes.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    /// X, Y or B held as the wheel slid: the game no longer gets it, until it is let go.
    withheld: u64,
    /// The directions pressed as buttons, as [`DIRECTIONS`]' bits.
    pressed: u64,
}

/// A direction pressed lets go below this much of where it pressed.
const LET_GO: f32 = 0.7;

impl State {
    /// Puts the wheel into `out`, the state games are to get, from `raw`, the pad as read. Returns
    /// how far to move the mouse, in pixels, `dt` seconds after the last pass.
    pub fn apply(&mut self, raw: &PadState, out: &mut PadState, cfg: Wheel, dt: f32) -> (f32, f32) {
        let cfg = cfg.clean();
        let w = cfg.counted(raw.wheel);
        let sliding = w != [0., 0.];
        let held = HOLD.iter().zip(cfg.held).position(|(&b, m)| m.is_some() && raw.pressed(b));
        let mode = held.and_then(|i| cfg.held[i]).unwrap_or(cfg.mode);
        let mode = if mode.available() { mode } else { Mode::Off };
        if sliding && let Some(i) = held {
            self.withheld |= 1 << HOLD[i];
        }
        self.withheld &= raw.buttons;
        out.buttons &= !self.withheld;
        if mode != Mode::Buttons {
            self.pressed = 0;
        }
        let lock = sliding && cfg.lock_stick;
        if lock {
            out.axes[axis::RIGHT_X] = 0;
            out.axes[axis::RIGHT_Y] = 0;
        }
        let mut mouse = (0., 0.);
        match mode {
            Mode::RightStick if lock => put(out, axis::RIGHT_X, w),
            Mode::RightStick | Mode::Off => {}
            Mode::LeftStick => put(out, axis::LEFT_X, w),
            Mode::Mouse => {
                let speed = f32::from(cfg.mouse_speed) * dt;
                mouse = (w[0] * speed, w[1] * speed);
            }
            Mode::Buttons => {
                let [x, y] = w;
                let press = f32::from(cfg.press) / 100.;
                for (i, v) in [-y, y, -x, x].into_iter().enumerate() {
                    let bit = 1 << DIRECTIONS[i];
                    let on = v > press || self.pressed & bit != 0 && v > press * LET_GO;
                    self.pressed = self.pressed & !bit | if on { bit } else { 0 };
                }
            }
            Mode::Racing => {
                let pull = |v: f32| (v.clamp(0., 1.) * 32767.) as i16;
                out.axes[axis::RIGHT_TRIGGER] = out.axes[axis::RIGHT_TRIGGER].max(pull(-w[1]));
                out.axes[axis::LEFT_TRIGGER] = out.axes[axis::LEFT_TRIGGER].max(pull(w[1]));
                put(out, axis::LEFT_X, [w[0], 0.]);
            }
            Mode::Touchpad if sliding => {
                let half = f32::from(cfg.touch_reach) / 200.;
                out.touches[0] = Touch::from_position(true, 0.5 + w[0] * half, 0.5 + w[1] * half);
            }
            Mode::Touchpad => {}
        }
        out.buttons |= self.pressed;
        mouse
    }
}

/// Moves the stick whose X axis is `x` to `w`, unless the stick itself is pushed further.
fn put(out: &mut PadState, x: usize, w: [f32; 2]) {
    let now = [out.axes[x], out.axes[x + 1]].map(|v| f32::from(v) / 32767.);
    if w[0].hypot(w[1]) > now[0].hypot(now[1]) {
        out.axes[x] = (w[0] * 32767.).round() as i16;
        out.axes[x + 1] = (w[1] * 32767.).round() as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: i16 = 32767;

    fn pad(wheel: [i16; 2], right: [i16; 2], buttons: u64) -> PadState {
        let mut s = PadState { buttons, wheel, ..Default::default() };
        s.axes[axis::RIGHT_X] = right[0];
        s.axes[axis::RIGHT_Y] = right[1];
        s
    }

    /// The pad as the firmware sends it: the slide added to the right stick.
    fn slid(wheel: [i16; 2], buttons: u64) -> PadState {
        pad(wheel, wheel, buttons)
    }

    fn run(cfg: Wheel, raw: PadState) -> (PadState, (f32, f32)) {
        let mut out = raw;
        let mouse = State::default().apply(&raw, &mut out, cfg, 0.01);
        (out, mouse)
    }

    #[test]
    fn the_report_bytes_rest_near_the_middle() {
        assert_eq!(from_byte(0x80), 0);
        assert_eq!(from_byte(0xFF), FULL);
        assert_eq!(from_byte(0x00), -32768);
        // An owner's wheel at rest, 0x81 and 0x85, is within the default start.
        let rest = [from_byte(0x81), from_byte(0x85)];
        assert_eq!(Wheel::default().counted(rest), [0., 0.]);
    }

    #[test]
    fn the_range_stretches_what_lies_between_start_and_full() {
        let cfg = Wheel { start: 20, full: 60, ..Wheel::default() };
        assert_eq!(cfg.counted([6000, 0]), [0., 0.]);
        let [x, _] = cfg.counted([(0.4 * 32767.) as i16, 0]);
        assert!((x - 0.5).abs() < 0.01, "{x}");
        assert_eq!(cfg.counted([FULL, 0])[0], 1.);
        // Diagonals are measured by how far, not per axis.
        let [x, y] = cfg.counted([FULL, FULL]);
        assert!((x.hypot(y) - 1.).abs() < 0.001);
        // A curve bends the middle and keeps the ends.
        let bent = Wheel { curve: 200, ..cfg };
        let [x, _] = bent.counted([(0.4 * 32767.) as i16, 0]);
        assert!((x - 0.25).abs() < 0.01, "{x}");
        assert_eq!(bent.counted([FULL, 0])[0], 1.);
    }

    #[test]
    fn as_it_comes_the_wheel_stays_the_right_stick() {
        let raw = slid([FULL, 0], 0);
        let (out, mouse) = run(Wheel { lock_stick: false, ..Wheel::default() }, raw);
        assert_eq!(out, raw);
        assert_eq!(mouse, (0., 0.));
        // Locked, the right stick is the wheel as its range counts it.
        let (out, _) = run(Wheel { full: 50, ..Wheel::default() }, slid([FULL / 5 * 3, 0], 0));
        assert_eq!(out.axes[axis::RIGHT_X], FULL);
    }

    #[test]
    fn on_the_left_stick_the_right_one_lets_go_unless_told_not_to() {
        let cfg = Wheel { mode: Mode::LeftStick, ..Wheel::default() };
        let (out, _) = run(cfg, slid([0, FULL], 0));
        assert_eq!(out.axes[axis::LEFT_Y], FULL);
        assert_eq!((out.axes[axis::RIGHT_X], out.axes[axis::RIGHT_Y]), (0, 0));
        let (out, _) = run(Wheel { lock_stick: false, ..cfg }, slid([0, FULL], 0));
        assert_eq!((out.axes[axis::LEFT_Y], out.axes[axis::RIGHT_Y]), (FULL, FULL));
        // At rest the right stick is the player's, locked or not.
        let (out, _) = run(cfg, pad([0, 0], [FULL, 0], 0));
        assert_eq!(out.axes[axis::RIGHT_X], FULL);
    }

    #[test]
    fn the_left_stick_pushed_further_than_the_wheel_wins() {
        let mut raw = slid([FULL / 2, 0], 0);
        raw.axes[axis::LEFT_X] = -FULL;
        let (out, _) = run(Wheel { mode: Mode::LeftStick, ..Wheel::default() }, raw);
        assert_eq!(out.axes[axis::LEFT_X], -FULL);
    }

    #[test]
    fn the_mouse_moves_by_the_slide_and_the_time() {
        let cfg = Wheel { mode: Mode::Mouse, mouse_speed: 1000, ..Wheel::default() };
        let (out, mouse) = run(cfg, slid([FULL, 0], 0));
        if cfg!(windows) {
            assert!((mouse.0 - 10.).abs() < 0.01 && mouse.1 == 0., "{mouse:?}");
        } else {
            assert_eq!(mouse, (0., 0.));
        }
        assert_eq!(out.axes[axis::RIGHT_X], 0);
    }

    #[test]
    fn each_direction_presses_its_button_and_lets_go_lower() {
        let cfg = Wheel { mode: Mode::Buttons, ..Wheel::default() };
        let mut st = State::default();
        let mut step = |at: [i16; 2]| {
            let raw = slid(at, 0);
            let mut out = raw;
            st.apply(&raw, &mut out, cfg, 0.01);
            DIRECTIONS.map(|b| out.buttons & 1 << b != 0)
        };
        assert_eq!(step([0, -FULL]), [true, false, false, false]);
        // Back to 45% of the travel: past the default start, still held.
        let back = (0.1 + 0.9 * 0.45) * 32767.;
        assert_eq!(step([0, -back as i16]), [true, false, false, false]);
        assert_eq!(step([0, -(0.2 * 32767.) as i16]), [false; 4]);
        assert_eq!(step([FULL, FULL]), [false, true, false, true]);
        assert_eq!(step([-FULL, 0]), [false, false, true, false]);
        // Pressing further along, at 80%: 70% of the travel is not enough.
        let late = Wheel { press: 80, start: 0, ..cfg };
        let mut st = State::default();
        let mut at = |v: f32| {
            let raw = slid([(v * 32767.) as i16, 0], 0);
            let mut out = raw;
            st.apply(&raw, &mut out, late, 0.01);
            out.buttons & 1 << WHEEL_RIGHT != 0
        };
        assert_eq!([at(0.7), at(0.85), at(0.6), at(0.5)], [false, true, true, false]);
    }

    #[test]
    fn racing_pulls_the_triggers_and_steers_the_left_stick() {
        let cfg = Wheel { mode: Mode::Racing, ..Wheel::default() };
        let (out, _) = run(cfg, slid([0, -FULL], 0));
        assert_eq!((out.axes[axis::RIGHT_TRIGGER], out.axes[axis::LEFT_TRIGGER]), (FULL, 0));
        let (out, _) = run(cfg, slid([0, FULL], 0));
        assert_eq!((out.axes[axis::RIGHT_TRIGGER], out.axes[axis::LEFT_TRIGGER]), (0, FULL));
        let (out, _) = run(cfg, slid([-FULL, 0], 0));
        assert_eq!((out.axes[axis::LEFT_X], out.axes[axis::LEFT_Y]), (-FULL, 0));
    }

    #[test]
    fn on_the_touchpad_a_finger_slides_from_the_middle() {
        let cfg = Wheel { mode: Mode::Touchpad, ..Wheel::default() };
        let (out, _) = run(cfg, slid([FULL, 0], 0));
        if cfg!(windows) {
            assert_eq!(out.touches[0], Touch { down: true, x: 65535, y: 32768 });
        } else {
            assert!(!out.touches[0].down);
        }
        let (out, _) = run(cfg, slid([0, 0], 0));
        assert!(!out.touches[0].down);
        // A shorter reach keeps the finger nearer the middle.
        let (out, _) = run(Wheel { touch_reach: 50, ..cfg }, slid([0, FULL], 0));
        if cfg!(windows) {
            assert_eq!((out.touches[0].x, out.touches[0].y), (32768, 49151));
        }
    }

    #[test]
    fn a_held_button_picks_its_mode_and_is_kept_from_the_game_once_the_wheel_slides() {
        let x = 1 << button::WEST;
        let cfg = Wheel { mode: Mode::Off, held: [Some(Mode::LeftStick), None, None], ..Wheel::default() };
        let mut st = State::default();
        let mut step = |raw: PadState| {
            let mut out = raw;
            st.apply(&raw, &mut out, cfg, 0.01);
            out
        };
        // X alone reaches the game until the wheel moves.
        assert_eq!(step(slid([0, 0], x)).buttons, x);
        let out = step(slid([FULL, 0], x));
        assert_eq!((out.buttons, out.axes[axis::LEFT_X]), (0, FULL));
        // Still held with the wheel back: still kept.
        assert_eq!(step(slid([0, 0], x)).buttons, 0);
        // Let go and pressed again: it reaches the game.
        assert_eq!(step(slid([0, 0], 0)).buttons, 0);
        assert_eq!(step(slid([0, 0], x)).buttons, x);
        // Without X the wheel does what it does alone: nothing.
        let out = step(slid([FULL, 0], 0));
        assert_eq!((out.axes[axis::LEFT_X], out.axes[axis::RIGHT_X]), (0, 0));
    }

    #[test]
    fn a_button_with_no_mode_of_its_own_reaches_the_game() {
        let y = 1 << button::NORTH;
        let (out, _) = run(Wheel { mode: Mode::LeftStick, ..Wheel::default() }, slid([FULL, 0], y));
        assert_eq!((out.buttons, out.axes[axis::LEFT_X]), (y, FULL));
    }

    #[test]
    fn settings_from_a_newer_version_read_as_defaults() {
        let w: Wheel = serde_json::from_str(r#"{"mode":"Spin","held":[null,"Mouse","Fly"],"start":90,"full":5}"#).unwrap();
        assert_eq!(w.mode, Mode::RightStick);
        assert_eq!(w.held, [None, Some(Mode::Mouse), Some(Mode::RightStick)]);
        let w = Wheel { curve: 9000, press: 0, touch_reach: 255, ..w }.clean();
        assert_eq!((w.start, w.full), (Wheel::MAX_START, Wheel::MIN_FULL));
        assert_eq!((w.curve, w.press, w.touch_reach), (Shape::MAX_CURVE, Wheel::PRESS.0, Wheel::TOUCH_REACH.1));
    }
}
