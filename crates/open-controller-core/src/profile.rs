//! A controller's profiles: named sets of what its extra buttons do, what its light shows, how
//! its sticks and gyro behave, and which programs switch to them. One is in use; a profile that
//! names the program in front takes over while that program is in front.

use crate::binding::{self, Action, Bindings};
use crate::device::Form;
use crate::mapping::button;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

pub const MAX_PROFILES: usize = 8;
pub const MAX_NAME: usize = 32;
/// Programs a profile can name, and how long each name may be.
pub const MAX_PROGRAMS: usize = 16;
pub const MAX_PROGRAM: usize = 64;

/// What a light bar shows (DualShock 4, DualSense and others SDL can colour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Light {
    /// The player's colour, as the console does: blue, red, green, pink.
    #[default]
    Player,
    Color([u8; 3]),
    /// Green when full to red when nearly empty.
    Battery,
    Off,
}

/// When the gyro moves the right stick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GyroMode {
    #[default]
    Off,
    Always,
    /// While the left trigger is past halfway, as when aiming down sights.
    Aiming,
    /// While this button (an SDL gamepad button index) is held.
    Holding(u8),
}

/// Aiming by tilting the controller: its rotation added to the right stick.
///
/// Fields added after 0.8.0 default to what 0.8.0 did, so an older file reads the same, and an
/// older version reading a newer file skips them. The toggle is a field of its own rather than
/// a mode for the same reason: a mode an older version does not know would lose the profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gyro {
    #[serde(deserialize_with = "lenient")]
    pub mode: GyroMode,
    /// Turning speed in percent: at 100, turning the controller 180 degrees a second pushes the
    /// stick all the way.
    pub sensitivity: u16,
    pub invert_y: bool,
    /// The sensitivity while the left trigger is pulled, as when aiming down sights; `None` keeps
    /// `sensitivity`. Not used in `GyroMode::Aiming`, where the trigger is always pulled.
    pub aim_sensitivity: Option<u16>,
    /// Up and down movement in percent of the sideways one.
    pub y_scale: u16,
    /// With `GyroMode::Holding`: a press turns the gyro on, the next one off.
    pub toggle: bool,
    /// A button that stops the gyro while held, to put the controller back without turning the
    /// camera.
    pub off_button: Option<u8>,
    pub acceleration: Option<Acceleration>,
    /// Below this speed, in degrees a second, movement is scaled down towards nothing, so a
    /// shaking hand holds the aim still. 0 is off.
    pub tightening: u16,
    /// The smallest stick push a turn past the gyro's noise gives, in percent, so games react to
    /// slow turns.
    pub anti_deadzone: u8,
    /// On a controller whose gyro turns around one axis only (the DualShock 3's, sideways), the
    /// tilting up and down and to the sides comes from its accelerometer. Experimental; other
    /// controllers ignore it.
    pub tilt: bool,
}

impl Default for Gyro {
    fn default() -> Self {
        Gyro {
            mode: GyroMode::Off,
            sensitivity: 100,
            invert_y: false,
            aim_sensitivity: None,
            y_scale: 100,
            toggle: false,
            off_button: None,
            acceleration: None,
            tightening: 0,
            anti_deadzone: 12,
            tilt: true,
        }
    }
}

/// Faster turns, a higher sensitivity: slow turns stay precise and a flick turns far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Acceleration {
    /// The sensitivity at `to` and above, in percent of the sensitivity in use.
    pub factor: u16,
    /// Speeds in degrees a second: below `from` the sensitivity in use, rising to `factor` at `to`.
    pub from: u16,
    pub to: u16,
}

impl Acceleration {
    pub const LIGHT: Acceleration = Acceleration { factor: 150, from: 60, to: 180 };
    pub const STRONG: Acceleration = Acceleration { factor: 200, from: 40, to: 160 };
}

impl Default for Acceleration {
    fn default() -> Self {
        Acceleration::LIGHT
    }
}

/// How a stick's travel reaches games: a radial deadzone for worn sticks that drift, an
/// anti-deadzone for games whose own deadzone swallows small movements, where the stick counts as
/// pushed all the way, and a response curve. In percent of the stick's travel, and all off by
/// default: games apply their own.
///
/// Fields added after 0.8.6 default to what 0.8.6 did, so an older file reads the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub deadzone: u8,
    pub anti_deadzone: u8,
    /// Past this much of its travel the stick counts as pushed all the way, for a worn stick that
    /// no longer reaches its edge. 100 is the edge.
    pub full_tilt: u8,
    /// The response curve, as the power the travel past the deadzone is raised to, in
    /// hundredths: 100 is linear, more is slower near the centre for fine aiming, less is quicker.
    pub curve: u16,
}

impl Shape {
    pub const MAX_DEADZONE: u8 = 40;
    pub const MAX_ANTI_DEADZONE: u8 = 40;
    pub const MIN_FULL_TILT: u8 = 50;
    pub const LINEAR: u16 = 100;
    pub const MIN_CURVE: u16 = 25;
    pub const MAX_CURVE: u16 = 400;
}

impl Default for Shape {
    fn default() -> Self {
        Shape { deadzone: 0, anti_deadzone: 0, full_tilt: 100, curve: Shape::LINEAR }
    }
}

/// Both sticks: one shape for the two, or one each, and where each rests.
///
/// The left stick's shape sits at the top level, where 0.8.6 kept the only one, so an older
/// version reading a newer file gives both sticks the left one's deadzones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sticks {
    /// The left stick's shape, and the right one's too unless it has its own.
    #[serde(flatten)]
    pub left: Shape,
    pub right: Option<Shape>,
    /// Where each stick rests, left then right, in axis units, as measured in the window: taken
    /// away first, so a stick that always leans the same way needs no deadzone to hide it.
    pub centre: [[i16; 2]; 2],
    /// A stick that presses the d-pad instead of moving, for games played with the d-pad.
    pub dpad: DpadStick,
    /// The triggers as one stick's axis instead, LT one way and RT the other.
    pub triggers: StickAxis,
}

impl Sticks {
    /// Farthest a measured centre can be from the real one: a stick resting further off is being
    /// held, not drifting.
    pub const MAX_CENTRE: i16 = 13107;

    /// The shape of the right stick, or of the left one.
    pub fn shape(&self, right: bool) -> Shape {
        if right { self.right.unwrap_or(self.left) } else { self.left }
    }

    /// The same with the shape of one stick replaced; with one shape for both, both change.
    pub fn with_shape(self, right: bool, shape: Shape) -> Sticks {
        match (right, self.right) {
            (true, Some(_)) => Sticks { right: Some(shape), ..self },
            _ => Sticks { left: shape, ..self },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum DpadStick {
    #[default]
    Off,
    Left,
    Right,
}

/// One axis of a stick that a pair of buttons or triggers moves, the first of the pair towards
/// its left or top end and the second towards its right or bottom one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum StickAxis {
    #[default]
    Off,
    LeftX,
    LeftY,
    RightX,
    RightY,
}

impl StickAxis {
    /// The stick it moves.
    pub fn stick(self) -> DpadStick {
        match self {
            StickAxis::Off => DpadStick::Off,
            StickAxis::LeftX | StickAxis::LeftY => DpadStick::Left,
            StickAxis::RightX | StickAxis::RightY => DpadStick::Right,
        }
    }
}

/// A value a newer version wrote reads as off, as with [`DpadStick`].
impl<'de> Deserialize<'de> for StickAxis {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match serde_json::Value::deserialize(d)?.as_str() {
            Some("LeftX") => StickAxis::LeftX,
            Some("LeftY") => StickAxis::LeftY,
            Some("RightX") => StickAxis::RightX,
            Some("RightY") => StickAxis::RightY,
            _ => StickAxis::Off,
        })
    }
}

/// A value a newer version wrote (or one edited by hand) reads as the default, not as a broken
/// settings file that takes the controller's every profile with it.
fn lenient<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(T::deserialize(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// Each field of a settings object on its own: one this version cannot read is left out, so it
/// takes its default, and the rest are kept. For structs read with `#[serde(default)]`.
pub fn readable_fields<T: DeserializeOwned + Default>(map: &Map<String, Value>) -> T {
    let mut kept = Map::new();
    for (k, v) in map {
        kept.insert(k.clone(), v.clone());
        if T::deserialize(&Value::Object(kept.clone())).is_err() {
            kept.remove(k);
        }
    }
    T::deserialize(Value::Object(kept)).unwrap_or_default()
}

/// The same for each button's assignment: one this version cannot read is left out, the rest kept.
fn lenient_bindings<'de, D: Deserializer<'de>>(d: D) -> Result<Bindings, D::Error> {
    let raw = std::collections::BTreeMap::<u8, serde_json::Value>::deserialize(d)?;
    Ok(raw.into_iter().filter_map(|(b, v)| Some((b, Action::deserialize(v).ok()?))).collect())
}

/// A value a newer version wrote reads as off, not as a broken settings file.
impl<'de> Deserialize<'de> for DpadStick {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match serde_json::Value::deserialize(d)?.as_str() {
            Some("Left") => DpadStick::Left,
            Some("Right") => DpadStick::Right,
            _ => DpadStick::Off,
        })
    }
}

