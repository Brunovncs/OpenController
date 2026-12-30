//! "Report a problem": a dialog over the window that gathers what the resident process knows
//! about a controller, lets the user add what they know (the model, what goes wrong, an email),
//! records the buttons they press while it is open, shows the whole report on request and sends
//! it to the website, which emails it to the maintainer. Opened from a controller's Information
//! page, or from the notice a controller gets when it is not on the list.

use crate::art;
use crate::text_field::TextField;
use crate::theme::{Theme, icon as glyph, radius};
use crate::ui::MainView;
use crate::widgets::{Kind, body, button, caption, icon, icon_label_button, strong, title};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, Focusable, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use open_controller_core::binding::{Action, Bindings};
use open_controller_core::i18n::{Lang, Text, fill};
use open_controller_core::ipc::ToTray;
use open_controller_core::keyboard;
use open_controller_core::mapping::{self, HidBytes, RawInput, axis};
use open_controller_core::models;
use open_controller_core::net::NetError;
use open_controller_core::platform::VirtualDriver;
use open_controller_core::rating::{self, Rating};
use open_controller_core::report::{self, Diagnosis, Submission};
use open_controller_core::unlisted::{self, Unlisted};
use open_controller_core::{Driver, PadKey, PadView, Role, Snapshot};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

const MONO: &str = "Consolas";
/// How many of the log's last lines a report carries.
const LOG_LINES: usize = 40;

/// SDL's gamepad buttons, then the ones OpenController adds, by bit.
const BUTTON_NAMES: [&str; 43] = [
    "south (A/✕)",
    "east (B/○)",
    "west (X/□)",
    "north (Y/△)",
    "back",
    "guide",
    "start",
    "left stick",
    "right stick",
    "left shoulder",
    "right shoulder",
    "dpad up",
    "dpad down",
    "dpad left",
    "dpad right",
    "misc1",
    "right paddle 1",
    "left paddle 1",
    "right paddle 2",
    "left paddle 2",
    "touchpad",
    "misc2",
    "misc3",
    "misc4",
    "misc5",
    "misc6",
    "touch left",
    "touch right",
    "touch two fingers",
    "handheld 1",
    "handheld 2",
    "handheld 3",
    "handheld 4",
    "handheld 5",
    "handheld 6",
    "handheld 7",
    "handheld 8",
    "handheld 9",
    "handheld 10",
    "handheld 11",
    "handheld 12",
    "left trigger",
    "right trigger",
];
const AXIS_NAMES: [&str; axis::COUNT] = ["left x", "left y", "right x", "right y", "left trigger", "right trigger"];

#[derive(Clone, PartialEq, Eq)]
pub enum Stage {
    Editing,
    Sending,
    Sent,
    Failed(NetError),
}

pub struct Report {
    pub id: crate::ui::PadId,
    /// Opened from the notice of a controller that is not on the list or has no layout.
    pub unknown: bool,
    pub model: Entity<TextField>,
    pub message: Entity<TextField>,
    pub email: Entity<TextField>,
    pub show_data: bool,
    pub state: Stage,
    pub copied: bool,
    pub bad_email: bool,
    /// Asked once to say what goes wrong, on sending a problem with nothing written.
    pub asked_message: bool,
    /// Asked once to press the buttons that misbehave, on sending with nothing pressed.
    pub asked_press: bool,
    /// The system's name, read away from the interface thread when the dialog opens.
    pub system: Option<String>,
    /// The log's last lines, read with the system's name.
    pub log: Vec<String>,
    /// The controller as it was when the dialog opened, kept should it disconnect.
    pub pad: PadView,
    /// Buttons seen pressed while the dialog is open, and how far each axis went.
    pub seen: u64,
    pub axes: [(i16, i16); axis::COUNT],
    /// Gyro readings seen while the dialog is open, the fastest turn on each axis in radians
    /// per second, and the most the gyro pushed the right stick.
    pub gyro_readings: u32,
    pub gyro_peak: [f32; 3],
    pub aim_peak: u16,
    /// The hardest each pressure-sensitive button was pressed while the dialog is open.
    pub pressure_peak: [u8; mapping::PRESSURE.len()],
    /// For a joystick without a gamepad layout, by its own numbering: the buttons seen pressed,
    /// how far each axis went and each hat's directions.
    pub raw_buttons: u64,
    pub raw_axes: Vec<(i16, i16)>,
    pub raw_hats: Vec<u8>,
    /// The joystick's buttons as last read, and those that went down in one reading, as one press
    /// of a faulty or odd controller does.
    raw_held: u64,
    raw_together: Vec<u64>,
    /// The controller's own HID reports, as the resident process last summed them up.
    pub hid: Option<HidBytes>,
    /// The text as last shown: when, from what, and the timer that shows it again.
    composed: Option<(Instant, (bool, bool, Lang), String)>,
    recompose: Option<Task<()>>,
}

/// How many sets of buttons that went down together a report lists.
const MAX_TOGETHER: usize = 8;

const COMPOSE_EVERY: Duration = Duration::from_millis(250);

impl Report {
    /// Takes in what the controller sends while the dialog is open.
    pub fn observe(&mut self, pad: &PadView) {
        self.seen |= pad.input.buttons;
        for (peak, &v) in self.pressure_peak.iter_mut().zip(pad.input.pressure.iter()) {
            *peak = (*peak).max(v);
        }
        for (r, &v) in self.axes.iter_mut().zip(pad.input.axes.iter()) {
            *r = (r.0.min(v), r.1.max(v));
        }
        if let Some(rate) = pad.gyro {
            self.gyro_readings += 1;
            for (peak, v) in self.gyro_peak.iter_mut().zip(rate) {
                *peak = peak.max(v.abs());
            }
        }
        self.aim_peak = self.aim_peak.max(pad.aim.0.unsigned_abs()).max(pad.aim.1.unsigned_abs());
        if let Some(raw) = &pad.raw {
            self.observe_raw(raw);
        }
    }

    fn observe_raw(&mut self, raw: &RawInput) {
        if raw.hid.is_some() && self.hid != raw.hid {
            self.hid.clone_from(&raw.hid);
        }
        self.raw_buttons |= raw.buttons;
        let down = raw.buttons & !self.raw_held;
        self.raw_held = raw.buttons;
        if down.count_ones() > 1 && self.raw_together.len() < MAX_TOGETHER && !self.raw_together.contains(&down) {
            self.raw_together.push(down);
        }
        for (i, &v) in raw.axes.iter().enumerate() {
            match self.raw_axes.get_mut(i) {
                Some(r) => *r = (r.0.min(v), r.1.max(v)),
                None => self.raw_axes.push((v, v)),
            }
        }
        for (i, &h) in raw.hats.iter().enumerate() {
            match self.raw_hats.get_mut(i) {
                Some(seen) => *seen |= h,
                None => self.raw_hats.push(h),
            }
        }
    }

