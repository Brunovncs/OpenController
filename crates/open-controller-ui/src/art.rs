//! The controller, drawn. Each kind is traced from its maker's own front view (the drawing in
//! its manual, or a straight product shot) onto a 400 by 280 grid: the outline, the bumpers, the
//! sticks and every button where the real one has them. The shapes live in `assets/pads.json`,
//! which the website draws from too, and are lit here as buttons are pressed.

use crate::theme::Theme;
use crate::ui::MainView;
use gpui::{
    AnyElement, AppContext, Background, Bounds, ContentMask, Context, Entity, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point,
    Render, Styled, Subscription, WeakEntity, Window, canvas, div, hsla, linear_color_stop, linear_gradient, point, px, rgb, size,
};
use open_controller_core::device::{Brand, Form};
use open_controller_core::extras::{self, Art, Family};
use open_controller_core::mapping::{PadState, axis, button};
use open_controller_core::models;
use open_controller_core::rings::{Rings, SETS};
use open_controller_core::{PadKey, PadView};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const W: f32 = 400.;
const H: f32 = 280.;
/// Callers size drawings as for a 320-wide one.
const UNIT: f32 = 320. / W;

static PADS: &str = include_str!("../../../assets/pads.json");

/// The drawing every flight stick gets that has none of its own.
const FLIGHT_STICK: &str = "logitechExtreme3d";
/// The drawing every wheel gets that has none of its own.
const WHEEL: &str = "logitechG29";
/// The drawing every arcade stick takes, whatever its maker prints on the buttons.
const ARCADE: &str = "arcadeStick";
/// The Flydigi Apex 2's drawing, which its USB ids cannot point at (`Family::FlydigiApex2`).
const APEX2: &str = "flydigiApex2";

/// Which drawing a controller gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    DualSense,
    DualSenseEdge,
    DualShock4,
    DualShock3,
    Xbox,
    SwitchPro,
    JoyCons,
    /// A Joy-Con on its own, held sideways.
    JoyConLeft,
    JoyConRight,
    Ultimate2,
    Ultimate2C,
    Ultimate,
    Sn30Pro,
    Retro,
    /// Redragon Darkflame G820, a PlayStation-style pad that passes itself off as a DualShock 4 or
    /// an Xbox 360 pad: told apart only by a name that says so.
    DarkflameG820,
    Handheld,
    Generic,
    /// A model with a drawing of its own, by its key in `pads.json` (`models::DRAWINGS`).
    Traced(&'static str),
}

impl Look {
    #[cfg(test)]
    pub const ALL: [Look; 17] = [
        Look::DualSense,
        Look::DualSenseEdge,
        Look::DualShock4,
        Look::DualShock3,
        Look::Xbox,
        Look::SwitchPro,
        Look::JoyCons,
        Look::JoyConLeft,
        Look::JoyConRight,
        Look::Ultimate2,
        Look::Ultimate2C,
        Look::Ultimate,
        Look::Sn30Pro,
        Look::Retro,
        Look::DarkflameG820,
        Look::Handheld,
        Look::Generic,
    ];

    /// Its name in `pads.json`.
    pub fn key(self) -> &'static str {
        match self {
            Look::DualSense => "dualsense",
            Look::DualSenseEdge => "dualsenseEdge",
            Look::DualShock4 => "ds4",
            Look::DualShock3 => "ds3",
            Look::Xbox => "xbox",
            Look::SwitchPro => "switchPro",
            Look::JoyCons => "joycons",
            Look::JoyConLeft => "joyconLeft",
            Look::JoyConRight => "joyconRight",
            Look::Ultimate2 => "ultimate2",
            Look::Ultimate2C => "ultimate2c",
            Look::Ultimate => "ultimate",
            Look::Sn30Pro => "sn30pro",
            Look::Retro => "retro",
            Look::DarkflameG820 => "g820",
            Look::Handheld => "handheld",
            Look::Generic => "generic",
            Look::Traced(key) => key,
        }
    }
}

/// How the face buttons are labelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyphs {
    Xbox,
    PlayStation,
    Nintendo,
    /// 1 to 4, clockwise from the top, as many PC pads print them.
    Numbers,
}

pub fn look(pad: &PadView) -> Look {
    use Family::*;
    let name = pad.name.to_ascii_lowercase();
    let ultimate = name.contains("ultimate");
    if name.contains("g820") || name.contains("darkflame") {
        return Look::DarkflameG820;
    }
    if let Some(a) = models::alias(pad.vendor, pad.product, pad.profiles.model.as_deref()) {
        return Look::Traced(a.5);
    }
    if let Some(key) = models::drawing(pad.vendor, pad.product) {
        return Look::Traced(key);
    }
    // Its ids are the Vader's; SDL's driver tells it apart.
    if pad.family == FlydigiApex2 {
        return Look::Traced(APEX2);
    }
    if pad.form == Form::FlightStick {
        return Look::Traced(FLIGHT_STICK);
    }
    if pad.form == Form::Wheel {
        return Look::Traced(WHEEL);
    }
    match pad.family {
        DualSenseEdge => Look::DualSenseEdge,
        DualSense => Look::DualSense,
        DualShock4 => Look::DualShock4,
        DualShock3 | Ps2Adapter => Look::DualShock3,
        Xbox | XboxElite => Look::Xbox,
        SwitchPro => Look::SwitchPro,
        JoyCons if pad.art == Art::JoyConLeft => Look::JoyConLeft,
        JoyCons if pad.art == Art::JoyConRight => Look::JoyConRight,
        JoyCons => Look::JoyCons,
        Switch2 if pad.name.contains("Joy-Con") => Look::JoyCons,
        Switch2 if pad.name.contains("Pro Controller") => Look::SwitchPro,
        EightBitDoUltimate2C => Look::Ultimate2C,
        EightBitDoUltimate => Look::Ultimate,
        // 2dc8:3106 is also the first Ultimate (2.4G, or Bluetooth on its receiver) in XInput mode.
        EightBitDoPro2 if ultimate => Look::Ultimate,
        EightBitDoFour if pad.art == Art::Offset || ultimate => Look::Ultimate2,
        EightBitDoFour | EightBitDoPro2 => Look::Sn30Pro,
        EightBitDo if pad.art == Art::Retro => Look::Retro,
        EightBitDo if pad.art == Art::Symmetric => Look::Sn30Pro,
        EightBitDo if name.contains("ultimate 2c") => Look::Ultimate2C,
        EightBitDo if ultimate => Look::Ultimate,
        _ => match pad.art {
            Art::Retro => Look::Retro,
            Art::Handheld => Look::Handheld,
            Art::JoyCons => Look::JoyCons,
            Art::JoyConLeft => Look::JoyConLeft,
            Art::JoyConRight => Look::JoyConRight,
            Art::PlayStation => Look::DualSense,
            Art::Symmetric => Look::DualShock3,
            Art::Offset => match pad.brand {
                Brand::Xbox => Look::Xbox,
                Brand::Nintendo => Look::SwitchPro,
                _ => Look::Generic,
            },
        },
    }
}

/// The drawing of the controller seen from behind, turned over as its maker's manual draws it,
/// for the models whose back buttons are drawn there: its key in `pads.json`.
pub fn back_view(pad: &PadView) -> Option<&'static str> {
    let key = match look(pad) {
        // The Ultimate 3 shares the Ultimate 2's front; its back was not checked.
        Look::Ultimate2 if (pad.vendor, pad.product) != (0x2dc8, 0x202f) => "ultimate2Back",
        Look::Ultimate2C => "ultimate2cBack",
        // The SN30 Pro and the Pro 3 share the Pro 2's front, not its back.
        Look::Sn30Pro if pad.family == Family::EightBitDoPro2 => "sn30proBack",
        Look::DualSenseEdge => "dualsenseEdgeBack",
        Look::Traced("flydigiVader") => "flydigiVaderBack",
        Look::Traced("flydigiApex") => "flydigiApexBack",
        Look::Traced(APEX2) => "flydigiApex2Back",
        Look::Traced("gamesirG7Pro") => "gamesirG7ProBack",
        Look::Traced("gamesirCyclone") => "gamesirCycloneBack",
        _ => return None,
    };
    pads().contains_key(key).then_some(key)
}

/// Whether button `b` is on the controller's back: drawn on its back view.
pub fn on_back(pad: &PadView, b: u8) -> bool {
    back_view(pad).and_then(|k| pads().get(k)).is_some_and(|g| g.buttons.iter().any(|x| x.input == Some(u32::from(b))))
}

/// The side to show after the buttons in `pressed` were just pressed: the back for one on the back,
/// the front for one on the front. The bumpers are drawn on both sides and turn nothing. `None`
/// when nothing says, or the controller has no back view.
pub fn side_pressed(pad: &PadView, pressed: u64) -> Option<bool> {
    back_view(pad)?;
    let buttons = (0..64u8).filter(|&b| pressed & 1 << b != 0);
    let (back, front): (Vec<u8>, Vec<u8>) =
        buttons.filter(|&b| !matches!(u32::from(b), button::LEFT_SHOULDER | button::RIGHT_SHOULDER)).partition(|&b| on_back(pad, b));
    if !back.is_empty() {
        Some(true)
    } else if !front.is_empty() {
        Some(false)
    } else {
        None
    }
}

/// What a model's own drawing prints on a button that its family does not name: the Extreme 3D
/// Pro's numbers.
pub fn printed_label(pad: &PadView, b: u8) -> Option<&'static str> {
    models::drawing(pad.vendor, pad.product)?;
    let input = Some(u32::from(b));
    pad_for(look(pad)).buttons.iter().find(|x| x.input == input).and_then(|x| x.label.as_deref())
}