/// Pressure-sensitive buttons on the triggers (DualShock 3): how hard the chosen button is
/// pressed moves the trigger, as in racing games on the PlayStation 2 and 3. Buttons are SDL
/// button indices among `mapping::PRESSURE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pressure {
    pub left_trigger: Option<u8>,
    pub right_trigger: Option<u8>,
    /// The game still gets the button itself too.
    pub keep_buttons: bool,
    /// The stick the d-pad moves, as far as each direction is pressed hard. Never the one that
    /// stands in for the d-pad (`Sticks::dpad`).
    pub dpad: DpadStick,
    /// L1 and R1 as one stick's axis, as older games turned the camera with them. Then neither
    /// moves a trigger.
    pub shoulders: StickAxis,
    /// The part of the travel that counts, in percent: a press lighter than `start` is none, one
    /// from `full` on is all the way, and the rest is stretched between.
    pub start: u8,
    pub full: u8,
}

impl Pressure {
    pub const MAX_START: u8 = 40;
    pub const MIN_FULL: u8 = 50;

    /// A press, 0 to 255, as it counts within `start` and `full`.
    pub fn counted(self, v: u8) -> u8 {
        let lo = u32::from(self.start) * 255 / 100;
        let hi = (u32::from(self.full) * 255 / 100).max(lo + 1);
        (u32::from(v).saturating_sub(lo) * 255 / (hi - lo)).min(255) as u8
    }
}

impl Default for Pressure {
    fn default() -> Self {
        Pressure {
            left_trigger: None,
            right_trigger: None,
            keep_buttons: false,
            dpad: DpadStick::Off,
            shoulders: StickAxis::Off,
            start: 0,
            full: 100,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Empty for the first profile until it is renamed; the window shows it as "Default".
    pub name: String,
    #[serde(deserialize_with = "lenient_bindings")]
    pub bindings: Bindings,
    #[serde(deserialize_with = "lenient")]
    pub light: Light,
    /// How bright a chosen or battery colour is, in percent.
    pub brightness: u8,
    /// Blink the light bar when the battery is nearly empty.
    pub low_battery_flash: bool,
    /// How strongly games shake the controller, in percent of what they ask (see [`rumble`]).
    pub rumble: u8,
    pub gyro: Gyro,
    pub sticks: Sticks,
    pub pressure: Pressure,
    #[serde(deserialize_with = "lenient")]
    pub lab: crate::lab::Config,
    /// Executable names (`game.exe`, lowercase) that make this the profile in use while one of
    /// them is the program in front.
    pub programs: Vec<String>,
    /// Leaves the controller to games as it is while this profile is in use or one of its
    /// programs is open, as [`Profiles::native`] does always: for games that know the controller
    /// itself, and that may look for controllers only as they start, before they come to the
    /// front. A version that does not know this field reads it as off.
    pub native: bool,
    /// Fields a newer version wrote, kept as they were so saving here does not take them away.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            bindings: Bindings::new(),
            light: Light::Player,
            brightness: 100,
            low_battery_flash: true,
            rumble: 100,
            gyro: Gyro::default(),
            sticks: Sticks::default(),
            pressure: Pressure::default(),
            lab: crate::lab::Config::default(),
            programs: Vec::new(),
            native: false,
            extra: Map::new(),
        }
    }
}

/// What games see a controller as. An Xbox 360 controller is what every game understands; a
/// DualShock 4 (Windows only, experimental) also carries the gyro and the accelerometer to games
/// and Steam Input that read them, but games that only know XInput do not see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
pub enum Output {
    #[default]
    Xbox360,
    DualShock4,
}

/// A value a newer version wrote reads as an Xbox controller, not as a broken settings file.
impl<'de> Deserialize<'de> for Output {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match serde_json::Value::deserialize(d)?.as_str() {
            Some("DualShock4") => Output::DualShock4,
            _ => Output::Xbox360,
        })
    }
}

/// What a profile file says it is, so another JSON file is not taken for one.
const FILE_KIND: &str = "OpenController profile";

/// A profile as a file to share: everything but the programs that switch it on, which are the
/// ones on this computer.
pub fn export(p: &Profile) -> String {
    let shared = Profile { programs: Vec::new(), ..p.clone() };
    let file = serde_json::json!({ "kind": FILE_KIND, "profile": shared });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Why a file could not be imported as a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    NotAProfile,
    /// A profile file whose profile this version cannot read, with serde's reason for the log.
    Unreadable(String),
    /// The file itself could not be read.
    File(String),
}

impl ImportError {
    /// What went wrong, in the user's language, as a clause that goes into a sentence.
    pub fn message(&self, text: &crate::i18n::Text) -> &'static str {
        match self {
            ImportError::NotAProfile => text.errors.not_a_profile,
            ImportError::Unreadable(_) => text.errors.profile_unreadable,
            ImportError::File(_) => text.errors.file_unreadable,
        }
    }
}

/// The profile in a file [`export`] wrote, or why it cannot be read. What this version does not
/// know is kept, as it is in the settings.
pub fn import(text: &str) -> Result<Profile, ImportError> {
    let v: Value = serde_json::from_str(text).map_err(|_| ImportError::NotAProfile)?;
    if v.get("kind").and_then(Value::as_str) != Some(FILE_KIND) {
        return Err(ImportError::NotAProfile);
    }
    let profile = v.get("profile").cloned().ok_or(ImportError::NotAProfile)?;
    serde_json::from_value(profile).map_err(|e| {
        crate::oc_log!("an imported profile cannot be read: {e}");
        ImportError::Unreadable(e.to_string())
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub list: Vec<Profile>,
    pub active: usize,
    /// Left as it is for games: no Xbox controller is made for it and it is not hidden, so
    /// none of the profiles apply. A version that does not know this field reads it as off.
    pub native: bool,
    /// Opt-in lighting while game input stays native. Off preserves the original no-output mode.
    pub native_light: bool,
    /// The DualSense mic button toggles the Windows default capture endpoint, even in native mode.
    pub mic_control: bool,
    /// Made an Xbox controller although it is not a gamepad (a flight stick, a throttle, a
    /// wheel), which is otherwise left as it is (see [`Form::left_as_is`]).
    pub xbox: bool,
    /// Which model it is, for a controller whose ids another one copies: a key of
    /// `models::ALIASES`. `None` is the model its ids name.
    pub model: Option<String>,
    /// The name its owner gave it, shown in place of its model's.
    pub name: Option<String>,
    /// What games see it as. Kept for the controller rather than per profile: changing it makes
    /// the virtual controller again, which a game would see as one leaving and another arriving.
    pub output: Output,
    /// The program in front when a profile was picked from the tray or with a controller's
    /// button: while it stays in front, the profile picked is the one in use, even when another
    /// one names it. The resident process lets go of it once another program comes to the front.
    /// Never saved nor sent to the window.
    #[serde(skip)]
    pub picked_for: Option<Box<str>>,
    /// Fields a newer version wrote (see [`Profile::extra`]).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles::new(String::new())
    }
}

/// A change to a controller's profiles, as the window asks for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Edit {
    Lab(crate::lab::Config),
    /// Assigns an extra button in the profile in use, or clears it.
    Bind {
        button: u8,
        action: Option<Action>,
    },
    /// Clears every assignment of the profile in use.
    ClearBindings,
    /// Puts the profile in use's assignments back as they were, as Undo does.
    SetBindings(crate::binding::Bindings),
    /// Makes a Nintendo controller's face buttons follow their letters rather than their places
    /// (see [`binding::letters`]), or puts them back.
    Letters(bool),
    Light(Light),
    Brightness(u8),
    LowBatteryFlash(bool),
    Rumble(u8),
    Gyro(Gyro),
    Sticks(Sticks),
    Pressure(Pressure),
    /// What games see the controller as (see [`Profiles::output`]).
    Output(Output),
    /// Makes a profile the one in use while this program is in front.
    AddProgram(usize, String),
    RemoveProgram(usize, String),
    /// A new profile, a copy of the one in use, which it replaces as the one in use.
    Add(String),
    /// A profile read from a file (see [`import`]), added as the one in use.
    Import(Box<Profile>),
    Rename(usize, String),
    Delete(usize),
    Select(usize),
    /// Keeps the controller native, or makes it an Xbox controller again.
    Native(bool),
    /// Keeps the controller native while the profile picked is in use (see [`Profile::native`]).
    NativeProfile(bool),
    NativeLight(bool),
    MicControl(bool),
    /// Makes a controller that is not a gamepad an Xbox controller, or leaves it as it is again.
    Xbox(bool),
    /// Says which model the controller is (see [`Profiles::model`]).
    Model(Option<String>),
    /// Names the controller (see [`Profiles::name`]); `None` or nothing typed goes back to its
    /// model's name.
    Name(Option<String>),
    /// Puts the profiles back as they were before an edit, as Undo does. The profile picked stays
    /// the one picked since, unless the edit added or removed one (see [`Profiles::apply`]).
    Restore(Box<Profiles>),
}

