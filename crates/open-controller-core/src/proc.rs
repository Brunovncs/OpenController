//! Other programs: which are running, and starting them. Release builds on Windows have no console, and a console program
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

/// Goes through the file name of every process running, for as long as `more` asks.
#[cfg(windows)]
pub fn each_process(mut more: impl FnMut(&[u16]) -> bool) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut next = Process32FirstW(snap, &mut e) != 0;
        while next {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            next = more(&e.szExeFile[..len]) && Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
}

/// Which of `wanted` (programs as profiles name them) are running now.
pub fn running(wanted: &[String]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if wanted.is_empty() {
        return found;
    }
    let mut note = |name: String| {
        if wanted.contains(&name) && !found.contains(&name) {
            found.push(name);
        }
    };
    #[cfg(windows)]
    each_process(|exe| {
        note(crate::profile::program_name(&String::from_utf16_lossy(exe)));
        true
    });
    #[cfg(target_os = "linux")]
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if let Some(name) = e.file_name().to_str().and_then(|n| n.parse().ok()).and_then(crate::linux::x11::program_of_pid) {
            note(name);
        }
    }
    #[cfg(target_os = "macos")]
    let _ = &mut note;
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn this_program_is_found_running() {
        let me = crate::profile::program_name(&std::env::current_exe().unwrap().to_string_lossy());
        let wanted = [me.clone(), "no-such-program-here.exe".to_string()];
        assert_eq!(super::running(&wanted), [me]);
        assert!(super::running(&[]).is_empty());
    }
}
