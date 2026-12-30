//! What the resident process and the window tell each other about controllers, as it goes over
//! the pipe ([`crate::ipc`]): kept apart from the engine, so a change to the engine cannot change
//! what is sent without a change here. `tests/fixtures/proto<N>.jsonl` holds one message of each
//! kind as `ipc::PROTO` `N` writes it, and a test fails when that changes.

use crate::binding::Bindings;
use crate::device::{Brand, Form, Link, Power};
use crate::extras::{Art, Family, Features, Hint};
use crate::mapping::{PadState, RawInput};
use crate::platform::VirtualDriver;
use crate::profile::{Profile, Profiles};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadKey {
    Slot(u32),
    Device(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Role {
    /// Games see it as an Xbox 360 controller in XInput slot `player` (0 to 3); `None` for a
    /// fifth controller and up, which XInput games cannot see. Outside Windows, `player` is its
    /// place in the order the virtual controllers were made, with no limit.
    Virtual { player: Option<u8> },
    /// The controller is away; its virtual controller stays for `remaining`.
    Waiting { player: Option<u8>, remaining: Duration },
    /// An XInput controller, which games already read directly.
    Native { player: Option<u8> },
    /// SDL has no button layout for this device.
    Unmapped,
    /// Recognised, but no virtual controller could be created.
    Unavailable,
    /// A port of a PlayStation 2 adapter that has not sent anything yet: an empty port looks
    /// like a pad at rest forever, so it gets its virtual controller once a button or stick
    /// moves, and never takes a player from the port in use.
    Idle,
    /// Left as it is by choice: games read the controller itself, no virtual controller is
    /// made for it and nothing is written to it.
    KeptNative,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadView {
    #[serde(default)]
    pub lab_status: crate::lab::Status,
    /// Actual mute flag of Windows' default input endpoint, not a latched button press.
    #[serde(default)]
    pub microphone_muted: Option<bool>,
    pub key: PadKey,
    pub name: String,
    pub brand: Brand,
    /// Every connection the controller has right now, the active one first.
    pub links: Vec<Link>,
    pub power: Power,
    pub role: Role,
    /// Hidden from games by HidHide.
    pub hidden: bool,
    pub input: PadState,
    /// The gyro in radians per second (pitch, yaw, roll) while its reports are on, and what it
    /// adds to the right stick.
    #[serde(default)]
    pub gyro: Option<[f32; 3]>,
    #[serde(default)]
    pub aim: (i16, i16),
    /// Whether the gyro moves the right stick right now: on in its mode, its button held or
    /// toggled on and its pause button not held.
    #[serde(default)]
    pub gyro_on: bool,
    pub can_power_off: bool,
    pub vendor: u16,
    pub product: u16,
    pub family: Family,
    pub art: Art,
    /// What it is made for: a flight stick or a wheel is drawn and left to games as such.
    #[serde(default)]
    pub form: Form,
    /// What a joystick without a gamepad layout sends, by its own numbering; `None` for the rest.
    #[serde(default)]
    pub raw: Option<RawInput>,
    /// The buttons it has beyond the Xbox set, as SDL button indices.
    pub extras: Vec<u8>,
    pub features: Features,
    pub hint: Option<Hint>,
    /// Where its settings are kept; `None` for a controller whose buttons cannot be assigned
    /// (an XInput controller, which games read directly).
    pub store: Option<String>,
    /// Where only its name is kept, for a controller without `store` that games read directly:
    /// it can be renamed and nothing else, and naming it neither makes a virtual controller for
    /// it nor hides it. Left out of the pipe when `None`, which older windows read the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_store: Option<String>,
    /// The GUID SDL keys its mappings by; empty when unknown.
    #[serde(default)]
    pub guid: String,
    /// Its buttons are read through a layout from SDL's list of controllers, which its owner can
    /// replace by mapping it: a joystick SDL reads with no driver of its own.
    #[serde(default)]
    pub listed_mapping: bool,
    /// Its buttons are read through a mapping its owner made.
    #[serde(default)]
    pub own_mapping: bool,
    /// The lights round its sticks, as its own memory has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rings: Option<crate::rings::Rings>,
    pub profiles: Profiles,
    /// The profile in use right now: the chosen one, or one that names the program in front.
    pub in_use: usize,
}

impl PadView {
    pub fn profile(&self) -> &Profile {
        &self.profiles.list[self.in_use.min(self.profiles.list.len() - 1)]
    }

    /// What its extra buttons do in the profile in use.
    pub fn bindings(&self) -> &Bindings {
        &self.profile().bindings
    }

    /// Takes in what it does now; whether that changed anything.
    pub fn set_live(&mut self, l: &LivePad) -> bool {
        let s = &mut self.lab_status;
        let lab = s.output == l.output && s.led == l.led;
        if lab && self.input == l.input && self.gyro == l.gyro && self.aim == l.aim && self.gyro_on == l.gyro_on && self.raw == l.raw {
            return false;
        }
        self.input = l.input;
        self.gyro = l.gyro;
        self.aim = l.aim;
        self.gyro_on = l.gyro_on;
        self.raw.clone_from(&l.raw);
        s.output = l.output;
        s.led = l.led;
        true
    }
}

/// What a controller of the last snapshot does from one frame to the next: all of it that
/// changes without the rest of the snapshot changing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LivePad {
    pub key: PadKey,
    pub input: PadState,
    pub gyro: Option<[f32; 3]>,
    pub aim: (i16, i16),
    #[serde(default)]
    pub gyro_on: bool,
    pub raw: Option<RawInput>,
    /// What the Lab's tools made of its input, as [`crate::lab::Status::output`].
    pub output: PadState,
    pub led: Option<[u8; 3]>,
}

impl LivePad {
    pub(crate) fn at_rest(key: PadKey) -> LivePad {
        LivePad {
            key,
            input: PadState::default(),
            gyro: None,
            aim: (0, 0),
            gyro_on: false,
            raw: None,
            output: PadState::default(),
            led: None,
        }
    }
}

/// The live input of every controller in the last snapshot, sent while someone watches in
/// place of a whole snapshot at every frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Live {
    pub pads: Vec<LivePad>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Driver {
    Ready {
        version: Option<String>,
    },
    Missing,
    Failed(String),
    /// This system has no such thing: macOS makes no virtual controllers and hides none.
    Unsupported,
    /// The Linux kernel has no uinput (WSL, some custom kernels), so no controller can be made.
    NoKernelSupport,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub pads: Vec<PadView>,
    pub vigem: Driver,
    pub hidhide: Driver,
    pub hiding: bool,
    pub sdl_version: String,
    pub sdl_error: Option<String>,
    pub running: bool,
    /// The program in front, as profiles name programs.
    pub foreground: String,
    /// The driver making the virtual controllers, which `vigem` is the state of. ViGEmBus unless
    /// VIIPER was chosen and started.
    #[serde(default)]
    pub bus: VirtualDriver,
    /// VIIPER when it is chosen: `Ready` while it makes the controllers, `Missing` or `Failed`
    /// when it could not and ViGEmBus took over. `Unsupported` when it is not chosen.
    #[serde(default = "unsupported")]
    pub viiper: Driver,
}

fn unsupported() -> Driver {
    Driver::Unsupported
}

impl Snapshot {
    /// Takes in live input that came after it.
    pub fn apply_live(&mut self, live: &Live) {
        for l in &live.pads {
            if let Some(p) = self.pads.iter_mut().find(|p| p.key == l.key) {
                p.set_live(l);
            }
        }
    }
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            pads: Vec::new(),
            vigem: Driver::Missing,
            hidhide: Driver::Missing,
            hiding: false,
            sdl_version: String::new(),
            sdl_error: None,
            running: false,
            foreground: String::new(),
            bus: VirtualDriver::ViGEmBus,
            viiper: Driver::Unsupported,
        }
    }
}
