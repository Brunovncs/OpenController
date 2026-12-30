//! The pipe between the resident process and the window, as one release writes it: a window and a
//! resident process from different releases must either read each other or tell, by `PROTO`, that
//! they cannot. `fixtures/proto<PROTO>.jsonl` holds one message of each kind as this `PROTO`
//! writes it; a change to what is sent fails here until `PROTO` is raised and a fixture for the new
//! number added (`write_fixture` below makes one).

use open_controller_core::binding::{Action, Buttons, XboxButton};
use open_controller_core::device::{Brand, Form, Link, Power};
use open_controller_core::extras::{Art, Family, Features, Hint};
use open_controller_core::i18n::Lang;
use open_controller_core::ipc::{PROTO, Pref, Prefs, ToTray, ToWindow};
use open_controller_core::lab::{EffectMode, TriggerEffect};
use open_controller_core::mapping::{PadState, RawInput};
use open_controller_core::platform::VirtualDriver;
use open_controller_core::profile::{Edit, Profiles};
use open_controller_core::report::{Diagnosis, Facts, GyroFacts, LightFacts, RumbleFacts};
use open_controller_core::rings::{Effect, Lights, Rings, Themes};
use open_controller_core::unlisted::Unlisted;
use open_controller_core::{Driver, Live, LivePad, PadKey, PadView, Role, Snapshot};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn fixture_path(proto: u32) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(format!("proto{proto}.jsonl"))
}

/// The fixture's lines, which must be there for the `PROTO` in use.
fn lines() -> Vec<String> {
    let path = fixture_path(PROTO);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "no fixture for PROTO {PROTO} at {}: make one with \
             `cargo test -p open-controller-core --test pipe_format -- --ignored write_fixture`",
            path.display()
        )
    });
    text.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect()
}

/// A line read back, whichever way it goes.
#[derive(Debug)]
enum Message {
    Window(ToWindow),
    Tray(ToTray),
}

impl Message {
    fn decode(line: &str) -> Option<Message> {
        // No message name is used both ways, so a line reads as one or the other.
        match (serde_json::from_str::<ToWindow>(line), serde_json::from_str::<ToTray>(line)) {
            (Ok(w), Err(_)) => Some(Message::Window(w)),
            (Err(_), Ok(t)) => Some(Message::Tray(t)),
            _ => None,
        }
    }

    fn encode(&self) -> String {
        match self {
            Message::Window(m) => serde_json::to_string(m).unwrap(),
            Message::Tray(m) => serde_json::to_string(m).unwrap(),
        }
    }

    /// Its name, by an exhaustive match: a new message does not compile here until it is named,
    /// and then fails `every_message_is_in_the_fixture` until the fixture has it.
    fn name(&self) -> &'static str {
        match self {
            Message::Window(m) => match m {
                ToWindow::Snapshot(_) => "ToWindow::Snapshot",
                ToWindow::Live(_) => "ToWindow::Live",
                ToWindow::Prefs { .. } => "ToWindow::Prefs",
                ToWindow::Diagnosis(..) => "ToWindow::Diagnosis",
                ToWindow::Hello { .. } => "ToWindow::Hello",
                ToWindow::Bye => "ToWindow::Bye",
            },
            Message::Tray(m) => match m {
                ToTray::TriggerPreview(..) => "ToTray::TriggerPreview",
                ToTray::SetPref(_) => "ToTray::SetPref",
                ToTray::SetAutostart(_) => "ToTray::SetAutostart",
                ToTray::Identify(_) => "ToTray::Identify",
                ToTray::TryRumble(_) => "ToTray::TryRumble",
                ToTray::StickLights(..) => "ToTray::StickLights",
                ToTray::OwnProfile(..) => "ToTray::OwnProfile",
                ToTray::PowerOff(_) => "ToTray::PowerOff",
                ToTray::Edit { .. } => "ToTray::Edit",
                ToTray::LightTheme { .. } => "ToTray::LightTheme",
                ToTray::Unlist { .. } => "ToTray::Unlist",
                ToTray::SwapPlayers(..) => "ToTray::SwapPlayers",
                ToTray::Diagnose(_) => "ToTray::Diagnose",
                ToTray::RawInput(_) => "ToTray::RawInput",
                ToTray::Focused(_) => "ToTray::Focused",
                ToTray::Map { .. } => "ToTray::Map",
                ToTray::Unmap(_) => "ToTray::Unmap",
                ToTray::SetAside(_) => "ToTray::SetAside",
                ToTray::PutBack(_) => "ToTray::PutBack",
                ToTray::FlydigiAndroidMode(_) => "ToTray::FlydigiAndroidMode",
                ToTray::Quit => "ToTray::Quit",
            },
        }
    }
}

