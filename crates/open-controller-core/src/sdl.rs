//! A thin wrapper over the parts of SDL 3 that read gamepads.
//!
//! SDL does the hard work of talking to each controller in its own protocol: the DualShock 4
//! and DualSense over USB, Bluetooth and the Sony receiver, Switch Pro and Joy-Con, Xbox pads
//! over XInput, and hundreds of generic pads through the bundled mapping database. Everything
//! here must run on the one thread that called [`Sdl::init`]: SDL reports hot-plugging only to
//! that thread, and keeping all calls there avoids contention on its joystick lock. Rumble is
//! the exception: each controller gets it from a thread of its own (see [`Rumbler`]).

use crate::device::{Form, PadType, Power, SdlConnection};
use crate::extras::{Features, TOUCH_LEFT, TOUCH_RIGHT, TOUCH_TWO};
use crate::mapping::{self, PadState, RAW_AXES, RAW_HATS, RawInput, button};
use crate::motion::{Finger, touch_buttons};
use crate::report::{Facts, model_path};
use sdl3_sys::everything::*;
use std::ffi::{CStr, c_char};
use std::marker::PhantomData;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

static MAPPINGS: &str = include_str!("../assets/gamecontrollerdb.txt");

/// A rumble request that takes this long means a controller that hardly answers (one behind a
/// stuck uinput driver takes 30 s): it gets no more, so it cannot hold SDL up again.
const RUMBLE_STALL: Duration = Duration::from_secs(5);
/// The shortest time between two rumble changes sent to a controller. Up to 3.4.20, SDL read none
/// of a HID controller's input while it wrote one rumble change to it: a game that changed rumble
/// every frame, faster than a receiver took it, was the likely reason a Flydigi Vader 5 Pro sent no
/// input for seconds. SDL 3.4.22 reads and writes apart, but that cause was never confirmed on the
/// pad, so changes stay paced.
const RUMBLE_GAP: Duration = Duration::from_millis(50);
/// Rumble threads of closed controllers and other threads that use SDL ([`leave`]), which must be
/// done before SDL quits, and how long quitting waits for them.
static LEAVING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
const LEAVE_WAIT: Duration = Duration::from_secs(1);

/// Wheels newer than SDL's own list of them, which it would take for gamepads: Logitech RS50
/// Base for PlayStation/PC.
const WHEELS: &CStr = c"0x046d/0xc276";

/// Controllers with the DualSense's reports that SDL's list lacks: the SCUF Omega in PS5 mode, on
/// its cable and its receiver. SDL finds others like them by asking what they can do; these are
/// read even when they do not answer, without the touchpad and the motion.
const PS5_PADS: &CStr = c"0x1b1c/0x3a27=PS5,0x1b1c/0x3a29=PS5";

/// Whether SDL reads a pad of `PS5_PADS` without its answer, which would have given it a touchpad.
/// It then takes the battery from the DualSense's own byte, where these pads have something else.
fn ps5_battery_misread(vendor: u16, product: u16, touchpad: bool) -> bool {
    !touchpad && matches!((vendor, product), (0x1b1c, 0x3a27 | 0x3a29))
}

fn text(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}

/// A controller's name without the maker Windows puts in place of a missing one, "(Standard
/// system devices)" in the system's language, which SDL writes before the product's name:
/// "(Dispositivos padrão do sistema) Twin USB Joystick" is a "Twin USB Joystick".
fn display_name(name: String) -> String {
    match name.strip_prefix('(').and_then(|n| n.split_once(") ")) {
        Some((_, product)) if !product.trim().is_empty() => product.trim().to_string(),
        _ => name,
    }
}

/// A string of HIDAPI's wide characters, read up to its end; empty when there is none.
///
/// # Safety
/// `p` is null or points to a string ending in a zero.
pub(crate) unsafe fn wide_text<T: Copy + Into<i64>>(p: *const T) -> String {
    let mut out = String::new();
    if p.is_null() {
        return out;
    }
    let mut i = 0;
    loop {
        let c: i64 = unsafe { *p.add(i) }.into();
        if c == 0 {
            return out;
        }
        out.push(u32::try_from(c).ok().and_then(char::from_u32).unwrap_or('\u{FFFD}'));
        i += 1;
    }
}

pub fn error() -> String {
    text(SDL_GetError()).unwrap_or_else(|| "unknown SDL error".into())
}

/// The linked SDL version, such as `3.4.18`.
pub fn version() -> String {
    let v = SDL_GetVersion();
    format!("{}.{}.{}", v / 1_000_000, v / 1000 % 1000, v % 1000)
}

pub enum Event {
    GamepadAdded(u32),
    GamepadRemoved(u32),
    /// A new input report from the gamepad has been applied.
    GamepadUpdated(u32),
    Battery(u32),
    JoystickAdded(u32),
    JoystickRemoved(u32),
    Other,
}

const JOYCON_LEFT: u16 = 0x2006;
const JOYCON_RIGHT: u16 = 0x2007;
/// The charging grip, which shows each Joy-Con in it on its own, "(L)" or "(R)" in its name.
const JOYCON_GRIP: u16 = 0x200E;

fn combine(split_joycons: bool) -> &'static CStr {
    if split_joycons { c"0" } else { c"1" }
}

/// SDL, initialised for gamepads only. Not `Send`: it stays on the thread that created it.
pub struct Sdl {
    _thread_bound: PhantomData<*const ()>,
    /// Whether SDL was asked for events yet.
    #[cfg(any(windows, target_os = "macos"))]
    polled: std::cell::Cell<bool>,
}

impl Sdl {
    /// `split_joycons`: each Joy-Con is a controller of its own, held sideways, rather than SDL
    /// joining a left and a right one into one controller.
    pub fn init(split_joycons: bool) -> Result<Sdl, String> {
        let hints: [(*const c_char, &CStr); 9] = [
            // There is no window to have focus; controllers must be read while a game has it.
            (SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1"),
            // Full reports from PlayStation controllers on Bluetooth, which carry everything.
            (SDL_HINT_JOYSTICK_ENHANCED_REPORTS, c"1"),
            // Player number on the DualSense and Switch lights, set from the XInput slot.
            (SDL_HINT_JOYSTICK_HIDAPI_PS5_PLAYER_LED, c"1"),
            (SDL_HINT_JOYSTICK_HIDAPI_SWITCH_PLAYER_LED, c"1"),
            (SDL_HINT_JOYSTICK_HIDAPI_SWITCH_HOME_LED, c"1"),
            // A DualShock 3 behind DsHidMini in its SXS mode, which stands in for Sony's
            // sixaxis.sys: without that driver Windows cannot start the controller at all.
            (SDL_HINT_JOYSTICK_HIDAPI_PS3_SIXAXIS_DRIVER, c"1"),
            (SDL_HINT_JOYSTICK_HIDAPI_COMBINE_JOY_CONS, combine(split_joycons)),
            // Added to SDL's built-in list, not in its place.
            (SDL_HINT_JOYSTICK_WHEEL_DEVICES, WHEELS),
            (SDL_HINT_GAMECONTROLLERTYPE, PS5_PADS),
        ];
        unsafe {
            for (name, value) in hints {
                SDL_SetHint(name, value.as_ptr());
            }
            // A Wii Remote on Bluetooth gives Windows and macOS no buttons or axes; only SDL's
            // Wii driver reads it, and SDL leaves that off by default (it fails on the
            // DolphinBar). Linux has its own driver in the kernel.
            #[cfg(any(windows, target_os = "macos"))]
            SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_WII, c"1".as_ptr());
            if !SDL_Init(SDL_INIT_GAMEPAD) {
                return Err(error());
            }
            // State is read whole after each report (UPDATE_COMPLETE), so the per-axis and
            // per-button events, dozens per report, would only be queued and thrown away.
            for ty in [
                SDL_EVENT_JOYSTICK_AXIS_MOTION,
                SDL_EVENT_JOYSTICK_BALL_MOTION,
                SDL_EVENT_JOYSTICK_HAT_MOTION,
                SDL_EVENT_JOYSTICK_BUTTON_DOWN,
                SDL_EVENT_JOYSTICK_BUTTON_UP,
                SDL_EVENT_GAMEPAD_AXIS_MOTION,
                SDL_EVENT_GAMEPAD_BUTTON_DOWN,
                SDL_EVENT_GAMEPAD_BUTTON_UP,
                SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN,
                SDL_EVENT_GAMEPAD_TOUCHPAD_MOTION,
                SDL_EVENT_GAMEPAD_TOUCHPAD_UP,
                SDL_EVENT_GAMEPAD_SENSOR_UPDATE,
            ] {
                SDL_SetEventEnabled(ty.0, false);
            }
            let io = SDL_IOFromConstMem(MAPPINGS.as_ptr().cast(), MAPPINGS.len());
            SDL_AddGamepadMappingsFromIO(io, true);
        }
        Ok(Sdl {
            _thread_bound: PhantomData,
            #[cfg(any(windows, target_os = "macos"))]
            polled: std::cell::Cell::new(false),
        })
    }

