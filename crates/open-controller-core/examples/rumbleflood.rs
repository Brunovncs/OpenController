//! Changes the first gamepad's rumble the way a game can, every few milliseconds, and measures how
//! long its input goes silent meanwhile: sent straight to SDL as it changes, then paced as
//! OpenController's rumble thread paces it. Leave the controller still on the desk; its gyro
//! readings are what tells whether input keeps coming.
//!
//!     cargo run -p open-controller-core --example rumbleflood -- 10

use sdl3_sys::everything::*;
use std::ffi::CStr;
use std::time::{Duration, Instant};

/// How often the "game" changes rumble.
const GAME_FRAME: Duration = Duration::from_millis(4);
/// OpenController's `RUMBLE_GAP`.
const GAP: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Quiet,
    Flood,
    Paced,
    After,
}

#[derive(Default)]
struct Gaps {
    readings: u32,
    last: Option<Instant>,
    longest: Duration,
    over_100ms: u32,
    sent: u32,
}

impl Gaps {
    fn reading(&mut self, now: Instant) {
        if let Some(l) = self.last {
            let gap = now - l;
            self.longest = self.longest.max(gap);
            if gap > Duration::from_millis(100) {
                self.over_100ms += 1;
            }
        }
        self.last = Some(now);
        self.readings += 1;
    }
}

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let phase_len = Duration::from_secs(secs);
    unsafe {
        if !SDL_Init(SDL_INIT_GAMEPAD | SDL_INIT_SENSOR) {
            println!("init failed: {}", CStr::from_ptr(SDL_GetError()).to_string_lossy());
            return;
        }
    }
    let mut pad: *mut SDL_Gamepad = std::ptr::null_mut();
    let wait = Instant::now();
    while pad.is_null() && wait.elapsed() < Duration::from_secs(5) {
        unsafe {
            let mut e: SDL_Event = std::mem::zeroed();
            while SDL_PollEvent(&mut e) {
                if SDL_EventType(e.r#type) == SDL_EVENT_GAMEPAD_ADDED && pad.is_null() {
                    pad = SDL_OpenGamepad(e.gdevice.which);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if pad.is_null() {
        println!("no gamepad");
        return;
    }
    unsafe {
        let name = CStr::from_ptr(SDL_GetGamepadName(pad)).to_string_lossy();
        let gyro = SDL_SetGamepadSensorEnabled(pad, SDL_SENSOR_GYRO, true);
        println!("{name} {:04x}:{:04x}, gyro {gyro}", SDL_GetGamepadVendor(pad), SDL_GetGamepadProduct(pad));
    }
    let phases = [Phase::Quiet, Phase::Flood, Phase::After, Phase::Paced, Phase::After];
    let labels = ["no rumble", "every change sent", "rumble stopped", "paced to one per 50 ms", "rumble stopped"];
    for (&phase, label) in phases.iter().zip(labels) {
        let mut g = Gaps::default();
        println!("now: {label}");
        let start = Instant::now();
        let mut frame = start;
        let mut n: u32 = 0;
        let mut want: Option<(u16, u16)> = None;
        let mut sent_at = start - GAP;
        if phase == Phase::After {
            unsafe { SDL_RumbleGamepad(pad, 0, 0, 0) };
        }
        while start.elapsed() < phase_len {
            let now = Instant::now();
            if matches!(phase, Phase::Flood | Phase::Paced) && now >= frame {
                frame += GAME_FRAME;
                n += 1;
                // A rumble that changes every frame, as an engine's or a car's does.
                let low = 0x4000 + ((n * 997) % 0x8000) as u16;
                let high = 0x2000 + ((n * 541) % 0x6000) as u16;
                want = Some((low, high));
            }
            let due = match phase {
                Phase::Flood => true,
                Phase::Paced => now.duration_since(sent_at) >= GAP,
                _ => false,
            };
            if due && let Some((low, high)) = want.take() {
                unsafe { SDL_RumbleGamepad(pad, low, high, 1000) };
                sent_at = now;
                g.sent += 1;
            }
            unsafe {
                let mut e: SDL_Event = std::mem::zeroed();
                while SDL_PollEvent(&mut e) {
                    if SDL_EventType(e.r#type) == SDL_EVENT_GAMEPAD_SENSOR_UPDATE {
                        g.reading(Instant::now());
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        println!(
            "{label:>24}: {:5} rumble changes sent, {:6.1} readings/s, longest silence {:5} ms, silences over 100 ms {}",
            g.sent,
            f64::from(g.readings) / phase_len.as_secs_f64(),
            g.longest.as_millis(),
            g.over_100ms
        );
    }
    unsafe {
        SDL_RumbleGamepad(pad, 0, 0, 0);
        std::thread::sleep(Duration::from_millis(200));
        SDL_CloseGamepad(pad);
        SDL_Quit();
    }
}
