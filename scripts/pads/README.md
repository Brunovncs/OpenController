# Controller drawings

`assets/pads.json` holds the drawing of each kind of controller the window and the website show:
the outline, bumpers, triggers, sticks and every button, on a 400 by 280 grid. Each one is traced
from its maker's own front view, so the proportions and the places of the controls are the real
ones; nothing of the source picture is kept, only the shapes.

| Look | Traced from |
| --- | --- |
| `ultimate2`, `ultimate2c`, `ultimate`, `sn30pro` (Pro 2), `retro` (SN30) | The vector drawings in 8BitDo's manuals, download.8bitdo.com/Manual/Controller/ |
| `ultimateBluetooth` | `ultimate` with Nintendo's letters, as the Switch-made Ultimate Bluetooth prints them (`derive_ultimate_bt.py`) |
| `dualsense` | The front view in Sony's DualSense manual (CFI-ZCT1) |
| `dualsenseEdge` | The DualSense, with the Edge's Fn buttons (`derive_edge.py`) |
| `ds4`, `ds3` | "Dualshock 4 Layout.svg" and "Dualshock3 Layout.svg" on Wikimedia Commons, by Tokyoship, CC BY 3.0 |
| `joycons` | "Nintendo Switch Joy-Con illustration.svg" on Wikimedia Commons, public domain |
| `joyconLeft`, `joyconRight` | One half of `joycons` each, turned a quarter to be held sideways (`derive_joycon.py`) |
| `xbox` | The front product shot on xbox.com's Xbox Wireless Controller page |
| `switchPro` | The diagram on Nintendo's support page for the Pro Controller |
| `g820` | Redragon's front render of the Darkflame G820 on its Brazilian store (`hg04f-927-7k115gx8ht.png`), laid on white; a black pad on a black body has no lines to flood, so every part is measured |
| `gamesirG7` | GameSir's render of the G7 SE on gamesir.com |
| `gamesirNova` | GameSir's render of the Nova Lite on gamesir.com |
| `gamesirCyclone` | The front view in GameSir's Cyclone 2 manual |
| `redragonHarrow` | Redragon Brazil's store render of the Harrow G808 V2 |
| `redragonSaturn` | Redragon Brazil's store photo of the Saturn G807 |
| `razerWolverineV3` | Razer's product image of the Wolverine V3 Pro on razer.com |
| `victrixBfg` | Turtle Beach's store image of the Victrix Pro BFG Reloaded for Xbox |
| `naconRev5Pro` | Nacon's product image of the Revolution 5 Pro |
| `turtleBeachStealthUltra` | Turtle Beach's store image of the Stealth Ultra |
| `xbox360` | The front product shot in Microsoft's datasheet for the Xbox 360 Controller for Windows |
| `xboxS` | "XboxOriginalController.jpg" on Wikimedia Commons, by Swaaye, CC BY-SA 3.0 (no official front view is left online) |
| `logitechF310` | Logitech G's product image of the F310 |
| `horiOcta` | HORI Europe's product image of the Fighting Commander OCTA for Xbox |
| `atariVcs` | Atari's product photo of the VCS Modern Controller |
| `n64` | The vector drawing in 8BitDo's 64 Bluetooth Controller manual |
| `genesis3b` | Sega's drawing of the 3-button pad in the Mega Drive Mini manual |
| `megadrive6b` | Sega's drawing of the 6-button pad in the Mega Drive Mini manual |
| `gamesirG7Pro` | The device layout drawing in GameSir's G7 Pro manual |
| `flydigiVader` | The front drawing in Flydigi's Vader 5 Pro manual |
| `flydigiApex` | The front drawing in Flydigi's Apex 5 manual, its filled shapes only, so the grey callouts drop out |
| `flydigiApex2` | The front drawing on page 2 of Flydigi's Apex 2 manual (tencent-bbs.cdn.flydigi.com/flydigi/pdf/A2Eng.pdf), its callouts left out (`within`) and the two that stay inside the clip erased |
| `onikumaC1` | A retailer's front photo of the Onikuma C1 (compumarts.com), its watermark and the JPEG noise under the outline erased |
| `leadjoyXenoPro` | LeadJoy's front render of the Xeno Pro on leadjoy.ai (`XenoPro_mainImages_01.png`), laid on white and cropped to the controller; the shoulders, light-coloured on a dark body, are drawn by hand |
| `psClassic` | "PlayStation Controller transparent.png" on Wikimedia Commons, CC BY-SA 3.0 (Sony publishes no straight front view) |
| `logitechExtreme3d` | Logitech's top view of the Extreme 3D Pro on logitechg.com (`3dpro-gallery-3.png`), measured and drawn by hand from above (`derive_flightstick.py`); every flight stick without a drawing of its own gets it |
| `logitechG29` | Logitech's front view of the G29 on logitechg.com (`g29-playstation-front-angle-gallery-8.png`), measured and drawn by hand (`derive_wheel.py`); every wheel without a drawing of its own gets it |
| `logitechDrivingForceGt` | "LDFGT.JPG" on Wikimedia Commons, CC BY-SA 3.0, measured and drawn by hand and made symmetric (`derive_dfgt.py`) |
| `ds4`, `dualsense`, `dualsenseEdge` triggers | The same traces, with `trigger_rise` and `trigger_scale` set so L2/R2 tuck behind L1/R1; `retrigger.py` rebuilds them from the bumpers in `pads.json` when the source is not at hand |
| `ultimate2Back`, `ultimate2cBack`, `sn30proBack` (Pro 2 only) | The rear views in the same 8BitDo manuals |
| `dualsenseEdgeBack` | The rear view in Sony's DualSense Edge manual (CFI-ZCP1), its left lever the right one mirrored |
| `flydigiVaderBack`, `flydigiApexBack` | The rear views in Flydigi's Vader 5 Pro and Apex 5 manuals; the Apex's paddles moved into their slots (`fix_apex.py`) |
| `flydigiApex2Back` | The rear view on page 2 of the same Apex 2 manual |
| `gamesirG7ProBack`, `gamesirCycloneBack` | The rear views in GameSir's G7 Pro and Cyclone 2 manuals |
| `generic`, `handheld` | The Ultimate 2C's outline with neutral buttons, and a handheld drawn by hand (`derive_misc.py`) |