pub fn glyphs(pad: &PadView, look: Look) -> Glyphs {
    if look == Look::DarkflameG820 {
        return Glyphs::PlayStation;
    }
    // Another maker's wheel drawn as the G29 keeps its own maker's letters.
    let borrowed = look == Look::Traced(WHEEL) && models::drawing(pad.vendor, pad.product) != Some(WHEEL);
    if let Look::Traced(_) = look
        && !borrowed
        && look != Look::Traced(ARCADE)
    {
        // What its own drawing says is printed on it.
        return match pad_for(look).glyphs.as_deref() {
            Some("ps") => Glyphs::PlayStation,
            Some("nintendo") => Glyphs::Nintendo,
            Some("numbers") => Glyphs::Numbers,
            _ => Glyphs::Xbox,
        };
    }
    match pad.brand {
        Brand::PlayStation => Glyphs::PlayStation,
        Brand::Nintendo => Glyphs::Nintendo,
        // A pad made for the Switch that a PC reads through XInput, as the page's labels have it.
        _ if matches!(pad.family, Family::SwitchPro | Family::Switch2) => Glyphs::Nintendo,
        // 8BitDo's Super Nintendo shapes print Nintendo's letters, except the ones made for Xbox.
        _ if matches!(look, Look::Sn30Pro | Look::Retro) && !pad.name.contains("for Xbox") => Glyphs::Nintendo,
        _ => Glyphs::Xbox,
    }
}

// The geometry file.

#[derive(Deserialize)]
struct RawStick {
    /// The cap, as seen from the front.
    circle: [f32; 3],
    /// The opening it moves in, when the drawing shows one.
    well: Option<f32>,
    /// A light ring round it: its radius and width.
    ring: Option<[f32; 2]>,
    /// A flight stick's grip, seen from above, drawn in place of the cap: it leans with the stick
    /// and turns about it with the right stick's x, the twist, by up to `twist` degrees.
    grip: Option<String>,
    twist: Option<f32>,
    /// An arcade stick's lever: it follows the d-pad too, which is what most of them send.
    #[serde(default)]
    dpad: bool,
    /// A wheel, drawn as the grip: it turns about the stick with the left stick's x, the
    /// steering, by up to `steer` degrees, and does not lean.
    steer: Option<f32>,
}

#[derive(Deserialize)]
struct RawButton {
    input: String,
    circle: Option<[f32; 3]>,
    d: Option<String>,
    icon: Option<String>,
    /// A symbol of its own, like the maker's: an outline in a box one unit wide round its middle.
    mark: Option<String>,
    /// What is printed on it, when that is not the glyph set's letter.
    label: Option<String>,
    /// Set on the grip of a flight stick, so it moves with it.
    #[serde(default)]
    grip: bool,
}

/// A lever that stays where it is put, a throttle: its slot, filled from the back as far as the
/// trigger it stands for (`lt` or `rt`) is pulled.
#[derive(Deserialize)]
struct RawLever {
    input: String,
    d: String,
    /// A throttle's handle, drawn where the lever is; a pedal has none.
    handle: Option<bool>,
}

#[derive(Deserialize)]
struct RawPanel {
    style: String,
    d: String,
    /// Carried by the grip: a wheel's plate and hub turn with it.
    #[serde(default)]
    grip: bool,
}

#[derive(Deserialize)]
struct RawPad {
    body: String,
    bumpers: Option<[String; 2]>,
    triggers: Option<[String; 2]>,
    #[serde(default)]
    panels: Vec<RawPanel>,
    touchpad: Option<String>,
    #[serde(default)]
    dots: Vec<[f32; 3]>,
    #[serde(default)]
    levers: Vec<RawLever>,
    #[serde(default)]
    sticks: Vec<RawStick>,
    #[serde(default)]
    buttons: Vec<RawButton>,
    #[serde(default)]
    tint: bool,
    glyphs: Option<String>,
}

#[derive(Clone, Copy)]
enum Op {
    M(f32, f32),
    L(f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}

type Ops = Vec<Op>;

/// Numbers and commands of an SVG path, in order.
fn tokens(d: &str) -> Vec<Result<f32, char>> {
    let mut out = Vec::new();
    let mut num = String::new();
    let end = |num: &mut String, out: &mut Vec<Result<f32, char>>| {
        if !num.is_empty() {
            out.push(Ok(num.parse().unwrap_or(0.)));
            num.clear();
        }
    };
    for ch in d.chars() {
        match ch {
            '0'..='9' => num.push(ch),
            '.' if num.contains('.') && !num.contains('e') => {
                end(&mut num, &mut out);
                num.push(ch);
            }
            '-' | '+' if !num.ends_with('e') => {
                end(&mut num, &mut out);
                num.push(ch);
            }
            '.' | '-' | '+' | 'e' => num.push(ch),
            c if c.is_ascii_alphabetic() => {
                end(&mut num, &mut out);
                out.push(Err(c));
            }
            _ => end(&mut num, &mut out),
        }
    }
    end(&mut num, &mut out);
    out
}

/// The SVG path syntax the geometry file uses: M, L, H, V, C and Z, absolute or relative.
fn parse(d: &str) -> Ops {
    let mut ops = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
    let mut cmd = 'M';
    let mut args: Vec<f32> = Vec::new();
    let arity = |c: char| match c.to_ascii_uppercase() {
        'M' | 'L' => 2,
        'H' | 'V' => 1,
        'C' => 6,
        _ => 0,
    };
    let mut first = true;
    for t in tokens(d) {
        match t {
            Err(c) => {
                cmd = c;
                first = true;
                args.clear();
                if c.eq_ignore_ascii_case(&'z') {
                    ops.push(Op::Z);
                    (x, y) = (sx, sy);
                }
            }
            Ok(v) => {
                args.push(v);
                if args.len() < arity(cmd) {
                    continue;
                }
                let rel = cmd.is_ascii_lowercase();
                let (ox, oy) = if rel { (x, y) } else { (0., 0.) };
                match cmd.to_ascii_uppercase() {
                    'M' if first => {
                        (x, y) = (args[0] + ox, args[1] + oy);
                        (sx, sy) = (x, y);
                        ops.push(Op::M(x, y));
                    }
                    'M' | 'L' => {
                        (x, y) = (args[0] + ox, args[1] + oy);
                        ops.push(Op::L(x, y));
                    }
                    'H' => {
                        x = args[0] + ox;
                        ops.push(Op::L(x, y));
                    }
                    'V' => {
                        y = args[0] + oy;
                        ops.push(Op::L(x, y));
                    }
                    'C' => {
                        let a = &args;
                        ops.push(Op::C(a[0] + ox, a[1] + oy, a[2] + ox, a[3] + oy, a[4] + ox, a[5] + oy));
                        (x, y) = (a[4] + ox, a[5] + oy);
                    }
                    _ => {}
                }
                first = false;
                args.clear();
            }
        }
    }
    ops
}

const K: f32 = 0.552_284_8;

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Ops {
    let (kx, ky) = (rx * K, ry * K);
    vec![
        Op::M(cx + rx, cy),
        Op::C(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        Op::C(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        Op::C(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        Op::C(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        Op::Z,
    ]
}

fn circle(cx: f32, cy: f32, r: f32) -> Ops {
    ellipse(cx, cy, r, r)
}

/// A stretch of a ring, from one of its lights to another.
fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Ops {
    let at = |(i, (x, y)): (usize, (f32, f32))| if i == 0 { Op::M(cx + x * r, cy + y * r) } else { Op::L(cx + x * r, cy + y * r) };
    crate::rings::stretch(from, to).enumerate().map(at).collect()
}

fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Ops {
    let r = r.min(w / 2.).min(h / 2.);
    let k = r * (1. - K);
    vec![
        Op::M(x + r, y),
        Op::L(x + w - r, y),
        Op::C(x + w - k, y, x + w, y + k, x + w, y + r),
        Op::L(x + w, y + h - r),
        Op::C(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h),
        Op::L(x + r, y + h),
        Op::C(x + k, y + h, x, y + h - k, x, y + h - r),
        Op::L(x, y + r),
        Op::C(x, y + k, x + k, y, x + r, y),
        Op::Z,
    ]
}

fn poly(points: &[(f32, f32)]) -> Ops {
    let mut v: Ops = points.iter().enumerate().map(|(i, &(x, y))| if i == 0 { Op::M(x, y) } else { Op::L(x, y) }).collect();
    v.push(Op::Z);
    v
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Ops {
    vec![Op::M(x1, y1), Op::L(x2, y2)]
}

fn star(x: f32, y: f32, r: f32) -> Ops {
    let pts: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.;
            let rr = if i % 2 == 1 { r * 0.45 } else { r };
            (x + rr * a.cos(), y + rr * a.sin())
        })
        .collect();
    poly(&pts)
}

fn plus(x: f32, y: f32, a: f32, t: f32) -> Ops {
    poly(&[
        (x - t, y - a),
        (x + t, y - a),
        (x + t, y - t),
        (x + a, y - t),
        (x + a, y + t),
        (x + t, y + t),
        (x + t, y + a),
        (x - t, y + a),
        (x - t, y + t),
        (x - a, y + t),
        (x - a, y - t),
        (x - t, y - t),
    ])
}

/// The box round a shape: left, top, right, bottom.
fn extent(ops: &Ops) -> (f32, f32, f32, f32) {
    let pts = ops.iter().flat_map(|op| match *op {
        Op::M(x, y) | Op::L(x, y) => vec![(x, y)],
        Op::C(a, b, c, d, x, y) => vec![(a, b), (c, d), (x, y)],
        Op::Z => vec![],
    });
    pts.fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(l, t, r, b), (x, y)| (l.min(x), t.min(y), r.max(x), b.max(y)))
}

/// Where a label fits best in a shape: the middle of its widest row, the middle one when several in
/// a row are about as wide, and how wide that row is. A curved paddle's middle can fall on its
/// edge; its widest row is well inside it.
fn label_spot(ops: &Ops) -> (f32, f32, f32) {
    let pts: Vec<(f32, f32)> = ops
        .iter()
        .filter_map(|op| match *op {
            Op::M(x, y) | Op::L(x, y) | Op::C(_, _, _, _, x, y) => Some((x, y)),
            Op::Z => None,
        })
        .collect();
    let (_, t, _, b) = extent(ops);
    const ROWS: usize = 40;
    let mut rows: Vec<Option<(f32, f32, f32)>> = vec![None];
    for i in 1..ROWS {
        let y = t + (b - t) * i as f32 / ROWS as f32;
        let mut xs: Vec<f32> = (0..pts.len())
            .filter_map(|j| {
                let ((x0, y0), (x1, y1)) = (pts[j], pts[(j + 1) % pts.len()]);
                ((y0 <= y) != (y1 <= y)).then_some(x0 + (y - y0) / (y1 - y0) * (x1 - x0))
            })
            .collect();
        xs.sort_by(f32::total_cmp);
        rows.push(xs.first().zip(xs.last()).map(|(&l, &r)| ((l + r) / 2., y, r - l)));
    }
    let widest = rows.iter().flatten().map(|row| row.2).fold(0., f32::max);
    let wide = |row: &Option<(f32, f32, f32)>| row.is_some_and(|row| widest > 0. && row.2 * 1.05 >= widest);
    let Some(from) = rows.iter().position(wide) else {
        let (x, y) = middle(ops);
        return (x, y, 0.);
    };
    let run = rows[from..].iter().take_while(|row| wide(row)).count();
    rows[from + (run - 1) / 2].unwrap_or_default()
}

/// The middle of a shape's area. The middle of the extent for a shape with no area.
fn middle(ops: &Ops) -> (f32, f32) {
    let pts: Vec<(f32, f32)> = ops
        .iter()
        .filter_map(|op| match *op {
            Op::M(x, y) | Op::L(x, y) | Op::C(_, _, _, _, x, y) => Some((x, y)),
            Op::Z => None,
        })
        .collect();
    let (mut area, mut cx, mut cy) = (0., 0., 0.);
    for (i, &(x0, y0)) in pts.iter().enumerate() {
        let (x1, y1) = pts[(i + 1) % pts.len()];
        let cross = x0 * y1 - x1 * y0;
        area += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if area.abs() < 1. {
        let (l, t, r, b) = extent(ops);
        return ((l + r) / 2., (t + b) / 2.);
    }
    (cx / (3. * area), cy / (3. * area))
}

/// Where a flight stick's grip is: leant with the stick by `(dx, dy)` and turned by `angle`
/// radians about its pivot.
#[derive(Clone, Copy)]
struct Turn {
    px: f32,
    py: f32,
    dx: f32,
    dy: f32,
    cos: f32,
    sin: f32,
}

impl Turn {
    const NONE: Turn = Turn { px: 0., py: 0., dx: 0., dy: 0., cos: 1., sin: 0. };

    fn new(px: f32, py: f32, (dx, dy): (f32, f32), angle: f32) -> Turn {
        Turn { px, py, dx, dy, cos: angle.cos(), sin: angle.sin() }
    }

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let (rx, ry) = (x - self.px, y - self.py);
        (self.px + rx * self.cos - ry * self.sin + self.dx, self.py + rx * self.sin + ry * self.cos + self.dy)
    }

    fn ops(&self, ops: &Ops) -> Ops {
        let at = |x, y| self.at(x, y);
        ops.iter()
            .map(|op| match *op {
                Op::M(x, y) => {
                    let (x, y) = at(x, y);
                    Op::M(x, y)
                }
                Op::L(x, y) => {
                    let (x, y) = at(x, y);
                    Op::L(x, y)
                }
                Op::C(a, b, c, d, x, y) => {
                    let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y));
                    Op::C(a, b, c, d, x, y)
                }
                Op::Z => Op::Z,
            })
            .collect()
    }
}

/// The highest point of a shape, for filling a trigger from the bottom up.
fn top(ops: &Ops) -> (f32, f32) {
    let ys = ops.iter().flat_map(|op| match *op {
        Op::M(_, y) | Op::L(_, y) => vec![y],
        Op::C(_, a, _, b, _, c) => vec![a, b, c],
        Op::Z => vec![],
    });
    ys.fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)))
}

