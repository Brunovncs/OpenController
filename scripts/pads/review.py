"""Checks one look before anyone is asked to look at it: review.py PADS.json KEY OVERLAY.png OUT.png [WxH]

Prints what is measurably off, and writes a sheet with the overlay on the picture, the drawing,
and the DualSense to compare its finish with. WxH is the controller's size in millimetres, from
its maker. With - for OVERLAY it only prints. A warning is a question, not a verdict: some controllers really are like that, and the
answer is in the picture. No warnings does not mean it looks right.
"""
import json
import sys

import cv2
import numpy as np
from PIL import Image
from preview import FAMILY, draw, points

K = 8
# Off by more than this, a part that should be as wide as it is tall was seen at an angle.
ROUND = 0.06
# The widest gap, on the 400 by 280 grid, that still reads as two parts touching.
GAP = 1.2


def box(d):
    xs, ys = points(d)
    return min(xs), min(ys), max(xs), max(ys)


def mask(*paths):
    m = np.zeros((280 * K, 400 * K), np.uint8)
    for d in paths:
        for piece in d.split("Z"):
            if piece.strip():
                cv2.fillPoly(m, [np.int32(np.round(np.array(list(zip(*points(piece)))) * K))], 1)
    return m


def gap(upper, lower):
    """How far `upper` stands off `lower`, the median over the columns both are in."""
    cols = np.nonzero(upper.any(axis=0) & lower.any(axis=0))[0]
    if not cols.size:
        return None
    foot = upper.shape[0] - 1 - np.argmax(upper[::-1, cols], axis=0)
    return float(np.median(np.argmax(lower[:, cols], axis=0) - foot)) / K


def check(p, size=None):
    out = []
    parts = {b["input"]: b for b in p["buttons"]}
    at = {k: b["circle"] for k, b in parts.items() if "circle" in b}
    if all(f in at for f in ("south", "east", "west", "north")):
        wide, tall = at["east"][0] - at["west"][0], at["south"][1] - at["north"][1]
        if wide > 0 and tall > 0 and abs(tall / wide - 1) > ROUND:
            out.append(f"the face buttons stand {wide:.1f} wide by {tall:.1f} tall: was the source taken at an angle?")
    if all("d" in parts.get(a, {}) for a in ("up", "down", "left", "right")):
        wide = box(parts["right"]["d"])[2] - box(parts["left"]["d"])[0]
        tall = box(parts["down"]["d"])[3] - box(parts["up"]["d"])[1]
        if abs(tall / wide - 1) > ROUND:
            out.append(f"the d-pad is {wide:.1f} wide by {tall:.1f} tall: was the source taken at an angle?")
    if size:
        shapes = [box(d) for d in [p["body"], *p.get("bumpers", [])]]
        wide = max(b[2] for b in shapes) - min(b[0] for b in shapes)
        tall = max(b[3] for b in shapes) - min(b[1] for b in shapes)
        real = size[0] / size[1]
        if abs(wide / tall / real - 1) > 0.04:
            out.append(f"the outline is {wide / tall:.3f} times as wide as tall, the controller {real:.3f}")
    for b in p["buttons"]:
        if b["input"] not in ("south", "east", "west", "north", "up", "down", "left", "right", "touchpad") and not (b.get("icon") or b.get("mark") or b.get("label")):
            out.append(f"{b['input']} has no symbol: is it blank on the real one?")
    body, bumpers, triggers = p["body"], p.get("bumpers", []), p.get("triggers", [])
    for names, uppers, lowers in (("bumper and the body", bumpers, [body] * 2), ("trigger and the bumper", triggers, bumpers)):
        for side, u, low in zip(("left", "right"), uppers, lowers):
            g = gap(mask(u), mask(low))
            if g is None or g > GAP:
                out.append(f"the {side} {names} do not touch" + (f": {g:.1f} apart" if g else ""))
    return out


if __name__ == "__main__":
    pads, key, overlay, dest = sys.argv[1:5]
    pads = json.load(open(pads, encoding="utf-8"))
    size = tuple(map(float, sys.argv[5].split("x"))) if len(sys.argv) > 5 else None
    for line in check(pads[key], size) or ["nothing measurably off"]:
        print("-", line)
    if overlay == "-":
        sys.exit()
    seen = Image.open(overlay).convert("RGB")
    seen.thumbnail((1200, 840))
    sheet = Image.new("RGB", (seen.width + 800, max(1120, seen.height)), "black")
    sheet.paste(seen, (0, 0))
    sheet.paste(draw(pads[key], FAMILY.get(key)), (seen.width, 0))
    sheet.paste(draw(pads["dualsense"], FAMILY["dualsense"]), (seen.width, 560))
    sheet.save(dest)
