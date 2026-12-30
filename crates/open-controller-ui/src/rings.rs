//! The lights round an 8BitDo Ultimate 2 Wireless's sticks: what they do, ready-made themes, a
//! brush for light by light, brightness. They are kept in the controller rather than in a profile
//! (see `open_controller_core::rings`).

use crate::palette::hsv_to_rgb;
use crate::slider;
use crate::theme::{Theme, icon as glyph, radius};
use crate::ui::MainView;
use crate::widgets::{Reach, caption, card, icon, icon_button, info_tip, segmented, toggled, with_tip};
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Context, Div, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseMoveEvent, ParentElement, PathBuilder, Role, StatefulInteractiveElement, Styled, canvas, div, point, px, rgb,
};
use open_controller_core::i18n::Text;
use open_controller_core::ipc::ToTray;
use open_controller_core::mapping::axis;
use open_controller_core::rings::{BRIGHTNESS, Effect, Lights, PER_STICK, Rings, SPEEDS, spot, spot_at};
use open_controller_core::{PadKey, PadView};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::time::{Duration, Instant};

type Rgb = [u8; 3];
/// The colours of both sticks' lights.
type Ring = [Rgb; PER_STICK * 2];

const RING: f32 = 172.;
const LED: f32 = 24.;
/// How thick the band of light is.
const BAND: f32 = 15.;
const THUMB: f32 = 46.;
/// The shortest time between two values sent while a bar is dragged.
const SEND_GAP: Duration = Duration::from_millis(100);
/// How long what was set here is shown while the resident process takes it in.
const SETTLE: Duration = Duration::from_secs(1);

/// Which lights take the colour picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    All,
    Stick(usize),
    /// Those the brush goes over.
    Brush,
}

impl Pick {
    fn has(self, led: usize) -> bool {
        match self {
            Pick::All => true,
            Pick::Stick(s) => led / PER_STICK == s,
            Pick::Brush => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    Brightness,
    Speed,
}

/// The lights as last set here: the colours at full strength, which a low brightness would lose.
#[derive(Clone, Copy)]
struct Set {
    full: Lights,
    percent: u8,
    /// What was sent last, and when.
    sent: Lights,
    at: Instant,
}

/// How many changes can be undone, and how close together they count as one: a stroke of the
/// brush, a bar dragged.
const UNDOS: usize = 50;
const ONE_CHANGE: Duration = Duration::from_millis(400);

/// How the colours of the reactive effect and of the fire came to be. They follow the ring's, but
/// for those picked by hand: these stay until a theme takes their place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tuned {
    /// The ring they go with.
    ring: [Option<Ring>; 2],
    by_hand: [[bool; 2]; 2],
}

/// What Undo takes back.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Change(Lights, u8, Tuned),
    /// A theme deleted.
    Forgot(Lights),
}

/// What of the lights is being changed.
#[derive(Default)]
pub struct Editing {
    /// The controller all this is about and its own profile in use.
    own: Option<(PadKey, u8)>,
    /// The steps to undo, oldest first, and when the last change was made.
    undo: Vec<Step>,
    changed: Option<Instant>,
    tuned: Tuned,
    /// The same for the profiles not in use.
    others: HashMap<(PadKey, u8), Tuned>,
    pick: Pick,
    /// Whether an effect's second colour takes the one picked.
    second: bool,
    brush: Option<Rgb>,
    drag: Option<Bar>,
    set: Option<Set>,
}

impl Editing {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// For another page, or the same one again: a bar is let go of.
    pub fn carried(&mut self) -> Editing {
        Editing { drag: None, ..std::mem::take(self) }
    }

    /// The lights that a colour or a theme is for.
    fn scope(&self, l: &Lights) -> Pick {
        if l.effect == Effect::Fixed { self.pick } else { Pick::All }
    }

    /// Another set's lights are another matter: nothing done to these is undone on those.
    fn about(&mut self, own: (PadKey, u8)) {
        if self.own != Some(own) {
            if let Some(old) = self.own.replace(own) {
                self.others.insert(old, self.tuned);
            }
            self.tuned = self.others.remove(&own).unwrap_or_default();
            self.undo.clear();
            (self.changed, self.drag, self.set) = (None, None, None);
        }
    }

    fn step(&mut self, step: Step) {
        if self.undo.len() == UNDOS {
            self.undo.remove(0);
        }
        self.undo.push(step);
    }

    /// Keeps the lights as they were before a change.
    fn keep(&mut self, before: (Lights, u8, Tuned)) {
        let now = Instant::now();
        if self.changed.is_none_or(|at| now - at > ONE_CHANGE) {
            self.step(Step::Change(before.0, before.1, before.2));
        }
        self.changed = Some(now);
    }

    /// The colours at full strength and their brightness.
    fn now(&self, lights: Lights) -> (Lights, u8) {
        match &self.set {
            Some(s) if s.sent == lights || s.at.elapsed() < SETTLE || self.dragging() => (s.full, s.percent),
            _ => lights.vivid(),
        }
    }
}

/// Colours that go well together: round the ring, and as an effect's two.
struct Look {
    round: &'static [Rgb],
    two: [Rgb; 2],
}

/// In the order of `ring_themes`.
const LOOKS: [Look; 8] = [
    Look {
        round: &[[255, 0, 0], [255, 220, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]],
        two: [[255, 0, 200], [0, 170, 255]],
    },
    Look { round: &[[255, 60, 0], [255, 0, 90], [120, 0, 255], [255, 0, 90]], two: [[255, 90, 0], [150, 0, 200]] },
    Look { round: &[[0, 40, 255], [0, 200, 255], [0, 255, 200], [0, 200, 255]], two: [[0, 255, 200], [0, 40, 255]] },
    Look { round: &[[0, 255, 120], [0, 200, 255], [140, 0, 255], [0, 200, 255]], two: [[140, 0, 255], [0, 255, 120]] },
    Look { round: &[[255, 40, 160], [255, 170, 220], [90, 200, 255], [255, 170, 220]], two: [[90, 200, 255], [255, 40, 160]] },
    Look { round: &[[255, 0, 0], [255, 70, 0], [255, 190, 0], [255, 70, 0]], two: [[255, 190, 0], [255, 0, 0]] },
    Look { round: &[[0, 160, 30], [90, 255, 0], [200, 255, 0], [90, 255, 0]], two: [[200, 255, 0], [0, 160, 30]] },
    Look { round: &[[255, 255, 255], [120, 210, 255], [0, 110, 255], [120, 210, 255]], two: [[255, 255, 255], [0, 140, 255]] },
];

