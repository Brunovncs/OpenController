//! The tray on Linux: a StatusNotifierItem published over D-Bus, with its menu over dbusmenu.
//! Plasma shows these in its panel, as do Cinnamon, Xfce, Budgie, LXQt and others; GNOME needs
//! the AppIndicator extension, which Ubuntu turns on. Where nothing shows them yet, as when the
//! service starts before the desktop's panel, the item waits and shows up once something does.

use super::{Action, Pad, autostart_label, status_lines};
use crate::{Control, autostart};
use crossbeam_channel::{Sender, unbounded};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{MenuItem, OfflineReason, ToolTip};
use open_controller_core::i18n::{self, Lang};
use open_controller_core::ipc::Prefs;
use open_controller_core::{APP_ID, Snapshot, oc_log};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const NAME: &str = "OpenController";

/// Everything the icon shows, made on the main thread and handed to the D-Bus service whole.
#[derive(Clone, Debug, PartialEq)]
struct View {
    lang: Lang,
    hide_originals: bool,
    autostart: bool,
    /// How many controllers there are, with profiles or not.
    controllers: usize,
    pads: Vec<Pad>,
}

pub struct Tray {
    handle: Handle<Item>,
    /// What the item was last handed, so a snapshot that changes nothing it shows is not sent.
    view: View,
}

impl Tray {
    /// Publishes the icon, or logs why it could not: no session bus, as outside a desktop.
    pub fn install(prefs: Prefs, control: Arc<Control>) -> Option<Tray> {
        let (actions, clicks) = unbounded::<Action>();
        std::thread::Builder::new()
            .name("open-controller-tray".into())
            .spawn(move || {
                // Ends with the item, which holds the other end.
                for action in clicks {
                    action.perform(&control);
                }
            })
            .ok()?;
        let view = View {
            lang: prefs.language,
            hide_originals: prefs.hide_originals,
            autostart: autostart::enabled(),
            controllers: 0,
            pads: Vec::new(),
        };
        let item = Item { view: view.clone(), actions, told_offline: AtomicBool::new(false) };
        // The panel may come up after this process, which a service started with the session can
        // beat to it: the item waits for it rather than give up.
        match item.assume_sni_available(true).spawn() {
            Ok(handle) => Some(Tray { handle, view }),
            Err(e) => {
                oc_log!("tray: not shown: {e}");
                None
            }
        }
    }

    /// The menu as the preferences have it, in their language. Always handed over, since a click
    /// may have checked something its action then did not do.
    pub fn sync(&mut self, prefs: Prefs) {
        self.view.lang = prefs.language;
        self.view.hide_originals = prefs.hide_originals;
        self.view.autostart = autostart::enabled();
        self.push();
    }

    /// The controllers in the menu, each with its profiles and the one in use picked, and in the
    /// tooltip. Handed over only when what they show changes.
    pub fn set_pads(&mut self, s: &Snapshot) {
        let text = i18n::text(self.view.lang);
        let (controllers, pads) = (s.pads.len(), Pad::of(s, text));
        if (controllers, &pads) == (self.view.controllers, &self.view.pads) {
            return;
        }
        self.view.controllers = controllers;
        self.view.pads = pads;
        self.push();
    }

    fn push(&self) {
        let view = self.view.clone();
        self.handle.update(move |item| item.view = view);
    }
}

impl Drop for Tray {
    /// Takes the icon off the panel at once, rather than when the process has stopped the engine.
    fn drop(&mut self) {
        self.handle.shutdown();
    }
}

/// The item D-Bus asks about. Its menu waits for the callbacks, so a click hands its action to a
/// thread of its own: what it does may take a while (writing the settings, running systemctl).
struct Item {
    view: View,
    actions: Sender<Action>,
    /// Whether it was logged that nothing shows the item, which is said once until something does.
    told_offline: AtomicBool,
}

impl Item {
    fn ask(&self, action: Action) {
        let _ = self.actions.send(action);
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        APP_ID.into()
    }

    fn title(&self) -> String {
        NAME.into()
    }

    /// The app's icon, which every way of installing it puts in the icon theme under its id.
    fn icon_name(&self) -> String {
        APP_ID.into()
    }

