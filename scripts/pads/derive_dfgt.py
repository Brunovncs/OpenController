"""The Logitech Driving Force GT, seen from the driver's seat as in "LDFGT.JPG" on Wikimedia Commons
(Gordonrox24, CC BY-SA 3.0): the round rim with one opening above the hub and two below it, the
paddles behind it, the plate with the d-pad and the PlayStation buttons on its wings, L2 and R2 on
their top edges, the round pod with L3, R3 and the dark dome, the plus and minus rocker, PS, the red
dial with its enter button, Select and Start on the lower spoke, and the sequential shifter on the
right of the base. Measured on that picture, cropped to the wheel and scaled to 1200 by 1080 pixels
(the rim's centre near 540, 536 and its radius 490), and drawn by hand and made symmetric, as a black
wheel on a black base has no lines to trace and the photo is taken a little from the side.

The wheel turns with the left stick's x, the steering, by up to `steer` degrees (`grip` on the
stick, the panels and the buttons it carries); the base and the shifter stay put. The brake and
the throttle are two pedals in the bottom corners, filled from below as they are pressed (`levers`).

    python derive_dfgt.py out/logitechDrivingForceGt.json
"""
import json
import math
import sys

# The picture's pixels onto the grid: the rim's centre at 200, 140 and its radius 135.
PX, PY, PR = 540, 536, 490
CX, CY = 200, 140
S = 135 / PR
# The rim's inner edge, a circle about the same centre.
INNER = 392
# The round pod in the middle of the plate.
POD = (540, 510, 178)


def f(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def g(x, y):
    """A point of the picture on the grid."""
    return CX + (x - PX) * S, CY + (y - PY) * S


def mirror(pts):
    return [(2 * PX - x, y) for x, y in pts]


def path(points, close=True):
    return "M" + "L".join(f"{f(x)} {f(y)}" for x, y in (g(*p) for p in points)) + ("Z" if close else "")


def arc(cx, cy, r, a0, a1, steps):
    """Points of the circle of radius r about cx, cy, from a0 to a1 degrees (y down)."""
    return [(cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))
            for a in (a0 + (a1 - a0) * i / steps for i in range(steps + 1))]


def angle(x, y, cx=PX, cy=PY):
    return math.degrees(math.atan2(y - cy, x - cx))


def circle(x, y, r):
    """A circle in the picture's pixels as a path on the grid."""
    x, y = g(x, y)
    r *= S
    k = r * 0.5523
    return (f"M{f(x + r)} {f(y)}C{f(x + r)} {f(y + k)} {f(x + k)} {f(y + r)} {f(x)} {f(y + r)}"
            f"C{f(x - k)} {f(y + r)} {f(x - r)} {f(y + k)} {f(x - r)} {f(y)}"
            f"C{f(x - r)} {f(y - k)} {f(x - k)} {f(y - r)} {f(x)} {f(y - r)}"
            f"C{f(x + k)} {f(y - r)} {f(x + r)} {f(y - k)} {f(x + r)} {f(y)}Z")


def rrect(x, y, w, h, r):
    """A rounded key, centred on x, y in the picture, w by h with corners of r pixels."""
    pts = []
    for cx, cy, a0 in ((x + w / 2 - r, y - h / 2 + r, -90), (x + w / 2 - r, y + h / 2 - r, 0),
                       (x - w / 2 + r, y + h / 2 - r, 90), (x - w / 2 + r, y - h / 2 + r, 180)):
        pts += [(cx + r * math.cos(math.radians(a0 + 90 * i / 4)), cy + r * math.sin(math.radians(a0 + 90 * i / 4)))
                for i in range(5)]
    return path(pts)


def arms(x, y, s, w):
    """The d-pad's four arms about x, y in the picture, each s long and w wide."""
    h, t = w / 2, w / 2 * 0.9
    shapes = {
        "up": [(x - h, y - s), (x + h, y - s), (x + h, y - t), (x, y - 2), (x - h, y - t)],
        "down": [(x - h, y + s), (x + h, y + s), (x + h, y + t), (x, y + 2), (x - h, y + t)],
        "left": [(x - s, y - h), (x - s, y + h), (x - t, y + h), (x - 2, y), (x - t, y - h)],
        "right": [(x + s, y - h), (x + s, y + h), (x + t, y + h), (x + 2, y), (x + t, y - h)],
    }
    return {k: path(v) for k, v in shapes.items()}


# The plate's wings meet the rim at these heights.
WING_TOP, WING_BOTTOM = 425, 608
top_left = (PX - math.sqrt(INNER ** 2 - (PY - WING_TOP) ** 2), WING_TOP)
bottom_left = (PX - math.sqrt(INNER ** 2 - (WING_BOTTOM - PY) ** 2), WING_BOTTOM)

# The top opening: the rim's inner edge over the top, then back along the right wing, over the
# pod and along the left wing.
px, py, pr = POD
pod_meet = px - math.sqrt(pr ** 2 - (py - 415) ** 2)
a_left = angle(*top_left) % 360
top_hole = arc(PX, PY, INNER, a_left, 540 - a_left, 48)
top_hole += [(2 * PX - pod_meet, 415)] + arc(px, py, pr, angle(2 * PX - pod_meet, 415, px, py),
                                             angle(pod_meet, 415, px, py), 24)[1:]