/// Triggers drawn as buttons (a Mega Drive pad's C and Z sit on them), past the 64 button bits.
const LEFT_TRIGGER_INPUT: u32 = 64;
const RIGHT_TRIGGER_INPUT: u32 = 65;

/// Whether a button's input is held; a trigger counts once pulled halfway.
fn held(state: &PadState, b: u32) -> bool {
    match b {
        LEFT_TRIGGER_INPUT => state.axes[axis::LEFT_TRIGGER] > i16::MAX / 2,
        RIGHT_TRIGGER_INPUT => state.axes[axis::RIGHT_TRIGGER] > i16::MAX / 2,
        _ => b < 64 && state.pressed(b),
    }
}

/// The input a button stands for, as an SDL button index.
fn input(name: &str) -> Option<u32> {
    Some(match name {
        "south" => button::SOUTH,
        "east" => button::EAST,
        "west" => button::WEST,
        "north" => button::NORTH,
        "back" => button::BACK,
        "guide" => button::GUIDE,
        "start" => button::START,
        "lstick" => button::LEFT_STICK,
        "rstick" => button::RIGHT_STICK,
        "up" => button::DPAD_UP,
        "down" => button::DPAD_DOWN,
        "left" => button::DPAD_LEFT,
        "right" => button::DPAD_RIGHT,
        "misc1" => button::MISC1,
        "misc2" => u32::from(extras::MISC2),
        "misc3" => u32::from(extras::MISC3),
        "misc4" => u32::from(extras::MISC4),
        "misc5" => u32::from(extras::MISC5),
        "misc6" => u32::from(extras::MISC6),
        // Shoulder buttons on the face: the original Xbox controller's white and black buttons.
        "lb" => button::LEFT_SHOULDER,
        "rb" => button::RIGHT_SHOULDER,
        "lt" => LEFT_TRIGGER_INPUT,
        "rt" => RIGHT_TRIGGER_INPUT,
        "touchpad" => button::TOUCHPAD,
        "rp1" => u32::from(extras::RIGHT_PADDLE1),
        "lp1" => u32::from(extras::LEFT_PADDLE1),
        "rp2" => u32::from(extras::RIGHT_PADDLE2),
        "lp2" => u32::from(extras::LEFT_PADDLE2),
        _ => return None,
    })
}

enum Shape {
    Circle(f32, f32, f32),
    Path(Ops),
}

struct Btn {
    /// Carried by a flight stick's grip.
    grip: bool,
    input: Option<u32>,
    /// Which face button it is, south, east, west, north, for its label.
    face: Option<usize>,
    shape: Shape,
    icon: Option<String>,
    mark: Option<Ops>,
    label: Option<String>,
}

struct Stick {
    x: f32,
    y: f32,
    cap: f32,
    well: f32,
    ring: Option<[f32; 2]>,
    /// Follows the d-pad too.
    dpad: bool,
    grip: Option<Ops>,
    /// How far the grip turns with the twist, in radians.
    twist: f32,
    /// How far a wheel turns with the steering, in radians; it then does not lean.
    steer: f32,
}

impl Stick {
    /// How far the cap leans at full tilt: as far as the opening lets it. A grip, much longer
    /// than the opening, leans less, so its tip stays in the picture.
    fn reach(&self) -> f32 {
        if self.grip.is_some() { self.cap * 0.4 } else { (self.well - self.cap).max(self.cap * 0.25) * 0.8 }
    }
}

struct Pad {
    body: Ops,
    bumpers: Option<[Ops; 2]>,
    triggers: Option<[Ops; 2]>,
    panels: Vec<(String, Ops)>,
    /// Panels the grip carries, drawn over it and turned with it.
    grip_panels: Vec<(String, Ops)>,
    touchpad: Option<Ops>,
    dots: Vec<[f32; 3]>,
    /// The axis each lever follows, its slot, and whether it has a handle.
    levers: Vec<(usize, Ops, bool)>,
    sticks: Vec<Stick>,
    buttons: Vec<Btn>,
    tint: bool,
    /// The face buttons' symbols as printed: `xbox`, `ps` or `nintendo`.
    glyphs: Option<String>,
}

fn pads() -> &'static HashMap<String, Pad> {
    static ALL: OnceLock<HashMap<String, Pad>> = OnceLock::new();
    ALL.get_or_init(|| {
        let raw: HashMap<String, RawPad> = serde_json::from_str(PADS).expect("assets/pads.json is malformed");
        raw.into_iter()
            .map(|(k, r)| {
                let buttons = r
                    .buttons
                    .into_iter()
                    .map(|b| Btn {
                        grip: b.grip,
                        face: ["south", "east", "west", "north"].iter().position(|f| *f == b.input),
                        input: input(&b.input),
                        shape: match (b.circle, &b.d) {
                            (Some([x, y, r]), _) => Shape::Circle(x, y, r),
                            (None, Some(d)) => Shape::Path(parse(d)),
                            (None, None) => Shape::Path(Vec::new()),
                        },
                        icon: b.icon,
                        mark: b.mark.as_deref().map(parse),
                        label: b.label,
                    })
                    .collect();
                let pair = |p: Option<[String; 2]>| p.map(|[a, b]| [parse(&a), parse(&b)]);
                let pad = Pad {
                    body: parse(&r.body),
                    bumpers: pair(r.bumpers),
                    triggers: pair(r.triggers),
                    panels: r.panels.iter().filter(|p| !p.grip).map(|p| (p.style.clone(), parse(&p.d))).collect(),
                    grip_panels: r.panels.iter().filter(|p| p.grip).map(|p| (p.style.clone(), parse(&p.d))).collect(),
                    touchpad: r.touchpad.as_deref().map(parse),
                    dots: r.dots,
                    levers: r
                        .levers
                        .into_iter()
                        .map(|l| {
                            let a = if l.input == "lt" { axis::LEFT_TRIGGER } else { axis::RIGHT_TRIGGER };
                            (a, parse(&l.d), l.handle.unwrap_or(true))
                        })
                        .collect(),
                    sticks: r
                        .sticks
                        .into_iter()
                        .map(|s| {
                            let [x, y, cap] = s.circle;
                            Stick {
                                x,
                                y,
                                cap,
                                well: s.well.unwrap_or(cap * 1.18),
                                ring: s.ring,
                                dpad: s.dpad,
                                grip: s.grip.as_deref().map(parse),
                                twist: s.twist.unwrap_or(0.).to_radians(),
                                steer: s.steer.unwrap_or(0.).to_radians(),
                            }
                        })
                        .collect(),
                    buttons,
                    tint: r.tint,
                    glyphs: r.glyphs,
                };
                (k, pad)
            })
            .collect()
    })
}