    fn tool_tip(&self) -> ToolTip {
        let lines = status_lines(self.view.controllers, &self.view.pads, i18n::text(self.view.lang));
        // As plain text: Plasma shows markup as written, so `&amp;` would reach the user as is.
        ToolTip { title: NAME.into(), description: lines.join("\n"), ..Default::default() }
    }

    /// A click on the icon opens the window; the other button opens the menu.
    fn activate(&mut self, _x: i32, _y: i32) {
        self.ask(Action::Open);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        menu(&self.view)
    }

    fn watcher_online(&self) {
        self.told_offline.store(false, Ordering::Relaxed);
    }

    fn watcher_offline(&self, reason: OfflineReason) -> bool {
        if !self.told_offline.swap(true, Ordering::Relaxed) {
            oc_log!("tray: nothing shows it yet, waiting: {reason:?}");
        }
        true
    }
}

/// Open; each controller with its profiles and turning it off; hiding the originals and starting at sign-in; Quit.
/// A click checks or picks what it was on right away, and the main thread makes the menu again
/// from what is in use once the action is done.
fn menu(v: &View) -> Vec<MenuItem<Item>> {
    let text = i18n::text(v.lang);
    let mut items = vec![standard(text.open, Action::Open), MenuItem::Separator];
    for pad in &v.pads {
        let store = pad.store.clone();
        let profiles = RadioGroup {
            selected: pad.in_use,
            select: Box::new(move |item: &mut Item, index| {
                if let Some(p) = item.view.pads.iter_mut().find(|p| p.store == store) {
                    p.in_use = index;
                }
                item.ask(Action::SelectProfile { store: store.clone(), index });
            }),
            options: pad.profiles.iter().map(|name| RadioItem { label: label(name), ..Default::default() }).collect(),
        };
        let mut submenu = vec![profiles.into()];
        if let Some(key) = pad.off {
            submenu.extend([MenuItem::Separator, standard(text.turn_off, Action::PowerOff(key))]);
        }
        items.push(SubMenu { label: label(&pad.label), submenu, ..Default::default() }.into());
    }
    if !v.pads.is_empty() {
        items.push(MenuItem::Separator);
    }
    items.push(
        CheckmarkItem {
            label: label(text.hide_originals),
            checked: v.hide_originals,
            activate: Box::new(|item: &mut Item| {
                item.view.hide_originals = !item.view.hide_originals;
                item.ask(Action::ToggleHideOriginals);
            }),
            ..Default::default()
        }
        .into(),
    );
    items.push(
        CheckmarkItem {
            label: label(autostart_label(text)),
            checked: v.autostart,
            activate: Box::new(|item: &mut Item| {
                item.view.autostart = !item.view.autostart;
                item.ask(Action::ToggleAutostart);
            }),
            ..Default::default()
        }
        .into(),
    );
    items.push(MenuItem::Separator);
    items.push(standard(text.quit, Action::Quit));
    items
}

fn standard(text: &str, action: Action) -> MenuItem<Item> {
    StandardItem { label: label(text), activate: Box::new(move |item: &mut Item| item.ask(action.clone())), ..Default::default() }.into()
}

