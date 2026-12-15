"""The Redragon Saturn G807, from the front photo on Redragon's Brazilian store (`1e5ec2bb6b.jpg`,
1500 pixels wide). The photo looks straight at it but is turned half a degree: it is turned upright,
its cable and the picture of the plug are left out, and the outline and the parts are the mean of the
two halves. The triggers, hidden behind the shoulders, are drawn by hand, as wide as the store's rear
photo has them. The maker's name and the house on its home button, the same as on the Harrow and
sharper there, are taken from that look.

    python derive_redragonSaturn.py STORE_JPG looks/redragonHarrow.json SOURCE_DIR looks/redragonSaturn.json

writes SOURCE_DIR/redragonSaturn/front.png, the outline the look traces, upright.png, the photo its
overlay is checked against, and the look; trace it from SOURCE_DIR.
"""
import json
import re
import sys
from pathlib import Path

import cv2
import numpy as np

W, H = 2000, 1365
# The photo's box round the controller and its tilt in degrees. Every measure below is in the
# upright box.
BOX, TILT = (120, 370, 1380, 1230), 0.55
# The middle between the parts of the two sides; the outline's own is found below.
PARTS = 1007.5

picture, harrow, source_dir, look_path = sys.argv[1], sys.argv[2], Path(sys.argv[3]), sys.argv[4]
x0, y0, x1, y1 = BOX
photo = cv2.resize(cv2.imread(picture)[y0:y1, x0:x1], (W, H), interpolation=cv2.INTER_CUBIC)
photo = cv2.warpAffine(photo, cv2.getRotationMatrix2D((1000, 600), TILT, 1), (W, H), flags=cv2.INTER_CUBIC, borderValue=(255, 255, 255))

# Where the shoulder leaves the body, and the shoulder's own outline, on the left side.
EDGE = [(332, 88), (352, 79), (372, 74), (430, 70), (500, 66), (560, 60), (626, 56)]
SHOULDER = [(333, 87), (339, 73), (355, 62), (395, 51), (445, 42), (495, 37), (540, 35), (580, 38), (605, 44), (625, 57)]


def curve(points, n=8):
    """Points of a smooth curve through the ones given."""
    p = [np.array(q, float) for q in points]
    p = [2 * p[0] - p[1], *p, 2 * p[-1] - p[-2]]
    out = []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        for t in np.arange(n) / n:
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t**2 + (3 * b - a - 3 * c + d) * t**3))
    return np.array([*out, p[-2]])


def largest(m):
    n, lab, stats, _ = cv2.connectedComponentsWithStats(m)
    return (lab == 1 + np.argmax(stats[1:, cv2.CC_STAT_AREA])).astype(np.uint8)


body = (photo.min(axis=2) < 150).astype(np.uint8)
body[:57, 930:1085] = 0
body[860:, 600:1400] = 0
cs, _ = cv2.findContours(largest(body), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
body = cv2.drawContours(np.zeros_like(body), [max(cs, key=cv2.contourArea)], -1, 1, -1)
body = largest(cv2.morphologyEx(body, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (15, 15))))
rows = [np.nonzero(body[y])[0] for y in range(500, 1200, 10)]
AXIS = float(np.median([(r[0] + r[-1]) / 2 for r in rows]))


def distance(m):
    return cv2.distanceTransform(m, cv2.DIST_L2, 5) - cv2.distanceTransform(1 - m, cv2.DIST_L2, 5)


other = cv2.warpAffine(body, np.float32([[-1, 0, 2 * AXIS], [0, 1, 0]]), (W, H), flags=cv2.INTER_NEAREST)
body = largest((distance(body) + distance(other) > 0).astype(np.uint8))
edge = curve(EDGE)
for x in range(EDGE[0][0], EDGE[-1][0]):
    y = round(float(np.interp(x, edge[:, 0], edge[:, 1])))
    body[:y, x] = 0
    body[:y, round(2 * AXIS) - x] = 0
(source_dir / "redragonSaturn").mkdir(parents=True, exist_ok=True)
cv2.imwrite(str(source_dir / "redragonSaturn" / "front.png"), np.where(body > 0, 120, 255).astype(np.uint8))
cv2.imwrite(str(source_dir / "redragonSaturn" / "upright.png"), photo)

