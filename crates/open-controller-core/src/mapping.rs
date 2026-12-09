//! Turns the state of any gamepad, as SDL normalises it, into an Xbox 360 report.
//!
//! SDL names buttons by position (south, east, west, north), so the bottom face button is A on
//! every controller whatever is printed on it: Cross on a PlayStation pad, B on a Nintendo one.
//! Sticks and triggers are passed through without a deadzone; games apply their own, as they do
//! for a real Xbox controller.

/// SDL's gamepad button indices (`SDL_GamepadButton`), as bit positions in [`PadState::buttons`].
pub mod button {
    pub const SOUTH: u32 = 0;
    pub const EAST: u32 = 1;
    pub const WEST: u32 = 2;
    pub const NORTH: u32 = 3;
    pub const BACK: u32 = 4;
    pub const GUIDE: u32 = 5;
    pub const START: u32 = 6;
    pub const LEFT_STICK: u32 = 7;
    pub const RIGHT_STICK: u32 = 8;
    pub const LEFT_SHOULDER: u32 = 9;
    pub const RIGHT_SHOULDER: u32 = 10;
    pub const DPAD_UP: u32 = 11;
    pub const DPAD_DOWN: u32 = 12;
    pub const DPAD_LEFT: u32 = 13;
    pub const DPAD_RIGHT: u32 = 14;
    pub const MISC1: u32 = 15;
    pub const TOUCHPAD: u32 = 20;
    pub const COUNT: u32 = 26;
}

/// SDL's gamepad axis indices (`SDL_GamepadAxis`), as positions in [`PadState::axes`].
pub mod axis {
    pub const LEFT_X: usize = 0;
    pub const LEFT_Y: usize = 1;
    pub const RIGHT_X: usize = 2;
    pub const RIGHT_Y: usize = 3;
    pub const LEFT_TRIGGER: usize = 4;
    pub const RIGHT_TRIGGER: usize = 5;
    pub const COUNT: usize = 6;
}

/// XUSB button bits (`XINPUT_GAMEPAD_*`).
pub mod xusb {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_THUMB: u16 = 0x0040;
    pub const RIGHT_THUMB: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// A finger on a touchpad, in normalised 0..=65535 coordinates. Released fingers are zeroed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Touch {
    pub down: bool,
    pub x: u16,
    pub y: u16,
}

impl Touch {
    pub fn from_position(down: bool, x: f32, y: f32) -> Self {
        if !down || !x.is_finite() || !y.is_finite() {
            return Self::default();
        }
        Self { down, x: (x.clamp(0., 1.) * 65535.).round() as u16, y: (y.clamp(0., 1.) * 65535.).round() as u16 }
    }
}

/// One gamepad's input as SDL reports it: a bit per button, sticks in -32768..=32767 with Y
/// growing downwards, triggers in 0..=32767.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PadState {
    /// A bit per button: SDL's gamepad buttons (0 to 25), then the ones OpenController adds
    /// (`extras::TOUCH_LEFT` and up).
    pub buttons: u64,
    pub axes: [i16; axis::COUNT],
    #[serde(default)]
    pub touches: [Touch; 2],
    /// How hard each pressure-sensitive button is pressed, 0 to 255, in [`PRESSURE`]'s order; all
    /// 0 on a controller without them.
    #[serde(default)]
    pub pressure: [u8; PRESSURE.len()],
    /// How far a Flydigi Apex 2's ABXY wheel is slid, x then y as a stick's (`wheel`); 0 on
    /// every other controller.
    #[serde(default)]
    pub wheel: [i16; 2],
}

/// Bits OpenController sets in [`PadState::buttons`] for the triggers, past the handheld's
/// buttons, so a trigger can be assigned as a button is.
pub const LEFT_TRIGGER_BUTTON: u8 = 41;
pub const RIGHT_TRIGGER_BUTTON: u8 = 42;
pub const TRIGGER_BUTTONS: [(u8, usize); 2] = [(LEFT_TRIGGER_BUTTON, axis::LEFT_TRIGGER), (RIGHT_TRIGGER_BUTTON, axis::RIGHT_TRIGGER)];

impl PadState {
    pub fn pressed(&self, b: u32) -> bool {
        self.buttons & (1 << b) != 0
    }

    /// Sets each trigger's bit once it is pulled past half way, as an Xbox trigger counts as
    /// pressed, and clears it only below three eighths, so a trigger held near the middle does
    /// not press and let go over and over. `before` is the last state's buttons.
    pub fn trigger_buttons(&mut self, before: u64) {
        for (b, a) in TRIGGER_BUTTONS {
            let v = self.axes[a];
            let on = v > i16::MAX / 2 || before & 1 << b != 0 && v > i16::MAX / 8 * 3;
            self.buttons = self.buttons & !(1 << b) | u64::from(on) << b;
        }
    }
}

