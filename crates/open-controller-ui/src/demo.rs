//! `--demo`: the window filled with example controllers, for screenshots and for working on
//! the interface without hardware. Only the view is faked; the engine runs as usual.

use open_controller_core::binding::{Action, Buttons, Chord, Step, XboxButton, modifier};
use open_controller_core::device::{Brand, Form, Link, Power};
use open_controller_core::extras::{self, Family, Features};
use open_controller_core::mapping::{PadState, RawInput, axis, button};
use open_controller_core::models;
use open_controller_core::profile::{DpadStick, Edit, Gyro, GyroMode, Output, Pressure, Profiles};
use open_controller_core::rings::{Lights, PER_STICK, Rings};
use open_controller_core::unlisted::Unlisted;
use open_controller_core::{Driver, PadKey, PadView, Role, Snapshot};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn input(buttons: &[u32], axes: [i16; axis::COUNT]) -> PadState {
    PadState { buttons: buttons.iter().fold(0, |b, &i| b | 1 << i), axes, ..PadState::default() }
}

pub(crate) fn pad(key: PadKey, name: &str, brand: Brand, family: Family, (vendor, product): (u16, u16)) -> PadView {
    PadView {
        microphone_muted: None,
        lab_status: Default::default(),
        key,
        name: name.into(),
        brand,
        links: vec![Link::Usb],
        power: Power::Unknown,
        role: Role::Unmapped,
        hidden: true,
        input: PadState::default(),
        gyro: None,
        aim: (0, 0),
        gyro_on: false,
        can_power_off: false,
        vendor,
        product,
        family,
        art: extras::art(family, vendor, product),
        form: Form::Gamepad,
        raw: None,
        extras: Vec::new(),
        features: Features::default(),
        hint: None,
        store: Some(format!("demo:{vendor:04x}:{product:04x}")),
        name_store: None,
        profiles: Profiles::default(),
        in_use: 0,
        guid: format!("03000000{:02x}{:02x}0000{:02x}{:02x}000000000000", vendor & 0xff, vendor >> 8, product & 0xff, product >> 8),
        own_mapping: false,
        rings: None,
        listed_mapping: false,
    }
}

/// Profiles the example 8BitDo starts with, before anything is changed in the window.
fn eightbitdo_profiles() -> Profiles {
    let mut p = Profiles::default();
    p.apply(Edit::Bind { button: extras::LEFT_PADDLE2, action: Some(Action::Xbox(XboxButton::A)) });
    p.apply(Edit::Bind {
        button: extras::RIGHT_PADDLE2,
        action: Some(Action::Keys(Chord { mods: modifier::CTRL | modifier::SHIFT, key: 0x4D })),
    });
    p.apply(Edit::Bind {
        button: extras::RIGHT_PADDLE1,
        action: Some(Action::Macro(vec![
            Step::Keys(Chord { mods: 0, key: 0x31 }),
            Step::Wait(80),
            Step::Keys(Chord { mods: 0, key: 0x52 }),
        ])),
    });
    p.apply(Edit::Add("Racing".into()));
    p.apply(Edit::Select(0));
    p
}

/// Two controllers off the list, for `OPEN_CONTROLLER_DEMO_HIDDEN`.
pub fn unlisted() -> Unlisted {
    let mut u = Unlisted::default();
    if std::env::var_os("OPEN_CONTROLLER_DEMO_HIDDEN").is_some() {
        for key in ["model:054c:0df2", "model:045e:0b13"] {
            u.set(key.into(), true);
        }
    }
    u
}

