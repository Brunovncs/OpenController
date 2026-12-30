//! The lights round an 8BitDo Ultimate 2 Wireless's sticks, twelve to a stick. SDL does not reach
//! them. The controller plays their effects by itself from what is saved in its memory, so they
//! are read from there, shown, and saved back only when their owner changes them: never on a
//! profile switch or over and over, as that memory wears.
//!
//! What is written shows at once, before it is saved, but the receiver hardly gets anything through
//! while a stick moves fast, 2 to 5 sends in 100: too few to light the side a stick is pushed to
//! from here, over a ring of more than one colour. The controller's own reactive effect rests in one.
//!
//! The controller keeps three sets of settings of 1592 bytes in one block, with its buttons and
//! macros. Only the lights' own records of the set in use are ever written, whole, after they read
//! as expected, and they are read back afterwards. Its configuration interface is a vendor HID
//! page: 64-byte reports with a command, a CRC of the data, and an answer to each.

use crate::flydigi::{Port, writer};
use crate::hidtap;
use crate::platform::devnode;
use sdl3_sys::everything::{SDL_hid_exit, SDL_hid_init};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The lights of one stick. The first is at the bottom, and they go on clockwise.
pub const PER_STICK: usize = 12;
/// How fast the fire turns, slowest and fastest.
pub const SPEEDS: (u8, u8) = (1, 15);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    /// Each light has a colour of its own.
    #[default]
    Fixed,
    /// The lights a stick is pushed towards change colour. Buttons and triggers light some too.
    Reactive,
    /// A flame that turns round the stick.
    Fire,
    Off,
}

/// What the lights do, with the colours of every effect: each keeps its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lights {
    pub effect: Effect,
    /// The left stick's lights, then the right's.
    pub fixed: [[u8; 3]; PER_STICK * 2],
    /// The colour lights turn to, and the one they rest at.
    pub reactive: [[u8; 3]; 2],
    /// The flame, and what is behind it.
    pub fire: [[u8; 3]; 2],
    pub fire_speed: u8,
}

/// Where a light of a stick is, from its middle: right and down, at a distance of 1.
pub fn spot(light: usize) -> (f32, f32) {
    spot_at(light as f32)
}

