//! Virtual controllers made with the kernel's uinput. An Xbox 360 controller is shaped like the
//! device the `xpad` driver makes for a real one (same ids, name, buttons and axes), so SDL, Wine
//! and games take it for one. A DualShock 4, for a controller whose motion goes to games, is
//! shaped like the devices `hid-playstation` makes: the gamepad, and its motion sensors as a
//! second device with the same `uniq`, which is how SDL tells which gamepad they belong to. Rumble
//! comes back as force-feedback effects the game uploads and plays, read on a thread per
//! controller.

use super::ioc::{io, iow, iow_sized, iowr};
use crate::ds4::{self, Ds4Report, Motion, STANDARD_GRAVITY};
use crate::engine::Driver;
use crate::mapping::{XusbReport, xusb};
use crate::profile::Output;
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const PATH: &str = "/dev/uinput";
/// What a virtual controller's `phys` starts with, to tell it from a real one.
pub const PHYS: &str = "open-controller/";

pub(crate) const UI_DEV_CREATE: libc::c_ulong = io(b'U', 1);
pub(crate) const UI_DEV_DESTROY: libc::c_ulong = io(b'U', 2);
pub(crate) const UI_DEV_SETUP: libc::c_ulong = iow::<libc::uinput_setup>(b'U', 3);
const UI_ABS_SETUP: libc::c_ulong = iow::<libc::uinput_abs_setup>(b'U', 4);
pub(crate) const UI_SET_EVBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 100);
pub(crate) const UI_SET_KEYBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 101);
const UI_SET_ABSBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 103);
const UI_SET_MSCBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 104);
const UI_SET_FFBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 107);
const UI_SET_PHYS: libc::c_ulong = iow::<*const libc::c_char>(b'U', 108);
const UI_SET_PROPBIT: libc::c_ulong = iow::<libc::c_int>(b'U', 110);

/// `UI_SET_UNIQ_STR`, sized by the string it carries with its nul (Linux 5.5 and later).
const fn ui_set_uniq_str(len: usize) -> libc::c_ulong {
    iow_sized(b'U', 112, len)
}
const UI_BEGIN_FF_UPLOAD: libc::c_ulong = iowr::<libc::uinput_ff_upload>(b'U', 200);
const UI_END_FF_UPLOAD: libc::c_ulong = iow::<libc::uinput_ff_upload>(b'U', 201);
const UI_BEGIN_FF_ERASE: libc::c_ulong = iowr::<libc::uinput_ff_erase>(b'U', 202);
const UI_END_FF_ERASE: libc::c_ulong = iow::<libc::uinput_ff_erase>(b'U', 203);

pub(crate) const EV_SYN: u16 = 0x00;
pub(crate) const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const EV_MSC: u16 = 0x04;
const EV_FF: u16 = 0x15;
const MSC_TIMESTAMP: u16 = 0x05;
const INPUT_PROP_ACCELEROMETER: u16 = 0x06;
const EV_UINPUT: u16 = 0x0101;
const UI_FF_UPLOAD: u16 = 1;
const UI_FF_ERASE: u16 = 2;
const FF_RUMBLE: u16 = 0x50;
const BUS_USB: u16 = 0x03;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_Z: u16 = 0x02;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

/// The buttons, in `xpad`'s order, with the XUSB bit each stands for.
const KEYS: [(u16, u16); 11] = [
    (0x130, xusb::A),              // BTN_A
    (0x131, xusb::B),              // BTN_B
    (0x133, xusb::X),              // BTN_X
    (0x134, xusb::Y),              // BTN_Y
    (0x136, xusb::LEFT_SHOULDER),  // BTN_TL
    (0x137, xusb::RIGHT_SHOULDER), // BTN_TR
    (0x13A, xusb::BACK),           // BTN_SELECT
    (0x13B, xusb::START),          // BTN_START
    (0x13C, xusb::GUIDE),          // BTN_MODE
    (0x13D, xusb::LEFT_THUMB),     // BTN_THUMBL
    (0x13E, xusb::RIGHT_THUMB),    // BTN_THUMBR
];

/// (axis, minimum, maximum, fuzz, flat, resolution).
type Axis = (u16, i32, i32, i32, i32, i32);

/// As `xpad` sets them up.
const AXES: [Axis; 8] = [
    (ABS_X, -32768, 32767, 16, 128, 0),
    (ABS_Y, -32768, 32767, 16, 128, 0),
    (ABS_RX, -32768, 32767, 16, 128, 0),
    (ABS_RY, -32768, 32767, 16, 128, 0),
    (ABS_Z, 0, 255, 0, 0, 0),
    (ABS_RZ, 0, 255, 0, 0, 0),
    (ABS_HAT0X, -1, 1, 0, 0, 0),
    (ABS_HAT0Y, -1, 1, 0, 0, 0),
];