    /// What arrived, by the gamepad's names, then by the joystick's own numbering. For a
    /// controller with a gamepad mapping (`mapping`), only the joystick's parts the mapping leaves
    /// out: the rest already arrived under their gamepad names.
    fn arrived(&self, mapping: Option<&str>) -> Vec<String> {
        // The triggers' own bits say no more than how far they went, listed below.
        let triggers = mapping::TRIGGER_BUTTONS.map(|(b, _)| usize::from(b));
        let mut out: Vec<String> = (0..BUTTON_NAMES.len())
            .filter(|&b| self.seen & 1 << b != 0 && !triggers.contains(&b))
            .map(|b| BUTTON_NAMES[b].to_string())
            .collect();
        out.extend(self.axes.iter().zip(AXIS_NAMES).filter(|((lo, hi), _)| moved(*lo, *hi)).map(|(_, n)| n.to_string()));
        if turned(self.gyro_peak) {
            out.push("gyro".into());
        }
        out.extend(self.raw_left_out(mapping.map(Parts::of).as_ref()));
        out
    }

    fn raw_left_out(&self, mapped: Option<&Parts>) -> Vec<String> {
        left_out(self.raw_buttons, &self.raw_axes, &self.raw_hats, mapped)
    }
}

/// A joystick's parts that moved, without those `mapped` names.
fn left_out(buttons: u64, axes: &[(i16, i16)], hats: &[u8], mapped: Option<&Parts>) -> Vec<String> {
    let Some(m) = mapped else { return raw_arrived(buttons, axes, hats) };
    let axes: Vec<(i16, i16)> = axes.iter().enumerate().map(|(i, &a)| if m.axes & 1 << i != 0 { (0, 0) } else { a }).collect();
    let hats: Vec<u8> = hats.iter().enumerate().map(|(i, &h)| h & !m.hats.get(i).copied().unwrap_or(0)).collect();
    raw_arrived(buttons & !m.buttons, &axes, &hats)
}

/// The joystick parts a gamepad mapping names (`a:b0,lefttrigger:a2,dpup:h0.1,...`): buttons and
/// axes by bit, and each hat's directions.
#[derive(Debug, Default, PartialEq, Eq)]
struct Parts {
    buttons: u64,
    axes: u64,
    hats: Vec<u8>,
}

impl Parts {
    fn of(mapping: &str) -> Parts {
        let mut p = Parts::default();
        // The GUID and the name come first; `platform:` and the like are not parts.
        for field in mapping.split(',').skip(2) {
            let Some((_, v)) = field.split_once(':') else { continue };
            let v = v.trim_start_matches(['+', '-']).trim_end_matches('~');
            let num = |s: &str| s.parse::<u32>().ok().filter(|&n| n < 64);
            if let Some(n) = v.strip_prefix('b').and_then(num) {
                p.buttons |= 1 << n;
            } else if let Some(n) = v.strip_prefix('a').and_then(num) {
                p.axes |= 1 << n;
            } else if let Some((h, bit)) = v.strip_prefix('h').and_then(|h| h.split_once('.'))
                && let (Ok(h), Ok(bit)) = (h.parse::<usize>(), bit.parse::<u8>())
                && h < mapping::RAW_HATS
            {
                if p.hats.len() <= h {
                    p.hats.resize(h + 1, 0);
                }
                p.hats[h] |= bit;
            }
        }
        p
    }
}

/// A joystick's own parts that moved, in a gamepad mapping's terms: `b0` for its first button,
/// `a1` for its second axis, `h0 up` for its first hat pushed up.
fn raw_arrived(buttons: u64, axes: &[(i16, i16)], hats: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = (0..64).filter(|b| buttons & 1 << b != 0).map(|b| format!("b{b}")).collect();
    out.extend(axes.iter().enumerate().filter(|(_, (lo, hi))| moved(*lo, *hi)).map(|(i, _)| format!("a{i}")));
    for (i, &seen) in hats.iter().enumerate() {
        for (bit, name) in [(1, "up"), (2, "right"), (4, "down"), (8, "left")] {
            if seen & bit != 0 {
                out.push(format!("h{i} {name}"));
            }
        }
    }
    out
}

/// An axis counts as moved once it went past a fifth of its range: stick drift stays below that.
fn moved(lo: i16, hi: i16) -> bool {
    i32::from(hi) - i32::from(lo) > 13_000
}

/// The gyro counts as turned past 20 °/s on any axis: a hand holding still stays well below.
fn turned(peak: [f32; 3]) -> bool {
    peak.iter().any(|v| v.to_degrees() > 20.)
}

fn rating_label(text: &Text, r: Rating) -> &'static str {
    match r {
        Rating::Verified => text.rating_verified,
        Rating::Compatible => text.rating_compatible,
        Rating::Caveats => text.rating_caveats,
        Rating::Unsupported => text.rating_unsupported,
        Rating::Unknown => text.rating_unknown,
    }
}

pub fn rating_hint(text: &Text, r: Rating) -> &'static str {
    match r {
        Rating::Verified => text.rating_verified_hint,
        Rating::Compatible => text.rating_compatible_hint,
        Rating::Caveats => text.rating_caveats_hint,
        Rating::Unsupported => text.rating_unsupported_hint,
        Rating::Unknown => text.rating_unknown_hint,
    }
}

/// The grade of its model, layout or not: a known model whose layout SDL lacks or its owner set
/// aside is still on the list.
pub fn rating_of(pad: &PadView) -> Rating {
    rating::rating(pad.vendor, pad.product, pad.family, pad.hint)
}

/// Without a button layout now, and not for being a model that cannot work.
pub fn needs_layout(pad: &PadView) -> bool {
    pad.role == Role::Unmapped && rating_of(pad) != Rating::Unsupported
}

/// The grade as a chip: green verified, the accent for compatible, amber for a note, red for not
/// supported, grey for unknown.
pub fn rating_chip(text: &Text, pad: &PadView, t: &Theme) -> gpui::Div {
    let r = rating_of(pad);
    let (fg, glyph) = match r {
        Rating::Verified => (t.success, glyph::CHECK),
        Rating::Compatible => (t.accent, glyph::CHECK),
        Rating::Caveats => (t.caution, glyph::INFO),
        Rating::Unsupported => (t.critical, glyph::WARNING),
        Rating::Unknown => (t.text2, glyph::INFO),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(22.))
        .px(px(8.))
        .rounded(px(radius::CHIP))
        .bg(fg.opacity(0.14))
        .child(icon(glyph, 12., fg))
        .child(caption(rating_label(text, r), fg).font_weight(FontWeight::SEMIBOLD))
}

