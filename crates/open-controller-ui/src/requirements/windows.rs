//! Windows: the drivers OpenController and some controllers need, each installable from here
//! when the user asks.

use super::{Card, Need};
use crate::theme::icon as glyph;
use crate::ui::{Install, MainView};
use crate::widgets::{Kind, body, button, card, group, icon, labelled, title};
use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px};
pub use open_controller_core::drivers::{Component, InstallError as Error, Outcome};
use open_controller_core::i18n::{Text, fill};
use open_controller_core::ipc::{Pref, Reinstalls, ToTray};
use open_controller_core::platform::VirtualDriver;
use open_controller_core::{Driver, Snapshot};
use open_controller_core::{devnode, drivers};
use std::path::Path;

/// What Programs and Features says is installed.
pub fn installed() -> Vec<(Component, Option<String>)> {
    drivers::installed_all()
}

pub fn install(c: Component, dir: &Path, silent: bool) -> Result<Outcome, Error> {
    drivers::install(c, dir, silent)
}

/// HidHide is published for x64 only, and a driver cannot run emulated: on ARM64 Windows it
/// can be neither installed nor asked for.
fn unavailable(c: Component) -> bool {
    c == Component::HidHide && drivers::native_arm64()
}

/// Whether a DualShock 3 is plugged in that only DsHidMini would let anything read. The demo
/// pretends one is with `OPEN_CONTROLLER_DEMO_DS3` set.
pub fn ds3_unread(demo: bool) -> bool {
    if demo { std::env::var_os("OPEN_CONTROLLER_DEMO_DS3").is_some() } else { devnode::unread_ds3() }
}

