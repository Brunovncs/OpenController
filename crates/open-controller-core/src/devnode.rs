//! The Windows device tree: from a device interface path (what SDL reports) to the device
//! instance behind it (what HidHide lists), and up to its ancestors.

use crate::win::{from_multi_sz, from_wide, wide};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_ID_ListW, CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_DriverVersion, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId,
    DEVPKEY_Device_LowerFilters, DEVPKEY_Device_Service, DEVPKEY_Device_UpperFilters,
};
use windows_sys::Win32::Foundation::DEVPROPKEY;

const MAX_DEPTH: usize = 12;

/// The device instance id (`HID\VID_054C&PID_09CC&MI_03\7&2B5C3C1A&0&0000`) behind an interface
/// path (`\\?\HID#VID_054C&PID_09CC&MI_03#7&2b5c3c1a&0&0000#{...}`).
pub fn instance_id(interface_path: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = size_of_val(&buf) as u32;
    let mut ty = 0u32;
    let ok = unsafe {
        CM_Get_Device_Interface_PropertyW(
            wide(interface_path).as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    (ok == CR_SUCCESS).then(|| from_wide(&buf)).filter(|s| !s.is_empty())
}

fn locate(instance_id: &str) -> Option<u32> {
    let mut node = 0u32;
    let ok = unsafe { CM_Locate_DevNodeW(&mut node, wide(instance_id).as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    (ok == CR_SUCCESS).then_some(node)
}

fn parent(node: u32) -> Option<u32> {
    let mut p = 0u32;
    (unsafe { CM_Get_Parent(&mut p, node, 0) } == CR_SUCCESS).then_some(p)
}

fn id_of(node: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    (unsafe { CM_Get_Device_IDW(node, buf.as_mut_ptr(), buf.len() as u32, 0) } == CR_SUCCESS).then(|| from_wide(&buf))
}

fn string_property(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut size = size_of_val(&buf) as u32;
    let mut ty = 0u32;
    let ok = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut ty, buf.as_mut_ptr().cast(), &mut size, 0) };
    (ok == CR_SUCCESS).then(|| from_wide(&buf))
}

/// True when the device is one of the virtual controllers this or another program plugged in.
/// Reading those back would loop input into itself.
pub fn is_virtual(interface_path: &str) -> bool {
    instance_id(interface_path).is_some_and(|id| is_virtual_instance(&id))
}

/// ViGEmBus's controllers descend from its bus. VIIPER's descend from usbip-win2's virtual host
/// controller (`usbip2_ude`), as does any real USB device shared from another computer, so they
/// are told apart by the name VIIPER's controller gives itself.
fn is_virtual_instance(instance_id: &str) -> bool {
    let mut viiper = false;
    let mut node = locate(instance_id);
    for _ in 0..MAX_DEPTH {
        let Some(n) = node else { break };
        let service = string_property(n, &DEVPKEY_Device_Service).unwrap_or_default();
        if service.eq_ignore_ascii_case("ViGEmBus") || (viiper && service.eq_ignore_ascii_case("usbip2_ude")) {
            return true;
        }
        viiper |= string_property(n, &DEVPKEY_Device_BusReportedDeviceDesc).is_some_and(|d| VIIPER_PRODUCTS.contains(&d.trim()));
        node = parent(n);
    }
    false
}

/// The product strings of VIIPER's Xbox 360 controller (`device/xbox360/device.go`) and
/// DualShock 4 (`device/dualshock4/descriptor.go`). The DualShock 4's is Sony's own, so a real one
/// shared over USB/IP from another computer would be taken for VIIPER's too.
const VIIPER_PRODUCTS: [&str; 2] = ["VIIPER Controller", "Wireless Controller"];

/// Bluetooth is told from the device path on Windows (`device::link`).
pub fn is_bluetooth(_: &str) -> bool {
    false
}

/// XInput controllers are told from their path on Windows (`device::is_xinput_path`).
pub fn is_native(_: &str, _: bool) -> bool {
    false
}

/// The version of the driver behind a device interface, as Device Manager shows it.
pub fn driver_version(interface_path: &str) -> Option<String> {
    let node = locate(&instance_id(interface_path)?)?;
    string_property(node, &DEVPKEY_Device_DriverVersion).filter(|v| !v.is_empty())
}

/// Instance ids of the present devices an enumerator (`USB`, `HID`, ...) created, or of every
/// present device.
fn present_ids(enumerator: Option<&str>) -> Vec<String> {
    let filter = enumerator.map(wide);
    let filter_ptr = filter.as_ref().map_or(std::ptr::null(), |f| f.as_ptr());
    let flags = if filter.is_some() { CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT } else { CM_GETIDLIST_FILTER_PRESENT };
    let mut len = 0u32;
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, filter_ptr, flags) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_ID_ListW(filter_ptr, buf.as_mut_ptr(), len, flags) } != CR_SUCCESS {
        return Vec::new();
    }
    from_multi_sz(&buf)
}

