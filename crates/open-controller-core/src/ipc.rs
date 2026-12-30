//! The link between the resident process (engine and tray icon) and the window, which runs as
//! a separate process only while it is open. Newline-separated JSON messages go both ways over a
//! channel only the user can open: a named pipe local to the session on Windows, a Unix socket
//! in the user's runtime directory elsewhere.

use crate::engine::Command;
use crate::i18n::Lang;
use crate::platform::VirtualDriver;
use crate::profile::Edit;
use crate::report::Diagnosis;
use crate::unlisted::Unlisted;
use crate::wire::{Live, PadKey, Snapshot};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::io;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

#[cfg_attr(windows, path = "ipc/windows.rs")]
#[cfg_attr(unix, path = "ipc/unix.rs")]
mod pipe;

pub use pipe::{Pipe, Reader, is_disconnect, remove_socket};

/// The version of these messages. Raised whenever either side would misread the other's, so a
/// window from one release meeting a resident process from another can tell.
pub const PROTO: u32 = 12;

/// What the resident process tells the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToWindow {
    /// Sent when anything but live input changed.
    Snapshot(Arc<Snapshot>),
    /// The live input of the controllers in the last snapshot, while the window watches.
    Live(Arc<Live>),
    /// The preferences, and whether OpenController starts with the system, which the system
    /// keeps rather than the settings. With them, the controllers taken off the window's list.
    Prefs {
        prefs: Prefs,
        autostart: bool,
        #[serde(default)]
        unlisted: Unlisted,
        #[serde(default)]
        light_themes: crate::rings::Themes,
    },
    /// The answer to [`ToTray::Diagnose`]; `None` when the controller is gone.
    Diagnosis(PadKey, Option<Box<Diagnosis>>),
    /// The first message on a connection. Resident processes before it send none.
    Hello { proto: u32, version: String },
    /// The resident process is quitting on purpose: the window closes with it instead of
    /// starting it again.
    Bye,
}

/// Reads one line as a message. A line that does not parse is skipped, but counted and logged,
/// so a program on the other end that speaks another version does not go unnoticed.
fn parse<T: DeserializeOwned>(line: &[u8], skipped: &mut u64) -> Option<T> {
    match serde_json::from_slice(line) {
        Ok(msg) => Some(msg),
        Err(e) => {
            *skipped += 1;
            // 1, 2, 4, 8...: a stream of them does not flood the log.
            if skipped.is_power_of_two() {
                crate::oc_log!("skipped a message that did not parse ({skipped} so far): {e}");
            }
            None
        }
    }
}

/// A message as it goes out: one line of JSON.
pub(crate) fn encode_line<T: Serialize>(msg: &T) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(msg).map_err(io::Error::other)?;
    line.push(b'\n');
    Ok(line)
}

/// Cuts what comes in on a connection into messages, one per line, whatever the reads it
/// arrives in.
pub(crate) struct LineReader {
    buf: Vec<u8>,
    start: usize,
    skipped: u64,
}

impl LineReader {
    pub(crate) fn new() -> LineReader {
        LineReader { buf: Vec::with_capacity(16 * 1024), start: 0, skipped: 0 }
    }

