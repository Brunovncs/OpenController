//! Replays what controllers did through the engine, with SDL and the virtual controller bus stood
//! in for: a timeline of controllers coming, pressing and going (JSON, as `PadState` reads), run
//! pass by pass on a clock of its own, and what games would have been shown checked after. The
//! lifecycle bugs of earlier releases are kept here as timelines.
//!
//! Nothing here touches a real device, driver or HidHide: the input is scripted, the bus records,
//! and hiding is inert.

#![cfg_attr(target_os = "macos", allow(dead_code))]

use super::*;
use crate::device::{PadType, SdlConnection};
use crate::input::{InputSource, Pad, Stick};
use crate::report::Facts;
use crate::vbus::fake::{self, Recorder};
use serde::Deserialize;
use std::cell::RefCell;

/// A controller as the stand-in for SDL shows it.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct Spec {
    name: String,
    vendor: u16,
    product: u16,
    serial: Option<String>,
    /// Its device path; `fake/<id>` when left out.
    path: String,
    guid: String,
    /// What SDL says of its connection: `wired` when left out, `wireless` or `unknown`.
    connection: String,
    /// SDL takes it for an Xbox controller.
    xbox: bool,
    /// It has a light bar.
    light_bar: bool,
    /// It has not told its battery: over Bluetooth, a DualShock 4 still in its simple reports.
    no_battery: bool,
    /// What it holds as it comes.
    state: PadState,
}

impl Default for Spec {
    fn default() -> Spec {
        Spec {
            name: "Controller".into(),
            vendor: 0x1234,
            product: 0x5678,
            serial: None,
            path: String::new(),
            guid: String::new(),
            connection: String::new(),
            xbox: false,
            light_bar: false,
            no_battery: false,
            state: PadState::default(),
        }
    }
}

/// One thing that happens on a timeline.
#[derive(Clone, Debug, Deserialize)]
enum Step {
    /// A controller comes, as SDL tells of a new gamepad.
    Connect { id: u32, pad: Spec },
    /// It leaves: unplugged, turned off, out of range.
    Disconnect(u32),
    /// It sends a report: what it holds now.
    Input { id: u32, state: PadState },
    /// The same with only buttons held, as SDL numbers them, sticks at rest.
    Hold { id: u32, buttons: u64 },
    /// Time goes by, in milliseconds, the engine running as it does.
    Wait(u64),
    /// The controller is kept native from now on, or made an Xbox controller again, as its page
    /// sets it.
    Native { id: u32, on: bool },
    /// The bus keeps the virtual controllers asked for from finishing, or lets them.
    HoldPlugs(bool),
    /// Another program comes to the front, as the resident process tells.
    Foreground(String),
    /// The programs of profiles with native mode open now, as the resident process tells.
    Running(Vec<String>),
}

/// What the stand-in for SDL holds: the controllers connected and the news not read yet.
#[derive(Default)]
struct World {
    events: VecDeque<Event>,
    pads: HashMap<u32, (Spec, Option<i32>)>,
    /// The rumble sent to controllers, large and small motor, in order.
    rumbles: Vec<(u32, u8, u8)>,
    /// The lights sent to DualShock 4s with the rumble, by controller, in order.
    ds4_lights: Vec<(u32, [u8; 3])>,
}

struct FakeInput(Rc<RefCell<World>>);

struct FakePad {
    world: Rc<RefCell<World>>,
    id: u32,
    spec: Spec,
}

impl FakePad {
    fn state(&self) -> PadState {
        self.world.borrow().pads.get(&self.id).map_or(PadState::default(), |(s, _)| s.state)
    }
}

impl InputSource for FakeInput {
    fn poll(&self) -> Option<Event> {
        self.0.borrow_mut().events.pop_front()
    }
    fn open(&self, id: u32) -> Option<Box<dyn Pad>> {
        let spec = self.0.borrow().pads.get(&id)?.0.clone();
        Some(Box::new(FakePad { world: self.0.clone(), id, spec }))
    }
    fn is_gamepad(&self, id: u32) -> bool {
        self.0.borrow().pads.contains_key(&id)
    }
    fn joystick_info(&self, id: u32) -> (String, u16, u16) {
        self.0.borrow().pads.get(&id).map_or_else(Default::default, |(s, _)| (s.name.clone(), s.vendor, s.product))
    }
    fn joystick_form(&self, _: u32) -> Form {
        Form::Gamepad
    }
    fn joystick_path(&self, id: u32) -> String {
        self.0.borrow().pads.get(&id).map_or_else(String::new, |(s, _)| s.path.clone())
    }
    fn joystick_guid(&self, id: u32) -> String {
        self.0.borrow().pads.get(&id).map_or_else(String::new, |(s, _)| s.guid.clone())
    }
    fn open_joystick(&self, _: u32) -> Option<Box<dyn Stick>> {
        None
    }
    fn joystick_facts(&self, _: u32) -> Facts {
        Facts::default()
    }
    fn add_mapping(&self, _: &str) -> bool {
        false
    }
    fn split_joycons(&self, _: bool) {}
    fn joycons(&self) -> Vec<(bool, String)> {
        Vec::new()
    }
}