fn pad_for(look: Look) -> &'static Pad {
    let all = pads();
    all.get(look.key()).or_else(|| all.get(Look::Generic.key())).or_else(|| all.values().next()).expect("assets/pads.json has no pads")
}

// Painting.

struct Pen<'a> {
    window: &'a mut Window,
    o: Point<Pixels>,
    k: f32,
}

impl Pen<'_> {
    fn build(&self, ops: &Ops, stroke: Option<f32>) -> Option<gpui::Path<Pixels>> {
        let at = |x: f32, y: f32| self.o + point(px(x * self.k), px(y * self.k));
        let mut b = match stroke {
            Some(w) => PathBuilder::stroke(px(w)),
            None => PathBuilder::fill(),
        };
        for &op in ops {
            match op {
                Op::M(x, y) => b.move_to(at(x, y)),
                Op::L(x, y) => b.line_to(at(x, y)),
                Op::C(a, c, e, f, x, y) => b.cubic_bezier_to(at(x, y), at(a, c), at(e, f)),
                Op::Z => b.close(),
            }
        }
        b.build().ok()
    }

    fn fill(&mut self, ops: &Ops, color: impl Into<Background>) {
        if let Some(p) = self.build(ops, None) {
            self.window.paint_path(p, color);
        }
    }

    fn stroke(&mut self, ops: &Ops, width: f32, color: Hsla) {
        if let Some(p) = self.build(ops, Some(width)) {
            self.window.paint_path(p, color);
        }
    }

    fn shape(&mut self, ops: &Ops, fill: Hsla, edge: Hsla) {
        self.fill(ops, fill);
        self.stroke(ops, 1., edge);
    }

    /// Only what falls between `y0` and `y1` gets painted.
    fn band(&mut self, y0: f32, y1: f32, f: impl for<'w> FnOnce(&mut Pen<'w>)) {
        let bounds = Bounds::new(self.o + point(px(0.), px(y0 * self.k)), size(px(W * self.k), px((y1 - y0).max(0.) * self.k)));
        let (window, o, k) = (&mut *self.window, self.o, self.k);
        window.with_content_mask(Some(ContentMask { bounds }), |window| f(&mut Pen { window, o, k }));
    }
}

#[derive(Clone, Copy)]
struct Ink {
    body_top: Hsla,
    body_bottom: Hsla,
    edge: Hsla,
    soft: Hsla,
    part: Hsla,
    shade: Hsla,
    lit: Hsla,
    on_lit: Hsla,
    label: Hsla,
}

fn ink(t: &Theme) -> Ink {
    Ink {
        body_top: t.art_body_top,
        body_bottom: t.art_body_bottom,
        edge: t.stroke_strong,
        soft: t.stroke_strong.opacity(0.55),
        part: t.art_well,
        shade: hsla(0., 0., 0., 0.28),
        lit: t.accent,
        on_lit: t.on_accent,
        label: t.text2,
    }
}

const XBOX_TINT: [u32; 4] = [0x79dc95, 0xff8080, 0x76b3ff, 0xffd36e];
const PS_TINT: [u32; 4] = [0x8fb1ff, 0xff8a98, 0xf2a2d8, 0x6fe0c6];

/// Stadia's mark, one unit wide round its middle.
const STADIA: &str = "M-0.492 -0.139C-0.497 -0.135 -0.5 -0.129 -0.5 -0.123L-0.5 -0.122C-0.5 -0.12 -0.499 -0.117 -0.498 -0.114L-0.403 0.102C-0.398 0.112 -0.387 0.117 -0.377 0.113C-0.315 0.091 -0.098 0.02 0.043 0.058C0.043 0.058 -0.098 0.066 -0.226 0.166C-0.233 0.172 -0.235 0.182 -0.232 0.19C-0.221 0.214 -0.2 0.26 -0.189 0.287L-0.172 0.326C-0.168 0.335 -0.156 0.336 -0.15 0.328C-0.12 0.283 -0.07 0.261 -0.022 0.241C0.027 0.221 0.079 0.206 0.131 0.197C0.187 0.188 0.244 0.185 0.301 0.19C0.31 0.191 0.319 0.185 0.322 0.176L0.365 0.038C0.367 0.03 0.365 0.021 0.358 0.016C0.309 -0.019 0.118 -0.136 -0.217 -0.089C-0.217 -0.089 0.069 -0.254 0.433 -0.073C0.444 -0.067 0.457 -0.073 0.461 -0.085L0.499 -0.207C0.5 -0.209 0.5 -0.211 0.5 -0.212L0.5 -0.213C0.5 -0.22 0.496 -0.226 0.49 -0.23C0.444 -0.256 0.29 -0.333 0.077 -0.333C-0.086 -0.333 -0.283 -0.288 -0.492 -0.139Z";

/// GameSir's mark, the same.
const GAMESIR: &str = "M0.211 0.113L0.098 0.078L0.255 0.044L0.211 0.113ZM0.299 -0.029C0.216 -0.01 0.137 0.005 0.054 0.024C0.049 0.039 0.039 0.054 0.034 0.074C-0.024 0.093 -0.044 0.123 -0.064 0.157C-0.01 0.123 0.039 0.132 0.059 0.147C0.064 0.172 0.073 0.265 0.029 0.348C-0.201 0.358 -0.328 0.157 -0.294 -0.015C-0.324 0 -0.338 0.015 -0.358 0.029C-0.358 0.029 -0.363 -0.127 -0.221 -0.245C-0.25 -0.255 -0.294 -0.255 -0.294 -0.255C-0.24 -0.323 -0.118 -0.402 0.024 -0.392C0.024 -0.392 0.005 -0.426 -0.015 -0.451C0.157 -0.456 0.314 -0.392 0.426 -0.265C0.333 -0.407 0.181 -0.5 0.005 -0.5C-0.27 -0.5 -0.49 -0.269 -0.49 0.005C-0.49 0.279 -0.27 0.5 0.005 0.5C0.24 0.5 0.441 0.338 0.49 0.118C0.451 0.044 0.392 -0.005 0.299 -0.029ZM0.338 -0.275C0.338 -0.225 0.328 -0.152 0.314 -0.093L0.005 -0.024C-0.064 -0.073 -0.167 -0.108 -0.28 -0.073C-0.255 -0.142 -0.191 -0.216 -0.103 -0.255C-0.118 -0.265 -0.142 -0.275 -0.167 -0.284C-0.069 -0.338 0.029 -0.343 0.108 -0.323C0.108 -0.323 0.098 -0.353 0.083 -0.387C0.191 -0.368 0.284 -0.319 0.338 -0.275Z";

/// How much of its room a button that is not round gives its symbol, against a round one.
const KEY_ICON: f32 = 1.4;

/// Where a button that is not round gets its symbol, and how big: its middle, and the distance
/// from there to its nearest edge, which a slanted button's box would overstate.
fn icon_spot(ops: &Ops) -> (f32, f32, f32) {
    let (l, t, r, b) = extent(ops);
    let (x, y) = ((l + r) / 2., (t + b) / 2.);
    let points: Vec<(f32, f32)> = ops
        .iter()
        .filter_map(|op| match *op {
            Op::M(x, y) | Op::L(x, y) | Op::C(_, _, _, _, x, y) => Some((x, y)),
            Op::Z => None,
        })
        .collect();
    let edge = points.iter().zip(points.iter().cycle().skip(1)).map(|(&(ax, ay), &(bx, by))| {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
        (x - ax - t * dx).hypot(y - ay - t * dy)
    });
    (x, y, edge.fold(f32::MAX, f32::min) * KEY_ICON)
}