/// What keeps controllers from working fully, for the banner on the home screen.
pub fn attention(snap: &Snapshot, text: &'static Text) -> Option<&'static str> {
    if !matches!(snap.vigem, Driver::Ready { .. }) {
        Some(text.vigem_missing)
    } else if snap.hiding && !matches!(snap.hidhide, Driver::Ready { .. }) && !unavailable(Component::HidHide) {
        Some(text.hidhide_missing)
    } else if matches!(snap.viiper, Driver::Missing | Driver::Failed(_)) {
        Some(text.viiper_fallback)
    } else {
        None
    }
}

/// Whether a driver works, as far as can be told: the engine's own view for the two it uses
/// (ViGEmBus only while it makes the controllers), Programs and Features for the rest.
fn state(c: Component, snap: &Snapshot, installed: Option<&String>) -> (bool, Option<String>) {
    let live = match c {
        Component::ViGEmBus if snap.bus == VirtualDriver::ViGEmBus => Some(&snap.vigem),
        Component::HidHide => Some(&snap.hidhide),
        _ => None,
    };
    // The product version, which is what releases are numbered by: ViGEmBus 1.22.0 carries a
    // driver file of version 1.21.442.0.
    match live {
        Some(Driver::Ready { version }) => (true, installed.cloned().or_else(|| version.clone())),
        Some(_) => (false, installed.cloned()),
        None => (installed.is_some(), installed.cloned()),
    }
}

/// When filter `c` was uninstalled for a reinstall that is still to finish.
fn pending(c: Component, r: &Reinstalls) -> Option<u64> {
    match c {
        Component::HidHide => r.hidhide,
        Component::BthPs3 => r.bthps3,
        _ => None,
    }
}

/// `r` with `c`'s pending reinstall set to `at`.
fn with_pending(c: Component, mut r: Reinstalls, at: Option<u64>) -> Reinstalls {
    match c {
        Component::HidHide => r.hidhide = at,
        Component::BthPs3 => r.bthps3 = at,
        _ => {}
    }
    r
}

impl MainView {
    /// After a setup ends: a filter uninstalled for a reinstall is remembered in the settings
    /// until it is installed again, which the card allows only after Windows has restarted.
    pub fn settled(&mut self, c: Component, result: &Result<Outcome, Error>, cx: &mut Context<Self>) {
        let at = match result {
            Ok(Outcome::Removed) => Some(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())),
            Ok(Outcome::Installed | Outcome::RestartNeeded) => None,
            _ => return,
        };
        let now = self.model.read(cx).prefs.reinstalls;
        let next = with_pending(c, now, at);
        if next != now {
            self.send(ToTray::SetPref(Pref::Reinstalls(next)), cx);
        }
    }

    /// For the home screen: a DualShock 3 by cable that nothing reads yet, with DsHidMini's
    /// install right there.
    pub fn ds3_banner(&self, cx: &mut Context<Self>) -> Option<(String, Option<AnyElement>)> {
        let c = Component::DsHidMini;
        let t = self.theme;
        let text = self.model.read(cx).text();
        let installed = self.installed.get(&c).is_some_and(|v| v.is_some());
        let install = |cx: &mut Context<Self>| {
            button("install-ds3", text.install, Kind::Standard, &t)
                .on_click(cx.listener(move |this, _, _, cx| this.install(c, true, cx)))
                .into_any_element()
        };
        match self.installs.get(&c) {
            Some(Install::Done(Outcome::RestartNeeded)) => Some((text.restart_needed.to_string(), None)),
            _ if !self.ds3_unread || installed => None,
            Some(Install::Running) => Some((text.ds3_unread.to_string(), Some(body(text.installing, t.text2).into_any_element()))),
            Some(Install::Failed(e)) => Some((fill(text.install_failed, e.message(text)), Some(install(cx)))),
            _ => Some((text.ds3_unread.to_string(), Some(install(cx)))),
        }
    }

    fn driver_card(&self, c: Component, need: Need, desc: &'static str, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let model = self.model.read(cx);
        let text = model.text();
        let pkg = drivers::package(c);
        let (works, version) = state(c, &model.snapshot, self.installed.get(&c).and_then(|v| v.as_ref()));
        let progress = self.installs.get(&c).cloned().filter(|_| !unavailable(c));
        // A filter uninstalled for a reinstall is still loaded until Windows restarts: until then
        // nothing installs over it, even though Programs and Features no longer lists it.
        let pending = pending(c, &model.prefs.reinstalls);
        let waiting = matches!(progress, Some(Install::Done(Outcome::Removed))) || pending.is_some_and(|at| !drivers::restarted_since(at));
        let to_finish = !waiting && pending.is_some() && version.is_none();
        let outdated = version.as_deref().is_some_and(|v| drivers::outdated(c, v));
        let status = match (&version, works) {
            (Some(v), _) if !v.is_empty() => fill(text.installed_version, v),
            (_, true) => text.installed.to_string(),
            _ if unavailable(c) => text.hidhide_no_arm64.to_string(),
            _ => text.not_installed.to_string(),
        };
        let note = match &progress {
            Some(Install::Done(Outcome::RestartNeeded)) => Some((text.restart_needed.to_string(), t.caution)),
            // HidHide's driver starts only after a restart, whatever its installer says.
            Some(Install::Done(Outcome::Installed)) if c == Component::HidHide && !works => {
                Some((text.restart_needed.to_string(), t.caution))
            }
            Some(Install::Done(Outcome::Cancelled)) => Some((text.install_cancelled.to_string(), t.text2)),
            Some(Install::Failed(e)) => Some((fill(text.install_failed, e.message(text)), t.critical)),
            _ if waiting => Some((text.drivers.reinstall_restart.to_string(), t.caution)),
            _ if to_finish => Some((text.drivers.reinstall_finish.to_string(), t.caution)),
            _ if outdated => {
                let available = if c == Component::HidHide { text.hidhide_update_available } else { text.update_available };
                Some((fill(available, pkg.version), t.text2))
            }
            _ => None,
        };
        let action: Option<AnyElement> = match progress {
            Some(Install::Running) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(glyph::CLOCK, 14., t.text2))
                    .child(body(text.installing, t.text2))
                    .into_any_element(),
            ),
            _ if unavailable(c) || waiting => None,
            _ if !works || version.is_none() => Some(
                button(("install", c as usize), text.install, Kind::Primary, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.install(c, true, cx)))
                    .into_any_element(),
            ),
            // An update runs the installer with its own windows: HidHide's may ask to restart
            // halfway.
            _ if outdated => Some(
                button(("update", c as usize), text.update, Kind::Standard, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.install(c, false, cx)))
                    .into_any_element(),
            ),
            // For one that is installed and still does not work right.
            _ => Some(
                button(("reinstall", c as usize), text.reinstall, Kind::Subtle, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.run_setup(c, move |dir| drivers::reinstall(c, dir), cx)))
                    .into_any_element(),
            ),
        };
        let card = Card { id: c as usize, name: pkg.name, need, desc, works, status, note, action, home: Some(pkg.home) };
        self.requirement(card, text)
    }

    /// Drivers that go together, under a title saying what they are for.
    fn driver_group(&self, heading: &'static str, desc: &'static str, cards: [gpui::Div; 2]) -> gpui::Div {
        let t = self.theme;
        card(&t)
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(4.))
            .child(div().flex().flex_col().gap(px(4.)).px(px(12.)).pt(px(12.)).pb(px(8.)).child(labelled(title(heading, t.text), desc, &t)))
            .children(cards.map(|c| c.border_0()))
    }

    pub fn render_requirements(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let (text, viiper) = (model.text(), model.prefs.virtual_driver == VirtualDriver::Viiper);
        let required = group().child(self.driver_card(Component::ViGEmBus, Need::Required, text.vigem_desc, cx)).child(self.driver_card(
            Component::HidHide,
            Need::Recommended,
            text.hidhide_desc,
            cx,
        ));
        // Only for whoever chose VIIPER in Advanced: everyone else never needs them.
        let viiper = viiper.then(|| {
            let cards = [
                self.driver_card(Component::UsbipWin2, Need::Required, text.usbip_desc, cx),
                self.driver_card(Component::Viiper, Need::Required, text.viiper_server_desc, cx),
            ];
            self.driver_group(text.viiper_title, text.viiper_desc, cards)
        });
        let ps3 = [
            self.driver_card(Component::DsHidMini, Need::Optional, text.dshidmini_desc, cx),
            self.driver_card(Component::BthPs3, Need::Optional, text.bthps3_desc, cx),
        ];
        div()
            .flex()
            .flex_col()
            .child(required)
            .children(viiper.map(|v| div().pt(px(12.)).child(v)))
            .child(div().h(px(12.)))
            .child(self.driver_group(text.ps3_title, text.ps3_desc, ps3))
            .into_any_element()
    }
}
