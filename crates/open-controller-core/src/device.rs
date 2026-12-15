//! What a connected controller is: its maker, how it is connected and what identifies it across
//! reconnections. Pure functions over what SDL reports, so they can be tested without hardware.

use serde::{Deserialize, Serialize};

/// How a controller reaches the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Link {
    Usb,
    Bluetooth,
    /// A vendor receiver, such as Sony's DualShock 4 USB wireless adaptor.
    Dongle,
    /// Wireless, but the system does not say whether through Bluetooth or a receiver. XInput
    /// reports Xbox controllers this way.
    Wireless,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Brand {
    PlayStation,
    Xbox,
    Nintendo,
    EightBitDo,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Unknown,
    /// Running on battery, with the charge in percent when the controller reports it.
    Battery(Option<u8>),
    Charging(Option<u8>),
    Charged,
    /// Powered by the cable, without a battery.
    Wired,
}

/// SDL's `SDL_JoystickConnectionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdlConnection {
    Unknown,
    Wired,
    Wireless,
}

/// What a device is made for, as SDL tells it from its ids (`SDL_JoystickType`). Arcade sticks,
/// dance pads, guitars and the rest are played like gamepads and go as one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Form {
    #[default]
    Gamepad,
    FlightStick,
    Throttle,
    Wheel,
}

impl Form {
    /// Whether the games made for it read it as it is, so OpenController leaves it to them until
    /// its owner makes it an Xbox controller: an Xbox controller has no twist, no throttle lever
    /// and no force feedback to give those games, and hiding the device would take it from them.
    pub fn left_as_is(self) -> bool {
        self != Form::Gamepad
    }
}

/// Bluetooth HID devices carry the service class in their device path: HID over classic
/// Bluetooth (0x1124) or over Bluetooth LE (HOGP, 0x1812).
fn is_bluetooth_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("00001124-0000-1000-8000-00805f9b34fb") || is_bluetooth_le_path(path)
}

/// A Windows device path of HID over Bluetooth LE (HOGP). Linux paths never name it.
pub fn is_bluetooth_le_path(path: &str) -> bool {
    path.to_ascii_lowercase().contains("00001812-0000-1000-8000-00805f9b34fb")
}

pub fn link(vendor: u16, product: u16, path: &str, sdl: SdlConnection) -> Link {
    if crate::models::is_receiver(vendor, product) {
        return Link::Dongle;
    }
    if is_bluetooth_path(path) {
        return Link::Bluetooth;
    }
    match sdl {
        SdlConnection::Wired => Link::Usb,
        SdlConnection::Wireless => Link::Wireless,
        SdlConnection::Unknown => Link::Unknown,
    }
}

/// SDL's `SDL_GamepadType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadType {
    Standard,
    Xbox360,
    XboxOne,
    Ps3,
    Ps4,
    Ps5,
    SwitchPro,
    JoyConLeft,
    JoyConRight,
    JoyConPair,
    GameCube,
    Unknown,
}

pub fn brand(vendor: u16, ty: PadType) -> Brand {
    match vendor {
        0x2DC8 => return Brand::EightBitDo,
        0x054C => return Brand::PlayStation,
        0x045E => return Brand::Xbox,
        0x057E => return Brand::Nintendo,
        _ => {}
    }
    match ty {
        PadType::Ps3 | PadType::Ps4 | PadType::Ps5 => Brand::PlayStation,
        PadType::Xbox360 | PadType::XboxOne => Brand::Xbox,
        PadType::SwitchPro | PadType::JoyConLeft | PadType::JoyConRight | PadType::JoyConPair | PadType::GameCube => Brand::Nintendo,
        _ => Brand::Other,
    }
}

/// What identifies one physical controller, whichever way it is connected right now.
///
/// PlayStation, Switch and most Bluetooth-capable pads report their Bluetooth address as the
/// serial over every transport, so a DualSense keeps its identity when it goes from Bluetooth to
/// the cable. Without a serial the device path is the best there is: stable while the pad stays
/// on the same port or pairing, different otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Identity {
    Serial(String),
    Path(String),
    /// Two Joy-Cons SDL joined into one controller, by their own device paths, left then right.
    /// SDL gives the pair neither a serial nor a path of its own.
    Pair(String, String),
}

pub fn identity(vendor: u16, product: u16, serial: Option<&str>, path: &str) -> Identity {
    if let Some(s) = serial.map(normalise_serial).filter(|s| is_meaningful(s)) {
        return Identity::Serial(s);
    }
    Identity::Path(format!("{vendor:04x}:{product:04x}:{}", path.to_ascii_lowercase()))
}