/// A ring's lights blended through `stops` and back to the first.
fn blend(stops: &[Rgb]) -> [Rgb; PER_STICK] {
    std::array::from_fn(|i| {
        let at = i as f32 * stops.len() as f32 / PER_STICK as f32;
        let (a, b) = (stops[at as usize], stops[(at as usize + 1) % stops.len()]);
        std::array::from_fn(|c| (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * at.fract()).round() as u8)
    })
}

/// Gives every effect a look, so it stays when another is picked: or one stick alone its ring,
/// while that is the one picked.
fn dress(l: &mut Lights, tuned: &mut Tuned, pick: Pick, round: &[Rgb], two: [Rgb; 2]) {
    let ring = blend(round);
    let one = matches!(pick, Pick::Stick(_));
    l.fixed.iter_mut().enumerate().filter(|(i, _)| !one || pick.has(*i)).for_each(|(i, c)| *c = ring[i % PER_STICK]);
    if !one {
        (l.reactive, l.fire) = (two, two);
        *tuned = Tuned { ring: [Some(l.fixed); 2], ..Tuned::default() };
    }
}

/// Gives every effect the colours of a theme of one's own, made in any of them. The effect in use
/// stays.
fn wear(l: &mut Lights, tuned: &mut Tuned, pick: Pick, theme: &Lights) {
    let two = match theme.effect {
        Effect::Reactive => theme.reactive,
        Effect::Fire => {
            l.fire_speed = theme.fire_speed;
            theme.fire
        }
        Effect::Fixed | Effect::Off => {
            let one = matches!(pick, Pick::Stick(_));
            (0..l.fixed.len()).filter(|i| !one || pick.has(*i)).for_each(|i| l.fixed[i] = theme.fixed[i]);
            if !one {
                (l.reactive, l.fire) = ([[0; 3]; 2], [[0; 3]; 2]);
                *tuned = Tuned::default();
                [Effect::Reactive, Effect::Fire].into_iter().for_each(|e| match_ring(l, tuned, e));
            }
            return;
        }
    };
    dress(l, tuned, pick, &[two[1], two[0]], two);
}

/// How far apart two colours are, up to 765.
fn apart(a: Rgb, b: Rgb) -> u16 {
    (0..3).map(|i| u16::from(a[i].abs_diff(b[i]))).sum()
}

/// From here on two colours are told apart at a glance.
const DISTINCT: u16 = 150;

/// The colour most of a ring has, and the one of its others furthest from it. `None` for a dark
/// ring, and for the other of a ring in one colour.
fn main_colors(ring: &Ring) -> Option<(Rgb, Option<Rgb>)> {
    let lit = || ring.iter().copied().filter(|c| *c != [0; 3]);
    let like = |c: Rgb| lit().filter(|o| apart(c, *o) < DISTINCT).count();
    // The first of those with as many.
    let main = lit().rev().max_by_key(|c| like(*c))?;
    let other = lit().max_by_key(|c| apart(main, *c)).filter(|c| apart(main, *c) >= DISTINCT);
    Some((main, other))
}

/// Where an effect of two colours has its place in [`Tuned`].
fn place(e: Effect) -> Option<usize> {
    match e {
        Effect::Reactive => Some(0),
        Effect::Fire => Some(1),
        Effect::Fixed | Effect::Off => None,
    }
}

/// Gives an effect of two colours those of the ring, which the controller cannot play it over.
/// The ones picked by hand stay.
fn match_ring(l: &mut Lights, tuned: &mut Tuned, to: Effect) {
    let Some(i) = place(to) else { return };
    if tuned.ring[i] == Some(l.fixed) {
        return;
    }
    tuned.ring[i] = Some(l.fixed);
    let Some((main, other)) = main_colors(&l.fixed) else { return };
    let two = if to == Effect::Fire { &mut l.fire } else { &mut l.reactive };
    let [front, back] = tuned.by_hand[i];
    // As it was left: the rest of it is the ring's already.
    if !back && apart(two[1], main) < 12 && apart(two[0], two[1]) >= DISTINCT {
        return;
    }
    if !back {
        two[1] = main;
    }
    if !front {
        let lit = Some(two[0]).filter(|c| *c != [0; 3]);
        let from = [other, Some(main), lit, Some([255; 3]), Some([255, 0, 90])];
        let distinct = from.into_iter().flatten().find(|c| apart(*c, two[1]) >= DISTINCT);
        two[0] = distinct.unwrap_or([255; 3]);
        // A flame in the ring's one colour, over the same one dark.
        if to == Effect::Fire && other.is_none() && !back {
            *two = [main, main.map(|v| v / 5)];
        }
    }
}

/// Changes the effect; the ring stays as it was for when it is back.
fn switch(tuned: &mut Tuned, l: &mut Lights, to: Effect) {
    if let Some(i) = place(l.effect) {
        tuned.ring[i] = Some(l.fixed);
    }
    match_ring(l, tuned, to);
    l.effect = to;
}

fn paint(l: &mut Lights, pick: Pick, second: bool, c: Rgb) {
    match l.effect {
        Effect::Fixed => l.fixed.iter_mut().enumerate().filter(|(i, _)| pick.has(*i)).for_each(|(_, x)| *x = c),
        Effect::Reactive => l.reactive[usize::from(second)] = c,
        Effect::Fire => l.fire[usize::from(second)] = c,
        Effect::Off => {}
    }
}

