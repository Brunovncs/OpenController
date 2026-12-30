//! How a number setting is drawn and changed: its name and unit, why one would change it, its
//! choices with the default marked, and a box for any other value. The settings themselves are
//! declared once, in `open_controller_core::number`. Also the parts every tuning card shares: its
//! heading, the Experimental chip and the Reset link.

use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::{Theme, radius, text as size};
use crate::ui::{MainView, Undone};
use crate::widgets::{self, Reach, caption, chip, labelled, strong, with_tip};
use gpui::Role;
use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Div, Entity, Focusable, InteractiveElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Subscription, Window, div, px,
};
use open_controller_core::i18n::{Text, fill};
use open_controller_core::number::NumberSetting;
use open_controller_core::profile::Edit;
use open_controller_core::{PadKey, PadView};

/// Picked in a row of choices when the value is none of them.
const OTHER: u16 = u16::MAX;

/// The box a value is typed into, open under one of the settings.
pub struct Custom {
    setting: &'static NumberSetting,
    side: usize,
    field: Entity<TextField>,
    _events: Subscription,
}

impl Custom {
    pub fn is(&self, s: &NumberSetting, side: usize) -> bool {
        self.setting.id == s.id && self.side == side
    }

    pub fn field(&self) -> Entity<TextField> {
        self.field.clone()
    }
}

/// A setting's name, its unit after it, and why one would change it: written under the name for
/// the settings most people change, behind an info mark for the rest.
pub fn setting(label: impl Into<SharedString>, unit: &str, tip: &'static str, main: bool, t: &Theme) -> Div {
    let name = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(strong(label, t.text))
        .when(!unit.is_empty(), |d| d.child(caption(unit.to_string(), t.text3)));
    let name = if main { name } else { labelled(name, tip, t) };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().flex().flex_col().gap(px(2.)).child(name).when(main && !tip.is_empty(), |d| d.child(caption(tip, t.text2))))
}

/// The top of a card: its name, with how it works behind an info mark, the Experimental chip
/// when it is new, and the link that puts its settings back to their defaults.
pub fn heading(
    title: &'static str,
    tip: &'static str,
    experimental: Option<&'static str>,
    reset: Option<Stateful<Div>>,
    text: &'static Text,
    t: &Theme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(22.))
        .child(labelled(strong(title, t.text), tip, t))
        .children(experimental.map(|id| experimental_chip(id, text, t)))
        .child(div().flex_1())
        .children(reset)
}

/// Marks what is new and may still change, where it sits among the settings it belongs with.
pub fn experimental_chip(id: &'static str, text: &'static Text, t: &Theme) -> Stateful<Div> {
    with_tip(chip(text.tuning.experimental, t.accent, t.accent_soft).id((id, 1usize)), text.tuning.experimental_tip, t)
}

/// A choice styled as the others in a row, for the value typed in.
pub fn other_choice(id: &'static str, label: impl Into<SharedString>, on: bool, t: &Theme) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id((id, 99usize))
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(56.))
        .h(px(30.))
        .px(px(10.))
        .rounded(px(radius::CHIP))
        .cursor_pointer()
        .when(on, |d| d.bg(t.layer).border_1().border_color(t.stroke_strong))
        .when(!on, |d| d.hover(move |s| s.bg(t.layer.opacity(0.5))))
        .reach(Role::RadioButton, label.clone(), t)
        .aria_toggled(widgets::toggled(on))
        .child(caption(label, if on { t.text } else { t.text2 }))
}