impl Edit {
    /// The setting it changes, for edits that come one after another while a value is typed or
    /// dragged, which Undo takes back as one; `None` for the ones always undone on their own.
    fn setting(&self) -> Option<(std::mem::Discriminant<Edit>, usize)> {
        let at = match self {
            Edit::Bind { button, .. } => usize::from(*button),
            Edit::Rename(i, _) => *i,
            Edit::Lab(_)
            | Edit::Light(_)
            | Edit::Brightness(_)
            | Edit::Rumble(_)
            | Edit::Gyro(_)
            | Edit::Sticks(_)
            | Edit::Pressure(_)
            | Edit::Name(_) => 0,
            _ => return None,
        };
        Some((std::mem::discriminant(self), at))
    }

    /// Whether Undo takes it back. Picking a profile is not undone: Undo puts back what profiles
    /// hold, not which one is in use, which the tray and the controller's buttons change too.
    fn undoable(&self) -> bool {
        !matches!(self, Edit::Select(_) | Edit::Restore(_))
    }
}

/// How long edits of one setting count as one step for Undo, from the last of them.
pub const UNDO_JOIN: std::time::Duration = std::time::Duration::from_secs(1);
/// Steps Undo goes back, at most.
pub const UNDO_STEPS: usize = 50;

/// A controller's profiles before each edit made in the window, for Undo. Kept by the window
/// while the controller's page is open, so it goes with the page and with the controller.
#[derive(Clone, Debug, Default)]
pub struct History {
    steps: Vec<Profiles>,
    /// The setting last changed and when.
    last: Option<((std::mem::Discriminant<Edit>, usize), std::time::Instant)>,
}

impl History {
    /// Keeps `before`, the profiles as they were, ahead of `edit`. An edit that changes nothing
    /// is no step, and neither is one of the setting the last step changed, within [`UNDO_JOIN`].
    /// Whether it is a step of its own, which one Undo takes back.
    pub fn record(&mut self, before: &Profiles, edit: &Edit, now: std::time::Instant) -> bool {
        if !edit.undoable() {
            return false;
        }
        let mut after = before.clone();
        after.apply(edit.clone());
        if after == *before {
            return false;
        }
        let setting = edit.setting();
        let joins = matches!((self.last, setting), (Some((s, at)), Some(n)) if s == n && now.saturating_duration_since(at) < UNDO_JOIN);
        self.last = setting.map(|s| (s, now));
        if joins {
            return false;
        }
        if self.steps.len() >= UNDO_STEPS {
            self.steps.remove(0);
        }
        self.steps.push(before.clone());
        true
    }

    /// The edit that takes back the last step, if there is one.
    pub fn undo(&mut self) -> Option<Edit> {
        self.last = None;
        self.steps.pop().map(|p| Edit::Restore(Box::new(p)))
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// Profile switches asked for with a controller's button, by where its settings are kept, and
/// whether forward. The resident process makes them, as it makes the tray's: its settings are
/// what the profiles are, and a switch made here would be undone by its next edit.
static SWITCHES: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());

/// Asks for the next profile of the controllers kept under `store`, or the one before.
pub fn ask_switch(store: &str, forward: bool) {
    if let Ok(mut s) = SWITCHES.lock() {
        s.push((store.to_string(), forward));
    }
}

/// The switches asked for since the last call.
pub fn take_switches() -> Vec<(String, bool)> {
    SWITCHES.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default()
}

impl Profiles {
    pub fn new(first: String) -> Profiles {
        Profiles {
            list: vec![Profile { name: first, ..Profile::default() }],
            active: 0,
            native: false,
            native_light: false,
            mic_control: false,
            xbox: false,
            model: None,
            name: None,
            output: Output::Xbox360,
            picked_for: None,
            extra: Map::new(),
        }
    }

    /// What can be read of a controller's profiles that do not read as a whole: each profile on
    /// its own, and each field of them on its own, so one value this version cannot read costs
    /// only itself. `None` when there is nothing to read.
    pub fn salvage(v: &Value) -> Option<Profiles> {
        let Value::Object(map) = v else { return None };
        let mut rest = map.clone();
        let list = rest.remove("list");
        let mut p: Profiles = readable_fields(&rest);
        if let Some(Value::Array(list)) = list {
            let active = p.active;
            p.list = Vec::new();
            for (i, v) in list.iter().enumerate() {
                match v {
                    Value::Object(m) => p.list.push(readable_fields(m)),
                    // The one in use stays the same profile when one before it is dropped.
                    _ if i < active => p.active -= 1,
                    _ => {}
                }
            }
        }
        Some(p)
    }

    /// Whether a controller made for `form` with these profiles is left to games as it is
    /// whatever profile is in use.
    pub fn always_native(&self, form: Form) -> bool {
        self.native || form.left_as_is() && !self.xbox
    }

    /// Whether a controller made for `form` with these profiles is left to games as it is while
    /// `program` is in front and the programs `open` are running: always, for the profile in use
    /// then, or for a program of a native profile being open. A profile picked by hand for the
    /// program in front wins over that program's own.
    pub fn keeps_native(&self, form: Form, program: &str, open: &[String]) -> bool {
        let picked_away = |x: &String| self.picked_for.as_deref() == Some(x.as_str());
        self.always_native(form)
            || self.for_program(program).native
            || self.list.iter().filter(|p| p.native).flat_map(|p| &p.programs).any(|x| open.contains(x) && !picked_away(x))
    }

    /// The programs whose being open keeps the controller native.
    pub fn native_programs(&self) -> impl Iterator<Item = &String> {
        self.list.iter().filter(|p| p.native).flat_map(|p| &p.programs)
    }

    pub fn active(&self) -> &Profile {
        &self.list[self.active.min(self.list.len() - 1)]
    }

    fn active_mut(&mut self) -> &mut Profile {
        let i = self.active.min(self.list.len() - 1);
        &mut self.list[i]
    }

    /// The profile in use while `program` is in front: the first that names it, or the one the
    /// user chose. One picked from the tray or with a button while `program` is in front wins.
    pub fn in_use(&self, program: &str) -> usize {
        if !program.is_empty()
            && self.picked_for.as_deref() != Some(program)
            && let Some(i) = self.list.iter().position(|p| p.programs.iter().any(|x| x == program))
        {
            return i;
        }
        self.active.min(self.list.len() - 1)
    }

    pub fn for_program(&self, program: &str) -> &Profile {
        &self.list[self.in_use(program)]
    }

    /// Whether this is what a controller has before anything is changed, and need not be kept.
    /// Fields a newer version wrote count as a change, so they are not thrown away with it.
    pub fn is_default(&self) -> bool {
        !self.native
            && !self.native_light
            && !self.mic_control
            && !self.xbox
            && self.model.is_none()
            && self.name.is_none()
            && self.output == Output::Xbox360
            && self.extra.is_empty()
            && self.list.len() == 1
            && self.list[0] == Profile::default()
    }