/// The same between two lights.
pub fn spot_at(light: f32) -> (f32, f32) {
    let a = light * std::f32::consts::TAU / PER_STICK as f32;
    (-a.sin(), a.cos())
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

impl Lights {
    /// How a stick's lights look with it pushed that far, right and down. The fire stands still.
    pub fn shown(&self, stick: usize, (x, y): (f32, f32)) -> [[u8; 3]; PER_STICK] {
        std::array::from_fn(|i| {
            let (lx, ly) = spot(i);
            match self.effect {
                Effect::Off => [0; 3],
                Effect::Fixed => self.fixed[stick * PER_STICK + i],
                Effect::Reactive => {
                    let far = x.hypot(y);
                    // The lights within 40 degrees of where it is pushed.
                    let near = far > 0.2 && (x * lx + y * ly) / far > 0.766;
                    self.reactive[usize::from(!near)]
                }
                Effect::Fire => mix(self.fire[0], self.fire[1], (1. - ly) / 2.),
            }
        })
    }
}

/// The brightness offered, in percent.
pub const BRIGHTNESS: (u8, u8) = (5, 100);

impl Lights {
    fn groups(&mut self) -> [&mut [[u8; 3]]; 3] {
        [&mut self.fixed, &mut self.reactive, &mut self.fire]
    }

    /// The colours at full strength and how bright they are, in percent. The controller keeps the
    /// two as one, so this is told by the brightest light of the effect in use.
    pub fn vivid(&self) -> (Lights, u8) {
        let mut full = *self;
        let in_use = match self.effect {
            Effect::Fixed | Effect::Off => 0,
            Effect::Reactive => 1,
            Effect::Fire => 2,
        };
        let mut percent = 100;
        for (i, group) in full.groups().into_iter().enumerate() {
            let max = u32::from(group.iter().flatten().copied().max().unwrap_or(0));
            if max == 0 {
                continue;
            }
            if i == in_use {
                percent = ((max * 100 + 127) / 255).clamp(u32::from(BRIGHTNESS.0), 100) as u8;
            }
            group.iter_mut().flatten().for_each(|v| *v = ((u32::from(*v) * 255 + max / 2) / max) as u8);
        }
        (full, percent)
    }

    /// The colours of every effect at `percent` of their strength.
    pub fn dimmed(&self, percent: u8) -> Lights {
        let mut out = *self;
        for v in out.groups().into_iter().flatten().flatten() {
            *v = ((u32::from(*v) * u32::from(percent.min(100)) + 50) / 100) as u8;
        }
        out
    }

    /// The same, but for the colours `was` already has at that strength: those are left to the bit,
    /// so an effect picked alone writes none.
    pub fn dimmed_over(&self, percent: u8, was: &Lights) -> Lights {
        let (mut full, same) = (was.vivid().0, was.vivid().1 == percent);
        let (mut out, mut own, mut was) = (self.dimmed(percent), *self, *was);
        for (((out, own), full), was) in out.groups().into_iter().zip(own.groups()).zip(full.groups()).zip(was.groups()) {
            if same && own == full {
                out.copy_from_slice(was);
            }
        }
        out
    }
}

/// How many themes of one's own are kept.
pub const MAX_THEMES: usize = 24;

/// The lights a person saved to use again, oldest first: each an effect with its colours at full
/// strength, and nothing of the other effects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Themes(Vec<Lights>);

impl Themes {
    /// What of `l` a theme keeps.
    pub fn look(l: &Lights) -> Lights {
        let full = l.vivid().0;
        let mut look = Lights { effect: l.effect, ..Lights::default() };
        match l.effect {
            Effect::Fixed => look.fixed = full.fixed,
            Effect::Reactive => look.reactive = full.reactive,
            Effect::Fire => (look.fire, look.fire_speed) = (full.fire, full.fire_speed),
            Effect::Off => {}
        }
        look
    }

    /// Keeps a look, or lets go of it.
    pub fn set(&mut self, l: &Lights, keep: bool) {
        let look = Themes::look(l);
        let had = self.0.iter().position(|x| *x == look);
        match (keep, had) {
            (true, None) if self.0.len() < MAX_THEMES && look.effect != Effect::Off => self.0.push(look),
            (false, Some(i)) => {
                self.0.remove(i);
            }
            _ => {}
        }
    }

    pub fn list(&self) -> &[Lights] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Lights {
    /// These lights in a theme's effect and colours, the other effects' left as they are.
    pub fn wearing(&self, theme: &Lights) -> Lights {
        let mut l = Lights { effect: theme.effect, ..*self };
        match theme.effect {
            Effect::Fixed => l.fixed = theme.fixed,
            Effect::Reactive => l.reactive = theme.reactive,
            Effect::Fire => (l.fire, l.fire_speed) = (theme.fire, theme.fire_speed),
            Effect::Off => {}
        }
        l
    }
}

/// The lights as the window is told of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rings {
    pub lights: Lights,
    /// The controller did not take the last change.
    pub refused: bool,
    /// Which of its [`SETS`] sets of settings is in use, from 0; past the last, none.
    pub set: u8,
    /// The sets that hold something.
    pub kept: [bool; SETS],
    /// That set was only just picked: the lights are not its own yet.
    pub changing: bool,
}

impl Rings {
    /// Its set in use, from 0. `None` when its button left it with none, and no profile light on.
    pub fn in_use(&self) -> Option<u8> {
        Some(self.set).filter(|s| usize::from(*s) < SETS)
    }

    /// Whether the set in use has lights to change.
    pub fn editable(&self) -> bool {
        !self.changing && self.kept.get(usize::from(self.set)) == Some(&true)
    }
}

const VENDOR: u16 = 0x2DC8;
/// The Ultimate 2 Wireless in its XInput mode, an id the Pro 3 shares, and in its D-input mode.
/// What it keeps in memory tells it from the Pro 3.
const PRODUCTS: [u16; 2] = [0x310B, 0x6012];

/// The size of the whole block, and of the data one report carries.
const BLOCK: usize = 0x638;
const CHUNK: usize = 45;
/// What starts a record that is in use.
const MARK: [u8; 4] = [0x11, 0x09, 0x20, 0x20];
/// The sets of settings it keeps, its own profiles: the button on it goes from one to the next.
pub const SETS: usize = 3;
/// Where the set in use is said.
const CURRENT: usize = 18;
/// Where the reactive, fire and fixed records start, one for each set, and their sizes.
const REACTIVE: (usize, usize) = (0x4B8, 12);
const FIRE: (usize, usize) = (0x4DC, 16);
const FIXED: (usize, usize) = (0x50C, 100);
/// All a set is made of: its flag, name, vibration, sticks, triggers, options, buttons, macros,
/// and lights.
const GROUPS: [(usize, usize); 13] = [
    (0, 4),
    (0x14, 32),
    (0x74, 12),
    (0x98, 8),
    (0xB0, 8),
    (0xC8, 8),
    (0xE0, 92),
    (0x1F4, 216),
    (0x47C, 8),
    (0x494, 12),
    REACTIVE,
    FIRE,
    FIXED,
];

const WRITE: u16 = 1;
const READ: u16 = 2;
const APPLY: (u16, u16) = (6, 0x123);
const SET_EFFECT: u16 = 0x40;
const GET_EFFECT: u16 = 0x41;

/// How long the controller has to answer, and how many times it is asked.
const ANSWER: Duration = Duration::from_millis(250);
const ASKS: usize = 4;
/// The same to read or write, which can be asked again at no cost: most of it is lost while a
/// stick moves.
const ANSWER_DATA: Duration = Duration::from_millis(40);
const ASKS_DATA: usize = 35;
/// How long a change waits for another before it is written.
const SETTLE: Duration = Duration::from_millis(400);
/// How long 8BitDo's own program waits before it has the controller apply what it wrote.
const BEFORE_APPLY: Duration = Duration::from_millis(100);
/// How often its interface is looked for or asked again when it does not answer, and how many
/// times.
const RETRY: Duration = Duration::from_secs(2);
const TRIES: u8 = 5;
/// How often it is asked what is in use while someone looks: its own button changes that.
const LOOK: Duration = Duration::from_secs(1);

type Packet = [u8; 64];

/// CRC-16/MODBUS.
fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |c, &b| (0..8).fold(c ^ u16::from(b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xA001 } else { c >> 1 }))
}

/// A report for the controller: a command and its argument, or `data` at `offset` of the block.
fn packet(command: u16, argument: u16, offset: usize, data: &[u8]) -> Packet {
    let mut p = [0; 64];
    p[..2].copy_from_slice(&[0x81, 0x04]);
    p[2..4].copy_from_slice(&command.to_le_bytes());
    p[4..6].copy_from_slice(&argument.to_le_bytes());
    if !data.is_empty() {
        p[6..8].copy_from_slice(&(data.len() as u16).to_le_bytes());
        p[8..10].copy_from_slice(&crc(data).to_le_bytes());
        p[10..14].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        p[14..18].copy_from_slice(&(offset as u32).to_le_bytes());
        p[18..18 + data.len()].copy_from_slice(data);
    }
    p
}

/// Whether a report is the controller's answer to `p`. It repeats how much was read or written and
/// where, which tells an answer that came late from the one waited for.
fn answers(r: &[u8], p: &Packet) -> bool {
    let command = u16::from_le_bytes([p[2], p[3]]);
    r.len() >= 18
        && r[..4] == [0x02, 0x04, 0x04, 0x00]
        && r[4..6] == p[2..4]
        && (!matches!(command, READ | WRITE) || r[6..8] == p[6..8] && r[14..18] == p[14..18])
}