pub fn snapshot(real: &Snapshot, edits: &HashMap<String, Profiles>, swaps: &[(PadKey, PadKey)], mapped: &[String]) -> Snapshot {
    let mut eightbitdo = pad(PadKey::Slot(1), "8BitDo Ultimate 2 Wireless", Brand::EightBitDo, Family::EightBitDoFour, (0x2DC8, 0x6012));
    eightbitdo.links = vec![Link::Dongle];
    eightbitdo.power = Power::Battery(Some(80));
    eightbitdo.role = Role::Virtual { player: Some(0) };
    eightbitdo.input = input(&[button::SOUTH, extras::LEFT_PADDLE1 as u32], [-9000, -14000, 2000, 0, 0, 30000]);
    eightbitdo.extras = vec![extras::LEFT_PADDLE1, extras::RIGHT_PADDLE1, extras::LEFT_PADDLE2, extras::RIGHT_PADDLE2];
    eightbitdo.features = Features { motion: true, rumble: true, ..Features::default() };
    eightbitdo.profiles = eightbitdo_profiles();
    let mut lights =
        Lights { reactive: [[255, 60, 0], [0, 90, 255]], fire: [[255, 80, 0], [60, 0, 90]], fire_speed: 7, ..Lights::default() };
    for (i, c) in lights.fixed.iter_mut().enumerate() {
        *c = crate::palette::hsv_to_rgb([(i % PER_STICK) as f32 / PER_STICK as f32, 1., 1.]);
    }
    eightbitdo.rings = Some(Rings { lights, refused: false, set: 0, kept: [true, true, false], changing: false });

    let mut edge = pad(PadKey::Slot(2), "Flydigi Vader 4 Pro", Brand::Other, Family::Flydigi, (0x37D7, 0x2401));
    edge.links = vec![Link::Dongle];
    edge.power = Power::Charging(Some(45));
    edge.role = Role::Virtual { player: Some(1) };
    edge.input = input(&[button::DPAD_LEFT, button::RIGHT_SHOULDER], [0, 0, 16000, 12000, 12000, 0]);
    edge.extras = vec![
        extras::RIGHT_PADDLE1,
        extras::LEFT_PADDLE1,
        extras::RIGHT_PADDLE2,
        extras::LEFT_PADDLE2,
        extras::MISC2,
        extras::MISC3,
        extras::MISC4,
        extras::MISC5,
    ];
    edge.features = Features { motion: true, rumble: true, ..Features::default() };
    edge.profiles.apply(Edit::Gyro(Gyro { mode: GyroMode::Aiming, sensitivity: 150, ..Gyro::default() }));
    edge.profiles
        .apply(Edit::Bind { button: extras::LEFT_PADDLE1, action: Some(Action::Combo(Buttons::of(&[XboxButton::A, XboxButton::B]))) });
    edge.profiles.apply(Edit::Bind {
        button: extras::RIGHT_PADDLE1,
        action: Some(Action::Macro(vec![
            Step::Xbox(Buttons::of(&[XboxButton::Down])),
            Step::Xbox(Buttons::of(&[XboxButton::Right])),
            Step::Wait(40),
            Step::Xbox(Buttons::of(&[XboxButton::X, XboxButton::RightBumper])),
            Step::Keys(Chord { mods: 0, key: 0x46 }),
        ])),
    });

    let mut switch = pad(PadKey::Slot(3), "Nintendo Switch Pro Controller", Brand::Nintendo, Family::SwitchPro, (0x057E, 0x2009));
    switch.links = vec![Link::Usb, Link::Bluetooth];
    switch.power = Power::Charging(Some(90));
    switch.role = Role::Virtual { player: Some(2) };
    switch.extras = vec![extras::MISC1];
    switch.features = Features { motion: true, rumble: true, player_lights: true, ..Features::default() };
    switch.profiles.apply(Edit::Letters(true));
    switch.profiles.apply(Edit::Bind { button: button::BACK as u8, action: Some(Action::Keys(Chord { mods: 0, key: 0x4D })) });

    let mut joycons = pad(PadKey::Slot(5), "Joy-Con (L/R)", Brand::Nintendo, Family::JoyCons, (0x057E, 0x2008));
    joycons.links = vec![Link::Bluetooth];
    joycons.power = Power::Battery(Some(60));
    // XInput has four slots, all taken: the Joy-Con are a fifth controller.
    joycons.role = Role::Virtual { player: None };
    joycons.extras = vec![extras::LEFT_PADDLE1, extras::RIGHT_PADDLE1, extras::LEFT_PADDLE2, extras::RIGHT_PADDLE2, extras::MISC1];
    joycons.features = Features { motion: true, rumble: true, player_lights: true, ..Features::default() };

    let mut xbox = pad(PadKey::Device(7), "Xbox Series X Controller", Brand::Xbox, Family::Xbox, (0x045E, 0x0B13));
    xbox.links = vec![Link::Wireless];
    xbox.power = Power::Battery(Some(12));
    xbox.role = Role::Native { player: Some(3) };
    xbox.store = None;
    xbox.name_store = Some("model:045e:0b13".into());
    xbox.hidden = false;
    xbox.features = Features { rumble: true, ..Features::default() };

    // Kept native for a game that knows it, its settings shared by every Edge (no serial over USB).
    let mut native =
        pad(PadKey::Slot(6), "DualSense Edge Wireless Controller", Brand::PlayStation, Family::DualSenseEdge, (0x054C, 0x0DF2));
    native.power = Power::Charging(Some(70));
    native.role = Role::KeptNative;
    native.extras = vec![extras::LEFT_PADDLE1, extras::RIGHT_PADDLE1, extras::MISC1, extras::TOUCHPAD];
    native.features = Features {
        touchpad: true,
        motion: true,
        rumble: true,
        trigger_rumble: true,
        light_bar: true,
        player_lights: true,
        ..Features::default()
    };
    native.store = Some("model:054c:0df2".into());
    native.profiles.apply(Edit::Native(true));

    let mut ds4 = pad(PadKey::Slot(4), "DualShock 4", Brand::PlayStation, Family::DualShock4, (0x054C, 0x09CC));
    ds4.links = vec![Link::Dongle];
    ds4.role = Role::Waiting { player: None, remaining: Duration::from_secs(9) };
    ds4.extras = vec![extras::TOUCHPAD, extras::TOUCH_LEFT, extras::TOUCH_RIGHT, extras::TOUCH_TWO];
    ds4.features = Features { touchpad: true, motion: true, rumble: true, light_bar: true, ..Features::default() };

    // Behind DsHidMini, shown to games as a DualShock 4 for its motion, Cross half pressed and
    // moving the right trigger.
    let mut ds3 = pad(PadKey::Slot(8), "DualShock 3", Brand::PlayStation, Family::DualShock3, (0x054C, 0x0268));
    ds3.role = Role::Virtual { player: None };
    ds3.power = Power::Charging(Some(80));
    ds3.input = input(&[button::SOUTH], [0, 0, -6000, 0, 0, 0]);
    ds3.input.pressure[0] = 128;
    ds3.gyro = Some([0.12, -0.4, 0.]);
    ds3.features = Features { motion: true, rumble: true, pressure: true, sixaxis: true, ..Features::default() };
    ds3.profiles.apply(Edit::Output(Output::DualShock4));
    ds3.profiles.apply(Edit::Pressure(Pressure { right_trigger: Some(button::SOUTH as u8), dpad: DpadStick::Left, ..Pressure::default() }));

    let mut pads = vec![eightbitdo, edge, switch, native, joycons, xbox, ds4, ds3];
    // Flight sticks only when asked for, so the screenshots stay as they are.
    if std::env::var_os("OPEN_CONTROLLER_DEMO_STICKS").is_some() {
        pads.extend(flight_sticks());
        pads.push(twin_shock(mapped));
        pads.push(wheel());
        pads.push(apex2());
        pads.push(apex4());
    }
    if std::env::var_os("OPEN_CONTROLLER_DEMO_HINTS").is_some() {
        pads.extend(xinput_pads());
    }
    for p in &mut pads {
        if let Some(edited) = p.store.as_ref().and_then(|k| edits.get(k)) {
            p.profiles = edited.clone();
        }
        // As the engine does: a name given in the window, kept with or without profiles.
        if let Some(name) = p.store.as_ref().or(p.name_store.as_ref()).and_then(|k| edits.get(k)).and_then(|e| e.name.clone()) {
            p.name = name;
        }
        p.in_use = p.profiles.active;
        // As the engine does: no virtual controller while it is kept native, one again after.
        match (p.profiles.keeps_native(p.form, "", &[]), &p.role) {
            (true, _) if matches!(p.key, PadKey::Slot(_)) => (p.role, p.hidden) = (Role::KeptNative, false),
            (false, Role::KeptNative) => (p.role, p.hidden) = (Role::Virtual { player: None }, true),
            _ => {}
        }
        // And by the name of the model chosen for it.
        if let Some(a) = models::alias(p.vendor, p.product, p.profiles.model.as_deref()) {
            p.name = a.4.into();
        }
    }
    // Players traded in the window, as the engine would.
    for &(a, b) in swaps {
        let (ia, ib) = (pads.iter().position(|p| p.key == a), pads.iter().position(|p| p.key == b));
        if let (Some(ia), Some(ib)) = (ia, ib) {
            let role = pads[ia].role.clone();
            pads[ia].role = pads[ib].role.clone();
            pads[ib].role = role;
        }
    }
    // Without the virtual controller driver, as the engine does: no controller gets one.
    let no_bus = std::env::var_os("OPEN_CONTROLLER_DEMO_NO_BUS").is_some();
    if no_bus {
        for p in &mut pads {
            if matches!(p.role, Role::Virtual { .. } | Role::Waiting { .. }) {
                (p.role, p.hidden) = (Role::Unavailable, false);
            }
        }
    }
    pads.sort_by_key(|p| match p.role {
        Role::Virtual { player: Some(n) } | Role::Waiting { player: Some(n), .. } | Role::Native { player: Some(n) } => u32::from(n),
        _ => 100,
    });
    // The first screen with nothing connected.
    if std::env::var_os("OPEN_CONTROLLER_DEMO_EMPTY").is_some() {
        pads.clear();
    }
    // For screenshots: every controller at rest, nothing pressed, moved or touched.
    if std::env::var_os("OPEN_CONTROLLER_DEMO_REST").is_some() {
        for p in &mut pads {
            p.input = PadState::default();
            p.gyro = None;
            p.aim = (0, 0);
            p.raw = p.raw.take().map(|_| RawInput::default());
        }
    }
    Snapshot {
        pads,
        vigem: if no_bus { Driver::Missing } else { Driver::Ready { version: Some("1.22.0".into()) } },
        hidhide: Driver::Ready { version: None },
        hiding: true,
        sdl_version: real.sdl_version.clone(),
        sdl_error: None,
        running: real.running,
        foreground: String::new(),
        ..Snapshot::default()
    }
}