fn multi_sz_property(node: u32, key: &DEVPROPKEY) -> Vec<String> {
    let mut buf = [0u16; 512];
    let mut size = size_of_val(&buf) as u32;
    let mut ty = 0u32;
    let ok = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut ty, buf.as_mut_ptr().cast(), &mut size, 0) };
    if ok == CR_SUCCESS { from_multi_sz(&buf) } else { Vec::new() }
}

/// Whether a DualShock 3 or Sixaxis is plugged in by cable with nothing that can read it:
/// Windows gives it its plain HID driver, which never asks it to start reporting. Behind
/// DsHidMini, Sony's own driver or any other one, its service is that driver's.
pub fn unread_ds3() -> bool {
    present_ids(Some("USB"))
        .iter()
        .filter(|id| is_ds3(id))
        .any(|id| locate(id).is_some_and(|n| plain_hid(&string_property(n, &DEVPKEY_Device_Service).unwrap_or_default())))
}

/// The controller's own USB device, not the HID device under it nor any other Sony one.
fn is_ds3(instance_id: &str) -> bool {
    instance_id.to_ascii_uppercase().starts_with(r"USB\VID_054C&PID_0268\")
}

fn plain_hid(service: &str) -> bool {
    service.is_empty() || service.eq_ignore_ascii_case("HidUsb")
}

/// The name a USB controller gives itself (its product string, as Device Manager shows it under
/// "Bus reported device description"), found by vendor and product id. For controllers SDL reads
/// through XInput, which reports no name: an 8BitDo receiver is then "8BitDo Ultimate 2 Wireless
/// Controller for PC" instead of "XInput Controller". Virtual controllers are skipped.
pub fn usb_product_name(vendor: u16, product: u16) -> Option<String> {
    let prefix = format!(r"USB\VID_{vendor:04X}&PID_{product:04X}");
    let names = present_ids(Some("USB"))
        .into_iter()
        .filter(|id| id.to_ascii_uppercase().starts_with(&prefix))
        // The device itself, not a composite device's interfaces, which may name themselves.
        .filter(|id| !id.to_ascii_uppercase().contains("&MI_"))
        .filter(|id| !is_virtual_instance(id))
        .filter_map(|id| string_property(locate(&id)?, &DEVPKEY_Device_BusReportedDeviceDesc))
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    one_name(names)
}

/// The name all these devices share, `None` when they disagree: an XInput controller cannot be
/// matched to its USB device, so with a Flydigi in its 360 mode and a real Xbox 360 controller
/// (both 045e:028e) neither name can be told to be its own.
fn one_name(mut names: impl Iterator<Item = String>) -> Option<String> {
    let first = names.next()?;
    names.all(|n| n == first).then_some(first)
}

/// An instance id without its last part, which can hold a serial number or a Bluetooth address:
/// `USB\VID_054C&PID_09CC\<serial>` is kept as `USB\VID_054C&PID_09CC`.
fn model_part(id: &str) -> String {
    id.splitn(3, '\\').take(2).collect::<Vec<_>>().join("\\")
}

/// Only Linux needs it, to match a gamepad's event node to its `hidraw` node.
pub fn same_usb_device(_: &str, _: &str) -> Option<bool> {
    None
}

/// Only Linux reads gamepads through event nodes.
pub fn event_instance(_: &str) -> Option<String> {
    None
}

/// The USB device an interface path belongs to (`USB\VID_04B4&PID_2411\<instance>`), above the
/// interface it is on (`&MI_02`): what tells the interfaces of one controller or receiver from
/// another unit's with the same ids.
pub fn usb_device(interface_path: &str) -> Option<String> {
    let mut node = locate(&instance_id(interface_path)?);
    for _ in 0..MAX_DEPTH {
        let n = node?;
        let id = id_of(n)?;
        let upper = id.to_ascii_uppercase();
        if upper.starts_with("USB\\") && !upper.contains("&MI_") {
            return Some(id);
        }
        node = parent(n);
    }
    None
}

/// The device behind an interface path and its ancestors up to the USB or Bluetooth device, as
/// Device Manager names them, for a report on a controller: hardware id (with the revision),
/// the name the device gives itself and the driver. Nothing that tells one unit from another.
pub fn ancestry(interface_path: &str) -> Vec<String> {
    let Some(id) = instance_id(interface_path) else { return Vec::new() };
    let mut out = Vec::new();
    let mut node = locate(&id);
    while let Some(n) = node {
        let id = id_of(n).unwrap_or_default();
        let upper = id.to_ascii_uppercase();
        if out.len() == 6 || upper.starts_with("USB\\ROOT_HUB") || upper.starts_with("PCI\\") || upper.starts_with("ACPI\\") {
            break;
        }
        out.push(describe(n, &id));
        // A composite device's interface (`&MI_`) sits under the device itself, which says more.
        if (upper.starts_with("USB\\") && !upper.contains("&MI_")) || upper.starts_with("BTH") {
            break;
        }
        node = parent(n);
    }
    out
}

/// One device as a report shows it: its first hardware id (with the revision), the name the
/// device gives itself and its driver. Nothing that tells one unit from another.
fn describe(node: u32, id: &str) -> String {
    let first_hw = multi_sz_property(node, &DEVPKEY_Device_HardwareIds).into_iter().next();
    let mut line = crate::report::without_address(&first_hw.unwrap_or_else(|| model_part(id)));
    if let Some(d) = string_property(node, &DEVPKEY_Device_BusReportedDeviceDesc).filter(|d| !d.trim().is_empty()) {
        line.push_str(&format!(" \"{}\"", d.trim()));
    }
    if let Some(s) = string_property(node, &DEVPKEY_Device_Service).filter(|s| !s.is_empty()) {
        line.push_str(&format!(" [{s}]"));
    }
    line
}

/// The drivers behind XInput: Xbox One and Series controllers and the pads licensed for them
/// (`xboxgip`), Xbox 360 style pads and receivers (`xusb22`), and the filter Xbox controllers on
/// Bluetooth go through (`xinputhid`).
const XINPUT_DRIVERS: [&str; 3] = ["xboxgip", "xusb22", "xinputhid"];

/// The most devices [`xinput_devices`] lists.
const XINPUT_DEVICES_MAX: usize = 8;

/// The present devices that XInput's drivers run, virtual controllers left out, for a report on
/// a controller read through XInput: XInput gives no device path to look up and, for many pads
/// licensed for Xbox, not even their ids (`045e:02ff`). One of these is that controller.
pub fn xinput_devices() -> Vec<String> {
    let mut out: Vec<String> = xinput_nodes().map(|(node, id)| describe(node, &id)).collect();
    out.sort();
    out.dedup();
    out.truncate(XINPUT_DEVICES_MAX);
    out
}

/// The instance ids of the present devices with these USB ids that XInput's drivers run, for
/// HidHide to hide: XInput gives no device path to find them by.
pub fn xinput_instances(vendor: u16, product: u16) -> Vec<String> {
    let ids = format!("VID_{vendor:04X}&PID_{product:04X}");
    xinput_nodes().map(|(_, id)| id).filter(|id| id.to_ascii_uppercase().contains(&ids)).collect()
}

/// The present devices XInput's drivers run, virtual controllers left out.
fn xinput_nodes() -> impl Iterator<Item = (u32, String)> {
    let drives = |node: u32| {
        let service = string_property(node, &DEVPKEY_Device_Service).unwrap_or_default();
        let filters = [multi_sz_property(node, &DEVPKEY_Device_UpperFilters), multi_sz_property(node, &DEVPKEY_Device_LowerFilters)];
        XINPUT_DRIVERS.iter().any(|d| service.eq_ignore_ascii_case(d) || filters.iter().flatten().any(|f| f.eq_ignore_ascii_case(d)))
    };
    present_ids(None)
        .into_iter()
        .filter_map(|id| Some((locate(&id)?, id)))
        .filter(move |(node, _)| drives(*node))
        .filter(|(_, id)| !is_virtual_instance(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_only_when_every_device_with_the_ids_gives_it() {
        let names = |v: &[&str]| one_name(v.iter().map(|s| s.to_string()));
        assert_eq!(names(&["Flydigi 2.4G x360"]), Some("Flydigi 2.4G x360".into()));
        assert_eq!(names(&["Controller", "Controller"]), Some("Controller".into()), "two of the same pad");
        assert_eq!(names(&["Flydigi 2.4G x360", "Controller"]), None, "a Flydigi and a real Xbox 360 pad");
        assert_eq!(names(&[]), None);
    }

    #[test]
    fn xinput_devices_say_nothing_of_the_unit() {
        let t = std::time::Instant::now();
        let devices = xinput_devices();
        println!("{} in {:?}: {devices:#?}", devices.len(), t.elapsed());
        assert!(devices.len() <= XINPUT_DEVICES_MAX);
        for d in &devices {
            assert_eq!(*d, crate::report::without_address(d), "a Bluetooth address left in {d}");
            assert!(!d.contains("ViGEm"), "a virtual controller in {d}");
        }
    }

    #[test]
    fn only_a_dualshock_3_on_the_plain_hid_driver_is_unread() {
        assert!(is_ds3(r"USB\VID_054C&PID_0268\5&2A9B2C1&0&3"));
        assert!(is_ds3(r"usb\vid_054c&pid_0268\5&2a9b2c1&0&3"));
        // The HID device under it, a DualShock 4 and a DualSense.
        assert!(!is_ds3(r"HID\VID_054C&PID_0268\6&1C2D3E4&0&0000"));
        assert!(!is_ds3(r"USB\VID_054C&PID_05C4\5&2A9B2C1&0&3"));
        assert!(!is_ds3(r"USB\VID_054C&PID_0CE6\5&2A9B2C1&0&3"));
        assert!(!is_ds3(r"USB\VID_054C&PID_02681\5&2A9B2C1&0&3"));
        assert!(plain_hid("HidUsb") && plain_hid("hidusb") && plain_hid(""));
        // DsHidMini (UMDF), WinUSB or libusbK from ScpToolkit and the like, Sony's own driver.
        for other in ["WUDFRd", "dshidmini", "WinUSB", "libusbK", "sixaxis"] {
            assert!(!plain_hid(other), "{other}");
        }
    }

    #[test]
    fn no_alarm_without_a_dualshock_3() {
        // Whatever else this machine has plugged in.
        if !present_ids(Some("USB")).iter().any(|id| is_ds3(id)) {
            assert!(!unread_ds3());
        }
    }
}
