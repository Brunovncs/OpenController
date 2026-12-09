//! A controller's Sticks section: each stick's deadzone, anti-deadzone, full tilt and curve, one
//! set for both or one each, from a choice or typed in; a live picture of what games get;
//! measuring a stick to set its centre, deadzone and full tilt; and a stick as the d-pad.

use crate::numbers::{heading, setting};
use crate::theme::{Theme, radius};
use crate::ui::{MainView, PadId};
use crate::widgets::{self, Kind, button, caption, card, strong};
use gpui::{
    AnyElement, Bounds, Context, Div, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
};
use open_controller_core::i18n::{Text, fill};
use open_controller_core::mapping::{PadState, axis};
use open_controller_core::motion::{self, EDGE_SECTORS, Edge, Rest};
use open_controller_core::number;
use open_controller_core::profile::{DpadStick, Edit, Shape, Sticks};
use open_controller_core::{PadKey, PadView};
use std::f32::consts::PI;
use std::time::{Duration, Instant};

/// A share of a stick's travel in tenths of a percent, as a person reads it.
fn tenths(v: u16, text: &Text) -> String {
    format!("{}.{}", v / 10, v % 10).replace('.', text.decimal)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The sticks left alone, for where they rest.
    Rest,
    /// One of the sticks, by its place in `Measuring::sticks`, turned around its edge.
    Edge(usize),
    Done,
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Moved,
    Incomplete,
    NoInput,
}

const REST_TIME: Duration = Duration::from_secs(2);
/// After the circle fills, the turn goes on this long so each direction gets its farthest reach.
const EDGE_EXTRA: Duration = Duration::from_millis(1200);
const EDGE_TIMEOUT: Duration = Duration::from_secs(20);

/// Measuring a controller's sticks: where they rest, then how far each reaches.
pub struct Measuring {
    /// The controller measured, so another one that takes its key is not measured in its place.
    pub id: PadId,
    /// The sticks measured, `false` for the left one: both when they share their settings.
    sticks: Vec<bool>,
    step: Step,
    since: Instant,
    rest: [Vec<[i16; 2]>; 2],
    rests: [Option<Rest>; 2],
    edges: [Edge; 2],
    filled: Option<Instant>,
    /// The ticks that move it on, which end with it: a measurement started again never has two.
    ticker: Option<gpui::Task<()>>,
}

fn stick_of(input: &PadState, right: bool) -> [i16; 2] {
    if right { [input.axes[axis::RIGHT_X], input.axes[axis::RIGHT_Y]] } else { [input.axes[axis::LEFT_X], input.axes[axis::LEFT_Y]] }
}

impl Measuring {
    /// Takes in the controller's sticks as they are now.
    pub fn sample(&mut self, input: &PadState) {
        match self.step {
            Step::Rest => {
                for &right in &self.sticks {
                    self.rest[usize::from(right)].push(stick_of(input, right));
                }
            }
            Step::Edge(i) => {
                let right = self.sticks[i];
                let [x, y] = stick_of(input, right);
                let centre = self.rests[usize::from(right)].map_or([0, 0], |r| r.centre);
                self.edges[usize::from(right)].add(x, y, centre);
            }
            Step::Done | Step::Failed(_) => {}
        }
    }

    fn running(&self) -> bool {
        matches!(self.step, Step::Rest | Step::Edge(_))
    }

    /// Moves on when the time for a step is up; whether to keep ticking.
    fn tick(&mut self, now: Instant) -> bool {
        match self.step {
            Step::Rest if now >= self.since + REST_TIME => {
                for &right in &self.sticks {
                    let r = motion::measure_rest(&self.rest[usize::from(right)]);
                    if r.is_none() {
                        self.step = Step::Failed(Failure::Moved);
                        return false;
                    }
                    self.rests[usize::from(right)] = r;
                }
                self.step = Step::Edge(0);
                self.since = now;
            }
            Step::Edge(i) => {
                let edge = self.edges[usize::from(self.sticks[i])];
                if edge.covered() == EDGE_SECTORS {
                    let filled = *self.filled.get_or_insert(now);
                    if now >= filled + EDGE_EXTRA {
                        self.filled = None;
                        self.since = now;
                        self.step = if i + 1 < self.sticks.len() { Step::Edge(i + 1) } else { Step::Done };
                    }
                } else if now >= self.since + EDGE_TIMEOUT {
                    self.step = Step::Failed(if edge.covered() == 0 { Failure::NoInput } else { Failure::Incomplete });
                }
            }
            _ => {}
        }
        self.running()
    }

