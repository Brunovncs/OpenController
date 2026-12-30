//! The input thread. It owns SDL, the virtual controllers and hiding, and runs one loop:
//! read what the controllers sent, forward it to the virtual controllers, pass rumble back,
//! sleep about a millisecond. The UI only sends commands and reads snapshots.

use crate::binding::{self, Action, Buttons, Chord};
use crate::device::{self, Brand, Form, Identity, Link, Power};
use crate::ds3;
use crate::ds4::{self, Motion};
use crate::extras::{self, Art, Family, Features, Hint};
use crate::flydigi::{self, V1Reader, trigger};
use crate::handheld;
use crate::hiding::Hider;
use crate::hidtap::HidTap;
use crate::input::{InputSource, Pad, Stick};
use crate::keyboard::{Keyboard, Tap};
use crate::mapping::{self, PadState, RawInput, XusbReport};
use crate::models;
use crate::motion::{self, GyroAim};
use crate::platform::{
    self, BusError, DRIVER_CHOICE, DS4_OUTPUT, Feedback, Io, JOURNAL_FILE, PLAYER_SLOTS, POWER_OFF, Report, VIRTUAL_PADS, VirtualDriver,
    bluetooth, devnode,
};
use crate::plug::Plugger;
use crate::profile::{self, GyroMode, Output, Profile, Profiles};
use crate::report::{Diagnosis, GyroFacts, LightFacts, RumbleFacts};
use crate::rings;
use crate::roster::{Attached, DeviceId, Roster, SlotId};
use crate::rt;
use crate::sdl::{Event, Sdl};
use crate::side::{self, Ctx, Out, SideReader};
use crate::vbus::VBus;
#[cfg(windows)]
use crate::vigem::gone;
#[cfg(windows)]
use crate::xinput;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use crate::wire::{Driver, Live, LivePad, PadKey, PadView, Role, Snapshot};

/// Without XInput's slots there is nothing to look for: players are numbered in order.
#[cfg(not(windows))]
mod xinput {
    use crate::mapping::XusbReport;

    pub fn marker(_: u32) -> XusbReport {
        XusbReport::default()
    }

    pub fn at_rest(_: &XusbReport) -> bool {
        true
    }
}

/// How many lines of what happened a report carries.
const LOG_LINES: usize = 80;

/// How long a virtual controller waits for its physical controller to come back.
pub const GRACE: Duration = Duration::from_secs(15);
/// Poll period while a controller is connected. SDL reads the controllers' reports when polled.
const ACTIVE_PERIOD: Duration = Duration::from_millis(1);
/// Poll period with nothing connected: only hot-plug is watched.
const IDLE_PERIOD: Duration = Duration::from_millis(20);
/// How long to look for a new virtual controller's XInput slot. It takes a few milliseconds
/// normally, and seconds the first time, while Windows installs the Xbox 360 driver.
const SLOT_WAIT: Duration = Duration::from_secs(5);
/// A controller that found no slot (a fifth one) looks again when a slot is free, this briefly,
/// at growing intervals up to `SEARCH_BACKOFF_MAX`.
const RESEARCH: Duration = Duration::from_millis(100);
const SEARCH_BACKOFF_MAX: Duration = Duration::from_secs(30);
/// How often a controller without a slot checks whether one has freed up.
const FREE_SLOT_POLL: Duration = Duration::from_millis(500);
/// How often XInput is read for a marker while a slot is looked for: reading an empty slot is
/// slow, and the input thread runs every millisecond.
const MARKER_POLL: Duration = Duration::from_millis(10);
/// A controller SDL could not open is tried again after this, at growing intervals.
const OPEN_RETRY: Duration = Duration::from_millis(500);
const OPEN_RETRY_MAX: Duration = Duration::from_secs(30);
/// How long a request to turn a controller off is waited on; past it, the controller leaving
/// is taken as any other disconnect, with the grace period.
const TURN_OFF_WAIT: Duration = Duration::from_secs(10);
/// SDL stops a rumble after at most 65.5 s; a steady one is renewed well before.
const RUMBLE_MS: u32 = 20_000;
const RUMBLE_RENEW: Duration = Duration::from_secs(10);
/// The least time between two trigger effects sent to a DualSense, whose rumble from a game can
/// change them on every report.
const EFFECT_GAP: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_secs(5);
const VIEW_PERIOD: Duration = Duration::from_millis(16);
/// The same while the window is behind another one, a game most likely: it still follows, at a
/// pace that costs the game nothing.
const VIEW_PERIOD_AWAY: Duration = Duration::from_millis(250);
/// How soon after two Joy-Cons leave a pair SDL joins of them comes.
const HALVES_WAIT: Duration = Duration::from_secs(2);
/// Below this charge, a light bar set to blink does.
const LOW_BATTERY: u8 = 15;
/// The shortest time between two DualShock 4 lights sent with the rumble (`Gamepad::set_ds4_light`):
/// an animated light changes at every pass, and each report holds the controller's input up while
/// it is written.
const DS4_LIGHT_GAP: Duration = Duration::from_millis(100);
/// How often, and how many times at most, a DualShock 4 over Bluetooth that has not told its battery
/// is sent its light again. It connects with simple reports, no touchpad or battery in them, until
/// the first output report it gets, and SDL sends that one once: when it is lost, the controller
/// keeps its own blue light. Few times, as the same light sent without end stops its input (1.0.4).
const DS4_WAKE_GAP: Duration = Duration::from_millis(1500);
const DS4_WAKES: u8 = 3;
/// The strength, before the profile's, of the rumble that tries it out.
const TRY_RUMBLE: u8 = 168;
/// A report the bus refused is sent again after this.
const RESEND_PAUSE: Duration = Duration::from_millis(10);
/// How long the bus may refuse the reports of a controller it took reports for before it is taken
/// for gone and connected to again.
const BUS_LOST_AFTER: Duration = Duration::from_secs(1);
/// How far the gyro must move, in radians per second, for the window to be told: a controller
/// lying still reads a few hundredths either way.
const GYRO_DEADBAND: f32 = 0.05;
/// How long stopping waits for the input thread to close the controllers and SDL, once the
/// hidden ones are shown again. Past it the thread is left to the process's end.
const LET_GO_WAIT: Duration = Duration::from_secs(2);
/// How long stopping waits for the controllers' own writers to undo what they set (a Flydigi
/// pad's trigger effects), all at once. Past it they finish on their own, before SDL quits.
const CLOSE_WAIT: Duration = Duration::from_secs(1);
/// Stops the handheld button readers when the engine stops.
static HANDHELD_STOP: AtomicBool = AtomicBool::new(false);

pub struct Config {
    /// Where the HidHide journal is kept (Windows).
    pub data_dir: PathBuf,
    /// Hide the physical controllers that are turned into virtual ones from games.
    pub hide: bool,
    /// Each controller's profiles, by where its settings are kept (see [`binding::store_key`]).
    pub profiles: HashMap<String, Profiles>,
    /// The driver that makes the virtual controllers, where there is a choice.
    pub driver: VirtualDriver,
    /// Each Joy-Con a controller of its own, held sideways, rather than a left and a right one
    /// joined into one.
    pub split_joycons: bool,
    /// Gamepad mappings their owners made for joysticks SDL has no layout for, by GUID.
    pub mappings: BTreeMap<String, String>,
    /// How long a Bluetooth controller may go without a button pressed or a stick moved before
    /// it is turned off; never when none.
    pub turn_off_idle: Option<Duration>,
}

pub enum Command {
    TriggerPreview(PadKey, Option<[crate::lab::TriggerEffect; 2]>),
    SetHiding(bool),
    /// Rumble a controller briefly, to tell which one is which.
    Identify(PadKey),
    /// Rumble a controller as strongly as its profile has games do.
    TryRumble(PadKey),
    /// Changes the lights round its sticks, in the controller's own memory.
    StickLights(PadKey, u8, crate::rings::Lights),
    /// Put another of an Ultimate 2 Wireless's own profiles in use, from 0.
    OwnProfile(PadKey, u8),
    /// Turn a Bluetooth controller off.
    PowerOff(PadKey),
    /// How long a Bluetooth controller may go unused before it is turned off, or never. Counted
    /// again from now for every controller, so picking a shorter time turns none off at once.
    TurnOffIdle(Option<Duration>),
    /// Whether someone is looking: live input in snapshots is only kept up to date then.
    Watch(bool),
    /// Whether the window looking is the one in front; behind, live input comes less often.
    Focused(bool),
    /// Replaces the profiles of the controllers whose settings are kept under this key.
    SetProfiles(String, Profiles),
    /// The program in front changed (its executable's name, lowercase): profiles that name it
    /// take over.
    Foreground(String),
    /// The programs open that a profile with native mode names, sorted: their controllers are
    /// left as they are from the moment the program starts, before it comes to the front.
    Running(Vec<String>),
    /// Two controllers trade players: each takes the other's virtual controller, so no game
    /// sees a controller leave.
    SwapPlayers(PadKey, PadKey),
    /// What SDL says about a controller and what happened lately, for a report on it, with its
    /// device path for the caller to look up in the device tree away from the input thread.
    Diagnose(PadKey, Sender<Option<(Diagnosis, String)>>),
    /// The controller whose joystick is read by its own numbering while a report on it is open,
    /// or none.
    RawInput(Option<PadKey>),
    /// Makes the virtual controllers again with this driver, the one in use too. Choosing VIIPER
    /// again after it failed tries it again.
    SetVirtualDriver(VirtualDriver),
    /// Splits every pair of Joy-Cons into two controllers held sideways, or joins them again.
    /// The left Joy-Con keeps the pair's player, and a pair its left Joy-Con's.
    SplitJoyCons(bool),
    /// Replaces the gamepad mappings owners made, by GUID. A joystick whose mapping is new
    /// becomes a gamepad; one whose mapping was taken away is a joystick without a layout again.
    SetMappings(BTreeMap<String, String>),
    /// Sets aside the layout of the joysticks with this GUID, so their owner can map them: they are
    /// joysticks without a layout until a mapping is made, the layout is put back, they connect
    /// again or the window closes.
    SetAside(String),
    /// Gives the joysticks with this GUID the layout set aside back.
    PutBack(String),
    /// Tells a Flydigi pad in its 360 mode to switch to its Android mode (`flydigi::ANDROID_KNOCK`).
    FlydigiAndroidMode(PadKey),
}

/// What the input thread published last: a snapshot, and the live input that came after it.
#[derive(Clone, Default)]
struct Published {
    snapshot: Arc<Snapshot>,
    live: Option<Arc<Live>>,
}

pub struct Engine {
    tx: Sender<Msg>,
    shared: Arc<Mutex<Published>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Told once the virtual controllers are unplugged and the hidden ones shown again; closed
    /// without a word when the thread ends otherwise.
    shown: Receiver<()>,
}

enum Msg {
    Command(Command),
    Quit,
}

