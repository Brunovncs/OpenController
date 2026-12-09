//! What happened, for when something goes wrong. Release builds on Windows have no console, so
//! anything only printed would go nowhere: [`oc_log!`](crate::oc_log) appends a line to
//! `open-controller.log` in the data folder (both programs share it, each line says which wrote
//! it) and, in debug builds, prints it too. The log is kept small: past its cap it becomes
//! `open-controller.log.old`, replacing the one before, and a new one starts. The user's home
//! folder is written as `~`.
//!
//! A panic goes to `crash.log` instead, which keeps only its last few entries, with the last
//! lines of the log appended to it, so a crash can be told from what led up to it. Release builds
//! abort on a panic, so the resident process counts the crashes there before starting itself
//! again ([`crashes_since`]).

use std::fmt;
use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const FILE: &str = "open-controller.log";
pub const CRASH_FILE: &str = "crash.log";
/// Left by the resident process when it crashed too often to start itself again, until the
/// window has said so.
const STOPPED_FILE: &str = "stopped-after-crashes";
/// The log's size before it is set aside for a new one.
const CAP: u64 = 256 * 1024;
/// The crash log's size cap. Older entries are dropped, whole, to stay under it.
const CRASH_KEEP: usize = 64 * 1024;
/// How many of the log's last lines a crash entry carries.
const CRASH_LINES: usize = 20;

/// `oc_log!("could not save the settings: {e}")`: one line in the log, and on stderr in debug
/// builds. Before [`init`] (and in tests) it only prints.
#[macro_export]
macro_rules! oc_log {
    ($($arg:tt)*) => {
        $crate::log::write(format_args!($($arg)*))
    };
}

struct Target {
    path: PathBuf,
    program: String,
    /// Held while a line is written, so two threads' lines never interleave.
    writing: Mutex<()>,
}

static TARGET: OnceLock<Target> = OnceLock::new();

/// From now on, lines go to the log in `data_dir`.
pub fn init(data_dir: &Path) {
    let _ = TARGET.set(Target { path: data_dir.join(FILE), program: program(), writing: Mutex::new(()) });
}

/// Logs every panic to `data_dir/crash.log`, then calls `on_crash` (for what has to be undone
/// before the process ends) and the hook that was there before. Also starts the log if [`init`]
/// was not called.
pub fn on_panic(data_dir: &Path, on_crash: impl Fn() + Send + Sync + 'static) {
    init(data_dir);
    let path = data_dir.join(CRASH_FILE);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let crash = entry(info, SystemTime::now());
        let before = tail_of(TARGET.get().map(|t| t.path.as_path()), CRASH_LINES);
        line(crash.lines().next().unwrap_or_default(), false);
        let _ = append_trimmed(&path, &with_log(crash, &before));
        on_crash();
        previous(info);
    }));
}

/// What [`oc_log!`] calls.
pub fn write(args: fmt::Arguments) {
    line(&args.to_string(), true);
}

fn line(text: &str, wait: bool) {
    let text = without_home(text);
    #[cfg(debug_assertions)]
    #[allow(clippy::print_stderr)]
    {
        eprintln!("{}: {text}", TARGET.get().map_or("open-controller", |t| t.program.as_str()));
    }
    let Some(t) = TARGET.get() else { return };
    // The panic hook does not wait: the thread that panicked may be the one holding it.
    let _writing = if wait {
        t.writing.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    } else {
        match t.writing.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        }
    };
    let _ = append(&t.path, &format!("{} {}: {}\n", timestamp(SystemTime::now()), t.program, one_entry(&text)));
}

/// This executable's name, which tells the window's lines from the resident process's.
fn program() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "open-controller".into())
}

/// A message's lines after the first indented, so every entry starts at the line's start.
fn one_entry(text: &str) -> String {
    text.trim_end().lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n    ")
}

fn home() -> Option<&'static str> {
    static HOME: OnceLock<Option<String>> = OnceLock::new();
    HOME.get_or_init(|| {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        std::env::var(var).ok().map(|h| h.trim_end_matches(['/', '\\']).to_string()).filter(|h| h.len() > 1)
    })
    .as_deref()
}

/// `text` with the user's home folder as `~`: its name is usually the person's.
fn without_home(text: &str) -> String {
    match home() {
        Some(h) => replace_home(text, h),
        None => text.to_string(),
    }
}

fn replace_home(text: &str, home: &str) -> String {
    let mut out = text.replace(home, "~");
    if home.contains('\\') {
        out = out.replace(&home.replace('\\', "/"), "~");
    }
    out
}

