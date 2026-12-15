"""The Google Stadia Controller, from "Stadia Controller (52656461662).jpg" on Wikimedia Commons
(Simon Waldherr, CC BY-SA 2.0), fetched 1920 pixels wide: the one photo there that looks straight
at its face, its round buttons round and its outline in the controller's own 163 by 105 mm. The
photo is turned upright, and the outline and the parts are the mean of its left and right halves,
so a slight turn of the controller does not show. The triggers, hidden behind the shoulders in the
photo, are drawn by hand.

    python derive_stadia.py COMMONS_JPG SOURCE_DIR looks/googleStadia.json

writes SOURCE_DIR/googleStadia/front.png, the outline the look traces, upright.png, the photo its
overlay is checked against, and the look; trace it from SOURCE_DIR.
"""
import json
import sys
from pathlib import Path

import cv2
import numpy as np

W, H = 1700, 1250
# The photo's box round the controller, its tilt in degrees, and its enlargement. Every measure
# below is in the enlarged box.
LEFT, TOP, ZOOM, TILT = 350, 480, 1.5, 1.4
AXIS = 840

picture, source_dir, look_path = sys.argv[1], Path(sys.argv[2]), sys.argv[3]
photo = cv2.imread(picture)
turn = cv2.getRotationMatrix2D((AXIS, 363), TILT, 1)
upright = turn @ np.array([[ZOOM, 0, -LEFT * ZOOM], [0, ZOOM, -TOP * ZOOM], [0, 0, 1]])
# 40 pixels of room above, for the shoulders.
upright[1, 2] += 40
box = cv2.warpAffine(photo, upright, (W, H), flags=cv2.INTER_CUBIC)


def at(x, y):
    """A point measured on the enlarged box, once upright."""
    p = turn @ np.array([x, y, 1.0])
    return p[0], p[1] + 40


def largest(m):
    n, lab, stats, _ = cv2.connectedComponentsWithStats(m)
    return (lab == 1 + np.argmax(stats[1:, cv2.CC_STAT_AREA])).astype(np.uint8)


def disc(k):
    return cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k))


# The shell is white down to its shaded edges; all behind it is darker, or a dark blue.
b, _, r = (box[:, :, i].astype(int) for i in range(3))
shell = ((r > 46) & ((r > b - 8) | (r > 105))).astype(np.uint8)
# The shoulders, as grey as the shaded grips, stay out.
shell[:230][r[:230] < 130] = 0
shell = largest(cv2.morphologyEx(shell, cv2.MORPH_OPEN, disc(9)))
cs, _ = cv2.findContours(shell, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
shell = cv2.drawContours(np.zeros_like(shell), [max(cs, key=cv2.contourArea)], -1, 1, -1)

# The mean of the two halves: their distances to the outline, averaged.
shift = np.float32([[-1, 0, 2 * AXIS], [0, 1, 0]])


def distance(m):
    return cv2.distanceTransform(m, cv2.DIST_L2, 5) - cv2.distanceTransform(1 - m, cv2.DIST_L2, 5)


mean = distance(shell) + distance(cv2.warpAffine(shell, shift, (W, H)))
body = largest((mean > 0).astype(np.uint8))
# Smoothed along the outline, which takes out the dents the shade leaves and keeps its size.
cs, _ = cv2.findContours(body, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
line = max(cs, key=cv2.contourArea)[:, 0].astype(float)
step = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(np.vstack([line, line[:1]]), axis=0).T))])
even = np.arange(0, step[-1], 1.0)
line = np.stack([np.interp(even, step, np.append(line[:, i], line[0, i])) for i in (0, 1)], axis=1)
freq = np.fft.rfftfreq(len(line))


def low(points, sigma):
    return np.fft.irfft(np.fft.rfft(points, axis=0) * np.exp(-2 * (np.pi * freq * sigma) ** 2)[:, None], len(points), axis=0)


# Twice, the second time over what the first took off, so the round ends do not shrink.
smooth = low(line, 30)
smooth += low(line - smooth, 30)
body = cv2.fillPoly(np.zeros_like(body), [np.round(smooth).astype(np.int32)], 1)
(source_dir / "googleStadia").mkdir(parents=True, exist_ok=True)
cv2.imwrite(str(source_dir / "googleStadia" / "front.png"), np.where(body > 0, 120, 255).astype(np.uint8))
cv2.imwrite(str(source_dir / "googleStadia" / "upright.png"), box)


edge = smooth[(smooth[:, 1] < 260) & (np.abs(smooth[:, 0] - AXIS) < 620)]
edge = edge[np.argsort(edge[:, 0])]


def top_edge(x):
    return float(np.interp(x, edge[:, 0], edge[:, 1]))


