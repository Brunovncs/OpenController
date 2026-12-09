//! Hiding a controller from games on Linux: OpenController holds an exclusive grab on every
//! event node the kernel made for it, so programs reading event devices get nothing from them.
//!
//! A grab sends a program nothing, but leaves it free to open the node and list the controller.
//! It also leaves the `hidraw` node alone, and SDL in games and Wine read controllers there when
//! they may. So the device rule gives the user the controller's `hidraw` node and its gamepad
//! nodes (`event` and `js`), and while it is hidden OpenController closes them to everyone: no
//! one can open them again, and those who have them open keep reading, as OpenController's own
//! SDL and its grabs do. A game started then finds no node of the controller to open. Programs
//! that opened one before, such as Steam, still see the controller.
//!
//! Grabs end with the process. A closed node outlives a crash, so the next start opens what is
//! left closed, and reconnecting the controller makes the nodes anew.
//!
//! The `hidraw` node can come before the event nodes: `hid-playstation` reads a few reports from
//! a DualSense before it makes them, which takes a moment over Bluetooth. A controller hidden
//! then is watched for a while, and each event node is grabbed as it appears.

use super::devnode::{event_nodes, hidraw_nodes, js_nodes};
use std::collections::HashMap;
use std::fs::{File, OpenOptions, Permissions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EVIOCGRAB: libc::c_ulong = super::ioc::iow::<libc::c_int>(b'E', 0x90);

/// How long a newly hidden controller is watched for event nodes still to come, and how often.
const WATCH: Duration = Duration::from_secs(5);
const WATCH_PERIOD: Duration = Duration::from_millis(50);

/// Kept for the engine's sake: Windows keeps a journal of what it hid. Linux finds the nodes a
/// crash left closed by their mode.
pub const JOURNAL_FILE: &str = "hidden.json";

/// What a node left closed is opened back to: read and write for its owner, as the rule makes it.
const OWNER_ONLY: u32 = 0o600;

/// Held while a node is closed or opened back, by the hiding thread and by OpenController's own
/// code opening a node ([`own_open`]), so one never undoes the other halfway.
static MODES: Mutex<()> = Mutex::new(());

#[derive(Debug)]
pub enum CloakError {
    NotInstalled,
    Os(String),
}

impl std::fmt::Display for CloakError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            CloakError::NotInstalled => f.write_str("not installed"),
            CloakError::Os(e) => f.write_str(e),
        }
    }
}

/// The event nodes of one hidden device that are grabbed, and the nodes closed to games.
struct Held {
    nodes: Vec<(PathBuf, File)>,
    /// Whether one of them is the gamepad itself, not its motion sensors or touchpad.
    gamepad: bool,
    /// Each closed node with the mode it had: `hidraw`, and the gamepad's `event` and `js`.
    closed: Vec<(PathBuf, u32)>,
    since: Instant,
}

pub struct Cloak {
    held: HashMap<String, Held>,
}

fn grab(node: &Path) -> std::io::Result<File> {
    let f = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(node)?;
    if unsafe { libc::ioctl(f.as_raw_fd(), EVIOCGRAB, 1 as libc::c_int) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(f)
}

/// A gamepad's event node, as opposed to the motion sensors (`INPUT_PROP_ACCELEROMETER`) or the
/// touchpad (`INPUT_PROP_POINTER`, `INPUT_PROP_BUTTONPAD`) the kernel makes beside it.
fn is_gamepad(node: &Path) -> bool {
    const SENSOR_OR_POINTER: u64 = 1 << 6 | 1 << 2 | 1 << 0;
    let Some(name) = node.file_name() else { return false };
    let props = std::fs::read_to_string(Path::new("/sys/class/input").join(name).join("device/properties")).unwrap_or_default();
    props.split_whitespace().last().and_then(|p| u64::from_str_radix(p, 16).ok()).is_none_or(|p| p & SENSOR_OR_POINTER == 0)
}

fn uid() -> u32 {
    unsafe { libc::getuid() }
}

fn set_mode(node: &Path, mode: u32) -> bool {
    std::fs::set_permissions(node, Permissions::from_mode(mode)).is_ok()
}

/// Closed: owned by this user, with no one allowed in. The owner's bits count before the seat
/// user's ACL entry, so that entry lets no one in either.
fn is_closed(meta: &std::fs::Metadata) -> bool {
    meta.uid() == uid() && meta.mode() & 0o777 == 0
}

/// Closes a node to everyone. Returns the mode to give back, or `None` when the node is not this
/// user's to change: a rule from before OpenController owned them, or a node the rule leaves to
/// the system, such as motion sensors.
fn close(node: &Path) -> Option<u32> {
    let _held = MODES.lock().unwrap_or_else(|e| e.into_inner());
    let meta = std::fs::metadata(node).ok()?;
    if meta.uid() != uid() {
        return None;
    }
    let mode = if is_closed(&meta) { OWNER_ONLY } else { meta.mode() & 0o7777 };
    set_mode(node, 0).then_some(mode)
}

/// Gives a node its mode back, if it is still closed: after a reconnection the path may name a
/// new node, made open.
fn reopen(node: &Path, mode: u32) {
    let _held = MODES.lock().unwrap_or_else(|e| e.into_inner());
    if std::fs::metadata(node).is_ok_and(|m| is_closed(&m)) {
        set_mode(node, mode);
    }
}

/// Runs OpenController's own opening of a `hidraw` node, such as a report reading a controller's
/// bytes beside SDL, which a closed node would refuse: the node is open for that moment only.
pub fn own_open<T>(path: &str, open: impl FnOnce() -> T) -> T {
    let _held = MODES.lock().unwrap_or_else(|e| e.into_inner());
    let node = Path::new(path);
    let closed = path.starts_with("/dev/hidraw") && std::fs::metadata(node).is_ok_and(|m| is_closed(&m)) && set_mode(node, OWNER_ONLY);
    let out = open();
    if closed {
        set_mode(node, 0);
    }
    out
}

/// Opens the nodes a crash left closed. Every closed node of this user's is OpenController's.
fn reopen_left_closed() {
    for (dir, prefixes) in [("/dev", &["hidraw"][..]), ("/dev/input", &["event", "js"][..])] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if prefixes.iter().any(|p| name.starts_with(p)) {
                reopen(&e.path(), OWNER_ONLY);
            }
        }
    }
}