/// A DualShock 4's buttons in `hid-playstation`'s order, with the report bit each stands for.
/// The PS button, which the report holds apart, is `BTN_MODE`.
const DS4_KEYS: [(u16, u16); 12] = [
    (0x130, ds4::button::CROSS),    // BTN_SOUTH
    (0x131, ds4::button::CIRCLE),   // BTN_EAST
    (0x133, ds4::button::TRIANGLE), // BTN_NORTH
    (0x134, ds4::button::SQUARE),   // BTN_WEST
    (0x136, ds4::button::L1),       // BTN_TL
    (0x137, ds4::button::R1),       // BTN_TR
    (0x138, ds4::button::L2),       // BTN_TL2
    (0x139, ds4::button::R2),       // BTN_TR2
    (0x13A, ds4::button::SHARE),    // BTN_SELECT
    (0x13B, ds4::button::OPTIONS),  // BTN_START
    (0x13D, ds4::button::L3),       // BTN_THUMBL
    (0x13E, ds4::button::R3),       // BTN_THUMBR
];
const BTN_MODE: u16 = 0x13C;

/// As `hid-playstation` sets up a DualShock 4: sticks and triggers as the report has them.
const DS4_AXES: [Axis; 8] = [
    (ABS_X, 0, 255, 0, 0, 0),
    (ABS_Y, 0, 255, 0, 0, 0),
    (ABS_Z, 0, 255, 0, 0, 0),
    (ABS_RX, 0, 255, 0, 0, 0),
    (ABS_RY, 0, 255, 0, 0, 0),
    (ABS_RZ, 0, 255, 0, 0, 0),
    (ABS_HAT0X, -1, 1, 0, 0, 0),
    (ABS_HAT0Y, -1, 1, 0, 0, 0),
];

/// The motion sensors' units as `hid-playstation` gives them: the accelerometer in 1/8192 g up
/// to 4 g, the gyro in 1/1024 degree a second up to 2048. SDL divides by the resolution.
const ACCEL_PER_G: i32 = 8192;
const GYRO_PER_DEGREE: i32 = 1024;
const MOTION_AXES: [Axis; 6] = [
    (ABS_X, -4 * ACCEL_PER_G, 4 * ACCEL_PER_G, 16, 0, ACCEL_PER_G),
    (ABS_Y, -4 * ACCEL_PER_G, 4 * ACCEL_PER_G, 16, 0, ACCEL_PER_G),
    (ABS_Z, -4 * ACCEL_PER_G, 4 * ACCEL_PER_G, 16, 0, ACCEL_PER_G),
    (ABS_RX, -2048 * GYRO_PER_DEGREE, 2048 * GYRO_PER_DEGREE, 16, 0, GYRO_PER_DEGREE),
    (ABS_RY, -2048 * GYRO_PER_DEGREE, 2048 * GYRO_PER_DEGREE, 16, 0, GYRO_PER_DEGREE),
    (ABS_RZ, -2048 * GYRO_PER_DEGREE, 2048 * GYRO_PER_DEGREE, 16, 0, GYRO_PER_DEGREE),
];

/// What `hid-playstation` calls a DualShock 4 on a cable.
const DS4_NAME: &str = "Sony Interactive Entertainment Wireless Controller";

/// One kind of device uinput is asked to make.
struct Shape {
    name: String,
    vendor: u16,
    product: u16,
    version: u16,
    keys: Vec<u16>,
    axes: &'static [Axis],
    rumble: bool,
    /// Motion sensors: `INPUT_PROP_ACCELEROMETER`, and a timestamp with every reading.
    sensors: bool,
}

impl Shape {
    fn x360() -> Shape {
        let keys = KEYS.iter().map(|k| k.0).collect();
        Shape {
            name: "Microsoft X-Box 360 pad".into(),
            vendor: 0x045E,
            product: 0x028E,
            version: 0x0110,
            keys,
            axes: &AXES,
            rumble: true,
            sensors: false,
        }
    }

    /// The ids and version are those SDL's mapping for `hid-playstation`'s DualShock 4 is filed
    /// under, which lays the buttons out as [`DS4_KEYS`] does.
    fn ds4() -> Shape {
        let keys = DS4_KEYS.iter().map(|k| k.0).chain([BTN_MODE]).collect();
        Shape {
            name: DS4_NAME.into(),
            vendor: 0x054C,
            product: 0x05C4,
            version: 0x8111,
            keys,
            axes: &DS4_AXES,
            rumble: true,
            sensors: false,
        }
    }

