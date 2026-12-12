//! The settings: the options there are, what OpenController needs from the system (see
//! [`crate::requirements`]), and what is running.

use crate::numbers::other_choice;
use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::icon as glyph;
use crate::ui::MainView;
use crate::widgets::Reach;
use crate::widgets::{
    Kind, body, button, caption, card, chip, display, group, icon_button, info_tip, labelled, row, section, segmented, segmented_track,
    switch,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Div, Focusable, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use open_controller_core::i18n::{Lang, Text, fill};
use open_controller_core::ipc::{Pref, TURN_OFF_MINUTES, ToTray, turn_off_minutes, typed_minutes};
use open_controller_core::platform::{DRIVER_CHOICE, POWER_OFF, VIRTUAL_PADS, VirtualDriver};
use open_controller_core::{Driver, Snapshot};

/// The minutes a controller may go unused before it is turned off, as offered; 0 is never.
const TURN_OFF_CHOICES: [u16; 5] = [0, 5, 10, 15, 30];
/// Picked in that row when the minutes are none of the choices, or are being typed.
const CUSTOM: u16 = u16::MAX;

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

    fn set_turn_off_idle(&mut self, minutes: u16, cx: &mut Context<Self>) {
        let minutes = turn_off_minutes(u64::from(minutes));
        self.model.update(cx, |m, cx| {
            m.prefs.turn_off_idle = minutes;
            cx.notify();
        });
        self.send(ToTray::SetPref(Pref::TurnOffIdle(minutes)), cx);
    }

    /// Opens the box for minutes of one's own, holding the ones picked when they are some.
    fn open_turn_off_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.model.read(cx).prefs.turn_off_idle;
        let field = cx.new(|cx| TextField::new(cx, false, 8));
        field.update(cx, |f, cx| f.set_text_selected(&if now > 0 { now.to_string() } else { String::new() }, cx));
        let events = cx.subscribe_in(&field, window, |this, field, ev, window, cx| {
            let typed = typed_minutes(&field.read(cx).text());
            match ev {
                // Minutes in range apply as they are typed; others wait for Enter.
                TextFieldEvent::Changed => {
                    if let Some(m) = typed.and_then(|m| u16::try_from(m).ok()).filter(|m| TURN_OFF_MINUTES.contains(m)) {
                        this.set_turn_off_idle(m, cx);
                    }
                }
                // Too many is the most there can be. Nothing, 0 or what is not a number changes
                // nothing: taken as the fewest, it would turn controllers off a minute later.
                TextFieldEvent::Submit => {
                    if let Some(m) = typed.filter(|&m| m > 0) {
                        this.set_turn_off_idle(turn_off_minutes(m), cx);
                    }
                    this.close_turn_off_field(window, cx);
                }
            }
        });
        field.focus_handle(cx).focus(window, cx);
        self.turn_off_field = Some((field, events));
        cx.notify();
    }

    fn close_turn_off_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_off_field = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Turning unused Bluetooth controllers off: never, a few choices of minutes, or minutes of
    /// one's own typed in a box under them.
    fn turn_off_row(&self, minutes: u16, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let field = self.turn_off_field.as_ref().map(|(f, _)| f.clone());
        let other = !TURN_OFF_CHOICES.contains(&minutes);
        let picked = if other || field.is_some() { CUSTOM } else { minutes };
        let choices =
            TURN_OFF_CHOICES.iter().map(|&m| (m, if m == 0 { text.never.into() } else { fill(text.minutes, m).into() })).collect();
        let label = if other { fill(text.custom_value_is, fill(text.minutes, minutes)) } else { text.custom_value.to_string() };
        let track = segmented_track("turn-off-idle", choices, picked, &t, cx, |this, m, cx| {
            this.turn_off_field = None;
            this.set_turn_off_idle(m, cx);
        })
        .child(
            other_choice("turn-off-idle", label, picked == CUSTOM, &t)
                .on_click(cx.listener(|this, _, window, cx| this.open_turn_off_field(window, cx))),
        );
        let (lo, hi) = (*TURN_OFF_MINUTES.start(), *TURN_OFF_MINUTES.end());
        let range = fill(&fill(text.custom_range, fill(text.minutes, lo)), fill(text.minutes, hi));
        card(&t)
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(16.))
            .py(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .min_h(px(32.))
                    .child(labelled(body(text.turn_off_idle, t.text), text.turn_off_idle_hint, &t).flex_1())
                    .child(div().flex().min_w(px(0.)).child(track)),
            )
            .when_some(field, |d, f| {
                d.child(
                    div().flex().items_center().justify_end().gap(px(12.)).child(caption(range, t.text2)).child(div().w(px(96.)).child(f)),
                )
            })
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
        let turn_off = POWER_OFF.then(|| self.turn_off_row(prefs.turn_off_idle, text, cx));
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
            .children(turn_off)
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
