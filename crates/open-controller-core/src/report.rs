//! A report on one controller, for when it misbehaves or OpenController does not know it: what
//! SDL and the system say about it, gathered only when the user asks, shown to them in full and
//! sent only when they press Send. It goes to the website, which emails it to the maintainer, so
//! the controller can be added or fixed without having it in hand. Nothing in it tells one person
//! or one unit from another: no serial numbers, no Bluetooth addresses, no device instance ids.

use crate::net::{NetError, Request, Timing};
use serde::{Deserialize, Serialize};

/// Where reports go. `OPEN_CONTROLLER_REPORT_URL` replaces it, to try a local copy of the site.
pub const ENDPOINT: &str = "https://opencontroller.com.br/api/report";

/// The most a report may hold, so a runaway log cannot make a huge request.
pub const MAX_LEN: usize = 24_000;

/// What SDL and the system say about one connected controller.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub vendor: u16,
    pub product: u16,
    /// The device's release number (USB `bcdDevice`), which often tells hardware revisions apart.
    pub version: u16,
    pub firmware: u16,
    /// SDL's name for the joystick, before OpenController renames it.
    pub joystick_name: String,
    pub gamepad_name: Option<String>,
    /// SDL's id for the device: bus, ids, version and which of its drivers reads it.
    pub guid: String,
    /// The device path up to its ids (`\\?\HID#VID_054C&PID_09CC&MI_03`), without the parts that
    /// tell one unit from another.
    pub path: String,
    pub gamepad_type: String,
    pub real_type: String,
    pub joystick_type: String,
    pub connection: String,
    /// SDL's mapping from the joystick's buttons and axes to the gamepad's, `None` without one.
    pub mapping: Option<String>,
    pub axes: i32,
    pub buttons: i32,
    pub hats: i32,
    pub balls: i32,
    pub touchpads: i32,
    pub sensors: Vec<String>,
    pub capabilities: Vec<String>,
    /// The device and its parents up to the USB or Bluetooth device, as Device Manager names them.
    pub devices: Vec<String>,
    /// For a controller read through XInput, which gives no device to look up: the devices
    /// XInput's drivers run, one of which is this controller.
    #[serde(default)]
    pub xinput_devices: Vec<String>,
    /// On Linux, the controller's device nodes: who owns each, its mode and the programs that
    /// have it open. Hiding a controller closes them to games.
    #[serde(default)]
    pub nodes: Vec<String>,
}

/// A controller's facts and what the resident process saw happen lately, as it hands them to
/// the window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnosis {
    pub facts: Facts,
    /// Controllers coming and going since the resident process started, oldest first.
    pub log: Vec<String>,
    /// `None` for a controller without a gyro.
    #[serde(default)]
    pub gyro: Option<GyroFacts>,
    /// `None` for a controller without a light bar.
    #[serde(default)]
    pub light: Option<LightFacts>,
    #[serde(default)]
    pub rumble: Option<RumbleFacts>,
    /// Which of its profiles is in use and what put it there, `None` for one without profiles.
    #[serde(default)]
    pub profile: Option<String>,
    /// Programs running that read controllers too (see [`CONTROLLER_PROGRAMS`]): the usual reason
    /// a game sees a controller twice, or a light or rumble is not the one set.
    #[serde(default)]
    pub programs: Vec<String>,
    /// On Windows, the programs HidHide lets see hidden controllers, by file name. `None` where
    /// there is no HidHide to ask.
    #[serde(default)]
    pub hidhide_allowed: Option<Vec<String>>,
}

/// The light bar of a controller, as the engine sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightFacts {
    /// The profile's light, as `Debug` prints it, and its brightness in percent.
    pub wanted: String,
    pub brightness: u8,
    /// Whether OpenController sets it now: not while the controller is left native to games.
    pub ours: bool,
    /// The colour last sent, how long after the controller arrived the first one went, and how
    /// many went since.
    pub last: Option<[u8; 3]>,
    pub first_after_ms: Option<u64>,
    pub sent: u32,
}