def pair(left, right):
    """Half the distance between two mirrored parts, and their height."""
    (x0, y0), (x1, y1) = at(*left), at(*right)
    return (x1 - x0) / 2, (y0 + y1) / 2


def flip(poly):
    return [[round(2 * AXIS - x, 1), y] for x, y in poly]


def ease(t):
    return float(np.sin(np.pi / 2 * min(1.0, max(0.0, t))))


def shoulder(x0, x1, rise, under, outer, inner):
    """A part standing `rise` above the body's top edge from x0 to x1, rounded off over `outer`
    and `inner` pixels at its ends, and reaching `under` pixels below its own foot."""
    foot, deep = under
    xs = np.unique(np.concatenate([np.linspace(x0, x1 - inner, 14), np.linspace(x1 - inner, x1, 6)]))
    up = [(x, top_edge(x) - foot - rise * min(ease((x - x0) / outer), ease((x1 - x) / inner))) for x in xs]
    down = [(x, top_edge(x) - foot + deep) for x in xs[::-1]]
    return [[round(float(x), 1), round(float(y), 1)] for x, y in up + down]


def rounded(x, y, hw, hh, r):
    pts = []
    for cx, cy, a in ((x + hw - r, y - hh + r, -90), (x + hw - r, y + hh - r, 0), (x - hw + r, y + hh - r, 90), (x - hw + r, y - hh + r, 180)):
        for k in range(9):
            t = np.radians(a + 90 * k / 8)
            pts.append([round(float(cx + r * np.cos(t)), 1), round(float(cy + r * np.sin(t)), 1)])
    return pts


def arm(x, y, reach, half, turns):
    """One arm of the d-pad, round at its end, meeting the others in a point at the centre."""
    pts = [(0, 0), (-half, -half)]
    r = half * 0.8
    for cx, a in ((-half + r, 180), (half - r, 270)):
        for k in range(9):
            t = np.radians(a + 90 * k / 8)
            pts.append((cx + r * np.cos(t), -reach + r + r * np.sin(t)))
    pts.append((half, -half))
    for _ in range(turns):
        pts = [(-q, p) for p, q in pts]
    return [[round(float(x + p), 1), round(float(y + q), 1)] for p, q in pts]


wide, high = pair((402, 353), (1283, 374))
dpad, face = (AXIS - wide, high), (AXIS + wide, high)
stick_x, stick_y = pair((590, 577), (1080, 588))
pill_x, pill_y = pair((663, 247), (1024, 256))
small_x, small_y = pair((726, 360), (953, 366))
guide = at(833, 580)

bumper = shoulder(284, 530, 30, (0, 14), 120, 16)
trigger = shoulder(314, 488, 34, (24, 10), 90, 20)
look = {
    "source": f"img:googleStadia/front.png:0,0,{W},{H}",
    "photo": f"img:googleStadia/upright.png:0,0,{W},{H}",
    "width": W,
    "ink": 200,
    "ink_mode": "photo",
    "line": 2,
    "body_open": 9,
    "smooth": 10,
    "epsilon": 0.8,
    "bumpers_behind": True,
    "bumpers": [{"poly": bumper}, {"poly": flip(bumper)}],
    "triggers": [{"poly": trigger}, {"poly": flip(trigger)}],
    "sticks": [{"at": [round(AXIS + s * stick_x, 1), round(stick_y, 1), 86], "well": 103} for s in (-1, 1)],
    "buttons": [
        *({"input": i, "at": [round(face[0] + 104 * dx, 1), round(face[1] + 104 * dy, 1), 50]} for i, dx, dy in (("south", 0, 1), ("east", 1, 0), ("west", -1, 0), ("north", 0, -1))),
        *({"input": i, "poly": arm(*dpad, 126, 44, k)} for k, i in enumerate(("up", "right", "down", "left"))),
        {"input": "back", "poly": rounded(AXIS - pill_x, pill_y, 43, 25, 24), "corners": False, "icon": "dots"},
        {"input": "start", "poly": rounded(AXIS + pill_x, pill_y, 43, 25, 24), "corners": False, "icon": "menu"},
        {"input": "guide", "at": [AXIS, round(guide[1], 1), 53], "icon": "stadia"},
        {"input": "misc2", "at": [round(AXIS - small_x, 1), round(small_y, 1), 31], "icon": "assistant"},
        {"input": "misc1", "at": [round(AXIS + small_x, 1), round(small_y, 1), 31], "icon": "frame"},
    ],
    "glyphs": "xbox",
    "tint": False,
}
json.dump(look, open(look_path, "w", newline="\n"), indent=1)
ys, xs = np.nonzero(body)
print("body", xs.min(), xs.max(), ys.min(), ys.max(), "width over height", round((xs.max() - xs.min()) / (ys.max() - ys.min()), 3))
