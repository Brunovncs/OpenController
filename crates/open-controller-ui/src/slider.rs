//! A number setting drawn as a bar to drag, for the ones best found by feel: what it changes
//! follows as it moves. The value after the bar opens the box to type one in.

use crate::numbers::setting;
use crate::theme::radius;
use crate::ui::MainView;
use crate::widgets::{Reach, caption};
use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, DispatchPhase, Div, Entity, HitboxBehavior, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Role, StatefulInteractiveElement, Styled, canvas, div, px,
    relative,
};
use open_controller_core::i18n::{Text, fill};
use open_controller_core::number::NumberSetting;
use open_controller_core::{PadKey, PadView};
use std::time::{Duration, Instant};

const KNOB: f32 = 16.;
const BAR: f32 = 6.;
/// The shortest time between two values sent while dragging, as for the palette's colours.
const SEND_GAP: Duration = Duration::from_millis(100);
/// How long the bar stays where it was let go while the resident process takes the value in.
const SETTLE: Duration = Duration::from_millis(600);

/// The bar last moved, and where to.
pub struct Slide {
    key: PadKey,
    setting: &'static NumberSetting,
    side: usize,
    value: u16,
    /// What was sent last, and when.
    sent: Option<(u16, Instant)>,
    dragging: bool,
    moved: Instant,
}

impl Slide {
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    fn is(&self, key: PadKey, s: &NumberSetting, side: usize) -> bool {
        self.key == key && self.setting.id == s.id && self.side == side
    }
}

/// How far along the bar a value is, 0 to 1.
pub fn place(v: u16, (lo, hi): (u16, u16)) -> f32 {
    (f32::from(v.clamp(lo, hi)) - f32::from(lo)) / f32::from((hi - lo).max(1))
}

/// The value at a place on the bar.
fn value_at(x: f32, (lo, hi): (u16, u16)) -> u16 {
    lo + (x.clamp(0., 1.) * f32::from(hi - lo)).round() as u16
}

/// Where a key takes the value, `None` for a key that does nothing here.
pub fn stepped(key: &str, v: u16, (lo, hi): (u16, u16)) -> Option<u16> {
    let to = match key {
        "left" | "down" => v.saturating_sub(1),
        "right" | "up" => v.saturating_add(1),
        "pagedown" => v.saturating_sub(10),
        "pageup" => v.saturating_add(10),
        "home" => lo,
        "end" => hi,
        _ => return None,
    };
    Some(to.clamp(lo, hi))
}

impl MainView {
    fn slide_to(&mut self, key: PadKey, s: &'static NumberSetting, side: usize, v: u16, dragging: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        let sent = self.page.slide.as_ref().filter(|x| x.is(key, s, side)).and_then(|x| x.sent);
        self.page.slide = Some(Slide { key, setting: s, side, value: v, sent, dragging, moved: now });
        if !dragging || sent.is_none_or(|(_, at)| now.duration_since(at) >= SEND_GAP) {
            self.send_slide(cx);
        }
        cx.notify();
    }

    fn slide_release(&mut self, cx: &mut Context<Self>) {
        let Some(x) = self.page.slide.as_mut().filter(|x| x.dragging) else { return };
        (x.dragging, x.moved) = (false, Instant::now());
        self.send_slide(cx);
        cx.notify();
    }

    fn send_slide(&mut self, cx: &mut Context<Self>) {
        let Some(x) = self.page.slide.as_mut().filter(|x| x.sent.is_none_or(|(v, _)| v != x.value)) else { return };
        x.sent = Some((x.value, Instant::now()));
        let (key, s, side, v) = (x.key, x.setting, x.side, x.value);
        self.set_number(key, s, side, v, cx);
    }

