//! The tray in the notification area: an icon drawn for the taskbar's light or dark, and a
//! Win32 menu changed in place, so a submenu open while a controller changes stays open.

use super::{Action, Pad, autostart_label, status_lines};
use crate::{Control, autostart};
use open_controller_core::i18n::{self, Lang, Text};
use open_controller_core::ipc::Prefs;
use open_controller_core::{PadKey, Snapshot};
use std::sync::Arc;
use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// How a profile's item is told apart in the menu: this, its number, a colon and where its
/// controller's settings are kept.
const PROFILE_ID: &str = "profile:";
/// How the item that turns a controller off is told apart: this and the controller's key.
const OFF_ID: &str = "off:";

/// What a controller's submenu holds: its profiles, and Turn off under a line where it can be.
struct PadItems {
    profiles: Vec<CheckMenuItem>,
    off: Option<(PredefinedMenuItem, MenuItem)>,
}

impl PadItems {
    fn of(pad: &Pad, text: &Text) -> PadItems {
        let off =
            pad.off.map(|key| (PredefinedMenuItem::separator(), MenuItem::with_id(off_id(key), menu_text(text.turn_off), true, None)));
        PadItems { profiles: profile_items(pad), off }
    }

    fn all(&self) -> impl Iterator<Item = &dyn IsMenuItem> {
        let profiles = self.profiles.iter().map(|i| i as &dyn IsMenuItem);
        profiles.chain(self.off.iter().flat_map(|(line, off)| [line as &dyn IsMenuItem, off]))
    }
}

fn off_id(key: PadKey) -> String {
    match key {
        PadKey::Slot(n) => format!("{OFF_ID}slot:{n}"),
        PadKey::Device(n) => format!("{OFF_ID}device:{n}"),
    }
}

fn off_key(id: &str) -> Option<PadKey> {
    let (kind, n) = id.strip_prefix(OFF_ID)?.split_once(':')?;
    let n = n.parse().ok()?;
    match kind {
        "slot" => Some(PadKey::Slot(n)),
        "device" => Some(PadKey::Device(n)),
        _ => None,
    }
}

pub struct Tray {
    icon: TrayIcon,
    /// Whether the icon drawn is the one for a light taskbar.
    light: bool,
    menu: Menu,
    open: MenuItem,
    hide: CheckMenuItem,
    autostart: CheckMenuItem,
    quit: MenuItem,
    /// The language the menu is in, as the preferences last had it.
    lang: Lang,
    /// A submenu for each controller, after Open, and the line under them.
    pad_menus: Vec<(Submenu, PadItems)>,
    pad_line: Option<PredefinedMenuItem>,
    /// What the menu and the tooltip show of the controllers, and the language it is written in.
    shown: Option<(usize, Vec<Pad>, Lang)>,
}

/// Menu text shows `&` as itself rather than as the mark of a shortcut key.
fn menu_text(s: &str) -> String {
    s.replace('&', "&&")
}

impl Tray {
    pub fn install(prefs: Prefs, control: Arc<Control>) -> Option<Tray> {
        let text = i18n::text(prefs.language);
        let open = MenuItem::new(text.open, true, None);
        let hide = CheckMenuItem::new(text.hide_originals, true, prefs.hide_originals, None);
        let autostart = CheckMenuItem::new(autostart_label(text), true, autostart::enabled(), None);
        let quit = MenuItem::new(text.quit, true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &hide, &autostart, &PredefinedMenuItem::separator(), &quit]).ok()?;

