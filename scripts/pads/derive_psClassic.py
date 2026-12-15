"""The original PlayStation controller, as the PlayStation Classic's, from two pictures:

- its face from "PlayStation Classic Controller.jpg" on Wikimedia Commons (MarcelBuehner,
  CC BY-SA 4.0). Everything printed or pressed on the front lies in one plane, so the photo, taken
  from a little below, is laid flat by the homography that makes the two crosses sunk into it
  square, level and equal;
- its outline from the front view on the cover of Sony's PlayStation Classic manual (SCPH-1000R),
  scaled to the same distance between the two crosses, and the inner sides of the grips and the
  bridge between them from a straight picture of the pad ("Playstation kontrol kumandası-1994.jpg" on
  Commons), which the rest of the outline meets within 3 pixels of 2000. The grips end about one
  half-distance between the crosses behind the face: a photo from near or from below, as most are,
  shows them longer and straighter than they are, and no homography of it is right for them.

L1 and R1 show above the body as the photo has them; L2 and R2, hidden behind, are drawn by hand.

    python derive_psClassic.py COMMONS_JPG SOURCE_DIR looks/psClassic.json

writes SOURCE_DIR/front.png, the outline the look traces, SOURCE_DIR/flat.png, the photo laid flat
its overlay is checked against, and the look; trace it from SOURCE_DIR.
"""
import json
import math
import sys
from pathlib import Path

import cv2
import numpy as np

W, H = 2000, 1500
# The middle between the two crosses on the flat picture, and half the distance between them.
CX, CY, HALF = 1000, 560, 520
# The corners of the two crosses on the photo, from the top left one, clockwise.
LEFT = [(585.4, 650), (728, 655.4), (719, 762.5), (842.5, 772), (831, 909.6), (702, 901), (691.7, 1019), (542.5, 1013.8), (553, 895), (430.4, 890), (448, 754), (573, 757.5)]
RIGHT = [(1471.7, 685.8), (1615.4, 690.8), (1615, 804.6), (1750, 815.8), (1750, 952.5), (1611, 942), (1611, 1068), (1462.5, 1060.8), (1464, 938), (1327, 931.7), (1333, 795), (1469.6, 800.4)]

photo_path, source_dir, look_path = sys.argv[1], Path(sys.argv[2]), sys.argv[3]


def cross(reach, half):
    a, b = reach, half
    return [(-b, -a), (b, -a), (b, -b), (a, -b), (a, b), (b, b), (b, a), (-b, a), (-b, b), (-a, b), (-a, -b), (-b, -b)]


def flat(reach, half):
    """The homography from the flat picture to the photo for crosses of this size, and its error."""
    there = np.float32([(CX + s * HALF + x, CY + y) for s in (-1, 1) for x, y in cross(reach, half)])
    here = np.float32(LEFT + RIGHT)
    m, _ = cv2.findHomography(there, here)
    return m, float(np.abs(cv2.perspectiveTransform(there[None], m)[0] - here).mean())


# The size of the crosses that fits best.
REACH, ARM = min(((a, b) for a in range(220, 250) for b in range(78, 93)), key=lambda p: flat(*p)[1])
to_photo, off = flat(REACH, ARM)
picture = cv2.warpPerspective(cv2.imread(photo_path), to_photo, (W, H), flags=cv2.INTER_CUBIC | cv2.WARP_INVERSE_MAP)
print("crosses", REACH, ARM, "off by", round(off, 2), "pixels")

r1 = lambda v: round(float(v), 1)


def arc(x, y, r, a, b, n):
    return [(x + r * math.cos(math.radians(a + (b - a) * k / n)), y + r * math.sin(math.radians(a + (b - a) * k / n))) for k in range(n + 1)]


def line(a, b, n):
    return [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n + 1)]


def soft(points, radius):
    """A polygon with its corners rounded off, one radius for all or one for each."""
    out = []
    for k, p in enumerate(points):
        r = radius[k] if isinstance(radius, list) else radius
        a, b = np.subtract(points[k - 1], p), np.subtract(points[(k + 1) % len(points)], p)
        a, b = a / np.hypot(*a), b / np.hypot(*b)
        turn = math.acos(max(-1.0, min(1.0, float(a @ b))))
        cut = r / math.tan(turn / 2)
        p0, p1 = np.array(p) + a * cut, np.array(p) + b * cut
        for t in np.linspace(0, 1, 6):
            q = (1 - t) ** 2 * p0 + 2 * t * (1 - t) * np.array(p) + t * t * p1
            out.append([r1(q[0]), r1(q[1])])
    return out