    /// A number setting as a bar. Past `full`, when it has one, the bar turns yellow: more than
    /// what is usual.
    pub fn slider(
        &self,
        pad: &PadView,
        s: &'static NumberSetting,
        side: usize,
        full: Option<u16>,
        text: &'static Text,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let key = pad.key;
        let p = pad.profiles.active();
        let range = s.range(p, side);
        let v = match self.page.slide.as_ref().filter(|x| x.is(key, s, side)) {
            Some(x) if x.dragging || x.moved.elapsed() < SETTLE => x.value,
            _ => (s.get)(p, side),
        };
        let at = place(v, range);
        let color = if full.is_some_and(|f| v > f) { t.over } else { t.accent };
        let [line, filled, knob] = track(at, color, &t);
        let bar = div()
            .id((s.id, side))
            .relative()
            .flex_1()
            .min_w(px(120.))
            .max_w(px(420.))
            .h(px(28.))
            .rounded(px(radius::CHIP))
            .cursor_pointer()
            .reach(Role::Slider, (s.label)(text), &t)
            .aria_numeric_value(f64::from(v))
            .aria_min_numeric_value(f64::from(range.0))
            .aria_max_numeric_value(f64::from(range.1))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                if !e.keystroke.modifiers.modified()
                    && let Some(to) = stepped(&e.keystroke.key, v, range)
                {
                    cx.stop_propagation();
                    this.page.custom = None;
                    this.slide_to(key, s, side, to, false, cx);
                }
            }))
            .child(line)
            .child(filled)
            .when_some(full, |d, f| {
                d.child(div().absolute().top(px(5.)).left(relative(place(f, range))).w(px(2.)).h(px(18.)).rounded(px(1.)).bg(t.text3))
            })
            .child(knob)
            .child(catcher(
                cx.entity(),
                range,
                move |this, v, start, cx| {
                    if start {
                        this.page.custom = None;
                    }
                    this.slide_to(key, s, side, v, true, cx);
                },
                move |this| this.page.slide.as_ref().is_some_and(|x| x.dragging && x.is(key, s, side)),
                |this, cx| this.slide_release(cx),
            ));
        let open = self.page.custom.as_ref().filter(|c| c.is(s, side));
        let value = div()
            .id((s.id, 90 + side))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(64.))
            .h(px(30.))
            .rounded(px(radius::CHIP))
            .bg(t.control)
            .cursor_pointer()
            .hover(move |d| d.bg(t.layer_hover))
            .reach(Role::Button, text.custom_value, &t)
            .child(caption(s.with_unit(v, text), if full.is_some_and(|f| v > f) { t.caution } else { t.text }))
            .on_click(cx.listener(move |this, _, window, cx| this.open_custom(key, s, side, window, cx)));
        let hint = fill(&fill(text.custom_range, s.with_unit(range.0, text)), s.with_unit(range.1, text));
        setting((s.label)(text), "", (s.tip)(text), !s.advanced, &t)
            .child(div().flex().items_center().gap(px(16.)).pl(px(KNOB / 2.)).child(bar).child(match open {
                Some(c) => div().flex_none().w(px(64.)).child(c.field()).into_any_element(),
                None => value.into_any_element(),
            }))
            .when(open.is_some(), |d| d.child(caption(hint, t.text2)))
    }
}

/// What a bar looks like at a value: the line, what is filled of it and the knob.
pub fn track(at: f32, color: gpui::Hsla, t: &crate::theme::Theme) -> [Div; 3] {
    let line = |c| div().absolute().top(px((28. - BAR) / 2.)).left_0().h(px(BAR)).rounded(px(BAR / 2.)).bg(c);
    // Its middle is on the value, and a zero-wide box keeps it from being cut at the ends.
    let knob = div().absolute().top(px((28. - KNOB) / 2.)).left(relative(at)).w(px(0.)).child(
        div().absolute().left(px(-KNOB / 2.)).size(px(KNOB)).rounded_full().bg(color).border_2().border_color(gpui::white()).shadow_sm(),
    );
    [line(t.stroke_strong).w_full(), line(color).w(relative(at)), knob]
}

/// Takes the mouse over the bar: a press there starts a drag, which keeps going wherever the
/// pointer goes until the button is let go.
/// `to` takes each value, with `true` for the one that starts a drag.
pub fn catcher(
    view: Entity<MainView>,
    range: (u16, u16),
    to: impl Fn(&mut MainView, u16, bool, &mut Context<MainView>) + 'static,
    dragging: impl Fn(&MainView) -> bool + 'static,
    release: impl Fn(&mut MainView, &mut Context<MainView>) + 'static,
) -> impl IntoElement {
    let (to, release) = (std::rc::Rc::new(to), std::rc::Rc::new(release));
    let at = move |bounds: Bounds<Pixels>, x: Pixels| value_at((x - bounds.origin.x) / bounds.size.width, range);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let (down, set, let_go) = (view.clone(), to.clone(), release.clone());
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                    down.update(cx, |this, cx| set(this, at(bounds, e.position.x), true, cx));
                }
            });
            let moved = view.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                moved.update(cx, |this, cx| {
                    if !dragging(this) {
                        return;
                    }
                    // The button let go outside the window, where its release went unseen.
                    match e.pressed_button {
                        Some(MouseButton::Left) => to(this, at(bounds, e.position.x), false, cx),
                        _ => let_go(this, cx),
                    }
                });
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                    view.update(cx, |this, cx| release(this, cx));
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_has_its_place_on_the_bar() {
        for range in [(1, 100), (0, 150)] {
            for v in range.0..=range.1 {
                assert_eq!(value_at(place(v, range), range), v);
            }
            assert_eq!((value_at(-1., range), value_at(2., range)), range, "held to the ends");
        }
        assert_eq!(place(7, (7, 7)), 0., "a range of one value");
    }

    #[test]
    fn keys_move_it_within_its_range() {
        let r = (0, 150);
        assert_eq!(["left", "right", "pageup", "pagedown", "home", "end"].map(|k| stepped(k, 100, r).unwrap()), [99, 101, 110, 90, 0, 150]);
        assert_eq!((stepped("left", 0, r), stepped("pageup", 145, r), stepped("a", 5, r)), (Some(0), Some(150), None));
    }
}