impl Engine {
    /// Starts the input thread. `on_change` is called from it whenever the snapshot or the live
    /// input after it changes.
    pub fn start(config: Config, on_change: impl Fn() + Send + 'static) -> Engine {
        let (tx, rx) = unbounded();
        let (shown_tx, shown) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Mutex::new(Published::default()));
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("open-controller-input".into())
            .spawn(move || run(config, rx, s, Box::new(on_change), shown_tx))
            .expect("could not start the input thread");
        Engine { tx, shared, thread: Mutex::new(Some(thread)), shown }
    }

    /// A copy of the last snapshot, with the live input that came after it.
    pub fn snapshot(&self) -> Snapshot {
        let (snapshot, live) = self.published();
        let mut s = Arc::unwrap_or_clone(snapshot);
        if let Some(l) = live {
            s.apply_live(&l);
        }
        s
    }

    /// The last snapshot and the live input that came after it, if any, shared rather than
    /// copied. A new snapshot is a new `Arc`.
    pub fn published(&self) -> (Arc<Snapshot>, Option<Arc<Live>>) {
        self.shared.lock().map(|p| (p.snapshot.clone(), p.live.clone())).unwrap_or_default()
    }

    /// How many controllers the last snapshot lists, without copying it.
    pub fn pad_count(&self) -> usize {
        self.shared.lock().map(|p| p.snapshot.pads.len()).unwrap_or(0)
    }

    /// Asks the input thread about a controller and looks it up in the device tree here. `None`
    /// when it is not connected or the thread does not answer within two seconds.
    pub fn diagnose(&self, key: PadKey) -> Option<Diagnosis> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.send(Command::Diagnose(key, tx));
        let (mut d, path) = rx.recv_timeout(Duration::from_secs(2)).ok()??;
        d.facts.devices = devnode::ancestry(&path);
        let known: Vec<String> = crate::report::CONTROLLER_PROGRAMS.iter().map(|p| p.to_string()).collect();
        d.programs = crate::proc::running(&known);
        #[cfg(windows)]
        {
            d.hidhide_allowed = crate::hidhide::HidHide::open().and_then(|h| h.whitelist()).ok().map(|list| {
                // By file name, once each: the same program is often let in from several
                // folders.
                let mut names: Vec<String> = list.iter().map(|p| profile::program_name(p)).collect();
                names.sort();
                names.dedup();
                names
            });
        }
        #[cfg(target_os = "linux")]
        {
            d.facts.nodes = crate::linux::grab::node_states(&path);
        }
        if d.facts.devices.is_empty() && device::is_xinput_path(&path) {
            d.facts.xinput_devices = devnode::xinput_devices();
        }
        Some(d)
    }

    pub fn send(&self, c: Command) {
        let _ = self.tx.send(Msg::Command(c));
    }

    /// Unplugs the virtual controllers, shows the hidden ones again and waits for the thread.
    /// Showing the controllers again is waited for whatever it takes; the rest only so long, as
    /// closing a controller stuck in a slow rumble request can take as long as that request.
    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Quit);
        let thread = self.thread.lock().ok().and_then(|mut t| t.take());
        let Some(t) = thread else { return };
        let _ = self.shown.recv();
        let until = Instant::now() + LET_GO_WAIT;
        while !t.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        if t.is_finished() {
            let _ = t.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What a controller is, kept for its slot while it is away.
#[derive(Clone)]
struct Model {
    name: String,
    brand: Brand,
    vendor: u16,
    product: u16,
    family: Family,
    art: Art,
    form: Form,
    extras: Vec<u8>,
    features: Features,
    hint: Option<Hint>,
    store: String,
    /// A Joy-Con on its own: its device path, as a pair of Joy-Cons names its halves.
    half: Option<String>,
    /// The GUID SDL keys its mappings by.
    guid: String,
}

impl Model {
    /// What a Flydigi pad's model adds to what SDL said: an Apex 2's drawing, and with its own
    /// report open (`port`) its extra buttons and air mouse; the triggers of an Apex 3, 4 or 5 it
    /// can write to; on the receiver, its name.
    fn apply_flydigi_kind(&mut self, kind: flydigi::Kind, receiver: bool, port: bool) {
        if kind == flydigi::Kind::Apex2 {
            self.family = Family::FlydigiApex2;
            self.art = extras::art(self.family, self.vendor, self.product);
            if port {
                self.extras = flydigi::extras(&self.extras, receiver);
                self.features.motion = true;
            }
        }
        self.features.force_triggers |= kind.force_triggers() && port;
        if receiver && let Some(n) = kind.name() {
            self.name = n.to_string();
        }
    }
}

/// What the engine keeps of a slot beside the roster, for as long as the roster has it.
struct SlotState {
    /// What its controller is, still shown while it is away.
    model: Model,
    /// Its virtual controller, once plugged in.
    target: Option<Target>,
    /// When making its virtual controller last failed: it is tried again after `RETRY`.
    failed_at: Option<Instant>,
}

impl SlotState {
    /// Whether its controller is kept native while `foreground` is in front: no virtual
    /// controller, not hidden, and nothing written to it.
    fn native(&self, profiles: &HashMap<String, Profiles>, foreground: &str, running: &[String]) -> bool {
        native(profiles, &self.model.store, self.model.form, foreground, running)
    }
}

/// What a controller's profiles say while they and the program in front stay as they are, worked
/// out again only when either changes (`Core::resolve_profiles`) rather than at every pass.
#[derive(Clone, Default)]
struct Resolved {
    /// The profile in use; `None` while nothing is saved for the controller.
    profile: Option<Arc<Profile>>,
    /// The buttons that repeat Xbox buttons while held (`binding::repeats`).
    repeats: u64,
    /// Whether its mic button mutes the microphone: asked for, and given nothing else to do.
    mic: bool,
}

impl Resolved {
    fn of(profiles: Option<&Profiles>, foreground: &str) -> Resolved {
        let Some(profiles) = profiles else { return Resolved::default() };
        let profile = profiles.for_program(foreground);
        Resolved {
            repeats: binding::repeats(&profile.bindings),
            mic: profiles.mic_control && !profile.bindings.contains_key(&(mapping::button::MISC1 as u8)),
            profile: Some(Arc::new(profile.clone())),
        }
    }
}

/// A connected device, as SDL sees it.
struct Phys {
    tools: Tools,
    pad: Box<dyn Pad>,
    model: Model,
    /// What its profiles say now.
    resolved: Resolved,
    link: Link,
    identity: Identity,
    /// SDL's device path, read once: it never changes while the device is connected.
    path: String,
    /// Device instance ids, for HidHide: the device's, or both Joy-Cons' of a pair.
    instances: Vec<String>,
    kind: Kind,
    state: PadState,
    power: Power,
    /// The colour last given its light bar.
    led: Option<[u8; 3]>,
    /// When it arrived, when its light bar was first given a colour and how many were sent since,
    /// for a report.
    arrived: Instant,
    led_first: Option<Instant>,
    led_sends: u32,
    /// The rumble a game last had it make and when, and how many there were, for a report.
    rumbled: Option<((u8, u8), Instant)>,
    rumbles: u32,
    /// The colour last sent to a DualShock 4 with the rumble in one report, and when.
    ds4_light: Option<([u8; 3], Instant)>,
    /// How many times it was sent its light again to leave its simple reports (`DS4_WAKES`).
    ds4_wakes: u8,
    motion: MotionState,
    /// Its joystick by its own numbering, read only while a report on it is open.
    raw: RawInput,
    /// Since when it holds buttons that repeat Xbox buttons, and whether those were last sent down.
    repeat: Option<(Instant, bool)>,
    flydigi: flydigi::side::Link,
    /// What OpenController reads and writes beside SDL, through a handle of its own.
    side: Option<Box<dyn SideReader>>,
    /// The lights round its sticks, for one that may have them.
    rings: Option<rings::Link>,
    /// It has shown it is there. False for a PlayStation 2 adapter's port and a SCUF Omega's
    /// receiver until a button or stick moves (see [`Role::Idle`]).
    woke: bool,
    /// When a person last pressed a button, touched its pad or moved a stick past its noise,
    /// whether a game plays with it or not. Motion does not count: a controller left on a sofa
    /// still feels it.
    touched: Instant,
}

/// A controller's gyro and accelerometer.
#[derive(Default)]
struct MotionState {
    /// Whether its gyro reports are on, whether a toggle turned the gyro on, the gyro's push on
    /// the right stick and when it was last read.
    gyro_on: bool,
    gyro_toggled: bool,
    /// Whether the gyro moved the stick at the last report, for the window.
    gyro_active: bool,
    aim: GyroAim,
    aim_out: (i16, i16),
    aim_at: Option<Instant>,
    /// The gyro's last reading while its reports are on, and SDL's error when turning them on
    /// failed, for reports.
    rate: Option<[f32; 3]>,
    gyro_error: Option<String>,
    /// The gyro reading the window was last told of, which noise does not move.
    rate_shown: Option<[f32; 3]>,
    /// Whether its accelerometer's reports are on, for a virtual DualShock 4, and their last
    /// reading in m/s².
    accel_on: bool,
    accel: Option<[f32; 3]>,
}

impl MotionState {
    /// The gyro no longer pushes the right stick.
    fn stop_aim(&mut self) {
        self.aim.reset();
        self.aim_out = (0, 0);
        self.aim_at = None;
    }

    /// Its sensors were turned on or off: nothing read before counts.
    fn reset(&mut self) {
        self.stop_aim();
        self.gyro_active = false;
        self.rate = None;
        self.accel = None;
    }

    /// What its motion sensors read, for a virtual DualShock 4: at rest when they are off.
    fn reading(&self) -> Motion {
        Motion { gyro: self.rate.unwrap_or(Motion::REST.gyro), accel: self.accel.unwrap_or(Motion::REST.accel) }
    }
}

/// Whether the controller can be turned off from here: connected over Bluetooth, with its address
/// known, on a system that drops a link. Windows drops only classic links: for one over Bluetooth
/// LE its radios answer that the device is not connected, so an LE controller stays on there.
/// The lights round its sticks, which also tell an Ultimate 2 Wireless from the Pro 3 of the same
/// ids.
fn show_rings(view: &mut PadView, p: Option<&Phys>) {
    view.rings = p.and_then(|p| p.rings.as_ref()?.seen());
    if view.rings.is_some() && models::lookup(view.vendor, view.product).is_some_and(|m| m.3 == view.name) {
        view.name = "8BitDo Ultimate 2 Wireless".into();
    }
}

fn can_power_off(p: &Phys) -> bool {
    POWER_OFF && p.link == Link::Bluetooth && !device::is_bluetooth_le_path(&p.path) && device::bluetooth_address(&p.identity).is_some()
}

/// Whether OpenController drives this pad's triggers itself: a Flydigi Apex 3, 4 or 5 it has a
/// way to write to.
fn flydigi_triggers(p: &Phys) -> bool {
    p.model.features.force_triggers
        && p.flydigi.kind.is_some_and(|k| k.force_triggers())
        && p.side.as_ref().is_some_and(|s| s.drives_triggers())
}

struct Tools {
    runtime: crate::lab::Runtime,
    trial: Option<(Instant, [crate::lab::TriggerEffect; 2])>,
    last_effect: Option<([crate::lab::TriggerEffect; 2], Instant)>,
    /// The game's rumble last sent to the triggers' motors, and when.
    trigger_rumble: Option<([u8; 2], Instant)>,
    error: Option<String>,
    activity: Instant,
    motion_accel: Option<[f32; 3]>,
    motion_us: u64,
    touches: [bool; 2],
    touch_ids: [u8; 2],
    mouse_on: bool,
    /// Its buttons at the last pass, for the presses of a connection that just took its slot.
    seen: u64,
}
impl Tools {
    fn wanted(&mut self, cfg: crate::lab::Config, owned: bool, now: Instant) -> ([crate::lab::TriggerEffect; 2], bool) {
        let expired = self.trial.is_some_and(|(until, _)| now >= until);
        if expired || !owned {
            self.trial = None;
        }
        let effects = if owned {
            self.trial.map(|(_, e)| e).unwrap_or(if cfg.adaptive_enabled { cfg.adaptive } else { Default::default() })
        } else {
            Default::default()
        };
        (effects, expired)
    }
    fn new(now: Instant) -> Self {
        Self {
            runtime: Default::default(),
            trial: None,
            last_effect: None,
            trigger_rumble: None,
            error: None,
            activity: now,
            motion_accel: None,
            motion_us: 0,
            touches: [false; 2],
            touch_ids: [0, 1],
            mouse_on: false,
            seen: 0,
        }
    }
}

impl Phys {
    /// A game's rumble, large and small motor, as strong as the profile in use has it.
    fn strength(&self, (large, small): (u8, u8)) -> (u8, u8) {
        let percent = self.resolved.profile.as_deref().map_or(100, |pr| pr.rumble);
        (profile::rumble(large, percent), profile::rumble(small, percent))
    }

    /// What its side reader is told of it.
    fn ctx(&self, tilt: bool) -> Ctx {
        Ctx {
            apex2: self.model.family == Family::FlydigiApex2,
            takes_report: self.flydigi.takes_report,
            native: self.kind == Kind::Native,
            gyro_on: self.motion.gyro_on,
            tilt,
        }
    }

    fn side_kind(&self) -> Option<side::Kind> {
        self.side.as_ref().map(|s| s.kind())
    }

    /// Its state as SDL has it, with what its side reader adds: an Apex 2's own report in place
    /// of what SDL reads wrong, a handheld's own buttons. Should an Apex 2's report not open, its
    /// triggers are at least released rather than held.
    fn read_pad(&mut self, now: Instant) {
        self.pad.read(&mut self.state);
        self.flydigi.sdl_state = self.state;
        let cx = self.ctx(false);
        match &self.side {
            Some(s) => s.apply(&cx, &mut self.state, now),
            None if cx.apex2 && cx.takes_report => flydigi::Apex2::default().apply(&mut self.state),
            None => {}
        }
    }

    /// Reads the gyro and the accelerometer, while they are on: SDL's, or what its side reader
    /// reads in their place (a DualShock 3's motion, an Apex 2's air mouse).
    fn read_motion(&mut self, now: Instant, tilt: bool) {
        let cx = self.ctx(tilt);
        let m = &mut self.motion;
        match self.side.as_mut().and_then(|s| s.motion(&cx, now)) {
            Some(sensed) => (m.rate, m.accel) = (sensed.rate, sensed.accel),
            None => {
                m.rate = self.pad.gyro();
                m.accel = if m.accel_on { self.pad.accel() } else { None };
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Drives a slot, and so a virtual controller.
    Slot(SlotId),
    /// An XInput controller of its own.
    Native,
    /// One of the virtual controllers, read back through XInput: ignored.
    Own,
    /// An XInput device seen while a virtual controller's slot is still unknown; it cannot be
    /// told apart from that controller yet.
    Pending,
}

/// A joystick SDL has no button layout for, open to show what it sends.
struct Unmapped {
    name: String,
    guid: String,
    vendor: u16,
    product: u16,
    form: Form,
    /// SDL's device path, for the device tree in a report.
    path: String,
    js: Option<Box<dyn Stick>>,
    raw: RawInput,
}

/// Who holds a key down: a slot (its virtual controller's controller), or an XInput controller
/// of its own (a handheld's built-in one).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Owner {
    Slot(SlotId),
    Device(DeviceId),
}

/// A virtual controller.
struct Target {
    serial: u32,
    /// An Xbox 360 controller or a DualShock 4. Only an Xbox one has an XInput slot to find.
    output: Output,
    search: Search,
    /// What the game should see.
    want: Report,
    /// What the bus last took. Right after plugging in, it refuses a report or two until the
    /// Xbox 360 driver has opened the controller; a refused report is sent again shortly.
    last: Option<Report>,
    /// Whether the bus has taken a report for it, and while it refuses them, since when and
    /// when to try again.
    accepted: bool,
    refused: Option<(Instant, Instant)>,
    rumble: (u8, u8),
    rumble_sent: Instant,
    rumble_to: Option<DeviceId>,
    listener: Option<JoinHandle<()>>,
}

/// Where a virtual controller stands with its player: the XInput slot games see it in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Search {
    /// Its player: the XInput slot found, or outside Windows its place in order.
    Found(u8),
    /// Its XInput slot is looked for: the marker report it shows meanwhile, until when, and when
    /// XInput is read for the marker next. Input waits until the slot is found; XInput devices
    /// seen meanwhile wait to be classified. A later look (`research`), by a controller already in
    /// use without a slot, shows its marker only while the controller is at rest, and is given up
    /// once it is not. `backoff` is how long to wait should this look find nothing.
    Looking { marker: XusbReport, until: Instant, next_look: Instant, research: bool, backoff: Duration },
    /// No slot (a fifth controller): when to look again, and the interval after that.
    Waiting { next: Instant, backoff: Duration },
    /// Nothing to look for: a DualShock 4, or outside Windows, not numbered yet.
    Unsought,
}

impl Target {
    fn player(&self) -> Option<u8> {
        match self.search {
            Search::Found(player) => Some(player),
            _ => None,
        }
    }

    /// What it should show now: its marker while its slot is looked for, its input otherwise. A
    /// later look never takes the place of input in use.
    fn showing(&self) -> Report {
        match self.search {
            Search::Looking { marker, research, .. } if !research || self.at_rest() => Report::Xusb(marker),
            _ => self.want,
        }
    }

    /// Whether its input is one games read as untouched, which the marker can stand in for.
    fn at_rest(&self) -> bool {
        matches!(self.want, Report::Xusb(r) if xinput::at_rest(&r))
    }
}

struct Core {
    desktop: crate::desktop::Desktop,
    dsu: crate::dsu::Server,
    dsu_seen: crate::dsu::Status,
    dsu_slots: [Option<String>; 4],
    dsu_at: Instant,
    dsu_on: bool,
    lights_at: Instant,
    microphone: crate::microphone::Monitor,
    microphone_seen: Option<bool>,
    bus: Option<Arc<VBus>>,
    connect: Box<Connect>,
    /// Read once on connecting: the device tree is slow to query, and this is the input thread.
    bus_version: Option<String>,
    bus_error: Option<Driver>,
    bus_retry: Instant,
    /// Why the bus seems gone, from the reports it refused; it is connected to again.
    bus_refused: Option<String>,
    /// The driver chosen, the one making the controllers, and why VIIPER is not when it was
    /// chosen and failed. It is tried once per choice.
    driver: VirtualDriver,
    bus_driver: VirtualDriver,
    viiper_error: Option<String>,
    io: Io,
    /// Plugs virtual controllers in away from this thread; there once the bus is.
    plugger: Option<Plugger>,
    /// HidHide, on a thread of its own.
    hider: Hider,
    hiding: bool,
    roster: Roster,
    phys: HashMap<DeviceId, Phys>,
    unmapped: HashMap<DeviceId, Unmapped>,
    /// Gamepad mappings owners made, by GUID, and the GUIDs whose mapping was taken away while
    /// running: SDL cannot forget a mapping, so joysticks with one are kept as unmapped here.
    mappings: BTreeMap<String, String>,
    forgotten: HashSet<String>,
    /// The GUIDs whose layout is out of the way while their owner maps them.
    aside: HashSet<String>,
    /// Controllers SDL could not open: when to try again, and the interval after that.
    unopened: Vec<(DeviceId, Instant, Duration)>,
    /// Each slot of the roster's controller and virtual controller.
    slots: HashMap<SlotId, SlotState>,
    feedback_tx: Sender<Feedback>,
    feedback_rx: Receiver<Feedback>,
    /// Controllers rumbling to be identified, and until when.
    identify: Vec<(DeviceId, Instant)>,
    /// Devices turned off from here: when one leaves and its slot is empty, the virtual
    /// controller is unplugged at once, without the grace period.
    turning_off: Vec<(DeviceId, Instant)>,
    /// How long a Bluetooth controller may go unused before it is turned off (see
    /// [`Phys::touched`]).
    turn_off_idle: Option<Duration>,
    /// Drops a Bluetooth link by the device's address, away from this thread.
    disconnect: Box<dyn Fn(u64) + Send>,
    /// Joy-Cons that just left: SDL takes away the two it joins just before the pair comes.
    /// Whether each is a right one, its device path, and when it left.
    gone_halves: Vec<(bool, String, Instant)>,
    /// Each controller's profiles. Changed only through `set_profiles`, which works out again what
    /// each controller's say (`Phys::resolved`).
    profiles: HashMap<String, Profiles>,
    /// Whether a profile in use sends its controller's motion to DSU clients.
    dsu_enabled: bool,
    keyboard: Keyboard,
    /// Keys held down for extra buttons that are held down, to be let go with them.
    held: Vec<(Owner, u8, Chord)>,
    /// The Xbox buttons a macro holds down right now, by the controller that played it.
    macro_held: HashMap<DeviceId, Buttons>,
    started: Instant,
    /// The program in front, which can switch profiles. Changed only through `set_foreground`, as
    /// `profiles` is through `set_profiles`.
    foreground: String,
    /// The programs open that a profile with native mode names (`Command::Running`).
    running: Vec<String>,
    /// The handheld PC this is, if any, and what its built-in controller's own buttons hold.
    handheld: Option<&'static handheld::Machine>,
    handheld_rx: Receiver<handheld::Held>,
    handheld_held: Rc<Cell<handheld::Held>>,
    /// Before `sdl`, so it is let go of before SDL quits.
    _handheld_reader: Option<handheld::Reader>,
    updated: Vec<DeviceId>,
    /// Slots to send once the pass has worked out their controllers' output.
    resend_due: Vec<SlotId>,
    tool_ids: Vec<DeviceId>,
    /// Controllers coming and going, for reports: the last `LOG_LINES`.
    log: VecDeque<String>,
    /// Someone has the window in front of them.
    looking: bool,
    changed: bool,
    input_changed: bool,
    /// The controller a report is open on, whose joystick is read by its own numbering.
    raw_watch: Option<PadKey>,
    /// Its HID device, opened beside SDL's while the report is open; `None` inside when it has
    /// none to open.
    hid_tap: Option<(DeviceId, Option<HidTap>)>,
    /// Flydigi's programs, looked for while one of its pads is connected.
    flydigi_programs: flydigi::Programs,
    /// Whether Flydigi's app for the older pads is running, while one of those is here.
    flydigi_app: bool,
    /// Whether Flydigi's current app runs, while a pad whose triggers OpenController drives is here.
    flydigi_station: bool,
    /// Trigger effects from game mods made for Flydigi's app, while a pad that takes them is here.
    mods: trigger::Mods,
    /// Whether a mod's packet was logged since the port opened.
    mods_heard: bool,
    /// Last, so it is dropped last: SDL_Quit must come after every gamepad is closed.
    sdl: Box<dyn InputSource>,
}

/// Connects to the virtual controller bus that driver makes: the system's, or a test's stand-in.
type Connect = dyn Fn(VirtualDriver) -> Result<VBus, BusError>;

/// The handheld PC this is, if any, and the threads reading its own buttons.
struct Handheld {
    machine: Option<&'static handheld::Machine>,
    rx: Receiver<handheld::Held>,
    reader: Option<handheld::Reader>,
}

fn run(config: Config, rx: Receiver<Msg>, shared: Arc<Mutex<Published>>, on_change: Box<dyn Fn() + Send>, shown: Sender<()>) {
    let _boost = rt::boost_current_thread();
    let mut pacer = rt::Pacer::new();
    let publish = |p: Published| {
        if let Ok(mut g) = shared.lock() {
            *g = p;
        }
        on_change();
    };
    let whole = |s: Snapshot| Published { snapshot: Arc::new(s), live: None };

    let sdl = match Sdl::init(config.split_joycons) {
        Ok(s) => s,
        Err(e) => {
            publish(whole(Snapshot { sdl_error: Some(e), ..Snapshot::default() }));
            // Nothing to do but wait to be stopped; the window's requests change nothing.
            while let Ok(m) = rx.recv() {
                if matches!(m, Msg::Quit) {
                    break;
                }
            }
            return;
        }
    };
    let _ = std::fs::create_dir_all(&config.data_dir);
    let hider = Hider::start(config.data_dir.join(JOURNAL_FILE));
    let (handheld_tx, handheld_rx) = unbounded();
    HANDHELD_STOP.store(false, Ordering::Relaxed);
    let handheld_reader = handheld::start(handheld_tx, &HANDHELD_STOP);
    let handheld = Handheld { machine: handheld::this_machine(), rx: handheld_rx, reader: handheld_reader };
    let connect = |d| platform::connect_bus(d).map(|b| VBus::Real(Arc::new(b)));
    let mut core = Core::new(config, Box::new(sdl), hider, Box::new(connect), handheld);
    // Before the first events are read: a joystick one of these maps comes as a gamepad.
    for line in core.mappings.values() {
        core.sdl.add_mapping(line);
    }
    core.connect_bus();

    let mut watching = false;
    let mut focused = true;
    let mut last_view = Instant::now() - VIEW_PERIOD;
    let mut last_countdown = Instant::now();
    let mut last = Arc::new(Snapshot::default());
    'run: loop {
        let now = Instant::now();
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Quit => break 'run,
                Msg::Command(Command::Watch(on)) => {
                    watching = on;
                    if !on {
                        core.raw_watch = None;
                        core.hid_tap = None;
                        // Nobody is left to map them.
                        for guid in core.aside.clone() {
                            core.put_back(&guid);
                        }
                    }
                    focused = true;
                    core.changed = true;
                }
                Msg::Command(Command::Focused(on)) => focused = on,
                Msg::Command(c) => core.command(c, now),
            }
        }
        core.looking = watching && focused;
        core.pass(now, watching);

        let waiting = core.roster.slots().iter().any(|s| s.lost_since.is_some());
        let countdown = waiting && now.duration_since(last_countdown) >= Duration::from_millis(500);
        let view_period = if focused { VIEW_PERIOD } else { VIEW_PERIOD_AWAY };
        let live = watching && core.input_changed && now.duration_since(last_view) >= view_period;
        if core.changed || countdown {
            let p = whole(core.snapshot(now));
            last = p.snapshot.clone();
            publish(p);
            core.changed = false;
            core.input_changed = false;
            last_view = now;
            if countdown {
                last_countdown = now;
            }
        } else if live {
            // Only what moves: the rest of the snapshot stays as it was.
            publish(Published { snapshot: last.clone(), live: Some(Arc::new(core.live(&last.pads))) });
            core.input_changed = false;
            last_view = now;
        }

        let period = if core.phys.is_empty() && core.targets().next().is_none() { IDLE_PERIOD } else { ACTIVE_PERIOD };
        pacer.wait(period);
    }
    HANDHELD_STOP.store(true, Ordering::Relaxed);
    core.shutdown();
    let _ = shown.send(());
    // Closing a controller waits for SDL's lock, which a rumble request still being sent holds.
    core.phys.clear();
    publish(Published::default());
}

impl Core {
    /// The engine's state before the first pass, reading controllers from `sdl` and making
    /// virtual ones on the bus `connect` connects to.
    fn new(config: Config, sdl: Box<dyn InputSource>, hider: Hider, connect: Box<Connect>, handheld: Handheld) -> Core {
        let (feedback_tx, feedback_rx) = unbounded();
        Core {
            desktop: crate::desktop::Desktop::start(),
            dsu: crate::dsu::Server::start(),
            dsu_seen: Default::default(),
            dsu_slots: Default::default(),
            dsu_at: Instant::now(),
            dsu_on: false,
            lights_at: Instant::now(),
            microphone: crate::microphone::Monitor::start(),
            microphone_seen: None,
            bus: None,
            connect,
            bus_version: None,
            bus_error: None,
            bus_retry: Instant::now(),
            bus_refused: None,
            driver: config.driver,
            bus_driver: VirtualDriver::ViGEmBus,
            viiper_error: None,
            io: Io::new(),
            plugger: None,
            hider,
            hiding: config.hide,
            roster: Roster::new(GRACE),
            phys: HashMap::new(),
            unmapped: HashMap::new(),
            mappings: config.mappings,
            forgotten: HashSet::new(),
            aside: HashSet::new(),
            unopened: Vec::new(),
            slots: HashMap::new(),
            feedback_tx,
            feedback_rx,
            identify: Vec::new(),
            turning_off: Vec::new(),
            turn_off_idle: config.turn_off_idle,
            // A blocking request to each radio, or a program to wait for.
            disconnect: Box::new(|a| {
                std::thread::spawn(move || {
                    if !bluetooth::disconnect(a) {
                        crate::oc_log!("Bluetooth: no radio dropped the link to {a:012X}");
                    }
                });
            }),
            gone_halves: Vec::new(),
            dsu_enabled: dsu_enabled(&config.profiles, ""),
            profiles: config.profiles,
            keyboard: Keyboard::start(),
            held: Vec::new(),
            macro_held: HashMap::new(),
            started: Instant::now(),
            foreground: String::new(),
            running: Vec::new(),
            handheld: handheld.machine,
            handheld_rx: handheld.rx,
            handheld_held: Rc::default(),
            _handheld_reader: handheld.reader,
            updated: Vec::with_capacity(16),
            resend_due: Vec::with_capacity(8),
            tool_ids: Vec::with_capacity(16),
            log: VecDeque::new(),
            looking: false,
            changed: true,
            input_changed: false,
            raw_watch: None,
            hid_tap: None,
            flydigi_programs: flydigi::Programs::start(),
            flydigi_app: false,
            flydigi_station: false,
            mods: trigger::Mods::new(trigger::MOD_PORT),
            mods_heard: false,
            sdl,
        }
    }