/// The device path SDL gives every pair of Joy-Cons it joins: the same for all of them, and not
/// in the device tree.
pub const JOINED_JOYCONS_PATH: &str = "nintendo_joycons_combined";

/// A Joy-Con's path as a pair of them names it.
pub fn half(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// Which Joy-Cons a pair SDL just joined is made of, out of `joycons` (`(right, path)`, in SDL's
/// order): as SDL does, the first left one and the first right one whose [`half`] is not `taken`,
/// already a controller of their own or part of another pair.
pub fn pair_halves(joycons: &[(bool, String)], taken: &[String]) -> Option<(String, String)> {
    let free = |right: bool| joycons.iter().find(|(r, p)| *r == right && !taken.contains(&half(p))).map(|(_, p)| p.clone());
    Some((free(false)?, free(true)?))
}

/// Lower-case hex digits and letters only, so `AA:BB:CC:DD:EE:FF`, `aa-bb-cc-dd-ee-ff` and
/// `aabbccddeeff` are one controller.
fn normalise_serial(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// Clones and receivers often report an empty or all-zero serial, shared by every unit.
fn is_meaningful(s: &str) -> bool {
    s.len() >= 6 && s.chars().any(|c| c != '0' && c != 'f')
}

/// A serial that is a Bluetooth address, as a `BLUETOOTH_ADDRESS` value (`AA:BB:..` is
/// `0xAABB..`).
pub fn bluetooth_address(id: &Identity) -> Option<u64> {
    match id {
        Identity::Serial(s) if s.len() == 12 => u64::from_str_radix(s, 16).ok(),
        _ => None,
    }
}

/// XInput devices are already visible to every game, so they are shown but not doubled.
/// SDL reads them through its XInput backend, whose device paths are `XInput#<slot>`, or
/// through Raw Input, whose paths carry the `IG_` interface marker.
pub fn is_xinput_path(path: &str) -> bool {
    path.starts_with("XInput#") || path.to_ascii_uppercase().contains("&IG_")
}

/// A gamepad read through its event node on Linux, as the kernel's driver gives it.
pub fn is_event_path(path: &str) -> bool {
    path.starts_with("/dev/input/")
}

/// The XInput slot in an `XInput#<slot>` path.
pub fn xinput_slot(path: &str) -> Option<u8> {
    path.strip_prefix("XInput#")?.parse().ok()
}

/// What SDL says about the battery, corrected for XInput. XInput has no charging state: SDL
/// turns its "wired" battery type into charging at full, and third-party receivers (8BitDo,
/// most clones) report that type for the receiver itself, whatever the pad's battery holds.
pub fn power(sdl: Power, xinput: bool) -> Power {
    match sdl {
        Power::Charging(_) if xinput => Power::Wired,
        p => p,
    }
}

/// A joystick SDL has no layout for that is a second view of a controller it does read.
/// DirectInput lists XInput pads again as "Controller (<name>)"; SDL drops the leading word and
/// normally skips them, but not when the pad connects before Windows has told it that the
/// device is an XInput one. Matching the name, or the USB ids when there are any, finds them.
pub fn is_twin(name: &str, vendor: u16, product: u16, known: &[(&str, u16, u16)]) -> bool {
    let bare = |n: &str| {
        let n = n.trim();
        let n = n.strip_prefix("Controller").map(str::trim_start).unwrap_or(n);
        n.trim_start_matches('(').trim_end_matches(')').trim().to_lowercase()
    };
    let name = bare(name);
    known.iter().any(|&(n, v, p)| (vendor != 0 && (vendor, product) == (v, p)) || (!name.is_empty() && bare(n) == name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BT_DS4: &str =
        r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc#9&1b0a8b5c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const USB_DS4: &str = r"\\?\HID#VID_054C&PID_09CC&MI_03#7&2b5c3c1a&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    /// An 8BitDo Ultimate 2 over Bluetooth LE, as Windows names it.
    const LE_8BITDO: &str = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&022dc8_PID&6012_REV&0001_e417d8bc366c#a&34f69baa&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";

    #[test]
    fn links() {
        assert_eq!(link(0x054C, 0x09CC, BT_DS4, SdlConnection::Wireless), Link::Bluetooth);
        assert_eq!(link(0x2DC8, 0x6012, LE_8BITDO, SdlConnection::Wireless), Link::Bluetooth);
        assert!(is_bluetooth_le_path(LE_8BITDO) && !is_bluetooth_le_path(BT_DS4) && !is_bluetooth_le_path(USB_DS4));
        assert_eq!(link(0x054C, 0x09CC, USB_DS4, SdlConnection::Wired), Link::Usb);
        assert_eq!(link(0x054C, 0x0BA0, USB_DS4, SdlConnection::Wireless), Link::Dongle);
        assert_eq!(link(0x045E, 0x0B13, "XInput#0", SdlConnection::Wireless), Link::Wireless);
        assert_eq!(link(0x045E, 0x0B12, "XInput#1", SdlConnection::Wired), Link::Usb);
    }

    #[test]
    fn one_identity_across_transports() {
        let bt = identity(0x054C, 0x0CE6, Some("A0:5A:5C:12:34:56"), "bt-path");
        let usb = identity(0x054C, 0x0CE6, Some("a05a5c123456"), "usb-path");
        assert_eq!(bt, usb);
        assert_eq!(bluetooth_address(&bt), Some(0xA05A_5C12_3456));
    }

    #[test]
    fn placeholder_serials_fall_back_to_the_path() {
        for s in [None, Some(""), Some("000000000000"), Some("ff:ff:ff:ff:ff:ff"), Some("12")] {
            assert!(matches!(identity(1, 2, s, "P"), Identity::Path(_)), "{s:?}");
        }
        assert_eq!(identity(1, 2, None, "P"), Identity::Path("0001:0002:p".into()));
    }

    #[test]
    fn a_pair_is_the_two_joycons_left_over() {
        let l1 = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002057e_PID&2006#A";
        let r1 = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002057e_PID&2007#B";
        let l2 = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002057e_PID&2006#C";
        let joycons = [(false, l1.to_string()), (true, r1.to_string()), (false, l2.to_string())];
        assert_eq!(pair_halves(&joycons, &[]), Some((l1.into(), r1.into())), "two left ones: SDL takes the first");
        assert_eq!(pair_halves(&joycons, &[half(l1)]), Some((l2.into(), r1.into())), "the other left one is a controller of its own");
        assert_eq!(pair_halves(&joycons[..2], &[half(r1)]), None, "the right one is taken");
    }

    #[test]
    fn brands() {
        assert_eq!(brand(0x054C, PadType::Ps5), Brand::PlayStation);
        assert_eq!(brand(0x2DC8, PadType::XboxOne), Brand::EightBitDo);
        assert_eq!(brand(0x0F0D, PadType::SwitchPro), Brand::Nintendo);
        assert_eq!(brand(0x24C6, PadType::XboxOne), Brand::Xbox);
        assert_eq!(brand(0x0079, PadType::Standard), Brand::Other);
    }

    #[test]
    fn xinput_paths() {
        assert!(is_xinput_path("XInput#2"));
        assert!(is_xinput_path(r"\\?\HID#VID_045E&PID_028E&IG_00#3&1"));
        assert!(!is_xinput_path(USB_DS4));
        assert!(is_event_path("/dev/input/event26") && !is_event_path("/dev/hidraw24") && !is_event_path("XInput#2"));
        assert_eq!(xinput_slot("XInput#3"), Some(3));
        assert_eq!(xinput_slot(USB_DS4), None);
    }

    #[test]
    fn xinput_never_charges() {
        assert_eq!(power(Power::Charging(Some(100)), true), Power::Wired);
        assert_eq!(power(Power::Charging(Some(40)), false), Power::Charging(Some(40)));
        assert_eq!(power(Power::Battery(Some(60)), true), Power::Battery(Some(60)));
    }

    #[test]
    fn directinput_twins_of_a_read_controller() {
        let known = [("8BitDo Ultimate 2 Wireless Controller for PC", 0x2DC8, 0x310B)];
        assert!(is_twin("(8BitDo Ultimate 2 Wireless Controller for PC)", 0, 0, &known));
        assert!(is_twin("Controller (8BitDo Ultimate 2 Wireless Controller for PC)", 0, 0, &known));
        assert!(is_twin("Something else", 0x2DC8, 0x310B, &known));
        assert!(!is_twin("Thrustmaster T.16000M", 0x044F, 0xB10A, &known));
        assert!(!is_twin("", 0, 0, &known));
        assert!(!is_twin("(8BitDo Ultimate 2 Wireless Controller for PC)", 0, 0, &[]));
    }
}