`looks/*.json` says, for each, where its source is and where each part is (a seed point inside it,
or its circle). `trace.py` floods each part from its seed, places it on the grid and writes the
look; `build_pads.py` joins them:

    python trace.py looks/ds4.json out/ds4.json out/ds4-overlay.png   # the overlay shows what was found
    python build_pads.py ../../assets/pads.json dualsense=out/ds5.json ...
    python build_pads.py --add ../../assets/pads.json gamesirG7=out/gamesirG7.json   # one look, the rest kept

A flight stick's grip, seen from above, is a `grip` path on its stick: it leans with the stick
and turns with the twist (the right stick's x) by up to `twist` degrees, carrying the buttons
marked `grip`. A wheel is a `grip` with `steer` instead: it turns with the left stick's x by up
to `steer` degrees and does not lean, and the `panels` marked `grip` (its plate, its hub) turn
with it. A throttle is a `levers` slot, filled from the back as far as its trigger; a pedal is one
with `"handle": false`. A key that is not round can still carry a `label`, printed in its middle.

A rear view (`<front>Back`) is the controller turned over, as the manuals draw it: its left side on
the right of the picture, so printed labels read normally, and every part keeps the input it is (the
paddle under the left hand is `lp1`, drawn on the right). `trace_back.py looks/u2-back.json
out/ultimate2Back.json out/u2-back.png` traces one onto its front's grid, with the shoulders and each
button given by hand in `looks/*-back.json`; `derive_four_front.py` adds a model's L4/R4 to its front,
peeking above the bumpers where the rear view has them. The window turns a controller over while a
button on its back is being assigned (`art::back_view`).

The looks traced from one model's pictures are given to its USB ids by `.drawing("key")` on its
row in `crates/open-controller-core/src/models.rs`; the rest are drawn by family. A model that
copies another's ids (the Onikuma C1 reports itself as a Switch Pro Controller) is in that row's
`.aliases(...)` instead,
and is drawn as itself once its owner picks it on its Information page. The site gets the same
from `models.json`.

It needs numpy, opencv-python-headless, Pillow and PyMuPDF. After changing `pads.json`, copy it to
the website's `data/pads.json`.