impl Held {
    /// Grabs the device's event nodes that are not held yet, then closes the nodes a game could
    /// still open: `hidraw`, and the gamepad's `event` and `js`. A node is closed only once
    /// grabbed, so OpenController's handle on it is already open.
    fn catch_up(&mut self, id: &str) {
        for n in event_nodes(id) {
            if self.nodes.iter().any(|(p, _)| *p == n) {
                continue;
            }
            if let Ok(f) = grab(&n) {
                self.gamepad |= is_gamepad(&n);
                self.nodes.push((n, f));
            }
        }
        let grabbed: Vec<PathBuf> = self.nodes.iter().map(|(p, _)| p.clone()).collect();
        for n in hidraw_nodes(id).into_iter().chain(grabbed).chain(js_nodes(id)) {
            if self.closed.iter().any(|(p, _)| *p == n) {
                continue;
            }
            if let Some(mode) = close(&n) {
                self.closed.push((n, mode));
            }
        }
    }
}

/// Showing a controller again opens its nodes back up; its grabs end as the handles close.
impl Drop for Held {
    fn drop(&mut self) {
        for (n, mode) in &self.closed {
            reopen(n, *mode);
        }
    }
}

impl Cloak {
    pub fn start(_journal: &Path) -> Result<Cloak, CloakError> {
        reopen_left_closed();
        Ok(Cloak { held: HashMap::new() })
    }

    /// Hidden once its gamepad node is grabbed.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.held.get(id).is_some_and(|h| h.gamepad)
    }

    /// Grabs what can be grabbed, and keeps watching for the nodes still to come. A node this
    /// user may not open (some systems keep motion sensors to themselves) is left as it is.
    pub fn hide(&mut self, ids: &[String]) -> Result<(), CloakError> {
        for id in ids {
            let h = self.held.entry(id.clone()).or_insert_with(|| Held {
                nodes: Vec::new(),
                gamepad: false,
                closed: Vec::new(),
                since: Instant::now(),
            });
            if !h.gamepad {
                h.since = Instant::now();
            }
            h.catch_up(id);
        }
        Ok(())
    }

    /// Grabs the event nodes that appeared since for the controllers still watched. Returns how
    /// long until the next look, or `None` when nothing is watched.
    pub fn follow_up(&mut self) -> Option<Duration> {
        let mut watching = false;
        for (id, h) in &mut self.held {
            if h.since.elapsed() < WATCH {
                h.catch_up(id);
                watching = true;
            }
        }
        watching.then_some(WATCH_PERIOD)
    }

    /// Closing a grabbing handle ends its grab; dropping what is held opens the closed nodes.
    pub fn reveal(&mut self, ids: &[String]) -> Result<(), CloakError> {
        for id in ids {
            self.held.remove(id);
        }
        Ok(())
    }

    pub fn reveal_all(&mut self) -> Result<(), CloakError> {
        self.held.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn grab_request_number() {
        assert_eq!(super::EVIOCGRAB, 0x4004_4590);
    }

    #[test]
    fn a_node_closes_to_everyone_and_opens_back() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("open-controller-grab-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let node = dir.join("hidraw0");
        std::fs::write(&node, b"").unwrap();
        assert!(set_mode(&node, 0o660));

        assert_eq!(close(&node), Some(0o660));
        assert!(std::fs::metadata(&node).is_ok_and(|m| is_closed(&m)));
        if uid() != 0 {
            assert!(File::open(&node).is_err(), "not even its owner opens it");
        }
        // Closed twice, as after a crash: opened back for its owner.
        assert_eq!(close(&node), Some(OWNER_ONLY));

        reopen(&node, 0o660);
        assert_eq!(std::fs::metadata(&node).unwrap().mode() & 0o777, 0o660);
        // Open already: left as it is.
        reopen(&node, OWNER_ONLY);
        assert_eq!(std::fs::metadata(&node).unwrap().mode() & 0o777, 0o660);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