    pub fn apply(&mut self, edit: Edit) {
        match edit {
            Edit::Lab(lab) => self.active_mut().lab = lab.clean(),
            // The same limit `sanitised` keeps: buttons are bits of a u64.
            Edit::Bind { button: 64.., .. } => {}
            Edit::Bind { button, action } => {
                let action = action.and_then(|a| a.sanitised());
                // A button that switches profiles is given to the others too where it is free, or
                // the profile switched to could not switch back.
                if let Some(a) = action.as_ref().filter(|a| a.switches_profile()) {
                    for p in &mut self.list {
                        p.bindings.entry(button).or_insert_with(|| a.clone());
                    }
                }
                let b = &mut self.active_mut().bindings;
                match action {
                    Some(a) => b.insert(button, a),
                    None => b.remove(&button),
                };
            }
            Edit::ClearBindings => self.active_mut().bindings.clear(),
            Edit::SetBindings(all) => {
                self.active_mut().bindings = all.into_iter().filter_map(|(b, a)| a.sanitised().map(|a| (b, a))).collect();
            }
            Edit::Letters(on) => {
                let b = &mut self.active_mut().bindings;
                for (button, action) in binding::letters() {
                    if on {
                        b.insert(button, action);
                    } else if b.get(&button) == Some(&action) {
                        b.remove(&button);
                    }
                }
            }
            Edit::Light(l) => self.active_mut().light = l,
            Edit::Brightness(b) => self.active_mut().brightness = b.clamp(MIN_BRIGHTNESS, 100),
            Edit::LowBatteryFlash(on) => self.active_mut().low_battery_flash = on,
            Edit::Rumble(r) => self.active_mut().rumble = r.min(MAX_RUMBLE),
            Edit::Gyro(g) => self.active_mut().gyro = clean_gyro(g),
            // A stick cannot both press the d-pad and be moved by the d-pad, the triggers or L1
            // and R1: the one just chosen wins.
            Edit::Sticks(s) => {
                let p = self.active_mut();
                let triggers_moved = s.triggers != p.sticks.triggers;
                p.sticks = clean_sticks(s);
                if triggers_moved && p.sticks.triggers.stick() == p.sticks.dpad {
                    p.sticks.dpad = DpadStick::Off;
                }
                free_dpad_stick(p);
            }
            Edit::Pressure(pressure) => {
                let p = self.active_mut();
                p.pressure = settle_pressure(p.pressure, clean_pressure(pressure));
                let d = p.sticks.dpad;
                if d == p.pressure.dpad || d == p.pressure.shoulders.stick() {
                    p.sticks.dpad = DpadStick::Off;
                }
            }
            Edit::Output(o) => self.output = o,
            Edit::AddProgram(i, name) => {
                let name = program_name(&name);
                // A program switches to one profile only: the last one it was given to.
                for p in &mut self.list {
                    p.programs.retain(|x| *x != name);
                }
                if let Some(p) = self.list.get_mut(i)
                    && !name.is_empty()
                    && p.programs.len() < MAX_PROGRAMS
                {
                    p.programs.push(name);
                }
            }
            Edit::RemoveProgram(i, name) => {
                if let Some(p) = self.list.get_mut(i) {
                    p.programs.retain(|x| *x != program_name(&name));
                }
            }
            Edit::Add(name) if self.list.len() < MAX_PROFILES => {
                // Programs stay with the profile that named them.
                let copy = Profile { name: clean_name(&name), programs: Vec::new(), ..self.active().clone() };
                self.list.push(copy);
                self.active = self.list.len() - 1;
            }
            Edit::Add(_) => {}
            Edit::Import(p) if self.list.len() < MAX_PROFILES => {
                let name = clean_name(&p.name);
                self.list.push(Profile { name, programs: Vec::new(), ..*p });
                self.active = self.list.len() - 1;
            }
            Edit::Import(_) => {}
            Edit::Rename(i, name) => {
                if let Some(p) = self.list.get_mut(i) {
                    p.name = clean_name(&name);
                }
            }
            Edit::Delete(i) if i < self.list.len() && self.list.len() > 1 => {
                self.list.remove(i);
                if self.active > i || self.active >= self.list.len() {
                    self.active = self.active.saturating_sub(1);
                }
            }
            Edit::Delete(_) => {}
            Edit::Select(i) if i < self.list.len() => self.active = i,
            Edit::Select(_) => {}
            Edit::Native(on) => self.native = on,
            Edit::NativeProfile(on) => self.active_mut().native = on,
            Edit::NativeLight(on) => self.native_light = on,
            Edit::MicControl(on) => self.mic_control = on,
            Edit::Xbox(on) => (self.xbox, self.native) = (on, false),
            Edit::Model(key) => self.model = key.filter(|k| !k.is_empty() && k.len() <= 40),
            Edit::Name(name) => {
                self.name = name.map(|n| n.trim().chars().take(MAX_NAME).collect::<String>()).filter(|n| !n.is_empty());
            }
            Edit::Restore(before) => {
                let mut before = before.sanitised();
                // The profile picked stays picked: since the snapshot was taken it may have been
                // switched from the tray or with a button, which Undo is not about. Only an edit
                // that added or removed profiles moved them; then it is found by what it holds.
                before.active = if before.list.len() == self.list.len() {
                    self.active
                } else {
                    let now = self.active();
                    before.list.iter().position(|p| p == now).unwrap_or(before.active)
                };
                before.picked_for = self.picked_for.take();
                *self = before;
            }
        }
    }

