//! Windows: a hidden window that receives the session-end broadcast and the other threads'
//! messages, the notification-area icon, and the message loop that drives both.

use crate::tray::Tray;
use crate::{Args, CONTROL, Control, Msg, foreground, open_window};
use open_controller_core::{hidhide, i18n};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSActive, WTSConnectState, WTSDisconnected, WTSFreeMemory,
    WTSQuerySessionInformationW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    WM_APP, WM_ENDSESSION, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};

/// Posts to the main thread's hidden window. Window messages, unlike thread messages, are not
/// lost while the tray menu runs its modal loop.
#[derive(Clone)]
pub struct Waker(usize);

impl Waker {
    pub fn post(&self, m: Msg) {
        unsafe { PostMessageW(self.0 as HWND, WM_APP + m as u32, 0, 0) };
    }
}

pub struct MainLoop;

/// `--restore`, for the uninstaller: shows again anything a killed run left hidden.
pub fn restore(data_dir: &std::path::Path) -> i32 {
    match hidhide::restore(&data_dir.join(hidhide::JOURNAL_FILE)) {
        Ok(()) => 0,
        Err(e) => {
            open_controller_core::oc_log!("{e}");
            1
        }
    }
}

/// A window that fails to start is only written to the log here.
pub fn window_failed(_: i18n::Lang) {}

/// Whether this session is in use: at the console or a remote desktop someone is connected to.
/// False once another user has switched in and left this one disconnected; `None` in between.
fn in_use() -> Option<bool> {
    let mut state: *mut u16 = std::ptr::null_mut();
    let mut size = 0u32;
    let ok = unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSConnectState, &mut state, &mut size) };
    if ok == 0 || state.is_null() {
        return None;
    }
    let s =
        if size as usize >= size_of::<WTS_CONNECTSTATE_CLASS>() { Some(unsafe { *state.cast::<WTS_CONNECTSTATE_CLASS>() }) } else { None };
    unsafe { WTSFreeMemory(state.cast()) };
    let s = s?;
    if s == WTSActive {
        Some(true)
    } else if s == WTSDisconnected {
        Some(false)
    } else {
        None
    }
}

/// Runs the engine while this session is in use and stops it, which unplugs its controllers and
/// shows its hidden ones, while another user's session has the console (fast user switching):
/// the drivers are the machine's, and two engines would both take the same controllers. Asked
/// every two seconds, on a thread of its own so stopping never holds up the tray; unlike session
/// notifications it needs no service to be running.
pub fn follow_console(control: Arc<Control>) {
    if in_use() != Some(false) {
        control.resume();
    }
    let _ = std::thread::Builder::new().name("console".into()).spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            match in_use() {
                Some(true) => control.resume(),
                Some(false) => {
                    control.flush();
                    control.engine.pause();
                }
                None => {}
            }
        }
    });
}

struct MainState {
    control: Arc<Control>,
    tray: Option<Tray>,
}

thread_local! {
    static STATE: RefCell<Option<MainState>> = const { RefCell::new(None) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_ENDSESSION && wparam != 0 {
        // Signing out or shutting down: the process may be ended as soon as this returns.
        if let Some(c) = CONTROL.get() {
            c.flush();
            c.engine.stop();
        }
        return 0;
    }
    if msg == WM_SETTINGCHANGE {
        // The taskbar may have switched between light and dark.
        STATE.with(|cell| {
            if let Ok(mut s) = cell.try_borrow_mut()
                && let Some(t) = s.as_mut().and_then(|s| s.tray.as_mut())
            {
                t.follow_theme();
            }
        });
    }
    if let Some(m) = msg.checked_sub(WM_APP).and_then(|n| Msg::try_from(n).ok()) {
        let handled = STATE.with(|cell| {
            let Ok(mut s) = cell.try_borrow_mut() else { return false };
            let Some(s) = s.as_mut() else { return true };
            match m {
                // A snapshot changes only the controllers and their profiles; the preferences (a
                // registry read and the whole menu) only when they change.
                Msg::Snapshot => {
                    let (snapshot, _) = s.control.engine.published();
                    if let Some(t) = s.tray.as_mut() {
                        t.set_pads(&snapshot);
                    }
                }
                Msg::Prefs => {
                    let ((snapshot, _), prefs) = (s.control.engine.published(), s.control.prefs());
                    if let Some(t) = s.tray.as_mut() {
                        t.sync(prefs);
                        t.set_pads(&snapshot);
                    }
                }
                Msg::Open => open_window(),
                Msg::Quit => unsafe { PostQuitMessage(0) },
            }
            true
        });
        if !handled {
            // Arrived inside another handler (a nested message loop): handle it afterwards.
            unsafe { PostMessageW(hwnd, msg, wparam, lparam) };
        }
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A hidden top-level window: it receives the session-end broadcast, which a message-only
/// window would not.
pub fn prepare() -> (Waker, MainLoop) {
    let hwnd = unsafe {
        let class = crate::win::wide("OpenControllerTray");
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let null = std::ptr::null_mut();
        CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null, null, instance, std::ptr::null())
    };
    (Waker(hwnd as usize), MainLoop)
}

pub fn run(control: &Arc<Control>, _: MainLoop, args: &Args) {
    let tray = Tray::install(control.prefs(), control.clone());
    foreground::watch();
    STATE.with_borrow_mut(|s| *s = Some(MainState { control: control.clone(), tray }));
    // The controllers the engine found before the icon was there.
    control.post(Msg::Snapshot);
    if !args.minimized {
        open_window();
    }
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    STATE.with_borrow_mut(|s| *s = None);
}