    /// The sticks' settings with what was measured: each stick's centre, and for the shape they
    /// use, the larger deadzone and the smaller full tilt the sticks measured need.
    fn apply(&self, s: Sticks) -> Sticks {
        let mut s = s;
        let mut deadzone = 0;
        let mut full_tilt = 100;
        for &right in &self.sticks {
            let i = usize::from(right);
            if let Some(r) = self.rests[i] {
                s.centre[i] = r.centre;
                deadzone = deadzone.max(r.deadzone);
            }
            if let Some(f) = self.edges[i].full_tilt() {
                full_tilt = full_tilt.min(f);
            }
        }
        let right = self.sticks[0];
        s.with_shape(right, Shape { deadzone, full_tilt, ..s.shape(right) })
    }
}

/// A circle as a path of short lines.
pub(crate) fn circle(b: &mut PathBuilder, c: Point<Pixels>, r: f32) {
    let n = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * 2. * PI;
        let p = c + point(px(a.cos() * r), px(a.sin() * r));
        if i == 0 { b.move_to(p) } else { b.line_to(p) }
    }
}

pub(crate) fn paint(b: PathBuilder, color: Hsla, window: &mut Window) {
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}

pub(crate) fn disc(c: Point<Pixels>, r: f32, color: Hsla, window: &mut Window) {
    let mut b = PathBuilder::fill();
    circle(&mut b, c, r);
    b.close();
    paint(b, color, window);
}

pub(crate) fn ring(c: Point<Pixels>, r: f32, width: f32, color: Hsla, window: &mut Window) {
    let mut b = PathBuilder::stroke(px(width));
    circle(&mut b, c, r);
    paint(b, color, window);
}

pub(crate) fn line(a: Point<Pixels>, z: Point<Pixels>, width: f32, color: Hsla, window: &mut Window) {
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(a);
    b.line_to(z);
    paint(b, color, window);
}

pub(crate) const PLOT: f32 = 168.;
pub(crate) const INSET: f32 = 14.;

/// A stick's travel from its centre, 0 to 1.
fn travel(at: [i16; 2], centre: [i16; 2]) -> f32 {
    ((f32::from(at[0]) - f32::from(centre[0])) / 32767.).hypot((f32::from(at[1]) - f32::from(centre[1])) / 32767.)
}

/// The curve of a shape, what games get for each distance the stick is pushed, with the sticks
/// using it as dots on it.
fn curve_plot(shape: Shape, dots: Vec<(f32, Hsla)>, t: &Theme) -> impl IntoElement {
    let t = *t;
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let side = PLOT - 2. * INSET;
            let o = bounds.origin + point(px(INSET), px(INSET));
            let at = |x: f32, y: f32| o + point(px(x.min(1.) * side), px((1. - y) * side));
            let dz = f32::from(shape.deadzone) / 100.;
            if dz > 0. {
                let mut b = PathBuilder::fill();
                b.move_to(at(0., 0.));
                b.line_to(at(dz, 0.));
                b.line_to(at(dz, 1.));
                b.line_to(at(0., 1.));
                b.close();
                paint(b, t.text3.opacity(0.18), window);
            }
            let mut frame = PathBuilder::stroke(px(1.));
            frame.move_to(at(0., 1.));
            frame.line_to(at(0., 0.));
            frame.line_to(at(1., 0.));
            paint(frame, t.stroke_strong, window);
            line(at(0., 0.), at(1., 1.), 1., t.stroke, window);
            if shape.full_tilt < 100 {
                let f = f32::from(shape.full_tilt) / 100.;
                line(at(f, 0.), at(f, 1.), 1., t.text3, window);
            }
            let mut b = PathBuilder::stroke(px(2.));
            let n = 96;
            for i in 0..=n {
                let x = i as f32 / n as f32;
                let p = at(x, motion::response(x, shape));
                if i == 0 { b.move_to(p) } else { b.line_to(p) }
            }
            paint(b, t.accent, window);
            for (x, color) in &dots {
                disc(at(*x, motion::response(*x, shape)), 4.5, *color, window);
            }
        },
    )
    .w(px(PLOT))
    .h(px(PLOT))
}

