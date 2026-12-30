//! Controllers known by their USB ids, one row each in [`MODELS`]: what they are called, which
//! family they belong to (which decides what their extra buttons are named, how they are drawn and
//! what to tell the user about them), and whatever else is known of that one controller. Taken
//! from SDL 3.4's own lists (`controller_list.h`, `usb_ids.h`, the HIDAPI drivers and its built-in
//! Windows mappings) plus the 8BitDo range. Which extra buttons a controller really has is asked of
//! SDL when it connects; this table only names them.

use crate::extras::{Art, Family, Hint};

/// (vendor, product, family, name).
pub type Row = (u16, u16, Family, &'static str);

/// A controller sold under its own name that reports another's ids, so only its owner can tell
/// it apart: (vendor, product, key, brand, name, drawing). The key is what its settings keep.
pub type Alias = (u16, u16, &'static str, &'static str, &'static str, &'static str);

/// Everything known about the controller behind one pair of USB ids. Each row of [`MODELS`] is
/// written as `m(ids, family, name)` followed by the methods below for what else applies, so a
/// misspelt family, shape or hint does not compile.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// The ids, the family and the name, as [`lookup`] gives them.
    pub row: Row,
    /// What the window calls it when the name it gives itself is clumsy: SDL names a DualShock 4
    /// "PS4 Controller", and 8BitDo's pads name themselves "8Bitdo ... Controller".
    pub shown: Option<&'static str>,
    /// Its drawing, by its key in `assets/pads.json`, when one was traced from that model's
    /// pictures; the rest are drawn by family.
    pub drawing: Option<&'static str>,
    /// Its shape when its family does not tell it: a generic pad built like a PlayStation one, or
    /// one with no sticks at all.
    pub layout: Option<Art>,
    /// What its owner can do to get more out of it, when its ids alone say so. Hints that follow
    /// from the family are in `extras::hint`.
    pub hint: Option<Hint>,
    /// SDL gamepad mapping fields SDL 3.4 lacks for buttons its driver does report: the joystick
    /// buttons its extra buttons arrive on.
    pub mapping: Option<&'static str>,
    /// A receiver that presents the controller behind it as a USB device of its own.
    pub receiver: bool,
    /// A receiver whose one pad Windows lists as two gamepads, two interfaces of one USB device:
    /// the Flydigi 2.4G receiver came twice, in two slots, in an Apex 2 owner's report. Receivers
    /// that really carry two pads (PlayStation 2 adapters, the Joy-Con grip) must not be marked.
    pub listed_twice: bool,
    /// Controllers sold under their own name that copy these ids and answer the same protocol,
    /// so nothing SDL reads tells them apart: (key, brand, name, drawing), see [`Alias`].
    pub aliases: &'static [(&'static str, &'static str, &'static str, &'static str)],
    /// Controllers OpenController tells apart by what they say, not by these ids, which they
    /// share: (family, name, drawing). For the website's list, so they can be found under their
    /// own name.
    pub told_apart: &'static [(Family, &'static str, &'static str)],
    /// The name it gives when it comes with no ids at all (0000:0000), as the Ultimate 2C did over
    /// Bluetooth on a Linux system: that name then stands for these ids.
    pub without_ids: Option<&'static str>,
}

/// A row of the table: the ids, the family and the name.
const fn m(vendor: u16, product: u16, family: Family, name: &'static str) -> Model {
    Model {
        row: (vendor, product, family, name),
        shown: None,
        drawing: None,
        layout: None,
        hint: None,
        mapping: None,
        receiver: false,
        listed_twice: false,
        aliases: &[],
        told_apart: &[],
        without_ids: None,
    }
}

impl Model {
    pub const fn vendor(&self) -> u16 {
        self.row.0
    }

    pub const fn product(&self) -> u16 {
        self.row.1
    }

    pub const fn family(&self) -> Family {
        self.row.2
    }

    pub const fn name(&self) -> &'static str {
        self.row.3
    }

    const fn shown(mut self, name: &'static str) -> Model {
        self.shown = Some(name);
        self
    }

    const fn drawing(mut self, key: &'static str) -> Model {
        self.drawing = Some(key);
        self
    }

    const fn layout(mut self, art: Art) -> Model {
        self.layout = Some(art);
        self
    }

    const fn hint(mut self, hint: Hint) -> Model {
        self.hint = Some(hint);
        self
    }

    const fn mapping(mut self, fields: &'static str) -> Model {
        self.mapping = Some(fields);
        self
    }

    const fn receiver(mut self) -> Model {
        self.receiver = true;
        self
    }

    const fn listed_twice(mut self) -> Model {
        self.listed_twice = true;
        self
    }

    const fn aliases(mut self, aliases: &'static [(&'static str, &'static str, &'static str, &'static str)]) -> Model {
        self.aliases = aliases;
        self
    }

    const fn told_apart(mut self, models: &'static [(Family, &'static str, &'static str)]) -> Model {
        self.told_apart = models;
        self
    }

    const fn without_ids(mut self, name: &'static str) -> Model {
        self.without_ids = Some(name);
        self
    }
}

/// The row of a controller with these ids.
pub fn model(vendor: u16, product: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.row.0 == vendor && m.row.1 == product)
}

/// The ids of a controller that came with none (0000:0000), from the name it gave.
pub fn ids_by_name(name: &str) -> Option<(u16, u16)> {
    MODELS.iter().find(|m| m.without_ids == Some(name)).map(|m| (m.vendor(), m.product()))
}

pub fn lookup(vendor: u16, product: u16) -> Option<&'static Row> {
    model(vendor, product).map(|m| &m.row)
}

/// The drawing a controller has of its own, by its key in `assets/pads.json`, when one was traced
/// from that model's pictures; the rest are drawn by family.
pub fn drawing(vendor: u16, product: u16) -> Option<&'static str> {
    model(vendor, product).and_then(|m| m.drawing)
}

/// The shape of a controller whose family does not tell it: a generic pad built like a
/// PlayStation one, or one with no sticks at all.
pub fn layout(vendor: u16, product: u16) -> Option<Art> {
    model(vendor, product).and_then(|m| m.layout)
}

/// What a controller with these ids may also be, for its owner to choose.
pub fn aliases(vendor: u16, product: u16) -> impl Iterator<Item = &'static Alias> {
    ALIASES.iter().filter(move |a| a.0 == vendor && a.1 == product)
}

/// The model chosen for a controller, if it is one of the aliases of its ids.
pub fn alias(vendor: u16, product: u16, key: Option<&str>) -> Option<&'static Alias> {
    key.and_then(|k| aliases(vendor, product).find(|a| a.2 == k))
}

/// Every model told apart under another's ids: (vendor, product, family, name, drawing).
pub fn told_apart() -> impl Iterator<Item = (u16, u16, Family, &'static str, &'static str)> {
    MODELS.iter().flat_map(|m| m.told_apart.iter().map(|&(family, name, drawing)| (m.vendor(), m.product(), family, name, drawing)))
}

/// Whether these are the ids of a receiver that presents the controller behind it as a USB
/// device of its own.
pub fn is_receiver(vendor: u16, product: u16) -> bool {
    model(vendor, product).is_some_and(|m| m.receiver)
}

/// The name to show for a controller SDL or its USB device calls `name`.
pub fn display_name(vendor: u16, product: u16, name: &str) -> String {
    match model(vendor, product).and_then(|m| m.shown) {
        Some(shown) => shown.to_string(),
        None => name.replacen("8Bitdo", "8BitDo", 1),
    }
}

/// Names SDL gives when it knows nothing better, which the table's name replaces.
pub fn is_generic_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("xinput ")
        || n.contains("generic")
        || n.contains("usb joystick")
        || n.contains("usb gamepad")
        || n.contains("twin usb")
        || n == "controller"
        || n == "wireless controller"
        || n == "gamepad"
}

/// Makers whose every HID device is a controller, so the Linux device rule covers them by vendor
/// alone rather than id by id.
pub const WHOLE_VENDORS: [u16; 4] = [0x054C, 0x057E, 0x28DE, 0x2DC8];

pub static MODELS: &[Model] = TABLE;

/// Every row's aliases with its ids, in the table's order, for `aliases`.
pub static ALIASES: &[Alias] = &ALL_ALIASES;

const ALL_ALIASES: [Alias; ALIAS_COUNT] = {
    let mut out = [(0, 0, "", "", "", ""); ALIAS_COUNT];
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        let mut j = 0;
        while j < TABLE[i].aliases.len() {
            let (key, brand, name, drawing) = TABLE[i].aliases[j];
            out[n] = (TABLE[i].row.0, TABLE[i].row.1, key, brand, name, drawing);
            (n, j) = (n + 1, j + 1);
        }
        i += 1;
    }
    out
};

const ALIAS_COUNT: usize = {
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        n += TABLE[i].aliases.len();
        i += 1;
    }
    n
};

/// (vendor, product, drawing) of every row with a drawing of its own.
pub static DRAWINGS: &[(u16, u16, &str)] = &ALL_DRAWINGS;

const ALL_DRAWINGS: [(u16, u16, &str); DRAWN] = {
    let mut out = [(0, 0, ""); DRAWN];
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if let Some(key) = TABLE[i].drawing {
            out[n] = (TABLE[i].row.0, TABLE[i].row.1, key);
            n += 1;
        }
        i += 1;
    }
    out
};

const DRAWN: usize = {
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if TABLE[i].drawing.is_some() {
            n += 1;
        }
        i += 1;
    }
    n
};

/// The ids of every receiver marked `listed_twice`.
pub const LISTED_TWICE: [(u16, u16); TWICE] = {
    let mut out = [(0, 0); TWICE];
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if TABLE[i].listed_twice {
            out[n] = (TABLE[i].row.0, TABLE[i].row.1);
            n += 1;
        }
        i += 1;
    }
    out
};

const TWICE: usize = {
    let (mut i, mut n) = (0, 0);
    while i < TABLE.len() {
        if TABLE[i].listed_twice {
            n += 1;
        }
        i += 1;
    }
    n
};