/// A Logitech Extreme 3D Pro, left to flight games as it starts, leant forward and to the left,
/// twisted and with the throttle halfway; and a flight stick SDL has no layout for, its trigger
/// held.
fn flight_sticks() -> [PadView; 2] {
    let mut e3d = pad(PadKey::Slot(9), "Logitech Extreme 3D Pro", Brand::Other, Family::Other, (0x046D, 0xC215));
    e3d.form = Form::FlightStick;
    e3d.role = Role::KeptNative;
    e3d.hidden = false;
    e3d.store = Some("model:046d:c215".into());
    e3d.extras = vec![extras::MISC1];
    e3d.input = input(&[button::SOUTH, button::DPAD_UP], [-14000, -20000, 18000, 0, 0, 16000]);

    let mut t16000 = pad(PadKey::Device(10), "T.16000M", Brand::Other, Family::Other, (0x044F, 0xB10A));
    t16000.form = Form::FlightStick;
    t16000.hidden = false;
    t16000.store = None;
    t16000.raw = Some(RawInput { buttons: 1, axes: vec![1200, -8000, 300, 32767], hats: vec![0], ..Default::default() });
    [e3d, t16000]
}

/// Two pads read through XInput, each with a hint of its own: an 8BitDo with its switch on X, and
/// a Flydigi on its receiver in its 360 mode, told by its name.
fn xinput_pads() -> [PadView; 2] {
    let mut eightbitdo = pad(PadKey::Device(13), "8BitDo Ultimate 2.4G", Brand::EightBitDo, Family::Xbox, (0x2DC8, 0x3106));
    eightbitdo.links = vec![Link::Dongle];
    eightbitdo.role = Role::Native { player: None };
    eightbitdo.hidden = false;
    eightbitdo.store = None;
    eightbitdo.name_store = Some("model:2dc8:3106".into());
    eightbitdo.hint = extras::hint(0x2DC8, 0x3106, Family::Xbox);

    let mut flydigi = pad(PadKey::Device(14), "Controller (Flydigi 2.4G x360)", Brand::Other, Family::Xbox, (0x045E, 0x028E));
    flydigi.power = Power::Wired;
    flydigi.role = Role::Native { player: None };
    flydigi.hidden = false;
    flydigi.store = None;
    flydigi.name_store = Some("model:045e:028e".into());
    flydigi.features = Features { rumble: true, ..Features::default() };
    flydigi.hint = extras::name_hint(&flydigi.name, true);
    [eightbitdo, flydigi]
}