impl Pad for FakePad {
    fn read(&self, out: &mut PadState) {
        *out = self.state();
    }
    fn read_raw(&self, _: &mut RawInput) -> bool {
        false
    }
    fn name(&self) -> String {
        self.spec.name.clone()
    }
    fn vendor(&self) -> u16 {
        self.spec.vendor
    }
    fn product(&self) -> u16 {
        self.spec.product
    }
    fn serial(&self) -> Option<String> {
        self.spec.serial.clone()
    }
    fn path(&self) -> String {
        self.spec.path.clone()
    }
    fn pad_type(&self) -> PadType {
        if self.spec.xbox { PadType::Xbox360 } else { PadType::Standard }
    }
    fn form(&self) -> Form {
        Form::Gamepad
    }
    fn connection(&self) -> SdlConnection {
        match self.spec.connection.as_str() {
            "wireless" => SdlConnection::Wireless,
            "unknown" => SdlConnection::Unknown,
            _ => SdlConnection::Wired,
        }
    }
    fn power(&self) -> Power {
        let world = self.world.borrow();
        if world.pads.get(&self.id).is_some_and(|(s, _)| s.no_battery) { Power::Unknown } else { Power::Wired }
    }
    fn flydigi_type(&self) -> Option<u8> {
        None
    }
    fn has_button(&self, b: u32) -> bool {
        b < mapping::button::COUNT
    }
    fn features(&self) -> Features {
        Features { rumble: true, light_bar: self.spec.light_bar, ..Features::default() }
    }
    fn facts(&self) -> Facts {
        Facts::default()
    }
    fn set_sensors(&self, _: bool, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn accel(&self) -> Option<[f32; 3]> {
        None
    }
    fn gyro(&self) -> Option<[f32; 3]> {
        None
    }
    fn gyro_enabled(&self) -> bool {
        false
    }
    fn rumble(&self, low: u16, high: u16, _: u32) {
        self.world.borrow_mut().rumbles.push((self.id, (low >> 8) as u8, (high >> 8) as u8));
    }
    fn rumble_triggers(&self, _: u16, _: u16, _: u32) {}
    fn set_player(&self, index: i32) {
        if let Some((_, player)) = self.world.borrow_mut().pads.get_mut(&self.id) {
            *player = Some(index);
        }
    }
    fn player(&self) -> Option<u8> {
        self.world.borrow().pads.get(&self.id).and_then(|(_, p)| u8::try_from((*p)?).ok())
    }
    fn extend_mapping(&self, _: &str) {}
    fn set_led(&self, _: [u8; 3]) {}
    fn set_ds4_light(&self, color: [u8; 3], _: u16, _: u16) {
        self.world.borrow_mut().ds4_lights.push((self.id, color));
    }
    fn trigger_effect(&self, _: [crate::lab::TriggerEffect; 2]) -> Result<(), String> {
        Ok(())
    }
}

/// The engine, its stand-ins and its clock.
struct Replay {
    core: Core,
    world: Rc<RefCell<World>>,
    bus: Arc<Recorder>,
    now: Instant,
    /// The Bluetooth addresses asked to disconnect, in order.
    disconnected: Arc<Mutex<Vec<u64>>>,
}

/// How long a pass of the replay takes on its clock while time goes by.
const TICK: Duration = Duration::from_millis(4);
/// How long the plug thread may take, in real time, before a replay gives up on it.
const PLUG_WAIT: Duration = Duration::from_secs(5);

impl Replay {
    fn new() -> Replay {
        let world = Rc::new(RefCell::new(World::default()));
        let bus = Arc::new(Recorder::default());
        let theirs = bus.clone();
        let connect = move |_| Ok(VBus::Fake(theirs.clone()));
        let config = Config {
            data_dir: PathBuf::new(),
            hide: true,
            profiles: HashMap::new(),
            driver: VirtualDriver::ViGEmBus,
            split_joycons: false,
            mappings: BTreeMap::new(),
            turn_off_idle: None,
        };
        let (_, rx) = unbounded();
        let handheld = Handheld { machine: None, rx, reader: None };
        let mut core = Core::new(config, Box::new(FakeInput(world.clone())), Hider::inert(), Box::new(connect), handheld);
        core.connect_bus();
        let disconnected = Arc::new(Mutex::new(Vec::new()));
        let theirs = disconnected.clone();
        core.disconnect = Box::new(move |a| theirs.lock().unwrap().push(a));
        Replay { core, world, bus, now: Instant::now(), disconnected }
    }

    /// Plays a timeline written as JSON, a list of [`Step`]s.
    fn play(&mut self, timeline: &str) {
        let steps: Vec<Step> = serde_json::from_str(timeline).expect("a timeline");
        for s in steps {
            self.step(s);
        }
    }

    fn step(&mut self, s: Step) {
        match s {
            Step::Connect { id, mut pad } => {
                if pad.path.is_empty() {
                    pad.path = format!("fake/{id}");
                }
                let mut w = self.world.borrow_mut();
                w.pads.insert(id, (pad, None));
                w.events.push_back(Event::GamepadAdded(id));
                drop(w);
                self.pass();
            }
            Step::Disconnect(id) => {
                let mut w = self.world.borrow_mut();
                w.pads.remove(&id);
                w.events.push_back(Event::GamepadRemoved(id));
                w.events.push_back(Event::JoystickRemoved(id));
                drop(w);
                self.pass();
            }
            Step::Input { id, state } => self.input(id, state),
            Step::Hold { id, buttons } => self.input(id, PadState { buttons, ..PadState::default() }),
            Step::Wait(ms) => self.wait(Duration::from_millis(ms)),
            Step::Native { id, on } => {
                let store = self.core.phys[&id].model.store.clone();
                let mut profiles = self.core.profiles.get(&store).cloned().unwrap_or_default();
                profiles.apply(crate::profile::Edit::Native(on));
                self.core.command(Command::SetProfiles(store, profiles), self.now);
                self.pass();
            }
            Step::HoldPlugs(on) => self.bus.hold(on),
            Step::Foreground(program) => {
                self.core.command(Command::Foreground(program), self.now);
                self.pass();
            }
            Step::Running(programs) => {
                self.core.command(Command::Running(programs), self.now);
                self.pass();
            }
        }
    }

    fn input(&mut self, id: u32, state: PadState) {
        let mut w = self.world.borrow_mut();
        if let Some((s, _)) = w.pads.get_mut(&id) {
            s.state = state;
            w.events.push_back(Event::GamepadUpdated(id));
        }
        drop(w);
        self.pass();
    }

    /// One pass of the input thread, a tick later.
    fn pass(&mut self) {
        self.now += TICK;
        self.core.pass(self.now, false);
    }

    fn plugging(&self) -> bool {
        self.core.plugger.as_ref().is_some_and(Plugger::busy) && !self.bus.held()
    }