    /// The next message, reading more with `read` while no whole line is waiting. Unreadable
    /// lines are skipped; an error means the other side is gone.
    pub(crate) fn recv<T: DeserializeOwned>(&mut self, mut read: impl FnMut(&mut [u8]) -> io::Result<usize>) -> io::Result<T> {
        loop {
            if let Some(end) = self.buf[self.start..].iter().position(|&b| b == b'\n') {
                let line = &self.buf[self.start..self.start + end];
                self.start += end + 1;
                if let Some(msg) = parse(line, &mut self.skipped) {
                    return Ok(msg);
                }
                continue;
            }
            self.buf.drain(..self.start);
            self.start = 0;
            let len = self.buf.len();
            self.buf.resize(len + 16 * 1024, 0);
            let got = read(&mut self.buf[len..]);
            self.buf.truncate(len + got.as_ref().map_or(0, |&n| n));
            match got {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// What the window asks of the resident process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToTray {
    TriggerPreview(PadKey, Option<[crate::lab::TriggerEffect; 2]>),
    SetPref(Pref),
    SetAutostart(bool),
    Identify(PadKey),
    /// Shakes the controller as strongly as its profile has games do.
    TryRumble(PadKey),
    /// Changes the lights round its sticks, in the controller's own memory.
    StickLights(PadKey, u8, crate::rings::Lights),
    /// Puts another of its own profiles in use, from 0; an empty one is first made a copy of the
    /// one in use.
    OwnProfile(PadKey, u8),
    PowerOff(PadKey),
    /// Changes the profiles of the controllers whose settings are kept under `store`.
    Edit {
        store: String,
        edit: Edit,
    },
    /// Keeps the look of these stick lights as a theme, or lets go of it.
    LightTheme {
        look: crate::rings::Lights,
        keep: bool,
    },
    /// Takes the controllers [`crate::unlisted::key`] gives this key off the window's list, or
    /// puts them back.
    Unlist {
        key: String,
        off: bool,
    },
    /// Two controllers trade players.
    SwapPlayers(PadKey, PadKey),
    /// What is known about a controller, for a report on it.
    Diagnose(PadKey),
    /// A report is open on this controller, or none is: its joystick is then read by its own
    /// numbering, so the report can name buttons its mapping leaves out.
    RawInput(Option<PadKey>),
    /// Whether the window is the one in front: behind a game it is sent live input less often.
    Focused(bool),
    /// A joystick SDL has no layout for gets one its owner made: its GUID, a name, and the
    /// parts as a mapping line has them (`a:b2,b:b1,`).
    Map {
        guid: String,
        name: String,
        fields: String,
    },
    /// Takes away the mapping its owner made for a GUID: the joystick is unmapped again.
    Unmap(String),
    /// Sets aside the layout a GUID has, its owner's or SDL's, while they map it again.
    SetAside(String),
    /// Gives the layout set aside back: the mapping was given up.
    PutBack(String),
    /// Tells a Flydigi pad in its 360 mode to switch to its Android mode.
    FlydigiAndroidMode(PadKey),
    Quit,
}

/// What the person picks in the settings, kept in `settings.json` under these names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Hide the original controllers from games while OpenController runs (needs HidHide).
    pub hide_originals: bool,
    /// Ask GitHub for a newer version when the window opens.
    pub check_updates: bool,
    /// The interface's language; English until another is picked.
    pub language: Lang,
    /// The driver that makes the virtual controllers on Windows: ViGEmBus, or the experimental
    /// VIIPER. A value this version does not know reads as ViGEmBus; a version without the field
    /// ignores it.
    pub virtual_driver: VirtualDriver,
    /// Each Joy-Con a controller of its own, held sideways, rather than a left and a right one
    /// joined into one.
    pub split_joycons: bool,
    /// Minutes without a button pressed or a stick moved before a Bluetooth controller is turned
    /// off; 0, the default, never; otherwise within [`TURN_OFF_MINUTES`]. Left out of the file
    /// while 0, so a version without the field writes the same file.
    #[serde(skip_serializing_if = "is_zero", deserialize_with = "minutes_leniently")]
    pub turn_off_idle: u16,
    /// Filter drivers uninstalled for a reinstall that waits for Windows to restart. Left out of
    /// the file while there is none, so a version without the field writes the same file.
    #[serde(skip_serializing_if = "Reinstalls::is_empty")]
    pub reinstalls: Reinstalls,
}

/// When each filter driver was uninstalled for a reinstall (seconds since 1970), until it is
/// installed again. A filter stays loaded in other devices' stacks until Windows restarts, and
/// installing over it before then is what HidHide's own notes warn against, so the window keeps
/// the second half until the next boot. Windows only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reinstalls {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidhide: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bthps3: Option<u64>,
}

impl Reinstalls {
    pub fn is_empty(&self) -> bool {
        *self == Reinstalls::default()
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            hide_originals: true,
            check_updates: true,
            language: Lang::En,
            virtual_driver: VirtualDriver::ViGEmBus,
            split_joycons: false,
            turn_off_idle: 0,
            reinstalls: Reinstalls::default(),
        }
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// The minutes a controller may be left unused before it is turned off, when it is. Past a few
/// hours its battery is out anyway, so a longer time would be the same as never.
pub const TURN_OFF_MINUTES: RangeInclusive<u16> = 1..=240;

/// Minutes to turn controllers off after, held to [`TURN_OFF_MINUTES`]; 0 stays never.
pub fn turn_off_minutes(minutes: u64) -> u16 {
    match minutes {
        0 => 0,
        m => m.clamp(u64::from(*TURN_OFF_MINUTES.start()), u64::from(*TURN_OFF_MINUTES.end())) as u16,
    }
}

/// How long a controller may go unused before it is turned off, from
/// [`Prefs::turn_off_idle`]: none for 0.
pub fn idle_time(minutes: u16) -> Option<Duration> {
    let minutes = turn_off_minutes(u64::from(minutes));
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

/// Minutes as a person types them: a number, rounded, with a unit after it or not ("45",
/// "45 min", "1,5", "30 分钟"). None for what is not a number, or is below 0; a number too big
/// for the type reads as the biggest, for [`turn_off_minutes`] to bring down.
pub fn typed_minutes(s: &str) -> Option<u64> {
    let s = s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace() || c == '.').trim_start_matches('+');
    let n: f64 = s.replace(',', ".").parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.)?;
    // `as` saturates: 1e30 is u64::MAX.
    Some(n.round() as u64)
}

/// [`Prefs::turn_off_idle`] as the file has it, edited by hand included: a number out of range is
/// brought into it and anything else is never, rather than the whole file not reading.
fn minutes_leniently<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let minutes = match serde_json::Value::deserialize(d)? {
        serde_json::Value::Number(n) => n.as_u64().or_else(|| n.as_f64().filter(|f| f.is_finite() && *f > 0.).map(|f| f.round() as u64)),
        _ => None,
    };
    Ok(turn_off_minutes(minutes.unwrap_or(0)))
}

