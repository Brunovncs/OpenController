//! Stands in for a game, to check a profile with native mode: a window of its own, so it is the
//! program in front as `nativegame.exe`, that shows which controllers it sees, through SDL as a
//! game that knows a DualSense or a Switch Pro would and through XInput as an Xbox-only game
//! would, and the last button pressed. Each change is also printed with the time.
//!
//!     cargo run -p open-controller-core --example nativegame
//!     cargo run -p open-controller-core --example nativegame -- --once
//!
//! With `--once` it only takes the controllers there in its first seconds, as games that look
//! for controllers only when they start.

#[cfg(windows)]
fn main() {
    use sdl3_sys::everything::*;
    use std::ffi::CStr;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DispatchMessageW, GetMessageW, IsWindow, MSG, SetForegroundWindow, SetWindowTextW,
        TranslateMessage, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    let once = std::env::args().any(|a| a == "--once");
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let title = wide("nativegame");
    // A static control as a top-level window: no class to register, and it draws its text.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            560,
            320,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!hwnd.is_null(), "no window");
    unsafe { SetForegroundWindow(hwnd) };
    let window = hwnd as isize;

    std::thread::spawn(move || {
        let start = Instant::now();
        let t = || format!("{:8.3}", start.elapsed().as_secs_f32());
        unsafe {
            SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
            if !SDL_Init(SDL_INIT_GAMEPAD) {
                println!("SDL did not start: {}", CStr::from_ptr(SDL_GetError()).to_string_lossy());
                return;
            }
        }
        let mut open: Vec<(SDL_JoystickID, *mut SDL_Gamepad, String)> = Vec::new();
        let mut xinput = [false; 4];
        let mut last = String::from("none yet");
        let mut shown = String::new();
        loop {
            unsafe {
                let mut e: SDL_Event = std::mem::zeroed();
                while SDL_PollEvent(&mut e) {
                    let ty = SDL_EventType(e.r#type);
                    if ty == SDL_EVENT_GAMEPAD_ADDED {
                        let id = e.gdevice.which;
                        if once && start.elapsed() > Duration::from_secs(3) {
                            println!("{} ignored, as a game that only looks when it starts: controller {}", t(), id.0);
                            continue;
                        }
                        let pad = SDL_OpenGamepad(id);
                        if pad.is_null() {
                            continue;
                        }
                        let name = format!(
                            "{} ({:04x}:{:04x})",
                            CStr::from_ptr(SDL_GetGamepadName(pad)).to_string_lossy(),
                            SDL_GetGamepadVendor(pad),
                            SDL_GetGamepadProduct(pad)
                        );
                        println!("{} SDL added {name}", t());
                        open.push((id, pad, name));
                    } else if ty == SDL_EVENT_GAMEPAD_REMOVED {
                        let id = e.gdevice.which;
                        if let Some(i) = open.iter().position(|(x, ..)| *x == id) {
                            let (_, pad, name) = open.remove(i);
                            println!("{} SDL removed {name}", t());
                            SDL_CloseGamepad(pad);
                        }
                    } else if ty == SDL_EVENT_GAMEPAD_BUTTON_DOWN {
                        let id = e.gbutton.which;
                        let button = SDL_GetGamepadStringForButton(SDL_GamepadButton(e.gbutton.button as i32));
                        let button = if button.is_null() { "?".into() } else { CStr::from_ptr(button).to_string_lossy() };
                        let name = open.iter().find(|(x, ..)| *x == id).map_or("?", |(_, _, n)| n.as_str());
                        last = format!("{button} on {name}");
                        println!("{} pressed {last}", t());
                    }
                }
            }
            for (i, seen) in xinput.iter_mut().enumerate() {
                let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
                let now = unsafe { XInputGetState(i as u32, &mut s) } == 0;
                if now != *seen {
                    println!("{} XInput slot {} {}", t(), i + 1, if now { "connected" } else { "gone" });
                    *seen = now;
                }
            }
            let sdl = if open.is_empty() {
                "  nothing".to_string()
            } else {
                open.iter().map(|(.., n)| format!("  {n}")).collect::<Vec<_>>().join("\n")
            };
            let slots: Vec<String> = (0..4).filter(|&i| xinput[i]).map(|i| (i + 1).to_string()).collect();
            let slots = if slots.is_empty() { "nothing".into() } else { format!("slot {}", slots.join(", ")) };
            let text = format!(
                "nativegame.exe: a stand-in for a game{}\n\nSDL sees (games that know the controller):\n{sdl}\n\nXInput sees (Xbox-only games): {slots}\n\nLast button: {last}",
                if once { ", looking for controllers only when it starts" } else { "" }
            );
            if text != shown {
                unsafe { SetWindowTextW(window as _, wide(&text).as_ptr()) };
                shown = text;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    });

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { IsWindow(hwnd) } != 0 && unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("Windows only.");
}