/// The colour of the lights picked; `None` when they have more than one.
fn current(l: &Lights, e: &Editing) -> Option<Rgb> {
    match l.effect {
        Effect::Fixed if e.pick == Pick::Brush => e.brush,
        Effect::Fixed => {
            let mut picked = l.fixed.iter().enumerate().filter(|(i, _)| e.pick.has(*i)).map(|(_, c)| *c);
            let first = picked.next()?;
            picked.all(|c| c == first).then_some(first)
        }
        Effect::Reactive => Some(l.reactive[usize::from(e.second)]),
        Effect::Fire => Some(l.fire[usize::from(e.second)]),
        Effect::Off => None,
    }
}

/// Each light's colour goes to the next one, clockwise.
fn turn(l: &mut Lights) {
    l.fixed.chunks_mut(PER_STICK).for_each(|ring| ring.rotate_right(1));
}

/// The right stick as the left one in a mirror.
fn mirror(l: &mut Lights) {
    for i in 0..PER_STICK {
        l.fixed[PER_STICK + i] = l.fixed[(PER_STICK - i) % PER_STICK];
    }
}

/// Three colours apart from one another, new each time.
fn surprise() -> [Rgb; 3] {
    let n = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let part = |shift: u32| (n >> shift & 0xFF) as f32 / 255.;
    let (hue, step) = (part(0), 0.15 + part(8) * 0.3);
    [0., step, step * 2.].map(|d| hsv_to_rgb([hue + d, 0.75 + part(16) * 0.25, 1.]))
}

fn color([r, g, b]: Rgb) -> Hsla {
    rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
}

/// Into how many parts the way from a light to the next is drawn.
const PARTS: usize = 8;

/// A stick's ring as it looks on the controller, one band of light: each stretch of one colour,
/// from where to where counted in lights, and its colour. Unlit, it is `dark`.
pub fn band(lights: &[Rgb; PER_STICK], dark: Hsla) -> Vec<(f32, f32, Hsla)> {
    let mut out: Vec<(f32, f32, Rgb)> = Vec::new();
    for i in 0..PER_STICK * PARTS {
        let (from, to) = (i as f32 / PARTS as f32, (i + 1) as f32 / PARTS as f32);
        let part = (i % PARTS) as f32 / PARTS as f32 + 0.5 / PARTS as f32;
        let c = between(lights[i / PARTS], lights[(i / PARTS + 1) % PER_STICK], part);
        match out.last_mut() {
            Some(last) if last.2 == c => last.1 = to,
            _ => out.push((from, to, c)),
        }
    }
    out.into_iter().map(|(from, to, c)| (from, to, if c == [0; 3] { dark } else { color(c) })).collect()
}