const ALL: [&str; 27] = [
    "ToWindow::Snapshot",
    "ToWindow::Live",
    "ToWindow::Prefs",
    "ToWindow::Diagnosis",
    "ToWindow::Hello",
    "ToWindow::Bye",
    "ToTray::TriggerPreview",
    "ToTray::SetPref",
    "ToTray::SetAutostart",
    "ToTray::Identify",
    "ToTray::TryRumble",
    "ToTray::StickLights",
    "ToTray::OwnProfile",
    "ToTray::PowerOff",
    "ToTray::Edit",
    "ToTray::LightTheme",
    "ToTray::Unlist",
    "ToTray::SwapPlayers",
    "ToTray::Diagnose",
    "ToTray::RawInput",
    "ToTray::Focused",
    "ToTray::Map",
    "ToTray::Unmap",
    "ToTray::SetAside",
    "ToTray::PutBack",
    "ToTray::FlydigiAndroidMode",
    "ToTray::Quit",
];

#[test]
fn every_line_still_decodes() {
    for (i, line) in lines().iter().enumerate() {
        assert!(
            Message::decode(line).is_some(),
            "line {} of proto{PROTO}.jsonl no longer reads as a message: the other release cannot read this one's.\n{line}",
            i + 1
        );
    }
}

#[test]
fn every_message_is_in_the_fixture() {
    let names: Vec<&str> = lines().iter().filter_map(|l| Message::decode(l)).map(|m| m.name()).collect();
    for name in ALL {
        assert!(names.contains(&name), "proto{PROTO}.jsonl has no {name}: add a line for it");
    }
}

#[test]
fn the_encoding_is_unchanged() {
    for (i, line) in lines().iter().enumerate() {
        let Some(m) = Message::decode(line) else { continue };
        let again = m.encode();
        assert!(
            again == *line,
            "pipe format changed: raise PROTO and add proto{}.jsonl\n\
             {} (line {} of proto{PROTO}.jsonl) is now written differently.\n was: {line}\n now: {again}",
            PROTO + 1,
            m.name(),
            i + 1
        );
    }
}

