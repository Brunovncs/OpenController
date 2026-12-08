//! Where OpenController keeps its files. The folder is the one the `dirs` crate gives as the
//! user's data folder, which is where the settings have always been kept: Roaming AppData on
//! Windows, `~/Library/Application Support` on macOS and `$XDG_DATA_HOME` or
//! `~/.local/share` elsewhere.

use crate::APP_ID;
use std::path::PathBuf;

/// The app's data folder: the settings, the crash log and what the resident leaves for the next
/// run.
pub fn data_dir() -> PathBuf {
    user_data().unwrap_or_else(|| PathBuf::from(".")).join(APP_ID)
}

#[cfg(windows)]
fn user_data() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath};
    unsafe {
        let mut path = std::ptr::null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, 0, std::ptr::null_mut(), &mut path) == 0;
        let out = (ok && !path.is_null()).then(|| {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, len)))
        });
        windows::Win32::System::Com::CoTaskMemFree(Some(path.cast_const().cast()));
        out
    }
}

#[cfg(target_os = "macos")]
fn user_data() -> Option<PathBuf> {
    home().map(|h| h.join("Library/Application Support"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn user_data() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| home().map(|h| h.join(".local/share")))
}

/// `$HOME`, or the home the user database gives when it is unset or empty.
#[cfg(unix)]
fn home() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    if let Some(h) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h));
    }
    unsafe {
        let size = match libc::sysconf(libc::_SC_GETPW_R_SIZE_MAX) {
            n if n < 0 => 512,
            n => n as usize,
        };
        let mut buf = vec![0 as libc::c_char; size];
        let mut passwd: libc::passwd = std::mem::zeroed();
        let mut found = std::ptr::null_mut();
        if libc::getpwuid_r(libc::getuid(), &mut passwd, buf.as_mut_ptr(), buf.len(), &mut found) != 0 || found.is_null() {
            return None;
        }
        let dir = std::ffi::CStr::from_ptr(passwd.pw_dir).to_bytes();
        (!dir.is_empty()).then(|| PathBuf::from(std::ffi::OsString::from_vec(dir.to_vec())))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_data_folder_is_the_apps_own() {
        let dir = super::data_dir();
        assert!(dir.ends_with(crate::APP_ID));
        assert!(dir.is_absolute(), "{dir:?}");
        #[cfg(windows)]
        if let Some(appdata) = std::env::var_os("APPDATA") {
            assert_eq!(dir, std::path::PathBuf::from(appdata).join(crate::APP_ID));
        }
    }
}