/// A small button's symbol, as a filled shape or as lines, in the button's own size.
fn icon(name: &str, x: f32, y: f32, r: f32) -> Option<(Ops, Option<f32>)> {
    Some(match name {
        "minus" => (rect(x - r * 0.45, y - r * 0.11, r * 0.9, r * 0.22, r * 0.05), None),
        "plus" => (plus(x, y, r * 0.45, r * 0.11), None),
        "star" => (star(x, y, r * 0.55), None),
        "square" => (rect(x - r * 0.36, y - r * 0.36, r * 0.72, r * 0.72, r * 0.14), None),
        "ring" => (circle(x, y, r * 0.74), Some(1.)),
        "home" => (
            poly(&[
                (x, y - r * 0.5),
                (x + r * 0.5, y - r * 0.05),
                (x + r * 0.32, y - r * 0.05),
                (x + r * 0.32, y + r * 0.45),
                (x - r * 0.32, y + r * 0.45),
                (x - r * 0.32, y - r * 0.05),
                (x - r * 0.5, y - r * 0.05),
            ]),
            None,
        ),
        // A ring round a dot, the dot a ring too small to show its middle.
        "capture" => ([0.46, 0.08].iter().flat_map(|rr| circle(x, y, r * rr)).collect(), Some(1.)),
        "menu" => {
            let mut v = line(x - r * 0.42, y - r * 0.28, x + r * 0.42, y - r * 0.28);
            v.extend(line(x - r * 0.42, y, x + r * 0.42, y));
            v.extend(line(x - r * 0.42, y + r * 0.28, x + r * 0.42, y + r * 0.28));
            (v, Some(1.))
        }
        "view" => {
            let mut v = rect(x - r * 0.42, y - r * 0.12, r * 0.55, r * 0.44, r * 0.08);
            v.extend(rect(x - r * 0.13, y - r * 0.32, r * 0.55, r * 0.44, r * 0.08));
            (v, Some(1.))
        }
        "share" => {
            let mut v = line(x, y - r * 0.4, x, y + r * 0.12);
            v.extend(line(x - r * 0.2, y - r * 0.2, x, y - r * 0.4));
            v.extend(line(x + r * 0.2, y - r * 0.2, x, y - r * 0.4));
            v.extend(
                poly(&[(x - r * 0.42, y), (x - r * 0.42, y + r * 0.36), (x + r * 0.42, y + r * 0.36), (x + r * 0.42, y)])
                    .into_iter()
                    .filter(|o| !matches!(o, Op::Z)),
            );
            (v, Some(1.))
        }
        "xbox" => {
            let mut v = circle(x, y, r * 0.62);
            v.extend(line(x - r * 0.36, y - r * 0.36, x + r * 0.36, y + r * 0.36));
            v.extend(line(x + r * 0.36, y - r * 0.36, x - r * 0.36, y + r * 0.36));
            (v, Some(1.2))
        }
        "ps" => (circle(x, y, r * 0.5), Some(1.)),
        // Back and Start as an arrow each way, as the Xbox 360 prints them.
        "left" | "right" => {
            let s = if name == "left" { -r } else { r };
            (poly(&[(x - s * 0.3, y - r * 0.42), (x + s * 0.45, y), (x - s * 0.3, y + r * 0.42)]), None)
        }
        "dots" => ([-0.4, 0., 0.4].iter().flat_map(|dx| circle(x + r * dx, y, r * 0.14)).collect(), None),
        "assistant" => (
            [(-0.3, -0.24, 0.3), (0.22, -0.02, 0.14), (0.5, -0.3, 0.1), (0.17, 0.42, 0.18)]
                .iter()
                .flat_map(|(dx, dy, rr)| circle(x + r * dx, y + r * dy, r * rr))
                .collect(),
            None,
        ),
        "frame" => {
            let (a, b) = (r * 0.48, r * 0.16);
            let corner = |sx: f32, sy: f32| [Op::M(x + sx * a, y + sy * b), Op::L(x + sx * a, y + sy * a), Op::L(x + sx * b, y + sy * a)];
            ([(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].iter().flat_map(|&(sx, sy)| corner(sx, sy)).collect(), Some(1.))
        }
        "stadia" | "gamesir" => {
            let (d, k) = if name == "stadia" { (STADIA, r * 1.15) } else { (GAMESIR, r * 1.4) };
            (mark(&parse(d), x, y, k), None)
        }
        "mic" => (rect(x - r * 0.5, y - r * 0.12, r, r * 0.24, r * 0.12), None),
        _ => return None,
    })
}

/// An outline one unit wide round nothing, `k` wide round (`x`, `y`).
fn mark(ops: &Ops, x: f32, y: f32, k: f32) -> Ops {
    Turn { px: 0., py: 0., dx: x, dy: y, cos: k, sin: 0. }.ops(ops)
}

fn pad_light_supported(look: Look) -> bool {
    matches!(look, Look::DualSense | Look::DualSenseEdge | Look::DualShock4)
}

/// The colour of the touchpad's contacts: the light bar's hue, made light enough on a dark
/// touchpad, or dark enough on a light one, to stand out; the accent when the light is off.
fn touch_color(light: [u8; 3], ink: &Ink, t: &Theme) -> Hsla {
    if light == [0; 3] {
        return ink.lit;
    }
    let c: Hsla = rgb(u32::from(light[0]) << 16 | u32::from(light[1]) << 8 | u32::from(light[2])).into();
    let dark = t.art_well.l < 0.5;
    let l = if dark { c.l.clamp(0.66, 0.8) } else { c.l.clamp(0.32, 0.45) };
    // A white or grey light stays one: only a colour is made vivid.
    let s = if c.s < 0.15 { c.s } else { c.s.max(0.75) };
    hsla(c.h, s, l, 1.)
}

fn touch_position((left, top, right, bottom): (f32, f32, f32, f32), (x, y): (f32, f32)) -> (f32, f32) {
    (left + (right - left) * x, top + (bottom - top) * y)
}

/// The drawing of a controller in its current state, `scale` times the size of a 320-wide one.
pub fn controller(pad: &PadView, scale: f32, t: &Theme) -> AnyElement {
    controller_with_touches(pad, scale, t, crate::touch_animation::Frame::immediate(pad.input.touches))
}

pub fn controller_with_touches(pad: &PadView, scale: f32, t: &Theme, touches: crate::touch_animation::Frame) -> AnyElement {
    controller_side(pad, scale, t, touches, false, None)
}

/// The drawing from the front, or from behind (`back`) for a controller that has a back view,
/// with `selected`, the button being assigned, outlined.
pub fn controller_side(
    pad: &PadView,
    scale: f32,
    t: &Theme,
    touches: crate::touch_animation::Frame,
    back: bool,
    selected: Option<u8>,
) -> AnyElement {
    let selected = selected.map(u32::from);
    let look = look(pad);
    let glyphs = glyphs(pad, look);
    let state: PadState = pad.input;
    let mic_muted = pad.microphone_muted == Some(true);
    let own = pad.rings.map(|r| usize::from(r.set)).filter(|set| !back && *set < SETS);
    let rings = pad.rings.filter(Rings::editable).map(|r| r.lights.vivid().0);
    let light = match pad.power {
        open_controller_core::device::Power::Battery(v) | open_controller_core::device::Power::Charging(v) => v,
        _ => None,
    };
    let light = pad.lab_status.led.unwrap_or_else(|| {
        open_controller_core::profile::light_color(pad.profile().light, pad.profile().brightness, crate::home::player(&pad.role), light)
    });
    let light_owned = pad.role != open_controller_core::Role::KeptNative || pad.profiles.native_light;
    let light_ink: Hsla = rgb(u32::from(light[0]) << 16 | u32::from(light[1]) << 8 | u32::from(light[2])).into();
    let k = scale * UNIT;
    let ink = ink(t);
    // Match the configured LED hue, while keeping feedback visible at low brightness or off.
    let touch_light = open_controller_core::profile::light_color(
        pad.profile().light,
        100,
        crate::home::player(&pad.role),
        match pad.power {
            open_controller_core::device::Power::Battery(v) | open_controller_core::device::Power::Charging(v) => v,
            _ => None,
        },
    );
    let touch_light = if pad.profile().lab.dynamic.mode != open_controller_core::lab::LightMode::Off {
        pad.lab_status.led.unwrap_or(touch_light)
    } else {
        touch_light
    };
    let touch_ink = touch_color(touch_light, &ink, t);
    let g = back.then(|| back_view(pad)).flatten().and_then(|k| pads().get(k)).unwrap_or_else(|| pad_for(look));
    let (turn, gripped) = grip_turn(g, &state);

    let painted = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut pen = Pen { window, o: bounds.origin, k };
            let on = |b: u32| held(&state, b);
            // The button being assigned: a light outline in a blue glow, apart from the blue fill
            // of a pressed one, so it shows whether or not it is held.
            let ring = |pen: &mut Pen, ops: &Ops| {
                pen.stroke(ops, (7. * k).max(5.), ink.lit.opacity(0.35));
                pen.stroke(ops, (1.8 * k).max(1.4), ink.label);
            };
            let lit_or = |b: Option<u32>, idle: Hsla| if b.is_some_and(on) { ink.lit } else { idle };
            let value = |a: usize| (state.axes[a].max(0) as f32 / 32767.).clamp(0., 1.);

            // Triggers behind the bumpers, filled from the bottom as they are pulled.
            if let Some(tr) = &g.triggers {
                for (ops, a) in [(&tr[0], axis::LEFT_TRIGGER), (&tr[1], axis::RIGHT_TRIGGER)] {
                    let v = value(a);
                    pen.shape(ops, ink.part, if v > 0.05 { ink.lit } else { ink.edge });
                    if v > 0.02 {
                        let (y0, y1) = top(ops);
                        pen.band(y1 - (y1 - y0) * v, H, |pen| pen.fill(ops, ink.lit.opacity(0.9)));
                    }
                }
            }
            if let Some(bm) = &g.bumpers {
                for (ops, b) in [(&bm[0], button::LEFT_SHOULDER), (&bm[1], button::RIGHT_SHOULDER)] {
                    pen.shape(ops, lit_or(Some(b), ink.part), lit_or(Some(b), ink.edge));
                    // Before the body, which hides the part of it behind.
                    if selected == Some(b) {
                        ring(&mut pen, ops);
                    }
                }
            }

            // The body, then what is printed or set into it.
            pen.fill(&g.body, linear_gradient(180., linear_color_stop(ink.body_top, 0.), linear_color_stop(ink.body_bottom, 1.)));
            pen.stroke(&g.body, 1., ink.edge);
            for (style, ops) in g.panels.iter().filter(|p| p.0 != "print") {
                if style == "light" && light_owned && pad_light_supported(look) {
                    pen.shape(ops, light_ink.opacity(0.75), light_ink);
                } else {
                    panel(&mut pen, style, ops, k, &ink);
                }
            }
            for (i, &[x, y, r]) in g.dots.iter().enumerate() {
                // The last three stand for the controller's own profiles, on one that has them.
                let on = own.is_some_and(|set| i + SETS == g.dots.len() + set);
                if on {
                    pen.fill(&circle(x, y, r * 2.2), ink.lit.opacity(0.3));
                }
                pen.fill(&circle(x, y, if on { r * 1.2 } else { r }), if on { ink.lit } else { ink.soft });
            }
            if let Some(tp) = &g.touchpad {
                let b = Some(button::TOUCHPAD);
                pen.shape(tp, lit_or(b, ink.part), lit_or(b, ink.edge));
                if selected == b {
                    ring(&mut pen, tp);
                }
            }
            // The names come after the touchpad, which can carry one.
            for (style, ops) in g.panels.iter().filter(|p| p.0 == "print") {
                panel(&mut pen, style, ops, k, &ink);
            }
            if let Some(tp) = &g.touchpad {
                let (left, top, right, bottom) = extent(tp);
                // Keep both contacts inside the inset rectangle of the curved touch surface.
                let inset = 11.;
                let surface = (left + inset, top + inset, right - inset, bottom - inset);
                // Pressed, the surface takes the accent: the contacts turn to the colour drawn on it.
                let color = if on(button::TOUCHPAD) { ink.on_lit } else { touch_ink };
                for touch in &touches.fingers {
                    // One stroke that thins and fades towards its tail, not a row of dots.
                    for segment in touch.trail.windows(2) {
                        let (x0, y0) = touch_position(surface, segment[0].0);
                        let (x1, y1) = touch_position(surface, segment[1].0);
                        let fade = segment[1].1;
                        pen.stroke(&line(x0, y0, x1, y1), ((0.8 + 3.4 * fade) * k).max(0.8), color.opacity(fade * 0.75));
                    }
                    let Some(head) = touch.head else { continue };
                    let (x, y) = touch_position(surface, head);
                    // A soft glow around a solid contact.
                    pen.fill(&circle(x, y, 13.), color.opacity(0.1));
                    pen.fill(&circle(x, y, 9.5), color.opacity(0.2));
                    pen.fill(&circle(x, y, 6.), color);
                    pen.stroke(&circle(x, y, 6.), (1.2 * k).max(1.), ink.edge.opacity(0.35));
                }
            }

            // Levers set into the body, filled from the back, with their handle where it is.
            for (a, ops, handle) in &g.levers {
                let v = value(*a);
                let edge = if v > 0.05 { ink.lit } else { ink.edge };
                pen.shape(ops, ink.part, edge);
                let (l, t0, r, b) = extent(ops);
                if v > 0.02 {
                    pen.band(b - (b - t0) * v, H, |pen| pen.fill(ops, ink.lit.opacity(0.9)));
                }
                if *handle {
                    let y = b - 3.5 - (b - t0 - 7.) * v;
                    pen.shape(&rect(l - 3., y - 3.5, r - l + 6., 7., 3.), ink.body_top, edge);
                }
            }

            // Sticks: the light ring round them, the well, and the cap following the stick. A
            // flight stick's grip comes later, above the base's buttons.
            for (i, st) in g.sticks.iter().enumerate().take(2) {
                let (ax, ay, click) = if i == 0 {
                    (axis::LEFT_X, axis::LEFT_Y, button::LEFT_STICK)
                } else {
                    (axis::RIGHT_X, axis::RIGHT_Y, button::RIGHT_STICK)
                };
                let (mut mx, mut my) = (state.axes[ax] as f32 / 32768., state.axes[ay] as f32 / 32768.);
                if st.dpad {
                    let pull = |less, more| f32::from(u8::from(on(more))) - f32::from(u8::from(on(less)));
                    mx = (mx + pull(button::DPAD_LEFT, button::DPAD_RIGHT)).clamp(-1., 1.);
                    my = (my + pull(button::DPAD_UP, button::DPAD_DOWN)).clamp(-1., 1.);
                }
                let clicked = st.grip.is_none() && on(click);
                let active = if st.grip.is_some() { gripped } else { mx.hypot(my) > 0.2 || clicked };
                if let Some([rr, w]) = st.ring {
                    let lights = rings.map(|l| l.shown(i, (mx, my))).filter(|l| l.iter().any(|c| *c != [0; 3]));
                    if let Some(lights) = lights {
                        for (from, to, c) in crate::rings::band(&lights, ink.soft) {
                            pen.stroke(&arc(st.x, st.y, rr, from, to), (w * k).max(1.5), c);
                        }
                    } else {
                        pen.stroke(&circle(st.x, st.y, rr), (w * k).max(1.), if active { ink.lit.opacity(0.75) } else { ink.soft });
                    }
                }
                pen.shape(&circle(st.x, st.y, st.well), ink.shade, if active { ink.lit.opacity(0.6) } else { ink.soft });
                if st.grip.is_some() {
                    continue;
                }
                let (cx, cy) = (st.x + mx * st.reach(), st.y + my * st.reach());
                pen.shape(&circle(cx, cy, st.cap), if clicked { ink.lit } else { ink.body_top }, if active { ink.lit } else { ink.edge });
                if selected == Some(click) {
                    ring(&mut pen, &circle(cx, cy, st.cap));
                }
                pen.stroke(&circle(cx, cy, st.cap * 0.62), 1., if clicked { ink.on_lit.opacity(0.3) } else { ink.soft });
            }

            // Buttons: their shape, and the symbol on the small ones. The grip and the buttons on
            // it go last, leant and turned with the stick.
            for on_grip in [false, true] {
                let turned = if on_grip { turn } else { Turn::NONE };
                if on_grip && let Some(grip) = g.sticks.first().and_then(|s| s.grip.as_ref()) {
                    let ops = turned.ops(grip);
                    pen.fill(&Turn { dx: turned.dx + 3., dy: turned.dy + 4., ..turned }.ops(grip), ink.shade);
                    pen.fill(&ops, linear_gradient(180., linear_color_stop(ink.body_top, 0.), linear_color_stop(ink.body_bottom, 1.)));
                    pen.stroke(&ops, 1., if gripped { ink.lit } else { ink.edge });
                    for (style, ops) in &g.grip_panels {
                        panel(&mut pen, style, &turned.ops(ops), k, &ink);
                    }
                }
                for b in g.buttons.iter().filter(|b| b.grip == on_grip) {
                    let muted = b.input == Some(button::MISC1) && mic_muted;
                    let fill = if muted { rgb(0xffa928).into() } else { lit_or(b.input, ink.part) };
                    let edge = if muted { rgb(0xffc76a).into() } else { lit_or(b.input, ink.edge) };
                    let (ops, centre) = match &b.shape {
                        &Shape::Circle(x, y, r) => {
                            let (x, y) = turned.at(x, y);
                            (circle(x, y, r), Some((x, y, r)))
                        }
                        Shape::Path(ops) => (turned.ops(ops), None),
                    };
                    pen.shape(&ops, fill, edge);
                    if selected.is_some() && b.input == selected {
                        ring(&mut pen, &ops);
                    }
                    let symbol = if b.input.is_some_and(on) { ink.on_lit } else { ink.label };
                    if (b.icon.is_some() || b.mark.is_some())
                        && let (x, y, r) = centre.unwrap_or_else(|| icon_spot(&ops))
                        && let Some((ops, stroke)) = match &b.mark {
                            Some(m) => Some((mark(m, x, y, r * 1.4), None)),
                            None => b.icon.as_deref().and_then(|name| icon(name, x, y, r)),
                        }
                    {
                        match stroke {
                            Some(w) => pen.stroke(&ops, (w * k).max(0.8), symbol),
                            None => pen.fill(&ops, symbol),
                        }
                    }
                    // PlayStation's symbols, drawn.
                    if let (Some(i), Some((x, y, r)), Glyphs::PlayStation) = (b.face, centre, glyphs) {
                        let c = if b.input.is_some_and(on) {
                            ink.on_lit
                        } else if g.tint {
                            rgb(PS_TINT[i]).into()
                        } else {
                            ink.label
                        };
                        let q = r / 10.5;
                        let sym = match i {
                            0 => {
                                let mut v = line(x - 3.6 * q, y - 3.6 * q, x + 3.6 * q, y + 3.6 * q);
                                v.extend(line(x + 3.6 * q, y - 3.6 * q, x - 3.6 * q, y + 3.6 * q));
                                v
                            }
                            1 => circle(x, y, 4. * q),
                            2 => rect(x - 3.6 * q, y - 3.6 * q, 7.2 * q, 7.2 * q, 0.6),
                            _ => poly(&[(x, y - 4.4 * q), (x + 4.4 * q, y + 3. * q), (x - 4.4 * q, y + 3. * q)]),
                        };
                        pen.stroke(&sym, (1.4 * k).max(1.), c);
                    }
                }
            }
        },
    )
    .absolute()
    .size_full();

    let mut root = div().relative().flex_none().w(px(W * k)).h(px(H * k)).child(painted);
    // PlayStation's symbols are drawn with the shapes; what else is printed goes on top.
    {
        let letters = match glyphs {
            Glyphs::PlayStation => [""; 4],
            Glyphs::Nintendo => ["B", "A", "Y", "X"],
            Glyphs::Numbers => ["3", "2", "4", "1"],
            Glyphs::Xbox => ["A", "B", "X", "Y"],
        };
        for b in &g.buttons {
            let turned = if b.grip { turn } else { Turn::NONE };
            // A round button's letter fills it; a key of another shape gets its label in the
            // middle, smaller.
            let (x, y, r) = match &b.shape {
                &Shape::Circle(x, y, r) => {
                    let (x, y) = turned.at(x, y);
                    (x, y, r)
                }
                Shape::Path(ops) if b.label.is_some() => {
                    let (_, t0, _, bt) = extent(ops);
                    let (mx, my, wide) = label_spot(ops);
                    let (x, y) = turned.at(mx, my);
                    // As big as the row holds the label across, and no taller than before.
                    let chars = b.label.as_deref().map_or(1, |l| l.chars().count()).max(1) as f32;
                    (x, y, (wide * 0.85 / chars).min((bt - t0) * 0.4))
                }
                Shape::Path(_) => continue,
            };
            let text = match (&b.label, b.face) {
                (Some(l), _) => l.as_str(),
                (None, Some(i)) if !letters[i].is_empty() => letters[i],
                _ => continue,
            };
            let pressed = b.input.is_some_and(|x| held(&state, x));
            let color: Hsla = match b.face {
                _ if pressed => ink.on_lit,
                Some(i) if g.tint && matches!(glyphs, Glyphs::Xbox | Glyphs::Numbers) => rgb(XBOX_TINT[i]).into(),
                _ => ink.label,
            };
            root = root.child(
                div()
                    .absolute()
                    .left(px((x - r) * k))
                    .top(px((y - r) * k))
                    .size(px(2. * r * k))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(r * 1.05 * k))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(text.to_string()),
            );
        }
    }
    root.into_any_element()
}