    /// One pass of the input thread: what the controllers sent is read and forwarded, and what
    /// is due done. `watching`: someone looks at the controllers' input.
    fn pass(&mut self, now: Instant, watching: bool) {
        self.pump(now);
        if watching {
            self.read_unmapped();
            self.read_watched();
        }
        self.handheld_buttons();
        self.poll_sides(now);
        self.poll_mods(now);
        self.knock_flydigi(now);
        self.forward(now);
        self.update_tools(now);
        self.flush_resends();
        self.macro_buttons();
        self.repeat_buttons(Instant::now());
        self.feedback(now);
        self.housekeeping(now);
        self.microphone.watch(self.phys.values().any(|p| p.model.family.is_dualsense()));
        let muted = self.microphone.muted();
        if self.microphone_seen != muted {
            self.microphone_seen = muted;
            self.changed = true;
        }
    }

    fn connect_bus(&mut self) {
        let want = if DRIVER_CHOICE && self.viiper_error.is_none() { self.driver } else { VirtualDriver::ViGEmBus };
        let mut result = (self.connect)(want);
        self.bus_driver = want;
        if want == VirtualDriver::Viiper
            && let Err(e) = &result
        {
            let why = e.to_string();
            self.note(format!("VIIPER: {why}; ViGEmBus makes the controllers instead"));
            self.viiper_error = Some(why);
            self.bus_driver = VirtualDriver::ViGEmBus;
            result = (self.connect)(VirtualDriver::ViGEmBus);
        }
        match result {
            Ok(b) => {
                self.bus_version = b.version();
                let bus = Arc::new(b);
                self.plugger = Some(Plugger::start(bus.clone()));
                self.bus = Some(bus);
                self.bus_error = None;
            }
            Err(e) => {
                let state = e.driver();
                if self.bus_error.as_ref() != Some(&state) {
                    self.note(format!("virtual controller bus: {e}"));
                }
                self.bus_error = Some(state);
            }
        }
        self.bus_retry = Instant::now() + RETRY;
        self.changed = true;
    }

    /// VIIPER stopped working: its controllers are made again with ViGEmBus.
    fn leave_viiper(&mut self, why: String) {
        self.note(format!("VIIPER: {why}; ViGEmBus makes the controllers instead"));
        self.viiper_error = Some(why);
        self.close_bus();
        self.connect_bus();
    }

    /// Unplugs every virtual controller and lets go of the bus. The slots keep their controllers,
    /// shown to games again until the next bus gives them new virtual controllers.
    fn close_bus(&mut self) {
        let targets: Vec<(SlotId, Target)> = self.slots.iter_mut().filter_map(|(&s, x)| Some((s, x.target.take()?))).collect();
        let mut shown = Vec::new();
        for (s, t) in targets {
            if let Some(p) = t.rumble_to.and_then(|d| self.phys.get(&d)) {
                p.pad.rumble(0, 0, 0);
            }
            if let Some(bus) = self.bus.as_ref() {
                let _ = bus.submit(&mut self.io, t.serial, &Report::rest(t.output));
                let _ = bus.unplug(&mut self.io, t.serial);
            }
            shown.extend(self.slot_instances(s));
        }
        self.hider.reveal(shown);
        // A plug under way finishes and is undone.
        if let Some(mut p) = self.plugger.take() {
            p.stop();
        }
        if let Some(bus) = self.bus.take() {
            bus.cancel_all();
        }
        self.bus_refused = None;
        for x in self.slots.values_mut() {
            x.failed_at = None;
        }
        self.changed = true;
    }

    fn command(&mut self, c: Command, now: Instant) {
        match c {
            Command::TriggerPreview(key, effects) => {
                if let Some(id) = self.device_for(key)
                    && let Some(p) = self.phys.get_mut(&id)
                    && p.model.family.is_dualsense()
                {
                    p.tools.trial = effects.map(|e| (now + Duration::from_secs(5), e.map(crate::lab::TriggerEffect::clean)));
                    self.changed = true;
                }
            }
            Command::SetHiding(on) => {
                self.hiding = on;
                if on {
                    let ids: Vec<DeviceId> = self.phys.keys().copied().collect();
                    for id in ids {
                        self.hide(id);
                    }
                } else {
                    self.hider.reveal_all();
                }
            }
            Command::Identify(key) => {
                if let Some(dev) = self.device_for(key)
                    && !self.roster.slot_of(dev).is_some_and(|s| self.is_native(s))
                    && let Some(p) = self.phys.get(&dev)
                {
                    p.pad.rumble(0x7000, 0x7000, 400);
                    self.identify.push((dev, now + Duration::from_millis(400)));
                }
            }
            Command::StickLights(key, set, lights) => {
                if let Some(rings) = self.device_for(key).and_then(|d| self.phys.get(&d)?.rings.as_ref()) {
                    rings.want(set, lights);
                }
            }
            Command::OwnProfile(key, set) => {
                if let Some(rings) = self.device_for(key).and_then(|d| self.phys.get(&d)?.rings.as_ref()) {
                    rings.choose(set);
                }
            }
            Command::TryRumble(key) => {
                if let Some(dev) = self.device_for(key)
                    && !self.roster.slot_of(dev).is_some_and(|s| self.is_native(s))
                    && let Some(p) = self.phys.get(&dev)
                {
                    // Not at full, so more than 100 % is felt too.
                    let (low, high) = p.strength((TRY_RUMBLE, TRY_RUMBLE));
                    p.pad.rumble(mapping::motor(low), mapping::motor(high), 500);
                    self.identify.push((dev, now + Duration::from_millis(500)));
                }
            }
            Command::FlydigiAndroidMode(key) => {
                if let Some(dev) = self.device_for(key)
                    && let Some(p) = self.phys.get_mut(&dev)
                    && p.model.hint == Some(Hint::FlydigiXInputMode)
                    && p.flydigi.knock.is_none()
                {
                    p.flydigi.knock = Some((now, 0));
                    let name = p.model.name.clone();
                    self.note(format!("asked \"{name}\" to switch to its Android mode"));
                }
            }
            Command::PowerOff(key) => {
                if let Some(dev) = self.device_for(key) {
                    self.power_off(dev, now);
                }
            }
            Command::TurnOffIdle(after) => {
                self.turn_off_idle = after;
                for p in self.phys.values_mut() {
                    p.touched = now;
                }
            }
            Command::Watch(_) | Command::Focused(_) => {}
            Command::SetProfiles(store, profiles) => {
                let devices: Vec<DeviceId> = self.phys.iter().filter(|(_, p)| p.model.store == store).map(|(&id, _)| id).collect();
                for &d in &devices {
                    self.release_keys(self.owner_of(d));
                }
                let profiles = profiles.sanitised();
                let form = self.form_of(&store);
                let (was_native, now_native) = (
                    native(&self.profiles, &store, form, &self.foreground, &self.running),
                    profiles.keeps_native(form, &self.foreground, &self.running),
                );
                let was_output = self.output_of(&store);
                self.set_profiles(&store, profiles);
                if was_native != now_native {
                    self.set_native(&store, now_native);
                } else if was_output != self.output_of(&store) {
                    self.set_output(&store);
                }
                self.profiles_changed(&devices);
            }
            // The same program again changes nothing, the window included.
            Command::Foreground(program) if program == self.foreground => return,
            Command::Foreground(program) => {
                let before: Vec<(DeviceId, usize)> = self.in_use_by_device();
                let natives = self.natives();
                self.set_foreground(program);
                self.natives_changed(natives);
                // Only controllers whose profile in use changed are touched.
                let devices: Vec<DeviceId> = self.in_use_by_device().into_iter().filter(|x| !before.contains(x)).map(|(d, _)| d).collect();
                for &d in &devices {
                    self.release_keys(self.owner_of(d));
                }
                self.profiles_changed(&devices);
            }
            Command::Running(programs) if programs == self.running => return,
            Command::Running(programs) => {
                let natives = self.natives();
                self.running = programs;
                self.natives_changed(natives);
            }
            Command::SwapPlayers(PadKey::Slot(a), PadKey::Slot(b)) if a != b => self.swap(SlotId(a), SlotId(b)),
            Command::SwapPlayers(..) => {}
            Command::RawInput(key) => {
                // What it held when last looked at must not show as pressed now.
                if let Some(p) = key.and_then(|k| self.device_for(k)).and_then(|d| self.phys.get_mut(&d)) {
                    p.raw = RawInput::default();
                }
                self.raw_watch = key;
                self.hid_tap = None;
                self.changed = true;
            }
            Command::Diagnose(key, reply) => {
                let found = self.device_for(key).and_then(|d| match self.phys.get(&d) {
                    Some(p) => {
                        let profile = p.resolved.profile.as_deref();
                        let gyro = p.model.features.motion.then(|| GyroFacts {
                            mode: profile.map_or("no profile".into(), |pr| format!("{:?}", pr.gyro.mode)),
                            wanted: p.motion.gyro_on,
                            enabled: if p.model.features.sixaxis {
                                p.side_kind() == Some(side::Kind::Sixaxis)
                            } else if p.model.family == Family::FlydigiApex2 {
                                p.side_kind() == Some(side::Kind::FlydigiV1)
                            } else {
                                p.pad.gyro_enabled()
                            },
                            air_mouse: p
                                .side
                                .as_ref()
                                .filter(|s| s.kind() == side::Kind::FlydigiV1 && p.model.family == Family::FlydigiApex2)
                                .and_then(|s| s.describe()),
                            error: p.motion.gyro_error.clone(),
                            sixaxis: p
                                .side
                                .as_ref()
                                .filter(|s| s.kind() == side::Kind::Sixaxis)
                                .and_then(|s| s.describe())
                                .map(|d| format!("{d}, tilt {}", profile.is_some_and(|pr| pr.gyro.tilt))),
                            output: Some(format!("{:?}", self.output_of(&p.model.store))),
                        });
                        let light = p.model.features.light_bar.then(|| LightFacts {
                            wanted: profile.map_or("no profile".into(), |pr| format!("{:?}", pr.light)),
                            brightness: profile.map_or(100, |pr| pr.brightness),
                            ours: self.light_is_ours(p),
                            last: p.led,
                            first_after_ms: p.led_first.map(|t| t.duration_since(p.arrived).as_millis() as u64),
                            sent: p.led_sends,
                        });
                        let f = p.model.features;
                        let rumble = Some(RumbleFacts {
                            ours: matches!(p.kind, Kind::Slot(s) if !self.is_native(s)),
                            times: p.rumbles,
                            last: p.rumbled.map(|(r, _)| r),
                            last_ago_ms: p.rumbled.map(|(_, at)| now.saturating_duration_since(at).as_millis() as u64),
                            strength: profile.map_or(100, |pr| pr.rumble),
                            triggers: (f.force_triggers || f.trigger_rumble)
                                .then(|| profile.map_or("no profile".into(), |pr| pr.lab.describe_triggers())),
                        });
                        let extra = Diagnosis { gyro, light, rumble, profile: self.profile_in_use(p), ..Diagnosis::default() };
                        Some((p.pad.facts(), extra, p.path.clone()))
                    }
                    None => self.unmapped.get(&d).map(|u| (self.sdl.joystick_facts(d), Diagnosis::default(), u.path.clone())),
                });
                // How long it all took to go wrong: the lines before count from the same start.
                let asked = format!("{:>8.1}s  report opened", self.started.elapsed().as_secs_f32());
                let log = self.log.iter().cloned().chain([asked]).collect();
                let _ = reply.send(found.map(|(facts, extra, path)| (Diagnosis { facts, log, ..extra }, path)));
                return;
            }
            Command::SetVirtualDriver(_) if !DRIVER_CHOICE => {}
            // The driver in use, chosen again, is connected to again too: a way back from one that
            // stopped answering without a sign.
            Command::SetVirtualDriver(d) => {
                self.driver = d;
                self.viiper_error = None;
                self.note(format!("virtual controllers now from {d:?}"));
                self.close_bus();
                self.connect_bus();
            }
            Command::SplitJoyCons(on) => {
                self.note(format!("Joy-Cons {}", if on { "split" } else { "joined" }));
                self.sdl.split_joycons(on);
            }
            Command::SetMappings(mappings) => self.set_mappings(mappings, now),
            Command::SetAside(guid) => {
                self.note(format!("layout set aside for {guid}"));
                self.aside.insert(guid);
                self.unmap_forgotten(now);
            }
            Command::PutBack(guid) => self.put_back(&guid),
        }
        self.changed = true;
    }

    fn set_mappings(&mut self, mappings: BTreeMap<String, String>, now: Instant) {
        let before = std::mem::replace(&mut self.mappings, mappings);
        let new: Vec<(String, String)> =
            self.mappings.iter().filter(|(g, line)| before.get(*g) != Some(*line)).map(|(g, l)| (g.clone(), l.clone())).collect();
        for (guid, line) in new {
            self.forgotten.remove(&guid);
            self.aside.remove(&guid);
            let took = self.sdl.add_mapping(&line);
            // The layout itself, so a report still tells it once the mapping is taken away.
            let fields = line.splitn(3, ',').nth(2).unwrap_or_default();
            self.note(format!("mapping {} for {guid}: {fields}", if took { "made" } else { "refused" }));
        }
        // SDL tells of a joystick it had no layout for becoming a gamepad, but not of one it
        // still had a layout for, taken away here before.
        let mapped: Vec<DeviceId> = self
            .unmapped
            .iter()
            .filter(|(id, u)| self.mappings.contains_key(&u.guid) && self.sdl.is_gamepad(**id))
            .map(|(&id, _)| id)
            .collect();
        for id in mapped {
            self.added(id);
        }
        let taken: Vec<String> = before.into_keys().filter(|g| !self.mappings.contains_key(g)).collect();
        for guid in taken {
            self.note(format!("mapping taken away for {guid}"));
            self.forgotten.insert(guid);
        }
        self.unmap_forgotten(now);
    }

    /// Whether the joysticks with this GUID are kept without the layout SDL has for them.
    fn without_layout(&self, guid: &str) -> bool {
        self.forgotten.contains(guid) || self.aside.contains(guid)
    }

    /// Gives a layout set aside back, unless its owner's mapping took its place or it was taken
    /// away meanwhile.
    fn put_back(&mut self, guid: &str) {
        if !self.aside.remove(guid) {
            return;
        }
        self.note(format!("layout put back for {guid}"));
        if self.forgotten.contains(guid) {
            return;
        }
        let ids: Vec<DeviceId> =
            self.unmapped.iter().filter(|(id, u)| u.guid == guid && self.sdl.is_gamepad(**id)).map(|(&id, _)| id).collect();
        for id in ids {
            self.added(id);
        }
        self.changed = true;
    }

    /// Takes the controllers whose layout was taken away or set aside back to joysticks without
    /// one, shown to games as they are.
    fn unmap_forgotten(&mut self, now: Instant) {
        let gone: Vec<DeviceId> = self.phys.iter().filter(|(_, p)| self.without_layout(&p.model.guid)).map(|(&id, _)| id).collect();
        for id in gone {
            let instances = self.phys[&id].instances.clone();
            self.removed(id, now);
            // Games read it as it is again.
            let hidden: Vec<String> = instances.into_iter().filter(|i| self.hider.is_hidden(i)).collect();
            self.hider.reveal(hidden);
            self.add_unmapped(id);
        }
    }

    fn note(&mut self, line: String) {
        crate::oc_log!("{line}");
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(format!("{:>8.1}s  {line}", self.started.elapsed().as_secs_f32()));
    }

    /// Each controller with settings, and which of its profiles is in use.
    fn in_use_by_device(&self) -> Vec<(DeviceId, usize)> {
        self.phys.iter().filter_map(|(&d, p)| self.profiles.get(&p.model.store).map(|pr| (d, pr.in_use(&self.foreground)))).collect()
    }

    /// After a profile change: the gyro is turned on or off to match, and the virtual
    /// controllers get the new assignments at once.
    fn profiles_changed(&mut self, devices: &[DeviceId]) {
        for d in devices {
            if let Some(p) = self.phys.get_mut(d) {
                p.motion.gyro_toggled = false;
            }
        }
        self.sync_gyro();
        let slots: Vec<SlotId> = devices.iter().filter_map(|&d| self.roster.slot_of(d)).collect();
        for s in slots {
            self.resend(s);
        }
    }

    /// Replaces the profiles of the controllers kept under `store`; default ones are not kept.
    fn set_profiles(&mut self, store: &str, profiles: Profiles) {
        if profiles.is_default() {
            self.profiles.remove(store);
        } else {
            self.profiles.insert(store.to_string(), profiles);
        }
        self.resolve_profiles();
    }

    fn set_foreground(&mut self, program: String) {
        self.foreground = program;
        self.resolve_profiles();
    }

    /// Works out again what each controller's profiles say, after they or the program in front
    /// changed. What the input thread reads at every pass is kept, rather than looked up again.
    fn resolve_profiles(&mut self) {
        for p in self.phys.values_mut() {
            p.resolved = Resolved::of(self.profiles.get(&p.model.store), &self.foreground);
        }
        self.dsu_enabled = dsu_enabled(&self.profiles, &self.foreground);
    }

    /// Whether a device is its slot's source now, or has no slot to share.
    fn drives_its_slot(&self, id: DeviceId) -> bool {
        match self.phys.get(&id).map(|p| p.kind) {
            Some(Kind::Slot(s)) => self.roster.source(s) == Some(id),
            _ => true,
        }
    }

    /// The slot a device drives: its own, while it is that slot's source.
    fn slot_driven_by(&self, id: DeviceId) -> Option<SlotId> {
        match self.phys.get(&id).map(|p| p.kind) {
            Some(Kind::Slot(s)) if self.roster.source(s) == Some(id) => Some(s),
            _ => None,
        }
    }

    /// Whether the slot's controller is kept native: no virtual controller, not hidden, and
    /// nothing written to it.
    fn is_native(&self, s: SlotId) -> bool {
        self.slots.get(&s).is_some_and(|x| x.native(&self.profiles, &self.foreground, &self.running))
    }

    /// Whether the controllers kept under each store with a slot are kept native now.
    fn natives(&self) -> HashMap<String, bool> {
        self.slots.values().map(|x| (x.model.store.clone(), x.native(&self.profiles, &self.foreground, &self.running))).collect()
    }

    /// After the program in front or the programs open changed: the controllers that a profile
    /// with native mode now keeps native, or no longer does, are made so.
    fn natives_changed(&mut self, before: HashMap<String, bool>) {
        for (store, now) in self.natives() {
            if before.get(&store).is_some_and(|&was| was != now) {
                self.set_native(&store, now);
            }
        }
    }

    fn target(&self, s: SlotId) -> Option<&Target> {
        self.slots.get(&s)?.target.as_ref()
    }

    fn targets(&self) -> impl Iterator<Item = (SlotId, &Target)> {
        self.slots.iter().filter_map(|(&s, x)| Some((s, x.target.as_ref()?)))
    }

    /// What games see the slot's controller as.
    fn output_of_slot(&self, s: SlotId) -> Output {
        self.slots.get(&s).map_or(Output::Xbox360, |x| self.output_of(&x.model.store))
    }

    /// Numbers every connected device of the slot as `player`, -1 for none.
    fn set_slot_player(&self, s: SlotId, player: i32) {
        for d in self.roster.get(s).map(|x| x.devices.as_slice()).unwrap_or_default() {
            if let Some(p) = self.phys.get(d) {
                p.pad.set_player(player);
            }
        }
    }

    /// The device instance ids of the slot's connected devices, for HidHide.
    fn slot_instances(&self, s: SlotId) -> Vec<String> {
        self.roster
            .get(s)
            .map(|x| x.devices.iter().filter_map(|d| self.phys.get(d)).flat_map(|p| p.instances.iter().cloned()).collect())
            .unwrap_or_default()
    }

    /// What the controllers kept under `store` are made for, from one connected or remembered.
    fn form_of(&self, store: &str) -> Form {
        self.phys
            .values()
            .map(|p| &p.model)
            .chain(self.slots.values().map(|x| &x.model))
            .find(|m| m.store == store)
            .map_or(Form::Gamepad, |m| m.form)
    }