    /// Time goes by: passes a tick apart, each waiting in real time for a plug under way, as the
    /// input thread would meet its result a pass or two later.
    fn wait(&mut self, d: Duration) {
        let until = self.now + d;
        let give_up = Instant::now() + PLUG_WAIT;
        while self.now < until || self.plugging() {
            if self.plugging() {
                assert!(Instant::now() < give_up, "the plug thread never answered");
                std::thread::sleep(Duration::from_millis(1));
            }
            self.pass();
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.core.snapshot(self.now)
    }

    /// Picks in the settings how long a controller may go unused before it is turned off.
    fn turn_off_after(&mut self, after: Option<Duration>) {
        self.core.command(Command::TurnOffIdle(after), self.now);
    }

    fn disconnected(&self) -> Vec<u64> {
        self.disconnected.lock().unwrap().clone()
    }

    fn slot_of(&self, id: u32) -> Option<SlotId> {
        self.core.roster.slot_of(id)
    }

    /// The serial of a slot's virtual controller.
    fn serial(&self, s: SlotId) -> Option<u32> {
        self.core.target(s).map(|t| t.serial)
    }

    fn role(&self, s: SlotId) -> Option<Role> {
        self.snapshot().pads.into_iter().find(|p| p.key == PadKey::Slot(s.0)).map(|p| p.role)
    }

    /// What a virtual controller shows games now.
    fn shows(&self, serial: u32) -> Option<Report> {
        self.bus.shows(serial)
    }

    fn plugged(&self) -> Vec<u32> {
        self.bus.plugged()
    }

    fn count(&self, f: impl Fn(&fake::Event) -> bool) -> usize {
        self.bus.events().iter().filter(|e| f(e)).count()
    }
}

/// An Xbox report holding these SDL buttons, as a virtual controller shows them.
fn holding(buttons: u64) -> Report {
    Report::Xusb(mapping::to_xusb(&PadState { buttons, ..PadState::default() }))
}

const A: u64 = 1 << mapping::button::SOUTH;

#[test]
fn a_controller_that_joins_is_shown_to_games() {
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}},
            {"Wait": 50},
            {"Hold": {"id": 1, "buttons": 1}}
        ]"#,
    );
    let pads = r.snapshot().pads;
    assert_eq!(pads.len(), 1);
    if !VIRTUAL_PADS {
        // Left to games as it is: nothing is plugged in.
        assert!(matches!(pads[0].role, Role::Native { .. }), "{:?}", pads[0].role);
        assert!(r.plugged().is_empty());
        return;
    }
    let s = r.slot_of(1).expect("a slot");
    assert_eq!(r.role(s), Some(Role::Virtual { player: Some(0) }), "player 1");
    let serial = r.serial(s).expect("a virtual controller");
    assert_eq!(r.plugged(), [serial]);
    assert_eq!(r.shows(serial), Some(holding(A)));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_controller_back_within_the_grace_period_keeps_its_slot() {
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}},
            {"Wait": 50},
            {"Disconnect": 1},
            {"Wait": 5000}
        ]"#,
    );
    let s = SlotId(1);
    let serial = r.serial(s).expect("kept while it is away");
    assert!(matches!(r.role(s), Some(Role::Waiting { player: Some(0), .. })), "{:?}", r.role(s));
    // SDL numbers it anew when it comes back.
    r.play(
        r#"[
            {"Connect": {"id": 7, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}},
            {"Wait": 50},
            {"Hold": {"id": 7, "buttons": 1}}
        ]"#,
    );
    assert_eq!(r.slot_of(7), Some(s), "the same slot");
    assert_eq!(r.serial(s), Some(serial), "the same virtual controller: games saw no controller leave");
    assert_eq!(r.role(s), Some(Role::Virtual { player: Some(0) }));
    assert_eq!(r.count(|e| matches!(e, fake::Event::Plugged(..))), 1);
    assert_eq!(r.count(|e| matches!(e, fake::Event::Unplugged(_))), 0);
    assert_eq!(r.shows(serial), Some(holding(A)));
    // Past the grace period it is let go of.
    r.play(r#"[{"Disconnect": 7}, {"Wait": 15100}]"#);
    assert_eq!(r.serial(s), None);
    assert!(r.plugged().is_empty(), "unplugged");
    assert!(r.snapshot().pads.is_empty());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_flydigi_xinput_listing_shares_the_pads_slot_and_never_takes_it_over() {
    // A Vader 5 Pro or Apex 5 that SDL reads with its own driver is listed through XInput too.
    // That listing comes with a button XInput left held from before, and goes silent.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"name": "Flydigi Vader 5 Pro", "vendor": 14295, "product": 9473, "path": "fake/vader"}}},
            {"Wait": 50},
            {"Connect": {"id": 2, "pad": {"name": "Controller", "vendor": 14295, "product": 9473, "path": "XInput#1", "xbox": true,
                "state": {"buttons": 1, "axes": [0, 0, 0, 0, 0, 0]}}}},
            {"Wait": 50},
            {"Hold": {"id": 2, "buttons": 1}},
            {"Wait": 50}
        ]"#,
    );
    let s = r.slot_of(1).expect("a slot");
    assert_eq!(r.slot_of(2), Some(s), "one slot for the one pad");
    assert_eq!(r.core.roster.source(s), Some(1), "the pad itself drives it");
    let serial = r.serial(s).expect("a virtual controller");
    assert_eq!(r.plugged(), [serial], "no second player");
    assert_eq!(r.shows(serial), Some(holding(0)), "the held button never reaches games");
    assert_eq!(r.snapshot().pads.len(), 1);
    // The pad itself goes on driving it.
    r.play(r#"[{"Hold": {"id": 1, "buttons": 2}}]"#);
    assert_eq!(r.shows(serial), Some(holding(2)));
    // Unplugged, the pad leaves; the listing it leaves behind keeps the slot alone.
    r.play(r#"[{"Disconnect": 1}, {"Wait": 20}]"#);
    assert_eq!(r.core.roster.source(s), Some(2));
    assert_eq!(r.plugged(), [serial]);
}

/// A Vader 5 Pro as Linux lists it, from an owner's report: `xpad`'s event node and its own reports.
#[cfg(not(target_os = "macos"))]
const VADER_NODE: &str = r#"{"Connect": {"id": 1, "pad": {"name": "Generic X-Box pad", "vendor": 14295, "product": 9473,
    "path": "/dev/input/event26", "guid": "03008665d73700000124000001000000"}}}"#;