    pub fn poll(&self) -> Option<Event> {
        // The virtual controllers' driver starts between SDL and the first look for events, and
        // can take longer than SDL's Wii driver waits.
        #[cfg(any(windows, target_os = "macos"))]
        if !self.polled.replace(true) {
            unsafe {
                let mut n = 0;
                let ids = SDL_GetJoysticks(&mut n);
                for i in 0..if ids.is_null() { 0 } else { n as usize } {
                    self.wake_wii((*ids.add(i)).0);
                }
                SDL_free(ids.cast());
            }
        }
        let mut ev = SDL_Event::default();
        if !unsafe { SDL_PollEvent(&mut ev) } {
            return None;
        }
        let ty = SDL_EventType(unsafe { ev.r#type });
        Some(unsafe {
            match ty {
                SDL_EVENT_GAMEPAD_ADDED => Event::GamepadAdded(ev.gdevice.which.0),
                SDL_EVENT_GAMEPAD_REMOVED => Event::GamepadRemoved(ev.gdevice.which.0),
                SDL_EVENT_GAMEPAD_UPDATE_COMPLETE => Event::GamepadUpdated(ev.gdevice.which.0),
                SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN | SDL_EVENT_GAMEPAD_TOUCHPAD_MOTION | SDL_EVENT_GAMEPAD_TOUCHPAD_UP => {
                    Event::GamepadUpdated(ev.gtouchpad.which.0)
                }
                SDL_EVENT_JOYSTICK_BATTERY_UPDATED => Event::Battery(ev.jbattery.which.0),
                SDL_EVENT_JOYSTICK_ADDED => Event::JoystickAdded(ev.jdevice.which.0),
                SDL_EVENT_JOYSTICK_REMOVED => Event::JoystickRemoved(ev.jdevice.which.0),
                _ => Event::Other,
            }
        })
    }

    /// Splits the Joy-Cons SDL joined, or joins them again. SDL takes it up on its next look at
    /// the devices: a pair leaves and its two Joy-Cons come as controllers of their own (over
    /// Bluetooth, on their next report), or the other way round.
    pub fn split_joycons(&self, on: bool) {
        unsafe { SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_COMBINE_JOY_CONS, combine(on).as_ptr()) };
    }

    /// The Joy-Cons connected, whatever SDL made of them, in the order SDL found them: whether
    /// each is a right one, and its device path, as SDL gives it for a Joy-Con on its own.
    pub fn joycons(&self) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        unsafe {
            let devs = SDL_hid_enumerate(0x057E, 0);
            let mut d = devs;
            while !d.is_null() {
                let info = &*d;
                let right = match info.product_id {
                    JOYCON_LEFT => Some(false),
                    JOYCON_RIGHT => Some(true),
                    JOYCON_GRIP => {
                        let name = wide_text(info.product_string);
                        if name.contains("(L)") {
                            Some(false)
                        } else if name.contains("(R)") {
                            Some(true)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let (Some(right), Some(path)) = (right, text(info.path)) {
                    out.push((right, path));
                }
                d = info.next;
            }
            if !devs.is_null() {
                SDL_hid_free_enumeration(devs);
            }
        }
        out
    }

    pub fn is_gamepad(&self, id: u32) -> bool {
        unsafe { SDL_IsGamepad(SDL_JoystickID(id)) }
    }

    /// Name, vendor and product of a joystick SDL has no gamepad mapping for.
    pub fn joystick_info(&self, id: u32) -> (String, u16, u16) {
        let id = SDL_JoystickID(id);
        unsafe {
            (
                text(SDL_GetJoystickNameForID(id)).map(display_name).unwrap_or_else(|| "Unknown controller".into()),
                SDL_GetJoystickVendorForID(id),
                SDL_GetJoystickProductForID(id),
            )
        }
    }

    /// What a joystick is made for, as SDL tells it from its ids.
    pub fn joystick_form(&self, id: u32) -> Form {
        form(unsafe { SDL_GetJoystickTypeForID(SDL_JoystickID(id)) })
    }

    /// A joystick SDL has no gamepad mapping for, opened to read what it sends.
    pub fn open_joystick(&self, id: u32) -> Option<Joystick> {
        #[cfg(any(windows, target_os = "macos"))]
        self.wake_wii(id);
        let js = unsafe { SDL_OpenJoystick(SDL_JoystickID(id)) };
        (!js.is_null()).then_some(Joystick { js })
    }

    /// Its device path as SDL gives it, for the device tree.
    pub fn joystick_path(&self, id: u32) -> String {
        text(unsafe { SDL_GetJoystickPathForID(SDL_JoystickID(id)) }).unwrap_or_default()
    }

    /// The GUID SDL keys its gamepad mappings by: the bus, the ids, the version and a sum of the
    /// name.
    pub fn joystick_guid(&self, id: u32) -> String {
        guid_string(unsafe { SDL_GetJoystickGUIDForID(SDL_JoystickID(id)) })
    }

    /// Adds a gamepad mapping, or replaces the one for its GUID. A joystick it gives a layout to
    /// for the first time comes as a new gamepad. Returns whether SDL took it.
    pub fn add_mapping(&self, line: &str) -> bool {
        let Ok(line) = std::ffi::CString::new(line) else { return false };
        unsafe { SDL_AddGamepadMapping(line.as_ptr()) >= 0 }
    }

    /// What SDL says about a joystick it has no gamepad mapping for, opened for a moment if it
    /// is not open already.
    pub fn joystick_facts(&self, id: u32) -> Facts {
        let jid = SDL_JoystickID(id);
        unsafe {
            let open = SDL_GetJoystickFromID(jid);
            let js = if open.is_null() { SDL_OpenJoystick(jid) } else { open };
            let mut f = Facts {
                vendor: SDL_GetJoystickVendorForID(jid),
                product: SDL_GetJoystickProductForID(jid),
                version: SDL_GetJoystickProductVersionForID(jid),
                joystick_name: text(SDL_GetJoystickNameForID(jid)).unwrap_or_default(),
                guid: guid_string(SDL_GetJoystickGUIDForID(jid)),
                path: model_path(&text(SDL_GetJoystickPathForID(jid)).unwrap_or_default()),
                joystick_type: joystick_type(SDL_GetJoystickTypeForID(jid)).into(),
                ..Facts::default()
            };
            if !js.is_null() {
                joystick_counts(js, &mut f);
                f.firmware = SDL_GetJoystickFirmwareVersion(js);
                f.connection = connection_name(SDL_GetJoystickConnectionState(js));
                let props = SDL_GetJoystickProperties(js);
                let caps = [
                    (SDL_PROP_JOYSTICK_CAP_RUMBLE_BOOLEAN, "rumble"),
                    (SDL_PROP_JOYSTICK_CAP_TRIGGER_RUMBLE_BOOLEAN, "trigger rumble"),
                    (SDL_PROP_JOYSTICK_CAP_RGB_LED_BOOLEAN, "light bar"),
                    (SDL_PROP_JOYSTICK_CAP_MONO_LED_BOOLEAN, "light"),
                    (SDL_PROP_JOYSTICK_CAP_PLAYER_LED_BOOLEAN, "player lights"),
                ];
                f.capabilities =
                    caps.into_iter().filter(|&(c, _)| SDL_GetBooleanProperty(props, c, false)).map(|(_, n)| n.to_string()).collect();
                if open.is_null() {
                    SDL_CloseJoystick(js);
                }
            }
            f
        }
    }

    /// Asks a Wii controller for its status, for SDL not to drop it before it is opened. SDL's Wii
    /// driver (3.4.22) drops one that sent nothing in the last 3 s, checks that before it opens
    /// it, and counts from SDL's start: a Wii Remote connected later, which only talks when a
    /// button moves, was dropped until it was turned off and on. Its answer reaches SDL's handle
    /// too.
    #[cfg(any(windows, target_os = "macos"))]
    fn wake_wii(&self, id: u32) {
        let id = SDL_JoystickID(id);
        unsafe {
            let ids = (SDL_GetJoystickVendorForID(id), SDL_GetJoystickProductForID(id));
            if !read_by_wii_driver(ids.0, ids.1, &SDL_GetJoystickGUIDForID(id)) || !SDL_GetJoystickFromID(id).is_null() {
                return;
            }
            let path = SDL_GetJoystickPathForID(id);
            if path.is_null() || SDL_hid_init() != 0 {
                return;
            }
            let dev = SDL_hid_open_path(path);
            if !dev.is_null() {
                let ask = [0x15, 0x00];
                let until = Instant::now() + WII_ANSWER;
                let mut buf = [0u8; 32];
                if SDL_hid_write(dev, ask.as_ptr(), ask.len()) >= 0 {
                    while Instant::now() < until {
                        let n = SDL_hid_read_timeout(dev, buf.as_mut_ptr(), buf.len(), 20);
                        if n < 0 || n > 0 && buf[0] == 0x20 {
                            break;
                        }
                    }
                }
                SDL_hid_close(dev);
            }
            SDL_hid_exit();
        }
    }

    pub fn open(&self, id: u32) -> Option<Gamepad> {
        #[cfg(any(windows, target_os = "macos"))]
        self.wake_wii(id);
        let gp = unsafe { SDL_OpenGamepad(SDL_JoystickID(id)) };
        (!gp.is_null()).then(|| {
            let path = text(unsafe { SDL_GetGamepadPath(gp) }).unwrap_or_default();
            let pressure = unsafe { has_pressure(gp) };
            Gamepad { gp, rumbler: Rumbler::start(SDL_JoystickID(id), path), pressure }
        })
    }
}

/// How long a Wii controller has to answer before it is opened anyway.
#[cfg(any(windows, target_os = "macos"))]
const WII_ANSWER: Duration = Duration::from_millis(250);

/// Whether SDL's own Wii driver (`h` in the GUID) reads this one.
#[cfg(any(windows, target_os = "macos", test))]
fn read_by_wii_driver(vendor: u16, product: u16, guid: &SDL_GUID) -> bool {
    vendor == 0x057e && matches!(product, 0x0306 | 0x0330) && guid.data[14] == b'h'
}

#[derive(Default)]
struct RumbleRequest {
    /// The latest rumble asked for and not sent yet: low, high, milliseconds.
    want: Option<(u16, u16, u32)>,
    /// The same for the triggers' motors: left, right, milliseconds.
    triggers: Option<(u16, u16, u32)>,
    stop: bool,
}

impl RumbleRequest {
    fn take(&mut self) -> Option<Rumble> {
        let r = Rumble { motors: self.want.take(), triggers: self.triggers.take() };
        (r.motors.is_some() || r.triggers.is_some()).then_some(r)
    }
}

/// What a rumble thread sends at once.
struct Rumble {
    motors: Option<(u16, u16, u32)>,
    triggers: Option<(u16, u16, u32)>,
}

/// Sends one controller's rumble from a thread of its own, so a controller slow to take it
/// never holds up the input thread. Only the latest request waits; older ones are dropped.
struct Rumbler {
    shared: Arc<(Mutex<RumbleRequest>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl Rumbler {
    fn start(id: SDL_JoystickID, path: String) -> Rumbler {
        let shared = Arc::new((Mutex::new(RumbleRequest::default()), Condvar::new()));
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("open-controller-rumble".into()).spawn(move || Rumbler::run(id, &path, &theirs)).ok();
        Rumbler { shared, thread }
    }

    fn run(id: SDL_JoystickID, path: &str, shared: &(Mutex<RumbleRequest>, Condvar)) {
        let (lock, wake) = shared;
        let mut route = Route::of(path);
        let mut stalled = false;
        let mut sent: Option<Instant> = None;
        loop {
            let take = || {
                let Ok(mut r) = lock.lock() else { return None };
                loop {
                    if let Some(w) = r.take() {
                        return Some(w);
                    }
                    if r.stop {
                        return None;
                    }
                    let Ok(next) = wake.wait(r) else { return None };
                    r = next;
                }
            };
            let Some(mut want) = take() else { return };
            if let Some(wait) = sent.map(|at| RUMBLE_GAP.saturating_sub(at.elapsed())).filter(|w| !w.is_zero()) {
                std::thread::sleep(wait);
                // What was asked for meanwhile replaces it.
                if let Ok(mut r) = lock.lock()
                    && let Some(w) = r.take()
                {
                    want = Rumble { motors: w.motors.or(want.motors), triggers: w.triggers.or(want.triggers) };
                }
            }
            if stalled {
                continue;
            }
            let asked = Instant::now();
            if let Some((low, high, ms)) = want.motors {
                route.send(id, low, high, ms);
            }
            if let Some((left, right, ms)) = want.triggers {
                route.send_triggers(id, left, right, ms);
            }
            sent = Some(asked);
            stalled = asked.elapsed() >= RUMBLE_STALL;
        }
    }

    fn send(&self, low: u16, high: u16, ms: u32) {
        let (lock, wake) = &*self.shared;
        if let Ok(mut r) = lock.lock() {
            r.want = Some((low, high, ms));
            wake.notify_one();
        }
    }

    fn send_triggers(&self, left: u16, right: u16, ms: u32) {
        let (lock, wake) = &*self.shared;
        if let Ok(mut r) = lock.lock() {
            r.triggers = Some((left, right, ms));
            wake.notify_one();
        }
    }
}

/// How a controller's rumble gets to it.
enum Route {
    Sdl,
    /// Straight to the event node of a controller another program makes through uinput, which
    /// SDL would wait on with every controller held (see `linux::ff`).
    #[cfg(target_os = "linux")]
    Node(crate::linux::ff::Rumble),
}

impl Route {
    #[cfg(target_os = "linux")]
    fn of(path: &str) -> Route {
        use crate::linux::ff;
        match ff::is_userspace(path).then(|| ff::Rumble::open(path)).flatten() {
            Some(r) => Route::Node(r),
            None => Route::Sdl,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn of(_: &str) -> Route {
        Route::Sdl
    }

    fn send(&mut self, id: SDL_JoystickID, low: u16, high: u16, ms: u32) {
        match self {
            // The gamepad may have been closed meanwhile: SDL then finds no gamepad for the id,
            // or refuses the pointer, as it checks every object it is given.
            Route::Sdl => unsafe {
                let gp = SDL_GetGamepadFromID(id);
                if !gp.is_null() {
                    SDL_RumbleGamepad(gp, low, high, ms);
                }
            },
            #[cfg(target_os = "linux")]
            Route::Node(r) => {
                let _ = r.set(low, high, ms);
            }
        }
    }

    /// Only through SDL: a controller another program makes has no trigger motors to reach.
    fn send_triggers(&mut self, id: SDL_JoystickID, left: u16, right: u16, ms: u32) {
        match self {
            Route::Sdl => unsafe {
                let gp = SDL_GetGamepadFromID(id);
                if !gp.is_null() {
                    SDL_RumbleGamepadTriggers(gp, left, right, ms);
                }
            },
            #[cfg(target_os = "linux")]
            Route::Node(_) => {}
        }
    }
}

impl Drop for Rumbler {
    /// Not waited for here: the input thread must not wait on a controller that does not answer.
    /// SDL quits only once every rumble thread is done.
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        if let Ok(mut r) = lock.lock() {
            r.stop = true;
            wake.notify_one();
        }
        if let Some(t) = self.thread.take() {
            leave(t);
        }
    }
}

/// A thread that may still use SDL, to be done before SDL quits: it is waited for then, briefly,
/// and SDL is left running past that rather than quit under it.
pub(crate) fn leave(t: JoinHandle<()>) {
    if let Ok(mut leaving) = LEAVING.lock() {
        leaving.retain(|t| !t.is_finished());
        leaving.push(t);
    }
}

fn guid_string(g: SDL_GUID) -> String {
    let mut buf = [0 as c_char; 33];
    unsafe { SDL_GUIDToString(g, buf.as_mut_ptr(), buf.len() as i32) };
    text(buf.as_ptr()).unwrap_or_default()
}

fn joystick_type(t: SDL_JoystickType) -> &'static str {
    match t {
        SDL_JOYSTICK_TYPE_GAMEPAD => "gamepad",
        SDL_JOYSTICK_TYPE_WHEEL => "wheel",
        SDL_JOYSTICK_TYPE_ARCADE_STICK => "arcade stick",
        SDL_JOYSTICK_TYPE_FLIGHT_STICK => "flight stick",
        SDL_JOYSTICK_TYPE_DANCE_PAD => "dance pad",
        SDL_JOYSTICK_TYPE_GUITAR => "guitar",
        SDL_JOYSTICK_TYPE_DRUM_KIT => "drum kit",
        SDL_JOYSTICK_TYPE_ARCADE_PAD => "arcade pad",
        SDL_JOYSTICK_TYPE_THROTTLE => "throttle",
        _ => "unknown",
    }
}

fn form(t: SDL_JoystickType) -> Form {
    match t {
        SDL_JOYSTICK_TYPE_FLIGHT_STICK => Form::FlightStick,
        SDL_JOYSTICK_TYPE_THROTTLE => Form::Throttle,
        SDL_JOYSTICK_TYPE_WHEEL => Form::Wheel,
        _ => Form::Gamepad,
    }
}

fn connection_name(c: SDL_JoystickConnectionState) -> String {
    match c {
        SDL_JOYSTICK_CONNECTION_WIRED => "wired",
        SDL_JOYSTICK_CONNECTION_WIRELESS => "wireless",
        _ => "unknown",
    }
    .into()
}

fn gamepad_type(t: SDL_GamepadType) -> String {
    text(unsafe { SDL_GetGamepadStringForType(t) }).unwrap_or_else(|| "unknown".into())
}

/// # Safety
/// `js` must be an open joystick.
unsafe fn joystick_counts(js: *mut SDL_Joystick, f: &mut Facts) {
    unsafe {
        f.axes = SDL_GetNumJoystickAxes(js);
        f.buttons = SDL_GetNumJoystickButtons(js);
        f.hats = SDL_GetNumJoystickHats(js);
        f.balls = SDL_GetNumJoystickBalls(js);
    }
}

impl Drop for Sdl {
    /// A rumble request that has not come back by then may still be inside SDL: SDL is then left
    /// running, for the process's end to clean up, rather than quit under it or waited on.
    fn drop(&mut self) {
        let leaving = LEAVING.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
        let until = Instant::now() + LEAVE_WAIT;
        let mut stuck = false;
        for t in leaving {
            while !t.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            if t.is_finished() {
                let _ = t.join();
            } else {
                stuck = true;
            }
        }
        if !stuck {
            unsafe { SDL_Quit() };
        }
    }
}

/// A joystick SDL has no gamepad mapping for, open while it is connected.
pub struct Joystick {
    js: *mut SDL_Joystick,
}

impl Joystick {
    /// Reads its buttons, axes and hats into `out`, from SDL's cache. Returns whether any changed.
    pub fn read(&self, out: &mut RawInput) -> bool {
        unsafe { read_joystick(self.js, out) }
    }
}

/// A joystick's buttons, axes and hats by its own numbering, into `out`, from SDL's cache.
/// Returns whether any changed.
unsafe fn read_joystick(js: *mut SDL_Joystick, out: &mut RawInput) -> bool {
    unsafe {
        let buttons = SDL_GetNumJoystickButtons(js).clamp(0, 64);
        let held = (0..buttons).filter(|&i| SDL_GetJoystickButton(js, i)).fold(0, |b, i| b | 1 << i);
        let mut changed = held != out.buttons;
        out.buttons = held;
        let axes = SDL_GetNumJoystickAxes(js).clamp(0, RAW_AXES as i32);
        changed |= set_all(&mut out.axes, (0..axes).map(|i| SDL_GetJoystickAxis(js, i)));
        let hats = SDL_GetNumJoystickHats(js).clamp(0, RAW_HATS as i32);
        changed |= set_all(&mut out.hats, (0..hats).map(|i| SDL_GetJoystickHat(js, i)));
        changed
    }
}

/// Puts `values` in `v`, without allocating once it is the right length. Returns whether it changed.
fn set_all<T: PartialEq>(v: &mut Vec<T>, values: impl ExactSizeIterator<Item = T>) -> bool {
    let n = values.len();
    let mut changed = v.len() != n;
    v.truncate(n);
    for (i, x) in values.enumerate() {
        match v.get_mut(i) {
            Some(y) if *y == x => {}
            Some(y) => (*y, changed) = (x, true),
            None => v.push(x),
        }
    }
    changed
}

impl Drop for Joystick {
    fn drop(&mut self) {
        unsafe { SDL_CloseJoystick(self.js) };
    }
}

pub struct Gamepad {
    gp: *mut SDL_Gamepad,
    rumbler: Rumbler,
    /// Its pressure-sensitive buttons come as joystick axes [`PRESSURE_AXIS`] on.
    pressure: bool,
}

const BUTTONS: u32 = button::COUNT;
/// SDL's PlayStation 3 drivers give the pressure of ten buttons as joystick axes 6 to 15, after
/// the sticks and triggers (`SDL_hidapi_ps3.c`), which its gamepad mappings leave out.
const PRESSURE_AXIS: i32 = 6;

/// Whether SDL's own PlayStation 3 driver reads the controller (its GUID's driver mark is `h`,
/// for HIDAPI), which gives the pressure of the buttons.
///
/// # Safety
/// `gp` must be an open gamepad.
unsafe fn has_pressure(gp: *mut SDL_Gamepad) -> bool {
    unsafe {
        let js = SDL_GetGamepadJoystick(gp);
        !js.is_null()
            && SDL_GetGamepadType(gp) == SDL_GAMEPAD_TYPE_PS3
            && SDL_GetJoystickGUID(js).data[14] == b'h'
            && SDL_GetNumJoystickAxes(js) == PRESSURE_AXIS + mapping::PRESSURE.len() as i32
    }
}

impl Gamepad {
    /// Its joystick's own buttons, axes and hats, under the gamepad mapping: what a report needs
    /// to find buttons SDL reads but the mapping leaves out. Returns whether any changed.
    pub fn read_raw(&self, out: &mut RawInput) -> bool {
        let js = unsafe { SDL_GetGamepadJoystick(self.gp) };
        !js.is_null() && unsafe { read_joystick(js, out) }
    }

    pub fn name(&self) -> String {
        text(unsafe { SDL_GetGamepadName(self.gp) }).map(display_name).unwrap_or_else(|| "Controller".into())
    }

    pub fn vendor(&self) -> u16 {
        unsafe { SDL_GetGamepadVendor(self.gp) }
    }

    pub fn product(&self) -> u16 {
        unsafe { SDL_GetGamepadProduct(self.gp) }
    }

    pub fn serial(&self) -> Option<String> {
        text(unsafe { SDL_GetGamepadSerial(self.gp) })
    }

    pub fn path(&self) -> String {
        text(unsafe { SDL_GetGamepadPath(self.gp) }).unwrap_or_default()
    }

    pub fn pad_type(&self) -> PadType {
        match unsafe { SDL_GetGamepadType(self.gp) } {
            SDL_GAMEPAD_TYPE_STANDARD => PadType::Standard,
            SDL_GAMEPAD_TYPE_XBOX360 => PadType::Xbox360,
            SDL_GAMEPAD_TYPE_XBOXONE => PadType::XboxOne,
            SDL_GAMEPAD_TYPE_PS3 => PadType::Ps3,
            SDL_GAMEPAD_TYPE_PS4 => PadType::Ps4,
            SDL_GAMEPAD_TYPE_PS5 => PadType::Ps5,
            SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO => PadType::SwitchPro,
            SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT => PadType::JoyConLeft,
            SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT => PadType::JoyConRight,
            SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR => PadType::JoyConPair,
            SDL_GAMEPAD_TYPE_GAMECUBE => PadType::GameCube,
            // Valve's controllers have the standard layout, Xbox-style face buttons included.
            // Not an Xbox type: on Linux that would leave one to games as an Xbox controller the
            // kernel already reads, which it is not.
            SDL_GAMEPAD_TYPE_STEAM => PadType::Standard,
            _ => PadType::Unknown,
        }
    }

    /// What it is made for, as SDL tells it from its ids: a flight stick SDL is given a mapping
    /// for is still one.
    pub fn form(&self) -> Form {
        let js = unsafe { SDL_GetGamepadJoystick(self.gp) };
        if js.is_null() { Form::Gamepad } else { form(unsafe { SDL_GetJoystickType(js) }) }
    }

    pub fn connection(&self) -> SdlConnection {
        match unsafe { SDL_GetGamepadConnectionState(self.gp) } {
            SDL_JOYSTICK_CONNECTION_WIRED => SdlConnection::Wired,
            SDL_JOYSTICK_CONNECTION_WIRELESS => SdlConnection::Wireless,
            _ => SdlConnection::Unknown,
        }
    }

    pub fn power(&self) -> Power {
        if ps5_battery_misread(self.vendor(), self.product(), unsafe { SDL_GetNumGamepadTouchpads(self.gp) } > 0) {
            return Power::Unknown;
        }
        let mut pct = -1;
        let state = unsafe { SDL_GetGamepadPowerInfo(self.gp, &mut pct) };
        let pct = (0..=100).contains(&pct).then_some(pct as u8);
        match state {
            SDL_POWERSTATE_ON_BATTERY => Power::Battery(pct),
            SDL_POWERSTATE_CHARGING => Power::Charging(pct),
            SDL_POWERSTATE_CHARGED => Power::Charged,
            SDL_POWERSTATE_NO_BATTERY => Power::Wired,
            _ => Power::Unknown,
        }
    }

    /// Whether SDL's Flydigi driver took the controller for an Apex 2, whose triggers and extra
    /// buttons it reads wrong (see `flydigi`). The ids are the Vader's too; the GUID's last byte
    /// is the model SDL found.
    pub fn is_flydigi_apex2(&self) -> bool {
        (self.vendor(), self.product()) == (crate::flydigi::VENDOR, crate::flydigi::PRODUCT)
            && self.flydigi_type() == Some(crate::flydigi::sdl_type::APEX2)
    }

    /// For a Flydigi pad SDL reads with its own Flydigi driver, rather than as a plain gamepad: the
    /// model it found, `SDL_FlyDigiControllerType` (see `flydigi::sdl_type`), 0 when it does not
    /// know it. A newer pad whose app does not let other programs take it over is read the plain
    /// way, through XInput, and gives `None`.
    pub fn flydigi_type(&self) -> Option<u8> {
        if ![crate::flydigi::VENDOR, crate::flydigi::V2_VENDOR].contains(&self.vendor()) {
            return None;
        }
        unsafe {
            let js = SDL_GetGamepadJoystick(self.gp);
            if js.is_null() {
                return None;
            }
            let guid = SDL_GetJoystickGUID(js);
            (guid.data[14] == b'h').then_some(guid.data[15])
        }
    }

    pub fn has_button(&self, b: u32) -> bool {
        unsafe { SDL_GamepadHasButton(self.gp, SDL_GamepadButton(b as i32)) }
    }

    pub fn features(&self) -> Features {
        unsafe {
            let props = SDL_GetGamepadProperties(self.gp);
            let cap = |name| SDL_GetBooleanProperty(props, name, false);
            let sixaxis = self.is_sixaxis();
            Features {
                touchpad: SDL_GetNumGamepadTouchpads(self.gp) > 0,
                motion: SDL_GamepadHasSensor(self.gp, SDL_SENSOR_GYRO) || sixaxis,
                rumble: cap(SDL_PROP_GAMEPAD_CAP_RUMBLE_BOOLEAN),
                trigger_rumble: cap(SDL_PROP_GAMEPAD_CAP_TRIGGER_RUMBLE_BOOLEAN),
                light_bar: cap(SDL_PROP_GAMEPAD_CAP_RGB_LED_BOOLEAN),
                player_lights: cap(SDL_PROP_GAMEPAD_CAP_PLAYER_LED_BOOLEAN),
                pressure: self.pressure,
                sixaxis,
                // Set by the engine, which sends the effects: for the DualSense family, and a
                // Flydigi's once it says which model it is.
                force_triggers: false,
            }
        }
    }

    /// A Sony DualShock 3 that SDL reads from feature report 0, as with Sony's driver: behind
    /// DsHidMini in its SXS mode, on Windows. Its motion is read by `ds3::Sixaxis`.
    fn is_sixaxis(&self) -> bool {
        cfg!(windows)
            && self.pressure
            && (self.vendor(), self.product()) == (0x054C, 0x0268)
            && unsafe { SDL_GamepadHasSensor(self.gp, SDL_SENSOR_ACCEL) }
    }

    /// What SDL says about this controller, for a report on it.
    pub fn facts(&self) -> Facts {
        unsafe {
            let js = SDL_GetGamepadJoystick(self.gp);
            let mapping = SDL_GetGamepadMapping(self.gp);
            let props = SDL_GetGamepadProperties(self.gp);
            let caps = [
                (SDL_PROP_GAMEPAD_CAP_RUMBLE_BOOLEAN, "rumble"),
                (SDL_PROP_GAMEPAD_CAP_TRIGGER_RUMBLE_BOOLEAN, "trigger rumble"),
                (SDL_PROP_GAMEPAD_CAP_RGB_LED_BOOLEAN, "light bar"),
                (SDL_PROP_GAMEPAD_CAP_MONO_LED_BOOLEAN, "light"),
                (SDL_PROP_GAMEPAD_CAP_PLAYER_LED_BOOLEAN, "player lights"),
            ];
            let mut f = Facts {
                vendor: self.vendor(),
                product: self.product(),
                version: SDL_GetGamepadProductVersion(self.gp),
                firmware: SDL_GetGamepadFirmwareVersion(self.gp),
                joystick_name: if js.is_null() { String::new() } else { text(SDL_GetJoystickName(js)).unwrap_or_default() },
                gamepad_name: text(SDL_GetGamepadName(self.gp)),
                guid: if js.is_null() { String::new() } else { guid_string(SDL_GetJoystickGUID(js)) },
                path: model_path(&self.path()),
                gamepad_type: gamepad_type(SDL_GetGamepadType(self.gp)),
                real_type: gamepad_type(SDL_GetRealGamepadType(self.gp)),
                joystick_type: if js.is_null() { "unknown".into() } else { joystick_type(SDL_GetJoystickType(js)).into() },
                connection: format!("{:?}", self.connection()).to_lowercase(),
                mapping: text(mapping),
                touchpads: SDL_GetNumGamepadTouchpads(self.gp),
                sensors: [(SDL_SENSOR_GYRO, "gyro"), (SDL_SENSOR_ACCEL, "accelerometer")]
                    .into_iter()
                    .filter(|&(s, _)| SDL_GamepadHasSensor(self.gp, s))
                    .map(|(_, n)| n.to_string())
                    .collect(),
                capabilities: caps
                    .into_iter()
                    .filter(|&(c, _)| SDL_GetBooleanProperty(props, c, false))
                    .map(|(_, n)| n.to_string())
                    .collect(),
                ..Facts::default()
            };
            if !mapping.is_null() {
                SDL_free(mapping.cast());
            }
            if !js.is_null() {
                joystick_counts(js, &mut f);
            }
            f
        }
    }

    /// Reads the current state into `out`. SDL keeps it cached, so this costs no I/O.
    pub fn read(&self, out: &mut PadState) {
        let mut b = 0u64;
        for i in 0..BUTTONS {
            if unsafe { SDL_GetGamepadButton(self.gp, SDL_GamepadButton(i as i32)) } {
                b |= 1 << i;
            }
        }
        b |= self.touch_buttons(b & 1 << button::TOUCHPAD != 0, out);
        out.buttons = b;
        for (i, a) in out.axes.iter_mut().enumerate() {
            *a = unsafe { SDL_GetGamepadAxis(self.gp, SDL_GamepadAxis(i as i32)) };
        }
        if self.pressure {
            let js = unsafe { SDL_GetGamepadJoystick(self.gp) };
            for (i, p) in out.pressure.iter_mut().enumerate() {
                // -32768 released to 32767 pressed all the way, as `byte * 257 - 32768`.
                let v = unsafe { SDL_GetJoystickAxis(js, PRESSURE_AXIS + i as i32) };
                *p = ((i32::from(v) + 32768) / 257) as u8;
            }
        }
    }

    /// The touchpad's halves and two-finger touch, as the bits OpenController gives them.
    fn touch_buttons(&self, clicked: bool, out: &mut PadState) -> u64 {
        unsafe {
            out.touches = Default::default();
            if SDL_GetNumGamepadTouchpads(self.gp) == 0 {
                return 0;
            }
            let n = SDL_GetNumGamepadTouchpadFingers(self.gp, 0).clamp(0, 4);
            let mut fingers = [Finger::default(); 4];
            for (i, f) in fingers.iter_mut().enumerate().take(n as usize) {
                let mut p = 0f32;
                SDL_GetGamepadTouchpadFinger(self.gp, 0, i as i32, &mut f.down, &mut f.x, &mut f.y, &mut p);
                if let Some(touch) = out.touches.get_mut(i) {
                    *touch = crate::mapping::Touch::from_position(f.down, f.x, f.y);
                }
            }
            let (left, right, two) = touch_buttons(clicked, &fingers[..n as usize]);
            u64::from(left) << TOUCH_LEFT | u64::from(right) << TOUCH_RIGHT | u64::from(two) << TOUCH_TWO
        }
    }

    /// Turns the gyro's reports on or off, and the accelerometer's; they cost bandwidth, so only
    /// while they are used. A controller that claims a sensor it cannot report may refuse, with
    /// SDL's error.
    pub fn set_sensors(&self, gyro: bool, accel: bool) -> Result<(), String> {
        let mut ok = true;
        for (s, on) in [(SDL_SENSOR_GYRO, gyro), (SDL_SENSOR_ACCEL, accel)] {
            if unsafe { SDL_GamepadHasSensor(self.gp, s) } {
                ok &= unsafe { SDL_SetGamepadSensorEnabled(self.gp, s, on) };
            }
        }
        if ok { Ok(()) } else { Err(error()) }
    }

    /// The accelerometer's last reading in m/s², if it is on.
    pub fn accel(&self) -> Option<[f32; 3]> {
        let mut v = [0f32; 3];
        unsafe { SDL_GetGamepadSensorData(self.gp, SDL_SENSOR_ACCEL, v.as_mut_ptr(), 3) }.then_some(v)
    }

    /// Whether SDL has the gyro's reports on.
    pub fn gyro_enabled(&self) -> bool {
        unsafe { SDL_GamepadSensorEnabled(self.gp, SDL_SENSOR_GYRO) }
    }

    /// The gyro's last reading in radians per second (pitch, yaw, roll), if it is on.
    pub fn gyro(&self) -> Option<[f32; 3]> {
        let mut v = [0f32; 3];
        unsafe { SDL_GetGamepadSensorData(self.gp, SDL_SENSOR_GYRO, v.as_mut_ptr(), 3) }.then_some(v)
    }

    /// `low` drives the large (left) motor and `high` the small one. SDL stops the rumble after
    /// `ms`, at most 65535, so a steady rumble has to be renewed. Sent from the controller's own
    /// rumble thread; this returns at once.
    pub fn rumble(&self, low: u16, high: u16, ms: u32) {
        self.rumbler.send(low, high, ms);
    }

    /// The motors in the triggers, on controllers SDL gives `trigger_rumble` for. Like `rumble`,
    /// it stops after `ms` and returns at once.
    pub fn rumble_triggers(&self, left: u16, right: u16, ms: u32) {
        self.rumbler.send_triggers(left, right, ms);
    }

    /// Lights the player number on controllers that show one (DualSense, Switch) and picks the
    /// matching light bar colour on a DualShock 4. `-1` turns the indicator off.
    pub fn set_player(&self, index: i32) {
        unsafe { SDL_SetGamepadPlayerIndex(self.gp, index) };
    }

    /// Adds fields to the gamepad mapping SDL uses for this controller, for buttons its driver
    /// reports but its mapping leaves out. Applies at once to the open gamepad.
    pub fn extend_mapping(&self, fields: &str) {
        unsafe {
            let current = SDL_GetGamepadMapping(self.gp);
            let Some(mapping) = text(current) else { return };
            SDL_free(current.cast());
            if fields.split(',').all(|f| mapping.split(',').any(|m| m == f)) {
                return;
            }
            let Ok(extended) = std::ffi::CString::new(format!("{},{fields}", mapping.trim_end_matches(','))) else { return };
            SDL_SetGamepadMapping(SDL_GetGamepadID(self.gp), extended.as_ptr());
        }
    }

    /// Colours the light bar; once set, the player number no longer changes it.
    pub fn set_led(&self, [r, g, b]: [u8; 3]) {
        unsafe { SDL_SetGamepadLED(self.gp, r, g, b) };
    }

    /// The light bar again, in one DualShock 4 output report with the rumble it has. SDL takes
    /// anything with Sony's ids for Sony's pad and sends it the light alone, which copies of the
    /// pad that want light and rumble together ignore (a comment in SDL's PS4 driver says so).
    pub fn set_ds4_light(&self, [r, g, b]: [u8; 3], low: u16, high: u16) {
        // SDL's `DS4EffectsState_t`: right (small) motor, left (large) motor, red, green, blue.
        let effect = [(high >> 8) as u8, (low >> 8) as u8, r, g, b, 0, 0];
        unsafe { SDL_SendGamepadEffect(self.gp, effect.as_ptr().cast(), effect.len() as i32) };
    }

    pub fn trigger_effect(&self, effects: [crate::lab::TriggerEffect; 2]) -> Result<(), String> {
        let data = crate::trigger_effect::report(effects);
        if unsafe { SDL_SendGamepadEffect(self.gp, data.as_ptr().cast(), data.len() as i32) } { Ok(()) } else { Err(error()) }
    }

    pub fn player(&self) -> Option<u8> {
        u8::try_from(unsafe { SDL_GetGamepadPlayerIndex(self.gp) }).ok()
    }
}

impl Drop for Gamepad {
    fn drop(&mut self) {
        unsafe { SDL_CloseGamepad(self.gp) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapping::axis;

    #[test]
    fn names_without_the_placeholder_maker() {
        assert_eq!(display_name("(Dispositivos padrão do sistema) Twin USB Joystick".into()), "Twin USB Joystick");
        assert_eq!(display_name("(Standard system devices) USB Gamepad".into()), "USB Gamepad");
        assert_eq!(display_name("Twin USB Joystick".into()), "Twin USB Joystick");
        assert_eq!(display_name("(Only parentheses)".into()), "(Only parentheses)");
        assert_eq!(display_name("(Standard system devices) ".into()), "(Standard system devices) ");
    }

    #[test]
    fn only_controllers_sdls_wii_driver_reads_are_woken() {
        let guid = |driver: u8| {
            let mut g = SDL_GUID::default();
            g.data[14] = driver;
            g
        };
        assert!(read_by_wii_driver(0x057e, 0x0306, &guid(b'h')));
        assert!(read_by_wii_driver(0x057e, 0x0330, &guid(b'h')));
        // Read some other way, another Nintendo controller, the DolphinBar's own ids.
        assert!(!read_by_wii_driver(0x057e, 0x0306, &guid(0)));
        assert!(!read_by_wii_driver(0x057e, 0x2009, &guid(b'h')));
        assert!(!read_by_wii_driver(0x0079, 0x1803, &guid(b'h')));
    }

    #[test]
    fn indices_match_sdl() {
        assert_eq!(button::SOUTH as i32, SDL_GAMEPAD_BUTTON_SOUTH.0);
        assert_eq!(button::GUIDE as i32, SDL_GAMEPAD_BUTTON_GUIDE.0);
        assert_eq!(button::DPAD_RIGHT as i32, SDL_GAMEPAD_BUTTON_DPAD_RIGHT.0);
        assert_eq!(button::MISC1 as i32, SDL_GAMEPAD_BUTTON_MISC1.0);
        assert_eq!(button::TOUCHPAD as i32, SDL_GAMEPAD_BUTTON_TOUCHPAD.0);
        assert_eq!(button::COUNT as i32, SDL_GAMEPAD_BUTTON_COUNT.0);
        assert_eq!(axis::LEFT_Y as i32, SDL_GAMEPAD_AXIS_LEFTY.0);
        assert_eq!(axis::RIGHT_TRIGGER as i32, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER.0);
        assert_eq!(axis::COUNT as i32, SDL_GAMEPAD_AXIS_COUNT.0);
    }

    /// The Linux lines OpenController adds itself: PlayStation controllers read through
    /// `hid-playstation`'s event node, at versions SDL's own database has no line for.
    const LINUX_LINES: [&str; 4] = [
        "030000004c050000e60c000000810000",
        "030000004c050000f20d000000810000",
        "030000004c050000f20d000011810000",
        "050000004c050000f20d000000810000",
    ];
    /// The Logitech Extreme 3D Pro, a flight stick SDL has no line for anywhere.
    const EXTREME_3D: [&str; 2] = ["030000006d04000015c2000000000000", "030000006d04000015c2000010010000"];
    /// The Logitech G29 as SDL's Logitech wheel driver reads it, any firmware: SDL leaves wheels
    /// without a mapping on purpose.
    const G29: &str = "030000006d0400004fc2000000006800";
    /// The Logitech G29 through the kernel's driver on Linux, any firmware, and through DirectInput.
    const G29_EVDEV: &str = "030000006d0400004fc2000000000000";
    /// The Logitech Driving Force GT as SDL's Logitech wheel driver reads it, and through the
    /// kernel's driver on Linux, any firmware, or DirectInput.
    const DFGT: [&str; 2] = ["030000006d0400009ac2000000006800", "030000006d0400009ac2000000000000"];
    /// The 8BitDo Ultimate 2C Wireless over Bluetooth on Linux when it comes with no ids, its GUID
    /// made from its name.
    const ULTIMATE_2C_NO_IDS: &str = "0500a76938426974446f20556c746900";

    #[test]
    fn wheels_added_to_sdls_list_are_known_models() {
        let ids: Vec<(u16, u16)> = WHEELS
            .to_str()
            .unwrap()
            .split(',')
            .map(|p| {
                let (v, p) = p.split_once('/').unwrap();
                let hex = |s: &str| u16::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
                (hex(v), hex(p))
            })
            .collect();
        assert_eq!(ids, [(0x046d, 0xc276)]);
        assert!(ids.iter().all(|&(v, p)| crate::models::lookup(v, p).is_some()));
    }

    #[test]
    fn ps5_pads_added_to_sdls_list_are_known_as_such() {
        let ids: Vec<(u16, u16)> = PS5_PADS
            .to_str()
            .unwrap()
            .split(',')
            .map(|p| {
                let (v, p) = p.strip_suffix("=PS5").unwrap().split_once('/').unwrap();
                let hex = |s: &str| u16::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
                (hex(v), hex(p))
            })
            .collect();
        assert_eq!(ids, [(0x1b1c, 0x3a27), (0x1b1c, 0x3a29)]);
        assert!(ids.iter().all(|&(v, p)| ps5_battery_misread(v, p, false) && !ps5_battery_misread(v, p, true)));
        assert!(!ps5_battery_misread(0x054c, 0x0ce6, false), "a DualSense's is where SDL looks");
        assert!(ids.iter().all(|&(v, p)| crate::models::lookup(v, p).is_some_and(|m| m.2 == crate::extras::Family::DualSense)));
    }

    #[test]
    fn the_g29_has_the_same_buttons_everywhere_and_its_own_pedals_on_windows() {
        let lines: Vec<&str> = MAPPINGS.lines().filter(|l| l.starts_with(G29)).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("platform:Linux,") && lines[1].ends_with("platform:Mac OS X,"));
        let body = |l: &str| l.split_once(',').and_then(|(_, b)| b.rsplit_once("platform:").map(|(b, _)| b.to_string()));
        assert_eq!(body(lines[0]), body(lines[1]));
        let b = body(lines[0]).unwrap();
        // The wheel, the throttle and the brake full when pressed, the paddles, the PS button.
        for part in
            ["leftx:a0,", "righttrigger:a2~,", "lefttrigger:a3~,", "rightshoulder:b4,", "leftshoulder:b5,", "guide:b24,", "dpup:h0.1,"]
        {
            assert!(b.contains(part), "{part} in {b}");
        }
        // The clutch and the shifter are left out.
        assert!(!b.contains(":a1,") && !b.contains(":b12,"), "{b}");
        // The kernel's driver numbers the axes and buttons the same way.
        let evdev: Vec<&str> = MAPPINGS.lines().filter(|l| l.starts_with(G29_EVDEV)).collect();
        assert_eq!(evdev.len(), 2);
        assert!(evdev[0].ends_with("platform:Linux,") && evdev[1].ends_with("platform:Windows,"));
        assert_eq!(body(evdev[0]), Some(b.clone()));
        // Logitech's driver on Windows has the same buttons, but the throttle and the brake on a1 and
        // a2 and the clutch on a3.
        let windows = b.replace("righttrigger:a2~,lefttrigger:a3~,", "righttrigger:a1~,lefttrigger:a2~,");
        assert_ne!(windows, b);
        assert_eq!(body(evdev[1]), Some(windows));
    }

    #[test]
    fn the_driving_force_gt_is_mapped_alike_everywhere() {
        let lines: Vec<&str> = MAPPINGS.lines().filter(|l| DFGT.iter().any(|g| l.starts_with(g))).collect();
        assert_eq!(lines.len(), 4);
        let platforms: Vec<&str> = lines.iter().filter_map(|l| l.rsplit_once("platform:").map(|(_, p)| p)).collect();
        assert_eq!(platforms, ["Linux,", "Mac OS X,", "Linux,", "Windows,"]);
        let body = |l: &str| l.split_once(',').and_then(|(_, b)| b.rsplit_once("platform:").map(|(b, _)| b.to_string()));
        assert!(lines.iter().all(|l| body(l) == body(lines[0])));
        let b = body(lines[0]).unwrap();
        // The wheel, the throttle and the brake full when pressed, the paddles, the PS button.
        for part in
            ["leftx:a0,", "righttrigger:a1~,", "lefttrigger:a2~,", "rightshoulder:b4,", "leftshoulder:b5,", "guide:b20,", "dpup:h0.1,"]
        {
            assert!(b.contains(part), "{part} in {b}");
        }
        // The shifter, the dial's turn and the horn are left out.
        for left_out in [":b12,", ":b13,", ":b16,", ":b17,", ":b19,"] {
            assert!(!b.contains(left_out), "{left_out} in {b}");
        }
    }

    #[test]
    fn the_extreme_3d_is_mapped_alike_on_both_systems() {
        let lines: Vec<&str> = MAPPINGS.lines().filter(|l| EXTREME_3D.iter().any(|g| l.starts_with(g))).collect();
        assert_eq!(lines.len(), 2);
        let body = |l: &str| l.split_once(',').and_then(|(_, b)| b.rsplit_once("platform:").map(|(b, _)| b.to_string()));
        assert_eq!(body(lines[0]), body(lines[1]));
        let b = body(lines[0]).unwrap();
        // The stick and its twist, the throttle full when pushed forward, the hat as the d-pad.
        for part in ["leftx:a0,", "lefty:a1,", "rightx:a2,", "righttrigger:a3~,", "dpup:h0.1,", "misc1:b11,"] {
            assert!(b.contains(part), "{part} in {b}");
        }
    }

    #[test]
    fn mappings_are_windows_only_but_for_known_linux_lines_and_well_formed() {
        let lines: Vec<&str> = MAPPINGS.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        assert!(lines.len() > 500);
        let guid = |l: &str| l.split(',').next().map(|g| g.len() == 32 || g == "xinput").unwrap_or(false);
        assert!(lines.iter().all(|l| guid(l)), "{:?}", lines.iter().find(|l| !guid(l)));
        let linux: Vec<&str> =
            lines.iter().filter(|l| !l.ends_with("platform:Windows,") && !l.starts_with(G29) && !l.starts_with(DFGT[0])).copied().collect();
        assert_eq!(linux.iter().filter(|l| l.starts_with(ULTIMATE_2C_NO_IDS)).count(), 1);
        assert!(linux.iter().all(|l| l.ends_with("platform:Linux,")), "{linux:?}");
        let linux: Vec<&str> = linux
            .into_iter()
            .filter(|l| {
                !EXTREME_3D.iter().any(|g| l.starts_with(g))
                    && !l.starts_with(G29_EVDEV)
                    && !l.starts_with(DFGT[1])
                    && !l.starts_with(ULTIMATE_2C_NO_IDS)
            })
            .collect();
        let ids: Vec<&str> = linux.iter().filter_map(|l| l.split(',').next()).collect();
        assert_eq!(ids, LINUX_LINES);
        // The Xbox layout hid-playstation's buttons and axes come in.
        let layout = "a:b0,b:b1,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b10,leftshoulder:b4,leftstick:b11,\
                      lefttrigger:a2,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b12,righttrigger:a5,rightx:a3,righty:a4,start:b9,x:b3,y:b2,";
        assert!(linux.iter().all(|l| l.contains(layout)), "{linux:?}");
    }

    /// Lines for one firmware, told apart by its name's CRC (the GUID's third and fourth bytes).
    /// They are Windows ones: SDL leaves out the other systems' lines as it reads them. One test,
    /// as SDL's mapping list is not safe to fill from two threads at once.
    #[cfg(windows)]
    #[test]
    fn lines_for_one_firmware_by_its_name() {
        let mapping = |guid: &str| unsafe {
            let io = SDL_IOFromConstMem(MAPPINGS.as_ptr().cast(), MAPPINGS.len());
            SDL_AddGamepadMappingsFromIO(io, true);
            let guid = std::ffi::CString::new(guid).unwrap();
            let m = SDL_GetGamepadMappingForGUID(SDL_StringToGUID(guid.as_ptr()));
            let s = (!m.is_null()).then(|| std::ffi::CStr::from_ptr(m).to_string_lossy().into_owned());
            SDL_free(m.cast());
            s
        };
        // Before an owner's own layout goes in, below.
        let wrong = crate::testbench::reports::wrong_layouts(&crate::testbench::reports::reports(), mapping);
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
        // Only the Microntek firmware of 0079:0006, from a report.
        assert!(mapping("0300be79790000000600000000000000").is_some());
        assert!(mapping("03000000790000000600000000000000").is_none());
        assert!(mapping("03001234790000000600000000000000").is_none());
        // "GreenAsia Inc. USB Joystick", four axes, from a report; other 0e8f:0003 keep SDL's line.
        assert!(mapping("03005f2d8f0e00000300000000000000").is_some_and(|m| m.contains("rightx:a2,righty:a3,")));
        assert!(mapping("030000008f0e00000300000000000000").is_some_and(|m| m.contains("righty:a5,")));
        // The SCUF Valor Pro Wireless over Bluetooth, under both names Windows gave it in a report.
        for guid in ["0300135f1c1b0000173a000000000000", "030012341c1b0000173a000000000000"] {
            assert!(mapping(guid).is_some_and(|m| m.contains("lefttrigger:b8,") && m.contains("rightx:a3,righty:a4,")));
        }
        // An owner's own layout wins over the list's, and only for the name it was made under.
        let own = c"0300135f1c1b0000173a000000000000,Mine,a:b1,b:b0,lefttrigger:a2,platform:Windows,";
        assert!(unsafe { SDL_AddGamepadMapping(own.as_ptr()) } >= 0);
        let scuf = |guid: &str| mapping(guid).unwrap_or_default();
        assert!(scuf("0300135f1c1b0000173a000000000000").contains("a:b1,b:b0,lefttrigger:a2,"));
        assert!(scuf("030012341c1b0000173a000000000000").contains("lefttrigger:b8,"));
        // Its other modes, and the SCUF Omega of the same report (3a28), get nothing from it.
        for guid in ["0300135f1c1b00001b3a000000000000", "0300135f1c1b0000283a000000000000", "0300135f1c1b0000393a000000000000"] {
            assert!(!scuf(guid).contains("SCUF"), "{guid}");
        }
        // The 2563:0555 Twin USB Joystick as a Windows report saw it, its name's crc in the GUID.
        assert!(
            mapping("0300aa28632500005505000000000000").is_some_and(|m| m.contains("a:b2,b:b1,") && m.contains("rightx:a2,righty:a3,"))
        );
        // The G29 under the name Windows reports had it, and under another: its log had it with and
        // without the maker in front. The Driving Force GT under any.
        for guid in ["0300f04c6d0400004fc2000000000000", "030012346d0400004fc2000000000000"] {
            assert!(mapping(guid).is_some_and(|m| m.contains("righttrigger:a1~,lefttrigger:a2~,") && m.contains("guide:b24,")), "{guid}");
        }
        assert!(
            mapping("030012346d0400009ac2000000000000")
                .is_some_and(|m| m.contains("righttrigger:a1~,lefttrigger:a2~,") && m.contains("guide:b20,"))
        );
    }

    /// Wheels read through the kernel's driver, as reports from Linux saw them: the name's CRC and
    /// the firmware in the GUID, which the lines leave as zeros. Also the Ultimate 2C that comes
    /// with no ids. One test, as above.
    #[cfg(target_os = "linux")]
    #[test]
    fn wheels_through_the_kernel_get_their_lines() {
        let mapping = |guid: &str| unsafe {
            let io = SDL_IOFromConstMem(MAPPINGS.as_ptr().cast(), MAPPINGS.len());
            SDL_AddGamepadMappingsFromIO(io, true);
            let guid = std::ffi::CString::new(guid).unwrap();
            let m = SDL_GetGamepadMappingForGUID(SDL_StringToGUID(guid.as_ptr()));
            let s = (!m.is_null()).then(|| std::ffi::CStr::from_ptr(m).to_string_lossy().into_owned());
            SDL_free(m.cast());
            s
        };
        let wrong = crate::testbench::reports::wrong_layouts(&crate::testbench::reports::reports(), mapping);
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
        assert!(mapping("0300f04c6d0400004fc2000011010000").is_some_and(|m| m.contains("Logitech G29,") && m.contains("guide:b24,")));
        assert!(
            mapping("03009b966d0400009ac2000011010000")
                .is_some_and(|m| m.contains("Logitech Driving Force GT,") && m.contains("righttrigger:a1~,"))
        );
        // The Ultimate 2C with no ids gets SDL's own Linux line for 2dc8:301b over Bluetooth: the
        // mapping a report showed it with, and L4 and R4.
        let fields = mapping(ULTIMATE_2C_NO_IDS).unwrap_or_default();
        for part in ["a:b0,", "lefttrigger:a5,", "righttrigger:a4,", "rightx:a2,", "paddle1:b5,", "paddle2:b2,"] {
            assert!(fields.contains(part), "{part} in {fields}");
        }
    }
}