/// How the controller is asked something, so the tests can stand in for it.
trait Wire {
    /// Sends `p` and gives its answer.
    fn ask(&mut self, p: &Packet) -> Option<Vec<u8>>;
    fn pause(&mut self, _: Duration) {}
}

impl Wire for Port {
    fn ask(&mut self, p: &Packet) -> Option<Vec<u8>> {
        let mut buf = [0u8; 128];
        while self.read(&mut buf) > 0 {}
        let data = matches!(u16::from_le_bytes([p[2], p[3]]), READ | WRITE);
        let (wait, asks) = if data { (ANSWER_DATA, ASKS_DATA) } else { (ANSWER, ASKS) };
        for _ in 0..asks {
            if !self.write(p) {
                return None;
            }
            let asked = Instant::now();
            while asked.elapsed() < wait {
                match self.read_within(&mut buf, 20) {
                    n if n < 0 => return None,
                    n if answers(&buf[..n as usize], p) => return Some(buf[..n as usize].to_vec()),
                    _ => {}
                }
            }
        }
        None
    }

    fn pause(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

fn read(w: &mut impl Wire, from: usize, len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let n = (len - out.len()).min(CHUNK);
        let r = w.ask(&packet(READ, 0, from + out.len(), &[0; CHUNK][..n]))?;
        out.extend_from_slice(r.get(18..18 + n)?);
    }
    Some(out)
}

/// The set in use, and those that hold something.
fn sets(w: &mut impl Wire) -> Option<(usize, [bool; SETS])> {
    let head = read(w, 0, CURRENT + 2)?;
    let set = usize::from(u16::from_le_bytes([head[CURRENT], head[CURRENT + 1]]));
    Some((set, std::array::from_fn(|i| head[i * 4..][..4] == MARK)))
}

/// The three records of a set, as they are in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Records {
    set: usize,
    reactive: Vec<u8>,
    fire: Vec<u8>,
    fixed: Vec<u8>,
}

/// A colour as the controller keeps it: blue, green, red.
fn color(b: &[u8]) -> [u8; 3] {
    [b[2], b[1], b[0]]
}

fn put(b: &mut [u8], [r, g, bl]: [u8; 3]) {
    b[..3].copy_from_slice(&[bl, g, r]);
}

impl Records {
    /// `None` too for another controller, whose memory holds something else there.
    fn read(w: &mut impl Wire, set: usize) -> Option<Records> {
        if set >= SETS {
            return None;
        }
        let mut record = |(start, size): (usize, usize)| read(w, start + set * size, size).filter(|r| r[..4] == MARK);
        Some(Records { set, reactive: record(REACTIVE)?, fire: record(FIRE)?, fixed: record(FIXED)? })
    }

    fn lights(&self, effect: u8) -> Lights {
        let mut fixed = [[0; 3]; PER_STICK * 2];
        for (c, b) in fixed.iter_mut().zip(self.fixed[4..].as_chunks::<4>().0) {
            *c = color(b);
        }
        Lights {
            effect: played(effect),
            fixed,
            reactive: [color(&self.reactive[4..]), color(&self.reactive[8..])],
            fire: [color(&self.fire[4..]), color(&self.fire[8..])],
            fire_speed: self.fire[12].clamp(SPEEDS.0, SPEEDS.1),
        }
    }

    /// The same records with `l`'s colours, every other byte as it was.
    fn with(&self, l: &Lights) -> Records {
        let mut r = self.clone();
        for (b, &c) in r.fixed[4..].as_chunks_mut::<4>().0.iter_mut().zip(&l.fixed) {
            put(b, c);
        }
        for i in 0..2 {
            put(&mut r.reactive[4 + i * 4..], l.reactive[i]);
            put(&mut r.fire[4 + i * 4..], l.fire[i]);
        }
        let speed = l.fire_speed.clamp(SPEEDS.0, SPEEDS.1);
        if self.fire[12].clamp(SPEEDS.0, SPEEDS.1) != speed {
            r.fire[12] = speed;
        }
        r
    }

    fn parts(&self) -> [(usize, &[u8]); 3] {
        let at = |(start, size): (usize, usize)| start + self.set * size;
        [(at(REACTIVE), &self.reactive), (at(FIRE), &self.fire), (at(FIXED), &self.fixed)]
    }
}

/// The effect of a number the controller gives.
fn played(effect: u8) -> Effect {
    match effect {
        2 => Effect::Reactive,
        3 => Effect::Fire,
        4 => Effect::Fixed,
        _ => Effect::Off,
    }
}

fn effect(w: &mut impl Wire) -> Option<u8> {
    w.ask(&packet(GET_EFFECT, 0, 0, &[]))?.get(18).copied()
}

/// What it has. `None` too for a controller without these lights.
fn rings(w: &mut impl Wire) -> Option<Rings> {
    let effect = effect(w)?;
    let (set, kept) = sets(w)?;
    // An empty set in use says nothing about them: another one does.
    let from = if kept.get(set) == Some(&true) { set } else { kept.iter().position(|k| *k)? };
    let lights = Records::read(w, from)?.lights(effect);
    Some(Rings { lights, refused: false, set: set.min(SETS) as u8, kept, changing: false })
}

/// Writes `new` over what is at each place, in order, and has the controller take it all at once.
/// What was sent waits in the controller until then, so when a part of it fails the old is sent
/// over it again: the next change would otherwise bring it along.
fn replace(w: &mut impl Wire, parts: &[(usize, &[u8], &[u8])]) -> Option<()> {
    let mut chunks = Vec::new();
    for &(at, new, old) in parts.iter().filter(|(_, new, old)| new != old) {
        chunks.extend(new.chunks(CHUNK).zip(old.chunks(CHUNK)).enumerate().map(|(i, (n, o))| (at + i * CHUNK, n, o)));
    }
    for (i, &(at, new, _)) in chunks.iter().enumerate() {
        if w.ask(&packet(WRITE, 0, at, new)).is_none() {
            for &(at, _, old) in &chunks[..=i] {
                w.ask(&packet(WRITE, 0, at, old))?;
            }
            return None;
        }
    }
    if !chunks.is_empty() {
        w.pause(BEFORE_APPLY);
        w.ask(&packet(APPLY.0, APPLY.1, 0, &[]))?;
    }
    Some(())
}