    fn ds4_motion() -> Shape {
        Shape {
            name: format!("{DS4_NAME} Motion Sensors"),
            keys: Vec::new(),
            axes: &MOTION_AXES,
            rumble: false,
            sensors: true,
            ..Shape::ds4()
        }
    }
}

#[derive(Debug)]
pub enum BusError {
    /// The kernel has no uinput, built in or as a module (WSL, some custom kernels): nothing
    /// to set up.
    NoKernelSupport,
    /// uinput is a module that is not loaded yet; setting up device access loads it.
    NotLoaded,
    /// `/dev/uinput` is there but this user may not open it: the device rule is not installed.
    NoAccess,
    Os(std::io::Error),
}

impl BusError {
    /// How the settings show it.
    pub fn driver(&self) -> Driver {
        match self {
            BusError::NoKernelSupport => Driver::NoKernelSupport,
            BusError::NotLoaded | BusError::NoAccess => Driver::Missing,
            BusError::Os(_) => Driver::Failed(self.to_string()),
        }
    }
}

impl std::fmt::Display for BusError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            BusError::NoKernelSupport => f.write_str("this kernel has no uinput"),
            BusError::NotLoaded => f.write_str("the uinput module is not loaded"),
            BusError::NoAccess => f.write_str("the device rule is not installed: no access to /dev/uinput"),
            BusError::Os(e) => write!(f, "uinput: {e}"),
        }
    }
}

/// Without `/dev/uinput`: whether the running kernel has uinput as a module that is not loaded,
/// or has none at all. When the module lists cannot be read, the module is assumed, so the user
/// is still offered the setup, which says so if loading fails.
fn absent() -> BusError {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let release = release.trim();
    let dirs = ["/lib/modules", "/usr/lib/modules", "/run/booted-system/kernel-modules/lib/modules"];
    let lists: Vec<String> = dirs
        .iter()
        .flat_map(|d| ["modules.dep", "modules.builtin"].map(|f| Path::new(d).join(release).join(f)))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect();
    absent_from(Path::new("/sys/module/uinput").exists(), &lists)
}

fn absent_from(loaded: bool, lists: &[String]) -> BusError {
    let listed = lists.iter().flat_map(|s| s.lines()).any(|l| {
        let module = l.split(':').next().unwrap_or_default();
        module.rsplit('/').next().unwrap_or_default().starts_with("uinput.ko")
    });
    if loaded || listed || lists.is_empty() { BusError::NotLoaded } else { BusError::NoKernelSupport }
}

/// Rumble the game asked of a virtual controller, as XInput motor speeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub serial: u32,
    pub large_motor: u8,
    pub small_motor: u8,
}

/// Nothing to keep between calls here; the engine passes one on every system.
#[derive(Default)]
pub struct Io;

impl Io {
    pub fn new() -> Io {
        Io
    }
}

/// One virtual controller. Dropping the last reference removes it.
struct Pad {
    file: File,
    /// A DualShock 4's motion sensors, a device of their own.
    motion: Option<File>,
    /// A DualShock 4's place among those plugged in, from 1, which its `uniq` is made from.
    place: u32,
    born: Instant,
    stop: AtomicBool,
}

impl Pad {
    fn new(file: File, motion: Option<File>, place: u32) -> Pad {
        Pad { file, motion, place, born: Instant::now(), stop: AtomicBool::new(false) }
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        for f in [Some(&self.file), self.motion.as_ref()].into_iter().flatten() {
            unsafe { libc::ioctl(f.as_raw_fd(), UI_DEV_DESTROY) };
        }
    }
}

/// The `uniq` of the DualShock 4 in `place` and of its motion sensors: a MAC address, as a real
/// one's is its Bluetooth address, hashed from the place with FNV-1a as InputPlumber makes its
/// own, and marked locally administered so it is no maker's. The same place gets the same one on
/// every start, so whatever a game or Steam keeps by it carries over.
fn uniq(place: u32) -> String {
    let hash = format!("open-controller/ds4/{place}")
        .bytes()
        .fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    let b = hash.to_be_bytes();
    format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", (b[2] & 0xFC) | 0x02, b[3], b[4], b[5], b[6], b[7])
}

pub struct Bus {
    pub path: String,
    pads: Mutex<HashMap<u32, Arc<Pad>>>,
    next: AtomicU32,
}

fn open() -> Result<File, BusError> {
    OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(PATH).map_err(|e| match e.kind() {
        ErrorKind::NotFound => absent(),
        ErrorKind::PermissionDenied => BusError::NoAccess,
        _ => BusError::Os(e),
    })
}