/// What games asked of a controller's rumble, to tell a game that asks for none from a controller
/// that does not shake.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RumbleFacts {
    /// Whether it comes through OpenController's virtual controller.
    pub ours: bool,
    /// How many times since the controller arrived a game's rumble was passed on to it, not
    /// counting the stops.
    pub times: u32,
    /// The last one, as the large and the small motor, and how long ago it was.
    pub last: Option<(u8, u8)>,
    pub last_ago_ms: Option<u64>,
    /// How strongly the profile in use passes it on, in percent.
    pub strength: u8,
    /// The effects the profile in use gives its triggers, `None` for one without such triggers.
    pub triggers: Option<String>,
}

/// Programs that read controllers themselves, by file name as [`crate::proc::running`] matches
/// them: remappers, Steam, streaming hosts.
#[cfg(windows)]
pub const CONTROLLER_PROGRAMS: &[&str] = &[
    "steam.exe",
    "ds4windows.exe",
    "dsx.exe",
    "rewasd.exe",
    "rewasdengine.exe",
    "x360ce.exe",
    "joytokey.exe",
    "antimicrox.exe",
    "betterjoy.exe",
    "inputmapper.exe",
    "parsecd.exe",
    // Wii Remotes and Wii U Pro Controllers, and the makers' own app for SCUF.
    "touchmote.exe",
    "wiinusoft.exe",
    "wiinupro.exe",
    "icue.exe",
];
#[cfg(not(windows))]
pub const CONTROLLER_PROGRAMS: &[&str] = &["steam", "antimicrox", "inputplumber", "joycond"];

/// Where the gyro of a controller stands, as the engine sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GyroFacts {
    /// The gyro mode of the profile in use, as `Debug` prints it.
    pub mode: String,
    /// Whether OpenController asked for its reports, whether SDL has them on, and SDL's error
    /// when turning them on failed.
    pub wanted: bool,
    pub enabled: bool,
    pub error: Option<String>,
    /// For a DualShock 3 whose motion OpenController reads itself: the byte order it found, the
    /// last raw words, the gyro's learnt rest and failed reads, so the experimental reading can
    /// be checked against a real controller.
    #[serde(default)]
    pub sixaxis: Option<String>,
    /// For a Flydigi Apex 2, whose air mouse is its gyro: the last motion it read and what it last
    /// said of itself, so the guessed scale and directions can be checked.
    #[serde(default)]
    pub air_mouse: Option<String>,
    /// What games are sent besides an Xbox controller's input, as `Debug` prints it.
    #[serde(default)]
    pub output: Option<String>,
}

/// Cuts a device path down to its first two parts (`\\?\HID#VID_054C&PID_09CC&MI_03`): what
/// follows on Windows is an instance id, which can hold a Bluetooth address.
pub fn model_path(path: &str) -> String {
    let kept = if path.contains('#') { path.split('#').take(2).collect::<Vec<_>>().join("#") } else { path.to_string() };
    without_address(&kept)
}

/// Blanks the Bluetooth address a Bluetooth LE controller carries after its ids, in its path and
/// its parents' ids (`..._REV&0509_c83f26a1b2c3&Col01`, `BTHLE\Dev_c83f26a1b2c3`): twelve hex
/// digits after an underscore. A GUID's last twelve follow a hyphen and stay.
pub fn without_address(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let run = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
        if run == 0 {
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        out.push_str(if run == 12 && out.ends_with('_') { "xxxxxxxxxxxx" } else { &rest[..run] });
        rest = &rest[run..];
    }
    out
}

/// What the user adds and what the window knows, sent with the text of the report.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Submission {
    /// `"app"`: the website tells reports from the app apart from requests made on the site.
    pub source: &'static str,
    pub version: String,
    pub system: String,
    pub lang: String,
    /// `Name (vvvv:pppp)`, for the email's subject.
    pub controller: String,
    /// The model the user says it is.
    pub model: String,
    pub message: String,
    pub email: String,
    pub report: String,
}