/// Puts another set in use. An empty one is first made a copy of the one in use, buttons and
/// all: the controller would otherwise have nothing to work by. No other set is written to.
fn choose(w: &mut impl Wire, set: usize) -> Option<()> {
    let (now, kept) = sets(w)?;
    if set >= SETS {
        return None;
    }
    if now == set && kept[set] {
        return Some(());
    }
    let old = read(w, 0, BLOCK)?;
    let mut new = old.clone();
    if !kept[set] {
        let from = if kept.get(now) == Some(&true) { now } else { kept.iter().position(|k| *k)? };
        for (at, size) in GROUPS {
            new.copy_within(at + from * size..at + (from + 1) * size, at + set * size);
        }
    }
    new[CURRENT..CURRENT + 2].copy_from_slice(&(set as u16).to_le_bytes());
    // What says that the set is there and in use goes last: a copy cut short is of a set still
    // empty.
    let own = GROUPS[1..].iter().map(|&(at, size)| at + set * size..at + (set + 1) * size);
    let parts: Vec<_> = own.chain(std::iter::once(0..CURRENT + 2)).map(|p| (p.start, &new[p.clone()], &old[p])).collect();
    replace(w, &parts)?;
    (read(w, 0, BLOCK)? == new).then_some(())
}

/// Has the controller show `want` in one of its sets, writing only what differs, and gives what
/// it then has. `None` when it did not take something.
fn show(w: &mut impl Wire, set: usize, want: &Lights) -> Option<Lights> {
    let now = Records::read(w, set)?;
    let next = now.with(want);
    if next != now {
        let parts: Vec<_> = next.parts().into_iter().zip(now.parts()).map(|((at, new), (_, old))| (at, new, old)).collect();
        replace(w, &parts)?;
        if Records::read(w, set)? != next {
            return None;
        }
    }
    let on = effect(w)?;
    if next.lights(on).effect != want.effect {
        let number = match want.effect {
            Effect::Reactive => 2,
            Effect::Fire => 3,
            Effect::Fixed => 4,
            Effect::Off => 5,
        };
        w.ask(&packet(SET_EFFECT, number, 0, &[]))?;
    }
    let after = next.lights(effect(w)?);
    (after.effect == want.effect).then_some(after)
}

#[derive(Default)]
struct State {
    /// What the controller has; `None` until it is read.
    seen: Option<Rings>,
    /// What its owner asked for last, for which set, and when.
    wanted: Option<(Lights, usize, Instant)>,
    /// The set its owner picked.
    choose: Option<usize>,
    /// Someone is looking at the window.
    watched: bool,
    /// `seen` changed since the engine last looked.
    news: bool,
    /// It does not have these lights, or never answered.
    gave_up: bool,
    close: bool,
}

type Shared = (Mutex<State>, Condvar);

fn lock(s: &Shared) -> MutexGuard<'_, State> {
    s.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One controller's lights: its interface, once found, and the thread that talks to it.
pub(crate) struct Link {
    product: u16,
    path: String,
    /// How many times its interface was looked for, and when to look again.
    tries: u8,
    next: Instant,
    shared: Option<Arc<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl Link {
    /// For a controller that may have these lights. Its interface is looked for later
    /// ([`Link::poll`]).
    pub fn of(vendor: u16, product: u16, path: &str) -> Option<Link> {
        // The tests' controllers are made up; the machine's own is left alone.
        (!cfg!(test) && vendor == VENDOR && PRODUCTS.contains(&product)).then(|| Link {
            product,
            path: path.to_string(),
            tries: 0,
            next: Instant::now(),
            shared: None,
            thread: None,
        })
    }

    pub fn product(&self) -> u16 {
        self.product
    }

    /// Looks for the interface when it is time to. Whether the lights changed. `alone`: no other
    /// controller connected has its id.
    pub fn poll(&mut self, now: Instant, alone: bool) -> bool {
        if let Some(shared) = &self.shared {
            return std::mem::take(&mut lock(shared).news);
        }
        if self.tries < TRIES && now >= self.next {
            self.tries += 1;
            self.next = now + RETRY;
            if let Some((shared, thread)) = self.interface(alone).and_then(|node| Port::open(&node)).and_then(start) {
                (self.shared, self.thread) = (Some(shared), Some(thread));
            }
        }
        false
    }

    /// The configuration interface of this controller. Through XInput its USB device cannot be
    /// told, and then only a controller alone of its kind is known to be this one.
    fn interface(&self, alone: bool) -> Option<String> {
        let own = devnode::usb_device(&self.path);
        if own.is_none() && !alone {
            return None;
        }
        if unsafe { SDL_hid_init() } != 0 {
            return None;
        }
        let all = hidtap::interfaces(VENDOR, self.product);
        unsafe { SDL_hid_exit() };
        let mut found: Vec<String> = all
            .into_iter()
            .filter(|(p, s)| s.usage_page >= 0xFF00 && (own.is_none() || devnode::usb_device(p) == own))
            .map(|(p, _)| p)
            .collect();
        if found.len() == 1 { found.pop() } else { None }
    }

    pub fn seen(&self) -> Option<Rings> {
        lock(self.shared.as_ref()?).seen
    }

    /// Has the controller show `lights` in `set`. Those made for a set no longer in use are not
    /// given to the one that is.
    pub fn want(&self, set: u8, lights: Lights) {
        if let Some(shared) = &self.shared {
            want(shared, set, lights);
            shared.1.notify_one();
        }
    }

    /// Puts one of the controller's sets in use.
    pub fn choose(&self, set: u8) {
        if let Some(shared) = &self.shared {
            pick(shared, set);
            shared.1.notify_one();
        }
    }

    /// Whether someone is looking: only then is the controller asked what changed on it.
    pub fn watch(&self, on: bool) {
        if let Some(shared) = &self.shared {
            let mut s = lock(shared);
            if s.watched != on {
                s.watched = on;
                shared.1.notify_one();
            }
        }
    }
}

fn want(shared: &Shared, set: u8, lights: Lights) {
    let mut s = lock(shared);
    let Some(seen) = s.seen else { return };
    // Shown at once, though it takes a moment to write; one not taken is shown to be so.
    s.news = true;
    if seen.editable() && seen.set == set {
        s.wanted = Some((lights, usize::from(set), Instant::now()));
        s.seen = Some(Rings { lights, refused: false, ..seen });
    }
}

fn pick(shared: &Shared, set: u8) {
    let mut s = lock(shared);
    if let Some(seen) = &mut s.seen
        && let Some(kept) = seen.kept.get_mut(usize::from(set))
    {
        *kept = true;
        (seen.set, seen.changing) = (set, true);
        (s.choose, s.news) = (Some(usize::from(set)), true);
    }
}

impl Drop for Link {
    /// The thread ends by itself; a change still waiting is written first, and SDL waits for that
    /// before it quits.
    fn drop(&mut self) {
        if let Some(shared) = &self.shared {
            lock(shared).close = true;
            shared.1.notify_one();
        }
        if let Some(t) = self.thread.take() {
            crate::sdl::leave(t);
        }
    }
}

fn start(port: Port) -> Option<(Arc<Shared>, JoinHandle<()>)> {
    let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    let theirs = shared.clone();
    let run = move || {
        writer::on_writer();
        run(&theirs, port);
    };
    let thread = std::thread::Builder::new().name("open-controller-rings".into()).spawn(run).ok()?;
    Some((shared, thread))
}

fn wait<'a>(shared: &'a Shared, s: MutexGuard<'a, State>, d: Duration) -> (MutexGuard<'a, State>, bool) {
    let (s, w) = shared.1.wait_timeout(s, d).unwrap_or_else(PoisonError::into_inner);
    (s, w.timed_out())
}