/// A Logitech G29, left to racing games as it starts, turned a quarter to the right with the
/// throttle most of the way down and R2 held.
fn wheel() -> PadView {
    let mut g29 = pad(PadKey::Slot(12), "Logitech G29 Driving Force", Brand::Other, Family::Other, (0x046D, 0xC24F));
    g29.form = Form::Wheel;
    g29.role = Role::KeptNative;
    g29.hidden = false;
    g29.store = Some("model:046d:c24f".into());
    g29.extras = vec![extras::MISC2, extras::MISC3, extras::MISC4, extras::MISC5, extras::MISC6];
    g29.input = input(&[u32::from(extras::MISC2)], [6554, 0, 0, 0, 0, 24000]);
    g29
}

/// A Flydigi Apex 2, wired in its Android mode, with the left trigger and C held: both read from
/// its own report, as SDL reads neither.
/// A Flydigi Apex 4, whose triggers push back: the Lab's trigger effects drive them.
fn apex4() -> PadView {
    let mut p = pad(PadKey::Slot(14), "Flydigi Apex 4", Brand::Other, Family::Flydigi, (0x04B4, 0x2412));
    p.role = Role::Virtual { player: None };
    p.power = Power::Charging(Some(60));
    p.store = Some("model:04b4:2412".into());
    p.features = Features { rumble: true, force_triggers: true, ..Features::default() };
    p
}