/// The system's name and version, such as `Windows 11 (10.0.26200)`, `Linux (Ubuntu 22.04.5 LTS,
/// kernel 6.8.0)` or `macOS (12.7.6, Darwin 21.6.0)`.
pub fn system() -> String {
    #[cfg(windows)]
    {
        let out =
            cmd().args(["/d", "/c", "ver"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        windows_name(&out)
    }
    #[cfg(not(windows))]
    {
        let ask = |program: &str, arg: &str| {
            crate::proc::hidden(program)
                .arg(arg)
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default()
        };
        let kernel = ask("uname", "-r");
        if cfg!(target_os = "macos") {
            return unix_name("macOS", &ask("sw_vers", "-productVersion"), &format!("Darwin {kernel}"));
        }
        // Inside a Flatpak, `/etc` is the runtime's and the system's own file is here.
        let release = ["/run/host/os-release", "/etc/os-release"].iter().find_map(|p| std::fs::read_to_string(p).ok());
        unix_name(&ask("uname", "-s"), &release.map(|r| distribution(&r)).unwrap_or_default(), &format!("kernel {kernel}"))
    }
}

#[cfg_attr(windows, allow(dead_code))]
fn unix_name(name: &str, version: &str, kernel: &str) -> String {
    if version.is_empty() { format!("{name} ({kernel})") } else { format!("{name} ({version}, {kernel})") }
}

/// A Linux distribution's name and version, from its `os-release` file.
#[cfg_attr(windows, allow(dead_code))]
fn distribution(release: &str) -> String {
    let value = |key: &str| {
        let line = release.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))?;
        Some(line.trim().trim_matches(['"', '\'']).to_string()).filter(|v| !v.is_empty())
    };
    // Kept short: the whole name has to fit in the website's field.
    value("PRETTY_NAME").or_else(|| value("NAME")).unwrap_or_default().chars().take(40).collect()
}

/// From what `ver` prints, "Microsoft Windows [Version 10.0.26200.1234]" in the system's language,
/// to `Windows 11 (10.0.26200.1234)`: Windows 11 is the one from build 22000 on.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_name(ver: &str) -> String {
    let version = ver.split(|c: char| c.is_whitespace() || c == '[' || c == ']').find(|w| w.split('.').count() >= 3).unwrap_or("");
    let build: u32 = version.split('.').nth(2).and_then(|b| b.parse().ok()).unwrap_or(0);
    let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
    if version.is_empty() { "Windows".to_string() } else { format!("{name} ({version})") }
}

#[cfg(windows)]
fn cmd() -> std::process::Command {
    let exe = std::env::var_os("ComSpec").map(std::path::PathBuf::from).unwrap_or_else(|| crate::proc::system32("cmd.exe"));
    crate::proc::hidden(exe)
}

/// Sends a report to the website. Blocks for up to 20 seconds; run it away from the interface.
/// The body goes through curl's standard input, so no command line limit or quoting applies.
pub fn send(s: &Submission) -> Result<(), NetError> {
    let url = std::env::var("OPEN_CONTROLLER_REPORT_URL").unwrap_or_else(|_| ENDPOINT.to_string());
    let body = serde_json::to_vec(s).map_err(|e| NetError::Other(e.to_string()))?;
    Request::post_json(&url, body).timing(Timing::Quick).user_agent(&format!("open-controller/{}", s.version)).send().map(drop)
}

/// A line of the log as a report may carry it: without the Bluetooth addresses and serial
/// numbers that would tell one controller from another.
pub fn scrub(line: &str) -> String {
    let line = without_address(line);
    let mut out = String::with_capacity(line.len());
    let mut rest = line.as_str();
    while let Some(i) = rest.find("serial:") {
        let (before, after) = rest.split_at(i + "serial:".len());
        out.push_str(before);
        let len = after.bytes().take_while(u8::is_ascii_alphanumeric).count();
        if len > 0 {
            out.push_str("xxxx");
        }
        rest = &after[len..];
    }
    out.push_str(rest);
    mac_blanked(&out)
}

