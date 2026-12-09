use open_controller_core::linux::devnode::{event_nodes, hidraw_nodes, instance_id, js_nodes};
use open_controller_core::linux::grab::{Cloak, own_open};
use open_controller_core::linux::setup::rule;
use sdl3_sys::everything::*;
use std::ffi::{CStr, CString};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// The gamepads SDL finds, by name and device path.
fn gamepads() -> Vec<(SDL_JoystickID, String, String)> {
    let mut out = Vec::new();
    unsafe {
        let mut n = 0;
        let ids = SDL_GetGamepads(&mut n);
        if ids.is_null() {
            return out;
        }
        for i in 0..n as usize {
            let id = *ids.add(i);
            let s = |p: *const std::ffi::c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
            out.push((id, s(SDL_GetGamepadNameForID(id)), s(SDL_GetGamepadPathForID(id))));
        }
        SDL_free(ids.cast());
    }
    out
}

/// Starts SDL as OpenController does and lets it find the controllers.
fn start_sdl() {
    unsafe {
        assert!(SDL_Init(SDL_INIT_GAMEPAD), "SDL_Init failed");
    }
    let until = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < until {
        unsafe { SDL_PumpEvents() };
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What a game sees: a fresh process with its own SDL.
#[allow(clippy::disallowed_methods)]
fn game_sees() -> Vec<String> {
    let out = Command::new(std::env::current_exe().unwrap()).arg("game").output().expect("could not start the game");
    String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect()
}

fn is_closed(node: &Path) -> bool {
    std::fs::metadata(node).is_ok_and(|m| m.mode() & 0o777 == 0)
}

/// An event node udev tags as a joystick, as opposed to motion sensors or a touchpad.
#[allow(clippy::disallowed_methods)]
fn is_joystick(node: &Path) -> bool {
    let out = Command::new("udevadm").args(["info", "--query=property"]).arg(node).output();
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l == "ID_INPUT_JOYSTICK=1"))
}

fn mode_of(node: &Path) -> String {
    match std::fs::metadata(node) {
        Ok(m) => format!("{:o} uid {}", m.mode() & 0o7777, m.uid()),
        Err(e) => e.to_string(),
    }
}

fn hid_opens(path: &str) -> bool {
    let c = CString::new(path).unwrap();
    let dev = unsafe { SDL_hid_open_path(c.as_ptr()) };
    if dev.is_null() {
        return false;
    }
    unsafe { SDL_hid_close(dev) };
    true
}

/// The first gamepad SDL reads through `hidraw`, opened, with its HID device.
fn open_controller() -> (String, String) {
    start_sdl();
    let Some((id, name, path)) = gamepads().into_iter().find(|(_, _, p)| p.starts_with("/dev/hidraw")) else {
        let found: Vec<_> = gamepads().into_iter().map(|(_, n, p)| format!("{n} at {p}")).collect();
        eprintln!("no controller read through hidraw; SDL found {found:?}");
        std::process::exit(2);
    };
    let pad = unsafe { SDL_OpenGamepad(id) };
    assert!(!pad.is_null(), "could not open {name}");
    println!("OpenController's SDL reads {name} at {path}");
    (path.clone(), instance_id(&path).expect("no HID device behind the node"))
}

fn check(what: &str, ok: bool, failures: &mut u32) {
    println!("  [{}] {what}", if ok { "ok" } else { "FAIL" });
    if !ok {
        *failures += 1;
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("game") => {
            start_sdl();
            for (_, name, path) in gamepads() {
                println!("{name} at {path}");
            }
        }
        Some("rule") => print!("{}", rule()),
        Some("hold") => {
            let (path, id) = open_controller();
            let mut cloak = Cloak::start(Path::new("")).unwrap();
            cloak.hide(std::slice::from_ref(&id)).unwrap();
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
                cloak.follow_up();
            }
            println!("hidden, node {}; press Enter to show it again", mode_of(Path::new(&path)));
            let _ = std::io::stdin().read_line(&mut String::new());
            cloak.reveal(std::slice::from_ref(&id)).unwrap();
        }
        Some("crash") => {
            let (path, id) = open_controller();
            let mut cloak = Cloak::start(Path::new("")).unwrap();
            cloak.hide(std::slice::from_ref(&id)).unwrap();
            println!("hidden, node {}; dying without showing it again", mode_of(Path::new(&path)));
            std::process::abort();
        }
        Some("recover") => {
            let nodes: Vec<_> = std::fs::read_dir("/dev").unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("hidraw")).map(|e| e.path()).collect();
            for n in &nodes {
                println!("before: {} {}", n.display(), mode_of(n));
            }
            let _cloak = Cloak::start(Path::new("")).unwrap();
            for n in &nodes {
                println!("after:  {} {}", n.display(), mode_of(n));
            }
        }
        _ => whole_check(),
    }
}

fn whole_check() {
    let mut failures = 0;
    let (path, id) = open_controller();
    let node = Path::new(&path);
    println!("HID device {id}, nodes {:?}", hidraw_nodes(&id));
    println!("node before hiding: {}", mode_of(node));
    let before = game_sees();
    println!("the game sees, before hiding: {before:?}");
    check("the game finds the controller before hiding", before.iter().any(|l| l.ends_with(&path)), &mut failures);

    let mut cloak = Cloak::start(Path::new("")).unwrap();
    cloak.hide(std::slice::from_ref(&id)).unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    while !cloak.is_hidden(&id) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        cloak.follow_up();
    }
    println!("node while hidden: {}", mode_of(node));
    check("the event nodes are grabbed", cloak.is_hidden(&id), &mut failures);
    check("the node is closed", is_closed(node), &mut failures);
    let gamepad_nodes: Vec<_> = event_nodes(&id).into_iter().filter(|n| is_joystick(n)).chain(js_nodes(&id)).collect();
    for n in &gamepad_nodes {
        println!("  {} while hidden: {}", n.display(), mode_of(n));
    }
    check("its gamepad nodes are closed", !gamepad_nodes.is_empty() && gamepad_nodes.iter().all(|n| is_closed(n)), &mut failures);
    let hidden = game_sees();
    println!("the game sees, while hidden: {hidden:?}");
    check("the game no longer finds the controller", !hidden.iter().any(|l| l.ends_with(&path)), &mut failures);
    // A grabbed event node sends a game nothing, but listed it still takes a player's place.
    let listed: Vec<_> = event_nodes(&id).into_iter().filter(|n| hidden.iter().any(|l| l.ends_with(&*n.to_string_lossy()))).collect();
    check("nor lists its event node", listed.is_empty(), &mut failures);
    check("a plain open is refused", !hid_opens(&path), &mut failures);
    check("OpenController's own open works", own_open(&path, || hid_opens(&path)), &mut failures);
    check("and the node is closed again after it", is_closed(node), &mut failures);
    unsafe { SDL_PumpEvents() };
    check("OpenController's SDL still has it", gamepads().iter().any(|(_, _, p)| *p == path), &mut failures);

    cloak.reveal(std::slice::from_ref(&id)).unwrap();
    println!("node after showing it: {}", mode_of(node));
    check("its gamepad nodes are open again", gamepad_nodes.iter().all(|n| !is_closed(n)), &mut failures);
    let after = game_sees();
    println!("the game sees, after showing it: {after:?}");
    check("the game finds it again", after.iter().any(|l| l.ends_with(&path)), &mut failures);

    println!("{}", if failures == 0 { "all good".to_string() } else { format!("{failures} failed") });
    std::process::exit(failures.min(1) as i32);
}