/// What a joystick SDL has no gamepad layout for sends, by its own numbering: nothing of it has a
/// gamepad's name yet. Shown while the window looks, so a report can say what each part is.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RawInput {
    /// A bit per button, the first 64.
    pub buttons: u64,
    pub axes: Vec<i16>,
    /// Each hat's directions, as SDL gives them: up 1, right 2, down 4, left 8.
    pub hats: Vec<u8>,
    /// The controller's own HID reports, when it has a HID device to read them from.
    #[serde(default)]
    pub hid: Option<HidBytes>,
}

/// What a controller's own HID reports did while a report was open on it, by kind of report.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HidBytes {
    pub reports: Vec<HidReport>,
    /// The HID device read, when SDL could not say which: see [`HidDevice`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<HidDevice>,
}

/// The HID device behind a controller SDL reads through Apple's GameController framework on
/// macOS, which gives SDL no path and Apple's stand-in ids: its real ids, and the descriptor that
/// says which bytes are which buttons and axes, the facts that framework's guess is made from.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HidDevice {
    pub vendor: u16,
    pub product: u16,
    pub name: String,
    pub descriptor: Vec<u8>,
}

/// The interface of the controller a report came on, when more than SDL's own is read: its
/// number and HID usage page (0xFFA0 is Flydigi's own report, 0x0001 a plain gamepad).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HidSource {
    pub interface: i32,
    pub usage_page: u16,
}

/// One kind of report, told by its first byte (the report id, for most controllers) and length.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HidReport {
    #[serde(default)]
    pub source: Option<HidSource>,
    pub id: u8,
    /// The first one received, at rest unless something was held.
    pub first: Vec<u8>,
    pub received: u32,
    /// Per byte: the bits that ever differed from `first`, and the lowest and highest value.
    pub flipped: Vec<u8>,
    pub low: Vec<u8>,
    pub high: Vec<u8>,
}

/// The most kinds of report kept: controllers send one or two per interface, besides their
/// replies, and a receiver has a few interfaces.
pub const HID_KINDS: usize = 8;

impl HidBytes {
    /// Takes in one report. Whether a byte moved somewhere new: counting alone is no news.
    pub fn feed(&mut self, data: &[u8]) -> bool {
        self.feed_from(None, data)
    }

    /// [`Self::feed`], for a report that came on a given interface.
    pub fn feed_from(&mut self, source: Option<HidSource>, data: &[u8]) -> bool {
        let Some(&id) = data.first() else { return false };
        let Some(r) = (match self.reports.iter().position(|r| r.source == source && r.id == id && r.first.len() == data.len()) {
            Some(i) => self.reports.get_mut(i),
            None if self.reports.len() < HID_KINDS => {
                self.reports.push(HidReport {
                    source,
                    id,
                    first: data.to_vec(),
                    received: 0,
                    flipped: vec![0; data.len()],
                    low: data.to_vec(),
                    high: data.to_vec(),
                });
                self.reports.last_mut()
            }
            None => None,
        }) else {
            return false;
        };
        r.received = r.received.saturating_add(1);
        let mut changed = r.received == 1;
        for (i, &b) in data.iter().enumerate() {
            let flipped = r.flipped[i] | (b ^ r.first[i]);
            changed |= flipped != r.flipped[i] || b < r.low[i] || b > r.high[i];
            r.flipped[i] = flipped;
            r.low[i] = r.low[i].min(b);
            r.high[i] = r.high[i].max(b);
        }
        changed
    }
}

/// The most axes and hats a [`RawInput`] keeps.
pub const RAW_AXES: usize = 16;
pub const RAW_HATS: usize = 4;

/// The buttons a DualShock 3 senses the pressure of, in the order SDL reports them as joystick
/// axes 6 to 15.
pub const PRESSURE: [u32; 10] = [
    button::SOUTH,
    button::EAST,
    button::WEST,
    button::NORTH,
    button::LEFT_SHOULDER,
    button::RIGHT_SHOULDER,
    button::DPAD_UP,
    button::DPAD_DOWN,
    button::DPAD_LEFT,
    button::DPAD_RIGHT,
];

/// Where a button's pressure is kept in [`PadState::pressure`], if it has one.
pub fn pressure_index(b: u32) -> Option<usize> {
    PRESSURE.iter().position(|&p| p == b)
}

/// `XUSB_REPORT`, the payload ViGEmBus takes for a virtual Xbox 360 controller. Y grows upwards.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XusbReport {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