/// Blanks addresses written as `c8:3f:26:a1:b2:c3` (or with hyphens), as Linux and logs do.
fn mac_blanked(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let is_mac = b.len() - i >= 17
            && (0..6).all(|k| b[i + 3 * k].is_ascii_hexdigit() && b[i + 3 * k + 1].is_ascii_hexdigit())
            && (0..5).all(|k| b[i + 3 * k + 2] == b':' || b[i + 3 * k + 2] == b'-')
            && (i == 0 || !b[i - 1].is_ascii_hexdigit())
            && b.get(i + 17).is_none_or(|c| !c.is_ascii_hexdigit());
        if is_mac {
            out.push_str("xx:xx:xx:xx:xx:xx");
            i += 17;
        } else {
            let c = s[i..].chars().next().unwrap_or_default();
            out.push(c);
            i += c.len_utf8().max(1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_lose_their_instance() {
        assert_eq!(
            model_path(
                r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&05c4#9&2c3c6d1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
            ),
            r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&05c4"
        );
        assert_eq!(model_path("/dev/input/event12"), "/dev/input/event12");
        assert_eq!(model_path("XInput#0"), "XInput#0");
    }

    #[test]
    fn bluetooth_le_addresses_are_blanked() {
        assert_eq!(
            model_path(
                r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_c83f26a1b2c3&Col01#a&1b2c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
            ),
            r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_xxxxxxxxxxxx&Col01"
        );
        assert_eq!(without_address(r"BTHLE\Dev_C83F26A1B2C3"), r"BTHLE\Dev_xxxxxxxxxxxx");
        assert_eq!(
            without_address("USB\\VID_054C&PID_09CC&MI_03 \"Wireless Controller\""),
            "USB\\VID_054C&PID_09CC&MI_03 \"Wireless Controller\""
        );
    }

    #[test]
    fn log_lines_lose_what_tells_a_unit_apart() {
        assert_eq!(scrub("slot 1 handed over to \"serial:e417d8bc366c\""), "slot 1 handed over to \"serial:xxxx\"");
        assert_eq!(scrub("disconnect C8:3F:26:A1:B2:C3 now"), "disconnect xx:xx:xx:xx:xx:xx now");
        assert_eq!(scrub(r"BTHLE\Dev_c83f26a1b2c3 and 2026-10-18 14:30:05Z"), r"BTHLE\Dev_xxxxxxxxxxxx and 2026-10-18 14:30:05Z");
        assert_eq!(
            scrub("joystick added 054c:09cc \"Wireless Controller\" ünïcode"),
            "joystick added 054c:09cc \"Wireless Controller\" ünïcode"
        );
    }

    #[test]
    fn windows_in_any_language() {
        assert_eq!(windows_name("\r\nMicrosoft Windows [versão 10.0.26200.6584]\r\n"), "Windows 11 (10.0.26200.6584)");
        assert_eq!(windows_name("Microsoft Windows [Version 10.0.19045.5737]"), "Windows 10 (10.0.19045.5737)");
        assert_eq!(windows_name(""), "Windows");
    }

    #[test]
    fn linux_and_macos_say_which_version() {
        let ubuntu = "NAME=\"Ubuntu\"\nVERSION_ID=\"22.04\"\nPRETTY_NAME=\"Ubuntu 22.04.5 LTS\"\n";
        assert_eq!(unix_name("Linux", &distribution(ubuntu), "kernel 6.8.0"), "Linux (Ubuntu 22.04.5 LTS, kernel 6.8.0)");
        assert_eq!(distribution("NAME=Arch\nPRETTY_NAME=\n"), "Arch");
        assert_eq!(unix_name("Linux", &distribution("ID=x"), "kernel 6.8.0"), "Linux (kernel 6.8.0)");
        assert_eq!(unix_name("macOS", "12.7.6", "Darwin 21.6.0"), "macOS (12.7.6, Darwin 21.6.0)");
        // What the website keeps of it.
        assert!(!system().is_empty() && system().len() <= 80, "{}", system());
    }
}