    /// What the joystick of the controller a report is open on sends, by its own numbering.
    fn read_watched(&mut self) {
        let Some(d) = self.raw_watch.and_then(|k| self.device_for(k)) else {
            self.hid_tap = None;
            return;
        };
        if let Some(p) = self.phys.get_mut(&d) {
            self.input_changed |= p.pad.read_raw(&mut p.raw);
            if self.hid_tap.as_ref().is_none_or(|(id, _)| *id != d) {
                self.hid_tap = Some((d, HidTap::open(&p.path, p.model.vendor, p.model.product, &p.pad.name())));
            }
            if let Some((_, Some(tap))) = &mut self.hid_tap {
                self.input_changed |= tap.read(p.raw.hid.get_or_insert_default());
            }
        }
    }

    /// What the joysticks without a gamepad layout send, while the window looks.
    fn read_unmapped(&mut self) {
        for u in self.unmapped.values_mut() {
            if let Some(js) = &u.js {
                self.input_changed |= js.read(&mut u.raw);
            }
        }
    }

    /// The controllers kept under `store` were made native or Xbox controllers again; the
    /// profiles already say which, so `plug_missing` never plugs a native one back in. Going
    /// native, the virtual controller lets go of everything and leaves before games are shown
    /// the original. Coming back, `plug_missing` makes a virtual controller, which hides it
    /// again, and the light, player and gyro are set anew.
    fn set_native(&mut self, store: &str, on: bool) {
        for s in self.slots_kept_under(store) {
            let devices = self.roster.get(s).map(|x| x.devices.clone()).unwrap_or_default();
            self.note(format!("slot {} {}", s.0, if on { "kept native" } else { "back to Xbox" }));
            if !on {
                for d in &devices {
                    if let Some(p) = self.phys.get_mut(d) {
                        p.led = None;
                        p.ds4_light = None;
                    }
                }
                continue;
            }
            for d in &devices {
                if let Some(p) = self.phys.get(d) {
                    p.pad.rumble(0, 0, 0);
                    p.pad.set_player(-1);
                }
            }
            self.sync_gyro();
            self.unplug(s);
            let ids = self.slot_instances(s);
            self.hider.reveal(ids);
        }
    }

    /// The slots of the controllers kept under `store`.
    fn slots_kept_under(&self, store: &str) -> Vec<SlotId> {
        self.slots.iter().filter(|(_, x)| x.model.store == store).map(|(&s, _)| s).collect()
    }

    /// Two slots trade virtual controllers, and so players: games see the same controllers
    /// with different hands on them.
    fn swap(&mut self, a: SlotId, b: SlotId) {
        if self.roster.get(a).is_none() || self.roster.get(b).is_none() || self.is_native(a) || self.is_native(b) {
            return;
        }
        // A DualShock 4 and an Xbox controller cannot trade: each would get the other's kind.
        if self.output_of_slot(a) != self.output_of_slot(b) {
            return;
        }
        self.release_keys(Owner::Slot(a));
        self.release_keys(Owner::Slot(b));
        let mut take = |s: SlotId| self.slots.get_mut(&s).and_then(|x| x.target.take());
        let (ta, tb) = (take(a), take(b));
        for (slot, target) in [(a, tb), (b, ta)] {
            if let Some(mut t) = target {
                // The rumble the game asked of this virtual controller moves to its new hands.
                if let Some(p) = t.rumble_to.and_then(|d| self.phys.get(&d)) {
                    p.pad.rumble(0, 0, 0);
                }
                t.rumble_to = None;
                if let Some(x) = self.slots.get_mut(&slot) {
                    x.target = Some(t);
                }
            }
        }
        for s in [a, b] {
            self.set_slot_player(s, self.target(s).and_then(Target::player).map_or(-1, i32::from));
            self.resend(s);
            self.apply_rumble(s);
        }
    }

    fn owner_of(&self, d: DeviceId) -> Owner {
        match self.phys.get(&d).map(|p| p.kind) {
            Some(Kind::Slot(s)) => Owner::Slot(s),
            _ => Owner::Device(d),
        }
    }

    /// What games see the controllers kept under `store` as.
    fn output_of(&self, store: &str) -> Output {
        if !DS4_OUTPUT {
            return Output::Xbox360;
        }
        self.profiles.get(store).map_or(Output::Xbox360, |p| p.output)
    }

    /// The controllers kept under `store` are to be shown to games as something else: their
    /// virtual controllers are unplugged, and `plug_missing` makes them again as they now should
    /// be. The originals stay hidden meanwhile.
    fn set_output(&mut self, store: &str) {
        for s in self.slots_kept_under(store) {
            self.note(format!("slot {} now as {:?}", s.0, self.output_of(store)));
            self.release_keys(Owner::Slot(s));
            if let Some(p) = self.target(s).and_then(|t| t.rumble_to).and_then(|d| self.phys.get(&d)) {
                p.pad.rumble(0, 0, 0);
            }
            self.unplug(s);
        }
    }

    /// Takes in what each controller's side reader read since the last pass: whatever moved is
    /// forwarded, and a battery or model the controller told is shown.
    ///
    /// A Flydigi pad whose model SDL did not say, on the receiver or a model SDL does not know, is
    /// learnt from its answer: an Apex 2 then gets its drawing and buttons, an Apex 3 or 4 its
    /// trigger effects, and any other is left to SDL but for its battery.
    fn poll_sides(&mut self, now: Instant) {
        let mut found = Vec::new();
        for (&id, p) in &mut self.phys {
            let cx = p.ctx(false);
            let Some(s) = p.side.as_mut() else { continue };
            let polled = s.poll(&cx, now);
            if polled.input {
                mark_updated(&mut self.updated, id);
            }
            if let Some(power) = polled.power
                && power != p.power
            {
                p.power = power;
                self.changed = true;
            }
            if p.flydigi.kind.is_none()
                && let Some((number, receiver)) = polled.model
            {
                found.push((id, number, receiver));
            }
        }
        for (id, number, receiver) in found {
            let Some(p) = self.phys.get_mut(&id) else { continue };
            let kind = flydigi::Kind::from_model(number);
            p.flydigi.kind = Some(kind);
            // Only pads with their own report open get here.
            p.model.apply_flydigi_kind(kind, receiver, true);
            let name = p.model.name.clone();
            // The slot shows what the pad turned out to be while it is away too.
            if let Kind::Slot(s) = p.kind
                && let Some(x) = self.slots.get_mut(&s)
            {
                x.model = p.model.clone();
            }
            mark_updated(&mut self.updated, id);
            self.changed = true;
            self.note(format!("{name}: the Flydigi pad says it is model {number} ({kind:?})"));
        }
    }

    /// Listens for game mods' trigger effects while a Flydigi pad that takes them is connected.
    fn poll_mods(&mut self, now: Instant) {
        let programs = &self.flydigi_programs;
        // Not before Flydigi's programs were looked for: the port is theirs while they run.
        let wanted = self.phys.values().any(flydigi_triggers)
            && !self.flydigi_station
            && !self.flydigi_app
            && programs.app().is_some()
            && programs.station().is_some();
        let heard = self.mods.poll(wanted, &self.foreground, now, || programs.station() == Some(false) && programs.app() == Some(false));
        match heard.listening {
            Some(true) => self.note(format!("listening for game mods' trigger effects on port {}", trigger::MOD_PORT)),
            Some(false) => {
                self.mods_heard = false;
                self.note("no longer listening for game mods' trigger effects".into());
            }
            None => {}
        }
        if heard.refused {
            self.note(format!(
                "port {} is taken, by Flydigi's app or another program: game mods' trigger effects go there",
                trigger::MOD_PORT
            ));
        }
        if heard.packets > 0 && !self.mods_heard {
            self.mods_heard = true;
            let program = self.foreground.clone();
            self.note(format!("a game mod sends trigger effects, while {program} is in front"));
        }
    }

    /// Has Flydigi's app looked for, while an older Flydigi pad is connected: it switches the pad
    /// to its 360 mode, so its page says so.
    ///
    /// And, while a pad whose triggers it drives is connected, Flydigi's current app, which keeps
    /// game mods' trigger effects for itself, and the older one, which would take them too.
    fn watch_flydigi_app(&mut self) {
        let drives = self.phys.values().any(|p| flydigi::app_drives(p.model.vendor));
        let triggers = self.phys.values().any(flydigi_triggers);
        self.flydigi_programs.watch(drives || triggers, triggers);
        if drives {
            let running = self.flydigi_programs.app() == Some(true);
            if running != self.flydigi_app {
                self.flydigi_app = running;
                self.changed = true;
                self.note(format!("Flydigi's app {}", if running { "is open" } else { "was closed" }));
            }
        } else if self.flydigi_app {
            // No pad of its left: nothing to warn about, and nothing to log either.
            self.flydigi_app = false;
            self.changed = true;
        }
        let station = triggers && self.flydigi_programs.station() == Some(true);
        if station != self.flydigi_station {
            self.flydigi_station = station;
            self.note(format!(
                "Flydigi Space Station {}",
                if station { "runs: game mods' trigger effects are left to it" } else { "is not running" }
            ));
        }
    }

    /// Sends the next step of each Flydigi mode switch that is due.
    fn knock_flydigi(&mut self, now: Instant) {
        for p in self.phys.values_mut() {
            let Some((since, step)) = p.flydigi.knock else { continue };
            if now < since + flydigi::KNOCK_STEP * step as u32 {
                continue;
            }
            p.flydigi.knock = flydigi::ANDROID_KNOCK.get(step).map(|&(low, high)| {
                // Long enough that SDL does not stop it between steps.
                p.pad.rumble(low, high, 1000);
                (since, step + 1)
            });
        }
    }

    /// Turns each controller's motion sensors on while they are used: the gyro while its
    /// profile aims with it or games are sent it through a DualShock 4, and the accelerometer
    /// for the DualShock 4 too. A DualShock 3's are read by opening it alongside SDL.
    fn sync_gyro(&mut self) {
        let ids: Vec<DeviceId> = self.phys.keys().copied().collect();
        for id in ids {
            let (gyro, accel) = {
                let p = &self.phys[&id];
                let ds4 = self.output_of(&p.model.store) == Output::DualShock4;
                let mapped = matches!(p.kind, Kind::Slot(s) if !self.is_native(s));
                let profile = p.resolved.profile.as_deref();
                let lab = profile.map(|pr| pr.lab).unwrap_or_default();
                let gyro = !matches!(p.kind, Kind::Own | Kind::Pending)
                    && p.model.features.motion
                    && (lab.dsu
                        || (mapped
                            && (ds4
                                || cfg!(windows) && lab.flick.enabled && lab.flick.gyro_mouse
                                || profile.is_some_and(|pr| pr.gyro.mode != GyroMode::Off))));
                (gyro, gyro && (mapped && ds4 || lab.dsu))
            };
            let p = self.phys.get_mut(&id).unwrap();
            let m = &mut p.motion;
            if (m.gyro_on, m.accel_on) == (gyro, accel) {
                continue;
            }
            // A DualShock 3's motion is read by opening it alongside SDL, while it is wanted.
            m.gyro_error = if p.model.features.sixaxis {
                let sixaxis = p.side.as_ref().is_some_and(|s| s.kind() == side::Kind::Sixaxis);
                let opened = if gyro && !sixaxis { ds3::Motion::open(&p.path).map(|sx| p.side = Some(Box::new(sx))) } else { Ok(()) };
                if !gyro && sixaxis {
                    p.side = None;
                }
                opened.err()
            } else if p.model.family == Family::FlydigiApex2 && p.side.as_ref().is_some_and(|s| s.kind() == side::Kind::FlydigiV1) {
                // Its air mouse is always in its report.
                None
            } else {
                p.pad.set_sensors(gyro, accel).err()
            };
            (m.gyro_on, m.accel_on) = (gyro, accel);
            m.reset();
            if let Some(s) = p.side.as_mut() {
                s.reset_motion();
            }
        }
    }

    /// What the handheld's own buttons hold, for its built-in controller's reader to merge into
    /// its state.
    fn handheld_buttons(&mut self) {
        while let Ok(held) = self.handheld_rx.try_recv() {
            self.handheld_held.set(held);
        }
    }

    fn device_for(&self, key: PadKey) -> Option<DeviceId> {
        match key {
            PadKey::Slot(s) => self.roster.source(SlotId(s)),
            PadKey::Device(d) => Some(d),
        }
    }

    fn pump(&mut self, now: Instant) {
        while let Some(ev) = self.sdl.poll() {
            match ev {
                Event::GamepadAdded(id) => self.added(id),
                Event::GamepadRemoved(id) => self.removed(id, now),
                Event::GamepadUpdated(id) => mark_updated(&mut self.updated, id),
                Event::Battery(id) => {
                    if let Some(p) = self.phys.get_mut(&id) {
                        p.power = device::power(p.pad.power(), device::is_xinput_path(&p.path));
                        self.changed = true;
                    }
                }
                Event::JoystickAdded(id) => {
                    if !self.sdl.is_gamepad(id) || self.without_layout(&self.sdl.joystick_guid(id)) {
                        self.add_unmapped(id);
                    }
                }
                Event::JoystickRemoved(id) => {
                    self.unopened.retain(|u| u.0 != id);
                    if let Some(u) = self.unmapped.remove(&id) {
                        self.aside.remove(&u.guid);
                        self.changed = true;
                    }
                }
                Event::Other => {}
            }
        }
    }

    /// A joystick SDL has no layout for, or one whose owner's mapping was taken away: opened to
    /// show what it sends.
    fn add_unmapped(&mut self, id: DeviceId) {
        if self.unmapped.contains_key(&id) {
            return;
        }
        let (name, vendor, product) = self.sdl.joystick_info(id);
        let form = self.sdl.joystick_form(id);
        let guid = self.sdl.joystick_guid(id);
        let why = if self.aside.contains(&guid) {
            "whose layout is set aside"
        } else if self.sdl.is_gamepad(id) {
            "whose mapping was taken away"
        } else {
            "without a gamepad mapping"
        };
        self.note(format!("joystick {why} {vendor:04x}:{product:04x} \"{name}\" ({form:?})"));
        let (js, path) = (self.sdl.open_joystick(id), self.sdl.joystick_path(id));
        let mut raw = RawInput::default();
        if let Some(j) = &js {
            j.read(&mut raw);
        }
        self.unmapped.insert(id, Unmapped { name, guid, vendor, product, form, path, js, raw });
        self.changed = true;
    }