/// A panel set into the body, or carried by the grip.
fn panel(pen: &mut Pen, style: &str, ops: &Ops, k: f32, ink: &Ink) {
    match style {
        "line" => pen.stroke(ops, (1.2 * k).max(0.6), ink.soft),
        "glow" => pen.stroke(ops, (2.2 * k).max(0.8), ink.lit.opacity(0.55)),
        "light" => pen.shape(ops, ink.lit.opacity(0.28), ink.lit.opacity(0.5)),
        "part" => pen.shape(ops, ink.part, ink.edge),
        // Written on the body, like the maker's name: quieter than what is on the buttons.
        "print" => pen.fill(ops, ink.label.opacity(0.6)),
        _ => pen.shape(ops, ink.shade, ink.soft),
    }
}

/// Where a flight stick's grip or a wheel is in this state, and whether it is moved or turned at
/// all.
fn grip_turn(g: &Pad, state: &PadState) -> (Turn, bool) {
    let Some(st) = g.sticks.first().filter(|s| s.grip.is_some()) else { return (Turn::NONE, false) };
    let (mx, my) = (state.axes[axis::LEFT_X] as f32 / 32768., state.axes[axis::LEFT_Y] as f32 / 32768.);
    if st.steer != 0. {
        return (Turn::new(st.x, st.y, (0., 0.), mx * st.steer), mx.abs() > 0.02);
    }
    let twist = state.axes[axis::RIGHT_X] as f32 / 32768.;
    let turn = Turn::new(st.x, st.y, (mx * st.reach(), my * st.reach()), twist * st.twist);
    (turn, mx.hypot(my) > 0.2 || twist.abs() > 0.2)
}

