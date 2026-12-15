"""Draws every look in pads.json as the app does, side by side: preview.py PADS.json OUT.png [look ...]

A wheel is drawn as it stands and turned by STEER degrees, when that is set in the environment."""
import json
import math
import os
import re
import sys

import pymupdf
from PIL import Image

FACE = ("south", "east", "west", "north")
LETTERS = {"xbox": "ABXY", "nintendo": "BAYX", "numbers": "3241"}
# The looks the app picks by the controller's family say nothing about what is printed on them.
FAMILY = {"dualsense": "ps", "dualsenseEdge": "ps", "ds4": "ps", "ds3": "ps", "g820": "ps",
          "switchPro": "nintendo", "joycons": "nintendo", "joyconLeft": "nintendo", "joyconRight": "nintendo",
          "sn30pro": "nintendo", "retro": "nintendo"}


def points(d):
    """The x and y of every point of an absolute path of M, L, H, V, C and Z."""
    xs, ys, x, y = [], [], 0.0, 0.0
    for cmd, args in re.findall(r"([MLHVCZ])([^MLHVCZ]*)", d):
        n = [float(v) for v in re.findall(r"-?\d*\.?\d+", args)]
        if cmd == "H":
            x = n[-1]
        elif cmd == "V":
            y = n[-1]
        elif n:
            x, y = n[-2], n[-1]
        if cmd != "Z":
            xs.append(x)
            ys.append(y)
    return xs, ys


def panels(ps, edge, soft, part):
    o = []
    for pn in ps:
        st = pn["style"]
        if st == "line":
            o.append(f'<path d="{pn["d"]}" fill="none" stroke="{soft}" stroke-width="1.2"/>')
        elif st == "glow":
            o.append(f'<path d="{pn["d"]}" fill="none" stroke="#60cdff" stroke-opacity="0.55" stroke-width="2.2"/>')
        elif st == "light":
            o.append(f'<path d="{pn["d"]}" fill="#60cdff" fill-opacity="0.28" stroke="#60cdff" stroke-opacity="0.5"/>')
        elif st == "print":
            o.append(f'<path d="{pn["d"]}" fill="#aeb6c1" fill-opacity="0.6" fill-rule="evenodd"/>')
        elif st == "part":
            o.append(f'<path d="{pn["d"]}" fill="{part}" stroke="{edge}"/>')
        else:
            o.append(f'<path d="{pn["d"]}" fill="black" fill-opacity="0.28" stroke="{soft}"/>')
    return o


def svg(p, glyphs=None):
    glyphs = p.get("glyphs") or glyphs or "xbox"
    o = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 280" width="800" height="560">',
         '<defs><linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3d4048"/><stop offset="1" stop-color="#2a2c32"/></linearGradient></defs>',
         '<rect width="400" height="280" fill="#1a1b1f"/>']
    edge, soft, part = "#5a5d63", "#44474d", "#16171a"
    for d in p.get("triggers", []):
        o.append(f'<path d="{d}" fill="{part}" stroke="{edge}"/>')
    for d in p.get("bumpers", []):
        o.append(f'<path d="{d}" fill="{part}" stroke="{edge}"/>')
    o.append(f'<path d="{p["body"]}" fill="#34363c" stroke="{edge}"/>')
    set_in = [pn for pn in p.get("panels", []) if not pn.get("grip")]
    o += panels([pn for pn in set_in if pn["style"] != "print"], edge, soft, part)
    for x, y, r in p.get("dots", []):
        o.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{soft}"/>')
    if "touchpad" in p:
        o.append(f'<path d="{p["touchpad"]}" fill="{part}" stroke="{edge}"/>')
    o += panels([pn for pn in set_in if pn["style"] == "print"], edge, soft, part)
    for lv in p.get("levers", []):
        o.append(f'<path d="{lv["d"]}" fill="{part}" stroke="{edge}"/>')
    for s in p.get("sticks", []):
        x, y, r = s["circle"]
        if "ring" in s:
            o.append(f'<circle cx="{x}" cy="{y}" r="{s["ring"][0]}" fill="none" stroke="{soft}" stroke-width="{s["ring"][1]}"/>')
        o.append(f'<circle cx="{x}" cy="{y}" r="{s.get("well", r * 1.18)}" fill="black" fill-opacity="0.28" stroke="{soft}"/>')
        o.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="#3d4048" stroke="{edge}"/>')
        o.append(f'<circle cx="{x}" cy="{y}" r="{r * 0.62}" fill="none" stroke="{soft}"/>')
    grips = [s for s in p.get("sticks", []) if "grip" in s]
    o += buttons([b for b in p.get("buttons", []) if not b.get("grip")], edge, part, glyphs)
    for s in grips:
        x, y, _ = s["circle"]
        turn = float(os.environ.get("STEER", 0)) if "steer" in s else 0
        o.append(f'<g transform="rotate({turn} {x} {y})">')
        o.append(f'<path d="{s["grip"]}" fill="url(#b)" stroke="{edge}"/>')
        o += panels([pn for pn in p.get("panels", []) if pn.get("grip")], edge, soft, part)
        o += buttons([b for b in p.get("buttons", []) if b.get("grip")], edge, part, glyphs)
        o.append("</g>")
    o.append("</svg>")
    return "\n".join(o)