/// What makes the virtual controllers and what hides the originals here, by their names.
fn driver_names(bus: VirtualDriver) -> (&'static str, &'static str) {
    if cfg!(windows) {
        (if bus == VirtualDriver::Viiper { "VIIPER" } else { "ViGEmBus" }, "HidHide")
    } else if cfg!(target_os = "linux") {
        ("uinput", "evdev grab")
    } else {
        ("virtual controllers", "hiding")
    }
}

/// What SDL left empty, as the report says it.
fn or_none(s: &str) -> &str {
    if s.is_empty() { "none" } else { s }
}

fn driver(d: &Driver) -> String {
    match d {
        Driver::Ready { version } => format!("ready {}", version.as_deref().unwrap_or("")).trim().to_string(),
        Driver::Missing => "missing".into(),
        Driver::Failed(e) => format!("failed: {e}"),
        Driver::Unsupported => "not used here".into(),
        Driver::NoKernelSupport => "no uinput in this kernel".into(),
    }
}

/// What each button does, so a button made into another is not taken for a broken one:
/// "south (A/✕) → Xbox B, left paddle 1 → Ctrl+C".
fn assignments(bindings: &Bindings) -> String {
    if bindings.is_empty() {
        return "none".into();
    }
    let one = |(&b, a): (&u8, &Action)| {
        let name = BUTTON_NAMES.get(usize::from(b)).copied().unwrap_or("?");
        let does = match a {
            Action::Xbox(x) => format!("Xbox {}", x.label()),
            Action::Combo(b) => format!("Xbox {b}"),
            Action::Keys(c) => keyboard::chord_names(*c).join("+"),
            Action::Macro(steps) => format!("macro of {} steps", steps.len()),
            Action::Off => "nothing".into(),
            Action::Repeat(b) => format!("Xbox {b}, repeated"),
            Action::NextProfile => "next profile".into(),
            Action::PreviousProfile => "previous profile".into(),
        };
        format!("{name} → {does}")
    };
    bindings.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// The report's text, in English: it is read by the maintainer, not translated.
/// Each kind of report the controller sent: how it looks at rest, then every byte that moved,
/// the bits that changed and the values it went between.
fn hid_lines(h: &HidBytes) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(d) = &h.device {
        let listed = match open_controller_core::models::model(d.vendor, d.product) {
            Some(m) => format!("on the list as {}", m.name()),
            None => "not on the list".to_string(),
        };
        out.push(format!(
            "Read from the HID device itself, which macOS hides behind Apple's ids: {:04x}:{:04x} \"{}\", {listed}",
            d.vendor, d.product, d.name
        ));
        let bytes: Vec<String> = d.descriptor.iter().map(|b| format!("{b:02x}")).collect();
        out.push(format!("Descriptor, {} bytes: {}", d.descriptor.len(), bytes.join(" ")));
    }
    for r in &h.reports {
        let rest: Vec<String> = r.first.iter().map(|b| format!("{b:02x}")).collect();
        let on = r.source.map(|s| format!(" on interface {} (usage page {:04x})", s.interface, s.usage_page)).unwrap_or_default();
        out.push(format!("Report {:02x}{on}, {} bytes, {} received. At rest: {}", r.id, r.first.len(), r.received, rest.join(" ")));
        let moved: Vec<String> = (0..r.first.len())
            .filter(|&i| r.flipped[i] != 0)
            .map(|i| format!("byte {i} {} to {} (bits {:02x})", r.low[i], r.high[i], r.flipped[i]))
            .collect();
        out.push(format!("Moved: {}", if moved.is_empty() { "nothing".to_string() } else { moved.join(", ") }));
    }
    out
}

/// What the profile asks of a controller's light, who sets it and what was last sent.
fn light_lines(l: &report::LightFacts) -> Vec<String> {
    let sent = match l.last {
        Some([r, g, b]) => format!(
            "last sent #{r:02x}{g:02x}{b:02x} · the first {} after it arrived · {} sent",
            l.first_after_ms.map_or("at an unknown time".to_string(), |ms| format!("{:.1}s", ms as f32 / 1000.0)),
            l.sent
        ),
        None => "nothing sent yet".to_string(),
    };
    vec![
        format!("Profile asks for: {} · brightness {}", l.wanted, l.brightness),
        format!("Set by: {} · {sent}", if l.ours { "OpenController" } else { "the game, as the controller is left native" }),
    ]
}

/// What games asked of the controller's rumble, and the effects on its triggers.
fn rumble_lines(r: &report::RumbleFacts) -> Vec<String> {
    let mut out = vec![match r.last {
        _ if !r.ours => "From games: not through OpenController, no virtual controller".to_string(),
        Some((large, small)) => format!(
            "From games: passed on {} times since it arrived · the last {:.1}s ago, large motor {large}, small motor {small} of 255",
            r.times,
            r.last_ago_ms.unwrap_or_default() as f32 / 1000.0
        ),
        None => "From games: none asked for since it arrived".to_string(),
    }];
    if r.ours && r.strength != 100 {
        out.push(format!("Strength: {} %", r.strength));
    }
    if let Some(t) = &r.triggers {
        out.push(format!("Effects on the triggers: {t}"));
    }
    out
}

/// The programs that read controllers too, and those HidHide lets see hidden ones.
fn program_lines(running: &[String], allowed: Option<&[String]>) -> Vec<String> {
    let list = |l: &[String]| if l.is_empty() { "none".to_string() } else { l.join(", ") };
    let mut out = vec![format!("Running that read controllers: {}", list(running))];
    if let Some(a) = allowed {
        out.push(format!("Let past HidHide: {}", list(a)));
    }
    out
}

/// Whether the first screen leaves the controller out, by the eye on its tile: not to be read as
/// hidden from games.
fn hidden_in_window(pad: &PadView, unlisted: &Unlisted) -> &'static str {
    match unlisted.has(pad) {
        false => "no",
        true if unlisted::starts_off(pad) => "yes, as it starts",
        true => "yes, by the user",
    }
}

/// The controllers connected besides the one reported: the one with the problem is sometimes
/// another, and a second listing of the same one shows here. By their model: a name given in the
/// window can be a person's.
fn other_lines(pads: &[PadView], reported: PadKey, unlisted: &Unlisted) -> Vec<String> {
    let lines: Vec<String> = pads
        .iter()
        .filter(|p| p.key != reported)
        .map(|p| {
            let model = models::lookup(p.vendor, p.product).map(|row| row.3);
            let name = model.unwrap_or(if p.profiles.name.is_some() { "renamed by the user" } else { &p.name });
            format!(
                "{:04x}:{:04x} \"{name}\" · role: {:?} · links: {:?} · hidden from games: {} · hidden in the window: {}",
                p.vendor,
                p.product,
                p.role,
                p.links,
                if p.hidden { "yes" } else { "no" },
                hidden_in_window(p, unlisted)
            )
        })
        .collect();
    if lines.is_empty() { vec!["none".into()] } else { lines }
}