    fn added(&mut self, id: DeviceId) {
        // A mapping made here is applied at once, before SDL's news of the new gamepad comes.
        if self.phys.contains_key(&id) {
            return;
        }
        if self.without_layout(&self.sdl.joystick_guid(id)) {
            return self.add_unmapped(id);
        }
        self.unmapped.remove(&id);
        // Read first: one that goes away while it opens takes its name along.
        let (name, vendor, product) = self.sdl.joystick_info(id);
        let Some(pad) = self.sdl.open(id) else {
            // Still starting, or held by another program for a moment: it is tried again, less
            // and less often, for as long as SDL lists it.
            let at = Instant::now();
            match self.unopened.iter_mut().find(|u| u.0 == id) {
                Some(u) => {
                    u.2 = (u.2 * 2).min(OPEN_RETRY_MAX);
                    u.1 = at + u.2;
                }
                None => {
                    let error = crate::sdl::error();
                    self.note(format!("could not open controller {id}, {vendor:04x}:{product:04x} \"{name}\": {error}"));
                    self.unopened.push((id, at + OPEN_RETRY, OPEN_RETRY));
                }
            }
            return;
        };
        self.unopened.retain(|u| u.0 != id);
        let (mut vendor, mut product, path) = (pad.vendor(), pad.product(), pad.path());
        // A controller can come with no ids at all (the Ultimate 2C over Bluetooth on some Linux
        // systems): its name then tells which it is.
        if (vendor, product) == (0, 0)
            && let Some(ids) = models::ids_by_name(&pad.name())
        {
            (vendor, product) = ids;
        }
        // SDL gives every pair of Joy-Cons it joins the same made-up path: the two Joy-Cons are
        // what is connected, what tells one pair from another and what HidHide hides.
        let joined = path == device::JOINED_JOYCONS_PATH;
        let halves = if joined { self.pair_halves() } else { None };
        let real: Vec<&str> = halves.as_ref().map_or(vec![path.as_str()], |(l, r)| vec![l.as_str(), r.as_str()]);
        let mut link = device::link(vendor, product, real[0], pad.connection());
        if devnode::is_bluetooth(real[0]) {
            link = Link::Bluetooth;
        }
        let mut identity = match &halves {
            Some((l, r)) => Identity::Pair(device::half(l), device::half(r)),
            // Two pairs must not share a slot, even when their Joy-Cons cannot be told apart:
            // they are told by their order, which a pair coming back keeps.
            None if joined => (1..)
                .map(|n| device::identity(vendor, product, None, &format!("{path}#{n}")))
                .find(|i| !self.phys.values().any(|p| &p.identity == i))
                .unwrap_or_else(|| device::identity(vendor, product, None, &path)),
            None => device::identity(vendor, product, pad.serial().as_deref(), &path),
        };
        let mut instances: Vec<String> = real.iter().filter_map(|p| devnode::instance_id(p)).collect();
        let half = matches!(pad.pad_type(), device::PadType::JoyConLeft | device::PadType::JoyConRight).then(|| device::half(&path));
        // One controller cannot be connected twice the same way. Two devices with one serial and
        // one kind of link are two controllers that share a serial, as some clones do.
        if self.shares_link(&identity, link) {
            identity = device::identity(vendor, product, None, &path);
        }
        // A receiver that lists its one pad twice: both share the first's slot, and whichever
        // sends input drives it, so games never get a second, silent player.
        let mut twin_of = None;
        if flydigi::LISTED_TWICE.contains(&(vendor, product))
            && let Some(usb) = devnode::usb_device(&path)
            && let Some((&first_id, first)) = self.phys.iter().find(|(_, p)| {
                (p.model.vendor, p.model.product) == (vendor, product) && devnode::usb_device(&p.path).as_ref() == Some(&usb)
            })
        {
            identity = first.identity.clone();
            twin_of = Some(first_id);
        }
        // A newer Flydigi that SDL reads with its own driver is listed through XInput too, on
        // purpose (`HIDAPI_IsDevicePresent`): silent while Flydigi's app lets third-party apps in,
        // the pad itself otherwise. It shares the pad's slot and is hidden with it, so games never
        // read a button XInput left held from before. Only with one such pad: XInput tells not
        // which of two the listing is.
        // On Linux the kernel's `xpad` makes that listing, an event node of the same USB device. It
        // is not silent there: an owner's games got presses of ABXY, the bumpers and the triggers
        // all at once from it.
        let xinput = device::is_xinput_path(&path);
        let listing = is_flydigi_listing(vendor, &path);
        if listing && twin_of.is_none() {
            let mut pads = self.phys.iter().filter(|(_, p)| {
                (p.model.vendor, p.model.product) == (vendor, product)
                    && !is_flydigi_listing(vendor, &p.path)
                    && devnode::same_usb_device(&p.path, &path) != Some(false)
            });
            let found =
                if xinput { devnode::xinput_instances(vendor, product) } else { devnode::event_instance(&path).into_iter().collect() };
            if let (Some((&first_id, first)), None) = (pads.next(), pads.next())
                && !first.flydigi.twin
                && found.len() <= 1
            {
                identity = first.identity.clone();
                twin_of = Some(first_id);
                instances = found;
            }
        }
        let mut name = pad.name();
        // Looked up each time: a second device with the same ids may have come since, and then the
        // name could be either's.
        if xinput
            && name.starts_with("XInput ")
            && let Some(n) = devnode::usb_product_name(vendor, product)
        {
            name = n;
        }
        if models::is_generic_name(&name)
            && let Some(row) = models::lookup(vendor, product)
        {
            name = row.3.to_string();
        }
        name = models::display_name(vendor, product, &name);
        if let Some(fields) = extras::missing_mapping(vendor, product) {
            pad.extend_mapping(fields);
        }
        let mut family = extras::family(vendor, product, pad.pad_type());
        // On a handheld PC, its XInput pad is the built-in controller, whatever id it gives.
        let built_in = self.handheld.filter(|_| xinput && !devnode::is_virtual(&path));
        if let Some(m) = built_in {
            family = Family::Handheld;
            if models::is_generic_name(&name) || name.starts_with("Xbox 360") {
                name = m.name.to_string();
            }
        }
        // A Flydigi pad: the model SDL found, and the pad's own report or device for what SDL
        // leaves out. A model SDL does not know is learnt from the pad's answer (`poll_flydigi`).
        let fd_type = pad.flydigi_type();
        let fd_kind = fd_type.map(flydigi::Kind::from_sdl).filter(|&k| k != flydigi::Kind::Other);
        let port: Option<Box<dyn SideReader>> = if vendor == flydigi::VENDOR && fd_type.is_some() {
            let port = V1Reader::open(&path).map(flydigi::side::Side::v1);
            if port.is_none() {
                self.note(format!("could not open the Flydigi pad's own report: {}", crate::sdl::error()));
            }
            port.map(|s| Box::new(s) as _)
        } else if (vendor, product) == (flydigi::VENDOR, flydigi::RECEIVER) {
            let port = V1Reader::on_receiver(&path).map(flydigi::side::Side::v1);
            if port.is_none() {
                self.note(format!("could not open the Flydigi receiver's own report: {}", crate::sdl::error()));
            }
            port.map(|s| Box::new(s) as _)
        } else if fd_kind == Some(flydigi::Kind::Apex5) {
            let port = flydigi::Port::open(&path).map(flydigi::side::Side::v2);
            if port.is_none() {
                self.note(format!("could not open the Flydigi Apex 5 for its triggers: {}", crate::sdl::error()));
            }
            port.map(|s| Box::new(s) as _)
        } else {
            None
        };
        // Before the hint and the drawing are worked out from it.
        if fd_kind == Some(flydigi::Kind::Apex2) {
            family = Family::FlydigiApex2;
        }
        let mut features = pad.features();
        features.force_triggers = family.is_dualsense();
        let mut hint = extras::hint(vendor, product, family).or_else(|| extras::name_hint(&name, xinput));
        // A newer Flydigi that SDL reads with its own driver was let in by Flydigi's app already.
        if hint == Some(Hint::FlydigiThirdParty) && fd_type.is_some() {
            hint = None;
        }
        let mut model = Model {
            name,
            brand: device::brand(vendor, pad.pad_type()),
            vendor,
            product,
            family,
            // A Joy-Con on its own is held sideways, in a charging grip too.
            art: match pad.pad_type() {
                device::PadType::JoyConLeft => extras::Art::JoyConLeft,
                device::PadType::JoyConRight => extras::Art::JoyConRight,
                _ => extras::art(family, vendor, product),
            },
            form: pad.form(),
            extras: extras::available(&features, |b| pad.has_button(b)),
            features,
            hint,
            store: binding::store_key(&identity, vendor, product),
            half,
            guid: self.sdl.joystick_guid(id),
        };
        if let Some(m) = built_in {
            model.extras = extras::HANDHELD[..m.buttons.len()].to_vec();
            model.store = format!("handheld:{}", m.name);
        }
        // The Flydigi's other listing has no name of its own: it goes by the pad's.
        if listing && let Some(first) = twin_of.and_then(|f| self.phys.get(&f)) {
            model.name = first.model.name.clone();
            model.family = first.model.family;
            model.art = first.model.art;
            model.hint = first.model.hint;
        }
        if let Some(kind) = fd_kind {
            model.apply_flydigi_kind(kind, false, port.is_some());
        }
        let mut p = Phys {
            tools: Tools::new(Instant::now()),
            resolved: Resolved::of(self.profiles.get(&model.store), &self.foreground),
            model,
            link,
            identity,
            instances,
            power: device::power(pad.power(), xinput),
            rings: rings::Link::of(vendor, product, &path),
            path,
            kind: Kind::Pending,
            state: PadState::default(),
            led: None,
            arrived: Instant::now(),
            led_first: None,
            led_sends: 0,
            rumbled: None,
            rumbles: 0,
            ds4_light: None,
            ds4_wakes: 0,
            motion: MotionState::default(),
            raw: RawInput::default(),
            repeat: None,
            flydigi: flydigi::side::Link { kind: fd_kind, twin: twin_of.is_some(), takes_report: true, ..Default::default() },
            // A handheld's own buttons go to its built-in controller.
            side: port.or_else(|| built_in.map(|_| Box::new(handheld::Buttons::new(self.handheld_held.clone())) as _)),
            woke: starts_awake(family, vendor, product),
            touched: Instant::now(),
            pad,
        };
        p.read_pad(Instant::now());
        p.woke |= mapping::significant(&PadState::default(), &p.state);
        let early = self.early_listing(vendor, product, &p.path);
        p.tools.runtime.output = p.state;
        let xbox = matches!(p.pad.pad_type(), device::PadType::Xbox360 | device::PadType::XboxOne);
        p.kind = if devnode::is_virtual(&p.path) {
            Kind::Own
        } else if xinput && !p.flydigi.twin {
            self.classify_xinput(&p.path).unwrap_or(Kind::Pending)
        } else if !VIRTUAL_PADS || devnode::is_native(&p.path, xbox) && !p.flydigi.twin {
            Kind::Native
        } else {
            self.hand_over(&p.identity, &p.model);
            // The event node that plays for a Flydigi until its own reports come: the pad takes its
            // player over, and the node joins it below.
            if let Some(d) = early.filter(|d| device::is_event_path(&self.phys[d].path)) {
                let left = self.phys[&d].kind;
                self.removed(d, Instant::now());
                if let Kind::Slot(s) = left
                    && self.roster.get(s).is_some_and(|x| x.identity != p.identity)
                    && !(self.fits(&p.model, s) && self.roster.hand_over(s, p.identity.clone()))
                {
                    self.forget(s);
                }
            }
            match self.roster.attach(id, p.identity.clone()) {
                Attached::New(s) | Attached::Rejoined(s) => Kind::Slot(s),
            }
        };
        let kind = p.kind;
        self.note(format!(
            "added {vendor:04x}:{product:04x} \"{}\" as \"{}\" ({:?}, {:?}, {:?})",
            p.pad.name(),
            p.model.name,
            p.model.family,
            p.link,
            kind
        ));
        if let Kind::Slot(s) = kind {
            match self.slots.get_mut(&s) {
                Some(x) => x.model = p.model.clone(),
                None => {
                    self.slots.insert(s, SlotState { model: p.model.clone(), target: None, failed_at: None });
                }
            }
        }
        self.phys.insert(id, p);
        if let Some(first) = twin_of.and_then(|f| self.phys.get_mut(&f)) {
            first.flydigi.twin = true;
        }
        if let Kind::Slot(s) = kind {
            if self.is_native(s) {
                // SDL numbered it when it opened; without a number, numbering another controller
                // never moves this one and rewrites its lights.
                self.phys[&id].pad.set_player(-1);
            } else {
                self.hide(id);
                if let Some(player) = self.target(s).and_then(Target::player) {
                    self.phys[&id].pad.set_player(player as i32);
                }
                self.resend(s);
                self.move_rumble(s);
            }
        }
        // Hidden as something else before (one half of a pair now split, or a controller set to
        // stay native while away): games read this one directly, so they must see it.
        let direct = match kind {
            Kind::Native => true,
            Kind::Slot(s) => self.is_native(s),
            _ => false,
        };
        if direct {
            let stale: Vec<String> = self.phys[&id].instances.iter().filter(|i| self.hider.is_hidden(i)).cloned().collect();
            self.hider.reveal(stale);
        }
        // The Flydigi's XInput listing came first, as a controller of its own, or stayed when this
        // one left before: it joins this one.
        if let Some(d) = early {
            self.removed(d, Instant::now());
            self.added(d);
        }
        self.sync_gyro();
        self.changed = true;
    }

    /// The two Joy-Cons a pair SDL just joined is made of: the two that just left, as SDL takes
    /// them away first, or at the start, the first two free ones in SDL's order, as SDL joins them.
    fn pair_halves(&mut self) -> Option<(String, String)> {
        let taken: Vec<String> = self
            .phys
            .values()
            .flat_map(|p| match &p.identity {
                Identity::Pair(l, r) => vec![l.clone(), r.clone()],
                _ => p.model.half.iter().cloned().collect(),
            })
            .collect();
        let now = Instant::now();
        self.gone_halves.retain(|(_, _, at)| now.duration_since(*at) < HALVES_WAIT);
        let gone: Vec<(bool, String)> = self.gone_halves.iter().rev().map(|(r, p, _)| (*r, p.clone())).collect();
        if let Some((l, r)) = device::pair_halves(&gone, &taken) {
            self.gone_halves.retain(|(_, p, _)| *p != l && *p != r);
            return Some((l, r));
        }
        device::pair_halves(&self.sdl.joycons(), &taken)
    }

    /// Joy-Cons joined or split keep a player, so games see no controller leave: a pair takes
    /// its left Joy-Con's slot (or its right one's), and a left Joy-Con its pair's. A slot nobody
    /// takes over is unplugged at once, as its controller will not come back. A slot is only
    /// taken over when its virtual controller is what the newcomer's profile asks for.
    fn hand_over(&mut self, identity: &Identity, model: &Model) {
        let away = |c: &Core, test: &dyn Fn(&Core, SlotId) -> bool| -> Vec<SlotId> {
            c.roster.slots().iter().filter(|s| s.devices.is_empty() && test(c, s.id)).map(|s| s.id).collect()
        };
        let slots: Vec<SlotId> = match (identity, model.half.as_deref()) {
            (Identity::Pair(l, r), _) => [l, r]
                .into_iter()
                .flat_map(|h| away(self, &|c, s| c.slots.get(&s).is_some_and(|x| x.model.half.as_ref() == Some(h))))
                .collect(),
            (_, Some(h)) => away(self, &|c, s| c.roster.get(s).is_some_and(|x| matches!(&x.identity, Identity::Pair(l, _) if l == h))),
            _ => Vec::new(),
        };
        let mut kept = false;
        for s in slots {
            if !kept && self.fits(model, s) && self.roster.hand_over(s, identity.clone()) {
                kept = true;
                self.note(format!("slot {} handed over to \"{}\"", s.0, model.name));
            } else {
                self.forget(s);
            }
        }
    }

    /// Whether a slot's virtual controller, or its absence, is what this controller's profile asks
    /// for.
    fn fits(&self, model: &Model, s: SlotId) -> bool {
        self.slots.get(&s).is_some_and(|x| {
            x.native(&self.profiles, &self.foreground, &self.running)
                == native(&self.profiles, &model.store, model.form, &self.foreground, &self.running)
                && self.output_of(&x.model.store) == self.output_of(&model.store)
        })
    }

    /// The other listing of a newer Flydigi SDL reads with its own driver at `path`, connected
    /// already as a controller of its own.
    fn early_listing(&self, vendor: u16, product: u16, path: &str) -> Option<DeviceId> {
        if vendor != flydigi::V2_VENDOR || is_flydigi_listing(vendor, path) {
            return None;
        }
        let early = self.phys.iter().find(|(_, q)| {
            (q.model.vendor, q.model.product) == (vendor, product)
                && is_flydigi_listing(vendor, &q.path)
                && devnode::same_usb_device(&q.path, path) != Some(false)
                && (matches!(q.kind, Kind::Native | Kind::Pending) || matches!(q.kind, Kind::Slot(_)) && !q.flydigi.twin)
        });
        early.map(|(&d, _)| d)
    }

    fn shares_link(&self, identity: &Identity, link: Link) -> bool {
        self.roster
            .slots()
            .iter()
            .filter(|s| &s.identity == identity)
            .flat_map(|s| s.devices.iter())
            .any(|d| self.phys.get(d).is_some_and(|p| p.link == link))
    }

    /// An XInput device is one of ours if its slot is one our controllers hold. While one of
    /// ours has no slot yet, the answer has to wait.
    fn classify_xinput(&self, path: &str) -> Option<Kind> {
        let Some(slot) = device::xinput_slot(path) else { return Some(Kind::Native) };
        if self.targets().any(|(_, t)| t.player() == Some(slot)) {
            return Some(Kind::Own);
        }
        if self.targets().any(|(_, t)| matches!(t.search, Search::Looking { .. })) {
            return None;
        }
        Some(Kind::Native)
    }

    fn removed(&mut self, id: DeviceId, now: Instant) {
        self.unopened.retain(|u| u.0 != id);
        let owner = self.owner_of(id);
        let Some(mut p) = self.phys.remove(&id) else {
            self.release_keys(owner);
            return;
        };
        self.note(format!("removed {:04x}:{:04x} \"{}\" ({:?})", p.model.vendor, p.model.product, p.model.name, p.link));
        if p.model.half.is_some() {
            self.gone_halves.retain(|(_, _, at)| now.duration_since(*at) < HALVES_WAIT);
            self.gone_halves.push((p.pad.pad_type() == device::PadType::JoyConRight, p.path.clone(), now));
        }
        // The event node of a pad that comes back is another one under the same name.
        if device::is_event_path(&p.path) && !p.instances.is_empty() {
            self.hider.reveal(std::mem::take(&mut p.instances));
        }
        self.updated.retain(|&d| d != id);
        self.desktop.send(id, Default::default());
        if p.tools.last_effect.is_some() {
            let _ = p.pad.trigger_effect(Default::default());
        }
        // Gone from SDL while still plugged in (Flydigi's app took it back): its effect would stay.
        // Once only, away from this thread: a pad really unplugged refuses.
        if let Some(t) = p.side.take().and_then(|s| s.close(false)) {
            crate::sdl::leave(t);
        }
        self.macro_held.remove(&id);
        if let Kind::Slot(s) = p.kind {
            self.roster.detach(id, now);
            // A twin left alone is a controller like any other, and can take a twin again.
            if p.flydigi.twin
                && let Some(&[other]) = self.roster.get(s).map(|slot| slot.devices.as_slice())
                && let Some(o) = self.phys.get_mut(&other)
            {
                o.flydigi.twin = false;
                // SDL reads this one through the very node that was hidden.
                if device::is_event_path(&o.path) {
                    self.hider.reveal(std::mem::take(&mut o.instances));
                }
            }
            let empty = self.roster.get(s).is_some_and(|slot| slot.devices.is_empty());
            let turned_off = self.turning_off.iter().any(|&(x, at)| x == id && now.duration_since(at) < TURN_OFF_WAIT);
            self.turning_off.retain(|&(x, at)| x != id && now.duration_since(at) < TURN_OFF_WAIT);
            if empty && (turned_off || self.is_native(s)) {
                // Turned off on purpose, or kept native with no virtual controller to keep: no
                // point waiting for it to come back.
                self.forget(s);
            } else {
                // Another connection of the same controller takes over, rumble included, or the
                // game sees it at rest.
                self.resend(s);
                self.move_rumble(s);
            }
        }
        // The keys stay down for the buttons the controller's other connection still holds.
        let other = match p.kind {
            Kind::Slot(s) if !self.is_native(s) => self.roster.source(s),
            _ => None,
        };
        match other.and_then(|d| self.phys.get(&d).map(|q| (d, q.state.buttons))) {
            Some((d, held)) => self.type_keys(owner, d, held, held),
            None => self.release_keys(owner),
        }
        self.changed = true;
    }

    fn hide(&mut self, id: DeviceId) {
        if !self.hiding {
            return;
        }
        let Some(p) = self.phys.get(&id) else { return };
        // Only a controller games can see as an Xbox controller is hidden; hiding one whose
        // virtual controller does not exist would take it away from games altogether.
        let Kind::Slot(s) = p.kind else { return };
        if self.target(s).is_none() || self.is_native(s) {
            return;
        }
        if !p.instances.is_empty() {
            self.hider.hide(p.instances.clone());
        }
    }

    /// What the hiding thread did: its state for the settings, and, once HidHide opens after
    /// failing to (another program held it, as at sign-in), the controllers hidden after all.
    fn follow_hider(&mut self) {
        let (changed, opened) = self.hider.poll();
        self.changed |= changed;
        if opened {
            let ids: Vec<DeviceId> = self.phys.keys().copied().collect();
            for id in ids {
                self.hide(id);
            }
        }
    }

    /// Sends a slot's current state: after its source changed or sent input, or to a new
    /// virtual controller.
    fn resend(&mut self, s: SlotId) {
        let source = self.roster.source(s);
        let report = source.map(|d| self.report_of(d)).unwrap_or_default();
        let Some(t) = self.slots.get_mut(&s).and_then(|x| x.target.as_mut()) else { return };
        t.want = match t.output {
            Output::Xbox360 => Report::Xusb(report),
            Output::DualShock4 => {
                let p = source.and_then(|d| self.phys.get(&d));
                let touchpad = p.is_some_and(|p| match p.resolved.profile.as_deref() {
                    Some(pr) => binding::touchpad_click(&pr.bindings, p.tools.runtime.output.buttons),
                    None => p.tools.runtime.output.pressed(mapping::button::TOUCHPAD),
                });
                let battery = ds4::battery(p.map_or(Power::Unknown, |p| p.power));
                let touches = p.map_or_else(Default::default, |p| p.tools.runtime.output.touches);
                Report::Ds4(ds4::Ds4Report {
                    touches,
                    ..ds4::from_xusb(&report, touchpad, battery, p.map_or(Motion::REST, |p| p.motion.reading()))
                })
            }
        };
        self.send(s);
    }

    /// The Xbox report for a device's state, with the Xbox buttons its buttons stand for. A button
    /// that does something else is taken out first, so the d-pad a stick makes stays.
    fn report_of(&self, dev: DeviceId) -> XusbReport {
        let Some(p) = self.phys.get(&dev) else { return XusbReport::default() };
        let profile = p.resolved.profile.as_deref();
        let mut state = p.tools.runtime.output;
        if let Some(pr) = profile {
            binding::take_out(&pr.bindings, &mut state);
            // The real triggers, before pressure can move them too.
            let triggers = motion::take_triggers(&mut state, pr.sticks.triggers);
            if p.model.features.pressure {
                motion::scale_pressure(&mut state, pr.pressure);
                motion::apply_pressure(&mut state, pr.pressure);
            }
            motion::shape_sticks(&mut state, &pr.sticks);
            motion::push_axis(&mut state, pr.sticks.triggers, triggers);
            if p.model.features.pressure {
                motion::apply_pressure_stick(&mut state, pr.pressure);
            }
            motion::apply_dpad_stick(&mut state, pr.sticks.dpad);
        }
        let mut r = mapping::to_xusb(&state);
        // The gyro adds to the right stick, so the stick still turns and the gyro fine-tunes.
        let aim = p.motion.aim_out;
        if aim != (0, 0) && !profile.is_some_and(|pr| cfg!(windows) && pr.lab.flick.enabled) {
            r.thumb_rx = (i32::from(r.thumb_rx) + i32::from(aim.0)).clamp(-32768, 32767) as i16;
            r.thumb_ry = (i32::from(r.thumb_ry) + i32::from(aim.1)).clamp(-32768, 32767) as i16;
        }
        if let Some(pr) = profile {
            binding::overlay(&pr.bindings, &p.tools.runtime.output, &mut r);
            if let Some((since, _)) = p.repeat
                && binding::repeat_on(since, Instant::now())
            {
                binding::repeating(&pr.bindings, p.tools.runtime.output.buttons).press(&mut r);
            }
        }
        if let Some(b) = self.macro_held.get(&dev) {
            b.press(&mut r);
        }
        r
    }

    /// Sends again, as they go down and up, the Xbox buttons held buttons repeat: input alone
    /// would send them only when the controller changes.
    fn repeat_buttons(&mut self, now: Instant) {
        let mut due = Vec::new();
        for (&id, p) in self.phys.iter_mut() {
            let on = p.tools.runtime.output.buttons & p.resolved.repeats != 0;
            let changed = match (on, p.repeat) {
                (false, None) => false,
                (false, Some(_)) => {
                    p.repeat = None;
                    true
                }
                // Pressed just now: the input that held it sent it down already.
                (true, None) => {
                    p.repeat = Some((now, true));
                    false
                }
                (true, Some((since, down))) => {
                    let now_down = binding::repeat_on(since, now);
                    p.repeat = Some((since, now_down));
                    now_down != down
                }
            };
            if changed
                && let Kind::Slot(s) = p.kind
                && self.roster.source(s) == Some(id)
                && !due.contains(&s)
            {
                due.push(s);
            }
        }
        for s in due {
            if !self.is_native(s) {
                self.resend(s);
            }
        }
    }

