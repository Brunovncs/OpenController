//! What sysfs says about a device SDL opened: the HID device behind a `hidraw` node, its event
//! nodes, its bus, and whether it is one of OpenController's own virtual controllers.

use std::path::{Path, PathBuf};

/// `/dev/hidraw3` -> `hidraw3`, `/dev/input/event7` -> `event7`.
fn node(path: &str, prefix: &str) -> Option<String> {
    let name = path.strip_prefix("/dev/")?.trim_start_matches("input/");
    name.starts_with(prefix).then(|| name.to_string())
}

/// The HID device a `hidraw` node belongs to (`/sys/devices/.../0005:054C:0CE6.0009`), which is
/// what hiding works on. `None` for a controller SDL reads through its event node: grabbing that
/// node would take it from SDL too.
pub fn instance_id(path: &str) -> Option<String> {
    let n = node(path, "hidraw")?;
    let dir = std::fs::canonicalize(format!("/sys/class/hidraw/{n}/device")).ok()?;
    Some(dir.to_string_lossy().into_owned())
}

/// The event nodes the kernel made for a HID device: the gamepad, and for PlayStation and
/// Nintendo controllers their motion sensors and touchpad.
pub fn event_nodes(hid_device: &str) -> Vec<PathBuf> {
    input_nodes(hid_device, "event")
}

/// The `js` nodes of a HID device, the old joystick interface some games still read.
pub fn js_nodes(hid_device: &str) -> Vec<PathBuf> {
    input_nodes(hid_device, "js")
}

fn input_nodes(hid_device: &str, prefix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(inputs) = std::fs::read_dir(Path::new(hid_device).join("input")) else { return out };
    for input in inputs.flatten() {
        let Ok(entries) = std::fs::read_dir(input.path()) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.strip_prefix(prefix).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
                out.push(PathBuf::from("/dev/input").join(name));
            }
        }
    }
    out.sort();
    out
}

/// The `hidraw` nodes of a HID device: one, unless the kernel made none.
pub fn hidraw_nodes(hid_device: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(Path::new(hid_device).join("hidraw")) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries.flatten().map(|e| PathBuf::from("/dev").join(e.file_name())).collect();
    out.sort();
    out
}

fn read(path: impl AsRef<Path>) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// One of OpenController's own virtual controllers, read back through its event node.
pub fn is_virtual(path: &str) -> bool {
    node(path, "event").and_then(|n| read(format!("/sys/class/input/{n}/device/phys"))).is_some_and(|p| p.starts_with(super::uinput::PHYS))
}

/// Connected over Bluetooth: bus 5 in the HID id or the input device's id.
pub fn is_bluetooth(path: &str) -> bool {
    const BUS_BLUETOOTH: &str = "0005";
    if let Some(n) = node(path, "hidraw") {
        return read(format!("/sys/class/hidraw/{n}/device/uevent"))
            .is_some_and(|u| u.lines().any(|l| l.strip_prefix("HID_ID=").is_some_and(|id| id.starts_with(BUS_BLUETOOTH))));
    }
    node(path, "event").and_then(|n| read(format!("/sys/class/input/{n}/device/id/bustype"))).is_some_and(|b| b == BUS_BLUETOOTH)
}

/// An Xbox controller the kernel's own driver reads, which games already see as one.
pub fn is_native(path: &str, xbox: bool) -> bool {
    xbox && path.starts_with("/dev/input/") && !is_virtual(path)
}

pub fn driver_version(_: &str) -> Option<String> {
    None
}

pub fn usb_product_name(_: u16, _: u16) -> Option<String> {
    None
}

/// Where a node's device is in sysfs: the HID device of a `hidraw` node, the input device of an
/// event node.
fn device_dir(path: &str) -> Option<PathBuf> {
    let class = if let Some(n) = node(path, "hidraw") {
        format!("/sys/class/hidraw/{n}/device")
    } else {
        format!("/sys/class/input/{}/device", node(path, "event")?)
    };
    std::fs::canonicalize(class).ok()
}

/// The USB device something in sysfs belongs to: the nearest folder above it with a vendor id.
fn usb_parent(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|d| d.join("idVendor").is_file())
}

/// Whether two nodes are of one USB device. `None` when that cannot be told.
pub fn same_usb_device(a: &str, b: &str) -> Option<bool> {
    let (a, b) = (device_dir(a)?, device_dir(b)?);
    Some(usb_parent(&a)? == usb_parent(&b)?)
}

/// What to hide for a gamepad read through its event node: the device the kernel made the node
/// for, such as the USB interface `xpad` drives. Not for a controller SDL reads there, as the
/// grab would take it from SDL too; only for a second listing of one read another way.
pub fn event_instance(path: &str) -> Option<String> {
    node(path, "event")?;
    let input = device_dir(path)?;
    Some(input.parent()?.parent()?.to_string_lossy().into_owned())
}

/// The other devices of the USB device a HID device belongs to that have input nodes, for a
/// report: the gamepad `xpad` makes of another interface, beside the HID device.
pub fn siblings(hid_device: &str) -> Vec<String> {
    let own = Path::new(hid_device);
    let Some(entries) = usb_parent(own).and_then(|usb| std::fs::read_dir(usb).ok()) else { return Vec::new() };
    let mut out: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("input").is_dir() && !own.starts_with(p))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Not looked up on Linux: a report reads only the interface SDL opened.
pub fn usb_device(_: &str) -> Option<String> {
    None
}

pub fn ancestry(_: &str) -> Vec<String> {
    Vec::new()
}

/// Only Windows reads controllers through XInput.
pub fn xinput_devices() -> Vec<String> {
    Vec::new()
}

pub fn xinput_instances(_: u16, _: u16) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes() {
        assert_eq!(node("/dev/hidraw3", "hidraw").as_deref(), Some("hidraw3"));
        assert_eq!(node("/dev/input/event12", "event").as_deref(), Some("event12"));
        assert_eq!(node("/dev/input/event12", "hidraw"), None);
        assert_eq!(instance_id("/dev/input/event12"), None);
        assert_eq!(event_instance("/dev/hidraw3"), None);
    }

    #[test]
    fn a_pads_interfaces_are_found_by_their_usb_device() {
        // As a Vader 5 Pro's receiver shows up: xpad on interface 0, its own reports on 1.
        let root = std::env::temp_dir().join(format!("open-controller-usb-{}", std::process::id()));
        let usb = root.join("1-2");
        let hid = usb.join("1-2:1.1/0003:37D7:2401.0005");
        let xpad = usb.join("1-2:1.0");
        std::fs::create_dir_all(&hid).unwrap();
        std::fs::create_dir_all(xpad.join("input/input33/event26")).unwrap();
        std::fs::create_dir_all(xpad.join("input/input33/js0")).unwrap();
        std::fs::write(usb.join("idVendor"), "37d7\n").unwrap();

        assert_eq!(usb_parent(&hid), Some(usb.as_path()));
        assert_eq!(usb_parent(&xpad.join("input/input33")), Some(usb.as_path()));
        let xpad = xpad.to_string_lossy().into_owned();
        assert_eq!(siblings(&hid.to_string_lossy()), std::slice::from_ref(&xpad));
        assert_eq!(event_nodes(&xpad), [PathBuf::from("/dev/input/event26")]);
        assert_eq!(js_nodes(&xpad), [PathBuf::from("/dev/input/js0")]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