/// One preference, picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pref {
    HideOriginals(bool),
    CheckUpdates(bool),
    Language(Lang),
    VirtualDriver(VirtualDriver),
    SplitJoyCons(bool),
    /// Minutes before an unused Bluetooth controller is turned off; 0: never.
    TurnOffIdle(u16),
    /// The reinstalls waiting for a restart, as they now stand.
    Reinstalls(Reinstalls),
}

impl Pref {
    pub fn apply(self, prefs: &mut Prefs) {
        match self {
            Pref::HideOriginals(on) => prefs.hide_originals = on,
            Pref::CheckUpdates(on) => prefs.check_updates = on,
            Pref::Language(lang) => prefs.language = lang,
            Pref::VirtualDriver(driver) => prefs.virtual_driver = driver,
            Pref::SplitJoyCons(on) => prefs.split_joycons = on,
            Pref::TurnOffIdle(minutes) => prefs.turn_off_idle = turn_off_minutes(u64::from(minutes)),
            Pref::Reinstalls(r) => prefs.reinstalls = r,
        }
    }

    /// What the engine is told when it changes, for the ones it works by.
    pub fn command(self) -> Option<Command> {
        match self {
            Pref::HideOriginals(on) => Some(Command::SetHiding(on)),
            Pref::VirtualDriver(driver) => Some(Command::SetVirtualDriver(driver)),
            Pref::SplitJoyCons(on) => Some(Command::SplitJoyCons(on)),
            Pref::TurnOffIdle(minutes) => Some(Command::TurnOffIdle(idle_time(minutes))),
            Pref::CheckUpdates(_) | Pref::Language(_) | Pref::Reinstalls(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pipe::pipe_name;
    use super::*;

    fn prefs() -> ToWindow {
        let prefs = Prefs {
            hide_originals: false,
            check_updates: true,
            language: Lang::Pt,
            virtual_driver: VirtualDriver::Viiper,
            split_joycons: true,
            turn_off_idle: 15,
            reinstalls: Reinstalls::default(),
        };
        ToWindow::Prefs { prefs, autostart: true, unlisted: Default::default(), light_themes: Default::default() }
    }

    fn live() -> ToWindow {
        let mut pad = crate::LivePad {
            key: PadKey::Device(7),
            input: Default::default(),
            gyro: Some([0.5, -0.25, 0.]),
            aim: (120, -40),
            gyro_on: true,
            raw: None,
            output: Default::default(),
            led: Some([255, 0, 64]),
        };
        pad.input.buttons = 0b101;
        pad.output.axes[0] = -32768;
        ToWindow::Live(Arc::new(crate::Live { pads: vec![pad] }))
    }

    #[test]
    fn messages_round_trip_over_a_real_pipe() {
        let name = format!("{}.test{}", pipe_name(), std::process::id());
        let server_name = name.clone();
        let server = std::thread::spawn(move || {
            let pipe = Pipe::create_at(&server_name).expect("create");
            pipe.accept().expect("accept");
            pipe.send(&ToWindow::Hello { proto: PROTO, version: "1.2.3".into() }).unwrap();
            pipe.send(&prefs()).unwrap();
            // A large message, split across several reads.
            let big = Snapshot { sdl_error: Some("x".repeat(100_000)), ..Snapshot::default() };
            pipe.send(&ToWindow::Snapshot(Arc::new(big))).unwrap();
            pipe.send(&live()).unwrap();
            let mut r = pipe.reader();
            let got: ToTray = r.recv().unwrap();
            assert_eq!(got, ToTray::Identify(PadKey::Slot(3)));
            let gone = r.recv::<ToTray>().unwrap_err();
            assert!(is_disconnect(&gone), "{gone:?}");
        });
        let client = loop {
            if let Some(p) = Pipe::connect_at(&name).unwrap() {
                break p;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let mut r = client.reader();
        assert_eq!(r.recv::<ToWindow>().unwrap(), ToWindow::Hello { proto: PROTO, version: "1.2.3".into() });
        assert_eq!(r.recv::<ToWindow>().unwrap(), prefs());
        match r.recv::<ToWindow>().unwrap() {
            ToWindow::Snapshot(s) => assert_eq!(s.sdl_error.as_ref().map(|e| e.len()), Some(100_000)),
            other => panic!("{other:?}"),
        }
        assert_eq!(r.recv::<ToWindow>().unwrap(), live());
        client.send(&ToTray::Identify(PadKey::Slot(3))).unwrap();
        drop(r);
        drop(client);
        server.join().unwrap();
    }

    #[test]
    fn unknown_messages_are_counted() {
        let mut skipped = 0;
        assert_eq!(parse::<ToWindow>(b"\"Bye\"", &mut skipped), Some(ToWindow::Bye));
        assert_eq!(parse::<ToWindow>(b"{\"Later\":1}", &mut skipped), None);
        assert_eq!(parse::<ToWindow>(b"not json", &mut skipped), None);
        assert_eq!(skipped, 2);
    }

    #[test]
    fn lines_are_whole_messages_whatever_the_reads() {
        let mut bytes = Vec::new();
        for m in [ToTray::Identify(PadKey::Slot(1)), ToTray::Quit, ToTray::SetPref(Pref::Language(Lang::ZhCn))] {
            bytes.extend(encode_line(&m).unwrap());
        }
        bytes.extend(b"not json\n");
        bytes.extend(encode_line(&ToTray::Quit).unwrap());
        let mut chunks = bytes.chunks(3).peekable();
        let mut interrupted = false;
        let mut read = |buf: &mut [u8]| {
            interrupted = !interrupted;
            if interrupted {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let Some(c) = chunks.next() else { return Ok(0) };
            buf[..c.len()].copy_from_slice(c);
            Ok(c.len())
        };
        let mut lines = LineReader::new();
        assert_eq!(lines.recv::<ToTray>(&mut read).unwrap(), ToTray::Identify(PadKey::Slot(1)));
        assert_eq!(lines.recv::<ToTray>(&mut read).unwrap(), ToTray::Quit);
        assert_eq!(lines.recv::<ToTray>(&mut read).unwrap(), ToTray::SetPref(Pref::Language(Lang::ZhCn)));
        assert_eq!(lines.recv::<ToTray>(&mut read).unwrap(), ToTray::Quit, "the line that does not parse is skipped");
        assert_eq!(lines.recv::<ToTray>(&mut read).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(lines.skipped, 1);
    }

    #[test]
    fn a_pref_changes_only_itself() {
        let mut p = Prefs::default();
        Pref::Language(Lang::Pt).apply(&mut p);
        Pref::HideOriginals(false).apply(&mut p);
        assert_eq!(p, Prefs { language: Lang::Pt, hide_originals: false, ..Prefs::default() });
        assert!(Pref::CheckUpdates(false).command().is_none());
        assert!(matches!(Pref::SplitJoyCons(true).command(), Some(Command::SplitJoyCons(true))));
    }

    #[test]
    fn controllers_are_turned_off_only_after_the_minutes_picked() {
        assert_eq!(Prefs::default().turn_off_idle, 0, "off until picked");
        assert_eq!(idle_time(0), None);
        assert_eq!(idle_time(15), Some(Duration::from_secs(900)));
        assert!(matches!(Pref::TurnOffIdle(0).command(), Some(Command::TurnOffIdle(None))));
        assert!(matches!(Pref::TurnOffIdle(5).command(), Some(Command::TurnOffIdle(Some(d))) if d == Duration::from_secs(300)));
        let old: Prefs = serde_json::from_str(r#"{"hide_originals": true}"#).unwrap();
        assert_eq!(old.turn_off_idle, 0, "a file from before keeps them on");
        assert!(!serde_json::to_string(&Prefs::default()).unwrap().contains("turn_off_idle"), "and is written as before");
        let picked = Prefs { turn_off_idle: 10, ..Prefs::default() };
        assert_eq!(serde_json::from_str::<Prefs>(&serde_json::to_string(&picked).unwrap()).unwrap(), picked);
    }

    #[test]
    fn the_minutes_stay_within_reason_however_they_come() {
        // Picked in the window, or sent by one that did not check.
        for (sent, kept) in [(0, 0), (1, 1), (45, 45), (240, 240), (241, 240), (u16::MAX, 240)] {
            let mut p = Prefs::default();
            Pref::TurnOffIdle(sent).apply(&mut p);
            assert_eq!(p.turn_off_idle, kept, "{sent}");
        }
        assert_eq!(idle_time(u16::MAX), Some(Duration::from_secs(240 * 60)));
        // Edited by hand: read, not set aside with the rest of the file.
        for (file, kept) in [
            ("45", 45),
            ("100000", 240),
            ("18446744073709551615", 240),
            ("1e300", 240),
            ("2.6", 3),
            ("0.2", 0),
            ("-5", 0),
            ("-1e300", 0),
            ("\"30\"", 0),
            ("null", 0),
            ("[5]", 0),
            ("true", 0),
        ] {
            let p: Prefs = serde_json::from_str(&format!(r#"{{"turn_off_idle": {file}}}"#)).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(p.turn_off_idle, kept, "{file}");
        }
    }

    #[test]
    fn minutes_read_as_people_type_them() {
        for (typed, read) in [
            ("45", Some(45)),
            (" 45 min ", Some(45)),
            ("30 分钟", Some(30)),
            ("+7", Some(7)),
            ("1,5", Some(2)),
            ("2.4", Some(2)),
            ("0", Some(0)),
            ("99999999", Some(99_999_999)),
            ("1e30", Some(u64::MAX)),
            ("", None),
            ("min", None),
            ("-3", None),
            ("abc", None),
            ("inf", None),
            ("NaN", None),
            ("4 5", None),
            ("--5", None),
        ] {
            assert_eq!(typed_minutes(typed), read, "{typed:?}");
        }
        assert_eq!(turn_off_minutes(typed_minutes("99999999").unwrap()), 240);
        assert_eq!(turn_off_minutes(0), 0, "never stays never");
    }
}