const BUTTONS: [(u32, u16); 15] = [
    (button::SOUTH, xusb::A),
    (button::EAST, xusb::B),
    (button::WEST, xusb::X),
    (button::NORTH, xusb::Y),
    (button::BACK, xusb::BACK),
    (button::GUIDE, xusb::GUIDE),
    (button::START, xusb::START),
    (button::LEFT_STICK, xusb::LEFT_THUMB),
    (button::RIGHT_STICK, xusb::RIGHT_THUMB),
    (button::LEFT_SHOULDER, xusb::LEFT_SHOULDER),
    (button::RIGHT_SHOULDER, xusb::RIGHT_SHOULDER),
    (button::DPAD_UP, xusb::DPAD_UP),
    (button::DPAD_DOWN, xusb::DPAD_DOWN),
    (button::DPAD_LEFT, xusb::DPAD_LEFT),
    (button::DPAD_RIGHT, xusb::DPAD_RIGHT),
];

/// SDL's Y axis grows downwards and XInput's upwards. Negating maps -32768 to 32768, one past
/// the range, so the top end is clamped: full deflection stays full and centre stays centre.
fn flip(v: i16) -> i16 {
    (-(v as i32)).min(i16::MAX as i32) as i16
}

/// 0..=32767 to 0..=255, rounded, so a fully pressed trigger is exactly 255.
pub fn trigger(v: i16) -> u8 {
    let v = v.max(0) as u32;
    ((v * 255 + 16383) / 32767) as u8
}

pub fn to_xusb(s: &PadState) -> XusbReport {
    let mut buttons = 0u16;
    for (from, to) in BUTTONS {
        if s.pressed(from) {
            buttons |= to;
        }
    }
    XusbReport {
        buttons,
        left_trigger: trigger(s.axes[axis::LEFT_TRIGGER]),
        right_trigger: trigger(s.axes[axis::RIGHT_TRIGGER]),
        thumb_lx: s.axes[axis::LEFT_X],
        thumb_ly: flip(s.axes[axis::LEFT_Y]),
        thumb_rx: s.axes[axis::RIGHT_X],
        thumb_ry: flip(s.axes[axis::RIGHT_Y]),
    }
}

/// Axis movement below this is noise, as far as choosing between two connections goes.
const NOISE: i32 = 2048;

/// A change a person made: a button, or an axis moved further than stick noise.
pub fn significant(before: &PadState, after: &PadState) -> bool {
    before.buttons != after.buttons
        || before.touches != after.touches
        || before.axes.iter().zip(after.axes).any(|(&a, b)| (a as i32 - b as i32).abs() > NOISE)
}

/// XInput motor speed (0..=255) to SDL's rumble intensity (0..=65535).
pub fn motor(v: u8) -> u16 {
    u16::from(v) * 257
}

#[cfg(test)]
mod tests {
    use super::{HID_KINDS, HidBytes};

    #[test]
    fn hid_bytes_keep_what_moved_and_where() {
        let mut h = HidBytes::default();
        // A Flydigi V1 report at rest, then with bits 0x10 and 0x20 of byte 10 and byte 23 up.
        let mut rest = [0u8; 32];
        (rest[0], rest[1], rest[17]) = (0x04, 0xFE, 0x7F);
        assert!(h.feed(&rest), "the first is news");
        assert!(!h.feed(&rest), "the same again is not");
        let mut held = rest;
        (held[10], held[23]) = (0x30, 0xFF);
        assert!(h.feed(&held));
        assert!(!h.feed(&rest), "nothing new once back at rest");
        let r = &h.reports[0];
        assert_eq!((r.id, r.received, r.first.len()), (0x04, 4, 32));
        let moved: Vec<(usize, u8, u8, u8)> =
            (0..32).filter(|&i| r.flipped[i] != 0).map(|i| (i, r.flipped[i], r.low[i], r.high[i])).collect();
        assert_eq!(moved, vec![(10, 0x30, 0, 0x30), (23, 0xFF, 0, 0xFF)]);
        // The same report on another interface is another kind.
        let vendor = Some(super::HidSource { interface: 2, usage_page: 0xFFA0 });
        assert!(h.feed_from(vendor, &rest));
        assert_eq!((h.reports.len(), h.reports[1].source, h.reports[1].received), (2, vendor, 1));
        assert_eq!(h.reports[0].received, 4, "the first kind kept its count");
        // Another kind of report is kept apart, and only so many kinds are.
        for id in 1..=20u8 {
            h.feed(&[id, 1, 2]);
        }
        assert_eq!(h.reports.len(), HID_KINDS);
        assert!(!h.feed(&[]));
    }

    use super::*;