    /// Presses and lets go of the Xbox buttons macros tap, on the virtual controller of the
    /// controller that played each.
    fn macro_buttons(&mut self) {
        let mut moved = Vec::new();
        while let Ok(tap) = self.keyboard.taps().try_recv() {
            let (Tap::Down(dev, b) | Tap::Up(dev, b)) = tap;
            let was = self.macro_held.remove(&dev).unwrap_or_default();
            let held = if matches!(tap, Tap::Down(..)) { was.with(b) } else { was.without(b) };
            if !held.is_empty() {
                self.macro_held.insert(dev, held);
            }
            // Only the connection games are shown counts, as with the controller's own buttons.
            if let Some(s) = self.slot_driven_by(dev)
                && !moved.contains(&s)
            {
                moved.push(s);
            }
        }
        for s in moved {
            if !self.is_native(s) {
                self.resend(s);
            }
        }
    }

    /// Brings the keys an owner holds in line with its controller's extra buttons, and starts
    /// the macros of the buttons just pressed. Held keys follow the buttons' state rather than
    /// their release, which can come from another connection of the controller than the press.
    fn type_keys(&mut self, s: Owner, dev: DeviceId, before: u64, after: u64) {
        self.switch_profiles(dev, before, after);
        let bindings = self.phys.get(&dev).and_then(|p| p.resolved.profile.as_deref()).map(|p| &p.bindings);
        let mut i = 0;
        while i < self.held.len() {
            let (owner, button, chord) = self.held[i];
            let still = owner != s
                || (after & 1 << button != 0 && matches!(bindings.and_then(|b| b.get(&button)), Some(Action::Keys(c)) if *c == chord));
            if still {
                i += 1;
            } else {
                self.keyboard.release(chord);
                self.held.remove(i);
            }
        }
        let Some(b) = bindings else { return };
        for (&button, action) in b {
            if after & 1 << button == 0 {
                continue;
            }
            match action {
                Action::Keys(c) if !self.held.iter().any(|h| h.0 == s && h.1 == button) => {
                    self.keyboard.press(*c);
                    self.held.push((s, button, *c));
                }
                Action::Macro(steps) if before & 1 << button == 0 => self.keyboard.play(steps.clone(), dev),
                _ => {}
            }
        }
    }

    /// Asks for the profile switches of the buttons just pressed. The resident process makes
    /// them; a snapshot wakes it to.
    fn switch_profiles(&mut self, dev: DeviceId, before: u64, after: u64) {
        let Some(p) = self.phys.get(&dev) else { return };
        let Some(profile) = p.resolved.profile.as_deref() else { return };
        for (&button, action) in &profile.bindings {
            if action.switches_profile() && after & !before & 1 << button != 0 {
                crate::profile::ask_switch(&p.model.store, *action == Action::NextProfile);
                self.changed = true;
            }
        }
    }

    /// Whether another profile could make the slot's controller, kept native now, an Xbox one.
    fn native_by_profile(&self, s: SlotId) -> bool {
        self.slots.get(&s).is_some_and(|x| self.profiles.get(&x.model.store).is_some_and(|p| !p.always_native(x.model.form)))
    }

    /// Gives each light bar the colour its profile asks for: the player's, a chosen one, the
    /// battery's or none, blinking once a second when the battery is nearly empty. Only a change
    /// is sent.
    fn update_lights(&mut self, now: Instant) {
        if now.duration_since(self.lights_at) < Duration::from_millis(25) {
            return;
        }
        self.lights_at = now;
        // Half a second on, half off.
        let blink_off = now.duration_since(self.started).as_millis() % 1000 >= 500;
        let default = Profile::default();
        let slot_native = |s: SlotId| self.slots.get(&s).is_some_and(|x| x.native(&self.profiles, &self.foreground, &self.running));
        let target = |s: SlotId| self.slots.get(&s).and_then(|x| x.target.as_ref());
        let mut first_lit = Vec::new();
        for (&id, p) in self.phys.iter_mut() {
            // Where controllers stay as they are, their lights are still OpenController's to set.
            let player = match p.kind {
                Kind::Slot(s) if slot_native(s) && !self.profiles.get(&p.model.store).is_some_and(|x| x.native_light) => {
                    p.led = None;
                    p.ds4_light = None;
                    continue;
                }
                Kind::Slot(s) => target(s).and_then(Target::player),
                Kind::Native if !VIRTUAL_PADS => None,
                _ => continue,
            };
            if !p.model.features.light_bar {
                continue;
            }
            let battery = match p.power {
                Power::Battery(l) | Power::Charging(l) => l,
                _ => None,
            };
            let pr = p.resolved.profile.as_deref().unwrap_or(&default);
            let low = matches!(p.power, Power::Battery(Some(l)) if l <= LOW_BATTERY);
            let color = if pr.low_battery_flash && low && blink_off {
                [0, 0, 0]
            } else {
                let base = profile::light_color(pr.light, pr.brightness, player, battery);
                if pr.light == crate::profile::Light::Off {
                    base
                } else {
                    let rumble = match p.kind {
                        Kind::Slot(s) => target(s).map_or(0, |t| t.rumble.0.max(t.rumble.1)),
                        _ => 0,
                    };
                    crate::lab::dynamic_color(
                        pr.lab.dynamic,
                        base,
                        pr.brightness,
                        now.duration_since(self.started),
                        now.duration_since(p.tools.activity),
                        rumble,
                    )
                }
            };
            if p.led != Some(color) {
                p.pad.set_led(color);
                p.led = Some(color);
                p.led_sends = p.led_sends.saturating_add(1);
                if p.led_first.is_none() {
                    p.led_first = Some(now);
                    first_lit.push(format!("{:04x}:{:04x} light set to #{}", p.model.vendor, p.model.product, hex(color)));
                }
                self.input_changed = true;
            }
            // Copies of the DualShock 4 take the light only with the rumble. Only while the rumble
            // is OpenController's, as a game playing with the controller itself would have its
            // rumble stopped, and never during a rumble of OpenController's own. Only when it
            // changes: a DualShock 4 over Bluetooth sent the same light again and again stops
            // sending its input within a minute (1.0.4). One still in its simple reports is the
            // exception, a few times.
            let asleep = p.link == Link::Bluetooth && p.power == Power::Unknown && p.ds4_wakes < DS4_WAKES;
            let wake = asleep && p.ds4_light.is_some_and(|(_, at)| now.duration_since(at) >= DS4_WAKE_GAP);
            if p.model.family == Family::DualShock4
                && let Kind::Slot(s) = p.kind
                && !slot_native(s)
                && (wake || p.ds4_light.is_none_or(|(c, at)| c != color && now.duration_since(at) >= DS4_LIGHT_GAP))
                && p.flydigi.knock.is_none()
                && !self.identify.iter().any(|&(d, _)| d == id)
            {
                // The slot's rumble is this controller's only while it is the one rumbling.
                let (low, high) = p.strength(target(s).filter(|t| t.rumble_to == Some(id)).map_or((0, 0), |t| t.rumble));
                p.pad.set_ds4_light(color, mapping::motor(low), mapping::motor(high));
                p.ds4_light = Some((color, now));
                if wake {
                    p.ds4_wakes += 1;
                    p.led_sends = p.led_sends.saturating_add(1);
                }
            }
        }
        for line in first_lit {
            self.note(line);
        }
    }

    /// Whether OpenController sets a controller's light now: not while it is left native to games,
    /// unless its owner asked for the light anyway.
    fn light_is_ours(&self, p: &Phys) -> bool {
        match p.kind {
            Kind::Slot(s) => {
                !self.slots.get(&s).is_some_and(|x| x.native(&self.profiles, &self.foreground, &self.running))
                    || self.profiles.get(&p.model.store).is_some_and(|x| x.native_light)
            }
            Kind::Native => !VIRTUAL_PADS,
            _ => false,
        }
    }

    /// For a report: which of a controller's profiles is in use, and what put it there.
    fn profile_in_use(&self, p: &Phys) -> Option<String> {
        let pr = self.profiles.get(&p.model.store)?;
        let i = pr.in_use(&self.foreground);
        let name = if pr.list[i].name.is_empty() { "unnamed".to_string() } else { format!("{:?}", pr.list[i].name) };
        let by_program = !self.foreground.is_empty()
            && pr.picked_for.as_deref() != Some(self.foreground.as_str())
            && pr.list[i].programs.contains(&self.foreground);
        let by = if by_program { format!("switched on by {}", self.foreground) } else { "picked".to_string() };
        Some(format!("{} of {}, {name}, {by}", i + 1, pr.list.len()))
    }

    /// Lets go of every key an owner holds down: its controller left, or its assignments changed.
    fn release_keys(&mut self, s: Owner) {
        let (mine, rest): (Vec<_>, Vec<_>) = self.held.drain(..).partition(|h| h.0 == s);
        self.held = rest;
        for (_, _, c) in mine {
            self.keyboard.release(c);
        }
    }

    /// Sends a virtual controller what it should show: its marker while its slot is looked
    /// for, its input otherwise. A refused report is sent again after a pause, not on every
    /// pass, and refusals that show the bus has gone are noted for `housekeeping`.
    fn send(&mut self, s: SlotId) {
        let (Some(bus), Some(t)) = (self.bus.as_ref(), self.slots.get_mut(&s).and_then(|x| x.target.as_mut())) else { return };
        let report = t.showing();
        if t.last == Some(report) {
            return;
        }
        let now = Instant::now();
        if t.refused.is_some_and(|(_, again)| now < again) {
            return;
        }
        match bus.submit(&mut self.io, t.serial, &report) {
            Ok(()) => {
                t.last = Some(report);
                t.accepted = true;
                t.refused = None;
            }
            Err(code) => {
                let since = t.refused.map_or(now, |(since, _)| since);
                t.refused = Some((since, now + RESEND_PAUSE));
                if bus_gone(code, t.accepted, now.duration_since(since)) {
                    self.bus_refused.get_or_insert(format!("error {code}"));
                }
            }
        }
    }

    /// Forwards every controller that sent a report since the last pass.
    fn forward(&mut self, now: Instant) {
        let updated = std::mem::take(&mut self.updated);
        for &id in &updated {
            let driving = self.drives_its_slot(id);
            let Some(p) = self.phys.get_mut(&id) else { continue };
            // One of our own virtual controllers, reporting back what was just sent to it.
            if p.kind == Kind::Own {
                continue;
            }
            // Nor the event node beside a Flydigi's own reports, whose presses nobody made.
            if p.flydigi.twin && device::is_event_path(&p.path) {
                continue;
            }
            p.flydigi.takes_report = !p.flydigi.twin || driving;
            let before = p.state;
            let sdl_before = p.flydigi.sdl_state;
            let aim_before = p.motion.aim_out;
            let (rate_before, accel_before) = (p.motion.rate, p.motion.accel);
            p.read_pad(now);
            if mapping::significant(&before, &p.state) {
                p.touched = now;
            }
            if !p.woke && mapping::significant(&PadState::default(), &p.state) {
                p.woke = true;
                self.changed = true;
            }
            if p.motion.gyro_on {
                let gyro = p.resolved.profile.as_ref().map(|x| x.gyro).unwrap_or_default();
                let active = motion::gyro_active(&gyro, &p.state, &before, &mut p.motion.gyro_toggled);
                p.read_motion(now, gyro.tilt);
                let m = &mut p.motion;
                m.gyro_active = active;
                match (active, m.rate) {
                    (true, Some(rate)) => {
                        let dt = m.aim_at.map_or(0.004, |t| now.duration_since(t).as_secs_f32());
                        m.aim_out = m.aim.update(rate, dt, gyro, motion::aiming(&p.state));
                        m.aim_at = Some(now);
                    }
                    _ => m.stop_aim(),
                }
            }
            let m = &mut p.motion;
            let moved = m.rate != rate_before || m.accel != accel_before;
            // The window shows the gyro's reading too, but not its noise at rest: that alone would
            // send it every reading.
            let shown = gyro_moved(m.rate_shown, m.rate);
            if shown {
                m.rate_shown = m.rate;
            }
            let aim_moved = m.aim_out != aim_before;
            self.input_changed |= shown || p.state != before || aim_moved;
            // A DualShock 4 carries the motion to games, so it is sent on as it changes.
            let carries_motion = matches!(p.kind, Kind::Slot(s) if self.slots.get(&s).and_then(|x| x.target.as_ref()).is_some_and(|t| t.output == Output::DualShock4));
            if p.state == before && !aim_moved && !(moved && carries_motion) {
                continue;
            }
            let (kind, state) = (p.kind, p.state);
            // A receiver's twins both get the pad's own report, and the one not driving drops it:
            // only what SDL read of each may move the slot.
            let (from, to) = if p.flydigi.twin { (sdl_before, p.flydigi.sdl_state) } else { (before, state) };
            // Any button can type keys, not only the extra ones.
            if let Kind::Slot(s) = kind {
                // Stick noise on the idle connection of a controller connected twice must not
                // pull the slot over to it.
                if mapping::significant(&from, &to) && self.roster.touched(id) {
                    self.changed = true;
                    self.move_rumble(s);
                }
                if self.roster.source(s) == Some(id) && !self.is_native(s) {
                    self.resend_due.push(s);
                }
            }
        }
        self.updated = updated;
        self.updated.clear();
    }

    /// Sends the slots `forward` and `update_tools` changed, once each, after the tools have
    /// worked out the output a report is made of.
    fn flush_resends(&mut self) {
        let mut due = std::mem::take(&mut self.resend_due);
        for (i, &s) in due.iter().enumerate() {
            if !due[..i].contains(&s) {
                self.resend(s);
            }
        }
        due.clear();
        self.resend_due = due;
    }