    /// Made valid whatever a settings file says: at least one profile, the one in use among
    /// them, assignments within their limits.
    pub fn sanitised(mut self) -> Profiles {
        self.list.truncate(MAX_PROFILES);
        if self.list.is_empty() {
            self.list.push(Profile::default());
        }
        for p in &mut self.list {
            p.name = clean_name(&p.name);
            p.brightness = p.brightness.clamp(MIN_BRIGHTNESS, 100);
            p.rumble = p.rumble.min(MAX_RUMBLE);
            p.gyro = clean_gyro(p.gyro);
            p.sticks = clean_sticks(p.sticks);
            p.pressure = settle_pressure(Pressure::default(), clean_pressure(p.pressure));
            p.lab = p.lab.clean();
            free_dpad_stick(p);
            p.programs =
                std::mem::take(&mut p.programs).iter().map(|x| program_name(x)).filter(|x| !x.is_empty()).take(MAX_PROGRAMS).collect();
            // Buttons are bits of a u64: a larger number from a damaged file would overflow.
            p.bindings = std::mem::take(&mut p.bindings)
                .into_iter()
                .filter(|&(b, _)| b < 64)
                .filter_map(|(b, a)| a.sanitised().map(|a| (b, a)))
                .collect();
        }
        self.active = self.active.min(self.list.len() - 1);
        self
    }
}

fn clean_name(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

/// A program as profiles name it: the executable's file name, lowercase.
pub fn program_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.trim().chars().filter(|c| !c.is_control()).take(MAX_PROGRAM).collect::<String>().to_lowercase()
}

fn clean_gyro(g: Gyro) -> Gyro {
    let mode = match g.mode {
        GyroMode::Holding(b) if b >= 64 => GyroMode::Off,
        m => m,
    };
    // Buttons are bits of a u64; the button that holds the gyro on cannot also stop it.
    let off_button = g.off_button.filter(|&b| b < 64 && mode != GyroMode::Holding(b));
    let acceleration = g
        .acceleration
        .map(|a| Acceleration { factor: a.factor.clamp(100, 400), from: a.from.min(300), to: a.to.min(600) })
        .filter(|a| a.to >= a.from + 10);
    Gyro {
        mode,
        sensitivity: g.sensitivity.clamp(25, 400),
        invert_y: g.invert_y,
        aim_sensitivity: g.aim_sensitivity.map(|s| s.clamp(25, 400)),
        y_scale: g.y_scale.clamp(25, 200),
        toggle: g.toggle,
        off_button,
        acceleration,
        tightening: g.tightening.min(30),
        anti_deadzone: g.anti_deadzone.min(40),
        tilt: g.tilt,
    }
}

fn clean_shape(s: Shape) -> Shape {
    Shape {
        deadzone: s.deadzone.min(Shape::MAX_DEADZONE),
        anti_deadzone: s.anti_deadzone.min(Shape::MAX_ANTI_DEADZONE),
        full_tilt: s.full_tilt.clamp(Shape::MIN_FULL_TILT, 100),
        curve: s.curve.clamp(Shape::MIN_CURVE, Shape::MAX_CURVE),
    }
}

fn clean_sticks(s: Sticks) -> Sticks {
    let m = Sticks::MAX_CENTRE;
    Sticks { left: clean_shape(s.left), right: s.right.map(clean_shape), centre: s.centre.map(|c| c.map(|v| v.clamp(-m, m))), ..s }
}

/// Nothing else moves the stick that stands in for the d-pad.
fn free_dpad_stick(p: &mut Profile) {
    let d = p.sticks.dpad;
    if d == DpadStick::Off {
        return;
    }
    if p.sticks.triggers.stick() == d {
        p.sticks.triggers = StickAxis::Off;
    }
    if p.pressure.dpad == d {
        p.pressure.dpad = DpadStick::Off;
    }
    if p.pressure.shoulders.stick() == d {
        p.pressure.shoulders = StickAxis::Off;
    }
}

/// L1 and R1 either move a stick or a trigger: whichever was just chosen.
fn settle_pressure(was: Pressure, p: Pressure) -> Pressure {
    let shoulder = |b: Option<u8>| b.is_some_and(|b| matches!(u32::from(b), button::LEFT_SHOULDER | button::RIGHT_SHOULDER));
    if p.shoulders == StickAxis::Off || !(shoulder(p.left_trigger) || shoulder(p.right_trigger)) {
        p
    } else if p.shoulders != was.shoulders {
        let free = |b: Option<u8>| b.filter(|_| !shoulder(b));
        Pressure { left_trigger: free(p.left_trigger), right_trigger: free(p.right_trigger), ..p }
    } else {
        Pressure { shoulders: StickAxis::Off, ..p }
    }
}

/// Only buttons that sense pressure can move a trigger.
fn clean_pressure(p: Pressure) -> Pressure {
    let valid = |b: Option<u8>| b.filter(|&b| crate::mapping::pressure_index(u32::from(b)).is_some());
    Pressure {
        left_trigger: valid(p.left_trigger),
        right_trigger: valid(p.right_trigger),
        start: p.start.min(Pressure::MAX_START),
        full: p.full.clamp(Pressure::MIN_FULL, 100),
        ..p
    }
}

/// The dimmest a light goes, in percent.
pub const MIN_BRIGHTNESS: u8 = 1;
/// The strongest rumble gets, in percent of what a game asks.
pub const MAX_RUMBLE: u8 = 150;

/// A motor's strength from a game, 0 to 255, at `percent` of it. Weak rumble stays felt however
/// low the percent, unless it is 0, and past 100 what is already at full stays there.
pub fn rumble(motor: u8, percent: u8) -> u8 {
    if motor == 0 || percent == 0 {
        return 0;
    }
    (u16::from(motor) * u16::from(percent) / 100).clamp(1, 255) as u8
}

/// The colour a light bar shows for `light`, with the player's colours SDL and the consoles use.
pub fn light_color(light: Light, brightness: u8, player: Option<u8>, battery: Option<u8>) -> [u8; 3] {
    const PLAYERS: [[u8; 3]; 4] = [[0x00, 0x00, 0x40], [0x40, 0x00, 0x00], [0x00, 0x40, 0x00], [0x20, 0x00, 0x20]];
    // A colour never dims to nothing: whatever is lit in it stays lit.
    let percent = u16::from(brightness.clamp(MIN_BRIGHTNESS, 100));
    let scale = |c: [u8; 3]| c.map(|v| (u16::from(v) * percent / 100).max(u16::from(v.min(1))) as u8);
    match light {
        Light::Player => PLAYERS[usize::from(player.unwrap_or(0)) % PLAYERS.len()],
        Light::Color(c) => scale(c),
        Light::Battery => {
            // Red below 15 %, through yellow at half, to green when full.
            let level = u16::from(battery.unwrap_or(100).min(100));
            let (r, g) = if level <= 15 {
                (255, 0)
            } else if level < 50 {
                (255, ((level - 15) * 255 / 35) as u8)
            } else {
                ((255 - (level - 50) * 255 / 50) as u8, 255)
            };
            scale([r, g, 0])
        }
        Light::Off => [0, 0, 0],
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_profile_goes_to_a_file_and_comes_back_as_a_new_one() {
        use crate::binding::{Action, XboxButton};
        let mut p = Profiles::new("Default".into());
        p.apply(Edit::Bind { button: 0, action: Some(Action::Xbox(XboxButton::X)) });
        p.apply(Edit::Rename(0, "Racing".into()));
        p.apply(Edit::AddProgram(0, "forza.exe".into()));
        let file = export(p.active());
        assert!(!file.contains("forza.exe"), "the programs stay on this computer");
        let back = import(&file).unwrap();
        assert_eq!(back.bindings, p.active().bindings);
        let mut other = Profiles::new("Default".into());
        other.apply(Edit::Import(Box::new(back)));
        assert_eq!((other.list.len(), other.active), (2, 1));
        assert_eq!(other.active().name, "Racing");
        assert_eq!(other.active().bindings, p.active().bindings);
        assert!(import("{}").is_err() && import("not json").is_err() && import(r#"{"kind":"something else"}"#).is_err());
    }

    #[test]
    fn undo_puts_back_what_profiles_hold_but_not_which_one_is_picked() {
        let t = std::time::Instant::now();
        let mut h = History::default();
        let mut p = Profiles::new("A".into());
        let edit = |p: &mut Profiles, h: &mut History, e: Edit| {
            h.record(p, &e, t);
            p.apply(e);
        };
        edit(&mut p, &mut h, Edit::Add("B".into()));
        edit(&mut p, &mut h, Edit::Bind { button: 16, action: Some(Action::Xbox(XboxButton::A)) });
        edit(&mut p, &mut h, Edit::Select(0));
        assert_eq!(h.len(), 2, "picking a profile is no step");
        // Switched from the tray meanwhile, for the game in front.
        p.apply(Edit::Select(1));
        p.picked_for = Some("game.exe".into());
        p.apply(h.undo().unwrap());
        assert!(p.list[1].bindings.is_empty(), "the assignment is taken back");
        assert_eq!((p.active, p.picked_for.as_deref()), (1, Some("game.exe")), "the pick stands");
        p.apply(h.undo().unwrap());
        assert_eq!((p.list.len(), p.active), (1, 0), "the profile added is gone, and the one in use is the one left");
        assert!(h.undo().is_none());

        // Deleting a profile and undoing it: the one picked now is found again by what it holds.
        let mut p = Profiles::new("A".into());
        p.apply(Edit::Add("B".into()));
        p.apply(Edit::Add("C".into()));
        p.apply(Edit::Select(2));
        let mut h = History::default();
        edit(&mut p, &mut h, Edit::Delete(0));
        assert_eq!(p.active().name, "C");
        p.apply(Edit::Select(0));
        p.apply(h.undo().unwrap());
        assert_eq!((p.list.len(), p.active().name.as_str()), (3, "B"), "B was picked after the delete");
    }

    #[test]
    fn edits_of_one_setting_in_a_row_are_one_step() {
        let t = std::time::Instant::now();
        let ms = |n| t + std::time::Duration::from_millis(n);
        let mut h = History::default();
        let mut p = Profiles::default();
        let mut edit = |p: &mut Profiles, e: Edit, at| {
            h.record(p, &e, at);
            p.apply(e);
        };
        for (i, at) in [(30, 0), (31, 400), (32, 1300), (33, 2200)] {
            edit(&mut p, Edit::Brightness(i), ms(at));
        }
        edit(&mut p, Edit::Brightness(33), ms(2300));
        edit(&mut p, Edit::Gyro(Gyro { sensitivity: 150, ..Gyro::default() }), ms(2400));
        edit(&mut p, Edit::Bind { button: 16, action: Some(Action::Off) }, ms(2500));
        edit(&mut p, Edit::Bind { button: 17, action: Some(Action::Off) }, ms(2600));
        edit(&mut p, Edit::Delete(0), ms(2700));
        assert_eq!(h.len(), 4, "typed brightness, the gyro, and each button; deleting the only profile changes nothing");
        let mut undo = |p: &mut Profiles| p.apply(h.undo().unwrap());
        undo(&mut p);
        assert_eq!(p.active().bindings.len(), 1);
        undo(&mut p);
        assert!(p.active().bindings.is_empty());
        undo(&mut p);
        assert_eq!((p.active().gyro, p.active().brightness), (Gyro::default(), 33));
        undo(&mut p);
        assert!(p.is_default(), "a value typed or dragged comes back in one step");

        let mut h = History::default();
        let p = Profiles::default();
        for i in 0..UNDO_STEPS + 10 {
            h.record(&p, &Edit::Add(format!("{i}")), t);
        }
        assert_eq!(h.len(), UNDO_STEPS);
    }

    #[test]
    fn a_profile_picked_for_the_program_in_front_wins_while_it_stays() {
        let mut p = Profiles::new("A".into());
        p.apply(Edit::Add("Shooter".into()));
        p.apply(Edit::AddProgram(1, "game.exe".into()));
        p.apply(Edit::Select(0));
        assert_eq!(p.in_use("game.exe"), 1, "the program names it");
        p.picked_for = Some("game.exe".into());
        assert_eq!(p.in_use("game.exe"), 0, "picked by hand with the game in front");
        assert_eq!(p.in_use("other.exe"), 0);
        p.picked_for = Some("other.exe".into());
        assert_eq!(p.in_use("game.exe"), 1, "picked for another program");
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("picked_for") && serde_json::from_str::<Profiles>(&text).unwrap().picked_for.is_none(), "{text}");
    }

    #[test]
    fn a_profile_switch_goes_to_every_profile_where_its_button_is_free() {
        let mut p = Profiles::new("A".into());
        p.apply(Edit::Add("B".into()));
        p.apply(Edit::Add("C".into()));
        p.apply(Edit::Bind { button: 16, action: Some(Action::Xbox(XboxButton::Y)) });
        p.apply(Edit::Select(0));
        p.apply(Edit::Bind { button: 16, action: Some(Action::NextProfile) });
        let at = |p: &Profiles, i: usize| p.list[i].bindings.get(&16).cloned();
        assert_eq!((at(&p, 0), at(&p, 1)), (Some(Action::NextProfile), Some(Action::NextProfile)));
        assert_eq!(at(&p, 2), Some(Action::Xbox(XboxButton::Y)), "a button doing something else keeps it");
        p.apply(Edit::Bind { button: 16, action: None });
        assert_eq!((at(&p, 0), at(&p, 1)), (None, Some(Action::NextProfile)), "taking it away is for one profile");
    }

    #[test]
    fn a_controller_keeps_the_name_it_is_given_and_loses_it_when_cleared() {
        let mut p = Profiles::new("Default".into());
        p.apply(Edit::Name(Some("  Bruno's pad  ".into())));
        assert_eq!(p.name.as_deref(), Some("Bruno's pad"));
        assert!(!p.is_default(), "a name alone is worth keeping");
        p.apply(Edit::Name(Some("x".repeat(100))));
        assert_eq!(p.name.as_ref().map(|n| n.chars().count()), Some(MAX_NAME));
        p.apply(Edit::Name(Some("   ".into())));
        assert_eq!(p.name, None);
        // A file from before names existed reads without one.
        let old: Profiles = serde_json::from_str(r#"{"list":[{"name":"Default"}],"active":0}"#).unwrap();
        assert_eq!(old.name, None);
    }

    #[test]
    fn undoing_a_reset_brings_the_assignments_back() {
        use crate::binding::{Action, XboxButton};
        let mut p = Profiles::new("Default".into());
        p.apply(Edit::Bind { button: 0, action: Some(Action::Xbox(XboxButton::X)) });
        p.apply(Edit::Bind { button: 1, action: Some(Action::Off) });
        let before = p.active().bindings.clone();
        p.apply(Edit::ClearBindings);
        assert!(p.active().bindings.is_empty());
        p.apply(Edit::SetBindings(before.clone()));
        assert_eq!(p.active().bindings, before);
    }
    use super::*;

    #[test]
    fn native_lighting_and_mic_control_are_opt_in_and_survive_saving() {
        let mut p = Profiles::default();
        assert!(!p.native_light && !p.mic_control);
        p.apply(Edit::NativeLight(true));
        assert!(!p.is_default());
        p.apply(Edit::MicControl(true));
        p.apply(Edit::Native(true));
        let loaded: Profiles = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(loaded.native && loaded.native_light && loaded.mic_control);
        p.apply(Edit::MicControl(false));
        assert!(p.native && p.native_light);
    }
    use crate::binding::XboxButton;

    #[test]
    fn edits_apply_to_the_profile_in_use() {
        let mut p = Profiles::new("Default".into());
        p.apply(Edit::Bind { button: 17, action: Some(Action::Xbox(XboxButton::A)) });
        p.apply(Edit::Add("Racing".into()));
        assert_eq!(p.active, 1);
        assert_eq!(p.active().bindings.len(), 1, "a new profile starts as a copy");
        p.apply(Edit::Bind { button: 17, action: None });
        assert!(p.active().bindings.is_empty());
        p.apply(Edit::Bind { button: 64, action: Some(Action::Xbox(XboxButton::A)) });
        assert!(p.active().bindings.is_empty(), "past the 64 buttons a u64 holds");
        assert_eq!(p.list[0].bindings.len(), 1);
        p.apply(Edit::Select(0));
        assert_eq!(p.active().name, "Default");
    }

    #[test]
    fn letters_and_restoring_the_defaults() {
        let mut p = Profiles::default();
        p.apply(Edit::Bind { button: 9, action: Some(Action::Xbox(XboxButton::LeftTrigger)) });
        p.apply(Edit::Letters(true));
        assert!(binding::uses_letters(&p.active().bindings) && !p.is_default());
        p.apply(Edit::Bind { button: 0, action: Some(Action::Xbox(XboxButton::Y)) });
        p.apply(Edit::Letters(false));
        let left: Vec<u8> = p.active().bindings.keys().copied().collect();
        assert_eq!(left, [0, 9], "only the swaps it made are undone");
        p.apply(Edit::ClearBindings);
        assert!(p.is_default(), "restoring the defaults leaves nothing to keep");
    }

    #[test]
    fn remapped_buttons_round_trip() {
        let mut p = Profiles::new("Zelda".into());
        p.apply(Edit::Letters(true));
        p.apply(Edit::Bind { button: 4, action: Some(Action::Keys(crate::binding::Chord { mods: 0, key: 0x4D })) });
        let text = serde_json::to_string(&p).unwrap();
        let back = serde_json::from_str::<Profiles>(&text).unwrap().sanitised();
        assert_eq!(back, p);
        assert!(!back.is_default());
    }

    /// A file as 0.8.5 writes it (an extra button assigned, the gyro and sticks set) reads as it
    /// did, and its normal buttons are themselves.
    #[test]
    fn a_profile_from_0_8_5_is_unchanged() {
        let old = r#"{"list": [{"name": "", "bindings": {"16": {"Xbox": "A"}, "17": {"Keys": {"mods": 1, "key": 65}}},
            "light": "Player", "brightness": 100, "low_battery_flash": true,
            "gyro": {"mode": "Aiming", "sensitivity": 150, "invert_y": false, "aim_sensitivity": null, "y_scale": 100,
                "toggle": false, "off_button": null, "acceleration": null, "tightening": 0, "anti_deadzone": 12, "tilt": true},
            "sticks": {"deadzone": 0, "anti_deadzone": 0, "dpad": "Off"},
            "pressure": {"left_trigger": null, "right_trigger": null, "keep_buttons": false}, "programs": []}],
            "active": 0, "native": false, "model": null, "output": "Xbox360"}"#;
        let p = serde_json::from_str::<Profiles>(old).unwrap().sanitised();
        assert_eq!(p.active().bindings.len(), 2);
        assert!(!binding::remaps_normal(&p.active().bindings));
        assert_eq!(binding::taken(&p.active().bindings), 1 << 16 | 1 << 17);
        let untouched: Profiles = serde_json::from_str(r#"{"list": [{"name": "", "bindings": {}}], "active": 0}"#).unwrap();
        assert!(untouched.sanitised().is_default());
    }

    /// What 0.8.5 does with a file that remaps the normal buttons: it has the same types, so it
    /// reads every profile and keeps the assignments, which it adds to the buttons instead of
    /// replacing them (A to B presses both).
    #[test]
    fn an_older_version_keeps_remapped_buttons() {
        let mut p = Profiles::new("Zelda".into());
        p.apply(Edit::Letters(true));
        p.apply(Edit::Add("Racing".into()));
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains(r#""bindings":{"0":{"Xbox":"B"}"#), "{text}");
        let old = serde_json::from_str::<Profiles>(&text).unwrap().sanitised();
        assert_eq!(old.list.len(), 2);
        assert_eq!(old.list[0].bindings, p.list[0].bindings);
    }

    #[test]
    fn deleting_keeps_one_and_a_valid_active() {
        let mut p = Profiles::new("A".into());
        p.apply(Edit::Delete(0));
        assert_eq!(p.list.len(), 1, "the last profile stays");
        p.apply(Edit::Add("B".into()));
        p.apply(Edit::Add("C".into()));
        p.apply(Edit::Delete(2));
        assert_eq!((p.list.len(), p.active().name.as_str()), (2, "B"));
        p.apply(Edit::Select(1));
        p.apply(Edit::Delete(0));
        assert_eq!(p.active().name, "B");
    }

    #[test]
    fn limits() {
        let mut p = Profiles::new("A".into());
        for i in 0..20 {
            p.apply(Edit::Add(format!("{i}")));
        }
        assert_eq!(p.list.len(), MAX_PROFILES);
        p.apply(Edit::Rename(0, format!(" {}\n ", "x".repeat(80))));
        assert_eq!(p.list[0].name.len(), MAX_NAME);
        let bad = Profiles { list: vec![], active: 9, ..Profiles::default() }.sanitised();
        assert_eq!((bad.list.len(), bad.active), (1, 0));
    }

    #[test]
    fn programs_pick_the_profile_in_use() {
        let mut p = Profiles::new("A".into());
        p.apply(Edit::Add("Racing".into()));
        p.apply(Edit::Select(0));
        p.apply(Edit::AddProgram(1, r"C:\Games\Forza\ForzaHorizon5.exe".into()));
        assert_eq!(p.list[1].programs, ["forzahorizon5.exe"]);
        assert_eq!(p.in_use("forzahorizon5.exe"), 1);
        assert_eq!(p.in_use("explorer.exe"), 0, "otherwise the one chosen");
        assert_eq!(p.in_use(""), 0);
        p.apply(Edit::AddProgram(0, "ForzaHorizon5.exe".into()));
        assert_eq!((p.list[0].programs.len(), p.list[1].programs.len()), (1, 0), "one program, one profile");
        p.apply(Edit::Add("Copy".into()));
        assert!(p.active().programs.is_empty(), "a copy does not take the programs");
        p.apply(Edit::RemoveProgram(0, "forzahorizon5.exe".into()));
        assert!(p.list[0].programs.is_empty());
    }

    #[test]
    fn new_settings_are_clamped_and_count_as_changes() {
        let mut p = Profiles::default();
        assert!(p.is_default());
        p.apply(Edit::Gyro(Gyro { mode: GyroMode::Aiming, sensitivity: 5000, invert_y: true, ..Gyro::default() }));
        assert_eq!(p.active().gyro.sensitivity, 400);
        assert!(!p.is_default());
        let wild = Shape { deadzone: 90, anti_deadzone: 15, full_tilt: 10, curve: 9000 };
        p.apply(Edit::Sticks(Sticks {
            left: wild,
            right: Some(Shape { full_tilt: 200, curve: 1, ..wild }),
            centre: [[30000, -100], [0, i16::MIN]],
            dpad: DpadStick::Left,
            triggers: StickAxis::RightY,
        }));
        let s = p.active().sticks;
        assert_eq!(s.left, Shape { deadzone: 40, anti_deadzone: 15, full_tilt: 50, curve: 400 });
        assert_eq!(s.right, Some(Shape { deadzone: 40, anti_deadzone: 15, full_tilt: 100, curve: 25 }));
        assert_eq!(s.centre, [[Sticks::MAX_CENTRE, -100], [0, -Sticks::MAX_CENTRE]]);
        assert_eq!((s.dpad, s.triggers), (DpadStick::Left, StickAxis::RightY));
    }

    #[test]
    fn one_shape_for_both_sticks_or_one_each() {
        let tight = Shape { deadzone: 10, ..Shape::default() };
        let s = Sticks::default().with_shape(true, tight);
        assert_eq!((s.shape(false), s.shape(true)), (tight, tight), "with one shape, either stick changes both");
        let aim = Shape { curve: 200, ..Shape::default() };
        let s = Sticks { right: Some(s.left), ..s }.with_shape(true, aim);
        assert_eq!((s.shape(false), s.shape(true)), (tight, aim));
        let s = s.with_shape(false, Shape::default());
        assert_eq!((s.shape(false), s.shape(true)), (Shape::default(), aim));
    }

    /// Sticks as 0.8.6 wrote them read the same, and 0.8.6 reads a newer file's left stick.
    #[test]
    fn sticks_from_0_8_6_and_back() {
        let old = r#"{"list": [{"sticks": {"deadzone": 8, "anti_deadzone": 20, "dpad": "Right"}}]}"#;
        let s = serde_json::from_str::<Profiles>(old).unwrap().sanitised().list[0].sticks;
        assert_eq!(
            s,
            Sticks { left: Shape { deadzone: 8, anti_deadzone: 20, ..Shape::default() }, dpad: DpadStick::Right, ..Sticks::default() }
        );
        assert!(Profiles::default().is_default(), "the new fields start as 0.8.6 behaved");

        #[derive(Deserialize, PartialEq, Debug)]
        struct Before {
            deadzone: u8,
            anti_deadzone: u8,
            dpad: DpadStick,
        }
        let new = Sticks {
            left: Shape { deadzone: 6, anti_deadzone: 10, full_tilt: 90, curve: 150 },
            right: Some(Shape { curve: 200, ..Shape::default() }),
            centre: [[1200, -800], [0, 0]],
            dpad: DpadStick::Left,
            triggers: StickAxis::RightX,
        };
        let text = serde_json::to_string(&new).unwrap();
        let before: Before = serde_json::from_str(&text).unwrap();
        assert_eq!(before, Before { deadzone: 6, anti_deadzone: 10, dpad: DpadStick::Left });
        assert_eq!(serde_json::from_str::<Sticks>(&text).unwrap(), new);
    }

    #[test]
    fn pressure_takes_only_buttons_that_sense_it() {
        let mut p = Profiles::default();
        p.apply(Edit::Pressure(Pressure { left_trigger: Some(6), right_trigger: Some(0), keep_buttons: true, ..Pressure::default() }));
        let kept = Pressure { left_trigger: None, right_trigger: Some(0), keep_buttons: true, ..Pressure::default() };
        assert_eq!(p.active().pressure, kept, "Start has none");
        assert!(!p.is_default());
        let file: Profiles = serde_json::from_str(r#"{"list": [{"pressure": {"left_trigger": 99, "right_trigger": 2}}]}"#).unwrap();
        assert_eq!(file.sanitised().list[0].pressure, Pressure { right_trigger: Some(2), ..Pressure::default() });
    }

    #[test]
    fn a_stick_is_never_both_the_dpad_and_moved_by_it() {
        let mut p = Profiles::default();
        let sticks = |dpad| Edit::Sticks(Sticks { dpad, ..Sticks::default() });
        let pressure = |dpad| Edit::Pressure(Pressure { dpad, ..Pressure::default() });
        p.apply(sticks(DpadStick::Left));
        p.apply(pressure(DpadStick::Right));
        assert_eq!((p.active().sticks.dpad, p.active().pressure.dpad), (DpadStick::Left, DpadStick::Right), "one each is fine");
        p.apply(pressure(DpadStick::Left));
        assert_eq!((p.active().sticks.dpad, p.active().pressure.dpad), (DpadStick::Off, DpadStick::Left), "the pressure took it");
        p.apply(sticks(DpadStick::Left));
        assert_eq!((p.active().sticks.dpad, p.active().pressure.dpad), (DpadStick::Left, DpadStick::Off), "and the stick took it back");
        let file = r#"{"list": [{"sticks": {"dpad": "Right"}, "pressure": {"dpad": "Right"}}]}"#;
        let both = serde_json::from_str::<Profiles>(file).unwrap().sanitised();
        assert_eq!((both.list[0].sticks.dpad, both.list[0].pressure.dpad), (DpadStick::Right, DpadStick::Off));
        let newer = r#"{"list": [{"pressure": {"dpad": "Middle", "keep_buttons": true}}]}"#;
        assert_eq!(
            serde_json::from_str::<Profiles>(newer).unwrap().list[0].pressure,
            Pressure { keep_buttons: true, ..Pressure::default() }
        );
    }

    #[test]
    fn l1_and_r1_move_a_stick_or_a_trigger() {
        let mut p = Profiles::default();
        let l1 = Some(button::LEFT_SHOULDER as u8);
        p.apply(Edit::Pressure(Pressure { left_trigger: l1, right_trigger: Some(0), ..Pressure::default() }));
        p.apply(Edit::Pressure(Pressure { shoulders: StickAxis::RightX, ..p.active().pressure }));
        let pr = p.active().pressure;
        assert_eq!((pr.left_trigger, pr.right_trigger, pr.shoulders), (None, Some(0), StickAxis::RightX), "the stick took L1");
        p.apply(Edit::Pressure(Pressure { right_trigger: Some(button::RIGHT_SHOULDER as u8), ..pr }));
        let pr = p.active().pressure;
        assert_eq!((pr.right_trigger, pr.shoulders), (Some(button::RIGHT_SHOULDER as u8), StickAxis::Off), "and RT took R1 back");
        let file = r#"{"list": [{"pressure": {"left_trigger": 9, "shoulders": "LeftY", "start": 90, "full": 10}}]}"#;
        let pr = serde_json::from_str::<Profiles>(file).unwrap().sanitised().list[0].pressure;
        assert_eq!((pr.left_trigger, pr.shoulders, pr.start, pr.full), (None, StickAxis::LeftY, 40, 50));
        let old = r#"{"list": [{"pressure": {"left_trigger": 0}}]}"#;
        assert_eq!(serde_json::from_str::<Profiles>(old).unwrap().list[0].pressure.full, 100, "older files count the whole travel");
    }

    #[test]
    fn the_dpad_stick_is_moved_by_nothing_else() {
        let mut p = Profiles::default();
        let sticks = |p: &Profiles| p.active().sticks;
        p.apply(Edit::Sticks(Sticks { dpad: DpadStick::Right, ..Sticks::default() }));
        p.apply(Edit::Sticks(Sticks { triggers: StickAxis::RightY, ..sticks(&p) }));
        assert_eq!((sticks(&p).dpad, sticks(&p).triggers), (DpadStick::Off, StickAxis::RightY), "the triggers took it");
        p.apply(Edit::Sticks(Sticks { dpad: DpadStick::Right, ..sticks(&p) }));
        assert_eq!((sticks(&p).dpad, sticks(&p).triggers), (DpadStick::Right, StickAxis::Off), "and the d-pad took it back");
        p.apply(Edit::Sticks(Sticks { triggers: StickAxis::LeftX, ..sticks(&p) }));
        assert_eq!((sticks(&p).dpad, sticks(&p).triggers), (DpadStick::Right, StickAxis::LeftX), "the other stick is free");
        p.apply(Edit::Pressure(Pressure { shoulders: StickAxis::RightX, ..Pressure::default() }));
        assert_eq!((sticks(&p).dpad, p.active().pressure.shoulders), (DpadStick::Off, StickAxis::RightX));
        p.apply(Edit::Sticks(Sticks { dpad: DpadStick::Right, ..sticks(&p) }));
        assert_eq!(p.active().pressure.shoulders, StickAxis::Off);
        let file = r#"{"list": [{"sticks": {"dpad": "Left", "triggers": "LeftX"}, "pressure": {"shoulders": "LeftY"}}]}"#;
        let pr = &serde_json::from_str::<Profiles>(file).unwrap().sanitised().list[0];
        assert_eq!((pr.sticks.dpad, pr.sticks.triggers, pr.pressure.shoulders), (DpadStick::Left, StickAxis::Off, StickAxis::Off));
    }

    #[test]
    fn the_output_is_kept_and_unknown_ones_read_as_xbox() {
        let mut p = Profiles::default();
        p.apply(Edit::Output(Output::DualShock4));
        assert!(!p.is_default(), "a controller shown as a DualShock 4 must be saved");
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Profiles>(&text).unwrap().output, Output::DualShock4);
        let newer: Profiles = serde_json::from_str(r#"{"list": [{"sticks": {"dpad": "Both"}}], "output": "DualSense"}"#).unwrap();
        assert_eq!((newer.output, newer.list[0].sticks.dpad), (Output::Xbox360, DpadStick::Off));
        p.apply(Edit::Output(Output::Xbox360));
        assert!(p.is_default());
    }

    #[test]
    fn a_newer_versions_values_lose_only_themselves() {
        let text = r#"{"list": [{"name": "Racing", "light": {"Rainbow": 3}, "gyro": {"mode": "Flick", "sensitivity": 120},
            "bindings": {"16": {"Xbox": "A"}, "17": {"Mouse": "Left"}, "19": {"Xbox": "Paddle9"}}}], "active": 0}"#;
        let p: Profiles = serde_json::from_str(text).unwrap();
        let first = &p.list[0];
        assert_eq!(first.name, "Racing");
        assert_eq!((first.light, first.gyro.mode), (Light::Player, GyroMode::Off));
        assert_eq!(first.gyro.sensitivity, 120, "the rest of the gyro is kept");
        assert_eq!(first.bindings.len(), 1, "the button this version can read is kept");
        assert_eq!(first.bindings.get(&16), Some(&Action::Xbox(XboxButton::A)));
    }

    #[test]
    fn native_is_kept_and_counts_as_a_change() {
        let mut p = Profiles::default();
        p.apply(Edit::Native(true));
        assert!(p.native && !p.is_default(), "a native controller must be saved");
        let p = p.sanitised();
        assert!(p.native, "sanitising keeps it");
        let mut p = p;
        p.apply(Edit::Native(false));
        assert!(p.is_default());
    }

    #[test]
    fn a_profile_can_keep_the_controller_native_while_it_is_in_use() {
        let mut p = Profiles::new("Xbox".into());
        p.apply(Edit::Add("Native".into()));
        p.apply(Edit::NativeProfile(true));
        p.apply(Edit::AddProgram(1, r"C:\Games\Uncharted\u4.exe".into()));
        p.apply(Edit::Select(0));
        assert!(!p.always_native(Form::Gamepad) && !p.is_default());
        assert!(!p.keeps_native(Form::Gamepad, "explorer.exe", &[]), "the profile picked is an Xbox one");
        assert!(p.keeps_native(Form::Gamepad, "u4.exe", &[]), "the game's own profile is native");
        let open = ["u4.exe".to_string()];
        assert!(p.keeps_native(Form::Gamepad, "explorer.exe", &open), "native from the moment the game is open");
        assert_eq!(p.native_programs().collect::<Vec<_>>(), ["u4.exe"]);
        p.picked_for = Some("u4.exe".into());
        assert!(!p.keeps_native(Form::Gamepad, "u4.exe", &open), "one picked by hand for the game wins");
        let back: Profiles = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(back.sanitised().list[1].native, "it is saved");
        p.apply(Edit::Select(1));
        assert!(p.keeps_native(Form::Gamepad, "", &[]));
        p.apply(Edit::NativeProfile(false));
        assert!(!p.list[1].native);
    }

    #[test]
    fn a_flight_stick_is_left_as_it_is_until_made_an_xbox_controller() {
        let mut p = Profiles::default();
        assert!(p.always_native(Form::FlightStick) && !p.always_native(Form::Gamepad));
        p.apply(Edit::Xbox(true));
        assert!(!p.always_native(Form::FlightStick) && !p.is_default(), "the choice must be saved");
        p.apply(Edit::Xbox(false));
        assert!(p.always_native(Form::FlightStick) && p.is_default());
        p.apply(Edit::Native(true));
        p.apply(Edit::Xbox(true));
        assert!(!p.native, "one switch, one meaning");
    }

    #[test]
    fn the_chosen_model_is_kept_and_counts_as_a_change() {
        let mut p = Profiles::default();
        p.apply(Edit::Model(Some("onikuma-c1".into())));
        assert!(!p.is_default(), "a chosen model must be saved");
        let text = serde_json::to_string(&p).unwrap();
        let back: Profiles = serde_json::from_str(&text).unwrap();
        assert_eq!(back.sanitised().model.as_deref(), Some("onikuma-c1"));
        p.apply(Edit::Model(Some(String::new())));
        assert!(p.model.is_none() && p.is_default());
    }

    #[test]
    fn a_file_without_native_reads_as_xbox() {
        let p: Profiles = serde_json::from_str(r#"{"list": [{"name": ""}], "active": 0}"#).unwrap();
        assert!(!p.native);
        assert!(p.is_default());
    }

    /// What 0.8.0 does with a file a newer version wrote: the field it does not know is skipped,
    /// so the controller goes back to being an Xbox controller and keeps its profiles.
    #[test]
    fn an_older_version_ignores_native() {
        #[derive(Deserialize)]
        #[serde(default)]
        struct Before {
            list: Vec<Profile>,
            active: usize,
        }
        impl Default for Before {
            fn default() -> Self {
                Before { list: vec![Profile::default()], active: 0 }
            }
        }
        let mut p = Profiles::new("Racing".into());
        p.apply(Edit::Native(true));
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains("\"native\":true"), "{text}");
        let old: Before = serde_json::from_str(&text).unwrap();
        assert_eq!((old.list[0].name.as_str(), old.active), ("Racing", 0));
    }

    #[test]
    fn light_colors() {
        assert_eq!(light_color(Light::Player, 100, Some(1), None), [0x40, 0, 0]);
        assert_eq!(light_color(Light::Color([200, 100, 0]), 50, None, None), [100, 50, 0]);
        assert_eq!(light_color(Light::Color([200, 10, 0]), 5, None, None), [10, 1, 0]);
        assert_eq!(light_color(Light::Color([200, 100, 0]), 0, None, None), [2, 1, 0], "never under 1 %");
        assert_eq!(light_color(Light::Battery, 100, None, Some(10)), [255, 0, 0]);
        assert_eq!(light_color(Light::Battery, 100, None, Some(100)), [0, 255, 0]);
        assert_eq!(light_color(Light::Off, 100, Some(0), Some(50)), [0, 0, 0]);
    }

    #[test]
    fn rumble_strength() {
        assert_eq!([0, 1, 90, 200, 255].map(|m| rumble(m, 100)), [0, 1, 90, 200, 255], "as the game asks");
        assert_eq!([0, 1, 90, 200, 255].map(|m| rumble(m, 150)), [0, 1, 135, 255, 255]);
        assert_eq!([0, 1, 90, 255].map(|m| rumble(m, 1)), [0, 1, 1, 2]);
        assert_eq!([1, 255].map(|m| rumble(m, 0)), [0, 0]);
        let mut p = Profiles::default();
        p.apply(Edit::Rumble(255));
        assert_eq!(p.active().rumble, MAX_RUMBLE);
    }

    #[test]
    fn out_of_range_buttons_from_a_file_are_dropped() {
        let p: Profiles = serde_json::from_str(
            r#"{"list": [{"bindings": {"70": {"Xbox": "A"}, "17": {"Xbox": "B"}}, "gyro": {"mode": {"Holding": 99}}}]}"#,
        )
        .unwrap();
        let p = p.sanitised();
        assert_eq!(p.list[0].bindings.keys().copied().collect::<Vec<_>>(), vec![17]);
        assert_eq!(p.list[0].gyro.mode, GyroMode::Off);
    }

    #[test]
    fn gyro_settings_are_clamped() {
        let g = clean_gyro(Gyro {
            mode: GyroMode::Holding(4),
            sensitivity: 1,
            invert_y: false,
            aim_sensitivity: Some(9000),
            y_scale: 5,
            toggle: true,
            off_button: Some(4),
            acceleration: Some(Acceleration { factor: 50, from: 200, to: 205 }),
            tightening: 200,
            anti_deadzone: 90,
            tilt: false,
        });
        assert_eq!((g.sensitivity, g.aim_sensitivity, g.y_scale), (25, Some(400), 25));
        assert_eq!((g.tightening, g.anti_deadzone), (30, 40));
        assert_eq!(g.off_button, None, "the button that holds the gyro on cannot also stop it");
        assert_eq!(g.acceleration, None, "an acceleration that ends before it starts is dropped");
        let g = clean_gyro(Gyro {
            off_button: Some(5),
            acceleration: Some(Acceleration { factor: 900, from: 20, to: 2000 }),
            ..Gyro::default()
        });
        assert_eq!(g.off_button, Some(5));
        assert_eq!(g.acceleration, Some(Acceleration { factor: 400, from: 20, to: 600 }));
        assert_eq!(clean_gyro(Gyro { off_button: Some(64), ..Gyro::default() }).off_button, None);
        assert_eq!(clean_gyro(Gyro::default()), Gyro::default());
    }

    #[test]
    fn a_profile_from_0_8_0_is_unchanged() {
        let old = r#"{"list": [{"name": "", "gyro": {"mode": "Off", "sensitivity": 100, "invert_y": false}}], "active": 0}"#;
        let p: Profiles = serde_json::from_str::<Profiles>(old).unwrap().sanitised();
        assert!(p.is_default(), "the new gyro settings start as 0.8.0 behaved");
        let old = r#"{"list": [{"gyro": {"mode": {"Holding": 9}, "sensitivity": 150, "invert_y": true}}]}"#;
        let g = serde_json::from_str::<Profiles>(old).unwrap().sanitised().list[0].gyro;
        assert_eq!(g, Gyro { mode: GyroMode::Holding(9), sensitivity: 150, invert_y: true, ..Gyro::default() });
    }

    #[test]
    fn an_older_version_reads_the_new_gyro_settings() {
        // What 0.8.0 knows of the gyro: it skips the fields it does not know.
        #[derive(Deserialize)]
        struct Old {
            mode: GyroMode,
            sensitivity: u16,
            invert_y: bool,
        }
        let g = Gyro {
            mode: GyroMode::Holding(9),
            sensitivity: 150,
            invert_y: true,
            aim_sensitivity: Some(75),
            y_scale: 50,
            toggle: true,
            off_button: Some(10),
            acceleration: Some(Acceleration::STRONG),
            tightening: 10,
            anti_deadzone: 6,
            tilt: false,
        };
        let old: Old = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!((old.mode, old.sensitivity, old.invert_y), (GyroMode::Holding(9), 150, true));
        let back: Gyro = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
    }
}