fn run(shared: &Shared, mut w: impl Wire) {
    // A controller just turned on may not answer at once.
    for i in 1.. {
        if let Some(rings) = rings(&mut w) {
            let mut s = lock(shared);
            (s.seen, s.news) = (Some(rings), true);
            break;
        }
        let mut s = lock(shared);
        s.gave_up = i == TRIES;
        if s.gave_up || s.close {
            return;
        }
        if wait(shared, s, RETRY).0.close {
            return;
        }
    }
    let mut s = lock(shared);
    loop {
        // A change waits for the next one, but not when the controller is let go of or its set
        // is changed.
        let waits = match s.wanted {
            Some((.., at)) if !s.close && s.choose.is_none() => SETTLE.saturating_sub(at.elapsed()),
            _ => Duration::ZERO,
        };
        if !waits.is_zero() {
            s = wait(shared, s, waits).0;
        } else if let Some((want, set, _)) = s.wanted.take() {
            drop(s);
            let took = show(&mut w, set, &want).is_some();
            if !took {
                crate::oc_log!("the stick lights did not take a change");
            }
            s = settle(shared, &mut w, !took);
        } else if s.close {
            return;
        } else if let Some(set) = s.choose.take() {
            drop(s);
            let took = choose(&mut w, set).is_some();
            crate::oc_log!("the controller's own profile {}: {}", set + 1, if took { "put in use" } else { "not taken" });
            s = settle(shared, &mut w, !took);
        } else if s.watched {
            let (g, timed_out) = wait(shared, s, LOOK);
            s = g;
            if timed_out && s.watched && s.wanted.is_none() && s.choose.is_none() && !s.close {
                drop(s);
                s = look(shared, &mut w);
            }
        } else {
            s = shared.1.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Takes in what the controller has after a change: refused, the window goes back to that.
fn settle<'a>(shared: &'a Shared, w: &mut impl Wire, refused: bool) -> MutexGuard<'a, State> {
    let now = rings(w);
    let mut s = lock(shared);
    // What was asked for meanwhile is what is shown.
    if s.wanted.is_none()
        && s.choose.is_none()
        && let Some(now) = now.or(s.seen)
    {
        (s.seen, s.news) = (Some(Rings { refused, changing: false, ..now }), true);
    }
    s
}

/// Asks what is in use, and reads the lights again when its button or another program changed it.
fn look<'a>(shared: &'a Shared, w: &mut impl Wire) -> MutexGuard<'a, State> {
    let seen = lock(shared).seen;
    let now = rings(w);
    let mut s = lock(shared);
    if let (Some(seen), Some(now)) = (seen, now)
        && s.seen == Some(seen)
        && (Rings { refused: seen.refused, ..now }) != seen
    {
        if now.set != seen.set {
            match now.in_use() {
                Some(set) => crate::oc_log!("the controller went to its own profile {}", set + 1),
                None => crate::oc_log!("the controller went to none of its own profiles"),
            }
        }
        (s.seen, s.news) = (Some(now), true);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller's memory: what is saved, and what it shows and reads as, which is saved by the
    /// command that applies it.
    struct Fake {
        block: Vec<u8>,
        waiting: Vec<u8>,
        effect: u8,
        writes: Vec<(usize, usize)>,
        /// Does not answer the write after this many.
        takes: usize,
    }

    impl Fake {
        fn new(set: usize) -> Fake {
            let mut block = vec![0xFF; BLOCK];
            block[CURRENT..CURRENT + 2].copy_from_slice(&(set as u16).to_le_bytes());
            for (start, size) in GROUPS {
                block[start + set * size..][..size].fill(0);
                block[start + set * size..][..4].copy_from_slice(&MARK);
            }
            block[FIRE.0 + set * FIRE.1 + 12] = 7;
            for b in block[FIXED.0 + set * FIXED.1 + 4..][..96].as_chunks_mut::<4>().0 {
                b.copy_from_slice(&[0x00, 0x32, 0x7E, 0x00]);
            }
            Fake { waiting: block.clone(), block, effect: 4, writes: Vec::new(), takes: usize::MAX }
        }
    }

    fn lights(w: &mut Fake) -> Option<Lights> {
        rings(w).filter(Rings::editable).map(|r| r.lights)
    }

    impl Wire for Fake {
        fn ask(&mut self, p: &Packet) -> Option<Vec<u8>> {
            assert_eq!(p[..2], [0x81, 0x04]);
            let word = |i: usize| usize::from(u16::from_le_bytes([p[i], p[i + 1]]));
            let (command, argument, len, at) = (word(2) as u16, word(4), word(6), word(14));
            let mut r = vec![0; 64];
            r[..4].copy_from_slice(&[0x02, 0x04, 0x04, 0x00]);
            r[4..6].copy_from_slice(&command.to_le_bytes());
            r[6] = len as u8;
            match command {
                READ => {
                    r[14..18].copy_from_slice(&p[14..18]);
                    r[18..18 + len].copy_from_slice(&self.waiting[at..at + len]);
                }
                WRITE => {
                    r[14..18].copy_from_slice(&p[14..18]);
                    assert_eq!(crc(&p[18..18 + len]), word(8) as u16);
                    if self.takes == 0 {
                        self.takes = usize::MAX;
                        return None;
                    }
                    self.takes -= 1;
                    self.writes.push((at, len));
                    self.waiting[at..at + len].copy_from_slice(&p[18..18 + len]);
                }
                6 => {
                    assert_eq!(argument, 0x123);
                    self.block.clone_from(&self.waiting);
                }
                SET_EFFECT => self.effect = argument as u8,
                GET_EFFECT => r[18] = self.effect,
                _ => panic!("command {command}"),
            }
            Some(r)
        }
    }

    #[test]
    fn packets_are_as_8bitdos_program_sends_them() {
        // From its own log: 45 bytes and the 17 left at the end, read with 0xCC in their place.
        let p = packet(READ, 0, 0x2D, &[0xCC; 45]);
        assert_eq!(p[..18], [0x81, 4, 2, 0, 0, 0, 0x2D, 0, 0x5B, 0x4F, 0x38, 6, 0, 0, 0x2D, 0, 0, 0]);
        let p = packet(READ, 0, 0x627, &[0xCC; 17]);
        assert_eq!(p[..18], [0x81, 4, 2, 0, 0, 0, 0x11, 0, 0x1B, 0xA5, 0x38, 6, 0, 0, 0x27, 6, 0, 0]);
    }

    /// As its owner saw them on a real one: the first at the bottom, then left, top and right.
    #[test]
    fn a_push_lights_its_side() {
        for (i, x, y) in [(0, 0., 1.), (3, -1., 0.), (6, 0., -1.), (9, 1., 0.)] {
            let (sx, sy) = spot(i);
            assert!((sx - x).abs() < 0.001 && (sy - y).abs() < 0.001, "light {i}");
        }
        let l = Lights { effect: Effect::Reactive, reactive: [[255, 0, 0], [0, 0, 255]], ..Lights::default() };
        assert_eq!(l.shown(0, (0., 0.)), [[0, 0, 255]; 12]);
        let left = l.shown(0, (-1., 0.));
        let lit: Vec<usize> = (0..12).filter(|&i| left[i] == [255, 0, 0]).collect();
        assert_eq!(lit, [2, 3, 4]);
        let f = Lights { effect: Effect::Fire, fire: [[255, 80, 0], [0, 0, 40]], ..l };
        assert_eq!((f.shown(1, (0., 0.))[0], f.shown(1, (0., 0.))[6]), ([255, 80, 0], [0, 0, 40]));
    }

    #[test]
    fn brightness_is_told_from_the_colours() {
        let l = Lights { fixed: [[255, 101, 0]; 24], reactive: [[255, 0, 0], [0, 0, 255]], ..Lights::default() };
        for p in BRIGHTNESS.0..=BRIGHTNESS.1 {
            assert_eq!(l.dimmed(p).vivid().1, p);
        }
        // As it came: the factory's orange, at half.
        let (full, p) = Lights { fixed: [[0x7E, 0x32, 0]; 24], ..Lights::default() }.vivid();
        assert_eq!((full.fixed[0], p), ([255, 101, 0], 49));
        assert_eq!(Lights::default().vivid(), (Lights::default(), 100), "all dark");
    }

    #[test]
    fn themes_keep_one_effect_each() {
        let mut t = Themes::default();
        let l = Lights { effect: Effect::Fire, fixed: [[9; 3]; 24], fire: [[255, 80, 0], [0, 0, 40]], fire_speed: 4, ..Lights::default() };
        t.set(&l, true);
        t.set(&l, true);
        t.set(&Lights::default().wearing(&Lights { effect: Effect::Off, ..l }), true);
        assert_eq!(t.list().len(), 1, "once, and none for the lights off");
        let other = Lights { fixed: [[1, 2, 3]; 24], ..Lights::default() };
        let worn = other.wearing(&t.list()[0]);
        assert_eq!((worn.effect, worn.fire, worn.fire_speed, worn.fixed), (Effect::Fire, l.fire, 4, other.fixed));
        // The same look, dimmer, is the same theme.
        t.set(&Lights { fire: [[255, 80, 0], [0, 0, 40]], ..other.wearing(&l) }.dimmed(100), false);
        assert!(t.is_empty());
        for i in 0..40 {
            t.set(&Lights { reactive: [[255, i, 0], [0, 0, 255]], effect: Effect::Reactive, ..l }, true);
        }
        assert_eq!(t.list().len(), MAX_THEMES);
    }

    #[test]
    fn lights_are_read_from_the_set_in_use() {
        for set in 0..SETS {
            let l = lights(&mut Fake::new(set)).expect("lights");
            assert_eq!((l.effect, l.fixed, l.fire_speed), (Effect::Fixed, [[0x7E, 0x32, 0]; 24], 7), "set {set}");
        }
        let mut other = Fake::new(0);
        other.waiting[FIRE.0] = 0;
        assert_eq!(lights(&mut other), None, "another controller's memory, a Pro 3's say");
        let mut odd = Fake::new(0);
        odd.waiting[CURRENT] = 9;
        assert_eq!(lights(&mut odd), None);
    }

    #[test]
    fn only_the_records_that_change_are_written() {
        for set in 0..SETS {
            let mut w = Fake::new(set);
            let before = w.block.clone();
            let mut l = lights(&mut w).unwrap();
            assert_eq!(show(&mut w, set, &l), Some(l));
            assert!(w.writes.is_empty(), "nothing changed, nothing written");
            l.effect = Effect::Fire;
            assert_eq!(show(&mut w, set, &l), Some(l));
            assert!(w.writes.is_empty() && w.effect == 3, "the effect alone");
            l.fixed[13] = [1, 2, 3];
            assert_eq!(show(&mut w, set, &l), Some(l));
            let at = FIXED.0 + set * FIXED.1;
            assert_eq!(w.writes, [(at, 45), (at + 45, 45), (at + 90, 10)]);
            let changed: Vec<usize> = (0..BLOCK).filter(|&i| w.block[i] != before[i]).collect();
            assert_eq!(changed, [at + 56, at + 57, at + 58], "that light and nothing else");
            assert_eq!(w.block[at + 56..at + 60], [3, 2, 1, 0]);
            (l.reactive, l.fire, l.fire_speed) = ([[9, 8, 7], [6, 5, 4]], [[3, 2, 1], [0, 0, 1]], 200);
            assert_eq!(show(&mut w, set, &l).unwrap().fire_speed, SPEEDS.1, "held to its range");
        }
    }

    #[test]
    fn a_write_cut_short_is_not_applied() {
        let mut w = Fake::new(0);
        w.takes = 1;
        let before = w.block.clone();
        let mut l = lights(&mut w).unwrap();
        l.fixed = [[0, 0, 255]; 24];
        assert_eq!(show(&mut w, 0, &l), None);
        assert_eq!((&w.block, &w.waiting), (&before, &before));
    }

    #[test]
    fn an_effect_off_stays_as_it_is() {
        let mut w = Fake::new(0);
        w.effect = 6;
        let l = lights(&mut w).unwrap();
        assert_eq!(l.effect, Effect::Off);
        assert_eq!(show(&mut w, 0, &l), Some(l));
        assert_eq!(w.effect, 6, "some of these controllers use another number for off");
    }

    #[test]
    fn a_change_is_written_once_it_settles_and_before_closing() {
        let shared: Arc<Shared> = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let theirs = shared.clone();
        let t = std::thread::spawn(move || run(&theirs, Fake::new(0)));
        let until = Instant::now() + Duration::from_secs(5);
        while lock(&shared).seen.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut want = lock(&shared).seen.expect("read").lights;
        for r in 0..20 {
            want.reactive[0] = [r, 0, 0];
            lock(&shared).wanted = Some((want, 0, Instant::now()));
            shared.1.notify_one();
        }
        lock(&shared).close = true;
        shared.1.notify_one();
        t.join().unwrap();
        assert_eq!(lock(&shared).seen, Some(Rings { lights: want, refused: false, set: 0, kept: [true, false, false], changing: false }));
    }

    #[test]
    fn an_empty_set_becomes_a_copy_of_the_one_in_use() {
        let mut w = Fake::new(0);
        w.block[0xE0 + 8] = 0x5A;
        w.waiting.clone_from(&w.block);
        let before = w.block.clone();
        assert_eq!(choose(&mut w, 2), Some(()));
        let r = rings(&mut w).unwrap();
        assert_eq!((r.set, r.kept, r.editable()), (2, [true, false, true], true));
        assert_eq!(w.block[0xE0 + 2 * 92 + 8], 0x5A, "with its buttons");
        for (at, size) in GROUPS {
            assert_eq!(w.block[at..at + 2 * size], before[at..at + 2 * size], "the other sets are as they were");
        }
        // One that holds something is only put in use.
        w.writes.clear();
        let mut l = r.lights;
        l.fixed = [[1, 2, 3]; 24];
        assert_eq!(show(&mut w, 2, &l), Some(l));
        assert_eq!(choose(&mut w, 0), Some(()));
        assert_eq!(rings(&mut w).unwrap().lights.fixed, [[0x7E, 0x32, 0]; 24]);
        w.writes.clear();
        assert_eq!(choose(&mut w, 2), Some(()));
        assert_eq!(w.writes, [(0, 20)]);
        assert_eq!(rings(&mut w).unwrap().lights, l);
        w.writes.clear();
        assert_eq!(choose(&mut w, 2), Some(()));
        assert!(w.writes.is_empty() && choose(&mut w, 3).is_none());
    }

    #[test]
    fn a_copy_cut_short_changes_nothing() {
        let mut w = Fake::new(0);
        let before = w.block.clone();
        for takes in 0..20 {
            w.takes = takes;
            assert_eq!(choose(&mut w, 1), None, "{takes}");
            assert_eq!((&w.block, &w.waiting), (&before, &before), "nothing is left to come with the next change");
        }
        // One gone for good, with nothing sent over what it took: an empty set is all that has any.
        struct Gone(Fake, usize);
        impl Wire for Gone {
            fn ask(&mut self, p: &Packet) -> Option<Vec<u8>> {
                self.1 = self.1.checked_sub(usize::from(p[2] == WRITE as u8))?;
                self.0.ask(p)
            }
        }
        for takes in 0..20 {
            let mut gone = Gone(Fake::new(0), takes);
            assert_eq!(choose(&mut gone, 1), None);
            let changed = (0..BLOCK).filter(|&i| gone.0.waiting[i] != before[i]);
            let own = |i: usize| GROUPS[1..].iter().any(|&(at, size)| (at + size..at + 2 * size).contains(&i));
            assert!(changed.into_iter().all(own), "{takes}");
        }
    }

    #[test]
    fn a_set_that_is_empty_or_none_is_told() {
        let mut w = Fake::new(1);
        w.waiting[CURRENT] = 0;
        let r = rings(&mut w).expect("told from the set that holds something");
        assert_eq!((r.in_use(), r.kept, r.editable()), (Some(0), [false, true, false], false));
        w.waiting[CURRENT] = 0xFF;
        let r = rings(&mut w).unwrap();
        assert_eq!((r.set, r.in_use(), r.editable()), (SETS as u8, None, false));
        let was = w.waiting.clone();
        choose(&mut w, 1).expect("one is picked from none");
        let r = rings(&mut w).unwrap();
        assert_eq!((r.in_use(), r.editable()), (Some(1), true));
        assert_eq!(w.waiting[CURRENT + 2..], was[CURRENT + 2..], "nothing but which is in use changes");
        w.waiting[4..8].fill(0xFF);
        assert_eq!(rings(&mut w), None);
    }

    #[test]
    fn a_late_answer_is_not_taken_for_another() {
        let p = packet(READ, 0, 0x2D, &[0; 45]);
        let mut r = p.to_vec();
        r[..4].copy_from_slice(&[0x02, 0x04, 0x04, 0x00]);
        r[4..6].copy_from_slice(&READ.to_le_bytes());
        assert!(answers(&r, &p));
        assert!(!answers(&r, &packet(READ, 0, 0x5A, &[0; 45])), "from another place");
        assert!(!answers(&r, &packet(READ, 0, 0x2D, &[0; 12])), "another length");
        assert!(!answers(&r, &packet(WRITE, 0, 0x2D, &[0; 45])));
        assert!(!answers(&r[..10], &p));
    }

    #[test]
    fn colours_made_for_one_set_are_not_given_to_another() {
        let shared: Shared = Default::default();
        let blue = Lights { fixed: [[0, 0, 255]; 24], ..Lights::default() };
        let seen = Rings { set: 1, kept: [true, true, false], ..Rings::default() };
        lock(&shared).seen = Some(seen);
        want(&shared, 0, blue);
        assert_eq!(lock(&shared).wanted, None);
        assert_eq!(lock(&shared).seen, Some(seen));
        want(&shared, 1, blue);
        assert!(lock(&shared).wanted.is_some_and(|w| w.1 == 1));
        lock(&shared).wanted = None;
        pick(&shared, 2);
        assert!(lock(&shared).seen.is_some_and(|r| r.set == 2 && r.changing && r.kept[2] && !r.editable()));
        want(&shared, 2, Lights::default());
        assert_eq!(lock(&shared).wanted, None, "its own lights are not known yet");
        pick(&shared, 7);
        assert_eq!(lock(&shared).choose, Some(2));
    }

    #[test]
    fn an_effect_alone_leaves_the_colours_to_the_bit() {
        // At half, which a round trip would make a little dimmer.
        let was = Lights { fixed: [[0x7E, 0x32, 0]; 24], reactive: [[0, 0x52, 0x48], [0, 0x85, 0x88]], ..Lights::default() };
        let (full, p) = was.vivid();
        let next = Lights { effect: Effect::Fire, ..full }.dimmed_over(p, &was);
        assert_eq!(next, Lights { effect: Effect::Fire, ..was });
        let mut one = full;
        one.fixed[3] = [0, 255, 0];
        let next = one.dimmed_over(p, &was);
        assert!(next.reactive == was.reactive && next.fixed[3] != was.fixed[3]);
        assert_eq!(full.dimmed_over(100, &was), full.dimmed(100));
    }

    #[test]
    fn the_groups_of_a_set_fill_the_block() {
        let mut taken = vec![false; BLOCK];
        for (at, size) in GROUPS {
            for t in &mut taken[at..at + size * SETS] {
                assert!(!std::mem::replace(t, true), "{at:x} over another");
            }
        }
        let left: Vec<usize> = (0..BLOCK).filter(|&i| !taken[i]).collect();
        assert_eq!(left, (0xC..0x14).collect::<Vec<_>>(), "all but what the sets share");
    }

    /// Its button pressed while someone looks; a change made just before goes to its own set.
    #[test]
    fn a_set_changed_on_the_controller_is_followed() {
        struct Button(Fake, Arc<Mutex<Option<u8>>>);
        impl Wire for Button {
            fn ask(&mut self, p: &Packet) -> Option<Vec<u8>> {
                if let Some(set) = self.1.lock().unwrap().take() {
                    self.0.block[CURRENT] = set;
                    self.0.waiting[CURRENT] = set;
                }
                self.0.ask(p)
            }
        }
        let shared: Arc<Shared> = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let button = Arc::new(Mutex::new(None));
        let mut fake = Fake::new(0);
        choose(&mut fake, 1).unwrap();
        choose(&mut fake, 0).unwrap();
        let (theirs, wire) = (shared.clone(), Button(fake, button.clone()));
        let t = std::thread::spawn(move || run(&theirs, wire));
        let wait = |what: &dyn Fn(Rings) -> bool| {
            let until = Instant::now() + Duration::from_secs(8);
            while !lock(&shared).seen.is_some_and(what) {
                assert!(Instant::now() < until, "{:?}", lock(&shared).seen);
                std::thread::sleep(Duration::from_millis(5));
            }
            lock(&shared).seen.unwrap()
        };
        let mut want = wait(&|_| true).lights;
        want.fixed = [[0, 0, 200]; 24];
        lock(&shared).wanted = Some((want, 0, Instant::now()));
        lock(&shared).watched = true;
        *button.lock().unwrap() = Some(1);
        shared.1.notify_one();
        let r = wait(&|r| r.set == 1);
        assert_eq!(r.lights.fixed, [[0x7E, 0x32, 0]; 24], "the other set's are its own");
        *button.lock().unwrap() = Some(0);
        assert_eq!(wait(&|r| r.set == 0).lights, want);
        lock(&shared).close = true;
        shared.1.notify_one();
        t.join().unwrap();
    }
}
