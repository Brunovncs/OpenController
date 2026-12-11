//! The link between the resident process (engine and tray icon) and the window, which runs as
//! a separate process only while it is open. Newline-separated JSON messages go both ways over a
//! channel only the user can open: a named pipe local to the session on Windows, a Unix socket
//! in the user's runtime directory elsewhere.

use crate::engine::Command;
use crate::i18n::Lang;
use crate::platform::VirtualDriver;
use crate::profile::Edit;
use crate::report::Diagnosis;
use crate::wire::{Live, PadKey, Snapshot};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::Arc;

#[cfg_attr(windows, path = "ipc/windows.rs")]
#[cfg_attr(unix, path = "ipc/unix.rs")]
mod pipe;

pub use pipe::{Pipe, Reader, is_disconnect, remove_socket};

/// The version of these messages. Raised whenever either side would misread the other's, so a
/// window from one release meeting a resident process from another can tell.
pub const PROTO: u32 = 6;

/// What the resident process tells the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToWindow {
    /// Sent when anything but live input changed.
    Snapshot(Arc<Snapshot>),
    /// The live input of the controllers in the last snapshot, while the window watches.
    Live(Arc<Live>),
    /// The preferences, and whether OpenController starts with the system, which the system
    /// keeps rather than the settings.
    Prefs { prefs: Prefs, autostart: bool },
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
    PowerOff(PadKey),
    /// Changes the profiles of the controllers whose settings are kept under `store`.
    Edit {
        store: String,
        edit: Edit,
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
            reinstalls: Reinstalls::default(),
        }
    }
}

/// One preference, picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pref {
    HideOriginals(bool),
    CheckUpdates(bool),
    Language(Lang),
    VirtualDriver(VirtualDriver),
    SplitJoyCons(bool),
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
            Pref::Reinstalls(r) => prefs.reinstalls = r,
        }
    }

    /// What the engine is told when it changes, for the ones it works by.
    pub fn command(self) -> Option<Command> {
        match self {
            Pref::HideOriginals(on) => Some(Command::SetHiding(on)),
            Pref::VirtualDriver(driver) => Some(Command::SetVirtualDriver(driver)),
            Pref::SplitJoyCons(on) => Some(Command::SplitJoyCons(on)),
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
            reinstalls: Reinstalls::default(),
        };
        ToWindow::Prefs { prefs, autostart: true }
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
}