pub fn compose(r: &Report, diagnosis: Option<&Diagnosis>, snapshot: &Snapshot, unlisted: &Unlisted, lang: &str) -> String {
    let p = &r.pad;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "OpenController {} · {} · SDL {} · window in {lang}",
        env!("CARGO_PKG_VERSION"),
        r.system.as_deref().unwrap_or("system unknown"),
        snapshot.sdl_version
    );
    let why = match r.unknown {
        true if rating_of(p) == Rating::Unknown => "controller not on the list",
        true => "controller on the list, without a button layout",
        false => "problem reported by the user",
    };
    let _ = writeln!(s, "Why: {why}");
    let _ = writeln!(s, "\n== As OpenController sees it");
    let _ = writeln!(s, "Name: {}", p.name);
    if let Some(m) = &p.profiles.model {
        let _ = writeln!(s, "Model chosen in the window: {m}");
    }
    let _ = writeln!(s, "USB id: {:04x}:{:04x}", p.vendor, p.product);
    let _ = writeln!(s, "Family: {:?} · form: {:?} · drawn as: {} · rating: {:?}", p.family, p.form, art::look(p).key(), rating_of(p));
    let _ = writeln!(s, "Role: {:?} · links: {:?} · power: {:?} · hidden: {}", p.role, p.links, p.power, p.hidden);
    let _ = writeln!(s, "Hidden in the window: {}", hidden_in_window(p, unlisted));
    if p.own_mapping {
        let _ = writeln!(s, "Buttons: through a mapping its owner made in the window");
    }
    let _ = writeln!(s, "Extra buttons: {:?} · hint: {:?}", p.extras, p.hint);
    let _ = writeln!(s, "Features: {:?}", p.features);
    if let Some(r) = &p.rings {
        let _ = writeln!(
            s,
            "Stick lights: {:?} · last change {} · its own profile in use: {}, filled: {:?}",
            r.lights.effect,
            if r.refused { "refused" } else { "fine" },
            r.in_use().map_or("none".to_string(), |s| (s + 1).to_string()),
            (1..).zip(r.kept).filter(|k| k.1).map(|k| k.0).collect::<Vec<u8>>()
        );
    }
    let pr = p.profile();
    match p.role {
        // Nothing of a profile reaches games: they read the device itself.
        Role::Unmapped | Role::KeptNative | Role::Native { .. } => {
            let _ = writeln!(s, "Games see it as: the device itself, no virtual controller");
        }
        _ => {
            let _ = writeln!(
                s,
                "Games see it as: {:?} · sticks: {:?} · pressure: {:?} · gyro tilt from the accelerometer: {}",
                p.profiles.output, pr.sticks, pr.pressure, pr.gyro.tilt
            );
        }
    }
    if p.store.is_some() {
        let _ = writeln!(s, "Assignments of the profile in use: {}", assignments(&pr.bindings));
    }
    if let Some(profile) = diagnosis.and_then(|d| d.profile.as_ref()) {
        let _ = writeln!(s, "Profile in use: {profile}");
    }
    let (bus, hider) = driver_names(snapshot.bus);
    let _ = writeln!(
        s,
        "Drivers: {bus} {} · {hider} {} · hiding {}",
        driver(&snapshot.vigem),
        driver(&snapshot.hidhide),
        if snapshot.hiding { "on" } else { "off" }
    );
    match diagnosis {
        Some(d) => {
            let f = &d.facts;
            let _ = writeln!(s, "\n== As SDL sees it");
            let _ = writeln!(s, "Joystick name: {}", f.joystick_name);
            if let Some(n) = &f.gamepad_name {
                let _ = writeln!(s, "Gamepad name: {n}");
            }
            let _ = writeln!(s, "Ids: {:04x}:{:04x} · version {:04x} · firmware {:04x}", f.vendor, f.product, f.version, f.firmware);
            let _ = writeln!(s, "GUID: {}", f.guid);
            let _ = writeln!(s, "Path: {}", f.path);
            let gamepad = if f.gamepad_type.is_empty() {
                "no gamepad mapping".to_string()
            } else {
                format!("{} (real {})", f.gamepad_type, or_none(&f.real_type))
            };
            let _ = writeln!(
                s,
                "Type: {gamepad} · joystick type: {} · connection: {}",
                or_none(&f.joystick_type),
                if f.connection.is_empty() { "unknown" } else { &f.connection }
            );
            let _ =
                writeln!(s, "Axes {} · buttons {} · hats {} · balls {} · touchpads {}", f.axes, f.buttons, f.hats, f.balls, f.touchpads);
            let _ = writeln!(s, "Sensors: {} · capabilities: {}", or_none(&f.sensors.join(", ")), or_none(&f.capabilities.join(", ")));
            let _ = writeln!(s, "Mapping: {}", f.mapping.as_deref().unwrap_or("none"));
            if !f.devices.is_empty() {
                let _ = writeln!(s, "\n== Device tree, from the controller up");
                for line in &f.devices {
                    let _ = writeln!(s, "{line}");
                }
            }
            if !f.nodes.is_empty() {
                let _ = writeln!(s, "\n== Device nodes (hiding closes them to games)");
                for line in &f.nodes {
                    let _ = writeln!(s, "{line}");
                }
            }
            if !f.xinput_devices.is_empty() {
                let _ = writeln!(s, "\n== Devices XInput's drivers run (this controller is one of them)");
                for line in &f.xinput_devices {
                    let _ = writeln!(s, "{line}");
                }
            }
        }
        None => {
            let _ = writeln!(s, "\n(The resident process gave no details: the controller had left, or the window ran without it.)");
        }
    }
    let _ = writeln!(s, "\n== Input while this report was open");
    let mapping = diagnosis.and_then(|d| d.facts.mapping.as_deref()).filter(|_| p.role != Role::Unmapped);
    let arrived = r.arrived(mapping);
    let unread = p.role == Role::Unmapped && p.raw.is_none();
    let nothing = if unread { "not read: SDL has no gamepad mapping for it and could not open it" } else { "nothing" };
    let _ = writeln!(s, "{}", if arrived.is_empty() { nothing.to_string() } else { arrived.join(", ") });
    for ((lo, hi), name) in r.axes.iter().zip(AXIS_NAMES) {
        if lo != hi {
            let _ = writeln!(s, "{name}: {lo} to {hi}");
        }
    }
    if let Some(m) = mapping.filter(|_| p.raw.is_some()) {
        let all = raw_arrived(r.raw_buttons, &r.raw_axes, &r.raw_hats);
        let left_out = r.raw_left_out(Some(&Parts::of(m)));
        let _ = writeln!(s, "By the joystick's own numbering: {}", if all.is_empty() { "nothing".to_string() } else { all.join(", ") });
        let _ = writeln!(
            s,
            "Of those, left out of its mapping: {}",
            if left_out.is_empty() { "none".to_string() } else { left_out.join(", ") }
        );
    } else if p.raw.is_some() {
        let _ = writeln!(s, "By the joystick's own numbering, as a mapping names it:");
        for (i, (lo, hi)) in r.raw_axes.iter().enumerate() {
            let _ = writeln!(s, "a{i}: {lo} to {hi}");
        }
        for (i, seen) in r.raw_hats.iter().enumerate() {
            let _ = writeln!(s, "h{i}: directions seen {seen:#06b} (up 1, right 2, down 4, left 8)");
        }
    }
    if !r.raw_together.is_empty() {
        let sets: Vec<String> = r.raw_together.iter().map(|&b| raw_arrived(b, &[], &[]).join(" + ")).collect();
        let _ = writeln!(s, "Went down at the same moment: {}", sets.join(", "));
    }
    if p.features.pressure {
        let peaks: Vec<String> =
            mapping::PRESSURE.iter().zip(r.pressure_peak).map(|(&b, v)| format!("{} {v}", BUTTON_NAMES[b as usize])).collect();
        let _ = writeln!(s, "Hardest press (0 to 255): {}", peaks.join(", "));
    }
    if let Some(h) = r.hid.as_ref().filter(|h| !h.reports.is_empty() || h.device.is_some()) {
        let _ = writeln!(
            s,
            "
== The controller's own reports while this report was open"
        );
        for line in hid_lines(h) {
            let _ = writeln!(s, "{line}");
        }
    }
    let gyro = diagnosis.and_then(|d| d.gyro.as_ref());
    if gyro.is_some() || r.gyro_readings > 0 {
        let _ = writeln!(s, "\n== Gyro");
        if let Some(g) = gyro {
            let yes = |b: bool| if b { "yes" } else { "no" };
            let _ = writeln!(s, "Mode: {} · reports asked for: {} · on in SDL: {}", g.mode, yes(g.wanted), yes(g.enabled));
            if let Some(e) = &g.error {
                let _ = writeln!(s, "Turning its reports on failed: {e}");
            }
            if let Some(o) = &g.output {
                let _ = writeln!(s, "Virtual controller: {o}");
            }
            if let Some(x) = &g.sixaxis {
                let _ = writeln!(s, "DualShock 3 motion: {x}");
            }
            if let Some(x) = &g.air_mouse {
                let _ = writeln!(s, "Flydigi air mouse: {x}");
            }
        }
        let _ = writeln!(s, "{}", gyro_seen(r.gyro_readings, r.gyro_peak, r.aim_peak));
    }
    if let Some(l) = diagnosis.and_then(|d| d.light.as_ref()) {
        let _ = writeln!(s, "\n== Light");
        for line in light_lines(l) {
            let _ = writeln!(s, "{line}");
        }
    }
    if let Some(r) = diagnosis.and_then(|d| d.rumble.as_ref()) {
        let _ = writeln!(s, "\n== Rumble");
        for line in rumble_lines(r) {
            let _ = writeln!(s, "{line}");
        }
    }
    let _ = writeln!(s, "\n== Other controllers connected");
    for line in other_lines(&snapshot.pads, r.id.key, unlisted) {
        let _ = writeln!(s, "{line}");
    }
    if let Some(d) = diagnosis {
        let _ = writeln!(s, "\n== Other programs");
        for line in program_lines(&d.programs, d.hidhide_allowed.as_deref()) {
            let _ = writeln!(s, "{line}");
        }
    }
    if let Some(d) = diagnosis.filter(|d| !d.log.is_empty()) {
        let _ = writeln!(s, "\n== Controllers coming and going");
        for line in &d.log {
            let _ = writeln!(s, "{line}");
        }
    }
    if !r.log.is_empty() {
        let _ = writeln!(s, "\n== Log");
        for line in &r.log {
            let _ = writeln!(s, "{line}");
        }
    }
    // Cut between characters: a name in the log may take more than one byte per letter.
    let mut end = report::MAX_LEN.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s
}

