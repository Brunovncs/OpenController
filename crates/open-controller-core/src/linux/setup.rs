//! The one thing Linux needs set up as root: a udev rule that lets the signed-in user create
//! virtual controllers (`/dev/uinput`), read their motion sensors, and read the HID reports of
//! known controllers, which carry their extra buttons, gyro and light. The access goes to whoever
//! is at the seat (`uaccess`), as Steam's own rules do, and only for controllers in the model
//! table, so no keyboard's raw reports become readable. Those `hidraw` nodes, and the gamepad
//! nodes beside them, also belong to the user who set the rule up, so OpenController can close
//! them to games while it hides a controller.
//!
//! A package (.deb, .rpm, AUR) installs the same rule without an owner under `/usr/lib`, since it
//! is written for no one user. Everything works with it except closing `hidraw` nodes while
//! hiding, so once a known controller is connected the rule is offered for this user too. It goes
//! to `/etc` under the same name, which udev reads instead of the packaged one.

use crate::flydigi::V2_VENDOR;
use crate::models::{self, MODELS, WHOLE_VENDORS};
use std::collections::BTreeSet;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub const RULE_PATH: &str = "/etc/udev/rules.d/70-open-controller.rules";
/// Where packages put the rule.
pub const PACKAGED_RULE_PATH: &str = "/usr/lib/udev/rules.d/70-open-controller.rules";
/// Loads uinput at boot on systems that build it as a module and load it on demand only.
pub const MODULES_PATH: &str = "/etc/modules-load.d/open-controller.conf";

/// Goes up when the rule's lines change, not when the model table does: a controller added since
/// the rule was written only asks for it again once one is connected (see [`rule_state`]). 1 was
/// the rule before it carried a format; 2 added the motion sensors of virtual controllers and the
/// gamepad nodes of known controllers.
const FORMAT: u32 = 2;

/// The rule for the user running OpenController.
pub fn rule() -> String {
    rule_for(Some(unsafe { libc::getuid() }))
}

/// The rule a package installs, for whoever is at the seat.
pub fn packaged_rule() -> String {
    rule_for(None)
}

