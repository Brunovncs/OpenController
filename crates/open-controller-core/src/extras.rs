//! The buttons a controller has beyond the Xbox set (back paddles, L4/R4, capture, mic, touchpad
//! click), what each is called on that controller, how the controller is drawn, and what the user
//! can do to get more out of it. Games never see these buttons through a virtual Xbox
//! controller, so they are what the user assigns.

use crate::device::PadType;
use crate::mapping::button;
use crate::models;
use serde::{Deserialize, Serialize};

pub const RIGHT_PADDLE1: u8 = 16;
pub const LEFT_PADDLE1: u8 = 17;
pub const RIGHT_PADDLE2: u8 = 18;
pub const LEFT_PADDLE2: u8 = 19;
pub const TOUCHPAD: u8 = button::TOUCHPAD as u8;
pub const MISC1: u8 = button::MISC1 as u8;
pub const MISC2: u8 = 21;
pub const MISC3: u8 = 22;
pub const MISC4: u8 = 23;
pub const MISC5: u8 = 24;
pub const MISC6: u8 = 25;
/// Buttons OpenController makes out of the touchpad, past SDL's own: a click on its left or right
/// half, and two fingers on it.
pub const TOUCH_LEFT: u8 = 26;
pub const TOUCH_RIGHT: u8 = 27;
pub const TOUCH_TWO: u8 = 28;
/// Buttons of a handheld's built-in controller that reach Windows as keys or through the maker's
/// own HID interface rather than as gamepad buttons.
pub const HANDHELD: [u8; 12] = [29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40];
/// The Flydigi Apex 2's ABXY wheel slid up, down, left and right, past the triggers' buttons
/// (`mapping::LEFT_TRIGGER_BUTTON`), when its profile makes the directions buttons (`wheel`).
pub const WHEEL_UP: u8 = 43;
pub const WHEEL_DOWN: u8 = 44;
pub const WHEEL_LEFT: u8 = 45;
pub const WHEEL_RIGHT: u8 = 46;

/// SDL button indices with no Xbox equivalent, in the order they are listed: back buttons
/// first, then the rest.
pub const ALL: [u8; 14] = [
    LEFT_PADDLE1,
    RIGHT_PADDLE1,
    LEFT_PADDLE2,
    RIGHT_PADDLE2,
    MISC1,
    TOUCHPAD,
    TOUCH_LEFT,
    TOUCH_RIGHT,
    TOUCH_TWO,
    MISC2,
    MISC3,
    MISC4,
    MISC5,
    MISC6,
];

/// The extra buttons a controller has: those SDL reports, and the touchpad's halves and
/// two-finger touch on a controller with a touchpad.
pub fn available(features: &Features, sdl_has: impl Fn(u32) -> bool) -> Vec<u8> {
    ALL.iter().copied().filter(|&b| if b >= TOUCH_LEFT { features.touchpad } else { sdl_has(u32::from(b)) }).collect()
}

/// Controllers whose extra buttons, drawing or advice differ from the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Family {
    DualShock3,
    DualShock4,
    DualSense,
    DualSenseEdge,
    /// PlayStation and PlayStation 2 controllers on a USB adapter.
    Ps2Adapter,
    SwitchPro,
    JoyCons,
    /// Nintendo Switch Online's SNES, N64 and Mega Drive controllers.
    NintendoClassic,
    /// Switch 2 controllers, which SDL reads only through libusb.
    Switch2,
    GameCube,
    Wii,
    Xbox,
    XboxElite,
    SteamController,
    /// Steam Deck and the controllers built like it (Steam Controller 2026, HORIPAD for Steam).
    SteamDeck,
    /// 8BitDo pads without buttons of their own: SN30 Pro, Lite, Zero, M30 and the retro range.
    EightBitDo,
    /// L4 and R4 above the back and PL and PR on it: Ultimate 2 Wireless, Ultimate 3, Pro 3.
    EightBitDoFour,
    /// Pro 2, with two back paddles.
    EightBitDoPro2,
    /// The first Ultimate, with two back buttons and the star (profile) button.
    EightBitDoUltimate,
    /// Ultimate 2C, with L4 and R4.
    EightBitDoUltimate2C,
    Flydigi,
    /// Flydigi Apex 5 and 6, with two extra buttons, LM and RM, on the back beside the bumpers.
    FlydigiApex,
    /// Flydigi Apex 2, read partly from its own report (see `flydigi`): C and Z under ABXY, M5
    /// and M6 on top beside the bumpers, Return under the right stick, ))) left of Home. Its ids
    /// are the Vader's,
    /// so SDL's name for it decides.
    FlydigiApex2,
    Luna,
    Stadia,
    Shield,
    /// A handheld PC's built-in controller: ROG Ally, Legion Go, MSI Claw, AYANEO, GPD and others.
    Handheld,
    Other,
}

