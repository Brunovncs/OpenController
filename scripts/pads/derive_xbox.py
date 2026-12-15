"""Microsoft's five shells: the Xbox Wireless Controller (Series X|S), the Xbox One S controller, the
Elite Series 2 and the Xbox 360 controller from the straight front renders on xbox.com, and the
original Controller S from the one photo that looks straight at it. Their outlines, shoulders and
creases are made symmetric, their round parts measured; what the pictures do not show, the triggers
behind the bumpers, is drawn by hand.

    python derive_xbox.py PICTURES SOURCE_DIR LOOKS_DIR [xbox|xboxOne|xboxElite2|xbox360|xboxS]

PICTURES holds the renders, named as in FILES. It writes SOURCE_DIR/<key>/front.png, the outline the
look traces, SOURCE_DIR/<key>/photo.png, the render its overlay is checked against, and the look;
trace it from SOURCE_DIR.
"""
import json
import sys
from pathlib import Path

import cv2
import numpy as np

# The files on assets.xboxservices.com, compass-ssl.xbox.com (the One S) and compass.xbox.com (the 360), the
# last two pages now only on web.archive.org, and on Wikimedia Commons (the S, by Swaaye, CC BY-SA 3.0).
FILES = {
    "xbox": ["Xbox-Wireless-Controller_Gallery-0_246801-3_1350x759.jpg", "111101_Gallery-0_4_1350x759.jpg"],
    "xboxOne": ["6399544_gallery_1056x594_02.jpg"],
    "xboxElite2": ["999666_Buy-Box-Image-0_2_829x799.jpg"],
    "xbox360": ["wireless-controller_accessories_xbox360_hero_960x450.jpg"],
    "xboxS": ["XboxOriginalController.jpg"],
}
pictures, source_dir, looks_dir = map(Path, sys.argv[1:4])


def spline(points, step=1.0):
    """The points of a smooth line through the given ones (centripetal Catmull-Rom)."""
    p = np.array(points, float)
    p = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    out = []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        t = np.cumsum([0, *(max(np.hypot(*(v - u)), 1e-6) ** 0.5 for u, v in ((a, b), (b, c), (c, d)))])
        for s in np.linspace(t[1], t[2], max(2, int(np.hypot(*(c - b)) / step)), endpoint=False):
            mix = lambda u, v, i, j: (u * (t[j] - s) + v * (s - t[i])) / (t[j] - t[i])
            ab, bc, cd = mix(a, b, 0, 1), mix(b, c, 1, 2), mix(c, d, 2, 3)
            abc = (ab * (t[2] - s) + bc * (s - t[0])) / (t[2] - t[0])
            bcd = (bc * (t[3] - s) + cd * (s - t[1])) / (t[3] - t[1])
            out.append((abc * (t[2] - s) + bcd * (s - t[1])) / (t[2] - t[1]))
    return [*map(tuple, out), tuple(p[-2])]


def thin(points, tolerance=0.35):
    """The same line with only the points it needs."""
    line = cv2.approxPolyDP(np.array(points, np.float32)[:, None], tolerance, False)[:, 0]
    return [[round(float(x), 1), round(float(y), 1)] for x, y in line]


class Canvas:
    """A render enlarged `zoom` times with `room` above, and its middle line at `axis`."""

    def __init__(self, axis, zoom, box, room=0):
        self.axis, self.zoom, self.box, self.room = axis, zoom, box, room
        self.w, self.h = round((box[2] - box[0]) * zoom), round((box[3] - box[1]) * zoom) + room

    def at(self, x, y):
        return (x - self.box[0]) * self.zoom, (y - self.box[1]) * self.zoom + self.room

    def line(self, points):
        return [self.at(*p) for p in points]

    def flip(self, points):
        return [(2 * self.at(self.axis, 0)[0] - x, y) for x, y in points]

    def both(self, points):
        """The left half of an outline, from its top on the middle line round to its foot there, and the right."""
        return points + self.flip(points)[::-1]

    def round(self, x, y, r):
        a, b = self.at(x, y)
        return [round(a, 1), round(b, 1), round(r * self.zoom, 1)]

    def write(self, key, body, photo):
        out = source_dir / key
        out.mkdir(parents=True, exist_ok=True)
        m = np.full((self.h, self.w), 255, np.uint8)
        cv2.fillPoly(m, [np.round(np.array(body) * 16).astype(np.int32)], 120, shift=4)
        cv2.imwrite(str(out / "front.png"), m)
        shift = np.float32([[self.zoom, 0, -self.box[0] * self.zoom], [0, self.zoom, self.room - self.box[1] * self.zoom]])
        cv2.imwrite(str(out / "photo.png"), cv2.warpAffine(photo, shift, (self.w, self.h), flags=cv2.INTER_CUBIC, borderMode=cv2.BORDER_REPLICATE))

    def look(self, key, **parts):
        size = f"0,0,{self.w},{self.h}"
        look = {
            "source": f"img:{key}/front.png:{size}",
            "photo": f"img:{key}/photo.png:{size}",
            "width": self.w,
            "ink": 200,
            "ink_mode": "photo",
            "line": 2,
            "body_open": 9,
            "smooth": round(4 * self.zoom),
            "epsilon": 0.6,
            "bumpers_behind": True,
            "glyphs": "xbox",
            "tint": False,
            **parts,
        }
        json.dump(look, open(looks_dir / f"{key}.json", "w", newline="\n"), indent=1)