/// What the gyro sent while the dialog was open: readings that are all zero mean a controller
/// that answers for a gyro without reporting its motion.
fn gyro_seen(readings: u32, peak: [f32; 3], aim: u16) -> String {
    if readings == 0 {
        return "While this report was open: no readings".into();
    }
    let [pitch, yaw, roll] = peak.map(|v| v.to_degrees().round());
    let zero = if peak == [0.; 3] { ", all zero" } else { "" };
    format!(
        "While this report was open: {readings} readings{zero} · fastest turn: pitch {pitch} °/s, yaw {yaw} °/s, roll {roll} °/s · right stick pushed up to {aim}"
    )
}

fn plausible_email(e: &str) -> bool {
    let Some((user, host)) = e.split_once('@') else { return false };
    !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !e.contains(char::is_whitespace)
}

impl MainView {
    pub fn open_report(&mut self, key: PadKey, unknown: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        let text = self.model.read(cx).text();
        let model = cx.new(|cx| TextField::new(cx, false, 120).placeholder(text.report_model_placeholder));
        let message = cx.new(|cx| TextField::new(cx, true, 3000).placeholder(text.report_message_placeholder));
        let email = cx.new(|cx| TextField::new(cx, false, 200).placeholder("email@example.com"));
        model.focus_handle(cx).focus(window, cx);
        self.report = Some(Report {
            id: crate::ui::PadId::of(&pad),
            unknown,
            model,
            message,
            email,
            show_data: false,
            state: Stage::Editing,
            copied: false,
            bad_email: false,
            asked_message: false,
            asked_press: false,
            system: None,
            log: Vec::new(),
            pad,
            seen: 0,
            axes: [(0, 0); axis::COUNT],
            gyro_readings: 0,
            gyro_peak: [0.; 3],
            aim_peak: 0,
            pressure_peak: [0; mapping::PRESSURE.len()],
            raw_buttons: 0,
            raw_axes: Vec::new(),
            raw_hats: Vec::new(),
            raw_held: 0,
            raw_together: Vec::new(),
            hid: None,
            composed: None,
            recompose: None,
        });
        if let Some(r) = self.report.as_mut() {
            // Resting triggers sit at 0 and sticks near it: the range starts where they are.
            for (a, &v) in r.axes.iter_mut().zip(r.pad.input.axes.iter()) {
                *a = (v, v);
            }
            if let Some(raw) = r.pad.raw.clone() {
                r.observe_raw(&raw);
            }
        }
        self.model.update(cx, |m, _| m.diagnosis = None);
        self.send(ToTray::Diagnose(key), cx);
        self.send(ToTray::RawInput(Some(key)), cx);
        cx.spawn(async move |this, cx| {
            let (system, log) = cx
                .background_executor()
                .spawn(async { (report::system(), open_controller_core::log::tail(&open_controller_core::paths::data_dir(), LOG_LINES)) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(r) = this.report.as_mut() {
                    r.system = Some(system);
                    r.log = log.iter().map(|l| report::scrub(l)).collect();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn close_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.report.as_ref().is_some_and(|r| r.state == Stage::Sending) {
            return;
        }
        self.report = None;
        self.send(ToTray::RawInput(None), cx);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// The gamepad mapping of the controller a report is on, once the resident process told it;
    /// `None` for a joystick without one, whose parts all go by its own numbering.
    fn mapping_of(&self, key: PadKey, pad: &PadView, cx: &Context<Self>) -> Option<String> {
        let m = self.model.read(cx);
        let d = m.diagnosis.as_ref().filter(|(k, _)| *k == key).and_then(|(_, d)| d.as_deref())?;
        d.facts.mapping.clone().filter(|_| pad.role != Role::Unmapped)
    }

    pub(crate) fn report_text(&self, cx: &Context<Self>) -> String {
        let Some(r) = &self.report else { return String::new() };
        let m = self.model.read(cx);
        let d = m.diagnosis.as_ref().filter(|(k, _)| *k == r.id.key).and_then(|(_, d)| d.as_deref());
        compose(r, d, &m.snapshot, &m.unlisted, m.lang().name())
    }

    fn send_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let report_text = self.report_text(cx);
        let mapping = self.report.as_ref().and_then(|r| self.mapping_of(r.id.key, &r.pad, cx));
        let Some(r) = self.report.as_mut() else { return };
        let email = r.email.read(cx).text().trim().to_string();
        r.bad_email = !email.is_empty() && !plausible_email(&email);
        if r.bad_email || r.state == Stage::Sending {
            cx.notify();
            return;
        }
        // A problem with no word on what it is leaves the maintainer guessing from the details:
        // asked for once, and sent as it is on the second try.
        if !r.unknown && !r.asked_message && r.message.read(cx).text().trim().is_empty() {
            r.asked_message = true;
            r.message.focus_handle(cx).focus(window, cx);
            cx.notify();
            return;
        }
        // Without a press the report cannot tell a button that sends nothing from one the app
        // ignores: asked for once, and sent as it is on the second try.
        let readable = !(r.pad.role == Role::Unmapped && r.pad.raw.is_none());
        if readable && !r.asked_press && r.arrived(mapping.as_deref()).is_empty() {
            r.asked_press = true;
            cx.notify();
            return;
        }
        let submission = Submission {
            source: "app",
            version: env!("CARGO_PKG_VERSION").to_string(),
            system: r.system.clone().unwrap_or_default(),
            lang: format!("{:?}", self.model.read(cx).lang()).to_lowercase(),
            controller: format!("{} ({:04x}:{:04x})", r.pad.name, r.pad.vendor, r.pad.product),
            model: r.model.read(cx).text().trim().to_string(),
            message: r.message.read(cx).text().trim().to_string(),
            email,
            report: report_text,
        };
        r.state = Stage::Sending;
        let demo = self.model.read(cx).demo && std::env::var_os("OPEN_CONTROLLER_REPORT_URL").is_none();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = if demo {
                // The demo's controllers are made up: nothing is sent unless a test address is set.
                cx.background_executor().timer(std::time::Duration::from_millis(700)).await;
                Ok(())
            } else {
                cx.background_executor().spawn(async move { report::send(&submission) }).await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(r) = this.report.as_mut() {
                    r.state = match result {
                        Ok(()) => Stage::Sent,
                        Err(e) => Stage::Failed(e),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The report's text while it is shown. Snapshots come many times a second as buttons are
    /// pressed, so it is made again at most a few times a second, or at once when what the
    /// resident process or the system said arrives.
    fn shown_text(&mut self, cx: &mut Context<Self>) -> String {
        let Some(r) = &self.report else { return String::new() };
        let m = self.model.read(cx);
        let inputs = (m.diagnosis.as_ref().is_some_and(|(k, _)| *k == r.id.key), r.system.is_some(), m.lang());
        let now = Instant::now();
        let kept = r.composed.as_ref().filter(|(at, was, _)| *was == inputs && now < *at + COMPOSE_EVERY);
        if let Some((at, _, text)) = kept {
            let (due, text) = (*at + COMPOSE_EVERY, text.clone());
            // What changed meanwhile shows when the time is up, even if nothing else is drawn.
            if r.recompose.is_none() {
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(due - now).await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(r) = this.report.as_mut() {
                            r.recompose = None;
                        }
                        cx.notify();
                    });
                });
                if let Some(r) = self.report.as_mut() {
                    r.recompose = Some(task);
                }
            }
            return text;
        }
        let text = self.report_text(cx);
        if let Some(r) = self.report.as_mut() {
            r.composed = Some((now, inputs, text.clone()));
        }
        text
    }

    pub fn render_report(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Only while it is shown: the copy and the send each make their own.
        let report_text = if self.report.as_ref().is_some_and(|r| r.show_data) { Some(self.shown_text(cx)) } else { None };
        let r = self.report.as_ref()?;
        let t = self.theme;
        let m = self.model.read(cx);
        let text = m.text();
        let waiting = !m.diagnosis.as_ref().is_some_and(|(k, _)| *k == r.id.key);
        let gone = m.diagnosis.as_ref().is_some_and(|(k, d)| *k == r.id.key && d.is_none()) && m.connected();

        let label = |s: &'static str, optional: bool| {
            div()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .child(strong(s, t.text))
                .when(optional, |d| d.child(caption(text.report_optional, t.text3)))
        };
        let field = |l: AnyElement, f: AnyElement| div().flex().flex_col().gap(px(6.)).child(l).child(f);

        let content: AnyElement = match &r.state {
            Stage::Sent => div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(icon(glyph::CHECK, 20., t.success))
                        .child(title(text.report_sent_title, t.text)),
                )
                .child(body(text.report_sent_body, t.text2))
                .child(
                    div().flex().justify_end().pt(px(8.)).child(
                        button("report-close", text.report_close, Kind::Primary, &t)
                            .on_click(cx.listener(|this, _, w, cx| this.close_report(w, cx))),
                    ),
                )
                .into_any_element(),
            state => {
                let sending = *state == Stage::Sending;
                let arrived = r.arrived(self.mapping_of(r.id.key, &r.pad, cx).as_deref());
                let arrived_text = if arrived.is_empty() { text.report_nothing_pressed.to_string() } else { arrived.join(", ") };
                let failure = match state {
                    Stage::Failed(NetError::RateLimited) => Some(text.report_rate.to_string()),
                    Stage::Failed(e) => Some(fill(text.report_failed, e.message(text))),
                    _ => None,
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(title(if r.unknown { text.report_title_unknown } else { text.report_title }, t.text))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(body(r.pad.name.clone(), t.text))
                            .child(caption(format!("{:04X}:{:04X}", r.pad.vendor, r.pad.product), t.text3)),
                    )
                    .child(body(text.report_intro, t.text2))
                    .when(gone, |d| d.child(body(text.report_gone, t.caution)))
                    .child(field(label(text.report_model, true).into_any_element(), r.model.clone().into_any_element()))
                    .child(field(
                        label(text.report_message, r.unknown).into_any_element(),
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(r.message.clone())
                            .when(r.asked_message && r.message.read(cx).text().trim().is_empty(), |d| {
                                d.child(caption(text.report_message_empty, t.caution))
                            })
                            .into_any_element(),
                    ))
                    .child(field(
                        label(text.report_email, true).into_any_element(),
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(r.email.clone())
                            .when(r.bad_email, |d| d.child(caption(text.report_bad_email, t.critical)))
                            .into_any_element(),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .px(px(12.))
                            .py(px(10.))
                            .rounded(px(radius::CONTROL))
                            .bg(t.accent_soft)
                            .child(
                                div().flex().items_start().gap(px(8.)).child(icon(glyph::BUTTONS, 14., t.accent).mt(px(3.))).child(
                                    body(if r.pad.features.motion { text.report_press_gyro } else { text.report_press }, t.text)
                                        .flex_1()
                                        .min_w(px(0.)),
                                ),
                            )
                            .child(caption(fill(text.report_pressed, arrived_text), t.text2))
                            .when(r.asked_press && arrived.is_empty(), |d| d.child(caption(text.report_press_empty, t.caution))),
                    )
                    .child(
                        div()
                            .id("report-toggle")
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .child(icon(if r.show_data { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 14., t.accent))
                            .child(body(if r.show_data { text.report_hide } else { text.report_show }, t.accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(r) = this.report.as_mut() {
                                    r.show_data = !r.show_data;
                                }
                                cx.notify();
                            })),
                    )
                    .when(r.show_data, |d| {
                        d.child(
                            div()
                                .id("report-data")
                                .max_h(px(220.))
                                .overflow_y_scroll()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded(px(radius::CONTROL))
                                .bg(t.base)
                                .border_1()
                                .border_color(t.stroke)
                                .font_family(MONO)
                                .text_size(px(11.5))
                                .line_height(px(16.))
                                .text_color(t.text2)
                                .child(if waiting { text.report_reading.to_string() } else { report_text.clone().unwrap_or_default() }),
                        )
                    })
                    .when_some(failure, |d, f| d.child(body(f, t.critical)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .pt(px(4.))
                            .child(
                                (if r.copied {
                                    icon_label_button("report-copy", glyph::CHECK, text.report_copied, Kind::Subtle, &t)
                                } else {
                                    button("report-copy", text.report_copy, Kind::Subtle, &t)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let data = this.report_text(cx);
                                    cx.write_to_clipboard(ClipboardItem::new_string(data));
                                    if let Some(r) = this.report.as_mut() {
                                        r.copied = true;
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(
                                        button("report-cancel", text.report_cancel, Kind::Standard, &t)
                                            .on_click(cx.listener(|this, _, w, cx| this.close_report(w, cx))),
                                    )
                                    .child(
                                        button(
                                            "report-send",
                                            if sending { text.report_sending } else { text.report_send },
                                            Kind::Primary,
                                            &t,
                                        )
                                        .when(sending || waiting, |b| b.opacity(0.6).cursor_default())
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            if !waiting {
                                                this.send_report(w, cx);
                                            }
                                        })),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
        };

        let dialog = div()
            .id("report-dialog")
            .role(gpui::Role::Dialog)
            .aria_label(if r.unknown { text.report_title_unknown } else { text.report_title })
            // Escape closes it and Tab stays in it, wherever in it the focus is.
            .key_context(crate::ui::REPORT)
            .track_focus(&self.scopes.report)
            .on_action(cx.listener(|this, _: &crate::ui::Cancel, window, cx| this.close_report(window, cx)))
            .on_action(
                cx.listener(|this, _: &crate::ui::FocusNext, window, cx| crate::ui::focus_within(&this.scopes.report, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &crate::ui::FocusPrev, window, cx| crate::ui::focus_within(&this.scopes.report, true, window, cx)),
            )
            .w_full()
            .max_w(px(560.))
            .max_h_full()
            .overflow_y_scroll()
            .p(px(24.))
            .rounded(px(radius::TILE))
            .bg(t.layer)
            .border_1()
            .border_color(t.stroke_strong)
            .shadow_lg()
            .child(content);
        let scrim = div()
            .id("report-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .bg(gpui::black().opacity(0.45))
            .occlude()
            .child(crate::motion::pop(dialog, "report-pop"));
        Some(crate::motion::fade(scrim, "report-fade").into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_lines_show_the_report_at_rest_and_what_moved() {
        let mut h = HidBytes::default();
        h.feed(&[0x04, 0xFE, 0x00, 0x00]);
        h.feed(&[0x04, 0xFE, 0x30, 0x00]);
        assert_eq!(
            hid_lines(&h),
            vec!["Report 04, 4 bytes, 2 received. At rest: 04 fe 00 00".to_string(), "Moved: byte 2 0 to 48 (bits 30)".into()]
        );
        // A receiver read on two interfaces says which each report came on.
        let mut h = HidBytes::default();
        let source = Some(open_controller_core::mapping::HidSource { interface: 2, usage_page: 0xFFA0 });
        h.feed_from(source, &[0x04, 0xFE]);
        assert_eq!(hid_lines(&h)[0], "Report 04 on interface 2 (usage page ffa0), 2 bytes, 1 received. At rest: 04 fe");
        // Behind Apple's stand-in ids on macOS, the device itself comes first, as ingest.py reads it.
        let h = HidBytes {
            device: Some(open_controller_core::mapping::HidDevice {
                vendor: 0x0079,
                product: 0x0006,
                name: "USB Joystick".into(),
                descriptor: vec![0x05, 0x01, 0x09, 0x04],
            }),
            ..Default::default()
        };
        let lines = hid_lines(&h);
        assert!(lines[0].starts_with(
            "Read from the HID device itself, which macOS hides behind Apple's ids: 0079:0006 \"USB Joystick\", on the list as "
        ));
        assert_eq!(lines[1], "Descriptor, 4 bytes: 05 01 09 04");
    }

    #[test]
    fn light_and_program_lines() {
        let l = report::LightFacts {
            wanted: "Color([120, 255, 0])".into(),
            brightness: 100,
            ours: true,
            last: Some([120, 255, 0]),
            first_after_ms: Some(420),
            sent: 3,
        };
        assert_eq!(
            light_lines(&l),
            vec![
                "Profile asks for: Color([120, 255, 0]) · brightness 100".to_string(),
                "Set by: OpenController · last sent #78ff00 · the first 0.4s after it arrived · 3 sent".into(),
            ]
        );
        let l = report::LightFacts { ours: false, last: None, ..l };
        assert_eq!(light_lines(&l)[1], "Set by: the game, as the controller is left native · nothing sent yet");
        let steam = vec!["steam.exe".to_string()];
        assert_eq!(
            program_lines(&steam, Some(&["open-controller.exe".to_string()])),
            vec!["Running that read controllers: steam.exe".to_string(), "Let past HidHide: open-controller.exe".into()]
        );
        assert_eq!(program_lines(&[], None), vec!["Running that read controllers: none".to_string()]);
    }

    #[test]
    fn rumble_section_tells_a_silent_game_from_a_controller_that_does_not_shake() {
        let r = report::RumbleFacts {
            ours: true,
            times: 3,
            last: Some((200, 80)),
            last_ago_ms: Some(1500),
            strength: 100,
            triggers: Some("none".into()),
        };
        assert_eq!(
            rumble_lines(&r),
            vec![
                "From games: passed on 3 times since it arrived · the last 1.5s ago, large motor 200, small motor 80 of 255".to_string(),
                "Effects on the triggers: none".into(),
            ]
        );
        let weak = report::RumbleFacts { strength: 0, ..r.clone() };
        assert_eq!(rumble_lines(&weak)[1], "Strength: 0 %");
        let none = report::RumbleFacts { ours: true, strength: 100, ..Default::default() };
        assert_eq!(rumble_lines(&none), vec!["From games: none asked for since it arrived".to_string()]);
        let native = report::RumbleFacts { ours: false, ..r };
        assert_eq!(rumble_lines(&native)[0], "From games: not through OpenController, no virtual controller");
    }

    #[test]
    fn the_other_controllers_go_by_their_model() {
        use crate::demo::pad;
        use open_controller_core::device::Brand;
        use open_controller_core::extras::Family;
        let mut ds = pad(PadKey::Slot(1), "Ana's controller", Brand::PlayStation, Family::DualSense, (0x054C, 0x0CE6));
        ds.profiles.name = Some("Ana's controller".into());
        let mut unknown = pad(PadKey::Slot(2), "Ana's other one", Brand::Other, Family::Other, (0x1234, 0x5678));
        unknown.profiles.name = Some("Ana's other one".into());
        let vjoy = pad(PadKey::Slot(3), "vJoy Device", Brand::Other, Family::Other, (0x1234, 0xBEAD));
        let pads = [ds, unknown, vjoy];
        let lines = other_lines(&pads, PadKey::Slot(9), &Unlisted::default());
        assert!(lines.len() == 3 && !lines.concat().contains("Ana"), "{lines:?}");
        assert!(lines[1].contains("renamed by the user") && lines[2].starts_with("1234:bead \"vJoy Device\""), "{lines:?}");
        assert_eq!(other_lines(&pads[..1], PadKey::Slot(1), &Unlisted::default()), ["none"]);
    }

    #[test]
    fn emails() {
        assert!(plausible_email("a@b.co"));
        assert!(!plausible_email("a@b"));
        assert!(!plausible_email("@b.co"));
        assert!(!plausible_email("a b@c.co"));
    }

    #[test]
    fn names_cover_every_bit() {
        assert!(BUTTON_NAMES.len() > usize::from(*open_controller_core::extras::HANDHELD.last().unwrap()));
        assert!(moved(-20_000, 20_000) && !moved(-3000, 4000));
    }

    #[test]
    fn assignments_name_the_button_and_what_it_does() {
        use open_controller_core::binding::{Chord, XboxButton, modifier};
        assert_eq!(assignments(&Bindings::new()), "none");
        let mut b = Bindings::new();
        b.insert(0, Action::Xbox(XboxButton::B));
        b.insert(17, Action::Keys(Chord { mods: modifier::CTRL, key: 0x43 }));
        assert_eq!(assignments(&b), "south (A/✕) → Xbox B, left paddle 1 → Ctrl+C");
    }

    #[test]
    fn a_joysticks_own_parts_go_by_their_mapping_names() {
        let got = raw_arrived(0b101, &[(0, 0), (-32768, 32767), (-500, 400)], &[0b0011]);
        assert_eq!(got, ["b0", "b2", "a1", "h0 up", "h0 right"], "drift is not a moved axis");
        assert_eq!(or_none(""), "none");
    }

    #[test]
    fn parts_a_mapping_leaves_out() {
        // The Vader 5S report's mapping, with a made-up extra button on b12 and a second hat.
        let line = "0300fa675e040000ff02000000007801,XInput Controller,a:b0,b:b1,back:b6,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b10,leftshoulder:b4,leftstick:b8,lefttrigger:a2,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b9,righttrigger:+a5,rightx:a3,righty:-a4~,start:b7,x:b2,y:b3,platform:Windows,";
        let parts = Parts::of(line);
        assert_eq!(parts.buttons, 0b111_1111_1111);
        assert_eq!(parts.axes, 0b11_1111);
        assert_eq!(parts.hats, [0b1111]);
        let full = (-32768, 32767);
        let got = left_out(1 << 0 | 1 << 12, &[full; 7], &[0b0001, 0b0100], Some(&parts));
        assert_eq!(got, ["b12", "a6", "h1 down"], "only what the mapping does not name");
        assert_eq!(left_out(1, &[], &[], None), ["b0"], "without a mapping, everything");
    }

    #[test]
    fn gyro_lines() {
        assert!(turned([0., 1., 0.]) && !turned([0.1, 0., 0.]));
        assert!(gyro_seen(0, [0.; 3], 0).ends_with("no readings"));
        assert!(gyro_seen(240, [0.; 3], 0).contains("240 readings, all zero"));
        let moving = gyro_seen(240, [std::f32::consts::PI, 0., 0.], 32767);
        assert!(moving.contains("pitch 180 °/s") && moving.ends_with("32767") && !moving.contains("all zero"));
    }
}