# Stadia's mark, one unit wide round its middle.
STADIA = "M-0.492 -0.139C-0.497 -0.135 -0.5 -0.129 -0.5 -0.123L-0.5 -0.122C-0.5 -0.12 -0.499 -0.117 -0.498 -0.114L-0.403 0.102C-0.398 0.112 -0.387 0.117 -0.377 0.113C-0.315 0.091 -0.098 0.02 0.043 0.058C0.043 0.058 -0.098 0.066 -0.226 0.166C-0.233 0.172 -0.235 0.182 -0.232 0.19C-0.221 0.214 -0.2 0.26 -0.189 0.287L-0.172 0.326C-0.168 0.335 -0.156 0.336 -0.15 0.328C-0.12 0.283 -0.07 0.261 -0.022 0.241C0.027 0.221 0.079 0.206 0.131 0.197C0.187 0.188 0.244 0.185 0.301 0.19C0.31 0.191 0.319 0.185 0.322 0.176L0.365 0.038C0.367 0.03 0.365 0.021 0.358 0.016C0.309 -0.019 0.118 -0.136 -0.217 -0.089C-0.217 -0.089 0.069 -0.254 0.433 -0.073C0.444 -0.067 0.457 -0.073 0.461 -0.085L0.499 -0.207C0.5 -0.209 0.5 -0.211 0.5 -0.212L0.5 -0.213C0.5 -0.22 0.496 -0.226 0.49 -0.23C0.444 -0.256 0.29 -0.333 0.077 -0.333C-0.086 -0.333 -0.283 -0.288 -0.492 -0.139Z"

# GameSir's mark, the same.
GAMESIR = "M0.211 0.113L0.098 0.078L0.255 0.044L0.211 0.113ZM0.299 -0.029C0.216 -0.01 0.137 0.005 0.054 0.024C0.049 0.039 0.039 0.054 0.034 0.074C-0.024 0.093 -0.044 0.123 -0.064 0.157C-0.01 0.123 0.039 0.132 0.059 0.147C0.064 0.172 0.073 0.265 0.029 0.348C-0.201 0.358 -0.328 0.157 -0.294 -0.015C-0.324 0 -0.338 0.015 -0.358 0.029C-0.358 0.029 -0.363 -0.127 -0.221 -0.245C-0.25 -0.255 -0.294 -0.255 -0.294 -0.255C-0.24 -0.323 -0.118 -0.402 0.024 -0.392C0.024 -0.392 0.005 -0.426 -0.015 -0.451C0.157 -0.456 0.314 -0.392 0.426 -0.265C0.333 -0.407 0.181 -0.5 0.005 -0.5C-0.27 -0.5 -0.49 -0.269 -0.49 0.005C-0.49 0.279 -0.27 0.5 0.005 0.5C0.24 0.5 0.441 0.338 0.49 0.118C0.451 0.044 0.392 -0.005 0.299 -0.029ZM0.338 -0.275C0.338 -0.225 0.328 -0.152 0.314 -0.093L0.005 -0.024C-0.064 -0.073 -0.167 -0.108 -0.28 -0.073C-0.255 -0.142 -0.191 -0.216 -0.103 -0.255C-0.118 -0.265 -0.142 -0.275 -0.167 -0.284C-0.069 -0.338 0.029 -0.343 0.108 -0.323C0.108 -0.323 0.098 -0.353 0.083 -0.387C0.191 -0.368 0.284 -0.319 0.338 -0.275Z"