def stadium(x, y, hw, r):
    """A lying pill: half its width and its radius."""
    out = []
    for cx, a in ((x + hw - r, -90), (x - hw + r, 90)):
        out += [[round(cx + r * np.cos(np.radians(a + 15 * k)), 1), round(y + r * np.sin(np.radians(a + 15 * k)), 1)] for k in range(13)]
    return out


def arms(x, y, reach, half, end):
    """The d-pad's four arms, meeting in a point at the middle. `end` gives the outer end of the upper
    one: "disc" cuts it along the circle the whole pad is, a number rounds its corners that much."""
    if end == "flared":
        # As the disc, but widening in a curve towards the middle, where the arms run into one another.
        a = np.degrees(np.arcsin(half / reach))
        side = [(1.3 * half, -1.3 * half), *((half * u, -reach * v) for u, v in ((1.16, 0.5), (1.07, 0.62), (1.02, 0.78)))]
        tip = [(-p, q) for p, q in side]
        tip += [(reach * np.sin(np.radians(t)), -reach * np.cos(np.radians(t))) for t in np.linspace(-a, a, 13)] + side[::-1]
    elif end == "disc":
        a = np.degrees(np.arcsin(half / reach))
        tip = [(reach * np.sin(np.radians(t)), -reach * np.cos(np.radians(t))) for t in np.linspace(-a, a, 13)]
    else:
        bow = lambda p: 0.06 * reach * (p / half) ** 2
        tip = []
        for cx, a in ((-half + end, 180), (half - end, 270)):
            tip += [(cx + end * np.cos(np.radians(a + 10 * k)), -reach + end + end * np.sin(np.radians(a + 10 * k))) for k in range(10)]
            if cx < 0:
                tip += [(half * t, -reach) for t in (-0.4, 0, 0.4)]
        tip = [(p, q + bow(p)) for p, q in tip]
    pts = [(0, 0), *([] if end == "flared" else [(-half, -half)]), *tip, *([] if end == "flared" else [(half, -half)])]
    out = []
    for name in ("up", "right", "down", "left"):
        out.append({"input": name, "poly": [[round(x + p, 1), round(y + q, 1)] for p, q in pts]})
        pts = [(-q, p) for p, q in pts]
    return out


def shoulders(c, top, under, deep, trigger):
    """A bumper and the trigger behind it, left and right. `top` is the bumper's outer edge from its
    outer end to its inner one, `under` the body's edge it stands on, `deep` how far it goes on below
    that. The trigger rises `trigger[2]` over the bumper from x `trigger[0]` to `trigger[1]`."""
    foot = [(x, y + deep) for x, y in under]
    bumper = thin(top) + thin(foot)[::-1]
    x0, x1, rise = trigger
    edge = [p for p in top if x0 <= p[0] <= x1]
    ease = lambda t: 1 - (1 - min(1.0, max(0.0, t))) ** 3
    back = [(x, y - rise * ease((x - x0) / (0.6 * (x1 - x0))) * ease((x1 - x) / (0.16 * (x1 - x0)))) for x, y in edge]
    peek = thin(back) + thin([(x, y + deep / 2) for x, y in edge])[::-1]
    sides = lambda p: [{"poly": p}, {"poly": [[round(a, 1), b] for a, b in c.flip(p)]}]
    return {"bumpers": sides(bumper), "triggers": sides(peek)}


def face(c, x, y, off, r):
    return [{"input": i, "at": c.round(x + off * dx, y + off * dy, r)} for i, dx, dy in (("south", 0, 1), ("east", 1, 0), ("west", -1, 0), ("north", 0, -1))]


def nodes(points, gap=26):
    """The same line by points about `gap` apart, so the curve drawn through them does not shiver."""
    p = np.array(points)
    step = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(p, axis=0).T))])
    even = np.linspace(0, step[-1], max(2, round(step[-1] / gap)) + 1)
    return list(zip(np.interp(even, step, p[:, 0]), np.interp(even, step, p[:, 1])))


def curve(*lines):
    """An svg path along the lines one after the other, with a corner where each ends."""
    spot = lambda p: f"{p[0]:.1f} {p[1]:.1f}"
    d = "M" + spot(lines[0][0])
    for line in lines:
        p = np.array([line[0], *line, line[-1]])
        for a, b, c, e in zip(p, p[1:], p[2:], p[3:]):
            d += f"C{spot(b + (c - a) / 6)} {spot(c - (e - b) / 6)} {spot(c)}"
    return d


def disc(x, y, r):
    k = 0.5523 * r
    f = lambda *v: " ".join(f"{n:.1f}" for n in v)
    return (
        f"M{f(x, y - r)}C{f(x + k, y - r, x + r, y - k, x + r, y)}C{f(x + r, y + k, x + k, y + r, x, y + r)}"
        f"C{f(x - k, y + r, x - r, y + k, x - r, y)}C{f(x - r, y - k, x - k, y - r, x, y - r)}Z"
    )