fn check(r: libc::c_int) -> Result<(), BusError> {
    if r < 0 { Err(BusError::Os(std::io::Error::last_os_error())) } else { Ok(()) }
}

fn set_bit(fd: i32, request: libc::c_ulong, bit: u16) -> Result<(), BusError> {
    check(unsafe { libc::ioctl(fd, request, libc::c_int::from(bit)) })
}

/// Declares a device on a fresh uinput handle and creates it. Returns whether it got `uniq`:
/// kernels before 5.5 cannot give one, and the device is made without.
fn create(file: &File, shape: &Shape, serial: u32, uniq: Option<&str>) -> Result<bool, BusError> {
    let fd = file.as_raw_fd();
    for ev in [EV_KEY, EV_ABS, EV_FF, EV_MSC] {
        let wanted = match ev {
            EV_KEY => !shape.keys.is_empty(),
            EV_FF => shape.rumble,
            EV_MSC => shape.sensors,
            _ => true,
        };
        if wanted {
            set_bit(fd, UI_SET_EVBIT, ev)?;
        }
    }
    for &key in &shape.keys {
        set_bit(fd, UI_SET_KEYBIT, key)?;
    }
    for &(code, minimum, maximum, fuzz, flat, resolution) in shape.axes {
        set_bit(fd, UI_SET_ABSBIT, code)?;
        let setup = libc::uinput_abs_setup { code, absinfo: libc::input_absinfo { value: 0, minimum, maximum, fuzz, flat, resolution } };
        check(unsafe { libc::ioctl(fd, UI_ABS_SETUP, &setup) })?;
    }
    if shape.rumble {
        set_bit(fd, UI_SET_FFBIT, FF_RUMBLE)?;
    }
    if shape.sensors {
        set_bit(fd, UI_SET_MSCBIT, MSC_TIMESTAMP)?;
        set_bit(fd, UI_SET_PROPBIT, INPUT_PROP_ACCELEROMETER)?;
    }
    let phys = CString::new(format!("{PHYS}{serial}")).expect("no nul");
    check(unsafe { libc::ioctl(fd, UI_SET_PHYS, phys.as_ptr()) })?;
    let with_uniq = uniq.is_some_and(|u| {
        let u = CString::new(u).expect("no nul");
        unsafe { libc::ioctl(fd, ui_set_uniq_str(u.as_bytes_with_nul().len()), u.as_ptr()) >= 0 }
    });
    let mut setup: libc::uinput_setup = unsafe { std::mem::zeroed() };
    setup.id = libc::input_id { bustype: BUS_USB, vendor: shape.vendor, product: shape.product, version: shape.version };
    for (dst, &src) in setup.name.iter_mut().take(libc::UINPUT_MAX_NAME_SIZE - 1).zip(shape.name.as_bytes()) {
        *dst = src as libc::c_char;
    }
    setup.ff_effects_max = if shape.rumble { 16 } else { 0 };
    check(unsafe { libc::ioctl(fd, UI_DEV_SETUP, &setup) })?;
    check(unsafe { libc::ioctl(fd, UI_DEV_CREATE) })?;
    Ok(with_uniq)
}

pub(crate) fn event(kind: u16, code: u16, value: i32) -> libc::input_event {
    libc::input_event { time: libc::timeval { tv_sec: 0, tv_usec: 0 }, type_: kind, code, value }
}

pub(crate) fn write_events(file: &File, events: &[libc::input_event]) -> std::io::Result<()> {
    let bytes = unsafe { std::slice::from_raw_parts(events.as_ptr().cast::<u8>(), size_of_val(events)) };
    (&*file).write_all(bytes)
}

/// The events that bring a virtual controller to `r`. Y grows downwards on Linux; `xpad` flips
/// it the same way (`~y`), which keeps -32768 and 32767 at the ends.
fn events_for(r: &XusbReport) -> Vec<libc::input_event> {
    let mut v = Vec::with_capacity(KEYS.len() + AXES.len() + 1);
    for (key, bit) in KEYS {
        v.push(event(EV_KEY, key, i32::from(r.buttons & bit != 0)));
    }
    let pressed = |bit| i32::from(r.buttons & bit != 0);
    v.push(event(EV_ABS, ABS_X, r.thumb_lx.into()));
    v.push(event(EV_ABS, ABS_Y, (!r.thumb_ly).into()));
    v.push(event(EV_ABS, ABS_RX, r.thumb_rx.into()));
    v.push(event(EV_ABS, ABS_RY, (!r.thumb_ry).into()));
    v.push(event(EV_ABS, ABS_Z, r.left_trigger.into()));
    v.push(event(EV_ABS, ABS_RZ, r.right_trigger.into()));
    v.push(event(EV_ABS, ABS_HAT0X, pressed(xusb::DPAD_RIGHT) - pressed(xusb::DPAD_LEFT)));
    v.push(event(EV_ABS, ABS_HAT0Y, pressed(xusb::DPAD_DOWN) - pressed(xusb::DPAD_UP)));
    v.push(event(EV_SYN, 0, 0));
    v
}