const TABLE: &[Model] = &[
    m(0x0079, 0x181a, Family::DualShock3, "Venom Arcade Stick").drawing("arcadeStick"),
    m(0x044f, 0xb315, Family::DualShock3, "Firestorm Dual Analog 3"),
    m(0x044f, 0xd007, Family::DualShock3, "Thrustmaster wireless 3-1"),
    m(0x046d, 0xcad1, Family::DualShock3, "Logitech Chillstream"),
    m(0x054c, 0x0268, Family::DualShock3, "Sony PS3 Controller").shown("DualShock 3"),
    m(0x056e, 0x2013, Family::DualShock3, "JC-U4113SBK"),
    m(0x05b8, 0x1006, Family::DualShock3, "JC-U3412SBK"),
    m(0x06a3, 0xf622, Family::DualShock3, "Cyborg V3"),
    m(0x0738, 0x3180, Family::DualShock3, "Mad Catz Alpha PS3 mode"),
    m(0x0738, 0x3250, Family::DualShock3, "madcats fightpad pro ps3"),
    m(0x0738, 0x3481, Family::DualShock3, "Mad Catz FightStick TE 2+ PS3").drawing("arcadeStick"),
    m(0x0738, 0x8180, Family::DualShock3, "Mad Catz Alpha PS4 mode (no touchpad on device)"),
    m(0x0738, 0x8838, Family::DualShock3, "Madcatz Fightstick Pro").drawing("arcadeStick"),
    m(0x0810, 0x0001, Family::Ps2Adapter, "Twin USB Joystick (generic PC pads, PS1/PS2 adapters)"),
    m(0x0810, 0x0003, Family::Ps2Adapter, "PS2 to USB adapter"),
    m(0x0815, 0x0005, Family::Ps2Adapter, "Twin USB Joystick (PS1/PS2 adapter)"),
    m(0x0925, 0x0005, Family::DualShock3, "Sony PS3 Controller"),
    m(0x0925, 0x8866, Family::Ps2Adapter, "MP-8866 Super Dual Box"),
    m(0x0925, 0x8888, Family::Ps2Adapter, "WiseGroup PS2 adapter"),
    m(0x0e6f, 0x0109, Family::DualShock3, "PDP Versus Fighting Pad"),
    m(0x0e6f, 0x011e, Family::DualShock3, "Rock Candy PS4"),
    m(0x0e6f, 0x0128, Family::DualShock3, "Rock Candy PS3"),
    m(0x0e6f, 0x0214, Family::DualShock3, "afterglow ps3"),
    m(0x0e6f, 0x1314, Family::DualShock3, "PDP Afterglow Wireless PS3 controller"),
    m(0x0e8f, 0x0003, Family::Ps2Adapter, "GreenAsia USB Joystick (PS3-style pads, PS2 adapters)"),
    m(0x0e8f, 0x0008, Family::DualShock3, "Green Asia"),
    m(0x0e8f, 0x3075, Family::Ps2Adapter, "GreenAsia PS1 adapter"),
    m(0x0f0d, 0x0009, Family::DualShock3, "HORI BDA GP1"),
    m(0x0f0d, 0x004d, Family::DualShock3, "Horipad 3"),
    m(0x0f0d, 0x005f, Family::DualShock3, "HORI Fighting Commander 4 PS3"),
    m(0x0f0d, 0x006a, Family::DualShock3, "Real Arcade Pro 4").drawing("arcadeStick"),
    m(0x0f0d, 0x006e, Family::DualShock3, "HORI horipad4 ps3"),
    m(0x0f0d, 0x0085, Family::DualShock3, "HORI Fighting Commander PS3"),
    m(0x0f0d, 0x0086, Family::DualShock3, "HORI Fighting Commander PC"),
    m(0x0f0d, 0x0088, Family::DualShock3, "HORI Fighting Stick mini 4").drawing("arcadeStick"),
    m(0x0f30, 0x1100, Family::DualShock3, "Qanba Q1 fight stick").drawing("arcadeStick"),
    m(0x11ff, 0x3331, Family::DualShock3, "SRXJ-PH2400"),
    m(0x12ba, 0x0100, Family::DualShock3, "PS3 Guitar Hero Guitar"),
    m(0x12ba, 0x0120, Family::DualShock3, "PS3 Guitar Hero Drums"),
    m(0x12ba, 0x0140, Family::DualShock3, "PS3 DJ Hero Turntable"),
    m(0x12ba, 0x0200, Family::DualShock3, "PS3 Rock Band Guitar"),
    m(0x12ba, 0x0210, Family::DualShock3, "PS3 Rock Band Drums"),
    m(0x12ba, 0x0218, Family::DualShock3, "PS3 Midi Pro Adapter"),
    m(0x12ba, 0x074b, Family::DualShock3, "PS3 / Wii U Guitar Hero Live Guitar"),
    m(0x12ba, 0x2330, Family::DualShock3, "PS3 Rock Band Keyboard"),
    m(0x12ba, 0x2338, Family::DualShock3, "PS3 Midi Pro Adapter"),
    m(0x12ba, 0x2430, Family::DualShock3, "PS3 Mustang Guitar"),
    m(0x12ba, 0x2438, Family::DualShock3, "PS3 Midi Pro Adapter"),
    m(0x12ba, 0x2530, Family::DualShock3, "PS3 Squire Guitar"),
    m(0x12ba, 0x2538, Family::DualShock3, "PS3 Midi Pro Adapter"),
    m(0x1345, 0x1000, Family::Ps2Adapter, "PS2 ACME GA-D5"),
    m(0x1345, 0x6005, Family::Ps2Adapter, "ps2 maybe break out later"),
    m(0x1a34, 0x0836, Family::DualShock3, "Afterglow PS3"),
    m(0x1bad, 0x0004, Family::DualShock3, "Wii RB1 Guitar"),
    m(0x1bad, 0x0005, Family::DualShock3, "Wii RB1 Drums"),
    m(0x1bad, 0x3010, Family::DualShock3, "Wii RB2 Guitar"),
    m(0x1bad, 0x3110, Family::DualShock3, "Wii RB2 Drums"),
    m(0x1bad, 0x3138, Family::DualShock3, "Wii RB3 Midi Pro Adapter"),
    m(0x1bad, 0x3330, Family::DualShock3, "Wii RB3 Keyboard"),
    m(0x1bad, 0x3338, Family::DualShock3, "Wii RB3 Midi Pro Adapter"),
    m(0x1bad, 0x3430, Family::DualShock3, "Wii RB3 Mustang Guitar"),
    m(0x1bad, 0x3438, Family::DualShock3, "Wii RB3 Midi Pro Adapter"),
    m(0x1bad, 0x3530, Family::DualShock3, "Wii RB3 Squire Guitar"),
    m(0x1bad, 0x3538, Family::DualShock3, "Wii RB3 Midi Pro Adapter"),
    m(0x20bc, 0x5500, Family::DualShock3, "ShanWan PS3"),
    m(0x20d6, 0x576d, Family::DualShock3, "Power A PS3"),
    m(0x20d6, 0xca6d, Family::DualShock3, "BDA Pro Ex"),
    m(0x2563, 0x0523, Family::DualShock3, "Redragon Saturn G807 or ShanWan PS3 style pad").drawing("redragonSaturn"),
    m(0x2563, 0x0555, Family::Ps2Adapter, "Twin USB Joystick (ShanWan PC pad)"),
    m(0x2563, 0x0575, Family::DualShock3, "ShanWan USB WirelessGamepad (Redragon Harrow G808, Retro-bit)").drawing("redragonHarrow"),
    m(0x25f0, 0x83c3, Family::DualShock3, "gioteck vx2"),
    m(0x25f0, 0xc121, Family::DualShock3, "Unnamed"),
    m(0x2c22, 0x2003, Family::DualShock3, "Qanba Drone").drawing("arcadeStick"),
    m(0x2c22, 0x2302, Family::DualShock3, "Qanba Obsidian").drawing("arcadeStick"),
    m(0x2c22, 0x2502, Family::DualShock3, "Qanba Dragon").drawing("arcadeStick"),
    m(0x8380, 0x0003, Family::DualShock3, "BTP 2163"),
    m(0x8888, 0x0308, Family::DualShock3, "Sony PS3 Controller"),
    m(0x0079, 0x181b, Family::DualShock4, "Venom Arcade Stick").drawing("arcadeStick"),
    m(0x044f, 0xd00e, Family::DualShock4, "Thrustmaster Eswap Pro"),
    m(0x054c, 0x05c4, Family::DualShock4, "Sony PS4 Controller").shown("DualShock 4"),
    m(0x054c, 0x05c5, Family::DualShock4, "STRIKEPAD PS4 Grip Add-on"),
    m(0x054c, 0x09cc, Family::DualShock4, "Sony PS4 Slim Controller").shown("DualShock 4"),
    m(0x054c, 0x0ba0, Family::DualShock4, "Sony PS4 Controller (Wireless dongle)").shown("DualShock 4").receiver(),
    m(0x0738, 0x8250, Family::DualShock4, "Mad Catz FightPad Pro PS4"),
    m(0x0738, 0x8384, Family::DualShock4, "Mad Catz FightStick TE S+ PS4").drawing("arcadeStick"),
    m(0x0738, 0x8480, Family::DualShock4, "Mad Catz FightStick TE 2 PS4").drawing("arcadeStick"),
    m(0x0738, 0x8481, Family::DualShock4, "Mad Catz FightStick TE 2+ PS4").drawing("arcadeStick"),
    m(0x0c12, 0x0e10, Family::DualShock4, "Armor Armor 3 Pad PS4"),
    m(0x0c12, 0x0e13, Family::DualShock4, "ZEROPLUS P4 Wired Gamepad"),
    m(0x0c12, 0x0e15, Family::DualShock4, "Game:Pad 4"),
    m(0x0c12, 0x0e20, Family::DualShock4, "Brook Mars Controller"),
    m(0x0c12, 0x0ef6, Family::DualShock4, "Hitbox Arcade Stick"),
    m(0x0c12, 0x1cf6, Family::DualShock4, "EMIO PS4 Elite Controller"),
    m(0x0c12, 0x1e10, Family::DualShock4, "P4 Wired Gamepad generic knock off"),
    m(0x0c12, 0x2e18, Family::DualShock4, "ZEROPLUS P4 Wired Gamepad"),
    m(0x0e6f, 0x0203, Family::DualShock4, "Victrix Pro FS (PS4 peripheral but no trackpad/lightbar)").drawing("arcadeStick"),
    m(0x0e6f, 0x0207, Family::DualShock4, "Victrix Pro FS V2 w/ Touchpad for PS4").drawing("arcadeStick"),
    m(0x0e6f, 0x020a, Family::DualShock4, "Victrix Pro FS PS4/PS5 (PS4 mode)").drawing("arcadeStick"),
    m(0x0f0d, 0x0055, Family::DualShock4, "HORIPAD 4 FPS"),
    m(0x0f0d, 0x005e, Family::DualShock4, "HORI Fighting Commander 4 PS4"),
    m(0x0f0d, 0x0066, Family::DualShock4, "HORIPAD 4 FPS Plus"),
    m(0x0f0d, 0x0084, Family::DualShock4, "HORI Fighting Commander PS4"),
    m(0x0f0d, 0x0087, Family::DualShock4, "HORI Fighting Stick mini 4").drawing("arcadeStick"),
    m(0x0f0d, 0x008a, Family::DualShock4, "HORI Real Arcade Pro 4").drawing("arcadeStick"),
    m(0x0f0d, 0x009c, Family::DualShock4, "HORI TAC PRO mousething"),
    m(0x0f0d, 0x00a0, Family::DualShock4, "HORI TAC4 mousething"),
    m(0x0f0d, 0x00ed, Family::DualShock4, "Hori Fighting Stick mini 4 kai").drawing("arcadeStick").hint(Hint::PlayStationInXboxMode),
    m(0x0f0d, 0x00ee, Family::DualShock4, "Hori mini wired"),
    m(0x0f0d, 0x011c, Family::DualShock4, "Hori Fighting Stick α").drawing("arcadeStick"),
    m(0x0f0d, 0x0123, Family::DualShock4, "HORI Wireless Controller Light (Japan only)"),
    m(0x0f0d, 0x0162, Family::DualShock4, "HORI Fighting Commander OCTA"),
    m(0x0f0d, 0x0164, Family::DualShock4, "HORI Fighting Commander OCTA (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x11c0, 0x4001, Family::DualShock4, "PS4 Fun Controller"),
    m(0x146b, 0x0603, Family::DualShock4, "Nacon PS4 Compact Controller (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x146b, 0x0604, Family::DualShock4, "NACON Daija Arcade Stick (Xbox/PC mode)")
        .drawing("arcadeStick")
        .hint(Hint::PlayStationInXboxMode),
    m(0x146b, 0x0605, Family::DualShock4, "NACON Revolution Unlimited Pro (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x146b, 0x0606, Family::DualShock4, "NACON Revolution Unlimited Pro (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x146b, 0x0609, Family::DualShock4, "NACON Asymmetric Wireless Controller (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x146b, 0x0d01, Family::DualShock4, "Nacon Revolution Pro Controller"),
    m(0x146b, 0x0d02, Family::DualShock4, "Nacon Revolution Pro Controller v2"),
    m(0x146b, 0x0d06, Family::DualShock4, "NACON Asymmetric Controller Wireless Dongle"),
    m(0x146b, 0x0d08, Family::DualShock4, "NACON Revolution Unlimited Wireless Dongle"),
    m(0x146b, 0x0d09, Family::DualShock4, "NACON Daija Fight Stick").drawing("arcadeStick"),
    m(0x146b, 0x0d10, Family::DualShock4, "NACON Revolution Infinite or Unlimited"),
    m(0x146b, 0x0d13, Family::DualShock4, "NACON Revolution Pro Controller 3"),
    m(0x146b, 0x1103, Family::DualShock4, "NACON Asymmetric Controller"),
    m(0x1532, 0x1000, Family::DualShock4, "Razer Raiju PS4 Controller"),
    m(0x1532, 0x1004, Family::DualShock4, "Razer Raiju 2 Ultimate USB"),
    m(0x1532, 0x1007, Family::DualShock4, "Razer Raiju 2 Tournament edition USB"),
    m(0x1532, 0x1008, Family::DualShock4, "Razer Panthera Evo Fightstick").drawing("arcadeStick"),
    m(0x1532, 0x1009, Family::DualShock4, "Razer Raiju 2 Ultimate BT"),
    m(0x1532, 0x100a, Family::DualShock4, "Razer Raiju 2 Tournament edition BT"),
    m(0x1532, 0x1100, Family::DualShock4, "Razer RAION Fightpad"),
    m(0x20d6, 0x792a, Family::DualShock4, "PowerA Fusion Fight Pad"),
    m(0x2c22, 0x2000, Family::DualShock4, "Qanba Drone").drawing("arcadeStick"),
    m(0x2c22, 0x2300, Family::DualShock4, "Qanba Obsidian").drawing("arcadeStick"),
    m(0x2c22, 0x2303, Family::DualShock4, "Qanba Obsidian Arcade Joystick (Xbox/PC mode)")
        .drawing("arcadeStick")
        .hint(Hint::PlayStationInXboxMode),
    m(0x2c22, 0x2500, Family::DualShock4, "Qanba Dragon").drawing("arcadeStick"),
    m(0x2c22, 0x2503, Family::DualShock4, "Qanba Dragon Arcade Joystick (Xbox/PC mode)")
        .drawing("arcadeStick")
        .hint(Hint::PlayStationInXboxMode),
    m(0x3285, 0x0d16, Family::DualShock4, "NACON Revolution 5 Pro (PS4 mode with dongle)").drawing("naconRev5Pro"),
    m(0x3285, 0x0d17, Family::DualShock4, "NACON Revolution 5 Pro (PS4 mode wired)").drawing("naconRev5Pro"),
    m(0x7545, 0x0104, Family::DualShock4, "Armor 3 or Level Up Cobra"),
    m(0x9886, 0x0024, Family::DualShock4, "Astro C40 TR (Xbox/PC mode)").hint(Hint::PlayStationInXboxMode),
    m(0x9886, 0x0025, Family::DualShock4, "Astro C40"),
    m(0x054c, 0x0ce6, Family::DualSense, "Sony DualSense Controller"),
    m(0x054c, 0x0e5f, Family::DualSense, "Access Controller for PS5"),
    m(0x0e6f, 0x0209, Family::DualSense, "Victrix Pro FS PS4/PS5 (PS5 mode)").drawing("arcadeStick"),
    m(0x0f0d, 0x0163, Family::DualSense, "HORI Fighting Commander OCTA"),
    m(0x0f0d, 0x0184, Family::DualSense, "Hori Fighting Stick α").drawing("arcadeStick"),
    m(0x1532, 0x100b, Family::DualSense, "Razer Wolverine V2 Pro (Wired)"),
    m(0x1532, 0x100c, Family::DualSense, "Razer Wolverine V2 Pro (Wireless)"),
    m(0x1532, 0x1012, Family::DualSense, "Razer Kitsune"),
    m(0x1532, 0x1024, Family::DualSense, "Razer Raiju V3 Pro (PS5 mode wired)"),
    m(0x1532, 0x1026, Family::DualSense, "Razer Raiju V3 Pro (PS5 mode with dongle)"),
    m(0x3285, 0x0d18, Family::DualSense, "NACON Revolution 5 Pro (PS5 mode with dongle)").drawing("naconRev5Pro"),
    m(0x3285, 0x0d19, Family::DualSense, "NACON Revolution 5 Pro (PS5 mode wired)").drawing("naconRev5Pro"),
    m(0x358a, 0x0104, Family::DualSense, "Backbone One PlayStation Edition for iOS"),
    m(0x358a, 0x0304, Family::DualSense, "Backbone One PlayStation Edition Gen 2"),
    m(0x057e, 0x2006, Family::JoyCons, "Nintendo Switch Joy-Con (Left)"),
    m(0x057e, 0x2067, Family::Switch2, "Nintendo Switch 2 Joy-Con (Left)"),
    m(0x057e, 0x2007, Family::JoyCons, "Nintendo Switch Joy-Con (Right)"),
    m(0x057e, 0x2066, Family::Switch2, "Nintendo Switch 2 Joy-Con (Right)"),
    m(0x057e, 0x2008, Family::JoyCons, "Nintendo Switch Joy-Con (Left+Right Combined)"),
    m(0x057e, 0x2068, Family::Switch2, "Nintendo Switch 2 Joy-Con (Left+Right Combined)"),
    m(0x057e, 0x2009, Family::SwitchPro, "Nintendo Switch Pro Controller").aliases(&[
        ("onikuma-c1", "Onikuma", "Onikuma C1", "onikumaC1"),
        ("leadjoy-xeno-pro", "LeadJoy", "LeadJoy Xeno Pro", "leadjoyXenoPro"),
    ]),
    m(0x057e, 0x2069, Family::Switch2, "Nintendo Switch 2 Pro Controller").drawing("switch2Pro"),
    m(0x0f0d, 0x00c1, Family::SwitchPro, "HORIPAD for Nintendo Switch").drawing("horipadSwitch"),
    m(0x0f0d, 0x0092, Family::SwitchPro, "HORI Pokken Tournament DX Pro Pad"),
    m(0x0f0d, 0x00f6, Family::SwitchPro, "HORI Wireless Switch Pad"),
    m(0x0f0d, 0x00dc, Family::SwitchPro, "HORIPAD for Nintendo Switch, XInput mode").drawing("horipadSwitch"),
    m(0x0e6f, 0x0180, Family::SwitchPro, "PDP Faceoff Wired Pro Controller for Nintendo Switch"),
    m(0x0e6f, 0x0181, Family::SwitchPro, "PDP Faceoff Deluxe Wired Pro Controller for Nintendo Switch"),
    m(0x0e6f, 0x0184, Family::SwitchPro, "PDP Faceoff Wired Deluxe+ Audio Controller"),
    m(0x0e6f, 0x0185, Family::SwitchPro, "PDP Wired Fight Pad Pro for Nintendo Switch"),
    m(0x0e6f, 0x0186, Family::SwitchPro, "PDP Afterglow Wireless Switch Controller"),
    m(0x0e6f, 0x0187, Family::SwitchPro, "PDP Rockcandy Wired Controller"),
    m(0x0e6f, 0x0188, Family::SwitchPro, "PDP Afterglow Wired Deluxe+ Audio Controller"),
    m(0x0e6f, 0x018b, Family::SwitchPro, "PDP Afterglow Wave Wireless Controller for Switch"),
    m(0x0e6f, 0x018c, Family::SwitchPro, "PDP REALMz Wireless Controller for Switch"),
    m(0x0f0d, 0x00aa, Family::SwitchPro, "HORI Real Arcade Pro V Hayabusa in Switch Mode").drawing("arcadeStick"),
    m(0x20d6, 0xa711, Family::SwitchPro, "PowerA Wired Controller Plus/PowerA Wired Controller Nintendo GameCube Style")
        .drawing("powerASwitch"),
    m(0x20d6, 0xa712, Family::SwitchPro, "PowerA Nintendo Switch Fusion Fight Pad"),
    m(0x20d6, 0xa713, Family::SwitchPro, "PowerA Super Mario Controller").drawing("powerASwitch"),
    m(0x20d6, 0xa714, Family::SwitchPro, "PowerA Nintendo Switch Spectra Controller").drawing("powerASwitch"),
    m(0x20d6, 0xa715, Family::SwitchPro, "Power A Fusion Wireless Arcade Stick (USB Mode)").drawing("arcadeStick"),
    m(0x20d6, 0xa716, Family::SwitchPro, "PowerA Nintendo Switch Fusion Pro Controller"),
    m(0x20d6, 0xa718, Family::SwitchPro, "PowerA Nintendo Switch Nano Wired Controller"),
    m(0x33dd, 0x0001, Family::SwitchPro, "ZUIKI MasCon for Nintendo Switch Black"),
    m(0x33dd, 0x0002, Family::SwitchPro, "ZUIKI MasCon for Nintendo Switch ??"),
    m(0x33dd, 0x0003, Family::SwitchPro, "ZUIKI MasCon for Nintendo Switch Red"),
    m(0x0f0d, 0x00f0, Family::SwitchPro, "HORI Taiko Controller For Switch"),
    m(0x054c, 0x0df2, Family::DualSenseEdge, "Sony DualSense Edge Controller"),
    m(0x045e, 0x02e3, Family::XboxElite, "Microsoft Xbox One Elite Controller"),
    m(0x045e, 0x0b00, Family::XboxElite, "Microsoft Xbox One Elite Series 2 Controller").drawing("xboxElite2"),
    m(0x045e, 0x0b05, Family::XboxElite, "Microsoft Xbox One Elite Series 2 Controller (Bluetooth)").drawing("xboxElite2"),
    m(0x045e, 0x0b22, Family::XboxElite, "Microsoft Xbox One Elite Series 2 Controller (BLE)").drawing("xboxElite2"),
    m(0x28de, 0x1101, Family::SteamController, "Valve Legacy Steam Controller (CHELL)").drawing("steamController"),
    m(0x28de, 0x1102, Family::SteamController, "Valve wired Steam Controller (D0G)").drawing("steamController"),
    m(0x28de, 0x1105, Family::SteamController, "Valve Bluetooth Steam Controller (D0G)").drawing("steamController"),
    m(0x28de, 0x1106, Family::SteamController, "Valve Bluetooth Steam Controller (D0G)").drawing("steamController"),
    m(0x28de, 0x1142, Family::SteamController, "Valve wireless Steam Controller").drawing("steamController"),
    m(0x28de, 0x1201, Family::SteamController, "Valve wired Steam Controller (HEADCRAB)").drawing("steamController"),
    m(0x28de, 0x1202, Family::SteamController, "Valve Bluetooth Steam Controller (HEADCRAB)").drawing("steamController"),
    m(0x28de, 0x1205, Family::SteamDeck, "Valve Steam Deck Builtin Controller").drawing("steamDeck"),
    m(0x28de, 0x1302, Family::SteamDeck, "Valve Steam Triton Controller").drawing("steamController2"),
    m(0x28de, 0x1303, Family::SteamDeck, "Valve Steam Triton Controller (BLE)").drawing("steamController2"),
    m(0x28de, 0x1304, Family::SteamDeck, "Valve Steam Proteus Dongle (Proprietary)").drawing("steamController2"),
    m(0x28de, 0x1305, Family::SteamDeck, "Valve Steam Nereid Dongle (Proprietary)").drawing("steamController2"),
    m(0x0f0d, 0x01ab, Family::SteamDeck, "HORI Wireless HORIPAD for Steam").drawing("horipadSteam"),
    m(0x0f0d, 0x0196, Family::SteamDeck, "HORI Wireless HORIPAD for Steam ( BT )").drawing("horipadSteam"),
    m(0x045e, 0x028e, Family::Xbox, "Xbox 360 Wired").drawing("xbox360"),
    m(0x045e, 0x0719, Family::Xbox, "Xbox 360 Wireless Receiver").drawing("xbox360").receiver(),
    m(0x045e, 0x02d1, Family::Xbox, "Xbox One (2013)").drawing("xboxOne"),
    m(0x045e, 0x02dd, Family::Xbox, "Xbox One (2015 fw)").drawing("xboxOne"),
    m(0x045e, 0x02ea, Family::Xbox, "Xbox One S (USB)").drawing("xboxOne"),
    m(0x045e, 0x02e0, Family::Xbox, "Xbox One S (BT rev1)").drawing("xboxOne"),
    m(0x045e, 0x02fd, Family::Xbox, "Xbox One S (BT rev2)").drawing("xboxOne"),
    m(0x045e, 0x0b20, Family::Xbox, "Xbox One S (BLE)").drawing("xboxOne"),
    m(0x045e, 0x0b12, Family::Xbox, "Xbox Series X|S (USB)"),
    m(0x045e, 0x0b13, Family::Xbox, "Xbox Series X|S (BLE)"),
    m(0x045e, 0x0b0a, Family::Xbox, "Xbox Adaptive (USB)"),
    m(0x045e, 0x0b0c, Family::Xbox, "Xbox Adaptive (BT)"),
    m(0x045e, 0x0b21, Family::Xbox, "Xbox Adaptive (BLE)"),
    m(0x046d, 0xc21d, Family::Other, "Logitech F310").drawing("logitechF310"),
    m(0x046d, 0xc216, Family::Other, "Logitech F310").drawing("logitechF310"),
    m(0x046d, 0xc21f, Family::Other, "Logitech F710").drawing("logitechF310"),
    m(0x046d, 0xc219, Family::Other, "Logitech F710").drawing("logitechF310"),
    m(0x046d, 0xc21e, Family::Other, "Logitech F510").drawing("logitechF310"),
    m(0x046d, 0xc218, Family::Other, "Logitech F510").drawing("logitechF310"),
    m(0x10f5, 0x7009, Family::Xbox, "Turtle Beach Recon"),
    m(0x10f5, 0x7013, Family::Xbox, "Turtle Beach REACT-R"),
    m(0x10f5, 0x7073, Family::Xbox, "Turtle Beach Stealth Ultra (wired)").drawing("turtleBeachStealthUltra"),
    m(0x1532, 0x0a14, Family::Xbox, "Razer Wolverine Ultimate"),
    m(0x1532, 0x0a15, Family::Xbox, "Razer Wolverine TE"),
    m(0x1532, 0x1010, Family::Xbox, "Razer Wolverine V2 Pro (Xbox, wired)"),
    m(0x1532, 0x1011, Family::Xbox, "Razer Wolverine V2 Pro (Xbox, wireless)"),
    m(0x1532, 0x0a29, Family::Xbox, "Razer Wolverine V2").drawing("razerWolverineV2"),
    m(0x1532, 0x0a2e, Family::Xbox, "Razer Wolverine V2 Chroma").drawing("razerWolverineV2"),
    m(0x1532, 0x0a3f, Family::Xbox, "Razer Wolverine V3 Pro").drawing("razerWolverineV3"),
    m(0x20d6, 0x4001, Family::Xbox, "PowerA Fusion Pro 2"),
    m(0x24c6, 0x551a, Family::Xbox, "PowerA FUSION Pro"),
    m(0x0e6f, 0x02d6, Family::Xbox, "Victrix Gambit"),
    m(0x3537, 0x103e, Family::Xbox, "GameSir Super Nova (dongle, XInput mode)").drawing("gamesirSuperNova"),
    m(0x2dc8, 0x6000, Family::EightBitDo, "8BitDo SF30 Pro"),
    m(0x2dc8, 0x6100, Family::EightBitDo, "8BitDo SF30 Pro"),
    m(0x2dc8, 0x6001, Family::EightBitDo, "8BitDo SN30 Pro").drawing("bitdoSn30Pro"),
    m(0x2dc8, 0x6101, Family::EightBitDo, "8BitDo SN30 Pro").drawing("bitdoSn30Pro"),
    m(0x2dc8, 0x6002, Family::EightBitDo, "8BitDo SN30 Pro+"),
    m(0x2dc8, 0x6102, Family::EightBitDo, "8BitDo SN30 Pro+"),
    m(0x2dc8, 0x6003, Family::EightBitDoPro2, "8BitDo Pro 2"),
    m(0x2dc8, 0x6006, Family::EightBitDoPro2, "8BitDo Pro 2"),
    m(0x2dc8, 0x6009, Family::EightBitDoFour, "8BitDo Pro 3").drawing("bitdoPro3"),
    m(0x2dc8, 0x310b, Family::EightBitDoFour, "8BitDo Pro 3 / Ultimate 2 Wireless").hint(Hint::EightBitDoDInput),
    m(0x2dc8, 0x3109, Family::EightBitDoFour, "8BitDo Pro 3 or Ultimate, XInput mode").hint(Hint::EightBitDoDInput),
    m(0x2dc8, 0x6012, Family::EightBitDoFour, "8BitDo Ultimate 2 Wireless").shown("8BitDo Ultimate 2 Wireless"),
    // L4, R4, PL, PR and Share are joystick buttons 11 to 15, which SDL's mapping leaves out.
    m(0x2dc8, 0x202f, Family::EightBitDoFour, "8BitDo Ultimate 3").mapping("paddle1:b12,paddle2:b11,paddle3:b14,paddle4:b13,misc1:b15"),
    // On its receiver it is 2dc8:3106 like the Ultimate 2.4G, which prints Xbox's letters; it prints Nintendo's.
    m(0x2dc8, 0x3106, Family::EightBitDoPro2, "8BitDo Ultimate 2.4G / Pro 2 wired").hint(Hint::EightBitDoSwitchD).aliases(&[(
        "8bitdo-ultimate-bluetooth",
        "8BitDo",
        "8BitDo Ultimate Bluetooth",
        "ultimateBluetooth",
    )]),
    m(0x2dc8, 0x3011, Family::EightBitDoUltimate, "8BitDo Ultimate Wired"),
    m(0x2dc8, 0x3013, Family::EightBitDoUltimate, "8BitDo Ultimate 2.4G"),
    m(0x2dc8, 0x3012, Family::EightBitDoUltimate, "8BitDo Ultimate Bluetooth"),
    m(0x2dc8, 0x3015, Family::EightBitDo, "8BitDo Ultimate C 2.4G"),
    m(0x2dc8, 0x3016, Family::EightBitDo, "8BitDo Ultimate C"),
    m(0x2dc8, 0x3017, Family::EightBitDo, "8BitDo Ultimate C"),
    m(0x2dc8, 0x310a, Family::EightBitDoUltimate2C, "8BitDo Ultimate 2C Wireless").hint(Hint::EightBitDo2CBluetooth),
    m(0x2dc8, 0x301b, Family::EightBitDoUltimate2C, "8BitDo Ultimate 2C Wireless (BT)").without_ids("8BitDo Ultimate 2C Wireless"),
    m(0x2dc8, 0x301c, Family::EightBitDoUltimate2C, "8BitDo Ultimate 2C variant"),
    m(0x2dc8, 0x301d, Family::EightBitDoUltimate2C, "8BitDo Ultimate 2C variant"),
    m(0x2dc8, 0x2002, Family::EightBitDo, "8BitDo Ultimate Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x200f, Family::EightBitDo, "8BitDo Ultimate 3-mode for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2000, Family::EightBitDoPro2, "8BitDo Pro 2 Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x201e, Family::EightBitDoPro2, "8BitDo Pro 2 Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2100, Family::EightBitDo, "8BitDo SN30 Pro for Xbox"),
    m(0x2dc8, 0x2101, Family::EightBitDo, "8BitDo SN30 Pro for Xbox"),
    m(0x2dc8, 0x3019, Family::EightBitDo, "8BitDo 64 (BT)").drawing("n64"),
    m(0x2dc8, 0x2869, Family::EightBitDo, "8BitDo 64"),
    m(0x2dc8, 0x286a, Family::EightBitDo, "8BitDo GameCube-style"),
    m(0x2dc8, 0x3230, Family::EightBitDo, "8BitDo Zero 2"),
    m(0x2dc8, 0x9018, Family::EightBitDo, "8BitDo Zero 2"),
    m(0x2dc8, 0x9020, Family::EightBitDo, "8BitDo Micro"),
    m(0x2dc8, 0x0651, Family::EightBitDo, "8BitDo M30 (wired/2.4G)").drawing("bitdoM30"),
    m(0x2dc8, 0x5006, Family::EightBitDo, "8BitDo M30 (BT)").drawing("bitdoM30"),
    m(0x2dc8, 0x5111, Family::EightBitDo, "8BitDo Lite SE"),
    m(0x2dc8, 0x5112, Family::EightBitDo, "8BitDo Lite 2"),
    m(0x2dc8, 0x2862, Family::EightBitDo, "8BitDo SN30"),
    m(0x2dc8, 0x9012, Family::EightBitDo, "8BitDo SN30"),
    m(0x2dc8, 0x2865, Family::EightBitDo, "8BitDo N30 Pro 2"),
    m(0x2dc8, 0x9015, Family::EightBitDo, "8BitDo N30 Pro 2"),
    m(0x2dc8, 0x3810, Family::EightBitDo, "8BitDo FC30 Pro"),
    m(0x2dc8, 0x3820, Family::EightBitDo, "8BitDo NES30 Pro"),
    m(0x2dc8, 0x9000, Family::EightBitDo, "8BitDo FC30 Pro"),
    m(0x2dc8, 0xab20, Family::EightBitDo, "8BitDo SN30 / SF30"),
    m(0x2dc8, 0xab21, Family::EightBitDo, "8BitDo SFC30"),
    m(0x2dc8, 0xab12, Family::EightBitDo, "8BitDo NES30"),
    m(0x2dc8, 0xab11, Family::EightBitDo, "8BitDo F30 / FC30 Arcade"),
    m(0x2dc8, 0x3100, Family::EightBitDo, "8BitDo Wireless USB Adapter"),
    m(0x2dc8, 0x3105, Family::EightBitDo, "8BitDo Wireless USB Adapter 2"),
    m(0x05a0, 0x3232, Family::EightBitDo, "Zero (original)"),
    m(0x2dc8, 0x9025, Family::EightBitDo, "8BitDo NEOGEO Wireless"),
    m(0x1949, 0x0419, Family::Luna, "Amazon Luna Controller (USB)").drawing("amazonLuna"),
    m(0x0171, 0x0419, Family::Luna, "Amazon Luna Controller (BT)").drawing("amazonLuna"),
    m(0x18d1, 0x9400, Family::Stadia, "Google Stadia Controller").drawing("googleStadia"),
    m(0x0955, 0x7210, Family::Shield, "NVIDIA SHIELD Controller (2015)"),
    m(0x0955, 0x7214, Family::Shield, "NVIDIA SHIELD Controller (2017)").drawing("nvidiaShield"),
    m(0x057e, 0x0337, Family::GameCube, "Nintendo Wii U GameCube Adapter").drawing("gamecube"),
    m(0x0079, 0x1843, Family::GameCube, "EVORETRO/Mayflash GC adapter (PC mode)").drawing("gamecube"),
    m(0x0079, 0x1844, Family::GameCube, "EVORETRO/Mayflash GC adapter (PC mode)").drawing("gamecube"),
    m(0x0079, 0x1846, Family::GameCube, "EVORETRO GC adapter").drawing("gamecube"),
    m(0x057e, 0x2073, Family::Switch2, "NSO GameCube Controller (Switch 2)").drawing("gamecube"),
    m(0x057e, 0x2017, Family::NintendoClassic, "NSO SNES Controller").drawing("superNintendo"),
    m(0x057e, 0x2019, Family::NintendoClassic, "NSO N64 Controller").drawing("nintendo64"),
    m(0x057e, 0x201e, Family::NintendoClassic, "NSO SEGA Genesis/Mega Drive").drawing("megadrive6b"),
    m(0x057e, 0x0306, Family::Wii, "Wii Remote"),
    m(0x057e, 0x0330, Family::Wii, "Wii Remote Plus / Wii U Pro"),
    m(0x04b4, 0x2412, Family::Flydigi, "Flydigi Vader 2/3 dongle (V1 protocol)").told_apart(&[(
        Family::FlydigiApex2,
        "Flydigi Apex 2",
        "flydigiApex2",
    )]),
    m(0x37d7, 0x2401, Family::Flydigi, "Flydigi Vader 4 Pro / 5 Pro").drawing("flydigiVader"),
    m(0x37d7, 0x2501, Family::FlydigiApex, "Flydigi Apex 5").drawing("flydigiApex"),
    m(0x37d7, 0x2502, Family::FlydigiApex, "Flydigi Apex 6").drawing("flydigiApex6"),
    m(0x2e8a, 0x10c6, Family::Other, "SInput generic (Handheld Legend)"),
    m(0x2e8a, 0x10df, Family::Other, "Handheld Legend ProGCC"),
    m(0x2e8a, 0x10dd, Family::Other, "Handheld Legend GC Ultimate"),
    m(0x2e8a, 0x10e0, Family::Other, "BonziriChannel Firebird"),
    m(0x2e8a, 0x10e5, Family::Other, "Void Gaming PS4 Firebird"),
    m(0x38d2, 0x1014, Family::Other, "Void Gaming Genesis (SInput)").drawing("megadrive6b"),
    m(0x38d2, 0x1010, Family::Other, "Void Gaming Genesis (DInput)").drawing("megadrive6b"),
    m(0x33dd, 0x0006, Family::Other, "ZUIKI MasCon Pro"),
    m(0x33dd, 0x001d, Family::Other, "ZUIKI EVOTOP (PC, D-input)"),
    m(0x33dd, 0x001c, Family::Other, "ZUIKI EVOTOP (UWB dongle)"),
    m(0x33dd, 0x0017, Family::Other, "ZUIKI EVOTOP (BT)"),
    m(0x33dd, 0x0020, Family::Other, "ZUIKI EVOTOP AXIS"),
    m(0x0b05, 0x7906, Family::Other, "ASUS ROG Kunai 3"),
    m(0x2563, 0x0578, Family::Other, "Retro Fighters D6"),
    m(0x05ac, 0x057a, Family::Other, "GameSir G5"),
    m(0x6666, 0x0667, Family::Ps2Adapter, "Generic PS2 adapter"),
    m(0x6666, 0x8804, Family::Ps2Adapter, "TigerGame PS/PS2 adapter"),
    m(0x04d9, 0x0002, Family::Ps2Adapter, "TwinShock PS2 adapter"),
    m(0x146b, 0x0303, Family::Ps2Adapter, "Bigben PS2 adapter"),
    m(0x0d9d, 0x3013, Family::Ps2Adapter, "PS2 adapter"),
    m(0x0079, 0x0006, Family::Other, "DragonRise generic PCB (PC Twin Shock)").layout(Art::Symmetric),
    // Xbox-compatible pads (from the ids Linux' xpad driver lists), more PlayStation and Nintendo
    // ids, and handhelds whose built-in controller is an XInput pad.
    m(0x0079, 0x18d4, Family::Handheld, "GPD Win 2"),
    m(0x0351, 0x1000, Family::Xbox, "CRKD LP Blueberry Burst Pro Edition (Xbox)"),
    m(0x0351, 0x2000, Family::Xbox, "CRKD LP Black Tribal Edition (Xbox)"),
    m(0x03eb, 0xff01, Family::Xbox, "Wooting One (Legacy)"),
    m(0x03eb, 0xff02, Family::Xbox, "Wooting Two (Legacy)"),
    m(0x03f0, 0x038d, Family::Xbox, "HyperX Clutch"),
    m(0x03f0, 0x048d, Family::Xbox, "HyperX Clutch (wireless)"),
    m(0x044f, 0xb326, Family::Xbox, "Thrustmaster Gamepad GP XID"),
    m(0x045e, 0x028f, Family::Xbox, "Xbox 360 Controller (v2)").drawing("xbox360"),
    m(0x046d, 0xc242, Family::Xbox, "Logitech Chillstream Controller"),
    m(0x046d, 0xcaa3, Family::Xbox, "Logitech DriveFx Racing Wheel"),
    m(0x0502, 0x1305, Family::Xbox, "Acer NGR200"),
    m(0x056e, 0x2004, Family::Xbox, "Elecom JC-U3613M"),
    m(0x06a3, 0xf51a, Family::Xbox, "Saitek P3600"),
    m(0x0738, 0x4716, Family::Xbox, "Mad Catz Wired Xbox 360 Controller"),
    m(0x0738, 0x4718, Family::Xbox, "Mad Catz Street Fighter IV FightStick SE").drawing("arcadeStick"),
    m(0x0738, 0x4726, Family::Xbox, "Mad Catz Xbox 360 Controller"),
    m(0x0738, 0x4728, Family::Xbox, "Mad Catz Street Fighter IV FightPad"),
    m(0x0738, 0x4736, Family::Xbox, "Mad Catz MicroCon Gamepad"),
    m(0x0738, 0x4738, Family::Xbox, "Mad Catz Wired Xbox 360 Controller (SFIV)"),
    m(0x0738, 0x4740, Family::Xbox, "Mad Catz Beat Pad"),
    m(0x0738, 0x4758, Family::Xbox, "Mad Catz Arcade Game Stick"),
    m(0x0738, 0x9871, Family::Xbox, "Mad Catz Portable Drum"),
    m(0x0738, 0xb726, Family::Xbox, "Mad Catz Xbox controller - MW2"),
    m(0x0738, 0xb738, Family::Xbox, "Mad Catz MVC2TE Stick 2").drawing("arcadeStick"),
    m(0x0738, 0xbeef, Family::Xbox, "Mad Catz JOYTECH NEO SE Advanced GamePad"),
    m(0x0738, 0xcb02, Family::Xbox, "Saitek Cyborg Rumble Pad"),
    m(0x0738, 0xcb03, Family::Xbox, "Saitek P3200 Rumble Pad"),
    m(0x0738, 0xcb29, Family::Xbox, "Saitek Aviator Stick AV8R02"),
    m(0x0738, 0xf738, Family::Xbox, "Super SFIV FightStick TE S").drawing("arcadeStick"),
    m(0x07ff, 0xffff, Family::Xbox, "Mad Catz GamePad"),
    m(0x0b05, 0x1c91, Family::Xbox, "ASUS ROG Raikiri II").drawing("rogRaikiri2"),
    m(0x0b05, 0x1c92, Family::Xbox, "ASUS ROG Raikiri II Wireless").drawing("rogRaikiri2"),
    m(0x0db0, 0x1901, Family::Handheld, "MSI Claw"),
    m(0x0e6f, 0x0105, Family::Xbox, "HSM3 Xbox 360 dancepad"),
    m(0x0e6f, 0x0113, Family::Xbox, "Afterglow AX.1 Gamepad for Xbox 360"),
    m(0x0e6f, 0x011f, Family::Xbox, "Rock Candy Gamepad Wired Controller"),
    m(0x0e6f, 0x0131, Family::Xbox, "PDP EA Sports Controller"),
    m(0x0e6f, 0x0133, Family::Xbox, "Xbox 360 Wired Controller"),
    m(0x0e6f, 0x0147, Family::Xbox, "PDP Marvel Xbox 360 Controller"),
    m(0x0e6f, 0x0201, Family::Xbox, "Pelican PL-3601 'TSZ' Wired Xbox 360 Controller"),
    m(0x0e6f, 0x0213, Family::Xbox, "Afterglow Gamepad for Xbox 360"),
    m(0x0e6f, 0x021f, Family::Xbox, "Rock Candy Gamepad for Xbox 360"),
    m(0x0e6f, 0x0301, Family::Xbox, "Logic3 Controller"),
    m(0x0e6f, 0x0401, Family::Xbox, "Logic3 Controller"),
    m(0x0e6f, 0x0413, Family::Xbox, "Afterglow AX.1 Gamepad for Xbox 360"),
    m(0x0e6f, 0x0501, Family::Xbox, "PDP Xbox 360 Controller"),
    m(0x0e6f, 0xf900, Family::Xbox, "PDP Afterglow AX.1"),
    m(0x0f0d, 0x000a, Family::Xbox, "Hori Co. DOA4 FightStick"),
    m(0x0f0d, 0x000c, Family::Xbox, "Hori PadEX Turbo"),
    m(0x0f0d, 0x000d, Family::Xbox, "Hori Fighting Stick EX2"),
    m(0x0f0d, 0x0016, Family::Xbox, "Hori Real Arcade Pro.EX").drawing("arcadeStick"),
    m(0x0f0d, 0x001b, Family::Xbox, "Hori Real Arcade Pro VX").drawing("arcadeStick"),
    m(0x1038, 0x1430, Family::Xbox, "SteelSeries Stratus Duo"),
    m(0x1038, 0x1431, Family::Xbox, "SteelSeries Stratus Duo"),
    m(0x11c9, 0x55f0, Family::Xbox, "Nacon GC-100XF"),
    m(0x11ff, 0x0511, Family::Xbox, "PXN V900"),
    m(0x1209, 0x2882, Family::Xbox, "Ardwiino Controller"),
    m(0x12ab, 0x0004, Family::Xbox, "Honey Bee Xbox 360 dancepad"),
    m(0x12ab, 0x0301, Family::Xbox, "PDP Afterglow AX.1"),
    m(0x12ab, 0x0303, Family::Xbox, "Mortal Kombat Klassic FightStick"),
    m(0x1430, 0x4748, Family::Xbox, "RedOctane Guitar Hero X-plorer"),
    m(0x1430, 0xf801, Family::Xbox, "RedOctane Controller"),
    m(0x146b, 0x0601, Family::Xbox, "BigBen Interactive Xbox 360 Controller"),
    m(0x1532, 0x0a57, Family::Xbox, "Razer Wolverine V3 Pro (wired)").drawing("razerWolverineV3"),
    m(0x1532, 0x0a59, Family::Xbox, "Razer Wolverine V3 Pro (dongle)").drawing("razerWolverineV3"),
    m(0x15e4, 0x3f00, Family::Xbox, "Power A Mini Pro Elite"),
    m(0x15e4, 0x3f0a, Family::Xbox, "Xbox Airflo wired controller"),
    m(0x15e4, 0x3f10, Family::Xbox, "Batarang Xbox 360 controller"),
    m(0x162e, 0xbeef, Family::Xbox, "Joytech Neo-Se Take2"),
    m(0x1689, 0xfd00, Family::Xbox, "Razer Onza Tournament Edition"),
    m(0x1689, 0xfd01, Family::Xbox, "Razer Onza Classic Edition"),
    m(0x1689, 0xfe00, Family::Xbox, "Razer Sabertooth"),
    m(0x16d0, 0x1103, Family::Xbox, "Azeron Cyro"),
    m(0x16d0, 0x113c, Family::Xbox, "Azeron Cyborg"),
    m(0x16d0, 0x1192, Family::Xbox, "Azeron Classic/Compact"),
    m(0x16d0, 0x1212, Family::Xbox, "Azeron Cyro Lefty"),
    m(0x16d0, 0x12f7, Family::Xbox, "Azeron Cyborg II"),
    m(0x16d0, 0x13ea, Family::Xbox, "Azeron Keyzen"),
    m(0x17ef, 0x6182, Family::Handheld, "Lenovo Legion Go").drawing("legionGo"),
    m(0x1949, 0x041a, Family::Xbox, "Amazon Game Controller"),
    m(0x1a86, 0xe310, Family::Handheld, "Lenovo Legion Go S"),
    m(0x1bad, 0x0002, Family::Xbox, "Harmonix Rock Band Guitar"),
    m(0x1bad, 0x0003, Family::Xbox, "Harmonix Rock Band Drumkit"),
    m(0x1bad, 0x0130, Family::Xbox, "Ion Drum Rocker"),
    m(0x1bad, 0xf016, Family::Xbox, "Mad Catz Xbox 360 Controller"),
    m(0x1bad, 0xf018, Family::Xbox, "Mad Catz Street Fighter IV SE Fighting Stick").drawing("arcadeStick"),
    m(0x1bad, 0xf019, Family::Xbox, "Mad Catz Brawlstick for Xbox 360").drawing("arcadeStick"),
    m(0x1bad, 0xf021, Family::Xbox, "Mad Catz Ghost Recon FS GamePad"),
    m(0x1bad, 0xf023, Family::Xbox, "MLG Pro Circuit Controller (Xbox)"),
    m(0x1bad, 0xf025, Family::Xbox, "Mad Catz Call Of Duty"),
    m(0x1bad, 0xf027, Family::Xbox, "Mad Catz FPS Pro"),
    m(0x1bad, 0xf028, Family::Xbox, "Street Fighter IV FightPad"),
    m(0x1bad, 0xf02e, Family::Xbox, "Mad Catz Fightpad"),
    m(0x1bad, 0xf030, Family::Xbox, "Mad Catz Xbox 360 MC2 MicroCon Racing Wheel"),
    m(0x1bad, 0xf036, Family::Xbox, "Mad Catz MicroCon GamePad Pro"),
    m(0x1bad, 0xf038, Family::Xbox, "Street Fighter IV FightStick TE").drawing("arcadeStick"),
    m(0x1bad, 0xf039, Family::Xbox, "Mad Catz MvC2 TE").drawing("arcadeStick"),
    m(0x1bad, 0xf03a, Family::Xbox, "Mad Catz SFxT Fightstick Pro").drawing("arcadeStick"),
    m(0x1bad, 0xf03d, Family::Xbox, "Street Fighter IV Arcade Stick TE - Chun Li").drawing("arcadeStick"),
    m(0x1bad, 0xf03e, Family::Xbox, "Mad Catz MLG FightStick TE").drawing("arcadeStick"),
    m(0x1bad, 0xf03f, Family::Xbox, "Mad Catz FightStick SoulCaliber").drawing("arcadeStick"),
    m(0x1bad, 0xf042, Family::Xbox, "Mad Catz FightStick TES+").drawing("arcadeStick"),
    m(0x1bad, 0xf080, Family::Xbox, "Mad Catz FightStick TE2").drawing("arcadeStick"),
    m(0x1bad, 0xf501, Family::Xbox, "HoriPad EX2 Turbo"),
    m(0x1bad, 0xf502, Family::Xbox, "Hori Real Arcade Pro.VX SA").drawing("arcadeStick"),
    m(0x1bad, 0xf503, Family::Xbox, "Hori Fighting Stick VX").drawing("arcadeStick"),
    m(0x1bad, 0xf504, Family::Xbox, "Hori Real Arcade Pro. EX").drawing("arcadeStick"),
    m(0x1bad, 0xf505, Family::Xbox, "Hori Fighting Stick EX2B"),
    m(0x1bad, 0xf506, Family::Xbox, "Hori Real Arcade Pro.EX Premium VLX").drawing("arcadeStick"),
    m(0x1bad, 0xf900, Family::Xbox, "Harmonix Xbox 360 Controller"),
    m(0x1bad, 0xf901, Family::Xbox, "Gamestop Xbox 360 Controller"),
    m(0x1bad, 0xf903, Family::Xbox, "Tron Xbox 360 controller"),
    m(0x1bad, 0xf904, Family::Xbox, "PDP Versus Fighting Pad"),
    m(0x1bad, 0xf906, Family::Xbox, "Mortal Kombat FightStick"),
    m(0x1bad, 0xfa01, Family::Xbox, "Mad Catz GamePad"),
    m(0x1bad, 0xfd00, Family::Xbox, "Razer Onza TE"),
    m(0x1bad, 0xfd01, Family::Xbox, "Razer Onza"),
    m(0x1ee9, 0x1590, Family::Handheld, "ZOTAC Gaming Zone"),
    m(0x20bc, 0x5134, Family::Xbox, "BETOP BTP-KP50B dongle"),
    m(0x20bc, 0x514a, Family::Xbox, "BETOP BTP-KP50C dongle"),
    m(0x20d6, 0x281f, Family::Xbox, "PowerA Wired Controller For Xbox 360"),
    m(0x2345, 0xe00b, Family::Xbox, "Machenike G5 Pro"),
    m(0x24c6, 0x5000, Family::Xbox, "Razer Atrox Arcade Stick").drawing("arcadeStick"),
    m(0x24c6, 0x5300, Family::Xbox, "PowerA MINI PROEX Controller"),
    m(0x24c6, 0x5303, Family::Xbox, "Xbox Airflo wired controller"),
    m(0x24c6, 0x530a, Family::Xbox, "Xbox 360 Pro EX Controller"),
    m(0x24c6, 0x531a, Family::Xbox, "PowerA Pro Ex"),
    m(0x24c6, 0x5397, Family::Xbox, "PowerA FUS1ON Tournament"),
    m(0x24c6, 0x5500, Family::Xbox, "Hori Xbox 360 EX 2 with Turbo"),
    m(0x24c6, 0x5501, Family::Xbox, "Hori Real Arcade Pro VX-SA").drawing("arcadeStick"),
    m(0x24c6, 0x5502, Family::Xbox, "Hori Fighting Stick VX Alt").drawing("arcadeStick"),
    m(0x24c6, 0x5503, Family::Xbox, "Hori Fighting Edge").drawing("arcadeStick"),
    m(0x24c6, 0x5506, Family::Xbox, "Hori SOULCALIBUR V Stick").drawing("arcadeStick"),
    m(0x24c6, 0x550d, Family::Xbox, "Hori GEM Xbox controller"),
    m(0x24c6, 0x550e, Family::Xbox, "Hori Real Arcade Pro V Kai 360").drawing("arcadeStick"),
    m(0x24c6, 0x5510, Family::Xbox, "Hori Fighting Commander ONE (Xbox 360/PC Mode)"),
    m(0x24c6, 0x5b00, Family::Xbox, "ThrustMaster Ferrari 458 Racing Wheel"),
    m(0x24c6, 0x5b02, Family::Xbox, "Thrustmaster GPX Controller"),
    m(0x24c6, 0x5b03, Family::Xbox, "Thrustmaster Ferrari 458 Racing Wheel"),
    m(0x24c6, 0x5d04, Family::Xbox, "Razer Sabertooth"),
    m(0x24c6, 0xfafe, Family::Xbox, "Rock Candy Gamepad for Xbox 360"),
    m(0x2563, 0x058d, Family::Handheld, "OneXPlayer"),
    m(0x2993, 0x2001, Family::Handheld, "TECNO Pocket Go"),
    m(0x31e3, 0x1100, Family::Xbox, "Wooting One"),
    m(0x31e3, 0x1200, Family::Xbox, "Wooting Two"),
    m(0x31e3, 0x1210, Family::Xbox, "Wooting Lekker"),
    m(0x31e3, 0x1220, Family::Xbox, "Wooting Two HE"),
    m(0x31e3, 0x1230, Family::Xbox, "Wooting Two HE (ARM)"),
    m(0x31e3, 0x1300, Family::Xbox, "Wooting 60HE (AVR)"),
    m(0x31e3, 0x1310, Family::Xbox, "Wooting 60HE (ARM)"),
    m(0x3285, 0x0607, Family::Xbox, "Nacon GC-100"),
    m(0x3285, 0x0662, Family::Xbox, "Nacon Revolution 5 Pro (Xbox)"),
    m(0x3507, 0x000b, Family::Xbox, "ZENAIM Leverless"),
    m(0x3537, 0x1004, Family::Xbox, "GameSir T4 Kaleid"),
    m(0x3537, 0x100f, Family::Xbox, "GameSir Nova 2 Lite").drawing("gamesirNova"),
    m(0x3651, 0x1000, Family::Xbox, "CRKD SG"),
    m(0x413d, 0x2104, Family::Xbox, "Black Shark Green Ghost"),
    m(0x045e, 0x0291, Family::Xbox, "Xbox 360 Wireless Receiver (third-party)").drawing("xbox360"),
    m(0x045e, 0x02a9, Family::Xbox, "Xbox 360 Wireless Receiver (unofficial)").drawing("xbox360"),
    m(0x03f0, 0x0495, Family::Xbox, "HyperX Clutch Gladiate"),
    m(0x03f0, 0x07a0, Family::Xbox, "HyperX Clutch Gladiate RGB"),
    m(0x03f0, 0x08b6, Family::Xbox, "HyperX Clutch Gladiate (v2)"),
    m(0x03f0, 0x09b4, Family::Xbox, "HyperX Clutch Tanto"),
    m(0x044f, 0xd01e, Family::Xbox, "Thrustmaster eSwap X 2 Elden Ring Edition"),
    m(0x0738, 0x4503, Family::Xbox, "Mad Catz Racing Wheel"),
    m(0x0738, 0x4a01, Family::Xbox, "Mad Catz FightStick TE 2").drawing("arcadeStick"),
    m(0x0b05, 0x1a38, Family::Xbox, "ASUS ROG Raikiri"),
    m(0x0b05, 0x1abb, Family::Xbox, "ASUS ROG Raikiri Pro"),
    m(0x0b05, 0x1c96, Family::Xbox, "ASUS ROG Raikiri II Xbox").drawing("rogRaikiri2"),
    m(0x0b05, 0x1d04, Family::Xbox, "ASUS ROG Raikiri II Xbox Wireless").drawing("rogRaikiri2"),
    m(0x0e6f, 0x0139, Family::Xbox, "Afterglow Prismatic Wired Controller"),
    m(0x0e6f, 0x013a, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x0146, Family::Xbox, "Rock Candy Wired Controller for Xbox One"),
    m(0x0e6f, 0x015c, Family::Xbox, "PDP Xbox One Arcade Stick").drawing("arcadeStick"),
    m(0x0e6f, 0x015d, Family::Xbox, "PDP Mirror's Edge Official Wired Controller for Xbox One"),
    m(0x0e6f, 0x0161, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x0162, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x0163, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x0164, Family::Xbox, "PDP Battlefield One"),
    m(0x0e6f, 0x0165, Family::Xbox, "PDP Titanfall 2"),
    m(0x0e6f, 0x0246, Family::Xbox, "Rock Candy Gamepad for Xbox One 2015"),
    m(0x0e6f, 0x024c, Family::Xbox, "PDP Victrix Pro BFG for Xbox").drawing("victrixBfg"),
    m(0x0e6f, 0x02a0, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x02a1, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x02a2, Family::Xbox, "PDP Wired Controller for Xbox One - Crimson Red"),
    m(0x0e6f, 0x02a4, Family::Xbox, "PDP Wired Controller for Xbox One - Stealth Series"),
    m(0x0e6f, 0x02a6, Family::Xbox, "PDP Wired Controller for Xbox One - Camo Series"),
    m(0x0e6f, 0x02a7, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x02a8, Family::Xbox, "PDP Xbox One Controller"),
    m(0x0e6f, 0x02ab, Family::Xbox, "PDP Controller for Xbox One"),
    m(0x0e6f, 0x02ad, Family::Xbox, "PDP Wired Controller for Xbox One - Stealth Series"),
    m(0x0e6f, 0x02b3, Family::Xbox, "Afterglow Prismatic Wired Controller"),
    m(0x0e6f, 0x02b8, Family::Xbox, "Afterglow Prismatic Wired Controller"),
    m(0x0e6f, 0x0346, Family::Xbox, "Rock Candy Gamepad for Xbox One 2016"),
    m(0x0f0d, 0x0063, Family::Xbox, "Hori Real Arcade Pro Hayabusa (USA) Xbox One").drawing("arcadeStick"),
    m(0x0f0d, 0x0067, Family::Xbox, "HORIPAD ONE"),
    m(0x0f0d, 0x0078, Family::Xbox, "Hori Real Arcade Pro V Kai Xbox One").drawing("arcadeStick"),
    m(0x0f0d, 0x00c5, Family::Xbox, "Hori Fighting Commander ONE"),
    m(0x0f0d, 0x0151, Family::Xbox, "Hori Racing Wheel Overdrive for Xbox Series X"),
    m(0x0f0d, 0x0152, Family::Xbox, "Hori Racing Wheel Overdrive for Xbox Series X"),
    m(0x0f0d, 0x01b2, Family::Xbox, "HORI Taiko No Tatsujin Drum Controller"),
    m(0x10f5, 0x7005, Family::Xbox, "Turtle Beach Recon Controller"),
    m(0x10f5, 0x7008, Family::Xbox, "Turtle Beach Recon Controller"),
    m(0x1532, 0x0a00, Family::Xbox, "Razer Atrox Arcade Stick").drawing("arcadeStick"),
    m(0x1532, 0x0a03, Family::Xbox, "Razer Wildcat"),
    m(0x20d6, 0x2001, Family::Xbox, "BDA Xbox Series X Wired Controller").drawing("powerAXbox"),
    m(0x20d6, 0x2009, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2064, Family::Xbox, "PowerA Wired Controller for Xbox").drawing("powerAXbox"),
    m(0x20d6, 0x400b, Family::Xbox, "PowerA FUSION Pro 4"),
    m(0x20d6, 0x890b, Family::Xbox, "PowerA MOGA XP-Ultra"),
    m(0x24c6, 0x541a, Family::Xbox, "PowerA Xbox One Mini Wired Controller"),
    m(0x24c6, 0x542a, Family::Xbox, "PowerA Spectra for Xbox One"),
    m(0x24c6, 0x543a, Family::Xbox, "PowerA Xbox One wired controller"),
    m(0x24c6, 0x561a, Family::Xbox, "PowerA FUSION Controller"),
    m(0x24c6, 0x581a, Family::Xbox, "ThrustMaster XB1 Classic Controller"),
    m(0x294b, 0x3303, Family::Xbox, "Snakebyte GAMEPAD BASE X"),
    m(0x294b, 0x3404, Family::Xbox, "Snakebyte GAMEPAD RGB X"),
    m(0x2e24, 0x0423, Family::Xbox, "Hyperkin DuchesS"),
    m(0x2e24, 0x0652, Family::Xbox, "Hyperkin Duke"),
    m(0x2e24, 0x1688, Family::Xbox, "Hyperkin X91 Xbox One Controller"),
    m(0x2e95, 0x0504, Family::Xbox, "SCUF Gaming Controller"),
    m(0x3285, 0x0603, Family::Xbox, "Nacon Pro Compact controller for Xbox"),
    m(0x3285, 0x0614, Family::Xbox, "Nacon Pro Compact"),
    m(0x3285, 0x0646, Family::Xbox, "Nacon Pro Compact"),
    m(0x3285, 0x0663, Family::Xbox, "Nacon Evol-X"),
    m(0x3537, 0x1010, Family::Xbox, "GameSir G7 SE").drawing("gamesirG7"),
    m(0x366c, 0x0005, Family::Xbox, "ByoWave Proteus"),
    m(0x057e, 0x200e, Family::JoyCons, "Nintendo Switch Charging Grip"),
    m(0x054c, 0x042f, Family::DualShock3, "PlayStation Move Navigation Controller"),
    m(0x054c, 0x03d5, Family::Other, "PlayStation Move Motion Controller"),
    m(0x054c, 0x0002, Family::Other, "Buzz! Controller"),
    m(0x054c, 0x1000, Family::Other, "Buzz! Wireless Controller"),
    m(0x1345, 0x3008, Family::DualShock3, "Sino Lite PS3-style Controller"),
    m(0x1430, 0x474c, Family::DualShock3, "RedOctane Guitar Hero dongle (PS3)"),
    m(0x1430, 0x07bb, Family::DualShock4, "Guitar Hero Live dongle (PS4)"),
    m(0x0e6f, 0x0173, Family::DualShock4, "PDP Jaguar Guitar (PS4)"),
    m(0x0e6f, 0x024a, Family::DualShock4, "PDP Riffmaster Guitar (PS4)"),
    m(0x0e6f, 0x0249, Family::DualSense, "PDP Riffmaster Guitar (PS5)"),
    m(0x3651, 0x1500, Family::DualShock4, "CRKD Gibson SG Guitar (PS4)"),
    m(0x3651, 0x5500, Family::DualShock4, "CRKD Gibson SG Guitar dongle (PS4)"),
    m(0x3651, 0x1600, Family::DualSense, "CRKD Gibson SG Guitar (PS5)"),
    m(0x3651, 0x5600, Family::DualSense, "CRKD Gibson SG Guitar dongle (PS5)"),
    m(0x0738, 0x8261, Family::DualShock4, "Mad Catz Stratocaster Guitar (PS4)"),
    m(0x0e8f, 0x3013, Family::Ps2Adapter, "GreenAsia Dual USB Joypad"),
    m(0x0925, 0x8800, Family::Ps2Adapter, "WiseGroup Quad USB Joypad"),
    m(0x0079, 0x1800, Family::Other, "Mayflash Wii U Pro Controller adapter"),
    m(0x0079, 0x1801, Family::DualShock3, "Mayflash PS3 Controller adapter"),
    m(0x0079, 0x1803, Family::Wii, "Mayflash DolphinBar"),
    m(0x2e95, 0x7725, Family::DualShock4, "SCUF Vantage"),
    m(0x0c12, 0x57ab, Family::DualShock4, "Warrior Joypad JS083"),
    m(0x0c12, 0x0e16, Family::DualShock4, "Steel Play MetalTech"),
    m(0x0c12, 0x1e1c, Family::DualShock4, "Snakebyte Game:Pad 4S"),
    m(0x0e8f, 0x1114, Family::DualShock4, "Gamo2 Divaller"),
    m(0x0f0d, 0x0101, Family::DualShock4, "HORI Mini Hatsune Miku FT"),
    m(0x0f0d, 0x00c9, Family::DualShock4, "HORI Taiko Controller (PS4)"),
    m(0x7545, 0x1122, Family::DualShock4, "Gioteck VX4"),
    m(0x7331, 0x0001, Family::DualShock3, "DualShock 3 via DsHidMini (DS4 mode)"),
    m(0x0b05, 0x1b4c, Family::Handheld, "ASUS ROG Ally X").drawing("rogAllyX"),
    m(0x17ef, 0x6184, Family::Handheld, "Lenovo Legion Go (D-input)").drawing("legionGo"),
    m(0x17ef, 0x61eb, Family::Handheld, "Lenovo Legion Go 2"),
    m(0x17ef, 0x61ec, Family::Handheld, "Lenovo Legion Go 2 (D-input)"),
    m(0x17ef, 0x61ed, Family::Handheld, "Lenovo Legion Go 2 (D-input)"),
    m(0x17ef, 0x61ee, Family::Handheld, "Lenovo Legion Go 2 (FPS mode)"),
    m(0x1a86, 0xe311, Family::Handheld, "Lenovo Legion Go S (D-input)"),
    m(0x0db0, 0x1902, Family::Handheld, "MSI Claw (D-input)"),
    m(0x0db0, 0x1903, Family::Handheld, "MSI Claw (desktop mode)"),
    m(0x0b05, 0x1abe, Family::Handheld, "ASUS ROG Ally").drawing("rogAlly"),
    // From OpenController's own research (October and December 2026): ids from SDL_GameControllerDB, Linux's drivers,
    // RetroArch's autoconfig files, MiSTer's catalogue and users' own logs, each tied to the model
    // by its source. `scripts/models/sources.json` says where each one comes from.
    m(0x0079, 0x0011, Family::Other, "DragonRise USB Gamepad (SNES and Sega style pads, Retro-bit)").layout(Art::Retro),
    m(0x0079, 0x0016, Family::Other, "Retro Fighters D6 (Dreamcast style)"),
    m(0x0079, 0x0122, Family::Other, "Retro-bit Sega Saturn Bluetooth Control Pad").layout(Art::Retro),
    m(0x0079, 0x0126, Family::Other, "SNES style USB gamepad (DragonRise)").layout(Art::Retro),
    m(0x0079, 0x181c, Family::Other, "Mobapad Chitu HD"),
    m(0x0079, 0x1824, Family::Other, "Mayflash Saturn and Mega Drive adapter").layout(Art::Retro),
    m(0x0079, 0x1845, Family::GameCube, "GameCube controller adapter").drawing("gamecube"),
    m(0x0079, 0x1847, Family::GameCube, "GameCube controller adapter").drawing("gamecube"),
    m(0x0079, 0x1879, Family::Other, "N64 controller to USB adapter"),
    m(0x0079, 0x187a, Family::Other, "Mayflash Saturn controller adapter").layout(Art::Retro),
    m(0x0079, 0x18ae, Family::Other, "Mayflash Mega Drive controller adapter").layout(Art::Retro),
    m(0x0079, 0x18af, Family::Other, "Mayflash Mega Drive controller adapter").layout(Art::Retro),
    m(0x0079, 0x954e, Family::Other, "Hyperkin N64 controller adapter"),
    m(0x0411, 0x00c6, Family::Other, "Buffalo Classic Famicom USB Gamepad").layout(Art::Retro),
    m(0x0428, 0x4001, Family::Other, "Gravis GamePad Pro USB").layout(Art::Retro),
    m(0x044f, 0xb300, Family::Other, "Thrustmaster Firestorm Dual Power").layout(Art::Symmetric),
    m(0x044f, 0xb303, Family::Other, "Thrustmaster Firestorm Dual Analog 2").layout(Art::Symmetric),
    m(0x044f, 0xb304, Family::Other, "Thrustmaster Firestorm Dual Power 2").layout(Art::Symmetric),
    m(0x044f, 0xb312, Family::Other, "Thrustmaster Vibrating Gamepad").layout(Art::Symmetric),
    m(0x044f, 0xb320, Family::Other, "Thrustmaster Dual Trigger").layout(Art::Symmetric),
    m(0x044f, 0xb323, Family::Other, "Thrustmaster Dual Trigger 3-in-1").layout(Art::Symmetric),
    m(0x044f, 0xb324, Family::DualShock3, "Thrustmaster Dual Trigger 3-in-1 (PS3 mode)"),
    m(0x044f, 0xd003, Family::Other, "Thrustmaster Run'N' Drive").layout(Art::Symmetric),
    m(0x044f, 0xd012, Family::Xbox, "Thrustmaster eSwap Pro"),
    m(0x044f, 0xd013, Family::Xbox, "Thrustmaster eSwap S Pro"),
    m(0x044f, 0xd016, Family::Xbox, "Thrustmaster eSwap Pro"),
    m(0x044f, 0xd01a, Family::Xbox, "Thrustmaster eSwap X2 Pro"),
    m(0x045e, 0x0007, Family::Other, "Microsoft SideWinder Game Pad USB").layout(Art::Retro),
    m(0x045e, 0x000e, Family::Other, "Microsoft SideWinder Freestyle Pro").layout(Art::Retro),
    m(0x045e, 0x0026, Family::Other, "Microsoft SideWinder Game Pad Pro").layout(Art::Retro),
    m(0x045e, 0x0027, Family::Other, "Microsoft SideWinder Plug and Play Game Pad").layout(Art::Retro),
    m(0x045e, 0x0028, Family::Other, "Microsoft SideWinder Dual Strike").layout(Art::Symmetric),
    m(0x045e, 0x0202, Family::Xbox, "Original Xbox Controller (Duke)"),
    m(0x045e, 0x0285, Family::Xbox, "Original Xbox Controller S (Japan)").drawing("xboxS"),
    m(0x045e, 0x0287, Family::Xbox, "Original Xbox Controller S").drawing("xboxS"),
    m(0x045e, 0x0288, Family::Xbox, "Original Xbox Controller S v2").drawing("xboxS"),
    m(0x045e, 0x0289, Family::Xbox, "Original Xbox Controller (Duke v2)"),
    m(0x045e, 0x02a1, Family::Xbox, "Xbox 360 Wireless Controller (receiver)").drawing("xbox360"),
    m(0x045e, 0x02ff, Family::Xbox, "Xbox Wireless Controller"),
    m(0x045e, 0x0b1a, Family::Xbox, "Xbox Adaptive Joystick"),
    m(0x046d, 0xc208, Family::Other, "Logitech WingMan Gamepad Extreme").layout(Art::Symmetric),
    m(0x046d, 0xc209, Family::Other, "Logitech WingMan Gamepad").layout(Art::Retro),
    m(0x046d, 0xc20a, Family::Other, "Logitech WingMan RumblePad").layout(Art::Symmetric),
    m(0x046d, 0xc20b, Family::Other, "Logitech WingMan Action Pad").layout(Art::Symmetric),
    m(0x046d, 0xc211, Family::Other, "Logitech WingMan Cordless Gamepad").layout(Art::Symmetric),
    m(0x046d, 0xc21a, Family::Other, "Logitech Precision Gamepad").layout(Art::Retro),
    // A flight stick, read through OpenController's own mapping in `gamecontrollerdb.txt`.
    m(0x046d, 0xc215, Family::Other, "Logitech Extreme 3D Pro").drawing("logitechExtreme3d"),
    // A racing wheel, read through OpenController's own mapping in `gamecontrollerdb.txt`.
    m(0x046d, 0xc24f, Family::Other, "Logitech G29 Driving Force").drawing("logitechG29"),
    // A wheel base newer than SDL's list of wheels, added to it in `sdl::WHEELS`.
    m(0x046d, 0xc276, Family::Other, "Logitech RS50 Base for PlayStation/PC").drawing("logitechG29"),
    // A racing wheel, read through OpenController's own mapping in `gamecontrollerdb.txt`.
    m(0x046d, 0xc29a, Family::Other, "Logitech Driving Force GT").drawing("logitechDrivingForceGt"),
    m(0x046d, 0xca84, Family::Xbox, "Logitech Cordless Controller for Xbox"),
    m(0x046d, 0xca88, Family::Xbox, "Logitech Compact Controller for Xbox"),
    m(0x047d, 0x4005, Family::Other, "Gravis Eliminator GamePad Pro").layout(Art::Symmetric),
    m(0x047d, 0x4007, Family::Other, "Gravis Xterminator Force").layout(Art::Symmetric),
    m(0x047d, 0x4008, Family::Other, "Gravis Destroyer Tiltpad").layout(Art::Symmetric),
    // Flydigi's two- and three-dot receivers. SDL's Flydigi driver takes only the 2412, so this one
    // is read through its plain HID gamepad, with the triggers as buttons.
    m(0x04b4, 0x2411, Family::Flydigi, "Flydigi 2.4G receiver (Apex 2, Vader 2)").listed_twice(),
    m(0x04d8, 0xf064, Family::Other, "retroUSB NES RetroPort").layout(Art::Retro),
    m(0x04d8, 0xf6eb, Family::Other, "2600-daptor (Atari joystick adapter)").layout(Art::Retro),
    m(0x054c, 0x0cda, Family::Other, "PlayStation Classic Controller").drawing("psClassic").layout(Art::Retro),
    m(0x056e, 0x2007, Family::Other, "Elecom Wii Classic controller adapter").layout(Art::Retro),
    m(0x0583, 0x2050, Family::Ps2Adapter, "PlayStation to USB adapter (PSX)"),
    m(0x0583, 0x2060, Family::Other, "iBuffalo Classic USB Gamepad (SNES style, Retroflag)").layout(Art::Retro),
    m(0x05e3, 0x0681, Family::GameCube, "GameCube controller adapter").drawing("gamecube"),
    m(0x06a3, 0x0107, Family::Other, "Saitek P220").layout(Art::Retro),
    m(0x06a3, 0x0109, Family::Other, "Saitek P880").layout(Art::Symmetric),
    m(0x06a3, 0x040b, Family::Other, "Saitek P990 Dual Analog Pad").layout(Art::Symmetric),
    m(0x06a3, 0x040c, Family::Other, "Saitek P2900").layout(Art::Symmetric),
    m(0x06a3, 0x0510, Family::Other, "Saitek P150").layout(Art::Retro),
    m(0x06a3, 0x0621, Family::Other, "Saitek PS1000").layout(Art::Symmetric),
    m(0x06a3, 0x5f0d, Family::Other, "Saitek P2600").layout(Art::Symmetric),
    m(0x06a3, 0xf518, Family::Other, "Saitek P3200").layout(Art::Symmetric),
    m(0x06a3, 0xf620, Family::Other, "Saitek PS2700").layout(Art::Symmetric),
    m(0x06a3, 0xf623, Family::Other, "Saitek Cyborg Gamepad").layout(Art::Symmetric),
    m(0x06a3, 0xff0c, Family::Other, "Saitek Cyborg Force Rumble Pad").layout(Art::Symmetric),
    m(0x06a3, 0xff0d, Family::Other, "Saitek P2600 Rumble Force Pad").layout(Art::Symmetric),
    m(0x0773, 0x0106, Family::Other, "Sega Saturn style USB Controller").layout(Art::Retro),
    m(0x07b5, 0x0213, Family::Other, "Thrustmaster Firestorm Dual Analog 3").layout(Art::Symmetric),
    m(0x07b5, 0x9903, Family::Other, "Thrustmaster Firestorm Digital 2").layout(Art::Retro),
    m(0x0810, 0xe101, Family::Other, "Havit HV-G60 Gamepad").layout(Art::Symmetric),
    m(0x0810, 0xe501, Family::Other, "SNES style USB gamepad").layout(Art::Retro),
    m(0x081f, 0xe401, Family::Other, "SNES style USB gamepad").layout(Art::Retro),
    m(0x0925, 0x03e8, Family::Other, "Mayflash Wii Classic controller adapter").layout(Art::Retro),
    m(0x0925, 0x1700, Family::Ps2Adapter, "PlayStation, Saturn and N64 to USB adapter"),
    m(0x0925, 0x8868, Family::Ps2Adapter, "PS2 to USB adapter"),
    m(0x0926, 0x2526, Family::GameCube, "GameCube controller adapter").drawing("gamecube"),
    m(0x0926, 0x8888, Family::GameCube, "Cyber Gadget GameCube controller adapter").drawing("gamecube"),
    m(0x0955, 0xb400, Family::Shield, "NVIDIA Shield Controller (streaming)"),
    m(0x0ae4, 0x0702, Family::Other, "Taito Egret II Mini Controller").layout(Art::Retro),
    m(0x0ae4, 0x0703, Family::Other, "Taito Egret II Mini Control Panel").layout(Art::Retro),
    m(0x0b43, 0x0003, Family::Ps2Adapter, "EMS PS2 to USB adapter"),
    m(0x0b43, 0x0005, Family::GameCube, "EMS GameCube controller adapter").drawing("gamecube"),
    m(0x0c12, 0x0ef1, Family::Ps2Adapter, "Brook PS2 to USB adapter"),
    m(0x0ca3, 0x0024, Family::Other, "Sega Mega Drive Mini 6B Pad (or 8BitDo M30 2.4G)").drawing("megadrive6b").layout(Art::Retro),
    m(0x0ca3, 0x0025, Family::Other, "Sega Genesis Mini 3B Control Pad").drawing("genesis3b").layout(Art::Retro),
    m(0x0ca3, 0x0027, Family::Other, "Sega Astro City Mini Control Pad").layout(Art::Retro),
    m(0x0ca3, 0x0028, Family::Other, "Sega Astro City Mini Arcade Stick").layout(Art::Retro),
    m(0x0d22, 0x0c20, Family::Xbox, "MSI Force GC20 V2"),
    m(0x0d22, 0x0c31, Family::Xbox, "MSI Force GC30 V2"),
    m(0x0d22, 0x0c33, Family::Xbox, "MSI Force GC30 V2 (wireless)"),
    m(0x0e6a, 0x4011, Family::Other, "Atari CX40+ Wireless Joystick").layout(Art::Retro),
    m(0x0e6f, 0x0193, Family::SwitchPro, "Turtle Beach Rematch Wireless for Switch 2"),
    m(0x0e6f, 0x0196, Family::SwitchPro, "Turtle Beach Rematch Wired for Switch 2"),
    m(0x0e6f, 0x0197, Family::SwitchPro, "Turtle Beach Afterglow Wave Wired for Switch 2"),
    m(0x0e6f, 0x0198, Family::SwitchPro, "Turtle Beach Afterglow Wired for Switch 2"),
    m(0x0e6f, 0x021a, Family::Xbox, "Victrix Pro BFG for PC (wired)").drawing("victrixBfg"),
    m(0x0e6f, 0x021d, Family::Xbox, "Victrix Pro BFG for PC (wireless)").drawing("victrixBfg"),
    m(0x0e6f, 0x024b, Family::Xbox, "Victrix Pro BFG for Xbox").drawing("victrixBfg"),
    m(0x0e6f, 0x0250, Family::Xbox, "Victrix Gambit Prime for Xbox"),
    m(0x0e6f, 0x0258, Family::Xbox, "Victrix Pro BFG Reloaded for PC").drawing("victrixBfg"),
    m(0x0e6f, 0x02d7, Family::Xbox, "PDP Wired Controller for Xbox Series X|S"),
    m(0x0e6f, 0x02d8, Family::Xbox, "PDP Wired Controller for Xbox Series X|S"),
    m(0x0e6f, 0x02d9, Family::Xbox, "PDP Wired Controller for Xbox Series X|S"),
    m(0x0e6f, 0x02da, Family::Xbox, "PDP Afterglow for Xbox Series"),
    m(0x0e6f, 0x02db, Family::Xbox, "PDP Wired Controller for Xbox Series"),
    m(0x0e6f, 0x02ef, Family::Xbox, "PDP Wired Controller for Xbox Series X|S"),
    m(0x0e6f, 0x02f0, Family::Xbox, "PDP Wired Controller for Xbox Series X|S"),
    m(0x0e6f, 0x0304, Family::Xbox, "Turtle Beach Rematch Wired for Xbox"),
    m(0x0e6f, 0x0306, Family::Xbox, "Turtle Beach Rematch Wired for Xbox"),
    m(0x0e6f, 0x030b, Family::Xbox, "Turtle Beach Rematch Wired for Xbox"),
    m(0x0e6f, 0x032f, Family::Xbox, "Turtle Beach Rematch Advanced Wired for Xbox"),
    m(0x0e6f, 0x033b, Family::Xbox, "Turtle Beach Rematch Advanced Wired for Xbox"),
    m(0x0e6f, 0x1113, Family::Other, "Retrolink N64 style USB Controller"),
    m(0x0e8f, 0x0041, Family::Other, "PlaySega USB Controller").layout(Art::Retro),
    m(0x0e8f, 0x0201, Family::Ps2Adapter, "SmartJoy Frag PS2 to USB adapter"),
    m(0x0e8f, 0x3010, Family::Other, "HuiJia Saturn controller adapter").layout(Art::Retro),
    m(0x0f00, 0x0001, Family::Other, "NES style USB gamepad").layout(Art::Retro),
    m(0x0f0d, 0x011e, Family::Xbox, "HORI Fighting Stick alpha").drawing("arcadeStick"),
    m(0x0f0d, 0x0138, Family::Other, "HORI PC Engine Mini Pad").layout(Art::Retro),
    m(0x0f0d, 0x014f, Family::Xbox, "HORI HORIPAD Pro for Xbox"),
    m(0x0f0d, 0x0150, Family::Xbox, "HORI Fighting Commander OCTA for Xbox").drawing("horiOcta"),
    m(0x0f0d, 0x0165, Family::Xbox, "HORI Fighting Commander OCTA").drawing("horiOcta"),
    m(0x0f0d, 0x0185, Family::Other, "HORI Split Pad Pro"),
    m(0x0f0d, 0x01aa, Family::SteamDeck, "HORI Wireless HORIPAD for Steam (receiver)"),
    m(0x0f0d, 0x01b1, Family::Xbox, "HORI Taiko Controller DX"),
    m(0x0f0d, 0x01bb, Family::Xbox, "HORI Fighting Commander for PC"),
    m(0x0f0d, 0x01be, Family::Xbox, "HORI Fighting Commander OCTA (PC)").drawing("horiOcta"),
    m(0x0f0d, 0x01c8, Family::Xbox, "HORI Fighting Commander OCTA Pro"),
    m(0x0f0d, 0x0200, Family::Other, "HORI Split Pad Fit"),
    m(0x0f0d, 0x0202, Family::Other, "HORI Horipad O for Nintendo Switch 2"),
    m(0x0f30, 0x0110, Family::Other, "Saitek P480 Rumble").layout(Art::Symmetric),
    m(0x0f30, 0x0112, Family::Other, "Saitek Dual Analog").layout(Art::Symmetric),
    m(0x1038, 0x1418, Family::Other, "SteelSeries Stratus XL"),
    m(0x1038, 0x1420, Family::Other, "SteelSeries Nimbus"),
    m(0x1038, 0xb360, Family::Other, "SteelSeries Nimbus or Stratus XL (Bluetooth)"),
    m(0x10f5, 0x018f, Family::SwitchPro, "Turtle Beach Rematch for Switch"),
    m(0x10f5, 0x7024, Family::Xbox, "Turtle Beach REACT-R"),
    m(0x10f5, 0x7070, Family::Xbox, "Turtle Beach Stealth Ultra").drawing("turtleBeachStealthUltra"),
    m(0x10f5, 0x7101, Family::Xbox, "Turtle Beach Stealth Pivot"),
    m(0x10f5, 0x7114, Family::Xbox, "Turtle Beach Rematch Core for Xbox"),
    m(0x10f5, 0x7116, Family::Xbox, "Turtle Beach Rematch Core for Xbox"),
    m(0x10f5, 0x7117, Family::Xbox, "Turtle Beach Afterglow Wave Wired for Xbox"),
    m(0x10f5, 0x7122, Family::Xbox, "Turtle Beach Rematch Core for Xbox"),
    m(0x11c1, 0x9101, Family::Xbox, "EasySMX ESM-9101"),
    m(0x11ff, 0x3341, Family::Ps2Adapter, "PS2 to USB adapter"),
    m(0x1292, 0x4643, Family::Other, "NES controller to USB adapter").layout(Art::Retro),
    m(0x1292, 0x4745, Family::Other, "Genesis and Atari controller to USB adapter").layout(Art::Retro),
    m(0x1292, 0x4e47, Family::Other, "NeoGeo X Arcade Stick").layout(Art::Retro),
    m(0x12bd, 0xd013, Family::Other, "Retrolink Sega Saturn Classic USB Controller").layout(Art::Retro),
    m(0x12bd, 0xd015, Family::Other, "Retrolink SNES Classic USB Controller").layout(Art::Retro),
    m(0x12bd, 0xe001, Family::Other, "Leadership USB PC gamepad").layout(Art::Symmetric),
    m(0x1532, 0x0a43, Family::Xbox, "Razer Wolverine V3 Tournament Edition (Xbox mode)").drawing("razerWolverineV3"),
    m(0x1532, 0x0a45, Family::Xbox, "Razer Wolverine V3 Tournament Edition").drawing("razerWolverineV3"),
    m(0x1532, 0x0a4c, Family::Xbox, "Razer Wolverine V3 Pro for Xbox").drawing("razerWolverineV3"),
    m(0x1532, 0x0a5a, Family::Xbox, "Razer Wolverine V3 Tournament Edition 8K PC").drawing("razerWolverineV3"),
    m(0x1532, 0x1025, Family::Xbox, "Razer Raiju V3 Pro").layout(Art::PlayStation),
    m(0x16c0, 0x05e1, Family::Other, "Ultimate Atari Fight Stick").layout(Art::Retro),
    m(0x1781, 0x057e, Family::Other, "Sega Saturn style USB Controller").layout(Art::Retro),
    // Nordic's vendor id, which Flydigi's Vader 2 and Apex 2 give over Bluetooth LE: SDL_GameControllerDB
    // names it after a Vader 2, and an Apex 2 owner's report came with the same ids (`ALIASES`).
    // Over Bluetooth the Apex 2 gives the Vader 2's ids and plain HID report.
    m(0x1915, 0x0040, Family::Flydigi, "Flydigi Vader 2 (Bluetooth)").aliases(&[(
        "flydigi-apex-2",
        "Flydigi",
        "Flydigi Apex 2",
        "flydigiApex2",
    )]),
    m(0x1949, 0x0402, Family::Other, "Redragon Ceres G812 or Ipega gamepad"),
    m(0x1a34, 0xf705, Family::GameCube, "HuiJia GameCube controller adapter").drawing("gamecube"),
    m(0x1b1c, 0x3a03, Family::Xbox, "SCUF Valor Pro"),
    m(0x1b1c, 0x3a0b, Family::Xbox, "SCUF Valor Pro"),
    m(0x1b1c, 0x3a17, Family::Other, "SCUF Valor Pro Wireless (Bluetooth)").shown("SCUF Valor Pro Wireless"),
    m(0x1b1c, 0x3a1b, Family::Xbox, "SCUF Valor Pro Wireless"),
    m(0x1b1c, 0x3a27, Family::DualSense, "SCUF Omega (PS5 mode wired)"),
    m(0x1b1c, 0x3a28, Family::Xbox, "SCUF Omega (PC mode wired)"),
    m(0x1b1c, 0x3a29, Family::DualSense, "SCUF Omega (PS5 mode with receiver)").receiver(),
    m(0x1b1c, 0x3a2a, Family::Xbox, "SCUF Omega (PC mode with receiver)"),
    m(0x1b1c, 0x3a39, Family::Xbox, "SCUF Valor Pro"),
    m(0x1c59, 0x0024, Family::Other, "THEC64 Joystick").layout(Art::Retro),
    m(0x1c59, 0x0026, Family::Other, "THEC64 Gamepad").layout(Art::Retro),
    m(0x1c5a, 0x0024, Family::Other, "Capcom Home Arcade (player 1)").layout(Art::Retro),
    m(0x1c5b, 0x0024, Family::Other, "Capcom Home Arcade (player 1)").layout(Art::Retro),
    m(0x1c5b, 0x0025, Family::Other, "Capcom Home Arcade (player 2)").layout(Art::Retro),
    m(0x1d57, 0x0020, Family::Other, "SNES controller to USB adapter").layout(Art::Retro),
    m(0x1d57, 0x0021, Family::Other, "NES controller to USB adapter").layout(Art::Retro),
    m(0x1d79, 0x0301, Family::Other, "Dual Box Wii Classic controller adapter").layout(Art::Retro),
    m(0x1dd8, 0x000b, Family::Other, "Buffalo BSGP1601 Gamepad").layout(Art::Symmetric),
    m(0x1dd8, 0x000e, Family::Other, "iBuffalo AC02 Arcade Joystick").drawing("arcadeStick").layout(Art::Retro),
    m(0x1dd8, 0x000f, Family::Other, "Buffalo BSGP1204 Gamepad").layout(Art::Symmetric),
    m(0x1dd8, 0x0010, Family::Other, "Buffalo BSGP1204P Gamepad").layout(Art::Symmetric),
    m(0x1f4f, 0x0008, Family::Other, "NeoGeo Mini Pad (PS3 mode)").layout(Art::Retro),
    m(0x20bc, 0x5127, Family::Xbox, "BEITONG Kunpeng 20/40"),
    m(0x20bc, 0x5128, Family::Xbox, "BEITONG Kunpeng 20"),
    m(0x20bc, 0x5130, Family::Xbox, "BEITONG Kunpeng 70"),
    m(0x20bc, 0x5145, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x5146, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x5159, Family::Xbox, "BEITONG Kunpeng 20"),
    m(0x20bc, 0x515b, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x515c, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x5162, Family::Xbox, "BEITONG Pangu"),
    m(0x20bc, 0x5169, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x516a, Family::Xbox, "BEITONG Kunpeng 40"),
    m(0x20bc, 0x5174, Family::Xbox, "BEITONG Kunpeng 70"),
    m(0x20bc, 0x5191, Family::Xbox, "BEITONG Kunpeng 20 Elite"),
    m(0x20bc, 0x5501, Family::Other, "NeoGeo Arcade Stick Pro").layout(Art::Retro),
    m(0x20bc, 0x5656, Family::Other, "GameSir T4w"),
    m(0x20bc, 0x9100, Family::Xbox, "EasySMX Controller"),
    m(0x20d6, 0x2002, Family::Xbox, "PowerA Wired Controller for Xbox Series").drawing("powerAXbox"),
    m(0x20d6, 0x2003, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2004, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2005, Family::Xbox, "PowerA Wired Controller for Xbox Series").drawing("powerAXbox"),
    m(0x20d6, 0x2006, Family::Xbox, "PowerA Wired Controller for Xbox Series").drawing("powerAXbox"),
    m(0x20d6, 0x200a, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x200b, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x200c, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x200d, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x200e, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x200f, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2011, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2012, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2015, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2016, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2017, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2018, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2019, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x201a, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2020, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2021, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2022, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2023, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2024, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2027, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x2035, Family::Xbox, "PowerA Wired Controller for Xbox Series").drawing("powerAXbox"),
    m(0x20d6, 0x2036, Family::Xbox, "PowerA Wired Controller for Xbox Series").drawing("powerAXbox"),
    m(0x20d6, 0x203c, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x2048, Family::Xbox, "PowerA Enhanced Wired Controller for Xbox Series X|S").drawing("powerAXbox"),
    m(0x20d6, 0x204a, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x204f, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x205c, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x205f, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x2061, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x2062, Family::Xbox, "PowerA Wired Controller for Xbox Series"),
    m(0x20d6, 0x2063, Family::Xbox, "PowerA Wired Controller for Xbox Series"),
    m(0x20d6, 0x2801, Family::Xbox, "PowerA Enhanced Wired for Xbox One"),
    m(0x20d6, 0x2802, Family::Xbox, "PowerA Wired for Xbox One"),
    m(0x20d6, 0x4002, Family::Xbox, "PowerA Spectra Infinity for Xbox Series"),
    m(0x20d6, 0x4004, Family::Xbox, "PowerA Fusion Pro 3"),
    m(0x20d6, 0x4005, Family::Xbox, "PowerA Advantage Wired Controller for Xbox Series"),
    m(0x20d6, 0x4007, Family::Xbox, "PowerA Fusion Pro 3"),
    m(0x20d6, 0x4014, Family::Xbox, "PowerA Fusion Pro Wireless"),
    m(0x20d6, 0x4023, Family::Other, "PowerA Battle Dragon Wireless"),
    m(0x20d6, 0x4024, Family::Xbox, "PowerA Battle Dragon Wireless"),
    m(0x20d6, 0x4026, Family::Xbox, "PowerA OPS Wireless Controller"),
    m(0x20d6, 0x4033, Family::Xbox, "PowerA OPS Pro Wireless Controller"),
    m(0x20d6, 0xa710, Family::Other, "Mayflash Magic NS adapter"),
    m(0x20d6, 0xa720, Family::SwitchPro, "PowerA Advantage for Switch 2"),
    m(0x22ba, 0x0107, Family::Ps2Adapter, "PS2 to USB adapter"),
    m(0x2345, 0x2104, Family::Xbox, "Machenike G5 Pro"),
    m(0x2345, 0xe015, Family::Other, "Mobapad Chitu HD"),
    m(0x2345, 0xe02f, Family::Xbox, "Machenike G5 Pro"),
    m(0x2345, 0xe062, Family::Xbox, "EasySMX D10 (dongle)"),
    m(0x2345, 0xe07a, Family::Xbox, "EasySMX X05 Pro"),
    m(0x2563, 0x0526, Family::Other, "Redragon Harrow G808 (Android mode, ShanWan)").drawing("redragonHarrow"),
    m(0x27f8, 0x0bbf, Family::Other, "Razer Kishi"),
    m(0x2836, 0x0001, Family::Other, "OUYA Game Controller"),
    m(0x289b, 0x0005, Family::Other, "raphnet Saturn controller adapter").layout(Art::Retro),
    m(0x289b, 0x0008, Family::Other, "raphnet Dreamcast controller adapter"),
    m(0x289b, 0x0043, Family::Other, "raphnet Saturn controller adapter v3").layout(Art::Retro),
    m(0x289b, 0x0080, Family::Other, "raphnet Wii Classic controller adapter").layout(Art::Retro),
    m(0x289b, 0x00d0, Family::Other, "raphnet Dreamcast controller adapter"),
    m(0x294b, 0x3004, Family::Xbox, "Snakebyte Gamepad for Xbox Series"),
    m(0x294b, 0x3101, Family::Xbox, "Snakebyte Gamepad Pro X"),
    m(0x2dc8, 0x1003, Family::EightBitDo, "8BitDo NES30 Arcade Stick").layout(Art::Retro),
    m(0x2dc8, 0x1080, Family::EightBitDo, "8BitDo NES30 Arcade Stick").layout(Art::Retro),
    m(0x2dc8, 0x2003, Family::EightBitDo, "8BitDo Ultimate C Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2007, Family::Other, "8BitDo Arcade Stick for Xbox").drawing("arcadeStick").layout(Art::Retro),
    m(0x2dc8, 0x200a, Family::EightBitDo, "8BitDo M30 Wired for Xbox").layout(Art::Retro).hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x200b, Family::EightBitDo, "8BitDo Ultimate Mobile Gaming Controller"),
    m(0x2dc8, 0x2015, Family::EightBitDo, "8BitDo Ultimate Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2019, Family::EightBitDo, "8BitDo Ultimate Mini Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x201b, Family::EightBitDo, "8BitDo Ultimate 3-mode for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2025, Family::EightBitDo, "8BitDo Ultimate C Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2027, Family::EightBitDo, "8BitDo Ultimate C Wired for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2030, Family::EightBitDo, "8BitDo Ultimate 3-mode for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2dc8, 0x2069, Family::Xbox, "8BitDo Ultimate 3C+ (dongle)"),
    m(0x2dc8, 0x2810, Family::EightBitDo, "8BitDo FC30").layout(Art::Retro),
    m(0x2dc8, 0x2820, Family::EightBitDo, "8BitDo NES30").layout(Art::Retro),
    m(0x2dc8, 0x2830, Family::EightBitDo, "8BitDo SFC30").layout(Art::Retro),
    m(0x2dc8, 0x2840, Family::EightBitDo, "8BitDo SNES30").layout(Art::Retro),
    m(0x2dc8, 0x3000, Family::EightBitDo, "8BitDo SN30 (wireless)").layout(Art::Retro),
    m(0x2dc8, 0x3001, Family::EightBitDo, "8BitDo SF30 (wireless)").layout(Art::Retro),
    m(0x2dc8, 0x3004, Family::EightBitDo, "8BitDo 64 Controller (2.4G)").drawing("n64"),
    m(0x2dc8, 0x3010, Family::EightBitDoPro2, "8BitDo Pro 2 Wired Controller"),
    m(0x2dc8, 0x301a, Family::EightBitDoUltimate2C, "8BitDo Ultimate 2C (Bluetooth)"),
    m(0x2dc8, 0x301e, Family::EightBitDo, "8BitDo Ultimate Mobile Gaming Controller"),
    m(0x2dc8, 0x3024, Family::Xbox, "8BitDo Ultimate 3E for Xbox (dongle)"),
    m(0x2dc8, 0x3101, Family::EightBitDo, "8BitDo Retro Receiver (SNES)").layout(Art::Retro),
    m(0x2dc8, 0x3102, Family::EightBitDo, "8BitDo Retro Receiver (NES)").layout(Art::Retro),
    m(0x2dc8, 0x3103, Family::EightBitDo, "8BitDo Retro Receiver (Genesis)").drawing("megadrive6b").layout(Art::Retro),
    m(0x2dc8, 0x3104, Family::EightBitDo, "8BitDo Retro Receiver (PlayStation)"),
    m(0x2dc8, 0x3207, Family::Other, "8BitDo Arcade Stick (receiver)").drawing("arcadeStick").layout(Art::Retro),
    m(0x2dc8, 0x3830, Family::EightBitDo, "8BitDo N64 Gamepad"),
    m(0x2dc8, 0x5001, Family::EightBitDo, "8BitDo M30 Modkit").layout(Art::Retro),
    m(0x2dc8, 0x5101, Family::EightBitDo, "8BitDo M30 Modkit").layout(Art::Retro),
    m(0x2dc8, 0x6007, Family::EightBitDoUltimate, "8BitDo Ultimate Wireless Controller"),
    m(0x2dc8, 0x600a, Family::EightBitDoFour, "8BitDo Pro 3 (Bluetooth adapter)").drawing("bitdoPro3").layout(Art::Symmetric),
    m(0x2dc8, 0x600b, Family::Other, "8BitDo Arcade Controller").layout(Art::Retro),
    m(0x2dc8, 0x600c, Family::Other, "8BitDo Arcade Controller (adapter)").layout(Art::Retro),
    m(0x2dc8, 0x600d, Family::EightBitDoFour, "8BitDo Pro 3 (charging dock)").drawing("bitdoPro3").layout(Art::Symmetric),
    m(0x2dc8, 0x600f, Family::EightBitDoFour, "8BitDo Ultimate 2 Bluetooth Controller"),
    m(0x2dc8, 0x6011, Family::EightBitDoFour, "8BitDo Ultimate 2 Bluetooth (adapter)"),
    m(0x2dc8, 0x6013, Family::EightBitDoFour, "8BitDo Ultimate 2 Wireless (adapter)").shown("8BitDo Ultimate 2 Wireless"),
    m(0x2dc8, 0x6103, Family::EightBitDoPro2, "8BitDo Pro 2"),
    m(0x2dc8, 0x9001, Family::EightBitDo, "8BitDo NES30 Pro").layout(Art::Symmetric),
    m(0x2dc8, 0x9002, Family::EightBitDo, "8BitDo N64 Gamepad"),
    m(0x2dc8, 0x901a, Family::Other, "8BitDo Arcade Stick").drawing("arcadeStick").layout(Art::Retro),
    m(0x2dc8, 0x901b, Family::EightBitDo, "8BitDo Ultimate 3-mode for Xbox").hint(Hint::EightBitDoForXbox),
    m(0x2e24, 0x0424, Family::Xbox, "Hyperkin DuchesS"),
    m(0x2e24, 0x072e, Family::Xbox, "Hyperkin Xenon"),
    m(0x2e24, 0x0bff, Family::Other, "Hyperkin N64 controller adapter"),
    m(0x2e24, 0x1124, Family::Xbox, "Hyperkin Competitor for Xbox"),
    m(0x2e24, 0x1128, Family::Other, "Hyperkin Competitor").layout(Art::Retro),
    m(0x2e24, 0x1618, Family::Xbox, "Hyperkin Duke"),
    m(0x2e24, 0x200a, Family::Other, "Hyperkin Scout Premium (SNES style)").layout(Art::Retro),
    m(0x2e24, 0x200b, Family::Other, "Hyperkin Admiral Premium (N64 style)"),
    m(0x2e24, 0x386a, Family::Other, "Hyperkin Trooper 2").layout(Art::Retro),
    m(0x2e24, 0x486a, Family::Other, "Hyperkin RetroN Sq Controller").layout(Art::Retro),
    m(0x2e95, 0x434b, Family::Other, "SCUF Envision"),
    m(0x2e95, 0x434d, Family::Other, "SCUF Envision Pro"),
    m(0x2e95, 0x434e, Family::Other, "SCUF Envision"),
    m(0x2f24, 0x0091, Family::Xbox, "EasySMX ESM-9101"),
    m(0x2f24, 0x00b7, Family::Xbox, "EasySMX X05 / X10 (Game for Windows)"),
    m(0x2f24, 0x00f4, Family::Other, "Mayflash N64 controller adapter MF103"),
    m(0x2f24, 0x00f5, Family::Other, "Mayflash N64 controller adapter MF103"),
    m(0x2f24, 0x200a, Family::Other, "Hyperkin Scout").layout(Art::Retro),
    m(0x3250, 0x1001, Family::Other, "Atari VCS Classic Joystick").layout(Art::Retro),
    m(0x3250, 0x1002, Family::Other, "Atari VCS Modern Controller").drawing("atariVcs"),
    m(0x3285, 0x0305, Family::Other, "Nacon MG-X Pro"),
    m(0x3285, 0x0634, Family::Xbox, "Nacon Revolution X"),
    m(0x3285, 0x0661, Family::Other, "Nacon Revolution 5 Pro (PC mode)").drawing("naconRev5Pro").layout(Art::PlayStation),
    m(0x3285, 0x0689, Family::Xbox, "Nacon Revolution X Unlimited"),
    m(0x3285, 0x0c03, Family::Other, "Nacon GC-100"),
    m(0x3537, 0x0575, Family::Xbox, "GameSir Cyclone 2").drawing("gamesirCyclone"),
    m(0x3537, 0x1001, Family::Xbox, "GameSir G7 for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1003, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x1007, Family::Xbox, "GameSir receiver"),
    m(0x3537, 0x100a, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x100b, Family::Xbox, "GameSir Cyclone 2").drawing("gamesirCyclone"),
    m(0x3537, 0x100e, Family::Xbox, "GameSir Super Nova").drawing("gamesirSuperNova"),
    m(0x3537, 0x1012, Family::Xbox, "GameSir Kaleid (K1) for Xbox"),
    m(0x3537, 0x1014, Family::Xbox, "GameSir T4 Cyclone"),
    m(0x3537, 0x1022, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x1023, Family::Xbox, "GameSir Cyclone Pro"),
    m(0x3537, 0x1032, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x1033, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x1035, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x103c, Family::Xbox, "GameSir Tarantula 8K").drawing("gamesirTarantula").layout(Art::PlayStation),
    m(0x3537, 0x103d, Family::Xbox, "GameSir Tarantula Pro 8K").drawing("gamesirTarantula").layout(Art::PlayStation),
    m(0x3537, 0x1040, Family::Xbox, "GameSir Nova Lite (Xbox mode)").drawing("gamesirNova"),
    m(0x3537, 0x1041, Family::Xbox, "GameSir Nova Lite").drawing("gamesirNova"),
    m(0x3537, 0x1046, Family::Other, "Anbernic RG P01"),
    m(0x3537, 0x1050, Family::Xbox, "GameSir Tarantula Pro").drawing("gamesirTarantula").layout(Art::PlayStation),
    m(0x3537, 0x1053, Family::Xbox, "GameSir Cyclone 2").drawing("gamesirCyclone"),
    m(0x3537, 0x1056, Family::Xbox, "GameSir T7 for Xbox"),
    m(0x3537, 0x1058, Family::Xbox, "GameSir Kaleid (K1)"),
    m(0x3537, 0x105d, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x105e, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x1065, Family::Xbox, "GameSir G7 HE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1071, Family::Xbox, "GameSir G7 SE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1073, Family::Xbox, "GameSir G7 SE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1075, Family::Xbox, "GameSir G7 SE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1079, Family::Xbox, "GameSir G7 HE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x107f, Family::Xbox, "GameSir T7 for Xbox"),
    m(0x3537, 0x1082, Family::Xbox, "GameSir G7 HE for Xbox").drawing("gamesirG7"),
    m(0x3537, 0x1086, Family::Xbox, "GameSir Kaleid (K1) for Xbox"),
    m(0x3537, 0x1093, Family::Xbox, "GameSir Tegenaria Lite"),
    m(0x3537, 0x1094, Family::Xbox, "GameSir Tegenaria Lite (T3 Lite)"),
    m(0x3537, 0x1095, Family::Xbox, "GameSir T7 for Xbox"),
    m(0x3537, 0x1096, Family::Xbox, "GameSir Kaleid Flux for Xbox"),
    m(0x3537, 0x1097, Family::Xbox, "GameSir Kaleid Flux"),
    m(0x3537, 0x1098, Family::Xbox, "GameSir Nova 2 Lite").drawing("gamesirNova"),
    m(0x3537, 0x109b, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x109c, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x10a0, Family::Xbox, "GameSir G7 SE / G7 HE").drawing("gamesirG7"),
    m(0x3537, 0x10a7, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x10a8, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x10b7, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x10b8, Family::Xbox, "GameSir G7 Pro (8K mode)").drawing("gamesirG7Pro"),
    m(0x3537, 0x10b9, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x10ba, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x10bb, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x10c5, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x10c6, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x10c7, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x10c8, Family::Xbox, "GameSir G7 Pro 8K").drawing("gamesirG7Pro"),
    m(0x3537, 0x1104, Family::Xbox, "GameSir X4A for Xbox"),
    m(0x3537, 0x1116, Family::Other, "GameSir X5 Lite (phone controller)"),
    m(0x3537, 0x6700, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x3537, 0x6701, Family::Xbox, "GameSir G7 Pro").drawing("gamesirG7Pro"),
    m(0x37d7, 0x2414, Family::Flydigi, "Flydigi Direwolf 4").drawing("flydigiDirewolf4"),
    m(0x37d7, 0x2601, Family::Flydigi, "Flydigi Direwolf 4").drawing("flydigiDirewolf4"),
    // Wired only and licensed for Xbox: it speaks GIP, so Windows reads it through XInput, which
    // carries neither its ids (it shows up as 045e:02ff) nor its extra buttons.
    m(0x37d7, 0x2801, Family::Xbox, "Flydigi Vader 5S"),
    m(0x37d7, 0x2815, Family::Xbox, "Flydigi Vader 5S Pro").drawing("flydigiVader"),
    m(0x4131, 0x3519, Family::Xbox, "LeadJoy Xeno Pro and Xeno Plus").drawing("leadjoyXenoPro"),
    m(0x413d, 0x2106, Family::Xbox, "BIGBIG WON gamepad (ArmorX Pro, Blitz 2)"),
    // Made for the Switch 2, with Nintendo's letters; on a PC's cable it is an XInput pad named
    // "Controller". From its owner's report.
    m(0x413d, 0x2131, Family::SwitchPro, "Deltaco GAM-198"),
    m(0xf000, 0x0003, Family::Other, "retroUSB SNES RetroPad").layout(Art::Retro),
    m(0xf000, 0x0008, Family::Other, "retroUSB Genesis RetroPort").layout(Art::Retro),
    m(0xf000, 0x00f1, Family::Other, "retroUSB SNES RetroPort").layout(Art::Retro),
    // End of the research rows.
];

#[cfg(test)]
mod tests {
    #[test]
    fn a_controller_without_ids_is_known_by_its_name() {
        assert_eq!(super::ids_by_name("8BitDo Ultimate 2C Wireless"), Some((0x2dc8, 0x301b)));
        assert_eq!(super::ids_by_name("8BitDo Ultimate 2C Wireless Controller"), None);
        let names: Vec<&str> = super::MODELS.iter().filter_map(|m| m.without_ids).collect();
        assert!(names.iter().all(|n| names.iter().filter(|o| o == &n).count() == 1), "{names:?}");
    }

    #[test]
    fn display_names() {
        assert_eq!(super::display_name(0x054c, 0x09cc, "PS4 Controller"), "DualShock 4");
        assert_eq!(super::display_name(0x2dc8, 0x6012, "8Bitdo Ultimate 2 Wireless Controller"), "8BitDo Ultimate 2 Wireless");
        assert_eq!(super::display_name(0x2dc8, 0x6009, "8Bitdo Pro 3"), "8BitDo Pro 3");
        assert_eq!(super::display_name(0x054c, 0x0ce6, "DualSense Wireless Controller"), "DualSense Wireless Controller");
    }

    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<(u16, u16)> = MODELS.iter().map(|m| (m.vendor(), m.product())).collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
        assert!(before > 300);
    }

    #[test]
    fn known_models() {
        assert_eq!(lookup(0x2DC8, 0x6012).map(|r| r.2), Some(Family::EightBitDoFour));
        assert_eq!(lookup(0x054C, 0x0DF2).map(|r| r.2), Some(Family::DualSenseEdge));
        assert_eq!(lookup(0x054C, 0x0268).map(|r| r.2), Some(Family::DualShock3));
        assert_eq!(lookup(0x0815, 0x0005).map(|r| r.2), Some(Family::Ps2Adapter));
        assert_eq!(lookup(0x2563, 0x0555).map(|r| r.2), Some(Family::Ps2Adapter));
        assert_eq!(drawing(0x046d, 0xc215), Some("logitechExtreme3d"));
        assert!(MODELS.iter().all(|m| !m.name().is_empty() && m.name().len() < 80));
    }

    #[test]
    fn layouts() {
        assert_eq!(layout(0x054c, 0x0cda), Some(Art::Retro), "PlayStation Classic: no sticks");
        assert_eq!(crate::extras::art(Family::Other, 0x0583, 0x2060), Art::Retro);
    }

    #[test]
    fn models_told_apart_share_known_ids() {
        assert!(told_apart().all(|t| lookup(t.0, t.1).is_some_and(|r| r.3 != t.3)));
        assert_eq!(told_apart().count(), 1);
    }

    #[test]
    fn aliases_are_of_known_models() {
        assert!(ALIASES.iter().all(|a| lookup(a.0, a.1).is_some() && !a.2.is_empty() && a.4.len() < 80));
        assert_eq!(alias(0x057e, 0x2009, Some("onikuma-c1")).map(|a| a.4), Some("Onikuma C1"));
        assert_eq!(alias(0x057e, 0x2009, Some("leadjoy-xeno-pro")).map(|a| a.5), Some("leadjoyXenoPro"));
        assert_eq!(aliases(0x057e, 0x2009).count(), 2);
        assert_eq!(alias(0x2dc8, 0x3106, Some("8bitdo-ultimate-bluetooth")).map(|a| a.5), Some("ultimateBluetooth"));
        assert!(alias(0x057e, 0x2009, Some("gone")).is_none() && alias(0x057e, 0x2009, None).is_none());
        assert!(alias(0x054c, 0x05c4, Some("onikuma-c1")).is_none(), "a key only counts for its own ids");
        let keys: Vec<&str> = ALIASES.iter().map(|a| a.2).collect();
        assert_eq!(keys, ["onikuma-c1", "leadjoy-xeno-pro", "8bitdo-ultimate-bluetooth", "flydigi-apex-2"], "in the table's order");
    }

    #[test]
    fn receivers_and_twins() {
        assert!(is_receiver(0x054C, 0x0BA0) && is_receiver(0x045E, 0x0719));
        assert!(!is_receiver(0x054C, 0x05C4));
        assert_eq!(LISTED_TWICE, [(0x04B4, 0x2411)]);
        assert_eq!(DRAWINGS.len(), MODELS.iter().filter(|m| m.drawing.is_some()).count());
        assert!(DRAWINGS.iter().all(|d| !d.2.is_empty()));
    }

    /// `scripts/models/sources.json` says where the research rows come from, with their family and
    /// shape as researched: the table is where they live, and the two must not drift apart.
    #[test]
    fn sources_agree_with_the_table() {
        let sources: serde_json::Value = serde_json::from_str(include_str!("../../../scripts/models/sources.json")).unwrap();
        let rows: Vec<&serde_json::Value> = sources["rows"].as_array().unwrap().iter().filter(|r| r.get("family").is_some()).collect();
        assert!(rows.len() > 300);
        for r in rows {
            let id = r["id"].as_str().unwrap();
            let (v, p) = id.split_once(':').unwrap();
            let (v, p) = (u16::from_str_radix(v, 16).unwrap(), u16::from_str_radix(p, 16).unwrap());
            let m = model(v, p).unwrap_or_else(|| panic!("{id} is in sources.json but not in the table"));
            assert_eq!(format!("{:?}", m.family()), r["family"].as_str().unwrap(), "{id}");
            assert_eq!(m.layout.map(|a| format!("{a:?}")).as_deref(), r["layout"].as_str(), "{id}");
        }
    }

    #[test]
    fn generic_names() {
        assert!(is_generic_name("XInput Controller #1"));
        assert!(is_generic_name("Twin USB Joystick"));
        assert!(!is_generic_name("DualSense Wireless Controller"));
    }
}