    #[test]
    fn touch_contacts_are_bounded_and_release_clears_stale_coordinates() {
        assert_eq!(Touch::from_position(true, 0., 1.), Touch { down: true, x: 0, y: 65535 });
        assert_eq!(Touch::from_position(true, -1., 2.), Touch { down: true, x: 0, y: 65535 });
        assert_eq!(Touch::from_position(false, 0.8, 0.5), Touch::default());
        assert_eq!(Touch::from_position(true, f32::NAN, 0.), Touch::default());
        let old = r#"{"buttons":0,"axes":[0,0,0,0,0,0]}"#;
        assert_eq!(serde_json::from_str::<PadState>(old).unwrap().touches, [Touch::default(); 2]);
    }

    fn state(buttons: &[u32], axes: [i16; 6]) -> PadState {
        PadState { buttons: buttons.iter().fold(0, |b, &i| b | 1 << i), axes, ..PadState::default() }
    }

    #[test]
    fn neutral_is_neutral() {
        assert_eq!(to_xusb(&PadState::default()), XusbReport::default());
    }

    #[test]
    fn face_buttons_follow_position() {
        let r = to_xusb(&state(&[button::SOUTH, button::NORTH], [0; 6]));
        assert_eq!(r.buttons, xusb::A | xusb::Y);
        let r = to_xusb(&state(&[button::EAST, button::WEST], [0; 6]));
        assert_eq!(r.buttons, xusb::B | xusb::X);
    }

    #[test]
    fn every_mapped_button_has_its_own_bit() {
        let all: Vec<u32> = BUTTONS.iter().map(|b| b.0).collect();
        let r = to_xusb(&state(&all, [0; 6]));
        assert_eq!(r.buttons.count_ones(), 15);
        assert_eq!(r.buttons & 0x0800, 0, "bit 11 is unused in XUSB");
    }

    #[test]
    fn unmapped_buttons_are_ignored() {
        let r = to_xusb(&state(&[button::TOUCHPAD, button::MISC1, 16, 17, 25], [0; 6]));
        assert_eq!(r.buttons, 0);
    }

    #[test]
    fn y_axes_are_flipped_without_losing_the_ends() {
        let r = to_xusb(&state(&[], [0, i16::MIN, 0, i16::MAX, 0, 0]));
        assert_eq!(r.thumb_ly, i16::MAX, "stick fully up");
        assert_eq!(r.thumb_ry, -i16::MAX, "stick fully down");
        let r = to_xusb(&state(&[], [0, 1000, 0, -1000, 0, 0]));
        assert_eq!((r.thumb_ly, r.thumb_ry), (-1000, 1000));
    }

    #[test]
    fn x_axes_pass_through() {
        let r = to_xusb(&state(&[], [i16::MIN, 0, i16::MAX, 0, 0, 0]));
        assert_eq!((r.thumb_lx, r.thumb_rx), (i16::MIN, i16::MAX));
    }

    #[test]
    fn triggers_scale_to_a_byte() {
        let t = |v| to_xusb(&state(&[], [0, 0, 0, 0, v, v])).left_trigger;
        assert_eq!(t(0), 0);
        assert_eq!(t(i16::MAX), 255);
        assert_eq!(t(16384), 128);
        assert_eq!(t(-5), 0, "SDL never sends this, but it must not wrap");
        let r = to_xusb(&state(&[], [0, 0, 0, 0, 0, i16::MAX]));
        assert_eq!((r.left_trigger, r.right_trigger), (0, 255));
    }

    #[test]
    fn report_has_the_xusb_layout() {
        assert_eq!(std::mem::size_of::<XusbReport>(), 12);
    }

    #[test]
    fn a_state_from_before_pressure_reads() {
        let s: PadState = serde_json::from_str(r#"{"buttons":3,"axes":[1,2,3,4,5,6]}"#).unwrap();
        assert_eq!((s.buttons, s.pressure), (3, [0; 10]));
    }

    #[test]
    fn pressure_follows_sdls_axis_order() {
        assert_eq!(pressure_index(button::SOUTH), Some(0));
        assert_eq!(pressure_index(button::RIGHT_SHOULDER), Some(5));
        assert_eq!(pressure_index(button::DPAD_RIGHT), Some(9));
        assert_eq!(pressure_index(button::START), None);
    }

    #[test]
    fn noise_is_not_a_change() {
        let rest = state(&[], [100, -80, 0, 0, 0, 0]);
        assert!(!significant(&rest, &state(&[], [140, -20, 30, 5, 900, 0])));
        assert!(significant(&rest, &state(&[], [9000, -80, 0, 0, 0, 0])));
        assert!(significant(&rest, &state(&[button::START], [100, -80, 0, 0, 0, 0])));
    }

    #[test]
    fn motors_span_the_full_range() {
        assert_eq!(motor(0), 0);
        assert_eq!(motor(255), u16::MAX);
    }
}
