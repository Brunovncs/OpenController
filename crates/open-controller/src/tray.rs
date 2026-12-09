//! The notification-area icon and its menu. OpenController lives here; the window is opened
//! from it and closed without stopping anything.

use crate::{Control, Msg, autostart};
use open_controller_core::i18n::{self, Lang, Text, fill};
use open_controller_core::ipc::{Pref, Prefs, ToTray};
use open_controller_core::profile::Edit;
use open_controller_core::{Role, Snapshot};
use std::sync::Arc;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// How a profile's item is told apart in the menu: this, its number, a colon and where its
/// controller's settings are kept.
const PROFILE_ID: &str = "profile:";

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
    /// A submenu for each controller with its profiles, after Open, and the line under them.
    pad_menus: Vec<(Submenu, Vec<CheckMenuItem>)>,
    pad_line: Option<PredefinedMenuItem>,
    /// What the menu and the tooltip show of the controllers, and the language it is written in.
    shown: Option<(usize, Vec<Pad>, Lang)>,
}

/// A controller as the tray shows it.
#[derive(Clone, PartialEq)]
struct Pad {
    store: String,
    /// Its player and name, or its name alone.
    label: String,
    player: Option<String>,
    profiles: Vec<String>,
    in_use: usize,
}

impl Pad {
    fn of(s: &Snapshot, text: &Text) -> Vec<Pad> {
        s.pads
            .iter()
            .filter_map(|p| {
                let player = match p.role {
                    Role::Virtual { player } | Role::Waiting { player, .. } | Role::Native { player } => player,
                    _ => None,
                }
                .map(|n| fill(text.player, n + 1));
                let label = match &player {
                    Some(n) => format!("{n} · {}", p.name),
                    None => p.name.clone(),
                };
                let profiles = p.profiles.list.iter().enumerate().map(|(i, x)| profile_name(text, &x.name, i)).collect();
                Some(Pad { store: p.store.clone()?, label, player, profiles, in_use: p.in_use })
            })
            .collect()
    }
}

/// A profile's name, or what the window calls one without a name.
fn profile_name(text: &Text, name: &str, i: usize) -> String {
    match (name.is_empty(), i) {
        (false, _) => name.to_string(),
        (true, 0) => text.default_profile.to_string(),
        (true, i) => fill(text.profile_n, i + 1),
    }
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
        let autostart = CheckMenuItem::new(text.start_with_windows, true, autostart::enabled(), None);
        let quit = MenuItem::new(text.quit, true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &hide, &autostart, &PredefinedMenuItem::separator(), &quit]).ok()?;

        let ids = (open.id().clone(), hide.id().clone(), autostart.id().clone(), quit.id().clone());
        let c = control.clone();
        // Both handlers run on the main thread, inside the icon's window procedure.
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == ids.0 {
                c.post(Msg::Open);
            } else if e.id == ids.1 {
                let on = !c.prefs().hide_originals;
                c.apply(ToTray::SetPref(Pref::HideOriginals(on)));
            } else if e.id == ids.2 {
                c.apply(ToTray::SetAutostart(!autostart::enabled()));
            } else if e.id == ids.3 {
                c.apply(ToTray::Quit);
            } else if let Some((i, store)) = e.id.0.strip_prefix(PROFILE_ID).and_then(|r| r.split_once(':')) {
                // The same edit the window makes when a profile is picked in it.
                if let Ok(i) = i.parse() {
                    c.apply(ToTray::Edit { store: store.to_string(), edit: Edit::Select(i) });
                }
                // The menu checked what was clicked on its own: it is made again from what is in use.
                c.post(Msg::Prefs);
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                control.post(Msg::Open);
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
        self.autostart.set_text(text.start_with_windows);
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
                for item in items.drain(..) {
                    let _ = menu.remove(&item);
                }
                *items = profile_items(pad);
                for item in items.iter() {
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
            let items = profile_items(pad);
            for item in &items {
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

/// "Player 1: Shooter", a line for each controller, or how many there are when none has
/// profiles. Windows shows at most 127 characters.
fn tooltip(n: usize, pads: &[Pad], text: &Text) -> String {
    let mut tip = String::from("OpenController");
    if pads.is_empty() {
        let what = if n == 1 { text.controllers_one.to_string() } else { format!("{n} {}", text.controllers_many) };
        tip.push_str(&format!(" · {what}"));
    }
    for p in pads {
        let who = p.player.as_deref().unwrap_or(&p.label);
        tip.push_str(&format!("\n{who}: {}", p.profiles.get(p.in_use).map_or("", String::as_str)));
    }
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