impl MainView {
    /// The quiet link that makes `edit`, putting a card's settings back to their defaults; `None`
    /// while they are at them. For a while after, the same place offers Undo.
    pub fn reset_link(&self, id: &'static str, key: PadKey, edit: Option<Edit>, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t = self.theme;
        let text = self.model.read(cx).text();
        let undoing = self.page.undo_chip.is_some_and(|u| u.0 == Undone::Section(id) && u.1.elapsed() < crate::detail::UNDO_FOR);
        let link = div()
            .id((id, 2usize))
            .px(px(6.))
            .rounded(px(radius::CHIP))
            .cursor_pointer()
            .text_size(px(size::CAPTION.0))
            .line_height(px(size::CAPTION.1))
            .text_color(t.text2)
            .hover(move |s| s.text_color(t.accent))
            .reach(Role::Button, if undoing { text.undo } else { text.tuning.reset }, &t);
        if undoing {
            return Some(link.child(text.undo).on_click(cx.listener(|this, _, _, cx| this.undo(cx))));
        }
        let edit = edit?;
        let link = link.child(text.tuning.reset).on_click(cx.listener(move |this, _, _, cx| {
            this.page.custom = None;
            this.edit_with_undo(key, edit.clone(), Undone::Section(id), cx);
        }));
        Some(with_tip(link, text.tuning.reset_tip, &t))
    }

    /// Sets a number of the profile in use, held to what it takes.
    pub fn set_number(&mut self, key: PadKey, s: &'static NumberSetting, side: usize, v: u16, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        let edit = s.apply(pad.profiles.active(), side, v);
        self.edit_now(key, edit, cx);
    }

    pub fn open_custom(&mut self, key: PadKey, s: &'static NumberSetting, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = self.pad(key, cx) else { return };
        let text = self.model.read(cx).text();
        let now = (s.get)(pad.profiles.active(), side);
        let field = cx.new(|cx| TextField::new(cx, false, 8));
        field.update(cx, |f, cx| f.set_text_selected(&s.typed(now, text), cx));
        let events = cx.subscribe_in(&field, window, move |this, field, ev, window, cx| {
            let text = this.model.read(cx).text();
            let typed = s.parse(&field.read(cx).text(), text);
            match ev {
                // As it is typed, a value it takes applies right away; one out of range waits.
                TextFieldEvent::Changed => {
                    if let Some(v) = typed
                        && this.pad(key, cx).is_some_and(|p| s.takes(p.profiles.active(), side, v))
                    {
                        this.set_number(key, s, side, v, cx);
                    }
                }
                TextFieldEvent::Submit => {
                    if let Some(v) = typed {
                        this.set_number(key, s, side, v, cx);
                    }
                    this.close_custom(window, cx);
                }
            }
        });
        field.focus_handle(cx).focus(window, cx);
        self.page.custom = Some(Custom { setting: s, side, field, _events: events });
        cx.notify();
    }

    pub fn close_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page.custom = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// A number setting of the profile in use: its name, its choices with the default marked and
    /// the one typed in among them, and the box while it is open. `side` is which stick or
    /// trigger, for the settings kept for each.
    pub fn number(&self, pad: &PadView, s: &'static NumberSetting, side: usize, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let key = pad.key;
        let p = pad.profiles.active();
        let v = (s.get)(p, side);
        let presets = s.choices(p, side);
        let open = self.page.custom.as_ref().filter(|c| c.is(s, side));
        let other = !presets.contains(&v);
        let picked = if other || open.is_some() { OTHER } else { v };
        let choices = presets.iter().map(|&c| (c, s.label(c, text).into())).collect();
        let label = if other { fill(text.custom_value_is, s.label(v, text)) } else { text.custom_value.to_string() };
        let row = widgets::segmented_track_marked(s.id, choices, picked, Some(s.default(side)), &t, cx, move |this, v, cx| {
            this.page.custom = None;
            this.set_number(key, s, side, v, cx);
        })
        .child(
            other_choice(s.id, label, picked == OTHER, &t)
                .on_click(cx.listener(move |this, _, window, cx| this.open_custom(key, s, side, window, cx))),
        );
        let (lo, hi) = s.range(p, side);
        let hint = fill(&fill(text.custom_range, s.with_unit(lo, text)), s.with_unit(hi, text));
        setting((s.label)(text), s.unit.symbol(text), (s.tip)(text), !s.advanced, &t)
            .child(div().flex().min_w(px(0.)).child(row))
            .when_some(open, |d, c| {
                d.child(
                    div().flex().items_center().gap(px(12.)).child(div().w(px(96.)).child(c.field.clone())).child(caption(hint, t.text2)),
                )
            })
    }
}