fn apex2() -> PadView {
    // On its receiver: the battery and the air mouse as gyro come from its own report.
    let mut p = pad(PadKey::Slot(13), "Flydigi Apex 2", Brand::Other, Family::FlydigiApex2, (0x04B4, 0x2411));
    p.role = Role::Virtual { player: None };
    p.power = Power::Battery(Some(75));
    p.store = Some("model:04b4:2411".into());
    p.features = Features { rumble: true, motion: true, ..Features::default() };
    p.extras = vec![
        extras::LEFT_PADDLE1,
        extras::RIGHT_PADDLE1,
        extras::LEFT_PADDLE2,
        extras::RIGHT_PADDLE2,
        extras::MISC2,
        extras::MISC3,
        extras::MISC4,
        extras::MISC5,
        extras::MISC6,
    ];
    p.extras.extend(open_controller_core::wheel::DIRECTIONS);
    p.input = input(&[u32::from(extras::MISC2)], [0, 0, 0, 0, i16::MAX, 0]);
    p
}

/// A PC twin shock pad SDL has no layout for, pressing every part in turn on its own so mapping
/// it can be tried; a gamepad once mapped in the window.
fn twin_shock(mapped: &[String]) -> PadView {
    let mut p = pad(PadKey::Device(11), "Microntek USB Joystick", Brand::Other, Family::Other, (0x0079, 0x0006));
    p.guid = "0300be79790000000600000000000000".into();
    if mapped.contains(&p.guid) {
        p.key = PadKey::Slot(11);
        p.role = Role::Virtual { player: None };
        p.store = Some("model:0079:0006".into());
        p.own_mapping = true;
    } else {
        p.hidden = false;
        p.store = None;
        p.raw = Some(pressing());
    }
    p
}