/// A stick seen from above: the ring where it is, the dot where games see it, its deadzone and
/// full tilt, and while it is measured, the directions its edge was reached in.
fn stick_view(at: [i16; 2], shape: Shape, centre: [i16; 2], reached: Option<Edge>, t: &Theme) -> impl IntoElement {
    let t = *t;
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let r = PLOT / 2. - INSET;
            let c = bounds.origin + point(px(PLOT / 2.), px(PLOT / 2.));
            let pos = |v: [f32; 2]| {
                let len = v[0].hypot(v[1]);
                let k = if len > 1.08 { 1.08 / len } else { 1. };
                c + point(px(v[0] * k * r), px(v[1] * k * r))
            };
            disc(c, r, t.control, window);
            ring(c, r, 1., t.stroke_strong, window);
            if shape.deadzone > 0 {
                disc(c, f32::from(shape.deadzone) / 100. * r, t.text3.opacity(0.25), window);
            }
            if shape.full_tilt < 100 {
                ring(c, f32::from(shape.full_tilt) / 100. * r, 1., t.text3, window);
            }
            line(c - point(px(5.), px(0.)), c + point(px(5.), px(0.)), 1., t.stroke_strong, window);
            line(c - point(px(0.), px(5.)), c + point(px(0.), px(5.)), 1., t.stroke_strong, window);
            if let Some(e) = reached {
                for i in 0..EDGE_SECTORS {
                    let a0 = i as f32 / EDGE_SECTORS as f32 * 2. * PI - PI;
                    let a1 = a0 + 2. * PI / EDGE_SECTORS as f32 * 0.85;
                    let mut b = PathBuilder::stroke(px(5.));
                    for k in 0..=6 {
                        let a = a0 + (a1 - a0) * k as f32 / 6.;
                        let p = c + point(px(a.cos() * (r + 1.)), px(a.sin() * (r + 1.)));
                        if k == 0 { b.move_to(p) } else { b.line_to(p) }
                    }
                    paint(b, if e.sector(i) { t.accent } else { t.stroke_strong }, window);
                }
            }
            let raw = [f32::from(at[0]) / 32767., f32::from(at[1]) / 32767.];
            let (x, y) = motion::shape_stick(at[0], at[1], shape, centre);
            let out = [f32::from(x) / 32767., f32::from(y) / 32767.];
            ring(pos(raw), 7., 1.5, t.text2, window);
            disc(pos(out), 5., t.accent, window);
        },
    )
    .w(px(PLOT))
    .h(px(PLOT))
}

