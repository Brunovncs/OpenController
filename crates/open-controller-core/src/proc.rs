//! Starting other programs. Release builds on Windows have no console, and a console program
//! started from one (curl, tar, cmd) would flash a window of its own, so every program is started
//! through [`hidden`]. `clippy.toml` turns a plain `Command::new` into an error.

use std::ffi::OsStr;
use std::process::Command;

/// `program`, set to start without a console window on Windows. Elsewhere a plain command.
#[allow(clippy::disallowed_methods)]
pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// A program that ships with Windows, from `System32`, rather than whatever the search path finds
/// first under that name.
#[cfg(windows)]
pub fn system32(program: &str) -> std::path::PathBuf {
    std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("System32").join(program)
}