    fn update_tools(&mut self, now: Instant) {
        let mut ids = std::mem::take(&mut self.tool_ids);
        ids.clear();
        ids.extend(self.phys.keys().copied());
        let mut dsu_frames = Vec::new();
        for &id in &ids {
            let kind = self.phys[&id].kind;
            let source = match kind {
                Kind::Slot(s) => self.roster.source(s),
                _ => None,
            };
            let (owned, mapped) = match kind {
                Kind::Slot(s) => (source == Some(id), !self.is_native(s)),
                Kind::Native => (true, false),
                _ => (false, false),
            };
            // Another device drives this one's slot: for a receiver's twin, the other listing.
            let other_drives = source.is_some_and(|src| src != id);
            let cfg = self.phys[&id].resolved.profile.as_ref().map(|p| p.lab).unwrap_or_default();
            // A game mod's effects, over the Lab's, for a controller that plays.
            let from_mods = if owned { self.mods.effects(&self.foreground) } else { [None; 2] };
            let game_rumble = match kind {
                Kind::Slot(s) if owned => self.target(s).map(|t| t.rumble).unwrap_or_default(),
                _ => (0, 0),
            };
            let p = self.phys.get_mut(&id).unwrap();
            let mut before = p.tools.runtime.output;
            if owned {
                if !p.tools.runtime.active {
                    // A connection taking its slot over: what it last output is stale, its
                    // buttons at the last pass tell which presses are new.
                    p.tools.runtime = Default::default();
                    before = PadState { buttons: p.tools.seen, ..p.state };
                }
                let mouse = p.tools.runtime.update(p.state, cfg, mapped, p.motion.rate, now);
                p.tools.runtime.active = true;
                let mouse_on = cfg!(windows)
                    && (cfg.touch.mode != crate::lab::TouchMode::Off || mapped && (cfg.flick.enabled || cfg.wheel.uses_mouse()));
                if mouse_on || p.tools.mouse_on {
                    self.desktop.send(id, mouse);
                }
                p.tools.mouse_on = mouse_on;
                if p.state.buttons != 0
                    || p.state.touches.iter().any(|t| t.down)
                    || p.state.axes.iter().any(|v| i32::from(*v).abs() > 6000)
                    || p.motion.rate.is_some_and(|rate| rate.iter().any(|v| v.abs() > 0.01))
                {
                    p.tools.activity = now;
                }
            } else {
                if p.tools.mouse_on {
                    self.desktop.send(id, Default::default());
                    p.tools.mouse_on = false;
                }
                p.tools.runtime.active = false;
                p.tools.trial = None;
            }
            let (mut effects, expired) = p.tools.wanted(cfg, owned, now);
            self.changed |= expired;
            let shake = cfg
                .trigger_rumble
                .levels(game_rumble, [p.state.axes[mapping::axis::LEFT_TRIGGER], p.state.axes[mapping::axis::RIGHT_TRIGGER]]);
            if p.model.features.trigger_rumble && !p.model.family.is_dualsense() {
                let due = match p.tools.trigger_rumble {
                    None => shake != [0; 2],
                    Some((last, at)) => last != shake || shake != [0; 2] && now.duration_since(at) >= RUMBLE_RENEW,
                };
                if due {
                    p.pad.rumble_triggers(mapping::motor(shake[0]), mapping::motor(shake[1]), RUMBLE_MS);
                    p.tools.trigger_rumble = Some((shake, now));
                }
            }
            if p.model.family.is_dualsense() {
                // The game's rumble takes a trigger over from its Lab effect while it lasts.
                for (effect, level) in effects.iter_mut().zip(shake) {
                    if level > 0 {
                        *effect = crate::lab::TriggerRumble::effect(level);
                    }
                }
                let active = effects.iter().any(|e| e.mode != crate::lab::EffectMode::Off && e.strength > 0);
                let due = match p.tools.last_effect {
                    None => active || p.tools.trial.is_some(),
                    Some((last, at)) => {
                        let since = now.duration_since(at);
                        last != effects && since >= EFFECT_GAP || (active || p.tools.error.is_some()) && since >= Duration::from_secs(1)
                    }
                };
                if due {
                    let error = p.pad.trigger_effect(effects).err();
                    self.changed |= error != p.tools.error;
                    p.tools.error = error;
                    p.tools.last_effect = Some((effects, now));
                }
            } else if flydigi_triggers(p) {
                // The other listing of the receiver drives the pad's triggers; this one must not
                // turn them off. Told afresh should it take the slot.
                let out =
                    if p.flydigi.twin && other_drives { Out::Quiet } else { Out::Triggers(flydigi::side::wanted(from_mods, effects)) };
                if let Some(took) = p.side.as_mut().and_then(|s| s.output(out)) {
                    let error = (!took).then(|| "The controller did not take the trigger effect.".to_string());
                    self.changed |= error != p.tools.error;
                    p.tools.error = error;
                }
            }
            if owned && cfg.dsu && p.motion.rate.is_some() && p.motion.accel.is_some() {
                if p.motion.accel != p.tools.motion_accel {
                    p.tools.motion_accel = p.motion.accel;
                    p.tools.motion_us = now.duration_since(self.started).as_micros() as u64;
                }
                for i in 0..2 {
                    let down = p.state.touches[i].down;
                    if down && !p.tools.touches[i] {
                        p.tools.touch_ids[i] = p.tools.touch_ids[i].wrapping_add(2);
                    }
                    p.tools.touches[i] = down;
                }
                let source_key = dsu_source_key(&p.model.store, &p.path);
                let hash = source_key.bytes().fold(0xcbf29ce484222325u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001b3));
                let mut mac = [0; 6];
                mac.copy_from_slice(&hash.to_le_bytes()[..6]);
                mac[0] = (mac[0] & 0xfc) | 2;
                let battery = match p.power {
                    Power::Charging(_) => 0xee,
                    Power::Battery(Some(v)) => {
                        if v >= 95 {
                            5
                        } else if v >= 60 {
                            4
                        } else if v >= 30 {
                            3
                        } else if v >= 10 {
                            2
                        } else {
                            1
                        }
                    }
                    _ => 0,
                };
                dsu_frames.push((
                    source_key,
                    crate::dsu::Frame {
                        state: p.state,
                        motion: p.motion.reading(),
                        connection: if p.link == Link::Bluetooth { 2 } else { 1 },
                        battery,
                        mac,
                        timestamp_us: p.tools.motion_us,
                        touch_ids: p.tools.touch_ids,
                    },
                ));
            }
            p.tools.seen = p.state.buttons;
            let after = p.tools.runtime.output;
            let mic_press =
                owned && crate::microphone::pressed(before.buttons, after.buttons) && p.model.family.is_dualsense() && p.resolved.mic;
            if mic_press {
                self.microphone.toggle();
            }
            if owned && before != after {
                self.input_changed = true;
                if let Kind::Slot(s) = kind
                    && mapped
                {
                    self.resend_due.push(s);
                }
            }
            if owned && (before.buttons != after.buttons || !self.held.is_empty()) {
                match kind {
                    Kind::Slot(s) if mapped => self.type_keys(Owner::Slot(s), id, before.buttons, after.buttons),
                    Kind::Native => self.type_keys(Owner::Device(id), id, before.buttons, after.buttons),
                    // A button that switched to a native profile switches back from it.
                    Kind::Slot(s) if self.native_by_profile(s) => self.switch_profiles(id, before.buttons, after.buttons),
                    _ => {}
                }
            }
        }
        self.tool_ids = ids;
        let dsu_enabled = self.dsu_enabled;
        // Off, the server is told once and then left asleep.
        if (dsu_enabled || self.dsu_on) && now.duration_since(self.dsu_at) >= Duration::from_millis(8) {
            self.dsu_at = now;
            let mut frames = [None; 4];
            dsu_frames.sort_by(|a, b| a.0.cmp(&b.0));
            for (store, frame) in &dsu_frames {
                let slot = self.dsu_slots.iter().position(|s| s.as_ref() == Some(store)).or_else(|| {
                    self.dsu_slots.iter().position(|s| s.is_none() || !dsu_frames.iter().any(|(key, _)| s.as_ref() == Some(key)))
                });
                if let Some(slot) = slot {
                    self.dsu_slots[slot] = Some(store.clone());
                    frames[slot] = Some(*frame);
                }
            }
            // Kept on until the server has taken the update that turns it off.
            if self.dsu.update(dsu_enabled, frames) {
                self.dsu_on = dsu_enabled;
            }
        }
        if let Some(status) = self.dsu.status()
            && status != self.dsu_seen
        {
            self.dsu_seen = status;
            self.changed = true;
        }
    }

    fn feedback(&mut self, now: Instant) {
        while let Ok(fb) = self.feedback_rx.try_recv() {
            let found = self.slots.iter_mut().find_map(|(&s, x)| Some((s, x.target.as_mut().filter(|t| t.serial == fb.serial)?)));
            let Some((s, t)) = found else { continue };
            let rumble = (fb.large_motor, fb.small_motor);
            if rumble == t.rumble {
                continue;
            }
            t.rumble = rumble;
            t.rumble_sent = now;
            self.apply_rumble(s);
            if rumble != (0, 0)
                && let Some(p) = self.roster.source(s).and_then(|d| self.phys.get_mut(&d))
            {
                p.rumbled = Some((rumble, now));
                p.rumbles = p.rumbles.saturating_add(1);
            }
        }
        let stale: Vec<SlotId> = self
            .targets()
            .filter(|(_, t)| t.rumble != (0, 0) && now.duration_since(t.rumble_sent) >= RUMBLE_RENEW)
            .map(|(s, _)| s)
            .collect();
        for s in stale {
            if let Some(t) = self.slots.get_mut(&s).and_then(|x| x.target.as_mut()) {
                t.rumble_sent = now;
            }
            self.apply_rumble(s);
        }
    }

    fn apply_rumble(&mut self, s: SlotId) {
        let source = self.roster.source(s);
        let Some(t) = self.slots.get_mut(&s).and_then(|x| x.target.as_mut()) else { return };
        if let Some(p) = source.and_then(|d| self.phys.get(&d)) {
            let (low, high) = p.strength(t.rumble);
            p.pad.rumble(mapping::motor(low), mapping::motor(high), RUMBLE_MS);
            t.rumble_to = source;
        }
    }

    /// The source of a slot changed: the rumble follows it.
    fn move_rumble(&mut self, s: SlotId) {
        let source = self.roster.source(s);
        let Some(t) = self.target(s) else { return };
        if t.rumble_to != source
            && let Some(p) = t.rumble_to.and_then(|d| self.phys.get(&d))
        {
            p.pad.rumble(0, 0, 0);
        }
        if t.rumble != (0, 0) {
            self.apply_rumble(s);
        }
    }

    fn housekeeping(&mut self, now: Instant) {
        if self.bus.is_none() && now >= self.bus_retry {
            self.connect_bus();
        }
        if let Some(why) = self.bus.as_deref().and_then(VBus::lost) {
            self.leave_viiper(why);
        }
        // The slots keep their controllers, shown to games until the bus is back. Connecting is
        // tried at most every `RETRY`, so a bus that keeps refusing is not reconnected in a loop.
        if now >= self.bus_retry
            && let Some(why) = self.bus_refused.take()
        {
            self.note(format!("virtual controller bus refuses reports ({why}); connecting again"));
            self.close_bus();
            self.connect_bus();
        }
        let due: Vec<DeviceId> = self.unopened.iter().filter(|u| now >= u.1).map(|u| u.0).collect();
        for id in due {
            if self.sdl.is_gamepad(id) {
                self.added(id);
            } else {
                self.unopened.retain(|u| u.0 != id);
            }
        }
        self.follow_hider();
        let lit: Vec<u16> = self.phys.values().filter_map(|p| Some(p.rings.as_ref()?.product())).collect();
        for p in self.phys.values_mut() {
            if let Some(r) = p.rings.as_mut() {
                r.watch(self.looking);
                self.changed |= r.poll(now, lit.iter().filter(|x| **x == r.product()).count() == 1);
            }
        }
        flydigi::let_go();
        self.turn_off_unused(now);
        self.plug_missing(now);
        self.watch_flydigi_app();
        self.find_player_slots(now);
        self.update_lights(now);
        let unsent: Vec<SlotId> = self.targets().filter(|(_, t)| t.last != Some(t.showing())).map(|(s, _)| s).collect();
        for s in unsent {
            self.send(s);
        }
        let pending: Vec<DeviceId> = self.phys.iter().filter(|(_, p)| p.kind == Kind::Pending).map(|(&id, _)| id).collect();
        for id in pending {
            if let Some(k) = self.classify_xinput(&self.phys[&id].path) {
                self.phys.get_mut(&id).unwrap().kind = k;
                self.changed = true;
            }
        }
        for s in self.roster.expire(now) {
            self.forget(s);
            self.changed = true;
        }
        let (done, waiting): (Vec<_>, Vec<_>) = self.identify.drain(..).partition(|(_, until)| now >= *until);
        self.identify = waiting;
        // The identification rumble replaced the game's; put it back.
        for (dev, _) in done {
            if let Some(s) = self.roster.slot_of(dev) {
                self.apply_rumble(s);
            }
        }
    }

    /// Turns a Bluetooth controller off by dropping its link. Returns false for one that cannot
    /// be: connected another way, or without an address to ask for.
    fn power_off(&mut self, dev: DeviceId, now: Instant) -> bool {
        let Some(address) = self.phys.get(&dev).filter(|p| can_power_off(p)).and_then(|p| device::bluetooth_address(&p.identity)) else {
            return false;
        };
        self.turning_off.push((dev, now));
        (self.disconnect)(address);
        true
    }

    /// Turns off the Bluetooth controllers nobody touched for the time picked in the settings.
    fn turn_off_unused(&mut self, now: Instant) {
        // Past the wait, one still there was not turned off: it is taken as any other again.
        self.turning_off.retain(|&(_, at)| now.duration_since(at) < TURN_OFF_WAIT);
        let Some(after) = self.turn_off_idle else { return };
        let leaving = |id: &DeviceId| self.turning_off.iter().any(|(d, _)| d == id);
        let unused: Vec<DeviceId> = self
            .phys
            .iter()
            .filter(|(id, p)| can_power_off(p) && now.duration_since(p.touched) >= after && !leaving(id))
            .map(|(&id, _)| id)
            .collect();
        for id in unused {
            let p = self.phys.get_mut(&id).unwrap();
            // One that stays (a radio that refused) is tried again after as long again.
            p.touched = now;
            let name = p.model.name.clone();
            if self.power_off(id, now) {
                self.note(format!("turned \"{name}\" off after {} min without use", after.as_secs() / 60));
            }
        }
    }

    /// Asks for a virtual controller for every slot that has a controller and none yet, and
    /// sets up the ones that are ready.
    fn plug_missing(&mut self, now: Instant) {
        let Some(plugger) = self.plugger.as_ref() else { return };
        let wanting: Vec<(SlotId, Output)> = self
            .roster
            .slots()
            .iter()
            .filter(|s| s.lost_since.is_none() && self.target(s.id).is_none() && !plugger.is_pending(s.id))
            .filter(|s| self.slots.get(&s.id).and_then(|x| x.failed_at).is_none_or(|t| now.duration_since(t) >= RETRY))
            .filter(|s| !self.is_native(s.id))
            .filter(|s| s.devices.iter().any(|d| self.phys.get(d).is_some_and(|p| p.woke)))
            .map(|s| (s.id, self.output_of_slot(s.id)))
            .collect();
        let Some(plugger) = self.plugger.as_mut() else { return };
        for (s, output) in wanting {
            plugger.request(s, output);
        }
        let mut viiper_failed = None;
        for (s, output, result) in plugger.finished() {
            match result {
                Ok(serial) => self.plugged(s, serial, output, now),
                Err(e) => {
                    if self.bus_driver == VirtualDriver::Viiper {
                        viiper_failed = Some(e.clone());
                    }
                    if let Some(x) = self.slots.get_mut(&s) {
                        x.failed_at = Some(now);
                    }
                    self.bus_error = Some(Driver::Failed(e));
                    // Hidden by an earlier run of this slot: games must at least see the original.
                    let ids = self.slot_instances(s);
                    self.hider.reveal(ids);
                }
            }
            self.changed = true;
        }
        // A VIIPER that starts but cannot attach a controller (a usbip-win2 it does not know)
        // gives none at all: ViGEmBus takes over.
        if let Some(e) = viiper_failed {
            self.leave_viiper(e);
        }
    }

    /// A virtual controller for `s` is ready: it gets the slot's input, rumble and player.
    fn plugged(&mut self, s: SlotId, serial: u32, output: Output, now: Instant) {
        let Some(bus) = self.bus.clone() else { return };
        // The controller was turned off, stayed away, was kept native or set to show itself as
        // something else while it was being plugged in.
        let wanted = self.output_of_slot(s);
        let free = self.roster.get(s).is_some() && self.slots.get(&s).is_some_and(|x| x.target.is_none());
        if !free || self.is_native(s) || wanted != output {
            let _ = bus.unplug(&mut self.io, serial);
            return;
        }
        let listener = bus.listen(serial, output, self.feedback_tx.clone());
        let search = if PLAYER_SLOTS && output == Output::Xbox360 {
            Search::Looking {
                marker: xinput::marker(serial),
                until: now + SLOT_WAIT,
                next_look: now,
                research: false,
                backoff: Duration::from_secs(1),
            }
        } else {
            Search::Unsought
        };
        let target = Target {
            serial,
            output,
            search,
            want: Report::rest(output),
            last: None,
            accepted: false,
            refused: None,
            rumble: (0, 0),
            rumble_sent: now,
            rumble_to: None,
            listener,
        };
        if let Some(x) = self.slots.get_mut(&s) {
            x.failed_at = None;
            x.target = Some(target);
        }
        let devices = self.roster.get(s).map(|x| x.devices.clone()).unwrap_or_default();
        for &d in &devices {
            self.hide(d);
        }
        if !PLAYER_SLOTS {
            self.number_players();
        }
        self.resend(s);
    }

    /// Finds which XInput slot each new virtual controller got, by looking for its marker
    /// where games look, and lights that player number on the physical controller.
    fn find_player_slots(&mut self, now: Instant) {
        if !PLAYER_SLOTS {
            return;
        }
        let mut lit = Vec::new();
        let mut free = None;
        let bus = self.bus.as_deref();
        for (&s, x) in self.slots.iter_mut() {
            // A DualShock 4 has no XInput slot.
            let Some(t) = x.target.as_mut().filter(|t| t.output == Output::Xbox360) else { continue };
            match t.search {
                Search::Found(_) | Search::Unsought => {}
                // Picked up while looked for again: its input goes on, and it looks later.
                Search::Looking { research: true, backoff, .. } if !t.at_rest() => {
                    t.search = Search::Waiting { next: now + backoff, backoff }
                }
                Search::Looking { marker, until, next_look, research, backoff } => {
                    let shown = t.last == Some(Report::Xusb(marker)) && now >= next_look;
                    if shown {
                        t.search = Search::Looking { marker, until, next_look: now + MARKER_POLL, research, backoff };
                    }
                    if let Some(i) = shown.then(|| bus.and_then(|b| b.find_player(&marker))).flatten() {
                        t.search = Search::Found(i);
                        lit.push((s, i));
                    } else if now >= until {
                        // No slot: a fifth controller, which XInput games cannot see.
                        t.search = Search::Waiting { next: now + backoff, backoff: (backoff * 2).min(SEARCH_BACKOFF_MAX) };
                        self.changed = true;
                    }
                }
                // Looked for again only while nobody is using it, so its input is never cut.
                Search::Waiting { next, backoff } if now >= next && !t.at_rest() => {
                    t.search = Search::Waiting { next: now + FREE_SLOT_POLL, backoff };
                }
                Search::Waiting { next, backoff } if now >= next => {
                    t.search = if *free.get_or_insert_with(|| bus.is_some_and(VBus::has_free_slot)) {
                        Search::Looking { marker: xinput::marker(t.serial), until: now + RESEARCH, next_look: now, research: true, backoff }
                    } else {
                        // All four taken: look again later, not on every pass.
                        Search::Waiting { next: now + FREE_SLOT_POLL, backoff }
                    };
                }
                Search::Waiting { .. } => {}
            }
        }
        for (s, player) in lit {
            self.set_slot_player(s, player as i32);
            // An XInput device in that slot, taken for an Xbox controller while the slot was
            // unknown, was this virtual controller all along.
            for p in self.phys.values_mut() {
                if p.kind == Kind::Native && device::xinput_slot(&p.path) == Some(player) {
                    p.kind = Kind::Own;
                }
            }
            self.changed = true;
        }
    }

    /// Without XInput, players are numbered in the order their virtual controllers were made,
    /// with no limit, as games list them; when one goes, the later ones move up.
    fn number_players(&mut self) {
        let serials: Vec<(SlotId, u32)> = self.targets().map(|(s, t)| (s, t.serial)).collect();
        for &(s, serial) in &serials {
            let place = serials.iter().filter(|&&(_, other)| other < serial).count();
            let player = Search::Found(u8::try_from(place).unwrap_or(u8::MAX));
            let Some(t) = self.slots.get_mut(&s).and_then(|x| x.target.as_mut()) else { continue };
            if t.search == player {
                continue;
            }
            t.search = player;
            self.set_slot_player(s, place as i32);
            self.changed = true;
        }
    }

    /// Unplugs the slot's virtual controller. The slot itself stays, with its controller, which
    /// `plug_missing` may give a new one.
    fn unplug(&mut self, s: SlotId) {
        let Some(x) = self.slots.get_mut(&s) else { return };
        x.failed_at = None;
        let Some(t) = x.target.take() else { return };
        if let Some(bus) = self.bus.as_ref() {
            let _ = bus.submit(&mut self.io, t.serial, &Report::rest(t.output));
            let _ = bus.unplug(&mut self.io, t.serial);
        }
        // The feedback thread ends once its controller is gone.
        drop(t.listener);
        if !PLAYER_SLOTS {
            self.number_players();
        }
    }

    /// The slot is gone for good: out of the roster, its virtual controller unplugged, and what
    /// its controller was forgotten.
    fn forget(&mut self, s: SlotId) {
        self.roster.remove(s);
        self.unplug(s);
        self.slots.remove(&s);
    }

    fn snapshot(&self, now: Instant) -> Snapshot {
        let mut pads = Vec::new();
        for slot in self.roster.slots() {
            let target = self.target(slot.id);
            let source = slot.source.and_then(|d| self.phys.get(&d));
            let any = source.or_else(|| slot.devices.iter().find_map(|d| self.phys.get(d)));
            let awake = slot.devices.iter().any(|d| self.phys.get(d).is_some_and(|p| p.woke));
            let role = slot_role(self.is_native(slot.id), slot.remaining(self.roster.grace(), now), target.map(Target::player), awake);
            let mut links: Vec<Link> = source.map(|p| p.link).into_iter().collect();
            for d in &slot.devices {
                if let Some(p) = self.phys.get(d)
                    && !links.contains(&p.link)
                {
                    links.push(p.link);
                }
            }
            let model = any.map(|p| &p.model).or_else(|| self.slots.get(&slot.id).map(|x| &x.model));
            let mut view = self.view(PadKey::Slot(slot.id.0), model, true);
            view.links = links;
            view.power = any.map(|p| p.power).unwrap_or(Power::Unknown);
            view.role = role;
            view.hidden = slot.devices.iter().any(|d| self.is_hidden(*d));
            view.lab_status = source.map(|p| self.lab_status(p)).unwrap_or_default();
            view.set_live(&self.slot_live(view.key, source));
            view.can_power_off = source.is_some_and(can_power_off);
            show_rings(&mut view, any);
            pads.push(view);
        }
        let mut native: Vec<(&DeviceId, &Phys)> = self.phys.iter().filter(|(_, p)| p.kind == Kind::Native).collect();
        native.sort_by_key(|(_, p)| p.pad.player().unwrap_or(u8::MAX));
        for (&id, p) in native {
            // A handheld's built-in controller keeps its own buttons' assignments, and so does
            // every controller where games read them directly anyway (outside Windows).
            let assignable = p.model.family == Family::Handheld || !cfg!(windows);
            let mut view = self.view(PadKey::Device(id), Some(&p.model), assignable);
            view.links = vec![p.link];
            view.power = p.power;
            let player = device::xinput_slot(&p.path).or_else(|| if VIRTUAL_PADS { None } else { p.pad.player() });
            view.role = Role::Native { player };
            view.lab_status = self.lab_status(p);
            view.set_live(&self.native_live(view.key, p));
            show_rings(&mut view, Some(p));
            pads.push(view);
        }
        // In player order, whoever holds the slot: games number them that way. The sort is
        // stable, so controllers without a number keep the order they came in.
        pads.sort_by_key(|p| match &p.role {
            Role::Virtual { player: Some(i) } | Role::Waiting { player: Some(i), .. } | Role::Native { player: Some(i) } => u32::from(*i),
            _ => 100,
        });
        // DirectInput's second view of a controller already listed is left out.
        let known: Vec<(&str, u16, u16)> = self.phys.values().map(|p| (p.model.name.as_str(), p.model.vendor, p.model.product)).collect();
        let mut unmapped: Vec<(&DeviceId, &Unmapped)> =
            self.unmapped.iter().filter(|(_, u)| !device::is_twin(&u.name, u.vendor, u.product, &known)).collect();
        unmapped.sort_by_key(|&(&id, _)| id);
        for (&id, u) in unmapped {
            let mut view = self.view(PadKey::Device(id), None, false);
            // What the table knows of its ids, as a gamepad of the same ids would show.
            let generic = models::is_generic_name(&u.name);
            view.name = models::lookup(u.vendor, u.product).filter(|_| generic).map_or_else(|| u.name.clone(), |row| row.3.to_string());
            view.brand = device::brand(u.vendor, device::PadType::Unknown);
            view.family = extras::family(u.vendor, u.product, device::PadType::Unknown);
            view.art = extras::art(view.family, u.vendor, u.product);
            view.vendor = u.vendor;
            view.product = u.product;
            view.form = u.form;
            view.set_live(&unmapped_live(view.key, u));
            view.guid = u.guid.clone();
            pads.push(view);
        }
        let vigem = match (&self.bus, &self.bus_error) {
            _ if !VIRTUAL_PADS => Driver::Unsupported,
            (Some(_), _) => Driver::Ready { version: self.bus_version.clone() },
            (None, Some(e)) => e.clone(),
            (None, None) => Driver::Missing,
        };
        let viiper = match &self.viiper_error {
            _ if !DRIVER_CHOICE || self.driver != VirtualDriver::Viiper => Driver::Unsupported,
            Some(e) if e.contains("not installed") => Driver::Missing,
            Some(e) => Driver::Failed(e.clone()),
            None if self.bus.is_some() && self.bus_driver == VirtualDriver::Viiper => Driver::Ready { version: self.bus_version.clone() },
            None => Driver::Missing,
        };
        Snapshot {
            pads,
            vigem,
            hidhide: self.hider.state().clone(),
            hiding: self.hiding,
            sdl_version: crate::sdl::version(),
            sdl_error: None,
            running: true,
            foreground: self.foreground.clone(),
            bus: self.bus_driver,
            viiper,
        }
    }

    /// What the Lab says of a connected controller.
    fn lab_status(&self, p: &Phys) -> crate::lab::Status {
        crate::lab::Status {
            testing: p.tools.trial.is_some(),
            trigger_error: p.tools.error.clone(),
            dsu: self.dsu_seen.clone(),
            output: p.tools.runtime.output,
            led: p.led,
        }
    }

    /// The live input of the controllers in a snapshot, read again without the rest of it.
    fn live(&self, pads: &[PadView]) -> Live {
        let pads = pads
            .iter()
            .map(|v| match v.key {
                PadKey::Slot(s) => {
                    let source = self.roster.get(SlotId(s)).and_then(|s| s.source).and_then(|d| self.phys.get(&d));
                    self.slot_live(v.key, source)
                }
                PadKey::Device(id) => match (self.phys.get(&id), self.unmapped.get(&id)) {
                    (Some(p), _) if p.kind == Kind::Native => self.native_live(v.key, p),
                    (_, Some(u)) => unmapped_live(v.key, u),
                    _ => LivePad::at_rest(v.key),
                },
            })
            .collect();
        Live { pads }
    }

    /// What a slot's controller does, from the connection it reads.
    fn slot_live(&self, key: PadKey, source: Option<&Phys>) -> LivePad {
        let Some(p) = source else { return LivePad::at_rest(key) };
        LivePad {
            key,
            input: p.state,
            gyro: p.motion.rate,
            aim: p.motion.aim_out,
            gyro_on: p.motion.gyro_on && p.motion.gyro_active,
            raw: (self.raw_watch == Some(key)).then(|| p.raw.clone()),
            output: p.tools.runtime.output,
            led: p.led,
        }
    }

    /// What a controller games read directly does; its gyro is not shown.
    fn native_live(&self, key: PadKey, p: &Phys) -> LivePad {
        LivePad {
            input: p.state,
            raw: (self.raw_watch == Some(key)).then(|| p.raw.clone()),
            output: p.tools.runtime.output,
            led: p.led,
            ..LivePad::at_rest(key)
        }
    }

    /// A view of a controller with what its model says filled in; the caller sets the rest.
    fn view(&self, key: PadKey, model: Option<&Model>, assignable: bool) -> PadView {
        let store = model.filter(|_| assignable).map(|m| m.store.clone());
        // One games read directly keeps only a name, under the key its profiles would have.
        let name_store = model.filter(|_| !assignable).map(|m| m.store.clone());
        let chosen = store.as_ref().and_then(|p| self.profiles.get(p)).and_then(|p| p.model.as_deref());
        // A controller that copies another's ids goes by the name of the model its owner chose.
        let alias = model.and_then(|m| models::alias(m.vendor, m.product, chosen));
        let named = store.as_ref().or(name_store.as_ref()).and_then(|p| self.profiles.get(p)).and_then(|p| p.name.clone());
        PadView {
            lab_status: Default::default(),
            microphone_muted: model.filter(|m| m.family.is_dualsense()).and(self.microphone_seen),
            key,
            name: named.or_else(|| alias.map(|a| a.4.to_string())).or_else(|| model.map(|m| m.name.clone())).unwrap_or_default(),
            brand: model.map(|m| m.brand).unwrap_or(Brand::Other),
            links: vec![Link::Unknown],
            power: Power::Unknown,
            role: Role::Unmapped,
            hidden: false,
            input: PadState::default(),
            gyro: None,
            aim: (0, 0),
            gyro_on: false,
            can_power_off: false,
            vendor: model.map(|m| m.vendor).unwrap_or(0),
            product: model.map(|m| m.product).unwrap_or(0),
            family: model.map(|m| m.family).unwrap_or(Family::Other),
            art: model.map(|m| m.art).unwrap_or(Art::Offset),
            form: model.map(|m| m.form).unwrap_or_default(),
            raw: None,
            rings: None,
            extras: model.filter(|_| assignable).map(|m| m.extras.clone()).unwrap_or_default(),
            features: model.map(|m| m.features).unwrap_or_default(),
            hint: model
                .and_then(|m| m.hint)
                .or_else(|| model.filter(|m| self.flydigi_app && flydigi::app_drives(m.vendor)).map(|_| Hint::FlydigiAppOpen)),
            profiles: store.as_ref().and_then(|p| self.profiles.get(p)).cloned().unwrap_or_default(),
            in_use: store.as_ref().and_then(|p| self.profiles.get(p)).map_or(0, |p| p.in_use(&self.foreground)),
            store,
            name_store,
            guid: model.map(|m| m.guid.clone()).unwrap_or_default(),
            own_mapping: model.is_some_and(|m| self.mappings.contains_key(&m.guid)),
            listed_mapping: model.is_some_and(|m| !self.mappings.contains_key(&m.guid) && listed_layout(&m.guid)),
        }
    }

    fn is_hidden(&self, id: DeviceId) -> bool {
        let Some(p) = self.phys.get(&id) else { return false };
        p.instances.iter().any(|i| self.hider.is_hidden(i))
    }

    fn shutdown(&mut self) {
        for (&id, p) in &self.phys {
            self.desktop.send(id, Default::default());
            if p.tools.last_effect.is_some() {
                let _ = p.pad.trigger_effect(Default::default());
            }
        }
        // Every writer undoes its effects at once, and they are waited for together.
        let closing: Vec<_> = self.phys.values_mut().filter_map(|p| p.side.take()?.close(true)).collect();
        let until = Instant::now() + CLOSE_WAIT;
        for t in closing {
            while !t.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(2));
            }
            if t.is_finished() {
                let _ = t.join();
            } else {
                crate::sdl::leave(t);
            }
        }
        flydigi::let_go();
        for p in self.phys.values().filter(|p| !matches!(p.kind, Kind::Slot(s) if self.is_native(s))) {
            p.pad.rumble(0, 0, 0);
        }
        for (_, _, c) in std::mem::take(&mut self.held) {
            self.keyboard.release(c);
        }
        self.close_bus();
        self.hider.stop();
    }
}

