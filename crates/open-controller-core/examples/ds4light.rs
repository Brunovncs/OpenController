//! What a DualShock 4's input does while OpenController writes a rainbow light to it and a game
//! changes rumble all the time, for each way of writing the light: the light alone (0.9.13), the
//! light and a report of light and rumble together at every change, and that report at most every
//! 100 ms (`DS4_LIGHT_GAP`). Measures how long input goes silent in each. Leave the controller
//! still on the desk; its gyro readings are what tells whether input keeps coming. Quit
//! OpenController first.
//!
//!     cargo run -p open-controller-core --example ds4light -- 8

use sdl3_sys::everything::*;
use std::ffi::CStr;
use std::time::{Duration, Instant};

/// How often the "game" changes rumble, how often OpenController sends it, how often its lights
/// pass runs, and the shortest time between two reports of light and rumble.
const GAME_FRAME: Duration = Duration::from_millis(4);
const RUMBLE_GAP: Duration = Duration::from_millis(50);
const LIGHT_PASS: Duration = Duration::from_millis(25);
const DS4_LIGHT_GAP: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Gaps {
    readings: u32,
    last: Option<Instant>,
    longest: Duration,
    over_100ms: u32,
    writes: u32,
}

impl Gaps {
    fn reading(&mut self, now: Instant) {
        if let Some(l) = self.last {
            let gap = now - l;
            self.longest = self.longest.max(gap);
            self.over_100ms += u32::from(gap > Duration::from_millis(100));
        }
        self.last = Some(now);
        self.readings += 1;
    }
}

fn rainbow(t: Duration) -> [u8; 3] {
    let h = t.as_secs_f32().fract() * 6.;
    let x = ((1. - (h % 2. - 1.).abs()) * 255.) as u8;
    match h as u8 {
        0 => [255, x, 0],
        1 => [x, 255, 0],
        2 => [0, 255, x],
        3 => [0, x, 255],
        4 => [x, 0, 255],
        _ => [255, 0, x],
    }
}

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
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
                if SDL_EventType(e.r#type) == SDL_EVENT_GAMEPAD_ADDED
                    && pad.is_null()
                    && SDL_GetGamepadTypeForID(e.gdevice.which) == SDL_GAMEPAD_TYPE_PS4
                {
                    pad = SDL_OpenGamepad(e.gdevice.which);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if pad.is_null() {
        println!("no DualShock 4");
        return;
    }
    unsafe {
        let name = CStr::from_ptr(SDL_GetGamepadName(pad)).to_string_lossy();
        let gyro = SDL_SetGamepadSensorEnabled(pad, SDL_SENSOR_GYRO, true);
        println!("{name} {:04x}:{:04x}, gyro {gyro}", SDL_GetGamepadVendor(pad), SDL_GetGamepadProduct(pad));
    }
    // (label, rumble from a game, report of light and rumble: none, at every light change, paced)
    let phases: [(&str, bool, Option<Duration>); 5] = [
        ("still, nothing sent", false, None),
        ("0.9.13: light alone", true, None),
        ("d7d32c4: light + report at each", true, Some(Duration::ZERO)),
        ("now: light + report every 100 ms", true, Some(DS4_LIGHT_GAP)),
        ("rumble stopped, light alone", false, None),
    ];
    let start_all = Instant::now();
    let mut rumble = (0u16, 0u16);
    for (label, game, report) in phases {
        let mut g = Gaps::default();
        let start = Instant::now();
        let (mut frame, mut light_at, mut rumble_at, mut report_at) = (start, start, start - RUMBLE_GAP, start - DS4_LIGHT_GAP);
        let (mut n, mut want, mut reported) = (0u32, None::<(u16, u16)>, None::<[u8; 3]>);
        if !game {
            rumble = (0, 0);
            unsafe { SDL_RumbleGamepad(pad, 0, 0, 0) };
        }
        while start.elapsed() < phase_len {
            let now = Instant::now();
            if game && now >= frame {
                frame += GAME_FRAME;
                n += 1;
                want = Some((0x4000 + ((n * 997) % 0x8000) as u16, 0x2000 + ((n * 541) % 0x6000) as u16));
            }
            if now.duration_since(rumble_at) >= RUMBLE_GAP
                && let Some(w) = want.take()
            {
                unsafe { SDL_RumbleGamepad(pad, w.0, w.1, 1000) };
                rumble = w;
                rumble_at = now;
                g.writes += 1;
            }
            if now >= light_at {
                light_at += LIGHT_PASS;
                let [r, gr, b] = rainbow(now - start_all);
                unsafe { SDL_SetGamepadLED(pad, r, gr, b) };
                g.writes += 1;
                if let Some(gap) = report
                    && reported != Some([r, gr, b])
                    && now.duration_since(report_at) >= gap
                {
                    let effect = [(rumble.1 >> 8) as u8, (rumble.0 >> 8) as u8, r, gr, b, 0, 0];
                    unsafe { SDL_SendGamepadEffect(pad, effect.as_ptr().cast(), effect.len() as i32) };
                    reported = Some([r, gr, b]);
                    report_at = now;
                    g.writes += 1;
                }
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
            "{label:>33}: {:5} writes, {:6.1} readings/s, longest silence {:4} ms, silences over 100 ms {}",
            g.writes,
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
