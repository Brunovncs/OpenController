//! Any colour for the light bar, opened from the swatches: a square of saturation and brightness
//! over a bar of hues, both dragged with the mouse, the light following as it moves.

use crate::theme::{Theme, radius};
use crate::ui::MainView;
use gpui::{
    AnyElement, Bounds, Context, DispatchPhase, Entity, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Styled, canvas, div, linear_color_stop, linear_gradient, px, rgb,
};
use open_controller_core::PadKey;
use open_controller_core::profile::{Edit, Light};
use std::time::{Duration, Instant};

const WIDTH: f32 = 232.;
const HEIGHT: f32 = 140.;
const BAR: f32 = 14.;
const KNOB: f32 = 14.;
/// The shortest time between two colours sent while dragging: each one has the resident process
/// write the light to the controller and send every controller back, too much at the mouse's
/// rate.
const SEND_GAP: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Square,
    Hue,
}

pub struct Palette {
    key: PadKey,
    /// Hue, saturation and brightness, each from 0 to 1. Kept apart from the colour, so the hue
    /// stays where it was put while the brightness is at nothing.
    hsv: [f32; 3],
    drag: Option<Part>,
    sent: Option<Instant>,
    /// What was picked and not sent yet.
    pending: Option<[u8; 3]>,
}

pub fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let h6 = h.rem_euclid(1.) * 6.;
    let f = h6 - h6.floor();
    let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
    let (r, g, b) = match h6 as u8 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r, g, b].map(|c| (c * 255.).round().clamp(0., 255.) as u8)
}

pub fn rgb_to_hsv(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.);
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    let h = if range == 0. {
        0.
    } else if max == r {
        ((g - b) / range).rem_euclid(6.) / 6.
    } else if max == g {
        ((b - r) / range + 2.) / 6.
    } else {
        ((r - g) / range + 4.) / 6.
    };
    [h, if max == 0. { 0. } else { range / max }, max]
}

impl Palette {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

fn color([r, g, b]: [u8; 3]) -> Hsla {
    rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
}

impl MainView {
    pub fn palette_open(&self, key: PadKey) -> bool {
        self.page.palette.as_ref().is_some_and(|p| p.key == key)
    }

    pub fn toggle_palette(&mut self, key: PadKey, current: [u8; 3], cx: &mut Context<Self>) {
        self.page.palette =
            (!self.palette_open(key)).then(|| Palette { key, hsv: rgb_to_hsv(current), drag: None, sent: None, pending: None });
        cx.notify();
    }

    /// Follows a colour picked elsewhere (a swatch, the code typed), unless it is the one the
    /// palette shows, which its hue and saturation could not be told back from.
    pub fn follow_palette(&mut self, key: PadKey, current: [u8; 3]) {
        if let Some(p) = self.page.palette.as_mut().filter(|p| p.key == key && p.drag.is_none() && p.pending.is_none())
            && hsv_to_rgb(p.hsv) != current
        {
            p.hsv = rgb_to_hsv(current);
        }
    }