impl Family {
    /// A DualSense or a DualSense Edge: adaptive triggers and a mic button.
    pub fn is_dualsense(self) -> bool {
        matches!(self, Family::DualSense | Family::DualSenseEdge)
    }
}

pub fn family(vendor: u16, product: u16, ty: PadType) -> Family {
    if let Some(row) = models::lookup(vendor, product) {
        return row.2;
    }
    match ty {
        PadType::Ps3 => Family::DualShock3,
        PadType::Ps4 => Family::DualShock4,
        PadType::Ps5 => Family::DualSense,
        PadType::SwitchPro => Family::SwitchPro,
        PadType::JoyConLeft | PadType::JoyConRight | PadType::JoyConPair => Family::JoyCons,
        PadType::Xbox360 | PadType::XboxOne => Family::Xbox,
        _ if vendor == 0x2DC8 => Family::EightBitDo,
        _ => Family::Other,
    }
}

/// What the button is called, as printed on the controller or as its maker names it. `None` for
/// buttons that have no printed name; the interface then describes where the button is.
pub fn printed_name(family: Family, art: Art, b: u8) -> Option<&'static str> {
    use Family::*;
    // A Joy-Con held sideways has its shoulder buttons on the end, as extra buttons; its SL and SR
    // are its bumpers.
    if matches!(art, Art::JoyConLeft | Art::JoyConRight) {
        return match b {
            LEFT_PADDLE1 => Some("L"),
            LEFT_PADDLE2 => Some("ZL"),
            RIGHT_PADDLE1 => Some("R"),
            RIGHT_PADDLE2 => Some("ZR"),
            _ => None,
        };
    }
    Some(match (family, b) {
        (_, WHEEL_UP) => "↑",
        (_, WHEEL_DOWN) => "↓",
        (_, WHEEL_LEFT) => "←",
        (_, WHEEL_RIGHT) => "→",
        (EightBitDoFour, RIGHT_PADDLE1) => "R4",
        (EightBitDoFour, LEFT_PADDLE1) => "L4",
        (EightBitDoFour, RIGHT_PADDLE2) => "PR",
        (EightBitDoFour, LEFT_PADDLE2) => "PL",
        (EightBitDoPro2, RIGHT_PADDLE1) => "PR",
        (EightBitDoPro2, LEFT_PADDLE1) => "PL",
        (EightBitDoUltimate2C, RIGHT_PADDLE1) => "R4",
        (EightBitDoUltimate2C, LEFT_PADDLE1) => "L4",
        (EightBitDoUltimate, MISC1) => "★",
        (SteamDeck, MISC1) => "···",
        (SteamDeck, RIGHT_PADDLE1) => "R4",
        (SteamDeck, LEFT_PADDLE1) => "L4",
        (SteamDeck, RIGHT_PADDLE2) => "R5",
        (SteamDeck, LEFT_PADDLE2) => "L5",
        (DualSenseEdge, RIGHT_PADDLE2) => "Fn R",
        (DualSenseEdge, LEFT_PADDLE2) => "Fn L",
        (JoyCons, RIGHT_PADDLE1) => "SR (R)",
        (JoyCons, LEFT_PADDLE1) => "SL (L)",
        (JoyCons, RIGHT_PADDLE2) => "SL (R)",
        (JoyCons, LEFT_PADDLE2) => "SR (L)",
        (Flydigi | FlydigiApex | FlydigiApex2, RIGHT_PADDLE1) => "M1",
        (Flydigi | FlydigiApex | FlydigiApex2, LEFT_PADDLE1) => "M2",
        (Flydigi | FlydigiApex | FlydigiApex2, RIGHT_PADDLE2) => "M3",
        (Flydigi | FlydigiApex | FlydigiApex2, LEFT_PADDLE2) => "M4",
        (Flydigi | FlydigiApex2, MISC2) => "C",
        (Flydigi | FlydigiApex2, MISC3) => "Z",
        (FlydigiApex2, MISC4) => "M6",
        (FlydigiApex2, MISC5) => "M5",
        (FlydigiApex2, MISC6) => "Return",
        (FlydigiApex2, MISC1) => ")))",
        (Flydigi, MISC4) | (FlydigiApex, MISC2) => "LM",
        (Flydigi, MISC5) | (FlydigiApex, MISC3) => "RM",
        (Flydigi, MISC6) => "◯",
        (Shield, MISC2) => "Vol −",
        (Shield, MISC3) => "Vol +",
        _ => return None,
    })
}