impl MainView {
    fn start_measure(&mut self, key: PadKey, sticks: Vec<bool>, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.custom.is_some() {
            self.close_custom(window, cx);
        }
        let pad = self.pad(key, cx);
        let mut m = Measuring {
            id: PadId { key, store: pad.as_ref().and_then(|p| p.store.clone()) },
            sticks,
            step: Step::Rest,
            since: Instant::now(),
            rest: [Vec::new(), Vec::new()],
            rests: [None; 2],
            edges: [Edge::default(); 2],
            filled: None,
            ticker: None,
        };
        if let Some(pad) = pad {
            m.sample(&pad.input);
        }
        self.page.measuring = Some(m);
        cx.notify();
        // Snapshots come as the sticks move; these ticks also catch a stick held still.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let going = this.update(cx, |this, cx| this.measure_tick(key, cx)).unwrap_or(false);
                if !going {
                    break;
                }
            }
        });
        if let Some(m) = self.page.measuring.as_mut() {
            m.ticker = Some(ticker);
        }
    }

    fn measure_tick(&mut self, key: PadKey, cx: &mut Context<Self>) -> bool {
        let snap = self.model.read(cx).snapshot.clone();
        let Some(m) = self.page.measuring.as_mut().filter(|m| m.id.key == key && m.running()) else { return false };
        let pad = m.id.find(&snap);
        if let Some(p) = pad {
            m.sample(&p.input);
        }
        let going = m.tick(Instant::now());
        if m.step == Step::Done
            && let Some(p) = pad
        {
            let s = m.apply(p.profiles.active().sticks);
            self.edit_now(key, Edit::Sticks(s), cx);
        }
        cx.notify();
        going
    }

    /// Measuring: what to do now, what came out, and the buttons to start, stop or go again.
    fn measure_block(&self, pad: &PadView, sticks: Vec<bool>, text: &'static Text, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let key = pad.key;
        let m = self.page.measuring.as_ref().filter(|m| m.id.key == key);
        let mut lines: Vec<(SharedString, Hsla)> = Vec::new();
        match m.map(|m| m.step) {
            Some(Step::Rest) => {
                let both = m.is_some_and(|m| m.sticks.len() == 2);
                lines.push(((if both { text.measure_rest_both } else { text.measure_rest_one }).into(), t.text));
            }
            Some(Step::Edge(i)) => {
                let right = m.is_some_and(|m| m.sticks[i]);
                lines.push(((if right { text.measure_edge_right } else { text.measure_edge_left }).into(), t.text));
            }
            Some(Step::Done) => {
                if let Some(m) = m {
                    for &right in &m.sticks {
                        let i = usize::from(right);
                        let (Some(r), Some(least)) = (m.rests[i], m.edges[i].least()) else { continue };
                        let off = (travel(r.centre, [0, 0]) * 1000.).round() as u16;
                        let name = if right { text.stick_right } else { text.stick_left };
                        let line = fill(
                            &fill(&fill(&fill(text.measure_result, name), tenths(off, text)), tenths(r.wander, text)),
                            tenths(least.min(1000), text),
                        );
                        lines.push((line.into(), t.text));
                    }
                }
                lines.push((text.measure_applied.into(), t.success));
            }
            Some(Step::Failed(f)) => {
                let why = match f {
                    Failure::Moved => text.measure_moved,
                    Failure::Incomplete => text.measure_incomplete,
                    Failure::NoInput => text.measure_no_input,
                };
                lines.push((why.into(), t.caution));
            }
            None => {}
        }
        let running = m.is_some_and(Measuring::running);
        let title = if sticks.len() == 2 { text.measure_both } else { text.measure };
        let action = if running {
            button("measure-cancel", text.measure_cancel, Kind::Standard, &t).on_click(cx.listener(|this, _, _, cx| {
                this.page.measuring = None;
                cx.notify();
            }))
        } else {
            let label = if m.is_some() { text.measure_again } else { text.measure_start };
            button("measure", label, Kind::Standard, &t)
                .on_click(cx.listener(move |this, _, window, cx| this.start_measure(key, sticks.clone(), window, cx)))
        };
        setting(title, "", text.measure_desc, false, &t)
            .children(lines.into_iter().map(|(l, color)| caption(l, color)))
            .child(div().flex().child(action))
    }

    pub fn sticks_section(&self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let key = pad.key;
        let s = pad.profiles.active().sticks;
        let shared = s.right.is_none();
        let right = !shared && self.page.stick_right;
        let shape = s.shape(right);
        // The sticks these settings are for.
        let sticks: Vec<bool> = if shared { vec![false, true] } else { vec![right] };

        let same = self.toggle(
            "sticks-same",
            (text.sticks_same, text.sticks_same_desc),
            shared,
            Edit::Sticks(Sticks { right: if shared { Some(s.left) } else { None }, ..s }),
            key,
            cx,
        );
        let which = (!shared).then(|| {
            let choice = widgets::segmented(
                "sticks-which",
                vec![(false, text.stick_left.into()), (true, text.stick_right.into())],
                right,
                &t,
                cx,
                |this, v, cx| {
                    this.page.stick_right = v;
                    this.page.custom = None;
                    cx.notify();
                },
            );
            div().flex().flex_col().gap(px(8.)).child(strong(text.sticks_editing, t.text)).child(choice)
        });

        // What games get, live, for the sticks these settings are for.
        let measuring = self.page.measuring.as_ref().filter(|m| m.id.key == key);
        let edge_of = |r: bool| match measuring.map(|m| (m.step, m)) {
            Some((Step::Edge(i), m)) if m.sticks[i] == r => Some(m.edges[usize::from(r)]),
            _ => None,
        };
        let dots = sticks.iter().map(|&r| (travel(stick_of(&pad.input, r), s.centre[usize::from(r)]), t.accent)).collect();
        let mut views = div().flex().flex_wrap().gap(px(12.)).child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(div().rounded(px(radius::CONTROL)).bg(t.control).child(curve_plot(shape, dots, &t)))
                .child(caption(text.curve, t.text2)),
        );
        for &r in &sticks {
            let name = if r { text.stick_right } else { text.stick_left };
            views = views.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(stick_view(stick_of(&pad.input, r), s.shape(r), s.centre[usize::from(r)], edge_of(r), &t))
                    .child(caption(name, t.text2)),
            );
        }
        let preview = div().flex().flex_col().gap(px(8.)).child(views).child(caption(text.sticks_preview_desc, t.text2));

        let off = sticks.iter().map(|&r| travel(s.centre[usize::from(r)], [0, 0])).fold(0., f32::max);
        let centre_note = (off > 0.).then(|| {
            let pct = tenths((off * 1000.).round() as u16, text);
            let cleared = sticks.iter().fold(s, |mut s, &r| {
                s.centre[usize::from(r)] = [0, 0];
                s
            });
            div().flex().items_center().gap(px(12.)).child(caption(fill(text.centre_corrected, pct), t.text2)).child(
                button("centre-reset", text.centre_reset, Kind::Subtle, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_now(key, Edit::Sticks(cleared), cx))),
            )
        });

        let rows: Vec<Div> = number::STICKS.iter().map(|&n| self.number(pad, n, usize::from(right), text, cx)).collect();

        let dpad = widgets::segmented_marked(
            "dpad-stick",
            vec![(DpadStick::Off, text.off.into()), (DpadStick::Left, text.stick_left.into()), (DpadStick::Right, text.stick_right.into())],
            s.dpad,
            Some(DpadStick::Off),
            &t,
            cx,
            move |this, v, cx| this.edit_now(key, Edit::Sticks(Sticks { dpad: v, ..s }), cx),
        );
        let reset = (number::reset::sticks(s) != s).then(|| Edit::Sticks(number::reset::sticks(s)));
        let main = card(&t)
            .flex()
            .flex_col()
            .gap(px(20.))
            .p(px(20.))
            .max_w(px(760.))
            .child(heading(text.nav_sticks, "", None, self.reset_link("sticks-reset", key, reset, cx), text, &t))
            .child(same)
            .children(which)
            .child(preview)
            .child(self.measure_block(pad, sticks, text, cx))
            .children(centre_note)
            .children(rows)
            .child(setting(text.dpad_stick, "", text.dpad_stick_desc, false, &t).child(dpad));
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(main)
            .children(self.wheel_card(pad, text, cx))
            .children(self.flick_card(pad, text, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::i18n::{EN, PT};

    #[test]
    fn shares_as_people_write_them() {
        assert_eq!(tenths(34, &PT), "3,4");
        assert_eq!(tenths(1000, &EN), "100.0");
    }

    fn input(left: [i16; 2], right: [i16; 2]) -> PadState {
        let mut s = PadState::default();
        s.axes[axis::LEFT_X] = left[0];
        s.axes[axis::LEFT_Y] = left[1];
        s.axes[axis::RIGHT_X] = right[0];
        s.axes[axis::RIGHT_Y] = right[1];
        s
    }

    fn measuring(sticks: Vec<bool>) -> (Measuring, Instant) {
        let now = Instant::now();
        let m = Measuring {
            id: PadId { key: PadKey::Slot(1), store: None },
            sticks,
            step: Step::Rest,
            since: now,
            rest: [Vec::new(), Vec::new()],
            rests: [None; 2],
            edges: [Edge::default(); 2],
            filled: None,
            ticker: None,
        };
        (m, now)
    }

    /// Rolls a stick once around at `reach` of its travel from `centre`.
    fn roll(m: &mut Measuring, right: bool, reach: f32, centre: [i16; 2]) {
        for i in 0..64 {
            let a = i as f32 / 64. * 2. * PI;
            let at = [
                ((a.cos() * reach * 32767.) as i16).saturating_add(centre[0]),
                ((a.sin() * reach * 32767.) as i16).saturating_add(centre[1]),
            ];
            m.sample(&if right { input([0, 0], at) } else { input(at, [0, 0]) });
        }
    }

    #[test]
    fn measuring_both_sticks_sets_what_both_need() {
        let (mut m, t0) = measuring(vec![false, true]);
        for _ in 0..10 {
            m.sample(&input([1500, -800], [0, 300]));
        }
        assert!(m.tick(t0 + REST_TIME));
        assert_eq!(m.step, Step::Edge(0));
        roll(&mut m, false, 0.905, [1500, -800]);
        let t1 = t0 + REST_TIME + Duration::from_secs(1);
        assert!(m.tick(t1) && m.step == Step::Edge(0), "the turn goes on a moment once the circle fills");
        assert!(m.tick(t1 + EDGE_EXTRA) && m.step == Step::Edge(1));
        roll(&mut m, true, 1., [0, 300]);
        m.tick(t1 + EDGE_EXTRA * 2);
        assert!(!m.tick(t1 + EDGE_EXTRA * 3) && m.step == Step::Done);
        let s = m.apply(Sticks { left: Shape { curve: 150, ..Shape::default() }, ..Sticks::default() });
        assert_eq!(s.centre, [[1500, -800], [0, 300]]);
        assert_eq!(s.right, None, "still one shape for both");
        assert_eq!(s.left, Shape { deadzone: 2, full_tilt: 89, curve: 150, ..Shape::default() }, "the shorter reach of the two");
    }

    #[test]
    fn measuring_one_stick_leaves_the_other() {
        let (mut m, t0) = measuring(vec![true]);
        m.sample(&input([9000, 9000], [0, 0]));
        m.tick(t0 + REST_TIME);
        roll(&mut m, true, 1., [0, 0]);
        m.tick(t0 + REST_TIME);
        m.tick(t0 + REST_TIME + EDGE_EXTRA);
        assert_eq!(m.step, Step::Done, "the left stick held over does not matter");
        let other = Shape { deadzone: 9, ..Shape::default() };
        let s = m.apply(Sticks { left: other, right: Some(Shape::default()), centre: [[100, 100], [0, 0]], ..Sticks::default() });
        assert_eq!((s.left, s.centre[0]), (other, [100, 100]));
        assert_eq!(s.right, Some(Shape { deadzone: 2, ..Shape::default() }));
    }

    #[test]
    fn a_measurement_that_goes_wrong_says_why() {
        let (mut m, t0) = measuring(vec![false]);
        m.sample(&input([0, 0], [0, 0]));
        m.sample(&input([12000, 0], [0, 0]));
        assert!(!m.tick(t0 + REST_TIME));
        assert_eq!(m.step, Step::Failed(Failure::Moved));
        let (mut m, t0) = measuring(vec![false]);
        m.sample(&input([0, 0], [0, 0]));
        m.tick(t0 + REST_TIME);
        assert!(!m.tick(t0 + REST_TIME + EDGE_TIMEOUT));
        assert_eq!(m.step, Step::Failed(Failure::NoInput));
        let (mut m, t0) = measuring(vec![false]);
        m.sample(&input([0, 0], [0, 0]));
        m.tick(t0 + REST_TIME);
        m.sample(&input([32767, 0], [0, 0]));
        m.tick(t0 + REST_TIME + EDGE_TIMEOUT);
        assert_eq!(m.step, Step::Failed(Failure::Incomplete));
    }
}