/// The events that bring a virtual DualShock 4 to `r`, sticks and triggers as they are.
fn ds4_events(r: &Ds4Report) -> Vec<libc::input_event> {
    let mut v = Vec::with_capacity(DS4_KEYS.len() + DS4_AXES.len() + 2);
    for (key, bit) in DS4_KEYS {
        v.push(event(EV_KEY, key, i32::from(r.buttons & bit != 0)));
    }
    v.push(event(EV_KEY, BTN_MODE, i32::from(r.ps)));
    let held = |d| i32::from(r.dpad & d != 0);
    for (code, value) in [(ABS_X, r.lx), (ABS_Y, r.ly), (ABS_RX, r.rx), (ABS_RY, r.ry), (ABS_Z, r.l2), (ABS_RZ, r.r2)] {
        v.push(event(EV_ABS, code, value.into()));
    }
    v.push(event(EV_ABS, ABS_HAT0X, held(ds4::dpad::RIGHT) - held(ds4::dpad::LEFT)));
    v.push(event(EV_ABS, ABS_HAT0Y, held(ds4::dpad::DOWN) - held(ds4::dpad::UP)));
    v.push(event(EV_SYN, 0, 0));
    v
}

/// The events of one motion reading, `micros` after the controller was made. The timestamp wraps
/// within 31 bits, as SDL expects.
fn motion_events(m: &Motion, micros: u64) -> Vec<libc::input_event> {
    let scale = |x: f32, per: i32, range: i32| ((x * per as f32).round() as i32).clamp(-range * per, range * per);
    let mut v = Vec::with_capacity(8);
    for (i, code) in [ABS_X, ABS_Y, ABS_Z].into_iter().enumerate() {
        v.push(event(EV_ABS, code, scale(m.accel[i] / STANDARD_GRAVITY, ACCEL_PER_G, 4)));
    }
    for (i, code) in [ABS_RX, ABS_RY, ABS_RZ].into_iter().enumerate() {
        v.push(event(EV_ABS, code, scale(m.gyro[i].to_degrees(), GYRO_PER_DEGREE, 2048)));
    }
    v.push(event(EV_MSC, MSC_TIMESTAMP, (micros & 0x7FFF_FFFF) as i32));
    v.push(event(EV_SYN, 0, 0));
    v
}

impl Bus {
    /// Checks that controllers can be made: uinput is there and this user may use it.
    pub fn connect() -> Result<Bus, BusError> {
        drop(open()?);
        Ok(Bus { path: PATH.into(), pads: Mutex::new(HashMap::new()), next: AtomicU32::new(1) })
    }

    pub fn plug(&self, io: &mut Io, output: Output) -> Result<u32, BusError> {
        match output {
            Output::Xbox360 => self.plug_x360(io),
            Output::DualShock4 => self.plug_ds4(),
        }
    }

    pub fn plug_x360(&self, _: &mut Io) -> Result<u32, BusError> {
        let serial = self.next.fetch_add(1, Ordering::Relaxed);
        let file = open()?;
        create(&file, &Shape::x360(), serial, None)?;
        self.add(serial, Pad::new(file, None, 0))
    }

    /// A DualShock 4, and its motion sensors when the kernel can give both the same `uniq`.
    /// Without them it is still a DualShock 4, with no motion.
    fn plug_ds4(&self) -> Result<u32, BusError> {
        let serial = self.next.fetch_add(1, Ordering::Relaxed);
        let place = {
            let pads = self.pads.lock().map_err(|_| BusError::Os(ErrorKind::Other.into()))?;
            (1..).find(|&n| !pads.values().any(|p| p.place == n)).unwrap_or(0)
        };
        let uniq = uniq(place);
        let file = open()?;
        let motion = if create(&file, &Shape::ds4(), serial, Some(&uniq))? {
            open().ok().filter(|m| create(m, &Shape::ds4_motion(), serial, Some(&uniq)).is_ok_and(|paired| paired))
        } else {
            None
        };
        self.add(serial, Pad::new(file, motion, place))
    }

    fn add(&self, serial: u32, pad: Pad) -> Result<u32, BusError> {
        self.pads.lock().map_err(|_| BusError::Os(ErrorKind::Other.into()))?.insert(serial, Arc::new(pad));
        Ok(serial)
    }