# The lower openings, between the wing, the rocker's pod, the lower spoke and the rim.
spoke_rim = (445, PY + math.sqrt(INNER ** 2 - (PX - 445) ** 2))
lower_left = [bottom_left, (355, 603), (350, 628), (354, 680), (380, 712), (418, 722), (470, 712),
              (462, 820), spoke_rim]
lower_left += arc(PX, PY, INNER, angle(*spoke_rim), angle(*bottom_left), 20)[1:-1]
rim = circle(PX, PY, PR)
holes = [path(top_hole[::-1]), path(lower_left[::-1]), path(mirror(lower_left))]
wheel = rim + "".join(holes)

wing = [bottom_left, top_left, (pod_meet, 415)]
wing += mirror(wing[::-1])
spoke = [(472, 690), (462, 820), (440, 920)]
spoke += mirror(spoke[::-1])
paddle = [(236, 425), (238, 394), (230, 377), (215, 370), (200, 375), (189, 392), (186, 425)]

look = {
    # The base behind the wheel, its two feet showing below the rim, and the shifter's housing on
    # its right.
    "body": path([(100, 650), (1045, 650), (1045, 572), (1053, 560), (1087, 560), (1095, 572), (1095, 830), (980, 830),
                  (970, 1000), (880, 1000), (870, 830), (210, 830), (200, 1000), (110, 1000), (100, 830)]),
    "panels": [
        {"style": "shade", "d": path(wing), "grip": True},
        {"style": "part", "d": path(spoke), "grip": True},
        {"style": "part", "d": circle(px, py, pr), "grip": True},
        {"style": "line", "d": circle(px, py, pr - 16), "grip": True},
        {"style": "shade", "d": circle(540, 515, 95), "grip": True},
        {"style": "part", "d": circle(418, 650, 72), "grip": True},
        {"style": "part", "d": circle(662, 650, 70), "grip": True},
        {"style": "line", "d": path([(352, 650), (484, 650)], close=False), "grip": True},
        {"style": "shade", "d": rrect(540, 845, 190, 36, 6), "grip": True},
        # The sequential shifter: its stick and its knob, which stay with the base.
        {"style": "line", "d": path([(1070, 560), (1070, 455)], close=False)},
        {"style": "part", "d": circle(1070, 432, 28)},
    ],
    # The brake and the throttle, in the bottom corners.
    "levers": [
        {"input": "lt", "d": "M20 210C20 206 22 204 26 204H46C50 204 52 206 52 210V258C52 262 50 264 46 264H26C22 264 20 262 20 258Z",
         "handle": False},
        {"input": "rt", "d": "M354 198C354 194 356 192 360 192H376C380 192 382 194 382 198V258C382 262 380 264 376 264H360C356 264 354 262 354 258Z",
         "handle": False},
    ],
    "sticks": [{"circle": [CX, CY, 1], "well": 1, "grip": wheel, "steer": 450}],
    "buttons": [
        # The paddles behind the rim, their blades showing above the wings.
        {"input": "lb", "d": path(paddle), "grip": True},
        {"input": "rb", "d": path(mirror(paddle)), "grip": True},
        {"input": "misc3", "d": rrect(316, 400, 80, 42, 9), "label": "L2", "grip": True},
        {"input": "misc2", "d": rrect(764, 400, 80, 42, 9), "label": "R2", "grip": True},
        {"input": "south", "circle": [*g(802, 525), 18 * S], "grip": True},
        {"input": "east", "circle": [*g(839, 488), 18 * S], "grip": True},
        {"input": "west", "circle": [*g(765, 488), 18 * S], "grip": True},
        {"input": "north", "circle": [*g(802, 451), 18 * S], "grip": True},
        {"input": "lstick", "circle": [*g(452, 410), 36 * S], "grip": True},
        {"input": "rstick", "circle": [*g(628, 410), 36 * S], "grip": True},
        {"input": "misc4", "circle": [*g(418, 626), 22 * S], "icon": "plus", "grip": True},
        {"input": "misc5", "circle": [*g(418, 674), 22 * S], "icon": "minus", "grip": True},
        {"input": "misc6", "circle": [*g(662, 650), 42 * S], "grip": True},
        {"input": "guide", "circle": [*g(540, 660), 22 * S], "icon": "ps", "grip": True},
        {"input": "back", "d": rrect(514, 748, 32, 20, 5), "grip": True},
        {"input": "start", "d": rrect(566, 748, 32, 20, 5), "grip": True},
    ],
    "glyphs": "ps",
}
for name, d in arms(278, 488, 42, 26).items():
    look["buttons"].append({"input": name, "d": d, "grip": True})
for b in look["buttons"]:
    if "circle" in b:
        b["circle"] = [round(v, 2) for v in b["circle"]]
json.dump(look, open(sys.argv[1], "w"), indent=1)
print("logitechDrivingForceGt")