def icon(name, x, y, r):
    """A small button's symbol, as the app's art.rs draws it."""
    ink = "#aeb6c1"

    def lines(d, w=1):
        return f'<path d="{d}" fill="none" stroke="{ink}" stroke-width="{w}"/>'

    def box(x0, y0, w, h, rr):
        return f'<rect x="{x + r * x0}" y="{y + r * y0}" width="{r * w}" height="{r * h}" rx="{r * rr}"'

    def discs(*at):
        return "".join(f'<circle cx="{x + r * a}" cy="{y + r * b}" r="{r * c}" fill="{ink}"/>' for a, b, c in at)

    def strokes(*at):
        return lines("".join("M" + "L".join(f"{x + r * a} {y + r * b}" for a, b in s) for s in at))

    def ring(c):
        return f'<circle cx="{x}" cy="{y}" r="{r * c}" fill="none" stroke="{ink}"/>'

    if name == "minus":
        return box(-0.45, -0.11, 0.9, 0.22, 0.05) + f' fill="{ink}"/>'
    if name == "plus":
        return box(-0.45, -0.11, 0.9, 0.22, 0) + f' fill="{ink}"/>' + box(-0.11, -0.45, 0.22, 0.9, 0) + f' fill="{ink}"/>'
    if name == "square":
        return box(-0.36, -0.36, 0.72, 0.72, 0.14) + f' fill="{ink}"/>'
    if name == "mic":
        return box(-0.5, -0.12, 1, 0.24, 0.12) + f' fill="{ink}"/>'
    if name == "star":
        pts = [(math.sin(math.pi * i / 5), -math.cos(math.pi * i / 5), 0.25 if i % 2 else 0.55) for i in range(10)]
        return f'<polygon points="{" ".join(f"{x + r * c * a},{y + r * c * b}" for a, b, c in pts)}" fill="{ink}"/>'
    if name == "home":
        pts = [(0, -0.5), (0.5, -0.05), (0.32, -0.05), (0.32, 0.45), (-0.32, 0.45), (-0.32, -0.05), (-0.5, -0.05)]
        return f'<polygon points="{" ".join(f"{x + r * a},{y + r * b}" for a, b in pts)}" fill="{ink}"/>'
    if name in ("ring", "ps"):
        return ring({"ring": 0.74, "ps": 0.5}[name])
    if name == "capture":
        return ring(0.46) + discs((0, 0, 0.16))
    if name == "xbox":
        return ring(0.62) + strokes([(-0.36, -0.36), (0.36, 0.36)], [(0.36, -0.36), (-0.36, 0.36)])
    if name in ("left", "right"):
        s = -1 if name == "left" else 1
        return f'<polygon points="{" ".join(f"{x + r * a * s},{y + r * b}" for a, b in ((-0.3, -0.42), (0.45, 0), (-0.3, 0.42)))}" fill="{ink}"/>'
    if name == "menu":
        return strokes(*([(-0.42, b), (0.42, b)] for b in (-0.28, 0, 0.28)))
    if name == "view":
        return "".join(box(a, b, 0.55, 0.44, 0.08) + f' fill="none" stroke="{ink}"/>' for a, b in ((-0.42, -0.12), (-0.13, -0.32)))
    if name == "share":
        return strokes([(0, -0.4), (0, 0.12)], [(-0.2, -0.2), (0, -0.4), (0.2, -0.2)], [(-0.42, 0), (-0.42, 0.36), (0.42, 0.36), (0.42, 0)])
    if name == "dots":
        return discs((-0.4, 0, 0.14), (0, 0, 0.14), (0.4, 0, 0.14))
    if name == "assistant":
        return discs((-0.3, -0.24, 0.3), (0.22, -0.02, 0.14), (0.5, -0.3, 0.1), (0.17, 0.42, 0.18))
    if name == "frame":
        return strokes(*([(a * 0.48, b * 0.16), (a * 0.48, b * 0.48), (a * 0.16, b * 0.48)] for a in (-1, 1) for b in (-1, 1)))
    if name == "stadia":
        return f'<path d="{STADIA}" transform="translate({x} {y}) scale({r * 1.15})" fill="{ink}"/>'
    if name == "gamesir":
        return f'<path d="{GAMESIR}" transform="translate({x} {y}) scale({r * 1.4})" fill="{ink}" fill-rule="evenodd"/>'
    raise SystemExit(f"no icon called {name}")