    fn pad(&self, serial: u32) -> Option<Arc<Pad>> {
        self.pads.lock().ok()?.get(&serial).cloned()
    }

    pub fn unplug(&self, _: &mut Io, serial: u32) -> Result<(), u32> {
        let pad = self.pads.lock().ok().and_then(|mut p| p.remove(&serial)).ok_or(0u32)?;
        // Removed once its feedback thread lets go of it too.
        pad.stop.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub fn submit(&self, _: &mut Io, serial: u32, report: &XusbReport) -> Result<(), u32> {
        let pad = self.pad(serial).ok_or(0u32)?;
        write_events(&pad.file, &events_for(report)).map_err(|e| e.raw_os_error().unwrap_or(0) as u32)
    }

    pub fn submit_ds4(&self, serial: u32, report: &Ds4Report) -> Result<(), u32> {
        let pad = self.pad(serial).ok_or(0u32)?;
        let error = |e: std::io::Error| e.raw_os_error().unwrap_or(0) as u32;
        write_events(&pad.file, &ds4_events(report)).map_err(error)?;
        match &pad.motion {
            Some(m) => write_events(m, &motion_events(&report.motion, pad.born.elapsed().as_micros() as u64)).map_err(error),
            None => Ok(()),
        }
    }

    /// Starts a thread that answers the game's force-feedback requests to one controller and
    /// passes its rumble on. It ends when the controller is unplugged.
    pub fn listen(self: &Arc<Bus>, serial: u32, tx: Sender<Feedback>) -> JoinHandle<()> {
        let pad = self.pad(serial);
        std::thread::Builder::new()
            .name(format!("uinput-feedback-{serial}"))
            .spawn(move || {
                if let Some(pad) = pad {
                    Rumble::default().run(&pad, serial, &tx);
                }
            })
            .expect("could not start the feedback thread")
    }

    /// Ends every feedback thread, which removes the controllers.
    pub fn cancel_all(&self) {
        if let Ok(mut pads) = self.pads.lock() {
            for p in pads.values() {
                p.stop.store(true, Ordering::Relaxed);
            }
            pads.clear();
        }
    }
}

/// The effects a game uploaded to one controller, and the one playing.
#[derive(Default)]
struct Rumble {
    effects: HashMap<i16, (u16, u16, u16)>,
    playing: Option<(i16, Option<Instant>)>,
}

impl Rumble {
    fn run(&mut self, pad: &Pad, serial: u32, tx: &Sender<Feedback>) {
        let fd = pad.file.as_raw_fd();
        let mut buf = [event(0, 0, 0); 16];
        let mut last = (0u8, 0u8);
        while !pad.stop.load(Ordering::Relaxed) {
            let wait = match self.playing {
                Some((_, Some(until))) => until.saturating_duration_since(Instant::now()).min(Duration::from_millis(100)),
                _ => Duration::from_millis(100),
            };
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            unsafe { libc::poll(&mut pfd, 1, wait.as_millis() as libc::c_int) };
            let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), size_of_val(&buf)) };
            let n = match (&pad.file).read(bytes) {
                Ok(n) => n / size_of::<libc::input_event>(),
                Err(e) if e.kind() == ErrorKind::WouldBlock => 0,
                Err(_) => return,
            };
            for ev in &buf[..n] {
                match (ev.type_, ev.code) {
                    (EV_UINPUT, UI_FF_UPLOAD) => self.upload(fd, ev.value as u32),
                    (EV_UINPUT, UI_FF_ERASE) => self.erase(fd, ev.value as u32),
                    (EV_FF, id) => {
                        let id = id as i16;
                        if ev.value > 0 {
                            let length = self.effects.get(&id).map_or(0, |e| e.2);
                            let until = (length > 0).then(|| Instant::now() + Duration::from_millis(length.into()));
                            self.playing = Some((id, until));
                        } else if self.playing.is_some_and(|(p, _)| p == id) {
                            self.playing = None;
                        }
                    }
                    _ => {}
                }
            }
            if let Some((_, Some(until))) = self.playing
                && Instant::now() >= until
            {
                self.playing = None;
            }
            let now = self.motors();
            if now != last {
                last = now;
                if tx.send(Feedback { serial, large_motor: now.0, small_motor: now.1 }).is_err() {
                    return;
                }
            }
        }
    }

    fn motors(&self) -> (u8, u8) {
        match self.playing.and_then(|(id, _)| self.effects.get(&id)) {
            Some(&(strong, weak, _)) => ((strong >> 8) as u8, (weak >> 8) as u8),
            None => (0, 0),
        }
    }

    fn upload(&mut self, fd: i32, request: u32) {
        let mut up: libc::uinput_ff_upload = unsafe { std::mem::zeroed() };
        up.request_id = request;
        if unsafe { libc::ioctl(fd, UI_BEGIN_FF_UPLOAD, &mut up) } < 0 {
            return;
        }
        if up.effect.type_ == FF_RUMBLE {
            // The effect's union starts with `ff_rumble_effect`: strong, then weak magnitude.
            let u = up.effect.u[0].to_ne_bytes();
            let strong = u16::from_ne_bytes([u[0], u[1]]);
            let weak = u16::from_ne_bytes([u[2], u[3]]);
            self.effects.insert(up.effect.id, (strong, weak, up.effect.replay.length));
            up.retval = 0;
        } else {
            up.retval = -libc::EINVAL;
        }
        unsafe { libc::ioctl(fd, UI_END_FF_UPLOAD, &up) };
    }

    fn erase(&mut self, fd: i32, request: u32) {
        let mut er: libc::uinput_ff_erase = unsafe { std::mem::zeroed() };
        er.request_id = request;
        if unsafe { libc::ioctl(fd, UI_BEGIN_FF_ERASE, &mut er) } < 0 {
            return;
        }
        let id = er.effect_id as i16;
        self.effects.remove(&id);
        if self.playing.is_some_and(|(p, _)| p == id) {
            self.playing = None;
        }
        er.retval = 0;
        unsafe { libc::ioctl(fd, UI_END_FF_ERASE, &er) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request numbers `<linux/uinput.h>` gives on x86-64, the same on ARM64.
    #[test]
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn request_numbers_match_the_kernel_headers() {
        assert_eq!(UI_DEV_CREATE, 0x5501);
        assert_eq!(UI_DEV_DESTROY, 0x5502);
        assert_eq!(UI_DEV_SETUP, 0x405C_5503);
        assert_eq!(UI_ABS_SETUP, 0x401C_5504);
        assert_eq!(UI_SET_EVBIT, 0x4004_5564);
        assert_eq!(UI_SET_KEYBIT, 0x4004_5565);
        assert_eq!(UI_SET_ABSBIT, 0x4004_5567);
        assert_eq!(UI_SET_FFBIT, 0x4004_556B);
        assert_eq!(UI_SET_PHYS, 0x4008_556C);
        assert_eq!(UI_SET_MSCBIT, 0x4004_5568);
        assert_eq!(UI_SET_PROPBIT, 0x4004_556E);
        // As hhd sizes it: the string with its nul.
        assert_eq!(ui_set_uniq_str(18), 0x4012_5570);
        assert_eq!(UI_BEGIN_FF_UPLOAD, 0xC068_55C8);
        assert_eq!(UI_END_FF_UPLOAD, 0x4068_55C9);
        assert_eq!(UI_BEGIN_FF_ERASE, 0xC00C_55CA);
        assert_eq!(UI_END_FF_ERASE, 0x400C_55CB);
    }

    #[test]
    fn a_kernel_without_uinput_is_told_from_a_module_not_loaded() {
        let module = "kernel/drivers/input/misc/uinput.ko.zst:\nkernel/drivers/hid/uhid.ko.zst:\n".to_string();
        let builtin = "kernel/drivers/input/misc/uinput.ko\n".to_string();
        let other = "kernel/drivers/hid/uhid.ko:\nkernel/drivers/input/misc/uinput2.ko:\n".to_string();
        assert!(matches!(absent_from(false, &[module]), BusError::NotLoaded));
        assert!(matches!(absent_from(false, &[other.clone(), builtin]), BusError::NotLoaded));
        assert!(matches!(absent_from(false, std::slice::from_ref(&other)), BusError::NoKernelSupport));
        assert!(matches!(absent_from(true, &[other]), BusError::NotLoaded));
        assert!(matches!(absent_from(false, &[]), BusError::NotLoaded), "no module lists to go by");
        assert_eq!(BusError::NoKernelSupport.driver(), Driver::NoKernelSupport);
        assert_eq!(BusError::NoAccess.driver(), Driver::Missing);
    }

    #[test]
    fn ds4_reports_become_hid_playstation_events() {
        let r = Ds4Report {
            buttons: ds4::button::CROSS | ds4::button::R2 | ds4::button::OPTIONS,
            dpad: ds4::dpad::UP | ds4::dpad::RIGHT,
            ps: true,
            lx: 0,
            ry: 255,
            r2: 200,
            ..Ds4Report::default()
        };
        let v = ds4_events(&r);
        let get = |kind, code| v.iter().find(|e| e.type_ == kind && e.code == code).map(|e| e.value);
        assert_eq!(get(EV_KEY, 0x130), Some(1), "Cross is BTN_SOUTH");
        assert_eq!(get(EV_KEY, 0x131), Some(0));
        assert_eq!(get(EV_KEY, 0x139), Some(1), "R2 is BTN_TR2");
        assert_eq!(get(EV_KEY, 0x13B), Some(1), "Options is BTN_START");
        assert_eq!(get(EV_KEY, BTN_MODE), Some(1));
        assert_eq!((get(EV_ABS, ABS_X), get(EV_ABS, ABS_Y), get(EV_ABS, ABS_RY)), (Some(0), Some(128), Some(255)));
        assert_eq!(get(EV_ABS, ABS_RZ), Some(200));
        assert_eq!((get(EV_ABS, ABS_HAT0X), get(EV_ABS, ABS_HAT0Y)), (Some(1), Some(-1)));
        assert_eq!(v.last().map(|e| e.type_), Some(EV_SYN));
        // The keys declared are the keys sent, so SDL's mapping for this layout fits.
        let shape = Shape::ds4();
        assert!(v.iter().filter(|e| e.type_ == EV_KEY).all(|e| shape.keys.contains(&e.code)));
        assert_eq!(shape.keys.len(), 13);
    }

    #[test]
    fn motion_is_in_sdls_units() {
        let m = Motion { gyro: [std::f32::consts::PI, -1.0, 100.0], accel: [0.0, STANDARD_GRAVITY, -5.0 * STANDARD_GRAVITY] };
        let v = motion_events(&m, (1 << 31) + 5);
        let get = |kind, code| v.iter().find(|e| e.type_ == kind && e.code == code).map(|e| e.value);
        assert_eq!(get(EV_ABS, ABS_Y), Some(ACCEL_PER_G), "1 g");
        assert_eq!(get(EV_ABS, ABS_Z), Some(-4 * ACCEL_PER_G), "held at the sensor's range");
        assert_eq!(get(EV_ABS, ABS_RX), Some(180 * GYRO_PER_DEGREE), "pi rad/s is 180 degrees a second");
        assert_eq!(get(EV_ABS, ABS_RY), Some((-1f32.to_degrees() * GYRO_PER_DEGREE as f32).round() as i32));
        assert_eq!(get(EV_ABS, ABS_RZ), Some(2048 * GYRO_PER_DEGREE));
        assert_eq!(get(EV_MSC, MSC_TIMESTAMP), Some(5), "wraps within 31 bits");
        // What SDL computes back from the resolution it reads: value * g / resolution.
        let back = get(EV_ABS, ABS_Y).unwrap() as f32 * STANDARD_GRAVITY / ACCEL_PER_G as f32;
        assert!((back - STANDARD_GRAVITY).abs() < 1e-3);
        let motion = Shape::ds4_motion();
        assert!(motion.sensors && !motion.rumble && motion.keys.is_empty());
        assert!(motion.name.ends_with(" Motion Sensors") && motion.name.starts_with(DS4_NAME));
    }

    #[test]
    fn a_place_keeps_its_uniq() {
        assert_eq!(uniq(1), uniq(1));
        assert_ne!(uniq(1), uniq(2));
        let u = uniq(1);
        assert_eq!(u.len(), 17);
        assert!(u.split(':').all(|b| b.len() == 2 && u8::from_str_radix(b, 16).is_ok()));
        let first = u8::from_str_radix(&u[..2], 16).unwrap();
        assert_eq!(first & 0x03, 0x02, "locally administered, unicast");
    }

    #[test]
    fn reports_become_xpad_events() {
        let r = XusbReport {
            buttons: xusb::A | xusb::DPAD_LEFT | xusb::DPAD_DOWN,
            left_trigger: 255,
            right_trigger: 0,
            thumb_lx: -32768,
            thumb_ly: 32767,
            thumb_rx: 0,
            thumb_ry: -32768,
        };
        let v = events_for(&r);
        let get = |kind, code| v.iter().find(|e| e.type_ == kind && e.code == code).map(|e| e.value);
        assert_eq!(get(EV_KEY, 0x130), Some(1));
        assert_eq!(get(EV_KEY, 0x131), Some(0));
        assert_eq!(get(EV_ABS, ABS_X), Some(-32768));
        assert_eq!(get(EV_ABS, ABS_Y), Some(-32768), "up is negative");
        assert_eq!(get(EV_ABS, ABS_RY), Some(32767), "down is positive");
        assert_eq!(get(EV_ABS, ABS_Z), Some(255));
        assert_eq!(get(EV_ABS, ABS_HAT0X), Some(-1));
        assert_eq!(get(EV_ABS, ABS_HAT0Y), Some(1));
        assert_eq!(v.last().map(|e| e.type_), Some(EV_SYN));
    }
}