/// Where a drawing is shown, which decides what it shows besides the controller itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// On its tile on the home screen.
    Tile,
    /// On its page: turned over, the button being assigned outlined, touches played back.
    Page,
}

/// One controller's drawing as a view of its own, kept as drawn while nothing it shows changes.
/// A frame of live input redraws the drawings of the controllers that moved and leaves the
/// others, and frames that come from elsewhere (a caret blinking, the pointer over a button)
/// leave every drawing. Anything the window changes redraws them all, as before.
pub struct Drawing {
    key: PadKey,
    place: Place,
    scale: f32,
    model: Entity<crate::Model>,
    main: WeakEntity<MainView>,
    _subscriptions: [Subscription; 3],
}

impl Drawing {
    fn new(key: PadKey, place: Place, scale: f32, model: Entity<crate::Model>, cx: &mut Context<MainView>) -> Entity<Drawing> {
        let main = cx.entity();
        cx.new(|cx| Drawing {
            key,
            place,
            scale,
            _subscriptions: [
                cx.observe(&model, |_, _, cx| cx.notify()),
                cx.observe(&main, |_, _, cx| cx.notify()),
                cx.subscribe(&model, |this: &mut Drawing, _, moved: &crate::Moved, cx| {
                    if moved.0.contains(&this.key) {
                        cx.notify();
                    }
                }),
            ],
            model,
            main: main.downgrade(),
        })
    }

    /// Its size, which the window lays it out at without asking it.
    fn style(&self) -> gpui::StyleRefinement {
        let k = self.scale * UNIT;
        gpui::StyleRefinement::default().flex_none().w(px(W * k)).h(px(H * k))
    }
}

impl Render for Drawing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.model.read(cx).snapshot.clone();
        let (Some(pad), Some(main)) = (snap.pads.iter().find(|p| p.key == self.key), self.main.upgrade()) else {
            return div().into_any_element();
        };
        let (place, scale) = (self.place, self.scale);
        main.update(cx, |m, cx| match place {
            Place::Tile => controller(pad, scale, &m.theme),
            Place::Page => m.page_drawing(pad, scale, window, cx),
        })
    }
}

impl MainView {
    /// `pad`'s drawing at `place`, made once and kept while it is shown.
    pub fn drawing(&mut self, pad: &PadView, place: Place, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.clone();
        let view = self.drawings.entry((pad.key, place)).or_insert_with(|| Drawing::new(pad.key, place, scale, model, cx)).clone();
        let style = view.read(cx).style();
        view.cached(style).into_any_element()
    }

    /// Drops the drawings of controllers that left.
    pub fn forget_drawings(&mut self, snap: &open_controller_core::Snapshot) {
        self.drawings.retain(|(key, _), _| snap.pads.iter().any(|p| p.key == *key));
    }