def svg(points):
    return "M" + "L".join(f"{r1(x)} {r1(y)}" for x, y in points) + "Z"


def ring(x, y, r):
    k = 0.5523 * r
    q = lambda *v: " ".join(f"{a:.1f}" for a in v)
    return f"M{q(x - r, y)}C{q(x - r, y - k, x - k, y - r, x, y - r)}C{q(x + k, y - r, x + r, y - k, x + r, y)}C{q(x + r, y + k, x + k, y + r, x, y + r)}C{q(x - k, y + r, x - r, y + k, x - r, y)}Z"


# The right half of the outline, from the middle of the top edge round to the middle of the
# bottom one. x from the middle.
PLATE = (HALF, 566, 307)
GRIP = (711, 1058, 202)
INNER = (704, 1046, 214.5)
hump = [(350, 309), (361, 262), (369, 220), (379, 192), (398, 172), (425, 160), (470, 151), (520, 148)]
hump += [(2 * HALF - x, y) for x, y in hump[-2::-1]]
right = line((0, 330), (322, 330), 8) + hump
right += arc(*PLATE, -56, -9, 14)
# The side of the grip, from the round plate to the grip's round end, and its inner side.
right += line(arc(*PLATE, -9, -9, 1)[0], arc(*GRIP, -9, -9, 1)[0], 6)[1:]
right += arc(*GRIP, -9, 88, 19)[1:]
right += arc(*INNER, 91, 148, 12)
right += line(right[-1], (327, 850), 6)[1:]
right += [(318, 836), (306, 824), (290, 816), (266, 812), (240, 811), (200, 811), (0, 811)]
outline = [(CX + x, y) for x, y in right] + [(CX - x, y) for x, y in right[::-1]]
shape = np.full((H * 2, W * 2), 255, np.uint8)
cv2.fillPoly(shape, [np.int32(np.round(np.array(outline) * 2))], 120)
source_dir.mkdir(parents=True, exist_ok=True)
cv2.imwrite(str(source_dir / "front.png"), cv2.resize(shape, (W, H), interpolation=cv2.INTER_AREA))
cv2.imwrite(str(source_dir / "flat.png"), picture)