        let ids = (open.id().clone(), hide.id().clone(), autostart.id().clone(), quit.id().clone());
        let c = control.clone();
        // Both handlers run on the main thread, inside the icon's window procedure.
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let action = if e.id == ids.0 {
                Action::Open
            } else if e.id == ids.1 {
                Action::ToggleHideOriginals
            } else if e.id == ids.2 {
                Action::ToggleAutostart
            } else if e.id == ids.3 {
                Action::Quit
            } else if let Some((i, store)) = e.id.0.strip_prefix(PROFILE_ID).and_then(|r| r.split_once(':'))
                && let Ok(index) = i.parse()
            {
                Action::SelectProfile { store: store.to_string(), index }
            } else if let Some(key) = off_key(&e.id.0) {
                Action::PowerOff(key)
            } else {
                return;
            };
            action.perform(&c);
        }));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                Action::Open.perform(&control);
            }
        }));

        let light = light_taskbar();
        let icon = TrayIconBuilder::new()
            .with_icon(tray_icon(light)?)
            .with_tooltip("OpenController")
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        Some(Tray {
            icon,
            light,
            menu,
            open,
            hide,
            autostart,
            quit,
            lang: prefs.language,
            pad_menus: Vec::new(),
            pad_line: None,
            shown: None,
        })
    }

    /// Follows the taskbar between light and dark: a white icon disappears on a light one.
    pub fn follow_theme(&mut self) {
        let light = light_taskbar();
        if light != self.light
            && let Some(icon) = tray_icon(light)
        {
            let _ = self.icon.set_icon(Some(icon));
            self.light = light;
        }
    }

    /// The menu as the preferences have it, in their language.
    pub fn sync(&mut self, prefs: Prefs) {
        self.lang = prefs.language;
        let text = i18n::text(prefs.language);
        self.open.set_text(text.open);
        self.hide.set_text(text.hide_originals);
        self.autostart.set_text(autostart_label(text));
        self.quit.set_text(text.quit);
        self.hide.set_checked(prefs.hide_originals);
        self.autostart.set_checked(autostart::enabled());
        // Made again in the language, and with the checks as they are.
        self.shown = None;
    }

    /// The controllers in the menu, each with its profiles and the one in use checked, and in
    /// the tooltip. Made again only when what they show changes.
    pub fn set_pads(&mut self, s: &Snapshot) {
        let lang = self.lang;
        let text = i18n::text(lang);
        let pads = Pad::of(s, text);
        let n = s.pads.len();
        if self.shown.as_ref().is_some_and(|(c, p, l)| *c == n && *p == pads && *l == lang) {
            return;
        }
        let _ = self.icon.set_tooltip(Some(tooltip(n, &pads, text)));
        let same_menus = self.shown.as_ref().is_some_and(|(_, p, l)| *l == lang && p.len() == pads.len());
        self.shown = Some((n, pads.clone(), lang));
        if same_menus {
            // Only checks and names changed: the submenus stay, so one open is not closed.
            for ((menu, items), pad) in self.pad_menus.iter_mut().zip(&pads) {
                menu.set_text(menu_text(&pad.label));
                for item in items.all() {
                    let _ = menu.remove(item);
                }
                *items = PadItems::of(pad, text);
                for item in items.all() {
                    let _ = menu.append(item);
                }
            }
            return;
        }
        for (m, _) in self.pad_menus.drain(..) {
            let _ = self.menu.remove(&m);
        }
        if let Some(line) = self.pad_line.take() {
            let _ = self.menu.remove(&line);
        }
        if pads.is_empty() {
            return;
        }
        // After Open and the line under it.
        let mut at = 2;
        for pad in &pads {
            let menu = Submenu::new(menu_text(&pad.label), true);
            let items = PadItems::of(pad, text);
            for item in items.all() {
                let _ = menu.append(item);
            }
            if self.menu.insert(&menu, at).is_ok() {
                at += 1;
                self.pad_menus.push((menu, items));
            }
        }
        let line = PredefinedMenuItem::separator();
        if self.menu.insert(&line, at).is_ok() {
            self.pad_line = Some(line);
        }
    }
}

fn profile_items(pad: &Pad) -> Vec<CheckMenuItem> {
    let store = &pad.store;
    pad.profiles
        .iter()
        .enumerate()
        .map(|(i, name)| CheckMenuItem::with_id(format!("{PROFILE_ID}{i}:{store}"), menu_text(name), true, i == pad.in_use, None))
        .collect()
}

/// The app's name with a line for each controller, or with how many there are on the same line
/// when none has profiles. Windows shows at most 127 characters.
fn tooltip(n: usize, pads: &[Pad], text: &Text) -> String {
    let lines = status_lines(n, pads, text);
    let tip =
        if pads.is_empty() { format!("OpenController · {}", lines.join(" ")) } else { format!("OpenController\n{}", lines.join("\n")) };
    tip.chars().take(127).collect()
}

/// The notification-area icon: resource 2 for a dark taskbar, 3 for a light one, at the size
/// Windows uses there.
fn tray_icon(light: bool) -> Option<Icon> {
    Icon::from_resource(if light { 3 } else { 2 }, None).ok()
}

/// Whether the taskbar is light, which Windows keeps apart from the apps' own light or dark mode.
fn light_taskbar() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key = crate::win::wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = crate::win::wide("SystemUsesLightTheme");
    let mut data = 0u32;
    let mut len = size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut len,
        )
    };
    ok == 0 && data != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_off_asks_for_the_controller_its_item_was_made_for() {
        for key in [PadKey::Slot(3), PadKey::Device(12)] {
            assert_eq!(off_key(&off_id(key)), Some(key));
        }
        assert_eq!(off_key("profile:0:off:slot:3"), None, "a profile's item is not one");
        assert_eq!(off_key("off:slot:"), None);
    }
}