/// Where a button without a printed name is, or what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    BackLeft,
    BackRight,
    BackLeft2,
    BackRight2,
    Touchpad,
    TrackpadLeft,
    TrackpadRight,
    StickTouchLeft,
    StickTouchRight,
    TriggerClickLeft,
    TriggerClickRight,
    TouchLeft,
    TouchRight,
    TouchTwo,
    Capture,
    Mic,
    Share,
    Assistant,
    /// The shoulder button and the trigger on the end of a Joy-Con held sideways.
    EndButton,
    EndTrigger,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    Extra(u8),
}

pub fn kind(family: Family, art: Art, b: u8) -> Kind {
    use Family::*;
    match (family, b) {
        _ if matches!(art, Art::JoyConLeft | Art::JoyConRight) && matches!(b, LEFT_PADDLE1 | RIGHT_PADDLE1) => Kind::EndButton,
        _ if matches!(art, Art::JoyConLeft | Art::JoyConRight) && matches!(b, LEFT_PADDLE2 | RIGHT_PADDLE2) => Kind::EndTrigger,
        (SteamDeck, TOUCHPAD) => Kind::TrackpadLeft,
        (SteamDeck, MISC2) => Kind::TrackpadRight,
        (SteamDeck, MISC3) => Kind::StickTouchLeft,
        (SteamDeck, MISC4) => Kind::StickTouchRight,
        (GameCube, MISC3) => Kind::TriggerClickLeft,
        (GameCube, MISC4) => Kind::TriggerClickRight,
        (Stadia, MISC2) => Kind::Assistant,
        (_, TOUCH_LEFT) => Kind::TouchLeft,
        (_, TOUCH_RIGHT) => Kind::TouchRight,
        (_, TOUCH_TWO) => Kind::TouchTwo,
        (_, WHEEL_UP) => Kind::WheelUp,
        (_, WHEEL_DOWN) => Kind::WheelDown,
        (_, WHEEL_LEFT) => Kind::WheelLeft,
        (_, WHEEL_RIGHT) => Kind::WheelRight,
        (_, LEFT_PADDLE1) => Kind::BackLeft,
        (_, RIGHT_PADDLE1) => Kind::BackRight,
        (_, LEFT_PADDLE2) => Kind::BackLeft2,
        (_, RIGHT_PADDLE2) => Kind::BackRight2,
        (_, TOUCHPAD) => Kind::Touchpad,
        (SwitchPro | JoyCons | NintendoClassic | Switch2 | Stadia, MISC1) => Kind::Capture,
        (DualSense | DualSenseEdge | Luna, MISC1) => Kind::Mic,
        (_, MISC1) => Kind::Share,
        // Numbered from MISC2 on. The buttons every gamepad has are not extras, but one asked for
        // all the same must not overflow.
        (_, other) => Kind::Extra(other.saturating_sub(20)),
    }
}

/// How the controller is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Art {
    /// Left stick above the d-pad: Xbox, Switch Pro, 8BitDo Ultimate, most pads.
    Offset,
    /// D-pad and face buttons above two sticks side by side: DualShock 3, PlayStation 2, 8BitDo
    /// Pro 2 and Pro 3, Logitech F310.
    Symmetric,
    /// Symmetric, with a touchpad between the hands: DualShock 4, DualSense.
    PlayStation,
    /// No sticks: SNES, NES and Mega Drive style pads.
    Retro,
    JoyCons,
    /// A Joy-Con on its own, which SDL reads as a small pad held sideways: the stick on the left,
    /// the four buttons on the right and SL and SR as the bumpers.
    JoyConLeft,
    JoyConRight,
    /// A screen between the hands: Steam Deck.
    Handheld,
}