fn append(path: &Path, entry: &str) -> std::io::Result<()> {
    if std::fs::metadata(path).map_or(0, |m| m.len()) + entry.len() as u64 > CAP {
        let _ = std::fs::rename(path, old(path));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(entry.as_bytes())
}

fn old(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// The log's last `n` lines, oldest first, from the file set aside too when the current one is
/// short. Empty when there is no log.
pub fn tail(data_dir: &Path, n: usize) -> Vec<String> {
    tail_of(Some(&data_dir.join(FILE)), n)
}

fn tail_of(path: Option<&Path>, n: usize) -> Vec<String> {
    let Some(path) = path else { return Vec::new() };
    let read = |p: &Path| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let current = read(path);
    let mut lines: Vec<&str> = current.lines().collect();
    let older;
    if lines.len() < n {
        older = read(&old(path));
        lines = older.lines().chain(current.lines()).collect();
    }
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

fn entry(info: &PanicHookInfo, now: SystemTime) -> String {
    let thread = std::thread::current();
    let message = info.payload_as_str().unwrap_or("(no message)");
    let place = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
    format!(
        "{} {} {}: thread '{}' panicked at {place}:\n{}\n",
        timestamp(now),
        program(),
        env!("CARGO_PKG_VERSION"),
        thread.name().unwrap_or("<unnamed>"),
        without_home(message).trim_end()
    )
}

/// A crash entry with the log lines before it, indented so none starts an entry, and the blank
/// line that ends it.
fn with_log(entry: String, log: &[String]) -> String {
    let mut out = entry;
    if !log.is_empty() {
        out.push_str("Last lines of the log:\n");
        for l in log {
            out.push_str("  ");
            out.push_str(l);
            out.push('\n');
        }
    }
    out.push('\n');
    out
}

/// UTC, as `2026-10-18 14:30:05Z`, without a date library.
pub fn timestamp(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z", rest / 3_600, rest % 3_600 / 60, rest % 60)
}

/// The seconds since 1970 a [`timestamp`] stands for: its inverse, for the crash count.
fn parse_timestamp(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, min, sec) = (n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || sec > 60 {
        return None;
    }
    // A civil date to days (the same algorithm, the other way).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3_600 + min * 60 + sec).ok()
}

fn append_trimmed(path: &Path, entry: &str) -> std::io::Result<()> {
    let mut log = std::fs::read(path).unwrap_or_default();
    log.extend_from_slice(entry.as_bytes());
    std::fs::write(path, trimmed(&log))
}

/// The last `CRASH_KEEP` bytes, from the start of an entry (entries end in a blank line).
fn trimmed(log: &[u8]) -> &[u8] {
    if log.len() <= CRASH_KEEP {
        return log;
    }
    let tail = &log[log.len() - CRASH_KEEP..];
    match tail.windows(2).position(|w| w == b"\n\n") {
        Some(i) => &tail[i + 2..],
        None => tail,
    }
}

/// How many times this program crashed in the last `within`, by `crash.log`.
pub fn crashes_since(data_dir: &Path, within: Duration) -> usize {
    let log = std::fs::read(data_dir.join(CRASH_FILE)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    count_crashes(&log, &program(), now.saturating_sub(within.as_secs()))
}

/// The entries in a crash log by `program` from `since` on. Each entry starts with its time and
/// the program's name, after a blank line.
fn count_crashes(log: &str, program: &str, since: u64) -> usize {
    log.split("\n\n")
        .filter_map(|e| {
            let head = e.trim_start_matches('\n').lines().next()?;
            let time = parse_timestamp(head.get(..20)?)?;
            let who = head.get(21..)?.split(' ').next()?;
            (who == program && time >= since).then_some(())
        })
        .count()
}

/// Notes that the resident process stayed down after crashing too often, for the window.
pub fn mark_stopped(data_dir: &Path) {
    let _ = std::fs::write(data_dir.join(STOPPED_FILE), timestamp(SystemTime::now()));
}

/// Whether the resident process stayed down after crashing too often since the window last
/// said so. Said once: the note is removed.
pub fn take_stopped(data_dir: &Path) -> bool {
    std::fs::remove_file(data_dir.join(STOPPED_FILE)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn timestamps_are_utc_dates() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01 00:00:00Z");
        assert_eq!(timestamp(at(951_782_400)), "2000-02-29 00:00:00Z");
        assert_eq!(timestamp(at(1_792_333_805)), "2026-10-18 14:30:05Z");
    }

    #[test]
    fn timestamps_read_back() {
        for secs in [0, 951_782_400, 1_792_333_805, 1_709_164_799, 4_102_444_800] {
            assert_eq!(parse_timestamp(&timestamp(at(secs))), Some(secs), "{}", timestamp(at(secs)));
        }
        assert_eq!(parse_timestamp("2026-13-01 00:00:00Z"), None);
        assert_eq!(parse_timestamp("thread 'main' panicked"), None);
    }

    #[test]
    fn the_crash_log_keeps_its_last_whole_entries() {
        let path = std::env::temp_dir().join(format!("oc-crash-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let entry = |i: usize| format!("entry {i}\n{}\n\n", "x".repeat(1_000));
        for i in 0..200 {
            append_trimmed(&path, &entry(i)).unwrap();
        }
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.len() <= CRASH_KEEP);
        assert!(log.starts_with("entry "), "starts on an entry");
        assert!(log.ends_with(&entry(199)));
        assert!(!log.contains(&entry(0)));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_log_is_set_aside_past_its_cap_and_its_tail_spans_both() {
        let dir = std::env::temp_dir().join(format!("oc-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let line = |i: usize| format!("line {i:05} {}\n", "x".repeat(500));
        let count = 2 * CAP as usize / line(0).len();
        for i in 0..count {
            append(&path, &line(i)).unwrap();
        }
        assert!(std::fs::metadata(&path).unwrap().len() <= CAP);
        assert!(std::fs::metadata(old(&path)).unwrap().len() <= CAP);
        let last = tail(&dir, 3);
        assert_eq!(last, (count - 3..count).map(|i| line(i).trim_end().to_string()).collect::<Vec<_>>());
        // Just after the log was set aside, the lines before come from the older file.
        std::fs::rename(&path, old(&path)).unwrap();
        append(&path, &line(count)).unwrap();
        assert_eq!(tail(&dir, 2), [line(count - 1).trim_end(), line(count).trim_end()]);
        assert!(tail(&dir.join("missing"), 5).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_home_folder_is_left_out() {
        assert_eq!(replace_home(r"could not read C:\Users\ana\AppData\x", r"C:\Users\ana"), r"could not read ~\AppData\x");
        assert_eq!(replace_home("C:/Users/ana/x and /home/bo", r"C:\Users\ana"), "~/x and /home/bo");
        assert_eq!(replace_home("/home/bo/.local/share", "/home/bo"), "~/.local/share");
    }

    #[test]
    fn a_message_is_one_entry() {
        assert_eq!(one_entry("first\n\nsecond\n"), "first\n    second");
        let entry = with_log(
            "2026-10-18 14:30:05Z open-controller 0.9.13: thread 'main' panicked at a.rs:1:1:\nboom\n".into(),
            &["2026-10-18 14:30:04Z open-controller: x".into()],
        );
        assert!(entry.ends_with("\n  2026-10-18 14:30:04Z open-controller: x\n\n"), "{entry}");
        assert_eq!(count_crashes(&entry, "open-controller", 0), 1, "the log lines in it are not entries");
    }

    #[test]
    fn crashes_are_counted_by_program_and_time() {
        let entry = |secs: u64, program: &str| {
            with_log(
                format!("{} {program} 0.9.13: thread 'engine' panicked at e.rs:1:1:\nboom\n", timestamp(at(secs))),
                &[format!("{} {program}: a line", timestamp(at(secs - 1)))],
            )
        };
        let now = 1_792_333_805;
        let log: String = [
            entry(now - 3_600, "open-controller"),
            entry(now - 500, "open-controller"),
            entry(now - 400, "open-controller-ui"),
            entry(now - 60, "open-controller"),
            entry(now, "open-controller"),
        ]
        .concat();
        assert_eq!(count_crashes(&log, "open-controller", now - 600), 3);
        assert_eq!(count_crashes(&log, "open-controller-ui", now - 600), 1);
        assert_eq!(count_crashes(&log, "open-controller", now - 30), 1);
        assert_eq!(count_crashes("", "open-controller", 0), 0);
        // A log from before the entries had a blank line in front: the first one counts too.
        assert_eq!(count_crashes(&format!("\n{}", entry(now, "open-controller")), "open-controller", now), 1);
    }

    #[test]
    fn the_stopped_note_is_said_once() {
        let dir = std::env::temp_dir().join(format!("oc-stopped-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!take_stopped(&dir));
        mark_stopped(&dir);
        assert!(take_stopped(&dir));
        assert!(!take_stopped(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