    fn palette_at(&mut self, part: Part, bounds: Bounds<Pixels>, at: Point<Pixels>, start: bool, cx: &mut Context<Self>) {
        let Some(p) = self.page.palette.as_mut() else { return };
        if start {
            p.drag = Some(part);
        } else if p.drag != Some(part) {
            return;
        }
        let x = ((at.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.);
        let y = ((at.y - bounds.origin.y) / bounds.size.height).clamp(0., 1.);
        match part {
            Part::Square => (p.hsv[1], p.hsv[2]) = (x, 1. - y),
            Part::Hue => p.hsv[0] = x.min(0.999),
        }
        p.pending = Some(hsv_to_rgb(p.hsv));
        if p.sent.is_none_or(|s| s.elapsed() >= SEND_GAP) {
            self.send_palette(cx);
        }
        cx.notify();
    }

    fn palette_release(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.page.palette.as_mut().filter(|p| p.drag.is_some()) else { return };
        p.drag = None;
        self.send_palette(cx);
    }

    fn send_palette(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.page.palette.as_mut() else { return };
        let Some(rgb) = p.pending.take() else { return };
        p.sent = Some(Instant::now());
        let key = p.key;
        self.edit_now(key, Edit::Light(Light::Color(rgb)), cx);
    }

    pub fn palette_view(&self, key: PadKey, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.page.palette.as_ref().filter(|p| p.key == key)?;
        let view = cx.entity();
        let [h, s, v] = p.hsv;
        let knob = |c: Hsla| div().absolute().size(px(KNOB)).rounded_full().border_2().border_color(gpui::white()).bg(c).shadow_sm();
        let square = div()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .rounded(px(radius::CONTROL))
            .bg(color(hsv_to_rgb([h, 1., 1.])))
            .child(div().absolute().top_0().left_0().size_full().rounded(px(radius::CONTROL)).bg(linear_gradient(
                90.,
                linear_color_stop(gpui::white(), 0.),
                linear_color_stop(gpui::white().opacity(0.), 1.),
            )))
            .child(div().absolute().top_0().left_0().size_full().rounded(px(radius::CONTROL)).bg(linear_gradient(
                180.,
                linear_color_stop(gpui::black().opacity(0.), 0.),
                linear_color_stop(gpui::black(), 1.),
            )))
            .child(knob(color(hsv_to_rgb(p.hsv))).left(px(s * WIDTH - KNOB / 2.)).top(px((1. - v) * HEIGHT - KNOB / 2.)))
            .child(catcher(view.clone(), Part::Square));
        let mut hues = div().flex().size_full().rounded(px(BAR / 2.)).overflow_hidden();
        for i in 0..6 {
            let (from, to) = (hsv_to_rgb([i as f32 / 6., 1., 1.]), hsv_to_rgb([(i + 1) as f32 / 6., 1., 1.]));
            hues = hues.child(div().flex_1().h_full().bg(linear_gradient(
                90.,
                linear_color_stop(color(from), 0.),
                linear_color_stop(color(to), 1.),
            )));
        }
        let bar = div()
            .relative()
            .w(px(WIDTH))
            .h(px(BAR))
            .child(hues)
            .child(knob(color(hsv_to_rgb([h, 1., 1.]))).left(px(h * WIDTH - KNOB / 2.)).top(px((BAR - KNOB) / 2.)))
            .child(catcher(view, Part::Hue));
        Some(
            div()
                .flex()
                .flex_col()
                .self_start()
                .gap(px(12.))
                .p(px(12.))
                .rounded(px(radius::CARD))
                .bg(t.control)
                .child(square)
                .child(bar)
                .into_any_element(),
        )
    }
}

/// Takes the mouse over a part of the palette: a press there starts a drag, which keeps going
/// wherever the pointer goes until the button is let go.
fn catcher(view: Entity<MainView>, part: Part) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let down = view.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && bounds.contains(&e.position) {
                    down.update(cx, |this, cx| this.palette_at(part, bounds, e.position, true, cx));
                }
            });
            let moved = view.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                // The button let go outside the window, where its release went unseen.
                moved.update(cx, |this, cx| match e.pressed_button {
                    Some(MouseButton::Left) => this.palette_at(part, bounds, e.position, false, cx),
                    _ => this.palette_release(cx),
                });
            });
            let up = view;
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                    up.update(cx, |this, cx| this.palette_release(cx));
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
    fn colours_survive_the_round_trip() {
        for c in [[0, 255, 170], [255, 0, 0], [12, 34, 56], [255, 255, 255], [0, 0, 0], [128, 64, 200]] {
            assert_eq!(hsv_to_rgb(rgb_to_hsv(c)), c);
        }
        assert_eq!(hsv_to_rgb([0., 1., 1.]), [255, 0, 0]);
        assert_eq!(hsv_to_rgb([1. / 3., 1., 1.]), [0, 255, 0]);
        assert_eq!(hsv_to_rgb([0.5, 0., 1.]), [255, 255, 255]);
    }
}