fn rule_for(owner: Option<libc::uid_t>) -> String {
    let mut out = format!(
        "# OpenController: virtual controllers for the user at the seat, and the HID reports of\n\
         # known controllers. Written by OpenController; remove this file to undo.\n\
         # Format {FORMAT}\n\
         KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"\n\
         SUBSYSTEM==\"input\", KERNEL==\"event*\", ATTRS{{phys}}==\"{}*\", ATTRS{{name}}==\"* Motion Sensors\", TAG+=\"uaccess\"\n",
        super::uinput::PHYS
    );
    let rest: BTreeSet<(u16, u16)> =
        MODELS.iter().filter(|m| !WHOLE_VENDORS.contains(&m.vendor())).map(|m| (m.vendor(), m.product())).collect();
    let devices: Vec<String> =
        WHOLE_VENDORS.iter().map(|v| format!("*:{v:04X}:*")).chain(rest.iter().map(|(v, p)| format!("*:{v:04X}:{p:04X}.*"))).collect();
    let owner_key = owner.map(|uid| format!(" OWNER=\"{uid}\",")).unwrap_or_default();
    for d in &devices {
        out += &format!("KERNEL==\"hidraw*\", KERNELS==\"{d}\",{owner_key} TAG+=\"uaccess\"\n");
    }
    // The gamepad nodes the kernel makes beside `hidraw`, so OpenController can close them too.
    // Only the user's rule needs them: the system already lets the seat user read gamepads.
    if owner.is_some() {
        for d in &devices {
            out += &format!(
                "SUBSYSTEM==\"input\", KERNEL==\"event*|js*\", ENV{{ID_INPUT_JOYSTICK}}==\"1\", KERNELS==\"{d}\",{owner_key} TAG+=\"uaccess\"\n"
            );
        }
        // A newer Flydigi's other gamepad node is not beside its `hidraw` node: `xpad` makes it of
        // another USB interface, with no HID device to tell it by.
        out += &format!(
            "SUBSYSTEM==\"input\", KERNEL==\"event*|js*\", ENV{{ID_INPUT_JOYSTICK}}==\"1\", ATTRS{{idVendor}}==\"{V2_VENDOR:04x}\",{owner_key} TAG+=\"uaccess\"\n"
        );
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleState {
    Missing,
    /// Written by an older version in another format, or for another user, or a controller
    /// connected now is one it does not cover.
    Outdated,
    Current,
}

/// Whether the rule needs writing. A rule of this format for this user is current, whatever
/// controllers it lists, until a known controller is connected whose `hidraw` node this user
/// does not own: one the rule's version did not know yet, or any under the packaged rule.
pub fn rule_state() -> RuleState {
    let uid = unsafe { libc::getuid() };
    match std::fs::read_to_string(RULE_PATH) {
        Ok(rule) if is_current(&rule, uid) && !uncovered(uid) => RuleState::Current,
        Ok(_) => RuleState::Outdated,
        Err(_) if Path::new(PACKAGED_RULE_PATH).exists() => {
            if uncovered(uid) {
                RuleState::Outdated
            } else {
                RuleState::Current
            }
        }
        Err(_) => RuleState::Missing,
    }
}

fn is_current(rule: &str, uid: libc::uid_t) -> bool {
    let format = format!("# Format {FORMAT}");
    rule.lines().any(|l| l == format) && rule.contains(&format!("OWNER=\"{uid}\""))
}

/// Whether a known controller is connected whose `hidraw` node is not this user's: then this
/// user may not be able to read it, and cannot close it to games while it is hidden.
fn uncovered(uid: libc::uid_t) -> bool {
    hidraw_uncovered(uid) || flydigi_uncovered(uid)
}

/// The same for the gamepad node `xpad` makes for a newer Flydigi, which rules from before 1.0.6
/// left out.
fn flydigi_uncovered(uid: libc::uid_t) -> bool {
    let Ok(nodes) = std::fs::read_dir("/sys/class/input") else { return false };
    nodes.flatten().filter(|n| n.file_name().to_string_lossy().starts_with("event")).any(|n| {
        let input = n.path().join("device");
        let vendor = std::fs::read_to_string(input.join("id/vendor")).unwrap_or_default();
        u16::from_str_radix(vendor.trim(), 16) == Ok(V2_VENDOR)
            && std::fs::read_link(input.join("device/driver")).is_ok_and(|d| d.ends_with("xpad"))
            && std::fs::metadata(Path::new("/dev/input").join(n.file_name())).is_ok_and(|m| m.uid() != uid)
    })
}

fn hidraw_uncovered(uid: libc::uid_t) -> bool {
    let Ok(nodes) = std::fs::read_dir("/sys/class/hidraw") else { return false };
    nodes.flatten().any(|n| {
        let uevent = std::fs::read_to_string(n.path().join("device/uevent")).unwrap_or_default();
        hid_ids(&uevent).is_some_and(|(v, p)| is_known(v, p))
            && std::fs::metadata(Path::new("/dev").join(n.file_name())).is_ok_and(|m| m.uid() != uid)
    })
}

/// The ids in a HID device's `uevent`: `HID_ID=0003:0000054C:000005C4`.
fn hid_ids(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').skip(1).map(|h| u32::from_str_radix(h, 16).ok().and_then(|n| u16::try_from(n).ok()));
    Some((parts.next()??, parts.next()??))
}

/// Whether the rule covers a device with these ids.
fn is_known(vendor: u16, product: u16) -> bool {
    WHOLE_VENDORS.contains(&vendor) || models::model(vendor, product).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    /// The password dialog was dismissed.
    Cancelled,
    /// The password could not be asked: no polkit agent is running, or polkit refused.
    NoAuthorization,
    /// The same on SteamOS, where the user has no password until they set one.
    NoPassword,
    /// The rule is in place, but the kernel has no uinput, so no controller can be made.
    NoUinput,
}

/// Exit codes of the setup script, clear of those of `sh` (126, 127) and `pkexec`.
const NO_UINPUT: i32 = 3;
const NOT_WRITTEN: i32 = 4;
const NOT_APPLIED: i32 = 5;

/// What runs as root: the rule comes in on standard input, so no file another user could swap
/// stands between this program and root.
fn script() -> String {
    format!(
        "umask 022; cat > {RULE_PATH}.new && mv -f {RULE_PATH}.new {RULE_PATH} && printf 'uinput\\n' > {MODULES_PATH} || exit {NOT_WRITTEN}; \
         modprobe uinput 2>/dev/null; \
         udevadm control --reload-rules && udevadm trigger || exit {NOT_APPLIED}; \
         [ -e /dev/uinput ] || exit {NO_UINPUT}"
    )
}

fn outcome(code: Option<i32>) -> Result<Outcome, String> {
    match code {
        Some(0) => Ok(Outcome::Installed),
        Some(NO_UINPUT) => Ok(Outcome::NoUinput),
        Some(126) => Ok(Outcome::Cancelled),
        Some(127) => Ok(Outcome::NoAuthorization),
        Some(NOT_WRITTEN) => Err("the rule could not be written".into()),
        Some(NOT_APPLIED) => Err("udev did not reload the rules".into()),
        other => Err(format!("the setup ended with code {}", other.unwrap_or(-1))),
    }
}

/// Writes the rule as root through polkit, which asks for the password, and applies it to the
/// devices already connected.
pub fn install_rule() -> Result<Outcome, String> {
    let child = crate::proc::hidden("pkexec").args(["/bin/sh", "-c", &script()]).stdin(std::process::Stdio::piped()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Outcome::NoAuthorization),
        Err(e) => return Err(format!("pkexec: {e}")),
    };
    if let Some(mut stdin) = child.stdin.take() {
        // Fails when pkexec ends without running the script; its exit code says why.
        let _ = stdin.write_all(rule().as_bytes());
    }
    let status = child.wait().map_err(|e| format!("pkexec: {e}"))?;
    match outcome(status.code()) {
        Ok(Outcome::NoAuthorization) if std::fs::read_to_string("/etc/os-release").is_ok_and(|r| is_steamos(&r)) => Ok(Outcome::NoPassword),
        other => other,
    }
}

/// The Steam Deck's `deck` user has no password by default, so polkit has nothing to check.
fn is_steamos(os_release: &str) -> bool {
    os_release.lines().any(|l| matches!(l.trim(), "ID=steamos" | "ID=\"steamos\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_covers_uinput_and_known_controllers_only() {
        let r = rule_for(Some(1000));
        assert!(r.contains("KERNEL==\"uinput\""));
        assert!(r.contains("KERNELS==\"*:054C:*\""));
        // An 8BitDo pad is covered by its maker, a HORI pad by its own ids.
        assert!(!r.contains("2DC8:3106"));
        assert!(r.contains("KERNELS==\"*:0F0D:00C1.*\""));
        assert!(r.lines().all(|l| l.starts_with('#') || l.contains("TAG+=\"uaccess\"")));
        assert!(r.lines().filter(|l| l.contains("hidraw")).all(|l| l.contains("OWNER=\"1000\"")));
        assert!(r.contains("ATTRS{phys}==\"open-controller/*\", ATTRS{name}==\"* Motion Sensors\""));
        assert!(!r.contains("MODE="), "no node is opened to everyone");
        // Gamepad nodes of the same controllers, and no keyboard's or sensor's.
        let gamepads: Vec<&str> = r.lines().filter(|l| l.contains("KERNEL==\"event*|js*\"")).collect();
        assert_eq!(gamepads.len(), r.lines().filter(|l| l.contains("hidraw")).count() + 1);
        assert!(gamepads.last().unwrap().contains("ATTRS{idVendor}==\"37d7\""), "a Flydigi's node from xpad");
        assert!(gamepads.iter().all(|l| l.contains("ENV{ID_INPUT_JOYSTICK}==\"1\"") && l.contains("OWNER=\"1000\"")));
        assert!(r.contains("KERNEL==\"event*|js*\", ENV{ID_INPUT_JOYSTICK}==\"1\", KERNELS==\"*:0F0D:00C1.*\""));
        let packaged = packaged_rule();
        assert!(!packaged.contains("OWNER="));
        assert!(!packaged.contains("event*|js*"), "the system already gives gamepads to the seat");
        assert_eq!(packaged.lines().count(), r.lines().count() - gamepads.len());
        assert!(packaged.contains("KERNELS==\"*:0F0D:00C1.*\", TAG+=\"uaccess\""));
    }

    #[test]
    fn a_rule_is_current_by_its_format_and_owner() {
        let r = rule_for(Some(1000));
        assert!(is_current(&r, 1000));
        assert!(!is_current(&r, 1001), "written for another user");
        // One controller fewer than this version knows is still this format.
        let older: String = r.lines().filter(|l| !l.contains("0F0D:00C1")).map(|l| format!("{l}\n")).collect();
        assert!(is_current(&older, 1000));
        let unversioned = r.replace(&format!("# Format {FORMAT}\n"), "");
        assert!(!is_current(&unversioned, 1000));
        assert!(!is_current(&packaged_rule(), 1000));
    }

    #[test]
    fn hid_ids_from_uevent() {
        let uevent = "DRIVER=playstation\nHID_ID=0003:0000054C:000005C4\nHID_NAME=Sony Interactive Entertainment Wireless Controller\n";
        assert_eq!(hid_ids(uevent), Some((0x054C, 0x05C4)));
        assert_eq!(hid_ids("HID_ID=0005:000004B4:00002411\n"), Some((0x04B4, 0x2411)));
        assert_eq!(hid_ids("HID_NAME=x\n"), None);
        assert!(is_known(0x054C, 0x1234), "a maker the rule covers whole");
        assert!(is_known(0x0F0D, 0x00C1) && !is_known(0x046D, 0xC52B));
    }

    #[test]
    fn setup_results() {
        assert_eq!(outcome(Some(0)), Ok(Outcome::Installed));
        assert_eq!(outcome(Some(126)), Ok(Outcome::Cancelled));
        assert_eq!(outcome(Some(127)), Ok(Outcome::NoAuthorization));
        assert_eq!(outcome(Some(NO_UINPUT)), Ok(Outcome::NoUinput));
        assert!(outcome(Some(NOT_WRITTEN)).is_err());
        assert!(outcome(None).is_err());
        assert!(!script().contains("/tmp"), "the rule comes in on standard input");
    }

    #[test]
    fn steamos_is_recognised() {
        assert!(is_steamos("NAME=\"SteamOS\"\nID=steamos\nID_LIKE=arch\n"));
        assert!(is_steamos("ID=\"steamos\"\n"));
        assert!(!is_steamos("ID=arch\nID_LIKE=steamos\n"));
    }
}