pub fn art(family: Family, vendor: u16, product: u16) -> Art {
    use Family::*;
    if let Some(a) = models::layout(vendor, product) {
        return a;
    }
    match family {
        DualShock4 | DualSense | DualSenseEdge => Art::PlayStation,
        DualShock3 | Ps2Adapter | EightBitDoPro2 => Art::Symmetric,
        JoyCons if vendor == 0x057E && product == 0x2006 => Art::JoyConLeft,
        JoyCons if vendor == 0x057E && product == 0x2007 => Art::JoyConRight,
        JoyCons => Art::JoyCons,
        SteamDeck if product == 0x1205 => Art::Handheld,
        Handheld => Art::Handheld,
        NintendoClassic if product != 0x2019 => Art::Retro,
        EightBitDoFour if product == 0x6009 || product == 0x3109 => Art::Symmetric,
        EightBitDo => match product {
            // SF30 Pro, SN30 Pro and SN30 Pro+, wherever they connect.
            0x6000 | 0x6100 | 0x6001 | 0x6101 | 0x6002 | 0x6102 | 0x2100 | 0x2101 | 0x2865 | 0x9015 | 0x3810 | 0x3820 | 0x9000 => {
                Art::Symmetric
            }
            0x3230 | 0x9018 | 0x9020 | 0x0651 | 0x5006 | 0x5111 | 0x5112 | 0x2862 | 0x9012 | 0xab20 | 0xab21 | 0xab12 | 0xab11 | 0x9025 => {
                Art::Retro
            }
            _ => Art::Offset,
        },
        // Logitech F310, F510 and F710 in either mode.
        Other if vendor == 0x046D && matches!(product, 0xC21D | 0xC216 | 0xC21F | 0xC219 | 0xC21E | 0xC218) => Art::Symmetric,
        _ => Art::Offset,
    }
}

/// What the controller can do besides buttons and sticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Features {
    pub touchpad: bool,
    pub motion: bool,
    pub rumble: bool,
    pub trigger_rumble: bool,
    pub light_bar: bool,
    pub player_lights: bool,
    /// Buttons that sense how hard they are pressed (DualShock 3).
    #[serde(default)]
    pub pressure: bool,
    /// A DualShock 3 read through DsHidMini's SXS mode, whose motion OpenController reads itself:
    /// a gyro around one axis and an accelerometer (see `ds3`).
    #[serde(default)]
    pub sixaxis: bool,
    /// Triggers that push back, which the Lab's trigger effects drive: a DualSense's through SDL,
    /// a Flydigi Apex 3, 4 or 5's through its own commands (see `flydigi::trigger`).
    #[serde(default)]
    pub force_triggers: bool,
}

/// Something the user can do to get more out of this controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hint {
    /// An 8BitDo pad in its XInput mode, where its extra buttons send nothing a program can read.
    /// Turned on while holding B, it uses D-input mode.
    EightBitDoDInput,
    /// 2dc8:3106, an 8BitDo pad in XInput mode: the Ultimate 2.4G or Pro 2 with their switch on X
    /// (D is D-input), or the Ultimate Bluetooth on its receiver, which has no D-input mode.
    EightBitDoSwitchD,
    /// An 8BitDo Ultimate 2C on its receiver, where L4 and R4 are hidden; over Bluetooth they work.
    EightBitDo2CBluetooth,
    /// An 8BitDo pad made for Xbox: its extra buttons only copy other buttons, set in 8BitDo's app.
    EightBitDoForXbox,
    /// An Xbox Elite controller: Windows does not pass its paddles on, except as copies of other
    /// buttons set up in the Xbox Accessories app.
    XboxPaddlesHidden,
    /// Steam takes Valve's controllers for itself while it runs.
    SteamInput,
    /// Flydigi's app must allow other programs to read the extra buttons. Only the newer pads
    /// (vendor 37d7) ask for this; the older receiver (04b4:2412) gives them to SDL as they are.
    FlydigiThirdParty,
    /// A Flydigi pad in its 360 mode, where it reports itself as an Xbox 360 controller and sends
    /// only the Xbox buttons. Its Android mode sends the rest; Flydigi's app puts it back in 360
    /// mode whenever a setting is applied there (`changeXBoxMode` after `configApplySuccess`).
    FlydigiXInputMode,
    /// Flydigi's app is open while one of its older pads is in Android mode: applying a setting
    /// there switches the pad to its 360 mode. Given while the app runs, not by the model.
    FlydigiAppOpen,
    /// Switch 2 controllers need libusb, which this build of SDL leaves out.
    Switch2Unsupported,
    /// A PlayStation-style pad in its Xbox/PC mode (SDL's `XInputPS4Controller`): it speaks
    /// XInput there, which carries only the Xbox buttons.
    PlayStationInXboxMode,
}