/// Whether a refused report means the bus is gone (ViGEmBus restarted, updated or removed under
/// its open handle), after the bus refused a controller's reports for `refusing`: at once for an
/// error that says so, otherwise once a controller it took reports for has been refused for
/// [`BUS_LOST_AFTER`]. One it never took any for may still be waiting for Windows to install its
/// driver, which takes longer the first time. Elsewhere a refused report changes nothing.
fn bus_gone(code: u32, accepted: bool, refusing: Duration) -> bool {
    cfg!(windows) && (gone(code) || accepted && refusing >= BUS_LOST_AFTER)
}

#[cfg(not(windows))]
fn gone(_: u32) -> bool {
    false
}

/// What a joystick without a gamepad layout sends, by its own numbering.
fn unmapped_live(key: PadKey, u: &Unmapped) -> LivePad {
    LivePad { raw: u.js.is_some().then(|| u.raw.clone()), ..LivePad::at_rest(key) }
}

/// Whether the gyro moved enough from the reading the window last had to tell it again: by more
/// than [`GYRO_DEADBAND`] on some axis, or turned on or off.
fn gyro_moved(shown: Option<[f32; 3]>, now: Option<[f32; 3]>) -> bool {
    match (shown, now) {
        (Some(a), Some(b)) => a.iter().zip(b).any(|(a, b)| (a - b).abs() > GYRO_DEADBAND),
        (a, b) => a.is_some() != b.is_some(),
    }
}

/// Whether the controllers kept under `store`, made for `form`, are kept native while
/// `foreground` is in front and the programs `running` are open: by choice, for a profile with
/// native mode in use or with its program open, or for not being gamepads until made Xbox
/// controllers.
fn native(profiles: &HashMap<String, Profiles>, store: &str, form: Form, foreground: &str, running: &[String]) -> bool {
    profiles.get(store).map_or(form.left_as_is(), |p| p.keeps_native(form, foreground, running))
}

/// Whether some controller's profile in use while `foreground` is in front sends its motion to
/// DSU clients, connected or not.
fn dsu_enabled(profiles: &HashMap<String, Profiles>, foreground: &str) -> bool {
    profiles.values().any(|p| p.for_program(foreground).lab.dsu)
}

/// Has a device forwarded in this pass, once however many things tell of it.
fn mark_updated(updated: &mut Vec<DeviceId>, id: DeviceId) {
    if !updated.contains(&id) {
        updated.push(id);
    }
}

/// What games see of a slot: the controller itself while it is kept native, otherwise its
/// virtual controller (`target`, with its player), kept for `remaining` while the controller is
/// away. A slot not `awake` waits for its first press rather than failing.
fn slot_role(native: bool, remaining: Option<Duration>, target: Option<Option<u8>>, awake: bool) -> Role {
    match (remaining, target) {
        _ if native => Role::KeptNative,
        (Some(remaining), player) => Role::Waiting { player: player.flatten(), remaining },
        (None, Some(player)) => Role::Virtual { player },
        (None, None) if !awake => Role::Idle,
        (None, None) => Role::Unavailable,
    }
}

/// Whether a controller counts as there from the start. A PlayStation 2 adapter's port reports a
/// pad at rest whether one is plugged in or not, and the SCUF Omega's receiver in PS5 mode is said
/// to stay listed with the controller off.
fn starts_awake(family: Family, vendor: u16, product: u16) -> bool {
    family != Family::Ps2Adapter && (vendor, product) != (0x1b1c, 0x3a29)
}

/// Whether `path` is where a newer Flydigi is listed as a plain Xbox controller: XInput on Windows,
/// the kernel's event node on Linux. Its own reports come through HID.
fn is_flydigi_listing(vendor: u16, path: &str) -> bool {
    vendor == flydigi::V2_VENDOR && (device::is_xinput_path(path) || device::is_event_path(path))
}

/// Whether a joystick with this GUID gets its layout from SDL's list of controllers, rather than
/// from one of SDL's drivers (HIDAPI, XInput, Raw Input and the like mark the GUID's 15th byte).
fn listed_layout(guid: &str) -> bool {
    guid.len() == 32 && guid.get(28..30) == Some("00")
}

fn dsu_source_key(store: &str, path: &str) -> String {
    if store.starts_with("model:") { format!("{store}@{path}") } else { store.to_string() }
}

/// `78ff00` for a light's colour.
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod replay;

#[cfg(test)]
mod tests {
    #[test]
    fn dsu_distinguishes_identical_serialless_pads_but_keeps_serialled_links_together() {
        assert_ne!(super::dsu_source_key("model:1234:5678", "usb-a"), super::dsu_source_key("model:1234:5678", "usb-b"));
        assert_eq!(super::dsu_source_key("serial:abc", "usb"), super::dsu_source_key("serial:abc", "bluetooth"));
    }
    #[test]
    fn trigger_trials_restore_the_profile_and_stop_on_disconnect() {
        use crate::lab::{Config, EffectMode, TriggerEffect};
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut tools = super::Tools::new(now);
        let saved = [TriggerEffect { mode: EffectMode::Resistance, ..Default::default() }; 2];
        let trial = [TriggerEffect { mode: EffectMode::Vibration, ..Default::default() }; 2];
        let cfg = Config { adaptive_enabled: true, adaptive: saved, ..Default::default() };
        tools.trial = Some((now + Duration::from_secs(5), trial));
        assert_eq!(tools.wanted(cfg, true, now).0, trial);
        assert_eq!(tools.wanted(cfg, true, now + Duration::from_secs(6)), (saved, true));
        assert_eq!(tools.wanted(cfg, false, now).0, [TriggerEffect::default(); 2]);
        assert_eq!(tools.wanted(Config::default(), true, now).0, [TriggerEffect::default(); 2]);
    }
    use super::*;
    use crate::profile::Edit;

    #[test]
    fn only_a_store_kept_native_is_native() {
        let mut profiles = HashMap::new();
        assert!(!native(&profiles, "model:054c:0ce6", Form::Gamepad, "", &[]), "nothing saved is an Xbox controller");
        let mut p = Profiles::default();
        p.apply(Edit::Native(true));
        profiles.insert("model:054c:0ce6".to_string(), p);
        assert!(native(&profiles, "model:054c:0ce6", Form::Gamepad, "", &[]));
        assert!(!native(&profiles, "serial:aa:bb", Form::Gamepad, "", &[]));
    }

    #[test]
    fn what_a_controllers_profiles_say_follows_them_and_the_program_in_front() {
        use crate::binding::XboxButton;
        let paddle = crate::extras::LEFT_PADDLE1;
        let mut game = Profile { programs: vec!["game.exe".into()], ..Profile::default() };
        game.bindings.insert(paddle, Action::Repeat(Buttons::of(&[XboxButton::A])));
        game.lab.dsu = true;
        let mut saved = Profiles { list: vec![Profile::default(), game], mic_control: true, ..Profiles::default() };
        assert!(Resolved::of(None, "game.exe").profile.is_none(), "nothing saved");
        let mut profiles = HashMap::from([("pad".to_string(), saved.clone())]);
        let desktop = Resolved::of(profiles.get("pad"), "explorer.exe");
        assert_eq!(desktop.profile.as_deref(), Some(&saved.list[0]));
        assert_eq!((desktop.repeats, desktop.mic), (0, true));
        assert!(!dsu_enabled(&profiles, "explorer.exe"));
        let playing = Resolved::of(profiles.get("pad"), "game.exe");
        assert_eq!(playing.profile.as_deref(), Some(&saved.list[1]), "the game's own profile takes over");
        assert_eq!(playing.repeats, 1 << paddle);
        assert!(dsu_enabled(&profiles, "game.exe"));
        // Chosen by hand, and its mic button given something else to do.
        saved.active = 1;
        saved.list[1].bindings.insert(mapping::button::MISC1 as u8, Action::Off);
        profiles.insert("pad".to_string(), saved.clone());
        let chosen = Resolved::of(profiles.get("pad"), "explorer.exe");
        assert_eq!(chosen.profile.as_deref(), Some(&saved.list[1]));
        assert!(!chosen.mic);
        assert!(dsu_enabled(&profiles, "explorer.exe"));
    }

    #[test]
    fn a_flight_stick_is_native_until_made_an_xbox_controller() {
        let mut profiles = HashMap::new();
        assert!(native(&profiles, "model:046d:c215", Form::FlightStick, "", &[]), "nothing saved leaves it to the games made for it");
        let mut p = Profiles::default();
        p.apply(Edit::Xbox(true));
        profiles.insert("model:046d:c215".to_string(), p);
        assert!(!native(&profiles, "model:046d:c215", Form::FlightStick, "", &[]));
    }

    #[test]
    fn a_native_slot_shows_as_native_whatever_else() {
        let wait = Some(Duration::from_secs(3));
        assert_eq!(slot_role(true, None, None, true), Role::KeptNative);
        assert_eq!(slot_role(true, wait, Some(Some(1)), true), Role::KeptNative);
        assert_eq!(slot_role(false, None, Some(Some(1)), true), Role::Virtual { player: Some(1) });
        assert_eq!(slot_role(false, wait, Some(Some(1)), true), Role::Waiting { player: Some(1), remaining: Duration::from_secs(3) });
        assert_eq!(slot_role(false, wait, None, true), Role::Waiting { player: None, remaining: Duration::from_secs(3) });
        assert_eq!(slot_role(false, None, None, true), Role::Unavailable);
    }

    #[test]
    fn an_empty_adapter_port_waits_for_a_press_and_takes_no_player() {
        // A ShanWan Twin USB Joystick owner's report: the empty port got player 1, and Roblox,
        // which moves with player 1 only, ignored the pad in use.
        assert!(!starts_awake(Family::Ps2Adapter, 0x0810, 0x0001));
        assert!(starts_awake(Family::DualShock4, 0x054c, 0x0ba0) && starts_awake(Family::Other, 0, 0));
        // The SCUF Omega's receiver waits too; on its cable it is there.
        assert!(!starts_awake(Family::DualSense, 0x1b1c, 0x3a29) && starts_awake(Family::DualSense, 0x1b1c, 0x3a27));
        assert_eq!(slot_role(false, None, None, false), Role::Idle);
        // Once it has a virtual controller it keeps it, awake or not; native stays native.
        assert_eq!(slot_role(false, None, Some(Some(0)), false), Role::Virtual { player: Some(0) });
        assert_eq!(slot_role(true, None, None, false), Role::KeptNative);
        // An empty port at rest never wakes; a press or a stick moved does.
        let rest = PadState::default();
        assert!(!mapping::significant(&rest, &rest));
        assert!(mapping::significant(&rest, &PadState { buttons: 1, ..rest }));
        let mut stick = rest;
        stick.axes[0] = 20000;
        assert!(mapping::significant(&rest, &stick));
    }

    #[test]
    fn layouts_from_sdls_list_can_be_mapped_anew_driver_ones_cannot() {
        // The Twin USB Joystick's: no driver, a line in the list.
        assert!(listed_layout("030003c5632500005505000000000000"));
        // HIDAPI ('h'), XInput ('x') and Raw Input ('r') read the pad themselves.
        assert!(!listed_layout("0300d8b74c050000cc09000000016800"));
        assert!(!listed_layout("030029c4b40400001124000000007800"));
        assert!(!listed_layout("03000000c82d00000b31000000007200"));
        assert!(!listed_layout(""));
    }

    #[test]
    fn gyro_noise_does_not_reach_the_window() {
        let still = Some([0.01, -0.02, 0.]);
        assert!(!gyro_moved(still, Some([0.03, -0.05, 0.02])));
        assert!(gyro_moved(still, Some([0.01, 0.2, 0.])));
        assert!(gyro_moved(None, still), "turned on");
        assert!(gyro_moved(still, None), "turned off");
        assert!(!gyro_moved(None, None));
    }

    #[test]
    fn a_bus_is_gone_once_it_refuses_a_controller_it_took_reports_for() {
        let s = Duration::from_secs(1);
        assert!(!bus_gone(31, false, s * 10), "a new controller may still be waiting for its driver");
        assert!(!bus_gone(31, true, s / 2));
        assert_eq!(bus_gone(31, true, s), cfg!(windows));
        assert_eq!(bus_gone(6, false, Duration::ZERO), cfg!(windows), "ERROR_INVALID_HANDLE");
        assert_eq!(bus_gone(1167, false, Duration::ZERO), cfg!(windows), "ERROR_DEVICE_NOT_CONNECTED");
    }

    #[cfg(windows)]
    #[test]
    fn a_later_look_for_a_slot_never_cuts_input() {
        let now = Instant::now();
        let marker = xinput::marker(5);
        let look = |research| Search::Looking { marker, until: now + RESEARCH, next_look: now, research, backoff: Duration::from_secs(1) };
        let mut t = Target {
            serial: 5,
            output: Output::Xbox360,
            search: look(false),
            want: Report::Xusb(XusbReport { buttons: 0x1000, ..XusbReport::default() }),
            last: None,
            accepted: true,
            refused: None,
            rumble: (0, 0),
            rumble_sent: now,
            rumble_to: None,
            listener: None,
        };
        assert_eq!(t.showing(), Report::Xusb(marker), "the first look waits for the slot");
        assert_eq!(t.player(), None);
        t.search = look(true);
        assert_eq!(t.showing(), t.want, "a later one gives way to a button held");
        t.want = Report::Xusb(XusbReport { thumb_lx: 900, ..XusbReport::default() });
        assert_eq!(t.showing(), Report::Xusb(marker), "and takes the place of a controller at rest");
    }
}