/// One message of each kind, every field set to something other than its default where it can be.
fn samples() -> Vec<String> {
    let mut input = PadState { buttons: 0b1001, ..PadState::default() };
    input.axes[0] = -12000;
    input.axes[5] = 32767;
    let mut profiles = Profiles::new("Default".into());
    profiles.list[0].bindings.insert(17, Action::Repeat(Buttons::of(&[XboxButton::A])));
    profiles.mic_control = true;
    let pad = PadView {
        lab_status: Default::default(),
        microphone_muted: Some(false),
        key: PadKey::Slot(1),
        name: "DualSense Wireless Controller".into(),
        brand: Brand::PlayStation,
        links: vec![Link::Bluetooth, Link::Usb],
        power: Power::Battery(Some(70)),
        role: Role::Virtual { player: Some(0) },
        hidden: true,
        input,
        gyro: Some([0.5, -0.25, 0.]),
        aim: (120, -40),
        gyro_on: true,
        can_power_off: true,
        vendor: 0x054c,
        product: 0x0ce6,
        family: Family::DualSense,
        art: Art::Offset,
        form: Form::Gamepad,
        raw: Some(RawInput { buttons: 0b11, axes: vec![0, -32768], hats: vec![1], hid: None }),
        extras: vec![15, 16],
        features: Features { touchpad: true, motion: true, rumble: true, light_bar: true, ..Features::default() },
        hint: Some(Hint::EightBitDoDInput),
        store: Some("serial:aa:bb:cc".into()),
        name_store: None,
        guid: "050000004c050000e60c000000810000".into(),
        listed_mapping: false,
        own_mapping: true,
        rings: Some(Rings {
            lights: Lights { effect: Effect::Reactive, ..Lights::default() },
            refused: false,
            set: 1,
            kept: [true, true, false],
            changing: false,
        }),
        profiles,
        in_use: 0,
    };
    let away = PadView {
        key: PadKey::Device(7),
        role: Role::Waiting { player: Some(1), remaining: Duration::from_millis(12_500) },
        raw: None,
        hint: None,
        store: None,
        profiles: Profiles::default(),
        ..pad.clone()
    };
    let snapshot = Snapshot {
        pads: vec![pad, away],
        vigem: Driver::Ready { version: Some("1.22.0.0".into()) },
        hidhide: Driver::Failed("access denied".into()),
        hiding: true,
        sdl_version: "3.4.22".into(),
        sdl_error: None,
        running: true,
        foreground: "game.exe".into(),
        bus: VirtualDriver::Viiper,
        viiper: Driver::Missing,
    };
    let live = Live {
        pads: vec![LivePad {
            key: PadKey::Slot(1),
            input,
            gyro: Some([0.5, -0.25, 0.]),
            aim: (120, -40),
            gyro_on: true,
            raw: None,
            output: input,
            led: Some([255, 0, 64]),
        }],
    };
    let prefs = Prefs {
        hide_originals: false,
        check_updates: true,
        language: Lang::Pt,
        virtual_driver: VirtualDriver::Viiper,
        split_joycons: true,
        turn_off_idle: 15,
        reinstalls: Default::default(),
    };
    let mut light_themes = Themes::default();
    light_themes.set(&Lights { effect: Effect::Reactive, reactive: [[255, 0, 0], [0, 0, 255]], ..Lights::default() }, true);
    let mut unlisted = Unlisted::default();
    unlisted.set("model:045e:02ff".into(), true);
    let diagnosis = Diagnosis {
        facts: Facts { vendor: 0x054c, product: 0x0ce6, ..Facts::default() },
        log: vec!["     1.0s  added 054c:0ce6".into()],
        gyro: Some(GyroFacts::default()),
        light: Some(LightFacts { last: Some([0, 0, 64]), first_after_ms: Some(400), sent: 1, ..LightFacts::default() }),
        rumble: Some(RumbleFacts {
            ours: true,
            times: 2,
            last: Some((200, 80)),
            last_ago_ms: Some(1500),
            strength: 100,
            triggers: Some("none".into()),
        }),
        profile: Some("1 of 1, unnamed, picked".into()),
        programs: vec!["steam.exe".into()],
        hidhide_allowed: Some(vec!["open-controller.exe".into()]),
    };
    let effect = TriggerEffect { mode: EffectMode::Resistance, ..TriggerEffect::default() };
    let window = [
        ToWindow::Snapshot(Arc::new(snapshot)),
        ToWindow::Live(Arc::new(live)),
        ToWindow::Prefs { prefs, autostart: true, unlisted, light_themes },
        ToWindow::Diagnosis(PadKey::Slot(1), Some(Box::new(diagnosis))),
        ToWindow::Hello { proto: PROTO, version: "1.0.0".into() },
        ToWindow::Bye,
    ];
    let tray = [
        ToTray::TriggerPreview(PadKey::Slot(1), Some([effect, TriggerEffect::default()])),
        ToTray::SetPref(Pref::Language(Lang::ZhCn)),
        ToTray::SetAutostart(true),
        ToTray::Identify(PadKey::Slot(2)),
        ToTray::TryRumble(PadKey::Slot(2)),
        ToTray::StickLights(
            PadKey::Slot(1),
            1,
            Lights { effect: Effect::Fire, fire: [[255, 80, 0], [0, 0, 40]], fire_speed: 7, ..Lights::default() },
        ),
        ToTray::OwnProfile(PadKey::Slot(1), 2),
        ToTray::PowerOff(PadKey::Device(3)),
        ToTray::Edit { store: "model:054c:0ce6".into(), edit: Edit::Brightness(80) },
        ToTray::LightTheme { look: Lights { fixed: [[255, 0, 0]; 24], ..Lights::default() }, keep: true },
        ToTray::Unlist { key: "model:045e:02ff".into(), off: true },
        ToTray::SwapPlayers(PadKey::Slot(1), PadKey::Slot(2)),
        ToTray::Diagnose(PadKey::Device(4)),
        ToTray::RawInput(Some(PadKey::Slot(1))),
        ToTray::Focused(false),
        ToTray::Map { guid: "030003c5632500005505000000000000".into(), name: "Twin USB Joystick".into(), fields: "a:b2,b:b1,".into() },
        ToTray::Unmap("030003c5632500005505000000000000".into()),
        ToTray::SetAside("030003c5632500005505000000000000".into()),
        ToTray::PutBack("030003c5632500005505000000000000".into()),
        ToTray::FlydigiAndroidMode(PadKey::Slot(1)),
        ToTray::Quit,
    ];
    let window = window.iter().map(|m| serde_json::to_string(m).unwrap());
    window.chain(tray.iter().map(|m| serde_json::to_string(m).unwrap())).collect()
}

/// Writes the fixture for the `PROTO` in use from [`samples`], if there is none yet. Run it once
/// after raising `PROTO`; the fixtures of earlier numbers stay as they were.
#[test]
#[ignore]
fn write_fixture() {
    let path = fixture_path(PROTO);
    assert!(!path.exists(), "{} is there already: a fixture is never rewritten", path.display());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, samples().join("\n") + "\n").unwrap();
}

#[test]
fn there_is_a_sample_of_every_message() {
    // Kept in step, so `write_fixture` makes the next one from messages known to be complete.
    let fresh: Vec<String> = samples();
    let names: Vec<&str> = fresh.iter().filter_map(|l| Message::decode(l)).map(|m| m.name()).collect();
    assert_eq!(names, ALL, "a sample of each message, in order");
}