def symbol(b, x, y, r):
    """The symbol on a button: its own mark, or one of the icons."""
    if b.get("mark"):
        return f'<path d="{b["mark"]}" transform="translate({x} {y}) scale({r * 1.4})" fill="#aeb6c1" fill-rule="evenodd"/>'
    return icon(b["icon"], x, y, r)


def icon_spot(d):
    """A button's middle, and 1.4 times the distance from there to its nearest edge."""
    xs, ys = points(d)
    x, y = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
    near = []
    for ax, ay, bx, by in zip(xs, ys, xs[1:] + xs[:1], ys[1:] + ys[:1]):
        dx, dy = bx - ax, by - ay
        t = min(1, max(0, ((x - ax) * dx + (y - ay) * dy) / max(dx * dx + dy * dy, 1e-6)))
        near.append(math.hypot(x - ax - t * dx, y - ay - t * dy))
    return x, y, min(near) * 1.4


def playstation(name, x, y, r):
    """PlayStation's symbol for a face button."""
    q = r / 10.5
    d = {
        "south": f"M{x - 3.6 * q} {y - 3.6 * q}L{x + 3.6 * q} {y + 3.6 * q}M{x + 3.6 * q} {y - 3.6 * q}L{x - 3.6 * q} {y + 3.6 * q}",
        "west": f"M{x - 3.6 * q} {y - 3.6 * q}h{7.2 * q}v{7.2 * q}h{-7.2 * q}Z",
        "north": f"M{x} {y - 4.6 * q}L{x + 4.4 * q} {y + 3 * q}L{x - 4.4 * q} {y + 3 * q}Z",
    }.get(name)
    ink = 'fill="none" stroke="#aeb6c1" stroke-width="1.2"'
    return f'<path d="{d}" {ink}/>' if d else f'<circle cx="{x}" cy="{y}" r="{4.2 * q}" {ink}/>'


def buttons(bs, edge, part, glyphs):
    o = []
    for b in bs:
        if b.get("label") and "d" in b:
            o.append(f'<path d="{b["d"]}" fill="{part}" stroke="{edge}"/>')
            xs, ys = points(b["d"])
            x, y, r = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2, min(max(xs) - min(xs), max(ys) - min(ys)) / 2
            o.append(f'<text x="{x}" y="{y + r * 0.36}" text-anchor="middle" font-size="{r}" font-family="Arial" font-weight="bold" fill="#aeb6c1">{b["label"]}</text>')
            continue
        if "circle" in b:
            x, y, r = b["circle"]
            o.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{part}" stroke="{edge}"/>')
            if b.get("label"):
                o.append(f'<text x="{x}" y="{y + r * 0.36}" text-anchor="middle" font-size="{r}" font-family="Arial" font-weight="bold" fill="#aeb6c1">{b["label"]}</text>')
            elif b["input"] in FACE and glyphs == "ps":
                o.append(playstation(b["input"], x, y, r))
            elif b["input"] in FACE:
                o.append(f'<text x="{x}" y="{y + r * 0.36}" text-anchor="middle" font-size="{r}" font-family="Arial" font-weight="bold" fill="#aeb6c1">{LETTERS[glyphs][FACE.index(b["input"])]}</text>')
            elif b.get("icon") or b.get("mark"):
                o.append(symbol(b, x, y, r))
        elif "d" in b:
            o.append(f'<path d="{b["d"]}" fill="{part}" stroke="{edge}"/>')
            if b.get("icon") or b.get("mark"):
                o.append(symbol(b, *icon_spot(b["d"])))
    return o


def draw(p, glyphs=None):
    """A look as an 800 by 560 picture."""
    pm = pymupdf.open(stream=svg(p, glyphs).encode(), filetype="svg")[0].get_pixmap(alpha=False)
    return Image.frombytes("RGB", (pm.width, pm.height), pm.samples)


if __name__ == "__main__":
    pads = json.load(open(sys.argv[1], encoding="utf-8"))
    ims = [draw(pads[n], FAMILY.get(n)) for n in sys.argv[3:] or list(pads)]
    cols = min(3, len(ims))
    rows = (len(ims) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * 800, rows * 560), "black")
    for i, im in enumerate(ims):
        sheet.paste(im, ((i % cols) * 800, (i // cols) * 560))
    sheet.save(sys.argv[2])
