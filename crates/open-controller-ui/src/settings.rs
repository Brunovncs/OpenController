//! The settings: the options there are, what OpenController needs from the system (see
//! [`crate::requirements`]), and what is running.

use crate::theme::icon as glyph;
use crate::ui::MainView;
use crate::widgets::Reach;
use crate::widgets::{Kind, body, button, caption, chip, display, group, icon_button, info_tip, labelled, row, section, segmented, switch};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, px};
use open_controller_core::i18n::{Lang, Text, fill};
use open_controller_core::ipc::{Pref, ToTray};
use open_controller_core::platform::{DRIVER_CHOICE, VIRTUAL_PADS, VirtualDriver};
use open_controller_core::{Driver, Snapshot};

fn drivers_line(snap: &Snapshot) -> String {
    let mut parts = vec![format!("OpenController {}", env!("CARGO_PKG_VERSION"))];
    if !snap.sdl_version.is_empty() {
        parts.push(format!("SDL {}", snap.sdl_version));
    }
    parts.join("  ·  ")
}

impl MainView {
    /// Switches the window at once and asks the resident process to keep the choice.
    fn set_language(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.prefs.language = lang;
            cx.notify();
        });
        self.send(ToTray::SetPref(Pref::Language(lang)), cx);
    }

    fn set_virtual_driver(&mut self, driver: VirtualDriver, cx: &mut Context<Self>) {
        // The one in use, picked again, would reconnect it and replug every controller.
        if self.model.read(cx).prefs.virtual_driver == driver {
            return;
        }
        self.model.update(cx, |m, cx| {
            m.prefs.virtual_driver = driver;
            cx.notify();
        });
        self.send(ToTray::SetPref(Pref::VirtualDriver(driver)), cx);
    }

    /// The driver that makes the virtual controllers: ViGEmBus, or the experimental VIIPER.
    fn advanced(&self, snap: &Snapshot, chosen: VirtualDriver, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let viiper = chosen == VirtualDriver::Viiper;
        let note = match &snap.viiper {
            _ if !viiper => None,
            Driver::Missing => Some(text.viiper_missing.to_string()),
            Driver::Failed(e) => Some(fill(text.viiper_failed, e)),
            _ => None,
        };
        let label = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(body(text.virtual_driver, t.text))
            .child(info_tip("driver-tip", text.virtual_driver_tip, &t))
            .when(viiper, |d| d.child(chip(text.experimental, t.caution, t.caution.opacity(0.14))));
        let choice = segmented(
            "driver",
            vec![(VirtualDriver::ViGEmBus, text.driver_vigem.into()), (VirtualDriver::Viiper, text.driver_viiper.into())],
            chosen,
            &t,
            cx,
            |this, d, cx| this.set_virtual_driver(d, cx),
        );
        div()
            .flex()
            .flex_col()
            .child(row(&t).child(div().flex_1().child(label)).child(choice))
            .child(caption(text.driver_switch_warning, t.text2).pt(px(10.)))
            .when_some(note, |d, n| d.child(caption(n, t.caution).pt(px(4.))))
    }

    pub fn render_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let model = self.model.read(cx);
        let text: &'static Text = model.text();
        let (prefs, autostart, lang) = (model.prefs, model.autostart, model.lang());
        let connected = model.connected();
        let snap = model.snapshot.clone();

        let toggle =
            |id: &'static str, label: &'static str, hint: &'static str, on: bool, req: fn(bool) -> ToTray, cx: &mut Context<Self>| {
                row(&t)
                    .id(id)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.layer_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.send(req(!on), cx)))
                    .reach_switch(label, on, &t)
                    .child(labelled(body(label, t.text), hint, &t).flex_1())
                    .child(switch(on, text.on, text.off, &t))
            };
        let (hide_hint, start_label) = if cfg!(windows) {
            (text.hide_originals_hint, text.start_with_windows)
        } else {
            (text.hide_originals_hint_linux, text.start_with_system)
        };
        // Where no controller is made, none is hidden either.
        let options = group()
            .when(VIRTUAL_PADS, |g| {
                g.child(toggle(
                    "hide",
                    text.hide_originals,
                    hide_hint,
                    prefs.hide_originals,
                    |on| ToTray::SetPref(Pref::HideOriginals(on)),
                    cx,
                ))
            })
            .child(toggle("autostart", start_label, "", autostart, ToTray::SetAutostart, cx))
            .child(toggle(
                "updates",
                text.check_updates,
                text.check_updates_hint,
                prefs.check_updates,
                |on| ToTray::SetPref(Pref::CheckUpdates(on)),
                cx,
            ))
            .child(row(&t).child(div().flex_1().child(body(text.language, t.text))).child(segmented(
                "language",
                Lang::ALL.iter().map(|&l| (l, l.name().into())).collect(),
                lang,
                &t,
                cx,
                |this, lang, cx| this.set_language(lang, cx),
            )));

        let about = row(&t)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.))
                    .child(body(drivers_line(&snap), t.text))
                    .child(caption(text.quit_hint, t.text2)),
            )
            .when(connected, |d| {
                d.child(button("quit", text.quit, Kind::Standard, &t).on_click(cx.listener(|this, _, _, cx| this.send(ToTray::Quit, cx))))
            });

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pb(px(4.))
                    .child(icon_button("back", glyph::BACK, text.a11y.back, &t).on_click(cx.listener(|this, _, _, cx| this.home(cx))))
                    .child(display(text.settings, t.text)),
            )
            .child(section(text.options, &t).pt(px(16.)))
            .child(options)
            .child(section(text.requirements, &t))
            .child(self.render_requirements(cx))
            .when(DRIVER_CHOICE, |d| d.child(section(text.advanced, &t)).child(self.advanced(&snap, prefs.virtual_driver, text, cx)))
            .child(section(text.about, &t))
            .child(about)
            .into_any_element()
    }
}