SHIFT = AXIS - PARTS


def near(points):
    return [[round(float(x), 1), round(float(y), 1)] for x, y in points]


def flip(points):
    return [[round(2 * AXIS - x, 1), y] for x, y in points]


def path(*pieces):
    return "".join("M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in p) + "Z" for p in pieces)


def circle(x, y, r):
    k = 0.5523 * r
    at = lambda *v: " ".join(f"{n:.1f}" for n in v)
    return (
        f"M{at(x + r, y)}C{at(x + r, y + k, x + k, y + r, x, y + r)}C{at(x - k, y + r, x - r, y + k, x - r, y)}"
        f"C{at(x - r, y - k, x - k, y - r, x, y - r)}C{at(x + k, y - r, x + r, y - k, x + r, y)}Z"
    )


def line(points):
    """An open line through the points."""
    p = [np.array(q, float) for q in points]
    p = [p[0], *p, p[-1]]
    d = f"M{p[0][0]:.1f} {p[0][1]:.1f}"
    for a, b, c, e in zip(p, p[1:], p[2:], p[3:]):
        d += "C" + " ".join(f"{q[0]:.1f} {q[1]:.1f}" for q in (b + (c - a) / 6, c - (e - b) / 6, c))
    return d


def pill(x, y, hw, hh):
    a = np.radians(np.arange(0, 91, 11.25))
    ends = [(x + sx * (hw - hh), np.pi / 2 * q + a) for sx, q in ((1, -1), (1, 0), (-1, 1), (-1, 2))]
    return near([(cx + hh * np.cos(t), y + hh * np.sin(t)) for cx, ts in ends for t in ts])


def arm(x, y, reach, half, turns, r=13):
    """One arm of the d-pad, meeting the others in a point."""
    pts = [(0, 0), (-half, -half)]
    for cx, a in ((-half + r, 180), (half - r, 270)):
        pts += [(cx + r * np.cos(np.radians(a + 15 * k)), -reach + r + r * np.sin(np.radians(a + 15 * k))) for k in range(7)]
    pts.append((half, -half))
    for _ in range(turns):
        pts = [(-q, p) for p, q in pts]
    return near([(x + p, y + q) for p, q in pts])


def on_arm(shape, turns, reach, half):
    """The arrow on an arm of the d-pad, in its symbol's own size."""
    cx, cy = 0, -reach / 2
    k = half * 1.4 * 1.4
    for _ in range(turns):
        cx, cy = -cy, cx
        shape = [(-q, p) for p, q in shape]
    return "M" + "L".join(f"{(p - cx) / k:.3f} {(q - cy) / k:.3f}" for p, q in shape) + "Z"


def word(box):
    """What is printed in white inside a box, outlined from the photo enlarged."""
    a, b, c, d = box
    up = 6
    g = photo[b:d, a:c].min(axis=2).astype(np.float32)
    low, high = np.percentile(g, 15), np.percentile(g, 99)
    g = cv2.resize(np.clip((g - low) / (high - low), 0, 1), None, fx=up, fy=up, interpolation=cv2.INTER_CUBIC)
    g = cv2.copyMakeBorder(cv2.GaussianBlur(g, (0, 0), 2.4), 2, 2, 2, 2, cv2.BORDER_CONSTANT, value=0)
    found, _ = cv2.findContours((g > 0.47).astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    out = [cv2.approxPolyDP(f, 2.7, True)[:, 0] for f in found if cv2.contourArea(f) > 4 * up * up]
    return path(*[[((x - 2) / up + a + SHIFT, (y - 2) / up + b) for x, y in o] for o in out if len(o) > 2])


def base(x):
    return float(np.interp(x, edge[:, 0], edge[:, 1]))


rim = curve(SHOULDER, 4)
# A little taller than the photo has it: it lights up when pressed.
top = [(x, base(x) - (base(x) - y) * 1.3) for x, y in rim]
shoulder = near(top + [(x, base(x) + 28) for x in np.linspace(618, 348, 6)])
xs, ys = np.array(top).T


def rise(x, left=362, right=590, high=30):
    ease = lambda t: np.sqrt(max(0.0, 1 - (1 - min(1.0, max(0.0, t))) ** 2))
    return float(np.interp(x, xs, ys)) - high * min(ease((x - left) / 70), ease((right - x) / 40))


across = [362, 365, 371, 380, 392, 406, 420, 432, 460, 490, 520, 550, 558, 566, 574, 581, 587, 590]
trigger = near([(x, rise(x)) for x in across] + [(x, float(np.interp(x, xs, ys)) + 14) for x in across[::-3]])

print_of = json.load(open(harrow))
name = next(p["d"] for p in print_of["panels"] if p["style"] == "print")
house = next(b["mark"] for b in print_of["buttons"] if b["input"] == "guide")


def moved(d, f):
    """A path with every point put through f."""
    return re.sub(r"(-?[\d.]+) (-?[\d.]+)", lambda m: f(float(m[1]), float(m[2])), d)


px, py = np.array(re.findall(r"(-?[\d.]+) (-?[\d.]+)", name), float).T
a, b, c, d = 867 + SHIFT, 133, 1161 + SHIFT, 208
name = moved(name, lambda x, y: f"{a + (x - px.min()) / np.ptp(px) * (c - a):.1f} {b + (y - py.min()) / np.ptp(py) * (d - b):.1f}")
# The house is a little smaller on this one's button.
house = moved(house, lambda x, y: f"{x * 0.83:.3f} {y * 0.83:.3f}")

dpad, face, stick = (AXIS - 545, 297), (AXIS + 545, 299), 305.5
REACH, HALF = 143, 45
ARROW = [(-13, -98), (0, -121), (13, -98)]
front_rim = [(268, 197), (300, 163), (340, 133), (395, 101), (460, 79), (530, 66), (622, 57)]
console = [(494, 765), (501, 690), (513, 600), (534, 508), (572, 438), (630, 399), (710, 386), (AXIS, 385)]
console += [(2 * AXIS - x, y) for x, y in console[-2::-1]]
look = {
    "source": f"img:redragonSaturn/front.png:0,0,{W},{H}",
    "photo": f"img:redragonSaturn/upright.png:0,0,{W},{H}",
    "width": W,
    "ink": 200,
    "ink_mode": "photo",
    "line": 2,
    "body_open": 9,
    "smooth": 14,
    "epsilon": 0.8,
    "bumpers_behind": True,
    "bumpers": [{"poly": shoulder}, {"poly": flip(shoulder)}],
    "triggers": [{"poly": trigger}, {"poly": flip(trigger)}],
    "sticks": [{"at": [round(AXIS + s * stick, 1), 574, 106], "well": 160, "ring": [115, 9]} for s in (-1, 1)],
    "buttons": [
        *({"input": i, "at": [round(face[0] + 122 * dx, 1), face[1] + 121 * dy, 64]} for i, dx, dy in (("south", 0, 1), ("east", 1, 0), ("west", -1, 0), ("north", 0, -1))),
        *({"input": i, "poly": arm(*dpad, REACH, HALF, k), "mark": on_arm(ARROW, k, REACH, HALF)} for k, i in enumerate(("up", "right", "down", "left"))),
        {"input": "back", "poly": pill(AXIS - 173, 298, 53, 29)},
        {"input": "start", "poly": pill(AXIS + 173, 298, 53, 29)},
        {"input": "guide", "at": [round(AXIS, 1), 487, 63], "mark": house},
        {"input": "none", "at": [round(AXIS - 308.5, 1), 178, 44]},
        {"input": "none", "at": [round(AXIS + 308.5, 1), 178, 44]},
    ],
    "panels": [
        {"d": line(front_rim), "style": "line"},
        {"d": line(flip(front_rim)), "style": "line"},
        {"d": line(console), "style": "line"},
        {"d": circle(*dpad, 175), "style": "shade"},
        {"d": circle(AXIS, 487, 88), "style": "shade"},
        {"d": name, "style": "print"},
        *({"d": word(box), "style": "print"} for box in ((646, 228, 748, 262), (784, 346, 890, 380), (1132, 346, 1224, 380), (1274, 228, 1366, 262))),
    ],
    "dots": [],
    "glyphs": "numbers",
    "tint": True,
}
json.dump(look, open(look_path, "w", newline="\n"), indent=1)
print("axis", round(AXIS, 1))