/// What to tell the owner of a controller with these ids: what its row in `models` says, or what
/// its family or maker does.
pub fn hint(vendor: u16, product: u16, family: Family) -> Option<Hint> {
    if let Some(h) = models::model(vendor, product).and_then(|m| m.hint) {
        return Some(h);
    }
    match (vendor, family) {
        (_, Family::XboxElite) => Some(Hint::XboxPaddlesHidden),
        (_, Family::SteamController | Family::SteamDeck) => Some(Hint::SteamInput),
        (0x37D7, Family::Flydigi | Family::FlydigiApex) => Some(Hint::FlydigiThirdParty),
        (_, Family::Switch2) => Some(Hint::Switch2Unsupported),
        _ => None,
    }
}

/// A hint only the controller's name gives: a Flydigi pad in its 360 mode has Microsoft's ids,
/// and only the name its USB device carries ("Flydigi 2.4G x360") tells it is a Flydigi.
pub fn name_hint(name: &str, xinput: bool) -> Option<Hint> {
    (xinput && name.to_ascii_lowercase().contains("flydigi")).then_some(Hint::FlydigiXInputMode)
}

/// Mappings SDL 3.4 lacks for buttons its drivers do report: the joystick buttons each
/// controller's extra buttons arrive on, as the SDL gamepad mapping fields to add.
pub fn missing_mapping(vendor: u16, product: u16) -> Option<&'static str> {
    models::model(vendor, product).and_then(|m| m.mapping)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_are_sdls() {
        assert_eq!(button::MISC1, 15);
        assert_eq!(button::TOUCHPAD, 20);
        assert!(ALL.iter().filter(|&&b| b < TOUCH_LEFT).all(|&b| (b as u32) >= button::MISC1 && (b as u32) < button::COUNT));
        // Ours come after SDL's and fit the 64 bits of `PadState::buttons`.
        assert!(TOUCH_LEFT as u32 >= button::COUNT);
        assert!(HANDHELD.iter().all(|&b| b > TOUCH_TWO && b < 64));
        let touch = Features { touchpad: true, ..Features::default() };
        assert_eq!(available(&touch, |b| b == u32::from(TOUCHPAD)), [TOUCHPAD, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO]);
        assert_eq!(available(&Features::default(), |_| false), Vec::<u8>::new());
    }

    #[test]
    fn eightbitdo_names_follow_sdls_paddle_order() {
        // SDL: paddle1:b12 (R4), paddle2:b11 (L4), paddle3:b14 (PR), paddle4:b13 (PL).
        let f = family(0x2DC8, 0x6012, PadType::Standard);
        assert_eq!(f, Family::EightBitDoFour);
        let names: Vec<_> =
            [RIGHT_PADDLE1, LEFT_PADDLE1, RIGHT_PADDLE2, LEFT_PADDLE2].iter().map(|&b| printed_name(f, Art::Offset, b)).collect();
        assert_eq!(names, [Some("R4"), Some("L4"), Some("PR"), Some("PL")]);
        assert_eq!(family(0x2DC8, 0x202F, PadType::Standard), Family::EightBitDoFour, "Ultimate 3");
        assert_eq!(family(0x2DC8, 0x9999, PadType::Standard), Family::EightBitDo, "an 8BitDo pad the table does not know");
    }

    #[test]
    fn misc_button_depends_on_the_maker() {
        assert_eq!(kind(family(0x057E, 0x2009, PadType::SwitchPro), Art::Offset, MISC1), Kind::Capture);
        assert_eq!(kind(family(0x054C, 0x0CE6, PadType::Ps5), Art::PlayStation, MISC1), Kind::Mic);
        assert_eq!(kind(Family::Other, Art::Offset, MISC1), Kind::Share);
        assert_eq!(kind(Family::Other, Art::Offset, 23), Kind::Extra(3));
        assert_eq!(kind(Family::Other, Art::Offset, 3), Kind::Extra(0), "a normal button does not overflow");
        assert_eq!(kind(Family::SteamDeck, Art::Handheld, MISC2), Kind::TrackpadRight);
    }

    #[test]
    fn a_joycon_on_its_own_is_held_sideways() {
        let (l, r, pair) =
            (art(Family::JoyCons, 0x057E, 0x2006), art(Family::JoyCons, 0x057E, 0x2007), art(Family::JoyCons, 0x057E, 0x2008));
        assert_eq!((l, r, pair), (Art::JoyConLeft, Art::JoyConRight, Art::JoyCons));
        // SDL: L and ZL are the left one's paddle2 and paddle4, R and ZR the right one's paddle1 and paddle3.
        assert_eq!(printed_name(Family::JoyCons, l, LEFT_PADDLE1), Some("L"));
        assert_eq!(printed_name(Family::JoyCons, l, LEFT_PADDLE2), Some("ZL"));
        assert_eq!(printed_name(Family::JoyCons, r, RIGHT_PADDLE2), Some("ZR"));
        assert_eq!(kind(Family::JoyCons, r, RIGHT_PADDLE1), Kind::EndButton);
        assert_eq!(printed_name(Family::JoyCons, pair, LEFT_PADDLE1), Some("SL (L)"), "in a pair they are SL and SR");
        assert_eq!(kind(Family::JoyCons, pair, LEFT_PADDLE1), Kind::BackLeft);
    }

    #[test]
    fn licensed_pads_follow_their_console() {
        assert_eq!(family(0x1532, 0x1000, PadType::Ps4), Family::DualShock4, "Razer Raiju");
        assert_eq!(family(0x1234, 0x5678, PadType::Ps5), Family::DualSense, "unknown, by SDL's type");
    }

    #[test]
    fn drawings() {
        assert_eq!(art(Family::DualSense, 0x054C, 0x0CE6), Art::PlayStation);
        assert_eq!(art(Family::EightBitDoFour, 0x2DC8, 0x6012), Art::Offset);
        assert_eq!(art(Family::EightBitDoFour, 0x2DC8, 0x6009), Art::Symmetric, "Pro 3");
        assert_eq!(art(Family::EightBitDo, 0x2DC8, 0x5112), Art::Retro, "Lite 2");
        assert_eq!(art(Family::SteamDeck, 0x28DE, 0x1205), Art::Handheld);
    }

    #[test]
    fn hints() {
        assert_eq!(hint(0x2DC8, 0x310B, family(0x2DC8, 0x310B, PadType::XboxOne)), Some(Hint::EightBitDoDInput));
        assert_eq!(hint(0x2DC8, 0x6012, Family::EightBitDoFour), None);
        assert_eq!(hint(0x045E, 0x0B00, family(0x045E, 0x0B00, PadType::XboxOne)), Some(Hint::XboxPaddlesHidden));
        assert_eq!(hint(0x057E, 0x2069, family(0x057E, 0x2069, PadType::Standard)), Some(Hint::Switch2Unsupported));
        assert_eq!(hint(0x37D7, 0x2501, Family::FlydigiApex), Some(Hint::FlydigiThirdParty));
        assert_eq!(name_hint("Controller (Flydigi 2.4G x360)", true), Some(Hint::FlydigiXInputMode));
        assert_eq!(name_hint("Flydigi Apex 2", false), None, "its Android mode reads everything");
        assert_eq!(name_hint("Controller (XBOX 360 For Windows)", true), None);
        assert_eq!(hint(0x04B4, 0x2412, Family::Flydigi), None);
        // Pro 2 Wired for Xbox, both ids: P1 and P2 only copy other buttons.
        assert_eq!(hint(0x2DC8, 0x2000, Family::EightBitDoPro2), Some(Hint::EightBitDoForXbox));
        assert_eq!(hint(0x2DC8, 0x201E, Family::EightBitDoPro2), Some(Hint::EightBitDoForXbox));
        // PS4-style pads: only their Xbox/PC mode ids get it, not the PS4 mode ones.
        assert_eq!(hint(0x0F0D, 0x0164, Family::DualShock4), Some(Hint::PlayStationInXboxMode));
        assert_eq!(hint(0x0F0D, 0x00ED, Family::DualShock4), Some(Hint::PlayStationInXboxMode));
        assert_eq!(hint(0x146B, 0x0609, Family::DualShock4), Some(Hint::PlayStationInXboxMode));
        assert_eq!(hint(0x0F0D, 0x0162, Family::DualShock4), None);
    }
}