fn between(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// The points of a stretch of a ring, from its middle at a distance of 1. A little over its ends,
/// so no gap shows between two.
pub fn stretch(from: f32, to: f32) -> impl Iterator<Item = (f32, f32)> {
    let (from, to) = (from - 0.03, to + 0.03);
    let steps = ((to - from) * 6.).ceil().max(1.) as usize;
    (0..=steps).map(move |i| spot_at(from + (to - from) * i as f32 / steps as f32))
}

/// The band of a ring `ring` wide, turned by so many lights.
fn painted(lights: [Rgb; PER_STICK], turned: f32, ring: f32, width: f32, t: &Theme) -> impl IntoElement {
    let dark = t.stroke_strong;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let r = (ring - width) / 2.;
            for (from, to, c) in band(&lights, dark) {
                let mut b = PathBuilder::stroke(px(width));
                for (i, (x, y)) in stretch(from + turned, to + turned).enumerate() {
                    let at = bounds.center() + point(px(x * r), px(y * r));
                    if i == 0 { b.move_to(at) } else { b.line_to(at) }
                }
                if let Ok(p) = b.build() {
                    window.paint_path(p, c);
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size(px(ring))
}

/// A circle over one light of a ring `ring` wide.
fn over(at: (f32, f32), ring: f32, size: f32) -> Div {
    let place = |v: f32| px(ring / 2. + v * (ring - BAND) / 2. - size / 2.);
    div().absolute().left(place(at.0)).top(place(at.1)).size(px(size)).rounded_full()
}

/// What a light throws round itself.
fn glow(c: Rgb, at: (f32, f32)) -> Div {
    over(at, RING, LED).when(c != [0; 3], |d| {
        d.shadow(vec![BoxShadow {
            color: color(c).opacity(0.5),
            offset: point(px(0.), px(0.)),
            blur_radius: px(LED * 0.9),
            spread_radius: px(0.),
            inset: false,
        }])
    })
}

/// A small ring that shows a look, for its button.
fn sample(colors: [Rgb; PER_STICK], t: &Theme) -> Div {
    div().relative().flex_none().size(px(34.)).child(painted(colors, 0., 34., 6., t))
}

impl MainView {
    /// Changes the lights: `change` is given the colours at full strength, the brightness, and how
    /// the colours of the effects came to be.
    fn change_rings(&mut self, key: PadKey, change: impl FnOnce(&mut Lights, &mut u8, &mut Tuned), cx: &mut Context<Self>) {
        if let Some(rings) = self.pad(key, cx).and_then(|p| p.rings).filter(Rings::editable) {
            let lights = rings.lights;
            self.page.rings.about((key, rings.set));
            let (mut full, mut percent) = self.page.rings.now(lights);
            let before = (full, percent, self.page.rings.tuned);
            change(&mut full, &mut percent, &mut self.page.rings.tuned);
            if (full, percent) != (before.0, before.1) {
                self.page.rings.keep(before);
                let old = self.page.rings.set;
                let sent = old.map_or(lights, |s| s.sent);
                self.page.rings.set = Some(Set { full, percent, sent, at: old.map_or_else(Instant::now, |s| s.at) });
                // A bar being dragged sends some of its values, and its last when let go.
                if !self.page.rings.dragging() || old.is_none_or(|s| s.at.elapsed() >= SEND_GAP) {
                    self.send_rings(key, cx);
                }
            }
        }
        cx.notify();
    }

    /// Takes back the last thing done to the lights. Whether this page has them.
    pub fn undo_rings(&mut self, key: PadKey, cx: &mut Context<Self>) -> bool {
        let Some(rings) = self.pad(key, cx).and_then(|p| p.rings) else { return false };
        self.page.rings.about((key, rings.set));
        match self.page.rings.undo.pop() {
            Some(Step::Change(l, p, tuned)) => {
                // Undoing is no change to undo.
                self.page.rings.changed = Some(Instant::now());
                self.change_rings(key, |full, percent, t| (*full, *percent, *t) = (l, p, tuned), cx);
                self.page.rings.changed = None;
            }
            Some(Step::Forgot(look)) => self.send(ToTray::LightTheme { look, keep: true }, cx),
            None => {}
        }
        true
    }

    fn send_rings(&mut self, key: PadKey, cx: &mut Context<Self>) {
        let Some(s) = self.page.rings.set.as_mut() else { return };
        let lights = s.full.dimmed_over(s.percent, &s.sent);
        (s.sent, s.at) = (lights, Instant::now());
        // For the profile it was made for, in case another is in use by now.
        if let Some((_, set)) = self.page.rings.own {
            self.send(ToTray::StickLights(key, set, lights), cx);
        }
    }

    /// Gives a colour to what is picked: to the brush, for the lights to come.
    pub fn paint_rings(&mut self, key: PadKey, c: Rgb, cx: &mut Context<Self>) {
        let (pick, second) = (self.page.rings.pick, self.page.rings.second);
        self.page.rings.brush = Some(c);
        self.change_rings(
            key,
            |l, _, tuned| {
                paint(l, pick, second, c);
                if let Some(i) = place(l.effect) {
                    tuned.by_hand[i][usize::from(second)] = true;
                }
            },
            cx,
        );
    }

    /// The brush on one light. Before a colour is picked it takes the light's own.
    fn brush(&mut self, key: PadKey, led: usize, own: Rgb, cx: &mut Context<Self>) {
        self.page.rings.pick = Pick::Brush;
        let c = *self.page.rings.brush.get_or_insert(own);
        self.change_rings(key, |l, _, _| l.fixed[led] = c, cx);
    }

    /// One stick with its lights as they look now: the brush colours them, the thumb follows the
    /// controller's.
    fn ring(&self, pad: &PadView, l: &Lights, stick: usize, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = pad.key;
        let (ax, ay) = if stick == 0 { (axis::LEFT_X, axis::LEFT_Y) } else { (axis::RIGHT_X, axis::RIGHT_Y) };
        let mut push = (f32::from(pad.input.axes[ax]) / 32768., f32::from(pad.input.axes[ay]) / 32768.);
        // At rest, while the colour for a push is being picked, it is shown pushed.
        if l.effect == Effect::Reactive && !self.page.rings.second && push.0.hypot(push.1) < 0.2 {
            push = (0., -0.8);
        }
        let ring = div().relative().flex_none().size(px(RING));
        let thumb = |v: f32| px(RING / 2. + v * 14. - THUMB / 2.);
        let thumb = div()
            .absolute()
            .left(thumb(push.0))
            .top(thumb(push.1))
            .size(px(THUMB))
            .rounded_full()
            .bg(t.art_body_top)
            .border_1()
            .border_color(t.stroke_strong)
            .child(div().size_full().p(px(8.)).child(div().size_full().rounded_full().border_1().border_color(t.stroke)));
        if l.effect == Effect::Fire {
            // The flame goes round. How it looks on the controller is up to its firmware.
            let (fire, t) = (*l, *t);
            let round = Duration::from_millis(12_000 / u64::from(l.fire_speed.max(1)) + 400);
            return ring
                .child(thumb)
                .with_animation(("fire", stick), Animation::new(round).repeat(), move |mut d, p| {
                    let turned = fire.shown(stick, (0., 0.));
                    let by = p * PER_STICK as f32;
                    for (i, c) in turned.into_iter().enumerate() {
                        d = d.child(glow(c, spot_at(i as f32 + by)));
                    }
                    d = d.child(painted(turned, by, RING, BAND, &t));
                    d
                })
                .into_any_element();
        }
        let shown = l.shown(stick, push);
        let fixed = l.effect == Effect::Fixed;
        let brushing = self.page.rings.pick == Pick::Brush;
        let side = if stick == 0 { text.stick_left } else { text.stick_right };
        // What the pointer finds of each light, over the band.
        let lights = shown.into_iter().enumerate().filter(|_| fixed).map(|(i, c)| {
            let n = stick * PER_STICK + i;
            let light = over(spot(i), RING, LED).id(("led", n));
            let name = format!("{side} {} #{:02X}{:02X}{:02X}", i + 1, c[0], c[1], c[2]);
            // With the brush in hand, the colour it would leave.
            let brush = self.page.rings.brush.filter(|_| brushing).unwrap_or(c);
            light
                .cursor_pointer()
                .hover(move |s| s.bg(color(brush)).border_2().border_color(gpui::white()))
                .reach(Role::Button, name, t)
                .tab_stop(brushing)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.brush(key, n, c, cx)))
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) && this.page.rings.pick == Pick::Brush {
                        this.brush(key, n, c, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.brush(key, n, c, cx)))
        });
        let glows = shown.into_iter().enumerate().map(|(i, c)| glow(c, spot(i)));
        ring.children(glows).child(painted(shown, 0., RING, BAND, t)).child(thumb).children(lights).into_any_element()
    }

    /// The ready-made looks, and one made up on the spot.
    fn looks(&self, key: PadKey, l: &Lights, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> Div {
        let pick = self.page.rings.scope(l);
        let hover = t.control;
        let round = |d: Div| {
            d.flex().flex_none().items_center().justify_center().size(px(46.)).rounded(px(radius::CONTROL)).border_1().cursor_pointer()
        };
        let mut row = div().flex().flex_wrap().gap(px(6.));
        for (i, (look, name)) in LOOKS.iter().zip(text.lab.ring_themes).enumerate() {
            let mut worn = *l;
            dress(&mut worn, &mut Tuned::default(), pick, look.round, look.two);
            let on = l.wearing(&worn) == *l;
            let preview = if l.effect == Effect::Fixed { blend(look.round) } else { worn.shown(0, (0., -1.)) };
            row = row.child(with_tip(
                round(div())
                    .id(("ring-look", i))
                    .border_color(if on { t.accent } else { gpui::transparent_black() })
                    .hover(move |s| s.bg(hover))
                    .reach(Role::Button, name, t)
                    .child(sample(preview, t))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_rings(key, |l, _, tuned| dress(l, tuned, pick, look.round, look.two), cx);
                    })),
                name,
                t,
            ));
        }
        row = row.child(with_tip(
            round(div())
                .id("ring-surprise")
                .border_color(gpui::transparent_black())
                .bg(t.control)
                .hover(|s| s.opacity(0.8))
                .reach(Role::Button, text.lab.ring_random, t)
                .child(icon(glyph::DICE, 20., t.text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let [a, b, c] = surprise();
                    this.change_rings(key, |l, _, tuned| dress(l, tuned, pick, &[a, b, c, b], [a, c]), cx);
                })),
            text.lab.ring_random,
            t,
        ));
        // One's own, each with a cross to delete it while the pointer is on it.
        for (i, theme) in self.model.read(cx).light_themes.list().iter().copied().enumerate() {
            let mut dressed = *l;
            wear(&mut dressed, &mut Tuned::default(), pick, &theme);
            let worn = l.wearing(&dressed) == *l;
            // Whole, though it is for one stick alone.
            wear(&mut dressed, &mut Tuned::default(), Pick::All, &theme);
            let ring = t.focus_ring();
            row = row.child(
                round(div())
                    .id(("ring-own", i))
                    .group("own")
                    .relative()
                    .border_color(if worn { t.accent } else { gpui::transparent_black() })
                    .hover(move |s| s.bg(hover))
                    .reach(Role::Button, format!("{} {}", text.lab.ring_theme, i + 1), t)
                    .child(sample(dressed.shown(0, (0., -1.)), t))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_rings(key, |l, _, tuned| wear(l, tuned, pick, &theme), cx)))
                    .child(
                        with_tip(div().id(("ring-forget", i)), text.lab.ring_forget, t)
                            .absolute()
                            .top(px(-5.))
                            .right(px(-5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(18.))
                            .rounded_full()
                            .bg(t.control_hover)
                            .border_1()
                            .border_color(t.stroke_strong)
                            .opacity(0.)
                            .group_hover("own", |s| s.opacity(1.))
                            .reach(Role::Button, text.lab.ring_forget, t)
                            .focus_visible(move |s| s.opacity(1.).shadow(ring))
                            .child(icon(glyph::CLOSE, 9., t.text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.page.rings.step(Step::Forgot(theme));
                                this.send(ToTray::LightTheme { look: theme, keep: false }, cx);
                            })),
                    ),
            );
        }
        let look = *l;
        row.child(with_tip(
            round(div())
                .id("ring-save")
                .border_dashed()
                .border_color(t.stroke_strong)
                .hover(move |s| s.bg(hover))
                .reach(Role::Button, text.lab.ring_save, t)
                .child(icon(glyph::ADD, 16., t.text2))
                .on_click(cx.listener(move |this, _, _, cx| this.send(ToTray::LightTheme { look, keep: true }, cx))),
            text.lab.ring_save,
            t,
        ))
    }

    /// Which of an effect's two colours is being picked, each shown as it is.
    fn two_colors(&self, choices: [(bool, &'static str, Rgb); 2], t: &Theme, cx: &mut Context<Self>) -> Div {
        let mut d = div().flex().flex_wrap().gap(px(8.));
        for (second, name, c) in choices {
            let on = self.page.rings.second == second;
            let hover = t.control;
            d = d.child(
                div()
                    .id(("ring-color", usize::from(second)))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(40.))
                    .pl(px(8.))
                    .pr(px(14.))
                    .rounded(px(radius::CONTROL))
                    .border_1()
                    .border_color(if on { t.accent } else { t.stroke_strong })
                    .when(on, |d| d.bg(t.control))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .reach(Role::RadioButton, name, t)
                    .aria_toggled(toggled(on))
                    .child(div().flex_none().size(px(22.)).rounded_full().bg(color(c)).border_1().border_color(t.stroke_strong))
                    .child(caption(name, if on { t.text } else { t.text2 }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page.rings.second = second;
                        cx.notify();
                    })),
            );
        }
        d
    }

    /// The controller's own profiles, each with lights of its own: the one in use, with its dot
    /// lit as on the controller. An empty one is filled when it is picked.
    fn own_profiles(&self, key: PadKey, rings: &Rings, text: &'static Text, t: &Theme, cx: &mut Context<Self>) -> Div {
        let mut d = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .self_start()
            .child(caption(text.lab.own_profile, t.text2).flex_none())
            .child(info_tip("own-profile-info", text.lab.own_profile_info, t))
            .child(div().w(px(4.)));
        for (i, kept) in (0u8..).zip(rings.kept) {
            let on = rings.set == i;
            let hover = t.control;
            let button = div()
                .id(("own-profile", usize::from(i)))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.))
                .h(px(32.))
                .min_w(px(48.))
                .rounded(px(radius::CONTROL))
                .border_1()
                .border_color(if on { t.accent } else { t.stroke_strong })
                .when(on, |d| d.bg(t.control))
                .when(!kept, |d| d.border_dashed())
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .reach(Role::RadioButton, format!("{} {}", text.lab.own_profile, i + 1), t)
                .aria_toggled(toggled(on))
                .when(kept, |d| d.child(div().size(px(7.)).rounded_full().bg(if on { t.accent } else { t.stroke_strong })))
                .when(!kept, |d| d.child(icon(glyph::ADD, 11., t.text3)))
                .child(caption((i + 1).to_string(), if on { t.text } else { t.text2 }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !on || !kept {
                        this.send(ToTray::OwnProfile(key, i), cx);
                    }
                }));
            d = d.child(if kept { button } else { with_tip(button, text.lab.own_fill, t) });
        }
        d
    }

    fn set_bar(&mut self, key: PadKey, bar: Bar, v: u16, cx: &mut Context<Self>) {
        self.change_rings(
            key,
            |l, percent, _| match bar {
                Bar::Brightness => *percent = v as u8,
                Bar::Speed => l.fire_speed = v as u8,
            },
            cx,
        );
    }

    fn bar(&self, key: PadKey, bar: Bar, v: u8, label: &'static str, t: &Theme, cx: &mut Context<Self>) -> Div {
        let (lo, hi) = if bar == Bar::Brightness { BRIGHTNESS } else { SPEEDS };
        let (v, range) = (u16::from(v), (u16::from(lo), u16::from(hi)));
        let value = if bar == Bar::Brightness { format!("{v} %") } else { v.to_string() };
        div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(caption(label, t.text2).flex_none().w(px(84.)))
            .child(
                div()
                    .id(("ring-bar", bar as usize))
                    .relative()
                    .flex_1()
                    .min_w(px(100.))
                    .h(px(28.))
                    .rounded(px(radius::CHIP))
                    .cursor_pointer()
                    .reach(Role::Slider, label, t)
                    .aria_numeric_value(f64::from(v))
                    .aria_min_numeric_value(f64::from(lo))
                    .aria_max_numeric_value(f64::from(hi))
                    .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                        if !e.keystroke.modifiers.modified()
                            && let Some(to) = slider::stepped(&e.keystroke.key, v, range)
                        {
                            cx.stop_propagation();
                            this.set_bar(key, bar, to, cx);
                        }
                    }))
                    .children(slider::track(slider::place(v, range), t.accent, t))
                    .child(slider::catcher(
                        cx.entity(),
                        range,
                        move |this, v, _, cx| {
                            this.page.rings.drag = Some(bar);
                            this.set_bar(key, bar, v, cx);
                        },
                        move |this| this.page.rings.drag == Some(bar),
                        move |this, cx| {
                            if this.page.rings.drag.take().is_some() {
                                this.send_rings(key, cx);
                                cx.notify();
                            }
                        },
                    )),
            )
            .child(caption(value, t.text).flex().flex_none().justify_end().w(px(44.)))
    }

    pub fn rings_section(&mut self, pad: &PadView, text: &'static Text, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rings = pad.rings?;
        let (t, key, labels) = (self.theme, pad.key, &text.lab);
        self.page.rings.about((key, rings.set));
        // Of a set just picked the lights are on their way: the old ones are shown until then.
        let editable = rings.editable() || rings.changing;
        let (l, percent) = self.page.rings.now(rings.lights);
        let fixed = l.effect == Effect::Fixed;

        let effects = vec![
            (Effect::Fixed, labels.ring_effects[0].into()),
            (Effect::Reactive, labels.ring_effects[1].into()),
            (Effect::Fire, labels.ring_effects[2].into()),
            (Effect::Off, text.light_off.into()),
        ];
        let stage = card(&t)
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(24.))
            .px(px(20.))
            .pt(px(20.))
            .pb(px(28.))
            .child(self.own_profiles(key, &rings, text, &t, cx))
            .when(editable, |d| {
                d.child(segmented("ring-effect", effects, l.effect, &t, cx, move |this, e, cx| {
                    this.change_rings(key, |l, _, tuned| switch(tuned, l, e), cx);
                }))
            })
            .when(!editable, |d| d.child(caption(if rings.in_use().is_some() { labels.own_empty } else { labels.own_none }, t.text2)))
            .when(editable, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(44.))
                        .child(self.ring(pad, &l, 0, text, &t, cx))
                        .child(self.ring(pad, &l, 1, text, &t, cx)),
                )
            })
            .when(rings.refused, |d| d.child(caption(labels.ring_refused, t.caution)));

        let colors = (editable && l.effect != Effect::Off).then(|| {
            let which = if fixed {
                let choices = vec![
                    (Pick::All, labels.ring_all.into()),
                    (Pick::Stick(0), text.stick_left.into()),
                    (Pick::Stick(1), text.stick_right.into()),
                    (Pick::Brush, labels.ring_brush.into()),
                ];
                segmented("ring-pick", choices, self.page.rings.pick, &t, cx, |this, p, cx| {
                    this.page.rings.pick = p;
                    // With a colour in hand from the start.
                    if p == Pick::Brush {
                        this.page.rings.brush.get_or_insert(crate::detail::SWATCHES[0]);
                    }
                    cx.notify();
                })
            } else {
                let names = if l.effect == Effect::Fire { labels.ring_fire } else { labels.ring_reactive };
                let two = if l.effect == Effect::Fire { l.fire } else { l.reactive };
                let choices = [false, true].map(|s| (s, names[usize::from(s)], two[usize::from(s)]));
                let which = self.two_colors(choices, &t, cx);
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(which)
                    .when(l.effect == Effect::Reactive, |d| d.child(info_tip("ring-rest", labels.ring_rest, &t)))
            };
            let tool = |id: &'static str, g: &'static str, name: &'static str, change: fn(&mut Lights), cx: &mut Context<Self>| {
                with_tip(
                    icon_button(id, g, name, &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.change_rings(key, |l, _, _| change(l), cx))),
                    name,
                    &t,
                )
            };
            let now = current(&l, &self.page.rings);
            let undo = (!self.page.rings.undo.is_empty()).then(|| {
                with_tip(
                    icon_button("ring-undo", glyph::UNDO, labels.ring_undo, &t).on_click(cx.listener(move |this, _, _, cx| {
                        this.undo_rings(key, cx);
                    })),
                    labels.ring_undo,
                    &t,
                )
            });
            card(&t)
                .flex()
                .flex_col()
                .gap(px(16.))
                .p(px(20.))
                .child(self.looks(key, &l, text, &t, cx))
                .child(div().h(px(1.)).bg(t.stroke))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(which)
                        .child(div().flex_1())
                        // First, so the others stay where they are when it comes.
                        .children(undo)
                        .when(fixed, |d| {
                            d.child(tool("ring-turn", glyph::TURN, labels.ring_turn, turn, cx)).child(tool(
                                "ring-mirror",
                                glyph::MIRROR,
                                labels.ring_mirror,
                                mirror,
                                cx,
                            ))
                        }),
                )
                .child(self.color_picker(key, now, text, cx))
                .child(self.bar(key, Bar::Brightness, percent, text.brightness, &t, cx))
                .when(l.effect == Effect::Fire, |d| d.child(self.bar(key, Bar::Speed, l.fire_speed, labels.ring_speed, &t, cx)))
        });
        Some(div().flex().flex_col().gap(px(12.)).max_w(px(760.)).child(stage).children(colors).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::rings::Themes;

    #[test]
    fn only_the_lights_picked_take_the_colour() {
        let mut l = Lights::default();
        let mut e = Editing { pick: Pick::Stick(1), ..Editing::default() };
        paint(&mut l, e.pick, false, [1, 2, 3]);
        assert_eq!((l.fixed[11], l.fixed[12], l.fixed[23]), ([0; 3], [1, 2, 3], [1, 2, 3]));
        assert_eq!(current(&l, &e), Some([1, 2, 3]));
        e.pick = Pick::All;
        assert_eq!(current(&l, &e), None, "more than one colour");
        (e.pick, e.brush) = (Pick::Brush, Some([9; 3]));
        let before = l;
        paint(&mut l, e.pick, false, [7; 3]);
        assert_eq!((l, current(&l, &e)), (before, Some([9; 3])), "a colour for the brush paints nothing yet");
        l.effect = Effect::Reactive;
        paint(&mut l, e.pick, true, [5; 3]);
        assert_eq!(l.reactive, [[0; 3], [5; 3]]);
    }

    #[test]
    fn looks_dress_the_effect_in_use() {
        for look in &LOOKS {
            let mut l = Lights::default();
            dress(&mut l, &mut Tuned::default(), Pick::Brush, look.round, look.two);
            assert_eq!((l.fixed[0], l.fixed[12]), (look.round[0], look.round[0]));
            assert!(l.fixed.iter().all(|c| *c != [0; 3]) && l.reactive == look.two && l.fire == look.two);
            assert_eq!(l.vivid().1, 100, "at full strength");
        }
        let mut l = Lights::default();
        dress(&mut l, &mut Tuned::default(), Pick::Stick(0), LOOKS[0].round, LOOKS[0].two);
        assert!(l.fixed[11] != [0; 3] && l.fixed[12] == [0; 3] && l.reactive == [[0; 3]; 2], "one stick alone");
    }

    const BLUE: Rgb = [0, 40, 255];
    const PINK: Rgb = [255, 0, 90];
    const GREEN: Rgb = [1, 255, 1];

    fn pink_on_blue() -> Lights {
        Lights { fixed: std::array::from_fn(|i| if i % 4 == 0 { PINK } else { BLUE }), ..Lights::default() }
    }

    #[test]
    fn an_effect_takes_the_colours_of_the_ring() {
        let mut l = pink_on_blue();
        let (ring, mut t) = (l.fixed, Tuned::default());
        switch(&mut t, &mut l, Effect::Reactive);
        assert_eq!((l.effect, l.reactive), (Effect::Reactive, [PINK, BLUE]), "most of it at rest");
        switch(&mut t, &mut l, Effect::Fire);
        assert_eq!(l.fire, [PINK, BLUE]);
        switch(&mut t, &mut l, Effect::Fixed);
        assert_eq!(l.fixed, ring, "the ring is as it was");
        l.fixed = [GREEN; 24];
        switch(&mut t, &mut l, Effect::Reactive);
        assert_eq!(l.reactive, [PINK, GREEN], "in one colour, a push keeps the one it had");
        switch(&mut t, &mut l, Effect::Fire);
        assert_eq!(l.fire, [GREEN, [0, 51, 0]]);
    }

    #[test]
    fn colours_picked_by_hand_stay_until_a_theme() {
        let (mut l, mut t) = (pink_on_blue(), Tuned::default());
        switch(&mut t, &mut l, Effect::Reactive);
        (l.reactive[0], t.by_hand[0][0]) = (GREEN, true);
        switch(&mut t, &mut l, Effect::Fixed);
        l.fixed[5] = [255, 255, 0];
        switch(&mut t, &mut l, Effect::Reactive);
        assert_eq!(l.reactive, [GREEN, BLUE]);
        (l.reactive[1], t.by_hand[0][1]) = ([9; 3], true);
        l.fixed = [PINK; 24];
        switch(&mut t, &mut l, Effect::Off);
        l.fixed = [BLUE; 24];
        switch(&mut t, &mut l, Effect::Reactive);
        assert_eq!(l.reactive, [GREEN, [9; 3]]);
        dress(&mut l, &mut t, Pick::All, LOOKS[2].round, LOOKS[2].two);
        assert_eq!((l.reactive, t.by_hand), (LOOKS[2].two, [[false; 2]; 2]));
        switch(&mut t, &mut l, Effect::Fire);
        assert_eq!(l.fire, LOOKS[2].two, "a theme's own two, though they are not the ring's");
    }

    #[test]
    fn what_matches_the_ring_already_is_left_alone() {
        // As read from the controller, with nothing known of how it came to be.
        let mut l = Lights { reactive: [GREEN, BLUE], ..pink_on_blue() };
        switch(&mut Tuned::default(), &mut l, Effect::Reactive);
        assert_eq!(l.reactive, [GREEN, BLUE]);
    }

    #[test]
    fn a_theme_of_ones_own_goes_with_any_effect() {
        let steady = Themes::look(&pink_on_blue());
        let reactive = Themes::look(&Lights { effect: Effect::Reactive, reactive: [GREEN, BLUE], ..Lights::default() });
        for effect in [Effect::Fixed, Effect::Reactive, Effect::Fire] {
            for theme in [steady, reactive] {
                let mut l = Lights { effect, fixed: [[255; 3]; 24], reactive: [[7; 3]; 2], ..Lights::default() };
                let mut t = Tuned { by_hand: [[true; 2]; 2], ..Tuned::default() };
                wear(&mut l, &mut t, Pick::All, &theme);
                assert_eq!((l.effect, l.vivid().1), (effect, 100));
                let two = if theme == steady { [PINK, BLUE] } else { [GREEN, BLUE] };
                assert_eq!((l.reactive, l.fire), (two, two));
                let once = l;
                wear(&mut l, &mut t, Pick::All, &theme);
                switch(&mut t, &mut l, Effect::Reactive);
                assert_eq!(l, Lights { effect: Effect::Reactive, ..once }, "it stays as it is");
            }
        }
        let mut l = Lights { reactive: [[7; 3]; 2], ..Lights::default() };
        wear(&mut l, &mut Tuned::default(), Pick::Stick(1), &steady);
        assert!(l.fixed[..12] == [[0; 3]; 12] && l.fixed[12..] == steady.fixed[12..] && l.reactive == [[7; 3]; 2]);
    }

    #[test]
    fn two_colours_are_always_told_apart() {
        let mut rings: Vec<Ring> = LOOKS.iter().map(|k| std::array::from_fn(|i| blend(k.round)[i % PER_STICK])).collect();
        rings.extend([[255; 3], [250, 240, 255], [255, 0, 0], [255, 100, 0], [0, 0, 255], [40, 40, 40]].map(|c| [c; 24]));
        rings.push(std::array::from_fn(|i| if i == 7 { [255, 0, 0] } else { [0; 3] }));
        for ring in rings {
            let mut l = Lights { fixed: ring, ..Lights::default() };
            let mut t = Tuned::default();
            for e in [Effect::Reactive, Effect::Fire] {
                match_ring(&mut l, &mut t, e);
            }
            assert!(apart(l.reactive[0], l.reactive[1]) >= DISTINCT, "{:?}", l.reactive);
            assert!(l.fire[0] != l.fire[1] && l.fire[0] != [0; 3], "{:?}", l.fire);
        }
        let mut dark = Lights { reactive: [[1; 3], [2; 3]], ..Lights::default() };
        match_ring(&mut dark, &mut Tuned::default(), Effect::Reactive);
        assert_eq!(dark.reactive, [[1; 3], [2; 3]], "a dark ring has none to give");
    }

    #[test]
    fn a_ring_is_drawn_whole() {
        let dark = gpui::black();
        assert_eq!(band(&[BLUE; PER_STICK], dark), [(0., PER_STICK as f32, color(BLUE))], "of one colour, in one go");
        assert_eq!(band(&[[0; 3]; PER_STICK], dark), [(0., PER_STICK as f32, dark)]);
        let ring: [Rgb; PER_STICK] = std::array::from_fn(|i| if i == 3 { PINK } else { BLUE });
        let drawn = band(&ring, dark);
        assert!(drawn.windows(2).all(|w| w[0].1 == w[1].0) && drawn[0].0 == 0. && drawn.last().unwrap().1 == PER_STICK as f32);
        let at = |v: f32| color_near(&drawn, v);
        assert!(at(3.) != color(BLUE) && at(1.9) == color(BLUE) && at(4.1) == color(BLUE), "its colour fades into the next light's");
        let (first, last) = (stretch(0., 12.).next().unwrap(), stretch(0., 12.).last().unwrap());
        assert!((first.0 - last.0).abs() < 0.05 && (first.1 - last.1).abs() < 0.05, "it closes");
    }

    fn color_near(drawn: &[(f32, f32, Hsla)], v: f32) -> Hsla {
        drawn.iter().find(|(from, to, _)| (*from..*to).contains(&v)).unwrap().2
    }

    #[test]
    fn changes_close_together_are_undone_as_one() {
        let mut e = Editing::default();
        let l = |r| (Lights { fixed: [[r; 3]; 24], ..Lights::default() }, 100, Tuned::default());
        let step = |r| Step::Change(l(r).0, 100, Tuned::default());
        (1..9).for_each(|r| e.keep(l(r)));
        assert_eq!(e.undo, [step(1)]);
        e.changed = Some(Instant::now() - ONE_CHANGE * 2);
        e.keep(l(9));
        assert_eq!(e.undo, [step(1), step(9)]);
        for r in 0..90 {
            e.changed = None;
            e.keep(l(r));
        }
        assert_eq!((e.undo.len(), e.undo.last()), (UNDOS, Some(&step(89))));
    }

    #[test]
    fn each_profile_of_the_controller_keeps_to_itself() {
        let (one, two) = ((PadKey::Slot(1), 0), (PadKey::Slot(1), 1));
        let mut e = Editing::default();
        e.about(one);
        e.tuned.by_hand[0][0] = true;
        e.step(Step::Forgot(Lights::default()));
        e.about(one);
        assert_eq!(e.undo.len(), 1);
        e.about(two);
        assert!(e.undo.is_empty() && e.tuned == Tuned::default(), "nothing done to one is undone on another");
        e = e.carried();
        e.about(one);
        assert!(e.tuned.by_hand[0][0], "found again, on another page too");
    }

    #[test]
    fn colours_turn_and_mirror() {
        let mut l = Lights::default();
        l.fixed[3] = [1; 3];
        l.fixed[11] = [2; 3];
        mirror(&mut l);
        assert_eq!((l.fixed[12 + 9], l.fixed[12 + 1]), ([1; 3], [2; 3]), "left to right, and by the bottom");
        turn(&mut l);
        assert_eq!((l.fixed[4], l.fixed[0], l.fixed[12 + 10]), ([1; 3], [2; 3], [1; 3]));
    }

    #[test]
    fn a_low_brightness_keeps_the_colours_set_here() {
        let full = Lights { fixed: [[200, 101, 33]; 24], ..Lights::default() };
        let sent = full.dimmed(5);
        let old = Instant::now() - SETTLE * 2;
        let e = Editing { set: Some(Set { full, percent: 5, sent, at: old }), ..Editing::default() };
        assert_eq!(e.now(sent), (full, 5));
        let other = Lights { fixed: [[255, 0, 0]; 24], ..Lights::default() };
        assert_eq!(e.now(other), (other, 100), "changed elsewhere, or refused");
    }
}