    /// The drawing on a controller's page: from behind while a button on the back is being
    /// assigned or when turned over by hand, the button being assigned outlined, touches played
    /// back, and while it is being mapped, the part asked for.
    fn page_drawing(&mut self, pad: &PadView, scale: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let selected = self.page.editor.as_ref().map(|e| e.button);
        let has_back = back_view(pad).is_some();
        let back = has_back && self.page.back.unwrap_or_else(|| self.page.editor.as_ref().is_some_and(|e| on_back(pad, e.button)));
        match self.learning_pose(pad) {
            Some(input) => controller(&PadView { input, ..pad.clone() }, scale, &t),
            None if !window.is_window_active() || cx.reduce_motion() => {
                self.touch_animation = crate::touch_animation::Animation::default();
                controller_side(pad, scale, &t, crate::touch_animation::Frame::immediate(pad.input.touches), back, selected)
            }
            None => {
                let frame = self.touch_animation.frame(pad.key, pad.input.touches, std::time::Instant::now());
                if frame.animating {
                    window.request_animation_frame();
                }
                controller_side(pad, scale, &t, frame, back, selected)
            }
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_label_sits_in_the_middle_of_its_shape() {
        // A square's middle is its centre; an L's is inside the L, off its extent's centre.
        let sq = vec![Op::M(0., 0.), Op::L(10., 0.), Op::L(10., 10.), Op::L(0., 10.), Op::Z];
        assert_eq!(middle(&sq), (5., 5.));
        let l = vec![Op::M(0., 0.), Op::L(2., 0.), Op::L(2., 8.), Op::L(10., 8.), Op::L(10., 10.), Op::L(0., 10.), Op::Z];
        let (x, y) = middle(&l);
        assert!(x < 5. && y > 5., "({x}, {y})");
        // A shape wide on top and thin below: its label goes up, where it is wide.
        let drop = vec![Op::M(0., 0.), Op::L(10., 0.), Op::L(10., 4.), Op::L(6., 20.), Op::L(4., 20.), Op::L(0., 4.), Op::Z];
        let (x, y, wide) = label_spot(&drop);
        assert!((x - 5.).abs() < 0.5 && y < 5. && wide > 9., "({x}, {y}, {wide})");
        // A pill is about as wide over most of its height: its label goes in the middle, not at the
        // first of those rows.
        let pill = vec![
            Op::M(2., 0.),
            Op::L(18., 0.),
            Op::L(20., 3.),
            Op::L(20., 7.),
            Op::L(18., 10.),
            Op::L(2., 10.),
            Op::L(0., 7.),
            Op::L(0., 3.),
            Op::Z,
        ];
        let (x, y, _) = label_spot(&pill);
        assert!((x - 10.).abs() < 0.5 && (y - 5.).abs() < 0.5, "({x}, {y})");
    }

    #[test]
    fn back_buttons_turn_the_drawing_over_only_where_a_back_view_is_drawn() {
        use crate::demo::pad;
        use open_controller_core::PadKey;
        use open_controller_core::device::Brand;
        let u2 = pad(PadKey::Device(1), "8BitDo Ultimate 2 Wireless", Brand::EightBitDo, Family::EightBitDoFour, (0x2dc8, 0x6012));
        assert_eq!(back_view(&u2), Some("ultimate2Back"));
        for b in [extras::LEFT_PADDLE1, extras::RIGHT_PADDLE1, extras::LEFT_PADDLE2, extras::RIGHT_PADDLE2] {
            assert!(on_back(&u2, b), "{b}");
        }
        assert!(!on_back(&u2, button::SOUTH as u8) && !on_back(&u2, button::LEFT_SHOULDER as u8));
        let u3 = pad(PadKey::Device(2), "8BitDo Ultimate 3", Brand::EightBitDo, Family::EightBitDoFour, (0x2dc8, 0x202f));
        assert_eq!(back_view(&u3), None, "its back was not checked");
        let ds4 = pad(PadKey::Device(3), "DualShock 4", Brand::PlayStation, Family::DualShock4, (0x054c, 0x09cc));
        assert_eq!(back_view(&ds4), None);
        // Pressed, a button on the back turns it over and one on the front turns it back; the
        // bumpers, drawn on both sides, leave it as it is.
        let bit = |b: u32| 1u64 << b;
        assert_eq!(side_pressed(&u2, bit(u32::from(extras::LEFT_PADDLE2))), Some(true));
        assert_eq!(side_pressed(&u2, bit(button::SOUTH)), Some(false));
        assert_eq!(side_pressed(&u2, bit(button::DPAD_UP) | bit(u32::from(extras::RIGHT_PADDLE1))), Some(true), "the back wins");
        assert_eq!(side_pressed(&u2, bit(button::LEFT_SHOULDER) | bit(button::RIGHT_SHOULDER)), None);
        assert_eq!(side_pressed(&u2, 0), None);
        assert_eq!(side_pressed(&ds4, bit(button::SOUTH)), None, "no back view to turn to");
        // Every back view the app names is in pads.json, with buttons on it.
        for key in [
            "ultimate2Back",
            "ultimate2cBack",
            "sn30proBack",
            "dualsenseEdgeBack",
            "flydigiVaderBack",
            "flydigiApexBack",
            "gamesirG7ProBack",
            "gamesirCycloneBack",
        ] {
            let g = pads().get(key).unwrap_or_else(|| panic!("{key} missing"));
            assert!(g.buttons.iter().any(|b| b.input.is_some()), "{key} has no back buttons");
        }
    }
    use super::*;

    #[test]
    fn paths_parse() {
        let ops = parse("M10 20L30 40H50V60C1 2 3 4 5 6Zm1 1l2 2z");
        assert_eq!(ops.len(), 9);
        assert!(matches!(ops[3], Op::L(50., 60.)));
        assert!(matches!(ops[6], Op::M(x, y) if x == 11. && y == 21.), "relative to the start of the closed path");
        assert!(matches!(parse("M1-2L-3.5.5")[1], Op::L(x, y) if x == -3.5 && y == 0.5));
    }

    #[test]
    fn darkflame_by_its_name() {
        use open_controller_core::PadKey;
        let mut p = crate::demo::pad(PadKey::Slot(0), "Redragon Darkflame G820", Brand::Xbox, Family::Xbox, (0x045E, 0x028E));
        assert_eq!(look(&p), Look::DarkflameG820);
        assert_eq!(glyphs(&p, Look::DarkflameG820), Glyphs::PlayStation, "it prints PlayStation's symbols");
        // Over Bluetooth it says it is a DualShock 4, and is drawn as one.
        p = crate::demo::pad(PadKey::Slot(0), "Wireless Controller", Brand::PlayStation, Family::DualShock4, (0x054C, 0x05C4));
        assert_eq!(look(&p), Look::DualShock4);
    }

    #[test]
    fn eightbitdo_3106_is_the_first_ultimate_unless_it_says_pro_2() {
        use open_controller_core::PadKey;
        let ids = (0x2DC8, 0x3106);
        let mut p = crate::demo::pad(PadKey::Slot(0), "Ultimate Wireless Controller", Brand::EightBitDo, Family::EightBitDoPro2, ids);
        assert_eq!(look(&p), Look::Ultimate);
        assert_eq!(glyphs(&p, Look::Ultimate), Glyphs::Xbox);
        p.profiles.apply(open_controller_core::profile::Edit::Model(Some("8bitdo-ultimate-bluetooth".into())));
        assert_eq!(look(&p), Look::Traced("ultimateBluetooth"));
        assert_eq!(glyphs(&p, look(&p)), Glyphs::Nintendo, "B at the bottom, as printed on it");
        p.profiles.apply(open_controller_core::profile::Edit::Model(None));
        p.name = "8BitDo Pro 2 Wired Controller".into();
        assert_eq!(look(&p), Look::Sn30Pro);
    }

    #[test]
    fn a_chosen_model_is_drawn_as_itself() {
        use open_controller_core::PadKey;
        use open_controller_core::profile::Edit;
        let mut p =
            crate::demo::pad(PadKey::Slot(0), "Nintendo Switch Pro Controller", Brand::Nintendo, Family::SwitchPro, (0x057E, 0x2009));
        assert_eq!(look(&p), Look::SwitchPro);
        p.profiles.apply(Edit::Model(Some("onikuma-c1".into())));
        assert_eq!(look(&p), Look::Traced("onikumaC1"));
        assert_eq!(glyphs(&p, look(&p)), Glyphs::Nintendo, "X on top, as printed on it");
    }

    #[test]
    fn a_switch_pad_on_xinput_prints_nintendos_letters() {
        use open_controller_core::PadKey;
        let p = crate::demo::pad(PadKey::Slot(0), "Deltaco GAM-198", Brand::Xbox, Family::SwitchPro, (0x413D, 0x2131));
        assert_eq!(look(&p), Look::SwitchPro);
        assert_eq!(glyphs(&p, look(&p)), Glyphs::Nintendo, "B at the bottom, as the page's labels say");
    }

    #[test]
    fn a_flight_stick_is_drawn_as_one_and_its_grip_follows_the_stick() {
        use open_controller_core::PadKey;
        let mut p = crate::demo::pad(PadKey::Device(1), "T.16000M", Brand::Other, Family::Other, (0x044F, 0xB10A));
        assert_eq!(look(&p), Look::Generic);
        p.form = Form::FlightStick;
        assert_eq!(look(&p), Look::Traced(FLIGHT_STICK), "any flight stick, its own drawing or not");
        let g = pad_for(look(&p));
        let st = &g.sticks[0];
        let (rest, moved) = grip_turn(g, &PadState::default());
        assert!(!moved && rest.at(10., 20.) == (10., 20.));
        let mut state = PadState::default();
        state.axes[axis::RIGHT_X] = 32767;
        let (twisted, moved) = grip_turn(g, &state);
        let (x, y) = twisted.at(st.x, st.y);
        assert!(moved && (x - st.x).abs() < 1e-3 && (y - st.y).abs() < 1e-3, "it turns about its pivot");
        assert!(twisted.at(st.x, st.y - 100.).0 > st.x, "twisted right, its tip goes right");
        state.axes[axis::RIGHT_X] = 0;
        state.axes[axis::LEFT_Y] = -32768;
        assert!(grip_turn(g, &state).0.at(st.x, st.y).1 < st.y, "pushed forward, it leans up the picture");
        assert_eq!(g.levers.len(), 1, "the throttle");
    }

    #[test]
    fn a_wheel_is_drawn_as_one_and_turns_with_the_steering() {
        use open_controller_core::PadKey;
        let mut p = crate::demo::pad(PadKey::Slot(12), "Logitech G29", Brand::Other, Family::Other, (0x046D, 0xC24F));
        assert_eq!(look(&p), Look::Traced(WHEEL), "its own drawing");
        assert_eq!(glyphs(&p, look(&p)), Glyphs::PlayStation);
        let g = pad_for(look(&p));
        let st = &g.sticks[0];
        let mut state = PadState::default();
        state.axes[axis::LEFT_X] = -32768;
        state.axes[axis::LEFT_Y] = -32768;
        let (turned, moved) = grip_turn(g, &state);
        assert!(moved && turned.at(st.x, st.y) == (st.x, st.y), "it turns about its hub and does not lean");
        let (x, y) = turned.at(st.x, st.y - 100.);
        assert!((x - (st.x - 100.)).abs() < 1e-2 && (y - st.y).abs() < 1e-2, "full left is a turn and a quarter, its top then on the left");
        assert!(!g.grip_panels.is_empty() && g.levers.iter().all(|l| !l.2), "its plate turns with it, its pedals have no handle");
        // Another maker's wheel is drawn as the G29, with its own maker's letters.
        p = crate::demo::pad(PadKey::Slot(12), "Thrustmaster Ferrari 458", Brand::Xbox, Family::Xbox, (0x24C6, 0x5B00));
        p.form = Form::Wheel;
        assert_eq!(look(&p), Look::Traced(WHEEL));
        assert_eq!(glyphs(&p, look(&p)), Glyphs::Xbox);
    }

    #[test]
    fn the_apex_2_is_drawn_as_itself_front_and_back() {
        use open_controller_core::PadKey;
        use open_controller_core::extras::{self, Art};
        let mut p = crate::demo::pad(PadKey::Slot(13), "Flydigi Apex 2", Brand::Other, Family::FlydigiApex2, (0x04B4, 0x2412));
        assert_eq!(look(&p), Look::Traced(APEX2));
        assert_eq!(glyphs(&p, look(&p)), Glyphs::Xbox);
        assert_eq!(back_view(&p), Some("flydigiApex2Back"));
        let front = pad_for(look(&p));
        let back = pads().get("flydigiApex2Back").unwrap();
        let on = |g: &Pad, b: u8| g.buttons.iter().any(|x| x.input == Some(u32::from(b)));
        for b in [extras::MISC2, extras::MISC3, extras::MISC6] {
            assert!(on(front, b) && !on(back, b), "{b} on the front");
        }
        for b in [extras::RIGHT_PADDLE1, extras::LEFT_PADDLE1, extras::RIGHT_PADDLE2, extras::LEFT_PADDLE2, extras::MISC4, extras::MISC5] {
            assert!(on(back, b) && on_back(&p, b), "{b} on the back");
        }
        let names: Vec<_> = [extras::MISC2, extras::MISC3, extras::MISC4, extras::MISC5]
            .iter()
            .map(|&b| extras::printed_name(Family::FlydigiApex2, Art::Offset, b))
            .collect();
        assert_eq!(names, [Some("C"), Some("Z"), Some("M6"), Some("M5")]);
        // A Vader on the same ids keeps the generic drawing.
        p.family = Family::Flydigi;
        p.name = "Flydigi Vader 2".into();
        assert_eq!(look(&p), Look::Generic);
    }

    #[test]
    fn every_look_is_drawn() {
        let all = pads();
        let traced = models::DRAWINGS.iter().map(|r| Look::Traced(r.2)).chain(models::ALIASES.iter().map(|a| Look::Traced(a.5)));
        for l in Look::ALL.into_iter().chain(traced) {
            let p = all.get(l.key()).unwrap_or_else(|| panic!("{l:?} has no drawing in pads.json"));
            assert!(p.body.len() > 4 && p.body.iter().any(|o| matches!(o, Op::Z)), "{l:?}: a closed outline");
            // A Joy-Con on its own has one stick, and its arrows are its face buttons.
            let single = matches!(l, Look::JoyConLeft | Look::JoyConRight);
            if matches!(l, Look::Traced(_)) {
                assert!(matches!(p.glyphs.as_deref(), Some("xbox" | "ps" | "nintendo" | "numbers")), "{l:?}: glyphs");
            } else {
                assert_eq!(
                    p.sticks.len(),
                    if l == Look::Retro {
                        0
                    } else if single {
                        1
                    } else {
                        2
                    },
                    "{l:?}: sticks"
                );
            }
            for name in p.buttons.iter().filter_map(|b| b.icon.as_deref()) {
                assert!(icon(name, 0., 0., 1.).is_some(), "{l:?}: no symbol called {name}");
            }
            // A Genesis pad has three face buttons; every other look has all four.
            let faces: &[&str] = if l == Look::Traced("genesis3b") { &["south", "east"] } else { &["south", "east", "west", "north"] };
            let dpad: &[&str] = if single || p.sticks.first().is_some_and(|s| s.dpad) { &[] } else { &["up", "down", "left", "right"] };
            for &input in faces.iter().chain(dpad) {
                let i = super::input(input);
                assert!(p.buttons.iter().any(|b| b.input == i), "{l:?}: {input}");
            }
        }
    }
}