def largest(m):
    n, lab, stats, _ = cv2.connectedComponentsWithStats(m.astype(np.uint8))
    return (lab == 1 + np.argmax(stats[1:, cv2.CC_STAT_AREA])).astype(np.uint8)


def halves(mask, axis):
    """The mean of a mask and its mirror, by their distances to the outline, at four times its size."""
    big = cv2.resize(mask.astype(np.float32), None, fx=4, fy=4, interpolation=cv2.INTER_LINEAR)
    far = lambda m: cv2.distanceTransform(m, cv2.DIST_L2, 5) - cv2.distanceTransform(1 - m, cv2.DIST_L2, 5)
    d = far((big > 0.5).astype(np.uint8))
    turn = np.float32([[-1, 0, 8 * axis + 3], [0, 1, 0]])
    return largest(d + cv2.warpAffine(d, turn, (d.shape[1], d.shape[0]), borderValue=-999) > 0)


def outline(mask, axis, sigma):
    """The left half of a mask four times its size as a smooth line, from the top middle round to the
    bottom middle, in the picture's own pixels."""
    cs, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    p = (max(cs, key=cv2.contourArea)[:, 0].astype(float) - 1.5) / 4
    step = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(np.vstack([p, p[:1]]), axis=0).T))])
    even = np.arange(0, step[-1], 0.25)
    p = np.stack([np.interp(even, step, np.append(p[:, i], p[0, i])) for i in (0, 1)], axis=1)
    keep = np.exp(-2 * (np.pi * np.fft.rfftfreq(len(p)) * sigma * 4) ** 2)[:, None]
    low = lambda q: np.fft.irfft(np.fft.rfft(q, axis=0) * keep, len(q), axis=0)
    first = low(p)
    p = first + low(p - first)
    middle = np.nonzero(np.abs(p[:, 0] - axis) < 1)[0]
    top = middle[np.argmin(p[middle, 1])]
    p = np.roll(p, -top, axis=0)
    if p[len(p) // 8, 0] > axis:
        p = np.roll(p[::-1], 1, axis=0)
    foot = np.nonzero((np.abs(p[:, 0] - axis) < 1) & (np.arange(len(p)) > len(p) // 4))[0][0]
    return [tuple(q) for q in p[:foot]]


def series():
    """The shell from the green render, whose black bumpers and grey back stand apart from it; its back,
    seen under the grips, from the black one, where no shadow blends with it."""
    key = "xbox"
    green, black = (cv2.imread(str(pictures / f)) for f in FILES[key])
    axis = 675.5
    # The round parts of both, to lay the black render on the green one.
    here = np.float32([[605.9, 232.3], [745.1, 232.2], [919.8, 170.1], [919.7, 298.6], [856.0, 231.8], [431.9, 231.4], [800.8, 374.6], [551.1, 390.1]])
    there = np.float32([[604.0, 226.9], [745.0, 226.8], [922.6, 165.8], [922.6, 295.3], [857.5, 228.8], [426.2, 226.0], [801.3, 372.5], [546.8, 387.8]])
    fit, _ = cv2.estimateAffinePartial2D(there, here, method=cv2.LMEDS)
    black = cv2.warpAffine(black, fit, (green.shape[1], green.shape[0]), flags=cv2.INTER_CUBIC, borderValue=(255, 255, 255))
    b, g, r = (green[:, :, i].astype(int) for i in range(3))
    shell = cv2.morphologyEx((g - np.maximum(b, r) > 28).astype(np.uint8), cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
    cs, _ = cv2.findContours(largest(shell), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    shell = cv2.drawContours(np.zeros_like(shell), [max(cs, key=cv2.contourArea)], -1, 1, -1)
    whole = (black.max(axis=2) < 150).astype(np.uint8)
    cs, _ = cv2.findContours(largest(whole), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    whole = cv2.drawContours(np.zeros_like(whole), [max(cs, key=cv2.contourArea)], -1, 1, -1)
    body = shell.copy()
    body[400:] |= whole[400:]
    c = Canvas(axis, 3.4, (180, 10, 1171, 740), 34)
    u = c.zoom
    half = outline(halves(body, axis), axis, 5)
    seam = outline(halves(shell, axis), axis, 5)
    tip = max(range(len(seam)), key=lambda i: seam[i][1])
    foot = next(i for i in range(len(half) - 1, 0, -1) if half[i][1] > 686)
    # The last of the back, in the shadow of both renders, runs straight into the tip.
    inner = nodes(c.line([seam[tip], *half[foot:]]), 13 * u)
    # Flat along the top, which the render has within a pixel.
    outer = nodes(c.line([(x, max(y, 70.3)) for x, y in seam[: tip + 1]]), 10 * u)
    c.write(key, c.both(spline(outer) + spline(inner)), green)
    # From the bumper's outer end to where it runs out on the body's edge.
    top = spline(c.line([(344.3, 125.5), (347.5, 117), (355, 107), (366, 95), (382, 81.5), (402, 69.5), (425, 61), (447.5, 55.5), (470, 52.2), (492, 51), (501, 51.8), (508, 54.5), (515, 60), (522, 66.3), (530, 70), (539, 71.2)]))
    edge = sorted(p for p in seam if 344 <= p[0] <= 540 and p[1] < 140)
    seam = nodes(c.line(seam[tip:]), 13 * u)
    strip = curve(seam + c.flip(seam)[-2::-1], c.flip(inner) + inner[-2::-1]) + "Z"
    pad = c.round(551.1, 390.1, 74.2)
    c.look(
        key,
        **shoulders(c, top, c.line(edge), 7 * u, (*(c.at(x, 0)[0] for x in (354, 498)), 22 * u)),
        sticks=[{"at": c.round(x, y, 53), "well": 60.4 * u, "ring": [68 * u, 2.6 * u]} for x, y in ((432, 231.4), (801, 374.6))],
        buttons=[
            *face(c, 920, 234.4, 64.2, 34.2),
            *arms(*pad, 25.5 * u, "disc"),
            {"input": "back", "at": c.round(605.9, 232.3, 21.7), "icon": "view"},
            {"input": "start", "at": c.round(745.1, 232.3, 21.7), "icon": "menu"},
            {"input": "misc1", "poly": stadium(*c.at(675.5, 284), 26.5 * u, 16 * u), "corners": False, "icon": "share"},
            {"input": "guide", "at": c.round(675.5, 136, 36.5), "icon": "xbox"},
        ],
        panels=[{"d": strip, "style": "shade"}, {"d": disc(*pad), "style": "part"}],
        dots=[],
    )


def one_s():
    """The shell from the grey and blue render: its light bumpers, dark front and blue back stand apart.
    The edge the bumpers stand on is measured by hand, as the bumpers' dark ends blend with it."""
    key = "xboxOne"
    grey = cv2.imread(str(pictures / FILES[key][0]))
    axis = 528.1
    # From where the bumper's outer end meets the shell to the middle.
    edge = [(271, 68), (277, 64), (284, 60), (300, 51.2), (320, 42.4), (340, 35.6), (360, 30.8), (380, 28.6), (392, 29.2), (404, 32), (414, 34.4), (426, 35.2), (450, 35.2), (490, 35.1), (axis, 35)]
    b, g, r = (grey[:, :, i].astype(int) for i in range(3))
    blue = (b - r > 30).astype(np.uint8)
    whole = ((grey.max(axis=2) < 165) | (blue > 0)).astype(np.uint8)
    above = [*edge, *((2 * axis - x, y) for x, y in edge[::-1]), (2 * axis - 271, 0), (271, 0)]
    whole = cv2.fillPoly(whole, [np.round(np.array(above)).astype(np.int32)], 0)
    solid = lambda m: cv2.drawContours(np.zeros_like(m), [max(cv2.findContours(largest(m), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)[0], key=cv2.contourArea)], -1, 1, -1)
    whole = solid(whole)
    shell = whole.copy()
    shell[340:][cv2.morphologyEx(blue, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))[340:] > 0] = 0
    shell = solid(cv2.morphologyEx(shell, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8)))
    half, seam = (outline(halves(m, axis), axis, 5) for m in (whole, shell))
    c = Canvas(axis, 4.4, (138, 0, 918.2, 562), 80)
    u = c.zoom
    # The tip of the grip, in its own shadow: both outlines run straight into it.
    tip, low = (228.6, 540.6), 531
    down = lambda line: next(i for i, p in enumerate(line) if p[1] > low)
    up = lambda line: next(i for i in range(len(line) - 1, 0, -1) if line[i][1] > low) + 1
    side = next(i for i, p in enumerate(half) if p[1] > 76)
    inner = nodes(c.line([tip, *half[up(half) :]]), 10 * u)
    outer = nodes(spline(c.line(edge[::-1] + half[side : side + 1])) + c.line([*half[side + 1 : down(half)], tip]), 8 * u)
    # Where it is widest, the light on its side dents it: one point there, between the ones that agree.
    wide = min(x for x, _ in outer)
    flat = [i for i, p in enumerate(outer) if p[0] < wide + 0.7 * u]
    outer[flat[0] : flat[-1] + 1] = [(wide, (outer[flat[0]][1] + outer[flat[-1]][1]) / 2)]
    c.write(key, c.both(spline(outer) + spline(inner)), grey)
    under = [p for p in spline(c.line(edge)) if p[0] <= c.at(426.4, 0)[0]]
    top = spline(c.line([(271.2, 67.6), (273, 61), (276, 55), (284, 45.4), (300, 34.6), (320, 25.8), (340, 19.2), (360, 13.6), (376, 10), (388, 9), (396, 10.4), (406, 15.4), (416, 20.6), (426.4, 23.8)]))
    seam = nodes(c.line([tip, *seam[up(seam) :]]), 10 * u)
    strip = curve(seam + c.flip(seam)[-2::-1], c.flip(inner) + inner[-2::-1]) + "Z"
    bar = c.line([(426.4, 23.8), (426.4, 35.2)])
    bar = curve(bar) + "L" + " ".join(f"{v:.1f}" for v in c.flip(bar)[1]) + "L" + " ".join(f"{v:.1f}" for v in c.flip(bar)[0]) + "Z"
    # The crease that lowers the middle of the front, round the guide button.
    crease = c.line([(392, 37.6), (399, 43), (412, 55), (430, 74), (447, 92), (456, 101), (466, 106), (478, 107.4), (axis, 107.6)])
    crease = nodes(spline(crease), 6 * u)
    pit = c.round(428, 262.5, 63)
    c.look(
        key,
        **shoulders(c, top, under, 5 * u, (*(c.at(x, 0)[0] for x in (279, 391)), 17 * u)),
        sticks=[{"at": c.round(x, y, 42.5), "well": 48 * u, "ring": [54 * u, 2.2 * u]} for x, y in ((334.6, 139.8), (628.8, 248.6))],
        buttons=[
            *face(c, 722.1, 146, 50.2, 25),
            *arms(*c.at(427.5, 264.4), 57.5 * u, 20.5 * u, 8 * u),
            {"input": "back", "at": c.round(473.4, 143.3, 16.6), "icon": "view"},
            {"input": "start", "at": c.round(582.8, 143.3, 16.6), "icon": "menu"},
            {"input": "guide", "at": c.round(axis, 70.2, 28.6), "icon": "xbox"},
        ],
        panels=[
            {"d": strip, "style": "shade"},
            {"d": bar, "style": "part"},
            {"d": curve(crease + c.flip(crease)[-2::-1]), "style": "line"},
            {"d": disc(*pit), "style": "line"},
        ],
        dots=[],
    )


def elite():
    """The shell from the black render, measured by hand on it enlarged: black on near black."""
    key = "xboxElite2"
    dark = cv2.imread(str(pictures / FILES[key][0]))
    axis = 409.7
    c = Canvas(axis, 4, (0, 120, 820, 715), 80)
    u = c.zoom
    # Points on two enlargements of the left half, 2000 pixels wide for its 420, from y 120 and from y 400.
    upper = lambda points: c.line([(x * 0.21, y * 0.21 + 120) for x, y in points])
    lower = lambda points: c.line([(x * 0.21, y * 0.21 + 400) for x, y in points])
    mid = c.at(axis, 0)[0]
    edge = upper([(600, 380), (640, 357), (700, 324), (800, 279), (900, 241), (1000, 212), (1100, 192), (1190, 185), (1250, 190), (1310, 206), (1370, 221), (1420, 225), (1500, 224), (1700, 224)]) + [(mid, upper([(0, 224)])[0][1])]
    # These two are where the render leaves its background, row by row, the mean of both sides.
    rubber = c.line([(118, 206.5), (106.5, 217), (97.5, 229), (92, 241), (83, 265), (74, 289), (65, 313), (56.5, 337), (48.5, 361), (41.2, 385), (34, 409), (27.2, 433), (20.8, 457), (15.2, 481), (10.6, 505), (7.2, 529), (5, 553), (4.2, 571), (5, 590), (8.6, 613), (12.4, 625), (17.6, 637), (24.2, 649), (32.4, 661), (43.5, 673), (58.5, 685), (78, 696.5), (89.3, 701.2)])
    inner = c.line([(89.3, 701.2), (98.5, 696.5), (113, 685), (124.5, 673), (135.2, 661), (145.6, 649), (155.6, 637), (165.2, 625), (175, 613), (184.8, 601), (195, 589), (206, 577.5), (218.4, 566), (233, 554.4), (244.7, 546.6)])
    sill = lower([(1165, 698), (1220, 694), (1300, 690), (1500, 689)]) + [(mid, lower([(0, 689)])[0][1])]
    c.write(key, c.both(spline(edge[::-1] + rubber) + spline(inner) + spline(sill)), cv2.LUT(dark, (255 * (np.arange(256) / 255) ** 0.45).astype(np.uint8)))
    top = spline(upper([(600, 378), (615, 332), (645, 285), (700, 241), (800, 186), (900, 142), (1000, 110), (1100, 86), (1200, 75), (1260, 82), (1320, 112), (1370, 139), (1420, 154)]))
    under = [p for p in spline(edge) if p[0] <= top[-1][0]]
    seam = nodes(spline(upper([(562, 412), (512, 498), (468, 600), (418, 735), (378, 860), (366, 920), (372, 985), (400, 1060), (450, 1128), (560, 1250), (635, 1333)]) + lower([(700, 80), (800, 195), (900, 305), (1000, 415), (1080, 500), (1130, 555), (1152, 600), (1161, 645), (1165, 698)])), 10 * u)
    grips = [curve(seam, nodes(spline(inner), 10 * u)[::-1], nodes(spline(rubber), 10 * u)[::-1]) + "Z"]
    grips.append(curve(*(c.flip(line) for line in (seam, nodes(spline(inner), 10 * u)[::-1], nodes(spline(rubber), 10 * u)[::-1]))) + "Z")
    bar = [top[-1], under[-1]]
    bar = "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in bar + c.flip(bar)[::-1]) + "Z"
    crease = nodes(spline(upper([(1180, 238), (1240, 262), (1300, 315), (1400, 425), (1500, 530), (1560, 580), (1620, 611), (1700, 623), (1800, 626)]) + [(mid, upper([(0, 626)])[0][1])]), 6 * u)
    pad = c.round(300, 426, 67.2)

    def tick(turn):
        """A line of the scale printed round the d-pad."""
        far = 83 if turn % 90 == 0 else 80.5 if turn % 45 == 0 else 77.6
        t, n = np.radians(turn), 0.8
        ends = [(69.8, -n), (far, -n), (far, n), (69.8, n)]
        spots = [c.at(300 + a * np.cos(t) - b * np.sin(t), 426 + a * np.sin(t) + b * np.cos(t)) for a, b in ends]
        return "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in spots) + "Z"

    def lamp(y):
        x, y = c.at(axis, y)
        p = stadium(x, y, 9.4 * u, 2.7 * u)
        return "M" + "L".join(f"{a} {b}" for a, b in p) + "Z"

    c.look(
        key,
        **shoulders(c, top, under, 5 * u, (*(c.at(x, 0)[0] for x in (135, 263)), 18 * u)),
        sticks=[{"at": c.round(x, y, 45.2), "well": 61 * u} for x, y in ((197.6, 291.3), (518.2, 416.4))],
        buttons=[
            *face(c, 622.6, 293.4, 55.8, 28),
            *arms(*pad, 23.2 * u, "disc"),
            {"input": "back", "at": c.round(350.2, 292.2, 18.2), "icon": "view"},
            {"input": "start", "at": c.round(469.2, 292.2, 18.2), "icon": "menu"},
            {"input": "none", "poly": stadium(*c.at(axis, 335.5), 19.5 * u, 10 * u), "corners": False},
            {"input": "guide", "at": c.round(axis, 209, 30.8), "icon": "xbox"},
        ],
        panels=[
            *({"d": d, "style": "shade"} for d in grips),
            {"d": bar, "style": "part"},
            {"d": curve(crease + c.flip(crease)[-2::-1]), "style": "line"},
            {"d": "".join(tick(22.5 * k) for k in range(16)), "style": "print"},
            {"d": "".join(lamp(y) for y in (411.6, 425.3, 439)), "style": "print"},
            {"d": disc(*pad), "style": "part"},
        ],
        dots=[],
    )


def three_sixty():
    """The shell from the black wireless one's render; the edges round its bumpers, black on black, by hand."""
    key = "xbox360"
    black = cv2.imread(str(pictures / FILES[key][0]))
    axis = 231.1
    c = Canvas(axis, 7, (0, 60, 463, 385), 130)
    u = c.zoom
    # From where the bumper's outer end meets the shell to its inner one.
    edge = [(67.4, 100.6), (76.7, 94.7), (87.8, 88.6), (98.9, 84.2), (110, 81.4), (121.1, 79.9), (129.4, 79.7), (137.8, 80.2), (146.4, 80.6)]
    whole = (black.max(axis=2) < 150).astype(np.uint8)
    for side in (edge, [(2 * axis - x, y) for x, y in edge]):
        above = [*side, (side[-1][0], 60), (side[0][0], 60)]
        whole = cv2.fillPoly(whole, [np.round(np.array(above)).astype(np.int32)], 0)
    half = outline(halves(largest(whole), axis), axis, 3)
    first, last = (next(i for i, p in enumerate(half) if test(p)) for test in (lambda p: p[0] < 151, lambda p: p[1] > 104))
    # The last of both edges, next to the middle, goes straight there: its sockets and the headset's dent it.
    half = [(axis, 97.5), (axis - 11, 97.45), (axis - 23, 97.2), *(p for p in half[:first] if p[0] < axis - 35), *half[first:]]
    first, last = (next(i for i, p in enumerate(half) if test(p)) for test in (lambda p: p[0] < 151, lambda p: p[1] > 104))
    half = [p for p in half if not (p[1] > 290 and p[0] > axis - 45)] + [(axis - 30, 296.6), (axis - 14, 296.3), (axis, 296.25)]
    body = nodes(spline(c.line(half[:first:6])) + spline(c.line(edge[::-1])) + spline(c.line(half[last::6] + half[-1:])), 7 * u)
    c.write(key, c.both(spline(body)), cv2.LUT(black, (255 * (np.arange(256) / 255) ** 0.6).astype(np.uint8)))
    top = spline(c.line([(67.5, 100.3), (68, 94), (69.2, 90.4), (76.7, 86), (87.8, 80), (98.9, 75.5), (110, 72.7), (118.3, 71.8), (129.4, 71.8), (136.6, 72.6), (138.8, 74.4), (141.2, 77.8), (143.8, 80.2), (146.4, 81)]))
    under = spline(c.line(edge))
    # The seam between the front and the back, seen under the grips, and the outline below it.
    below = lambda points: c.line([(x / 8, y / 8 + 270) for x, y in points])
    foot = next(i for i in range(len(half)) if half[i][1] > 300 and half[i][0] > 41)
    seam = nodes(spline([c.at(*half[foot]), *below([(400, 800), (480, 757), (595, 676), (783, 528), (951, 376), (1100, 250), (1200, 188), (1300, 139), (1500, 101), (1700, 92)]), (c.at(axis, 0)[0], c.at(0, 281.4)[1])]), 8 * u)
    inner = nodes(spline(c.line(half[foot::6] + half[-1:])), 8 * u)
    strip = curve(seam + c.flip(seam)[-2::-1], c.flip(inner) + inner[-2::-1]) + "Z"
    crease = nodes(spline(c.line([(104.4, 90.3), (115.6, 88.3), (126.7, 87.7), (135, 88.3), (143.3, 91.1), (151.7, 96.1), (160, 101.9), (171, 107.9), (184, 113), (204.4, 118.6), (218, 120.3), (axis, 120.6)])), 5 * u)
    pad = c.round(167.2, 227.8, 32.4)
    home = c.at(axis, 156.4)

    def lamp(turn):
        """One of the four lights round the guide button."""
        k = [np.radians(turn + t) for t in np.linspace(4, 86, 9)]
        return curve([(home[0] + 23.6 * u * np.cos(t), home[1] + 23.6 * u * np.sin(t)) for t in k])

    c.look(
        key,
        **shoulders(c, top, under, 4 * u, (*(c.at(x, 0)[0] for x in (69, 134)), 9.5 * u)),
        sticks=[{"at": c.round(x, y, 26.2), "well": 29.4 * u, "ring": [r * u, 1.3 * u]} for x, y, r in ((107, 153.4, 43.5), (290, 228.6, 45.8))],
        buttons=[
            *face(c, 354.4, 153.9, 33.1, 14.8),
            *arms(*pad, 10.6 * u, "flared"),
            {"input": "back", "at": c.round(axis - 44.9, 157.1, 10), "icon": "left"},
            {"input": "start", "at": c.round(axis + 44.9, 157.1, 10), "icon": "right"},
            {"input": "guide", "at": c.round(axis, 156.4, 20.6), "icon": "xbox"},
        ],
        panels=[
            {"d": strip, "style": "shade"},
            {"d": curve(crease + c.flip(crease)[-2::-1]), "style": "line"},
            {"d": disc(*pad[:2], 47.4 * u), "style": "line"},
            {"d": disc(*pad), "style": "part"},
            *({"d": lamp(90 * k), "style": "glow"} for k in range(4)),
        ],
        dots=[],
        tint=True,
    )


def controller_s():
    """The shell from the photo of both first controllers, the S on the right. It is measured by hand on the
    photo four times enlarged; the two halves are averaged, as the camera stood a little to one side."""
    key = "xboxS"
    photo = cv2.imread(str(pictures / FILES[key][0]))
    axis = 740
    c = Canvas(axis, 4, (495, 20, 985, 420), 100)
    u = c.zoom
    # Its raised middle stands 20 of these pixels to the right of the outline's: the parts move back by that.
    put = lambda dx, y: (axis + dx / 4, y / 4 + 20)
    left = [(1003, 123), (940, 121), (870, 114), (800, 100), (740, 84), (680, 66), (620, 75), (560, 98), (470, 130), (380, 170), (330, 208), (300, 248), (273, 310), (238, 395), (203, 490), (163, 610), (128, 730), (98, 850), (73, 960), (60, 1060), (57, 1150), (63, 1250), (76, 1330), (103, 1392), (143, 1436), (184, 1462), (225, 1471), (272, 1464), (342, 1433), (402, 1387), (452, 1327), (487, 1260), (508, 1190), (524, 1136), (540, 1108), (588, 1082), (672, 1057), (767, 1044), (896, 1036), (1002, 1034)]
    right = [(1003, 123), (1060, 122), (1130, 112), (1200, 94), (1250, 78), (1303, 66), (1365, 78), (1430, 96), (1520, 133), (1600, 180), (1652, 222), (1682, 268), (1706, 330), (1743, 420), (1773, 520), (1798, 640), (1828, 780), (1853, 900), (1866, 1000), (1871, 1120), (1865, 1230), (1848, 1330), (1828, 1397), (1792, 1448), (1752, 1478), (1715, 1481), (1678, 1469), (1618, 1433), (1558, 1377), (1508, 1300), (1476, 1220), (1456, 1150), (1428, 1112), (1372, 1086), (1316, 1070), (1232, 1053), (1120, 1039), (1002, 1034)]
    # Both sides at the same steps between the same landmarks: the peak, the widest point, the tip, the crotch.
    marks = ((5, 5), (20, 19), (26, 25), (34, 32))
    sixty = lambda line: nodes(line, np.hypot(*np.diff(np.array(line), axis=0).T).sum() / 60)
    parts = []
    for (a0, b0), (a1, b1) in zip(((0, 0), *marks), (*marks, (len(left) - 1, len(right) - 1))):
        one, two = (sixty(spline(p)) for p in (left[a0 : a1 + 1], right[b0 : b1 + 1]))
        parts += [((x0 - x1) / 2, (y0 + y1) / 2) for (x0, y0), (x1, y1) in zip(one, two)][1 if parts else 0 :]
    body = c.line([put(dx, y) for dx, y in parts])
    body = [(c.at(axis, 0)[0], body[0][1]), *nodes(body, 12 * u)[1:-1], (c.at(axis, 0)[0], body[-1][1])]
    c.write(key, c.both(spline(body)), photo)
    edge = sorted(p for p in spline(body) if p[1] < c.at(0, 85)[1] and p[0] < c.at(*put(-330, 0))[0])
    reach = (edge[0][0] + 6 * u, edge[-1][0])
    edge = [p for p in edge if reach[0] <= p[0] <= reach[1]]
    ease = lambda t: 1 - (1 - min(1.0, max(0.0, t))) ** 3
    size = reach[1] - reach[0]
    rise = [(x, y - 13 * u * ease((x - reach[0]) / (0.5 * size)) * ease((reach[1] - x) / (0.12 * size))) for x, y in edge]
    pull = thin(rise) + thin([(x, y + 6 * u) for x, y in edge])[::-1]
    pulls = [{"poly": pull}, {"poly": [[round(a, 1), b] for a, b in c.flip(pull)]}]
    at = lambda dx, y, r: c.round(*put(dx, y), r / 4)
    jewel, pad = at(0, 430, 158), at(-266, 735, 141)
    crease = [put(dx, y) for dx, y in ((-396, 111), (-335, 165), (-235, 223), (-122, 270))]
    grip = [put(dx, y) for dx, y in ((-797, 560), (-797, 640), (-790, 720), (-772, 800), (-722, 878), (-645, 960), (-555, 1030), (-478, 1082), (-455, 1106))]
    lines = []
    for line in (crease, grip):
        line = nodes(spline(c.line(line)), 8 * u)
        lines += [curve(line), curve(c.flip(line))]
    star = [[(-71, 317), (-35, 345), (0, 363)], [(0, 363), (35, 345), (71, 317)], [(71, 317), (45, 350), (29, 377)], [(29, 377), (52, 412), (82, 447)], [(82, 447), (42, 418), (0, 402)], [(0, 402), (-42, 418), (-82, 447)], [(-82, 447), (-52, 412), (-29, 377)], [(-29, 377), (-45, 350), (-71, 317)]]
    star = curve(*(c.line([put(*p) for p in side]) for side in star)) + "Z"
    c.look(
        key,
        bumpers=pulls,
        triggers=pulls,
        triggers_only=True,
        sticks=[{"at": at(dx, y, 115), "well": 177 / 4 * u} for dx, y in ((-538, 452), (262, 764))],
        buttons=[
            *face(c, *put(514, 452), 135 / 4, 62 / 4),
            *arms(*pad, 41 / 4 * u, "disc"),
            {"input": "back", "at": at(-704, 650, 54), "icon": "left"},
            {"input": "start", "at": at(-600, 760, 62), "icon": "right"},
            {"input": "lb", "at": at(540, 828, 64), "mark": DOME},
            {"input": "rb", "at": at(682, 720, 64), "icon": "ring"},
        ],
        panels=[
            *({"d": d, "style": "line"} for d in lines),
            {"d": disc(*c.at(*put(514, 452)), 137 / 4 * u), "style": "shade"},
            {"d": disc(*jewel[:2], 200 / 4 * u), "style": "line"},
            {"d": disc(*jewel), "style": "part"},
            {"d": star + xbox_word(lambda dx, y: c.at(*put(dx, y))), "style": "print"},
            {"d": disc(*pad[:2], 197 / 4 * u), "style": "line"},
            {"d": disc(*pad), "style": "part"},
        ],
        dots=[],
        tint=True,
    )


# The white button, a lit dome in its dark well, as a mark.
DOME = "M0 -0.46C0.254 -0.46 0.46 -0.254 0.46 0C0.46 0.254 0.254 0.46 0 0.46C-0.254 0.46 -0.46 0.254 -0.46 0C-0.46 -0.254 -0.254 -0.46 0 -0.46Z"


def xbox_word(at):
    """The word on the first Xbox's jewel, drawn with a pen and outlined."""
    strokes = [
        [(-111, 474), (-52, 512)], [(-52, 474), (-111, 512)],
        [(-57, 492), (-8, 492)], [(-44, 474), (-12, 474), (-6, 480), (-6, 487), (-11, 492), (-4, 498), (-4, 505), (-10, 512), (-44, 512), (-48, 505), (-48, 481), (-44, 474)],
        [(10, 474), (48, 474), (54, 481), (54, 505), (48, 512), (10, 512), (4, 505), (4, 481), (10, 474)],
        [(62, 474), (119, 512)], [(119, 474), (62, 512)],
    ]
    k, x0, y0 = 16, -130, 460
    m = np.zeros((70 * k, 260 * k), np.uint8)
    for s in strokes:
        cv2.polylines(m, [np.int32([((x - x0) * k, (y - y0) * k) for x, y in s])], False, 1, 8 * k)
    # A pen leaves round ends; the word's are cut level.
    m[: (471 - y0) * k] = 0
    m[(515 - y0) * k :] = 0
    d = ""
    for line in cv2.findContours(m, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)[0]:
        line = cv2.approxPolyDP(line, 0.5 * k, True)[:, 0]
        d += "M" + "L".join("{:.1f} {:.1f}".format(*at(x / k + x0, y / k + y0)) for x, y in line) + "Z"
    return d


MAKERS = {"xbox": series, "xboxOne": one_s, "xboxElite2": elite, "xbox360": three_sixty, "xboxS": controller_s}
for name in sys.argv[4:] or MAKERS:
    MAKERS[name]()