#[cfg(not(target_os = "macos"))]
const VADER_PAD: &str = r#"{"Connect": {"id": 2, "pad": {"name": "Flydigi Vader 5 Pro", "vendor": 14295, "product": 9473,
    "path": "/dev/hidraw24", "guid": "0300ec2ed73700000124000001006815"}}}"#;

#[cfg(not(target_os = "macos"))]
#[test]
fn presses_from_the_flydigis_event_node_never_reach_games_beside_its_own_reports() {
    for order in [[VADER_NODE, VADER_PAD], [VADER_PAD, VADER_NODE]] {
        let mut r = Replay::new();
        r.play(&format!(r#"[{}, {{"Wait": 50}}, {}, {{"Wait": 50}}]"#, order[0], order[1]));
        let s = r.slot_of(2).expect("a slot");
        assert_eq!(r.slot_of(1), Some(s), "one slot for the one pad");
        assert_eq!(r.core.roster.source(s), Some(2), "its own reports drive it");
        let serial = r.serial(s).expect("a virtual controller");
        assert_eq!(r.plugged(), [serial], "no second player");
        // ABXY and the bumpers at once, as the owner's desktop showed.
        r.play(r#"[{"Hold": {"id": 1, "buttons": 1551}}, {"Wait": 20}]"#);
        assert_eq!(r.shows(serial), Some(holding(0)));
        assert_eq!(r.core.roster.source(s), Some(2));
        r.play(r#"[{"Hold": {"id": 2, "buttons": 2}}]"#);
        assert_eq!(r.shows(serial), Some(holding(2)));
        assert_eq!(r.snapshot().pads.len(), 1);
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_flydigi_keeps_its_player_as_its_own_reports_come_and_go() {
    // Flydigi's app lets OpenController in, takes the pad back, and lets it in again.
    let mut r = Replay::new();
    r.play(&format!(r#"[{VADER_NODE}, {{"Wait": 50}}, {{"Hold": {{"id": 1, "buttons": 1}}}}]"#));
    let serial = r.serial(r.slot_of(1).unwrap()).expect("a virtual controller");
    assert_eq!(r.shows(serial), Some(holding(1)), "the node plays while it is all there is");
    for _ in 0..2 {
        r.play(&format!(r#"[{{"Hold": {{"id": 1, "buttons": 0}}}}, {VADER_PAD}, {{"Wait": 50}}, {{"Hold": {{"id": 2, "buttons": 2}}}}]"#));
        assert_eq!((r.plugged(), r.shows(serial)), (vec![serial], Some(holding(2))), "the same virtual controller");
        r.play(r#"[{"Disconnect": 2}, {"Wait": 20}, {"Hold": {"id": 1, "buttons": 1}}]"#);
        assert_eq!((r.plugged(), r.shows(serial)), (vec![serial], Some(holding(1))), "and back on the node");
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_layout_set_aside_comes_back_when_mapping_is_given_up() {
    const GUID: &str = "03008665d73700000124000001000000";
    let aside = |r: &mut Replay| {
        r.core.command(Command::SetAside(GUID.into()), r.now);
        r.pass();
        assert!(r.snapshot().pads.iter().any(|p| p.role == Role::Unmapped));
    };
    let mut r = Replay::new();
    r.play(&format!(r#"[{VADER_NODE}, {{"Wait": 50}}]"#));
    // Cancelled on its page.
    aside(&mut r);
    r.core.command(Command::PutBack(GUID.into()), r.now);
    r.wait(Duration::from_millis(50));
    assert!(r.slot_of(1).is_some(), "a controller again");
    // Unplugged halfway: before, it stayed without a layout until OpenController was restarted.
    aside(&mut r);
    r.play(&format!(r#"[{{"Disconnect": 1}}, {{"Wait": 50}}, {VADER_NODE}, {{"Wait": 50}}]"#));
    assert!(r.slot_of(1).is_some(), "a controller again");
    // Put back with nothing set aside.
    r.core.command(Command::PutBack(GUID.into()), r.now);
    r.pass();
    assert_eq!(r.snapshot().pads.len(), 1);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_controller_made_native_while_its_virtual_one_is_plugged_in_gets_none() {
    let mut r = Replay::new();
    r.play(
        r#"[
            {"HoldPlugs": true},
            {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}},
            {"Wait": 20}
        ]"#,
    );
    let s = r.slot_of(1).expect("a slot");
    assert!(r.core.plugger.as_ref().is_some_and(|p| p.is_pending(s)), "being plugged in");
    r.play(r#"[{"Native": {"id": 1, "on": true}}, {"HoldPlugs": false}, {"Wait": 50}]"#);
    assert_eq!(r.role(s), Some(Role::KeptNative));
    assert_eq!(r.serial(s), None);
    assert!(r.plugged().is_empty(), "the late virtual controller is unplugged at once");
    assert_eq!(r.count(|e| matches!(e, fake::Event::Plugged(..))), 1);
    assert_eq!(r.count(|e| matches!(e, fake::Event::Report(..))), 0, "games were shown nothing");
    // Made an Xbox controller again, it gets one.
    r.play(r#"[{"Native": {"id": 1, "on": false}}, {"Wait": 50}, {"Hold": {"id": 1, "buttons": 1}}]"#);
    let serial = r.serial(s).expect("a virtual controller");
    assert_eq!(r.plugged(), [serial]);
    assert_eq!(r.shows(serial), Some(holding(A)));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_profile_kept_native_lets_go_of_the_controller_while_its_game_is_open() {
    use crate::profile::Edit;
    let mut r = Replay::new();
    r.play(r#"[{"Foreground": "explorer.exe"}, {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}}, {"Wait": 50}]"#);
    let s = r.slot_of(1).expect("a slot");
    let first = r.serial(s).expect("a virtual controller");
    let store = r.core.phys[&1].model.store.clone();
    let mut profiles = Profiles::default();
    profiles.apply(Edit::Add("Native".into()));
    profiles.apply(Edit::NativeProfile(true));
    profiles.apply(Edit::AddProgram(1, "game.exe".into()));
    profiles.apply(Edit::Select(0));
    r.core.command(Command::SetProfiles(store, profiles), r.now);
    r.play(r#"[{"Wait": 20}]"#);
    assert_eq!(r.serial(s), Some(first), "the profile in use is still an Xbox one");
    r.play(r#"[{"Foreground": "game.exe"}, {"Wait": 50}, {"Hold": {"id": 1, "buttons": 1}}]"#);
    assert_eq!(r.role(s), Some(Role::KeptNative));
    assert!(r.plugged().is_empty(), "games see the controller itself");
    r.play(r#"[{"Foreground": "explorer.exe"}, {"Wait": 50}, {"Hold": {"id": 1, "buttons": 1}}]"#);
    let serial = r.serial(s).expect("an Xbox controller again");
    assert_eq!(r.plugged(), [serial]);
    assert_eq!(r.shows(serial), Some(holding(A)));
    // Started behind the program in front, as from a launcher: native already, so a game that
    // looks for controllers only as it starts finds this one.
    r.play(r#"[{"Running": ["game.exe"]}, {"Wait": 50}]"#);
    assert_eq!(r.role(s), Some(Role::KeptNative));
    assert!(r.plugged().is_empty());
    r.play(r#"[{"Foreground": "game.exe"}, {"Wait": 20}, {"Foreground": "explorer.exe"}, {"Wait": 20}]"#);
    assert_eq!(r.role(s), Some(Role::KeptNative), "still native behind another program while the game is open");
    r.play(r#"[{"Running": []}, {"Wait": 50}]"#);
    assert!(r.serial(s).is_some(), "the game closed: an Xbox controller again");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_report_tells_whether_a_game_asked_for_rumble() {
    let mut r = Replay::new();
    r.play(r#"[{"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}}, {"Wait": 50}]"#);
    let s = r.slot_of(1).expect("a slot");
    let serial = r.serial(s).expect("a virtual controller");
    let facts = |r: &mut Replay| {
        let (tx, rx) = unbounded();
        r.core.command(Command::Diagnose(PadKey::Slot(s.0), tx), r.now);
        rx.try_recv().unwrap().expect("the controller").0.rumble.expect("its rumble")
    };
    let f = facts(&mut r);
    assert_eq!((f.ours, f.times, f.last, f.last_ago_ms, f.triggers), (true, 0, None, None, None));
    // Set, changed and stopped, and one for a virtual controller that is gone.
    for (serial, large_motor, small_motor) in [(serial, 90, 0), (serial, 200, 80), (serial, 0, 0), (serial + 9, 255, 255)] {
        r.core.feedback_tx.send(Feedback { serial, large_motor, small_motor }).unwrap();
    }
    r.play(r#"[{"Wait": 1000}]"#);
    let f = facts(&mut r);
    assert_eq!((f.ours, f.times, f.last), (true, 2, Some((200, 80))), "stops are not counted");
    assert!((950..1100).contains(&f.last_ago_ms.unwrap()), "{:?}", f.last_ago_ms);
    r.play(r#"[{"Native": {"id": 1, "on": true}}, {"Wait": 50}]"#);
    assert!(!facts(&mut r).ours, "games reach the controller themselves");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_profile_says_how_strongly_games_shake_the_controller() {
    use crate::profile::Edit;
    let mut r = Replay::new();
    r.play(r#"[{"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:31"}}}, {"Wait": 50}]"#);
    let s = r.slot_of(1).expect("a slot");
    let serial = r.serial(s).expect("a virtual controller");
    let store = r.core.phys[&1].model.store.clone();
    for (percent, sent) in [(100, (90, 200)), (150, (135, 255)), (50, (45, 100)), (0, (0, 0))] {
        let mut profiles = Profiles::default();
        profiles.apply(Edit::Rumble(percent));
        r.core.command(Command::SetProfiles(store.clone(), profiles), r.now);
        r.core.feedback_tx.send(Feedback { serial, large_motor: 90, small_motor: 200 }).unwrap();
        r.play(r#"[{"Wait": 50}]"#);
        assert_eq!(r.world.borrow().rumbles.last(), Some(&(1, sent.0, sent.1)), "{percent} %");
        r.core.feedback_tx.send(Feedback { serial, large_motor: 0, small_motor: 0 }).unwrap();
        r.play(r#"[{"Wait": 50}]"#);
        assert_eq!(r.world.borrow().rumbles.last(), Some(&(1, 0, 0)), "stopped");
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_button_switches_to_a_native_profile_and_back() {
    use crate::binding::{Action, Chord};
    use crate::profile::{Edit, take_switches};
    // The switches asked for are kept for the whole process: only this test takes them.
    let mut r = Replay::new();
    r.play(r#"[{"Foreground": "game.exe"}, {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:77"}}}, {"Wait": 50}]"#);
    let s = r.slot_of(1).expect("a slot");
    let store = r.core.phys[&1].model.store.clone();
    let mut profiles = Profiles::default();
    profiles.apply(Edit::Bind { button: 17, action: Some(Action::Keys(Chord { mods: 0, key: 0x4D })) });
    profiles.apply(Edit::Add("Native".into()));
    profiles.apply(Edit::NativeProfile(true));
    profiles.apply(Edit::AddProgram(1, "other.exe".into()));
    profiles.apply(Edit::Select(0));
    profiles.apply(Edit::Bind { button: 16, action: Some(Action::NextProfile) });
    r.core.command(Command::SetProfiles(store.clone(), profiles.clone()), r.now);
    r.play(r#"[{"Wait": 50}]"#);
    assert!(r.serial(s).is_some(), "an Xbox controller first");

    let hold = |r: &mut Replay, buttons: u64| r.play(&format!(r#"[{{"Hold": {{"id": 1, "buttons": {buttons}}}}}, {{"Wait": 50}}]"#));
    // What the resident process does with the switches asked for (`Control::step_profile`).
    let switch = |r: &mut Replay, p: &mut Profiles| {
        let asked = take_switches().into_iter().filter(|(x, _)| *x == store).count();
        for _ in 0..asked {
            let program = r.core.foreground.clone();
            p.apply(Edit::Select((p.in_use(&program) + 1) % p.list.len()));
            p.picked_for = Some(program.into());
            r.core.command(Command::SetProfiles(store.clone(), p.clone()), r.now);
        }
        r.play(r#"[{"Wait": 50}]"#);
        asked
    };
    for _ in 0..3 {
        hold(&mut r, 1 << 16);
        assert_eq!(switch(&mut r, &mut profiles), 1);
        assert_eq!(r.role(s), Some(Role::KeptNative));
        assert!(r.plugged().is_empty(), "games see the controller itself");
        r.play(r#"[{"Wait": 500}]"#);
        assert_eq!(switch(&mut r, &mut profiles), 0, "still held from the switch: not a new press");
        hold(&mut r, 0);
        hold(&mut r, 1 << 17);
        assert!(r.core.held.is_empty(), "a key is not typed over a game that reads the controller");
        hold(&mut r, 0);
        assert_eq!(switch(&mut r, &mut profiles), 0);
        hold(&mut r, 1 << 16);
        assert_eq!(switch(&mut r, &mut profiles), 1, "the way back");
        assert!(r.serial(s).is_some(), "an Xbox controller again");
        hold(&mut r, 0);
        assert_eq!(switch(&mut r, &mut profiles), 0);
    }

    // Native because a program of that profile is in front: the switch wins over it there.
    r.play(r#"[{"Running": ["other.exe"]}, {"Foreground": "other.exe"}, {"Wait": 50}]"#);
    assert_eq!(r.role(s), Some(Role::KeptNative));
    hold(&mut r, 1 << 16);
    assert_eq!(switch(&mut r, &mut profiles), 1);
    assert!(r.serial(s).is_some());
    hold(&mut r, 0);

    // Native for every profile: a switch would change nothing the user sees.
    profiles.apply(Edit::Native(true));
    r.core.command(Command::SetProfiles(store.clone(), profiles.clone()), r.now);
    hold(&mut r, 1 << 16);
    assert_eq!(switch(&mut r, &mut profiles), 0);
    assert_eq!(r.role(s), Some(Role::KeptNative));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_dualshock_4_gets_its_light_only_when_it_changes() {
    let mut r = Replay::new();
    let bluetooth = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc";
    let pad = |id: u32, path: &str| {
        format!(
            r#"{{"Connect": {{"id": {id}, "pad": {{"vendor": 1356, "product": 2508, "serial": "aa:bb:cc:dd:ee:0{id}", "path": {path:?}, "light_bar": true}}}}}}"#
        )
    };
    r.play(&format!("[{}, {}, {{\"Wait\": 100}}]", pad(1, bluetooth), pad(2, "")));
    let sent = |r: &Replay, id: u32| r.world.borrow().ds4_lights.iter().filter(|(d, _)| *d == id).count();
    assert_eq!((sent(&r, 1), sent(&r, 2)), (1, 1), "each gets its light as it comes");
    // Sent again and again, the same light stops a DualShock 4 over Bluetooth sending its input.
    r.play(r#"[{"Wait": 20000}]"#);
    assert_eq!((sent(&r, 1), sent(&r, 2)), (1, 1), "never again while it is the same");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_dualshock_4_left_in_its_simple_reports_gets_its_light_again_a_few_times() {
    let bluetooth = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc";
    let connect = |path: &str| {
        format!(
            r#"[{{"Connect": {{"id": 1, "pad": {{"vendor": 1356, "product": 2508, "serial": "aa:bb:cc:dd:ee:01", "path": {path:?}, "light_bar": true, "no_battery": true}}}}}}, {{"Wait": 100}}]"#
        )
    };
    let sent = |r: &Replay| r.world.borrow().ds4_lights.len();
    // Its first light was lost, and so is every other: it is left alone after three more.
    let mut r = Replay::new();
    r.play(&connect(bluetooth));
    assert_eq!(sent(&r), 1);
    r.play(r#"[{"Wait": 1600}]"#);
    assert_eq!(sent(&r), 2, "again after a second and a half");
    r.play(r#"[{"Wait": 60000}]"#);
    assert_eq!(sent(&r), 4, "three times and no more");
    // The second one arrives, and with it the battery.
    let mut r = Replay::new();
    r.play(&connect(bluetooth));
    r.play(r#"[{"Wait": 1600}]"#);
    r.world.borrow_mut().pads.get_mut(&1).unwrap().0.no_battery = false;
    r.world.borrow_mut().events.push_back(Event::Battery(1));
    r.play(r#"[{"Wait": 60000}]"#);
    assert_eq!(sent(&r), 2, "not again once it is awake");
    // Over the cable it is never in them.
    let mut r = Replay::new();
    r.play(&connect(""));
    r.play(r#"[{"Wait": 60000}]"#);
    assert_eq!(sent(&r), 1);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_controller_turned_off_with_buttons_held_leaves_nothing_held() {
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"serial": "aa:bb:cc:dd:ee:01"}}},
            {"Wait": 50},
            {"Input": {"id": 1, "state": {"buttons": 3, "axes": [20000, 0, 0, 0, 0, 32767]}}},
            {"Wait": 10}
        ]"#,
    );
    let s = r.slot_of(1).expect("a slot");
    let serial = r.serial(s).expect("a virtual controller");
    assert_ne!(r.shows(serial), Some(holding(0)), "held");
    r.play(r#"[{"Disconnect": 1}, {"Wait": 10}]"#);
    assert_eq!(r.serial(s), Some(serial), "still plugged in for the grace period");
    assert_eq!(r.shows(serial), Some(holding(0)), "but let go of");
    r.play(r#"[{"Wait": 3000}]"#);
    assert_eq!(r.shows(serial), Some(holding(0)));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn an_empty_adapter_port_does_not_take_player_one() {
    // A ShanWan Twin USB Joystick owner's report: the empty port, listed first, got player 1, and
    // Roblox, which moves with player 1 only, ignored the pad in use.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"name": "Twin USB Joystick", "vendor": 2064, "product": 1, "path": "fake/port1"}}},
            {"Connect": {"id": 2, "pad": {"name": "Twin USB Joystick", "vendor": 2064, "product": 1, "path": "fake/port2"}}},
            {"Wait": 100}
        ]"#,
    );
    let (empty, used) = (r.slot_of(1).expect("a slot"), r.slot_of(2).expect("a slot"));
    assert_ne!(empty, used);
    assert!(r.plugged().is_empty(), "neither has shown it is there");
    assert_eq!(r.role(empty), Some(Role::Idle));
    r.play(r#"[{"Hold": {"id": 2, "buttons": 1}}, {"Wait": 50}]"#);
    assert_eq!(r.role(used), Some(Role::Virtual { player: Some(0) }), "the pad in use is player 1");
    assert_eq!(r.role(empty), Some(Role::Idle), "the empty port still waits");
    let serial = r.serial(used).expect("a virtual controller");
    assert_eq!(r.plugged(), [serial]);
    r.play(r#"[{"Hold": {"id": 2, "buttons": 0}}, {"Hold": {"id": 2, "buttons": 1}}]"#);
    assert_eq!(r.shows(serial), Some(holding(A)));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_receiver_listed_without_its_controller_does_not_take_player_one() {
    // The SCUF Omega's receiver in PS5 mode is there with the controller off.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"name": "SCUF OMEGA WIRELESS RECEIVER", "vendor": 6940, "product": 14889}}},
            {"Wait": 100},
            {"Connect": {"id": 2, "pad": {"serial": "aa:bb:cc:dd:ee:02"}}},
            {"Wait": 100}
        ]"#,
    );
    let (scuf, other) = (r.slot_of(1).expect("a slot"), r.slot_of(2).expect("a slot"));
    assert_eq!(r.role(scuf), Some(Role::Idle));
    assert_eq!(r.role(other), Some(Role::Virtual { player: Some(0) }), "the pad in use is player 1");
    // Turned on, its first press makes it the next player, and it stays one.
    r.play(r#"[{"Hold": {"id": 1, "buttons": 1}}, {"Wait": 50}, {"Hold": {"id": 1, "buttons": 0}}, {"Wait": 5000}]"#);
    assert_eq!(r.role(scuf), Some(Role::Virtual { player: Some(1) }));
    // Unplugged before any press, it leaves no player waiting for it.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"vendor": 6940, "product": 14889}}},
            {"Wait": 50}, {"Disconnect": 1}, {"Wait": 50},
            {"Connect": {"id": 2, "pad": {"serial": "aa:bb:cc:dd:ee:02"}}},
            {"Wait": 100}
        ]"#,
    );
    let other = r.slot_of(2).expect("a slot");
    assert_eq!(r.role(other), Some(Role::Virtual { player: Some(0) }));
}

#[cfg(windows)]
#[test]
fn an_xinput_controller_keeps_a_name_and_nothing_else() {
    // Issue 23: an 8BitDo on its receiver in XInput mode, which games read directly.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"name": "Controller", "vendor": 11720, "product": 12555, "path": "XInput#0", "xbox": true}}},
            {"Wait": 50}
        ]"#,
    );
    let pad = r.snapshot().pads.into_iter().next().expect("listed");
    assert!(matches!(pad.role, Role::Native { .. }), "{:?}", pad.role);
    assert_eq!(pad.store, None, "nothing to assign");
    let store = pad.name_store.expect("a place for its name");
    assert_eq!(store, "model:2dc8:310b");
    let mut named = Profiles::default();
    named.apply(crate::profile::Edit::Name(Some("Couch pad".into())));
    r.core.command(Command::SetProfiles(store, named), r.now);
    r.play(r#"[{"Wait": 50}, {"Hold": {"id": 1, "buttons": 1}}, {"Wait": 50}]"#);
    let pad = r.snapshot().pads.into_iter().next().expect("listed");
    assert_eq!(pad.name, "Couch pad");
    assert!(matches!(pad.role, Role::Native { .. }), "still left to games as it is: {:?}", pad.role);
    assert!(r.plugged().is_empty(), "no virtual controller for it");
}

/// Every controller of `testbench/reports.json` meets the whole engine: it is known for what it is,
/// and games get it the way they should, with A as A.
#[test]
fn controllers_from_users_reports_are_still_known() {
    let mut bad = Vec::new();
    for reported in crate::testbench::reports::reports() {
        let want = &reported.expect;
        let (vendor, product) = reported.ids();
        let xinput = device::is_xinput_path(&reported.path);
        // For an XInput controller the engine asks Windows for the name of what is plugged in now.
        let name = if xinput { "Controller".into() } else { reported.name.clone() };
        let pad = Spec {
            name,
            vendor,
            product,
            guid: reported.guid.clone(),
            path: reported.path.clone(),
            connection: reported.connection.clone(),
            xbox: xinput,
            ..Spec::default()
        };
        let mut r = Replay::new();
        r.step(Step::Connect { id: 1, pad });
        r.step(Step::Wait(50));
        r.step(Step::Hold { id: 1, buttons: A });
        r.step(Step::Wait(50));
        let pads = r.snapshot().pads;
        let [pad] = pads.as_slice() else {
            bad.push(format!("{}: listed {} times", reported.what, pads.len()));
            continue;
        };
        let mut differs = |what: &str, got: String, want: String| {
            if got != want {
                bad.push(format!("{}: {what} {got}, want {want}", reported.what));
            }
        };
        differs("name", pad.name.clone(), want.name.clone());
        differs("family", format!("{:?}", pad.family), format!("{:?}", want.family));
        differs("link", format!("{:?}", pad.links), format!("{:?}", [want.link]));
        // Whether it is left as it is depends on the system, and macOS leaves them all.
        if reported.is_here() && cfg!(not(target_os = "macos")) {
            differs("native", matches!(pad.role, Role::Native { .. }).to_string(), want.native.to_string());
            let shown: Vec<Option<Report>> = r.plugged().into_iter().map(|s| r.shows(s)).collect();
            let games = if want.native { vec![] } else { vec![Some(holding(A))] };
            differs("games see", format!("{shown:?}"), format!("{games:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn a_controller_with_no_ids_is_known_by_its_name() {
    // An 8BitDo Ultimate 2C owner's report from Linux: over Bluetooth it came as 0000:0000.
    let mut r = Replay::new();
    r.play(
        r#"[
            {"Connect": {"id": 1, "pad": {"name": "8BitDo Ultimate 2C Wireless", "vendor": 0, "product": 0}}},
            {"Connect": {"id": 2, "pad": {"name": "Some Pad", "vendor": 0, "product": 0}}},
            {"Wait": 50}
        ]"#,
    );
    let pads = r.snapshot().pads;
    let pad = |name: &str| pads.iter().find(|p| p.name.starts_with(name)).expect("listed");
    let u2c = pad("8BitDo");
    assert_eq!((u2c.vendor, u2c.product), (0x2dc8, 0x301b));
    assert_eq!(u2c.family, Family::EightBitDoUltimate2C);
    for b in [extras::LEFT_PADDLE1, extras::RIGHT_PADDLE1] {
        assert!(u2c.extras.contains(&b), "L4 and R4 in {:?}", u2c.extras);
    }
    let other = pad("Some Pad");
    assert_eq!((other.vendor, other.product), (0, 0), "an unknown name keeps no ids");
    assert_eq!(other.family, Family::Other);
}

/// A DualSense over Bluetooth: its path names the HID service, its serial is its address.
const BLUETOOTH_PAD: &str = r#"{"Connect": {"id": 1, "pad": {"serial": "a05a5c123456",
    "path": "\\\\?\\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#1"}}}"#;
const ADDRESS: u64 = 0xA05A_5C12_3456;

#[cfg(not(target_os = "macos"))]
#[test]
fn a_bluetooth_controller_nobody_touches_is_turned_off_after_the_time_picked() {
    let mut r = Replay::new();
    r.turn_off_after(Some(Duration::from_secs(2)));
    r.play(&format!("[{BLUETOOTH_PAD}]"));
    r.play(r#"[{"Wait": 1500}, {"Hold": {"id": 1, "buttons": 1}}, {"Hold": {"id": 1, "buttons": 0}}, {"Wait": 1500}]"#);
    assert!(r.disconnected().is_empty(), "a press counts the time again");
    // Stick noise is nobody touching it.
    r.play(r#"[{"Input": {"id": 1, "state": {"buttons": 0, "axes": [900, -700, 0, 0, 0, 0], "touches": [{"down": false, "x": 0, "y": 0}, {"down": false, "x": 0, "y": 0}]}}}, {"Wait": 600}]"#);
    assert_eq!(r.disconnected(), [ADDRESS]);
    r.play(r#"[{"Wait": 1000}]"#);
    assert_eq!(r.disconnected(), [ADDRESS], "asked once while it leaves");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_controller_still_there_after_being_turned_off_is_asked_again_later() {
    let mut r = Replay::new();
    r.turn_off_after(Some(Duration::from_secs(2)));
    r.play(&format!(r#"[{BLUETOOTH_PAD}, {{"Wait": 2100}}]"#));
    assert_eq!(r.disconnected(), [ADDRESS]);
    // The radio refused: it is not asked in a loop, but after as long again past the wait.
    r.play(r#"[{"Wait": 9000}]"#);
    assert_eq!(r.disconnected(), [ADDRESS]);
    r.play(r#"[{"Wait": 2000}]"#);
    assert_eq!(r.disconnected(), [ADDRESS, ADDRESS]);
}

#[test]
fn a_bluetooth_le_controller_is_not_turned_off_on_windows() {
    // Windows' radios cannot drop an LE link: asking every minute would only fill the log.
    let mut r = Replay::new();
    r.turn_off_after(Some(Duration::from_secs(2)));
    r.play(
        r#"[{"Connect": {"id": 1, "pad": {"serial": "e417d8bc366c",
            "path": "\\\\?\\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&022dc8_PID&6012#1"}}}, {"Wait": 5000}]"#,
    );
    assert!(r.disconnected().is_empty());
    assert!(!r.snapshot().pads.iter().any(|p| p.can_power_off), "nor offered to be turned off by hand");
}

#[test]
fn a_wired_controller_is_never_turned_off() {
    let mut r = Replay::new();
    r.turn_off_after(Some(Duration::from_secs(2)));
    r.play(r#"[{"Connect": {"id": 1, "pad": {"serial": "a05a5c123456"}}}, {"Wait": 5000}]"#);
    assert!(r.disconnected().is_empty());
}

#[test]
fn controllers_stay_on_until_a_time_is_picked() {
    let mut r = Replay::new();
    r.play(&format!(r#"[{BLUETOOTH_PAD}, {{"Wait": 5000}}]"#));
    assert!(r.disconnected().is_empty());
    // Picked later, the time counts from then: none is turned off at once.
    r.turn_off_after(Some(Duration::from_secs(2)));
    r.play(r#"[{"Wait": 1500}]"#);
    assert!(r.disconnected().is_empty());
    if POWER_OFF {
        r.play(r#"[{"Wait": 600}]"#);
        assert_eq!(r.disconnected(), [ADDRESS]);
    }
}
