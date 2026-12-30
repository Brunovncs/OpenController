//! The tray icon and its menu. OpenController lives there; the window is opened from it and
//! closed without stopping anything. What the menu holds and what its clicks do are the same on
//! every system and kept here; how it is shown is each system's: `windows` puts it in the
//! notification area, `linux` publishes it over D-Bus as a StatusNotifierItem, which Plasma and
//! most other desktops show in their panel. macOS has none: the window opens from the Dock.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Tray;
#[cfg(windows)]
pub use windows::Tray;

use crate::{Control, Msg, autostart};
use open_controller_core::i18n::{Text, fill};
use open_controller_core::ipc::{Pref, ToTray};
use open_controller_core::profile::Edit;
use open_controller_core::{PadKey, Role, Snapshot};

/// What a click in the menu asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    ToggleHideOriginals,
    ToggleAutostart,
    Quit,
    /// Puts the profile at `index` in use on the controllers kept under `store`.
    SelectProfile {
        store: String,
        index: usize,
    },
    /// Turns a Bluetooth controller off.
    PowerOff(PadKey),
}

impl Action {
    /// Does what was clicked, as the window does when the same is asked there.
    pub fn perform(self, c: &Control) {
        match self {
            Action::Open => c.post(Msg::Open),
            Action::ToggleHideOriginals => {
                let on = !c.prefs().hide_originals;
                c.apply(ToTray::SetPref(Pref::HideOriginals(on)));
            }
            Action::ToggleAutostart => c.apply(ToTray::SetAutostart(!autostart::enabled())),
            Action::Quit => c.apply(ToTray::Quit),
            Action::SelectProfile { store, index } => {
                c.apply(ToTray::Edit { store, edit: Edit::Select(index) });
                // The menu checked what was clicked on its own: it is made again from what is in use.
                c.post(Msg::Prefs);
            }
            Action::PowerOff(key) => c.apply(ToTray::PowerOff(key)),
        }
    }
}

/// A controller as the tray shows it: one with profiles, in a submenu of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    /// Where its settings are kept.
    pub store: String,
    /// Its player and name, or its name alone.
    pub label: String,
    pub player: Option<String>,
    pub profiles: Vec<String>,
    pub in_use: usize,
    /// The controller to turn off, for one its page has Turn off for.
    pub off: Option<PadKey>,
}

impl Pad {
    pub fn of(s: &Snapshot, text: &Text) -> Vec<Pad> {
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
                Some(Pad { store: p.store.clone()?, label, player, profiles, in_use: p.in_use, off: p.can_power_off.then_some(p.key) })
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

/// What the tooltip says under the app's name: "Player 1: Shooter", a line for each controller
/// with profiles, or how many controllers there are when none has.
fn status_lines(controllers: usize, pads: &[Pad], text: &Text) -> Vec<String> {
    if pads.is_empty() {
        let n = controllers;
        return vec![if n == 1 { text.controllers_one.to_string() } else { format!("{n} {}", text.controllers_many) }];
    }
    pads.iter()
        .map(|p| {
            let who = p.player.as_deref().unwrap_or(&p.label);
            format!("{who}: {}", p.profiles.get(p.in_use).map_or("", String::as_str))
        })
        .collect()
}

/// The menu item that starts OpenController when the user signs in, named as the system's own
/// settings name it.
fn autostart_label(text: &Text) -> &'static str {
    if cfg!(windows) { text.start_with_windows } else { text.start_with_system }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::i18n::{self, Lang};

    fn pad(label: &str, player: Option<&str>, profiles: &[&str], in_use: usize) -> Pad {
        Pad {
            store: format!("model:{label}"),
            label: label.to_string(),
            player: player.map(str::to_string),
            profiles: profiles.iter().map(|p| p.to_string()).collect(),
            in_use,
            off: None,
        }
    }

    #[test]
    fn a_profile_without_a_name_goes_by_what_the_window_calls_it() {
        let text = i18n::text(Lang::En);
        assert_eq!(profile_name(text, "Shooter", 3), "Shooter");
        assert_eq!(profile_name(text, "", 0), text.default_profile);
        assert_eq!(profile_name(text, "", 2), fill(text.profile_n, 3));
    }

    #[test]
    fn the_tooltip_has_a_line_for_each_controller_with_its_profile_in_use() {
        let text = i18n::text(Lang::En);
        let pads = [pad("DualSense", Some("Player 1"), &["Default", "Shooter"], 1), pad("Switch Pro", None, &["Default"], 0)];
        assert_eq!(status_lines(3, &pads, text), ["Player 1: Shooter", "Switch Pro: Default"]);
        assert_eq!(status_lines(1, &[], text), [text.controllers_one]);
        assert_eq!(status_lines(2, &[], text), [format!("2 {}", text.controllers_many)]);
    }

    #[test]
    fn signing_in_is_named_as_the_system_names_it() {
        let text = i18n::text(Lang::En);
        let label = autostart_label(text);
        assert_eq!(label, if cfg!(windows) { text.start_with_windows } else { text.start_with_system });
    }
}