/// Its parts as a 0079:0006 pad numbers them, in the order a mapping asks for them, each held
/// for half a second with half a second between them, then a pause, over and over.
fn pressing() -> RawInput {
    static START: OnceLock<Instant> = OnceLock::new();
    let half_seconds = START.get_or_init(Instant::now).elapsed().as_millis() as usize / 500;
    let mut raw = RawInput { buttons: 0, axes: vec![0; 4], hats: vec![0], ..Default::default() };
    let part = half_seconds / 2 % 24;
    if half_seconds % 2 == 1 {
        return raw;
    }
    match part {
        0..=3 => raw.buttons = 1 << [2, 1, 3, 0][part],
        4..=7 => raw.hats[0] = 1 << (part - 4),
        8..=11 => raw.buttons = 1 << (part - 4),
        12..=15 => raw.axes[part - 12] = i16::MAX,
        16..=19 => raw.buttons = 1 << [10, 11, 8, 9][part - 16],
        _ => {}
    }
    raw
}

/// What SDL might say about an example controller, for the report dialog in `--demo`.
pub fn diagnosis(p: &PadView) -> open_controller_core::report::Diagnosis {
    use open_controller_core::report::{Diagnosis, Facts, GyroFacts, LightFacts, RumbleFacts};
    let mode = p.profile().gyro.mode;
    if p.role == Role::Unmapped {
        return Diagnosis {
            facts: Facts {
                vendor: p.vendor,
                product: p.product,
                joystick_name: p.name.clone(),
                guid: "030000004f0400000ab1000000000000".into(),
                path: format!(r"\\?\HID#VID_{:04X}&PID_{:04X}", p.vendor, p.product),
                joystick_type: "flight stick".into(),
                connection: "wired".into(),
                axes: 4,
                buttons: 16,
                hats: 1,
                ..Facts::default()
            },
            log: vec![format!("     0.4s  joystick without a gamepad mapping {:04x}:{:04x} \"{}\" (example)", p.vendor, p.product, p.name)],
            ..Diagnosis::default()
        };
    }
    Diagnosis {
        facts: Facts {
            vendor: p.vendor,
            product: p.product,
            joystick_name: p.name.clone(),
            gamepad_name: Some(p.name.clone()),
            guid: format!(
                "03000000{:02x}{:02x}0000{:02x}{:02x}000000000000",
                p.vendor & 0xff,
                p.vendor >> 8,
                p.product & 0xff,
                p.product >> 8
            ),
            path: format!(r"\\?\HID#VID_{:04X}&PID_{:04X}", p.vendor, p.product),
            gamepad_type: "standard".into(),
            real_type: "standard".into(),
            joystick_type: "gamepad".into(),
            connection: "wired".into(),
            axes: 6,
            buttons: 15,
            hats: 1,
            ..Facts::default()
        },
        log: vec![format!("     0.4s  added {:04x}:{:04x} \"{}\" (example)", p.vendor, p.product, p.name)],
        gyro: p.features.motion.then(|| GyroFacts {
            mode: format!("{mode:?}"),
            wanted: mode != GyroMode::Off,
            enabled: mode != GyroMode::Off,
            error: None,
            sixaxis: p.features.sixaxis.then(|| {
                "order Some(Driver), words Some([[ff, 01], [00, 02], [8f, 01], [fe, 01]]), yaw rest 0.00 °/s, failed reads 0, tilt true"
                    .into()
            }),
            air_mouse: None,
            output: Some(format!("{:?}", p.profiles.output)),
        }),
        light: p.features.light_bar.then(|| LightFacts {
            wanted: format!("{:?}", p.profile().light),
            brightness: p.profile().brightness,
            ours: true,
            last: Some([0, 0, 64]),
            first_after_ms: Some(40),
            sent: 1,
        }),
        rumble: Some(RumbleFacts {
            ours: true,
            times: 12,
            last: Some((200, 80)),
            last_ago_ms: Some(3200),
            strength: p.profile().rumble,
            triggers: p.features.force_triggers.then(|| p.profile().lab.describe_triggers()),
        }),
        profile: Some("1 of 1, unnamed, picked".into()),
        programs: Vec::new(),
        hidhide_allowed: Some(vec!["open-controller.exe".into()]),
    }
}
