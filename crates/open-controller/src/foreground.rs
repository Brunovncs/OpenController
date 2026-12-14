//! Which program is in front, for profiles that switch with it.

use crate::CONTROL;

#[cfg_attr(windows, path = "foreground/windows.rs")]
#[cfg_attr(target_os = "linux", path = "foreground/linux.rs")]
#[cfg_attr(target_os = "macos", path = "foreground/macos.rs")]
mod sys;

pub use sys::watch;

use open_controller_core::Command;
use std::time::Duration;

/// How often the programs open are looked at, while a profile with native mode names some. A game
/// takes longer than this to start looking for controllers.
const OPEN_EVERY: Duration = Duration::from_millis(250);

/// Programs that come to the front without being what the user is playing: OpenController's own
/// window, and the Start menu, search and the like. Switching profiles for them would only flicker.
const PASSING: [&str; 7] = [
    "open-controller-ui.exe",
    "open-controller-ui",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
];

fn report(program: String) {
    if PASSING.contains(&program.as_str()) {
        return;
    }
    if let Some(c) = CONTROL.get() {
        c.foreground(program);
    }
}

/// Watches which programs of profiles with native mode are open, so their controllers are left as
/// they are from the moment such a program starts: some games look for controllers only then,
/// before they come to the front. Nothing is looked at while no profile has native mode.
pub fn watch_open() {
    let _ = std::thread::Builder::new().name("open programs".into()).spawn(|| {
        let mut last: Vec<String> = Vec::new();
        loop {
            std::thread::sleep(OPEN_EVERY);
            let Some(c) = CONTROL.get() else { continue };
            let open = open_controller_core::proc::running(&c.native_programs());
            if open != last {
                c.engine.send(Command::Running(open.clone()));
                last = open;
            }
        }
    });
}