def printed(x0, y0, x1, y1, level, blur, least=14):
    """What is printed on the body inside a box: darker than the plastic round it."""
    z = 6
    g = picture.min(axis=2).astype(np.float32)
    part = cv2.GaussianBlur(g, (0, 0), blur)[y0:y1, x0:x1]
    ground = cv2.GaussianBlur(cv2.dilate(part, np.ones((31, 31))), (0, 0), 12)
    part = cv2.resize(part / ground, None, fx=z, fy=z, interpolation=cv2.INTER_CUBIC)
    m = (part < level).astype(np.uint8)
    cs, _ = cv2.findContours(m, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    d = ""
    for c in cs:
        if cv2.contourArea(c) < least * z * z:
            continue
        c = c[:, 0].astype(np.float32)
        s = 4
        c = sum(np.roll(c, k, 0) for k in range(-s, s + 1)) / (2 * s + 1)
        q = cv2.approxPolyDP(c[:, None], 0.5 * z, True)[:, 0]
        if len(q) > 2:
            d += svg([(x0 + x / z, y0 + y / z) for x, y in q])
    return {"d": d, "style": "print"}


def bow(x, y, rx, ry, a, b, n=10):
    return [(x + rx * math.cos(math.radians(a + (b - a) * k / n)), y + ry * math.sin(math.radians(a + (b - a) * k / n))) for k in range(n + 1)]


# The letters under the small buttons and on the shoulders as strokes, in a box one by one: too
# worn and too faint on the photo to trace, and these are theirs.
STROKES = {
    "S": [bow(0.5, 0.26, 0.46, 0.26, -25, -270, 12) + bow(0.5, 0.76, 0.48, 0.24, -90, 155, 12)],
    "E": [[(1, 0), (0, 0), (0, 1), (1, 1)], [(0, 0.48), (0.92, 0.48)]],
    "L": [[(0, 0), (0, 1), (1, 1)]],
    "C": [bow(0.5, 0.5, 0.5, 0.5, -38, -322, 18)],
    "T": [[(0, 0), (1, 0)], [(0.5, 0), (0.5, 1)]],
    "A": [[(0, 1), (0.5, 0), (1, 1)], [(0.18, 0.66), (0.82, 0.66)]],
    "R": [[(0, 1), (0, 0), (0.6, 0)] + bow(0.62, 0.26, 0.34, 0.26, -90, 90, 8) + [(0, 0.52)], [(0.6, 0.52), (0.98, 1)]],
}


def lettered(word, x, y, wide, tall, step, thick, style="print"):
    """A word whose first letter's strokes start at x, y, each letter `step` from the one before."""
    z = 12
    m = np.zeros((int((tall + 20) * z), int((step * len(word) + 30) * z)), np.uint8)
    for k, c in enumerate(word):
        for s in STROKES[c]:
            at = [(int((10 + step * k + wide * u) * z), int((10 + tall * v) * z)) for u, v in s]
            cv2.polylines(m, [np.int32(at)], False, 1, int(thick * z), cv2.LINE_8)
    cs, _ = cv2.findContours(m, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    return {"d": "".join(svg([(x - 10 + px / z, y - 10 + py / z) for px, py in cv2.approxPolyDP(c, 0.25 * z, True)[:, 0]]) for c in cs), "style": style}


def key(turns):
    """One key of the d-pad, its point towards the middle."""
    pts = soft([(-57, -165), (57, -165), (57, -84), (0, -32), (-57, -84)], [15, 15, 14, 14, 14])
    for _ in range(turns):
        pts = [[-y, x] for x, y in pts]
    return [[r1(CX - HALF + x), r1(CY + y)] for x, y in pts]


def arrow(turns):
    pts = [(-28, -187), (0, -213), (28, -187)]
    for _ in range(turns):
        pts = [(-y, x) for x, y in pts]
    return {"d": svg([(CX - HALF + x, CY + y) for x, y in pts]), "style": "line"}


def both(points):
    """A part on the left and the same on the right, from the middle of its shoulder."""
    return [{"poly": [[r1(CX + s * HALF + s * x), r1(y)] for x, y in points]} for s in (-1, 1)]


def cap(wide, top, foot):
    """The top of a shoulder button, showing above the body."""
    half = [(wide, foot), (wide, top + 34), (wide - 6, top + 20), (wide - 20, top + 10), (wide * 0.5, top + 3), (0, top)]
    return half + [(-x, y) for x, y in half[-2::-1]]


FACE = 152
look = {
    "source": f"img:front.png:0,0,{W},{H}",
    "photo": f"img:flat.png:0,0,{W},{H}",
    "width": W,
    "ink": 200,
    "ink_mode": "photo",
    "line": 2,
    "body_open": 3,
    "smooth": 11,
    "epsilon": 0.8,
    "bumpers_behind": True,
    "bumpers": both(cap(112, 112, 190)),
    "triggers": both(cap(94, 84, 150)),
    "buttons": [
        *({"input": i, "at": [CX + HALF + FACE * x, CY - 2 + FACE * y, 68]} for i, x, y in (("south", 0, 1), ("east", 1, 0), ("west", -1, 0), ("north", 0, -1))),
        *({"input": i, "poly": key(k), "corners": False} for k, i in enumerate(("up", "right", "down", "left"))),
        {"input": "back", "poly": soft([(850, 656), (940, 656), (940, 720), (850, 720)], 13), "corners": False},
        {"input": "start", "poly": soft([(1070, 653), (1182, 689), (1070, 726)], [11, 9, 11]), "corners": False},
    ],
    "panels": [
        {"d": ring(CX - HALF, *PLATE[1:]), "style": "line"},
        {"d": ring(CX + HALF, *PLATE[1:]), "style": "line"},
        *({"d": svg(soft([(CX + s * HALF + x, CY + y) for x, y in cross(REACH, ARM)], 11)), "style": "shade"} for s in (-1, 1)),
        *(arrow(k) for k in range(4)),
        printed(836, 402, 1178, 474, 0.78, 1.0),
        printed(954, 512, 1060, 594, 0.8, 1.0),
        printed(910, 598, 1104, 646, 0.82, 0.8, 5),
        lettered("SELECT", 817, 748, 18, 20, 25.4, 4.2),
        lettered("START", 1057, 748, 18, 20, 25, 4.2),
        lettered("L", 471, 172, 19, 33, 0, 5, "line"),
        lettered("R", 1508, 172, 21, 33, 0, 5, "line"),
    ],
    "dots": [],
    "glyphs": "ps",
    "tint": True,
}
json.dump(look, open(look_path, "w", newline="\n"), indent=1)