/// dbusmenu takes `_` as the mark of an access key and `__` as an underscore.
fn label(s: &str) -> String {
    s.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::Receiver;
    use open_controller_core::PadKey;

    fn served(pads: Vec<Pad>) -> (Item, Receiver<Action>) {
        let (actions, clicks) = unbounded();
        let view = View { lang: Lang::En, hide_originals: true, autostart: false, controllers: pads.len(), pads };
        (Item { view, actions, told_offline: AtomicBool::new(false) }, clicks)
    }

    fn dualsense() -> Pad {
        Pad {
            store: "model:054c:0ce6".into(),
            label: "Player 1 · DualSense".into(),
            player: Some("Player 1".into()),
            profiles: vec!["Default".into(), "Racing_wheel".into()],
            in_use: 0,
            off: None,
        }
    }

    fn labels(items: &[MenuItem<Item>]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                MenuItem::Standard(s) => s.label.clone(),
                MenuItem::Checkmark(c) => format!("[{}] {}", if c.checked { "x" } else { " " }, c.label),
                MenuItem::SubMenu(s) => format!("{} >", s.label),
                MenuItem::RadioGroup(r) => format!("radio {}", r.selected),
                MenuItem::Separator => "--".into(),
            })
            .collect()
    }

    #[test]
    fn the_menu_holds_what_the_one_on_windows_does() {
        let text = i18n::text(Lang::En);
        let (item, _) = served(vec![dualsense()]);
        assert_eq!(
            labels(&menu(&item.view)),
            [
                text.open.to_string(),
                "--".into(),
                "Player 1 · DualSense >".into(),
                "--".into(),
                format!("[x] {}", text.hide_originals),
                format!("[ ] {}", text.start_with_system),
                "--".into(),
                text.quit.to_string(),
            ]
        );
        let (none, _) = served(Vec::new());
        assert_eq!(labels(&menu(&none.view)).len(), 6, "no controller with profiles, no line for them");
    }

    #[test]
    fn picking_a_profile_shows_it_at_once_and_asks_for_it() {
        let (mut item, clicks) = served(vec![dualsense()]);
        let items = menu(&item.view);
        let MenuItem::SubMenu(pad) = &items[2] else { panic!("the controller's submenu: {items:?}") };
        let MenuItem::RadioGroup(profiles) = &pad.submenu[0] else { panic!("its profiles: {:?}", pad.submenu) };
        assert_eq!(profiles.options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Default", "Racing__wheel"]);
        (profiles.select)(&mut item, 1);
        assert_eq!(item.view.pads[0].in_use, 1);
        assert_eq!(clicks.try_recv(), Ok(Action::SelectProfile { store: "model:054c:0ce6".into(), index: 1 }));
    }

    #[test]
    fn a_controller_that_can_be_turned_off_has_it_under_its_profiles() {
        let mut pad = dualsense();
        pad.off = Some(PadKey::Slot(2));
        let (mut item, clicks) = served(vec![pad, dualsense()]);
        let items = menu(&item.view);
        let (MenuItem::SubMenu(first), MenuItem::SubMenu(second)) = (&items[2], &items[3]) else { panic!("two submenus: {items:?}") };
        assert_eq!(labels(&first.submenu), ["radio 0", "--", i18n::text(Lang::En).turn_off]);
        assert_eq!(labels(&second.submenu), ["radio 0"], "one on a cable is not offered it");
        let MenuItem::Standard(off) = &first.submenu[2] else { panic!("turn off: {:?}", first.submenu) };
        (off.activate)(&mut item);
        assert_eq!(clicks.try_recv(), Ok(Action::PowerOff(PadKey::Slot(2))));
    }

    #[test]
    fn a_checkmark_flips_at_once_and_asks_for_the_change() {
        let (mut item, clicks) = served(Vec::new());
        let items = menu(&item.view);
        let MenuItem::Checkmark(hide) = &items[2] else { panic!("hide the originals: {items:?}") };
        (hide.activate)(&mut item);
        assert!(!item.view.hide_originals);
        assert_eq!(clicks.try_recv(), Ok(Action::ToggleHideOriginals));
        let MenuItem::Checkmark(sign_in) = &items[3] else { panic!("start at sign-in: {items:?}") };
        (sign_in.activate)(&mut item);
        assert!(item.view.autostart);
        assert_eq!(clicks.try_recv(), Ok(Action::ToggleAutostart));
    }

    #[test]
    fn a_click_on_the_icon_opens_the_window() {
        let (mut item, clicks) = served(Vec::new());
        ksni::Tray::activate(&mut item, 0, 0);
        assert_eq!(clicks.try_recv(), Ok(Action::Open));
    }

    #[test]
    fn the_tooltip_shows_names_as_written() {
        let mut pad = dualsense();
        pad.player = None;
        pad.label = "Mad Catz <C.T.R.L.R> & co".into();
        let (item, _) = served(vec![pad]);
        let tip = ksni::Tray::tool_tip(&item);
        assert_eq!(tip.title, NAME);
        assert_eq!(tip.description, "Mad Catz <C.T.R.L.R> & co: Default");
    }
}
