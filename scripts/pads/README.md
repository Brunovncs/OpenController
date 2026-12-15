# Controller drawings

`assets/pads.json` holds the drawing of each kind of controller the window and the website show:
the outline, bumpers, triggers, sticks and every button, on a 400 by 280 grid. Each one is traced
from a front view, its maker's own where there is one, so the proportions and the places of the
controls are the real ones; nothing of the source picture is kept, only the shapes.

| Look | Traced from |
| --- | --- |
| `ultimate2`, `ultimate2c`, `ultimate`, `sn30pro` (Pro 2), `retro` (SN30) | The vector drawings in 8BitDo's manuals, download.8bitdo.com/Manual/Controller/; the triggers of the last three, which no front view shows, drawn by hand |
| `ultimateBluetooth` | `ultimate` with Nintendo's letters, as the Switch-made Ultimate Bluetooth prints them (`derive_ultimate_bt.py`) |
| `dualsense` | The front view in Sony's DualSense manual (CFI-ZCT1) |
| `dualsenseEdge` | The DualSense, with the Edge's Fn buttons (`derive_edge.py`) |
| `ds4`, `ds3` | "Dualshock 4 Layout.svg" and "Dualshock3 Layout.svg" on Wikimedia Commons, by Tokyoship, CC BY 3.0 |
| `joycons` | "Nintendo Switch Joy-Con illustration.svg" on Wikimedia Commons, public domain |
| `joyconLeft`, `joyconRight` | One half of `joycons` each, turned a quarter to be held sideways (`derive_joycon.py`) |
| `xbox` | Microsoft's straight front render of the green Xbox Wireless Controller on xbox.com |
| `switchPro` | Nintendo's own straight front render of the black Switch Pro Controller, from its US store page |
| `g820` | Redragon's front render of the Darkflame G820 on its Brazilian store (hg04f-927-7k115gx8ht.png), laid on white; every part measured, the dragon on the touchpad outlined from it |
| `gamesirG7` | The device layout drawing in GameSir's G7 SE manual (G7_SE_manual.pdf, page 1), the name on its front and the four d-pad symbols included; the G7 and G7 HE manuals show the same front |
| `gamesirNova` | The device layout drawing in GameSir's Nova Lite manual (`Manual-GameSir_Nova_Lite_EN.pdf`), the mark on its Home button and the name on its front included; its triggers, behind the bumpers there, drawn by hand as wide as its rear view has them |
| `googleStadia` | "Stadia Controller (52656461662).jpg" on Wikimedia Commons, by Simon Waldherr, CC BY-SA 2.0, turned upright, measured and made symmetric, its triggers drawn by hand (`derive_stadia.py`); the mark on its button, from "Stadia logo.svg" there, in the public domain |
| `gamesirCyclone` | The front view in GameSir's Cyclone 2 manual (GameSir_-_Cyclone_2_manual.pdf), the names and signs on its front included |
| `redragonHarrow` | Redragon's front render of the Harrow G808 V2 on its Brazilian store (redragon.store), 2500 pixels wide; the maker's name, SELECT, START and the house on the home button outlined from it |
| `redragonSaturn` | Redragon's front photo of the Saturn G807 on its Brazilian store (1e5ec2bb6b.jpg), turned upright by half a degree, its cable left out and its two halves averaged (derive_redragonSaturn.py); the maker's name and the house are the Harrow's, the same marks and sharper there |
| `razerWolverineV3` | Razer's front render of the black Wolverine V3 Pro, from the copy on manualslib.tech |
| `victrixBfg` | PDP's front render of the white Victrix Pro BFG for Xbox, from the LDLC shop page |
| `naconRev5Pro` | The vector front drawing in Nacon's own Revolution 5 Pro manual (PS5RP5_IB_EN.pdf, PDF page 6) |
| `turtleBeachStealthUltra` | Turtle Beach's front render of the Stealth Ultra, from LDLC's shop page; the name and palm mark from the vector art of its product guide |
| `xbox360` | Microsoft's straight front render of the black Xbox 360 Wireless Controller, from its xbox.com page of 2015 on web.archive.org |
| `xboxS` | Photo of both original Xbox controllers by Swaaye on Wikimedia Commons (XboxOriginalController.jpg), CC BY-SA 3.0; the S is the one on the right |
| `logitechF310` | The vector drawing of the front in Logitech's F310 quick start guide, page 1 |
| `horiOcta` | HORI's front product picture, as served by the shop LDLC; what each button sends from HORI's manual (AB03-001) |
| `atariVcs` | Atari's product photo of the Modern Controller |
| `n64` | The vector drawing in 8BitDo's 64 Bluetooth Controller manual |
| `genesis3b` | The drawing of the 3 button pad in Sega's manual for the Mega Drive Mini menu, page 3 |
| `megadrive6b` | The drawing of the 6 button pad in Sega's manual for the Mega Drive Mini menu, page 3 |
| `gamesirG7Pro` | The device layout drawing in GameSir's G7 Pro manual (GameSir-G7_Pro_manual-1.pdf), the name on its front included |
| `flydigiVader` | The front view in the manual of the Flydigi Vader 5 Pro (User_Manual_Vader_5_Pro_compressed.pdf, page 9), a vector drawing from Flydigi's store |
| `flydigiApex` | The front view in the manual of the Flydigi Apex 5 (User_Manual_Apex_5.pdf, page 3), a vector drawing from Flydigi's store |
| `flydigiApex2` | The front view in the manual of the Flydigi Apex 2 (A2Eng.pdf, page 1), a vector drawing from Flydigi's site |
| `onikumaC1` | Onikuma's own front picture of the black C1 on onikumagaming.com (2026-07-14_181726_489...jpg), its prints outlined from it |
| `leadjoyXenoPro` | LeadJoy's front render of the Xeno Pro on leadjoy.ai (XenoPro_mainImages_01.png), laid on white; its dotted name and symbols redrawn as joined squares |
| `psClassic` | The photo "PlayStation Classic Controller.jpg" by MarcelBuehner on Wikimedia Commons (CC BY-SA 4.0), laid flat, with the outline from the cover drawing of Sony's PlayStation Classic manual, checked and its inner sides corrected on a straight picture of the pad on Commons |
| `logitechExtreme3d` | Logitech's top view of the Extreme 3D Pro on logitechg.com (`3dpro-gallery-3.png`), measured and drawn by hand from above (`derive_flightstick.py`); every flight stick without a drawing of its own gets it |
| `logitechG29` | Logitech's front view of the G29 on logitechg.com (`g29-playstation-front-angle-gallery-8.png`), measured and drawn by hand (`derive_wheel.py`); every wheel without a drawing of its own gets it |
| `logitechDrivingForceGt` | "LDFGT.JPG" on Wikimedia Commons, CC BY-SA 3.0, measured and drawn by hand and made symmetric (`derive_dfgt.py`) |
| `ds4`, `dualsense`, `dualsenseEdge` triggers | The same traces, with `trigger_rise` and `trigger_scale` set so L2/R2 tuck behind L1/R1; `retrigger.py` rebuilds them from the bumpers in `pads.json` when the source is not at hand |
| `ultimate2Back`, `ultimate2cBack`, `sn30proBack` (Pro 2 only) | The rear views in the same 8BitDo manuals |
| `dualsenseEdgeBack` | The rear view in Sony's DualSense Edge manual (CFI-ZCP1), its left lever the right one mirrored |
| `flydigiVaderBack`, `flydigiApexBack` | The rear views in Flydigi's Vader 5 Pro and Apex 5 manuals; the Apex's paddles moved into their slots (`fix_apex.py`) |
| `flydigiApex2Back` | The rear view on page 2 of the same Apex 2 manual |
| `gamesirG7ProBack`, `gamesirCycloneBack` | The rear views in GameSir's G7 Pro and Cyclone 2 manuals |
| `amazonLuna` | Amazon's own front picture of the Luna Controller from its product page; the Luna mark from Wikimedia Commons' Amazon Luna logo.svg and the microphone from Amazon's help drawing |
| `arcadeStick` | Qanba's top view of the Obsidian in its instruction manual (page 1), vector, without its name, cord door and hook |
| `bitdoM30` | The front drawing in 8BitDo's M30 Bluetooth manual (M30-Bluetooth-Controller.pdf), every part measured on the vector; the names are outlines from 8BitDo's manuals, placed as in the maker's photo |
| `bitdoPro3` | The front drawing on page 2 of 8BitDo's Pro 3 manual (8BItDo-Pro-3-Bluetooth-Gamepad-for-EN.pdf), every part measured on the vector; the names are outlines from 8BitDo's manuals, placed as on the maker's render; its triggers drawn by hand |
| `bitdoSn30Pro` | The front drawing in 8BitDo's SN30 Pro 2.4G manual (SN30Pro-Wireless-Gamepad-EN.pdf), every part measured on the vector; the edge of the face plate and the surrounds of the buttons and d-pad from the maker's front render; the names are outlines from 8BitDo's manuals; its triggers drawn by hand |
| `flydigiApex6` | The manual drawing of the Flydigi Apex 5 (User_Manual_Apex_5.pdf, page 3), whose shell it shares, with the windows on the grips measured on an overhead photo of the Apex 6 Pro by HLPlanet |
| `flydigiDirewolf4` | The front view in the manual of the Flydigi Direwolf 4 (User_Manual_Direwolf_4_Compressed.pdf, page 4), a vector drawing from Flydigi's store |
| `gamecube` | Nintendo's own straight front render of the GameCube controller for Switch 2, which has the original's shell, from its US store |
| `gamesirSuperNova` | The device layout drawing in GameSir's Super Nova manual (GameSir-Super_Nova_Manual.pdf), the mark and the name on its front included; its triggers, hidden behind the bumpers there, drawn by hand as wide as the rear view has them |
| `gamesirTarantula` | The device layout drawing in GameSir's Tarantula Pro manual (GameSir-Tarantula_Pro_Manual.pdf), the name on its front included |
| `horipadSteam` | HORI's own straight front render of the Wireless HORIPAD for Steam, from LDLC's shop page |
| `horipadSwitch` | The line drawing in HORI's own manual for the HORIPAD for Nintendo Switch, page 2, with the Nintendo Switch logo from PowerA's manual, where HORI's photo has it |
| `legionGo` | Lenovo's drawing of the front in the Legion Go user guide (page 2, figure 2); the outline measured on the left half and mirrored, as the guide's callouts cut it |
| `nintendo64` | Nintendo's own straight front render of the Nintendo 64 controller for Nintendo Switch Online, from its US store |
| `nvidiaShield` | NVIDIA's own line drawing of the 2017 SHIELD Controller from its product specs page; the NVIDIA mark from Wikimedia Commons' Nvidia Logo.svg |
| `powerASwitch` | The line drawing in PowerA's own manual for the Spectra Enhanced Wired Controller for Nintendo Switch, page 1, which has the same front as the other Enhanced Wired ones |
| `powerAXbox` | The line drawing in PowerA's own manual for the Enhanced Wired Controller for Xbox Series X\|S, page 1 |
| `razerWolverineV2` | The vector front drawing in Razer's Wolverine V2 product information guide, from Argos |
| `rogAllyX` | ASUS's line drawing of the front in the RC72LA user manual (SL25272, page 14), vector |
| `rogAlly` | ASUS's line drawing of the front in the RC71L user manual (E25271, page 14), vector |
| `rogRaikiri2` | ASUS's own front render of the ROG Raikiri II, from the gallery of its product page |
| `steamController2` | The front view in Valve's manual for the 2026 Steam Controller, a small picture of a line drawing |
| `steamController` | The front view in Valve's Steam Controller Legal Guide (2016), a vector drawing. Valve's CAD files were not used |
| `steamDeck` | Valve's line drawing of the front on the Steam Deck tech specs page (tech-specs_oled_1_english.png), laid on white; every part measured |
| `superNintendo` | Straight top photo of the original Super Nintendo controller by Evan-Amos, on Wikimedia Commons, public domain |
| `switch2Pro` | Nintendo's own straight front render of the Switch 2 Pro Controller, from its US store |
| `xboxElite2` | Microsoft's straight front render of the Elite Wireless Controller Series 2 on xbox.com |
| `xboxOne` | Microsoft's straight front render of the grey and blue Xbox One S controller, from its xbox.com page of 2018 on web.archive.org |
| `generic`, `handheld` | The Ultimate 2C's outline with neutral buttons, and a handheld drawn by hand (`derive_misc.py`) |

`looks/*.json` says, for each, where its source is and where each part is (a seed point inside it,
or its circle). `trace.py` floods each part from its seed, places it on the grid and writes the
look; `build_pads.py` joins them:

    python trace.py looks/ds4.json out/ds4.json out/ds4-overlay.png   # the overlay shows what was found
    python build_pads.py ../../assets/pads.json dualsense=out/ds5.json ...
    python build_pads.py --add ../../assets/pads.json gamesirG7=out/gamesirG7.json   # one look, the rest kept

Before a new look goes in, `review.py` measures what gives a bad one away (a source taken at an
angle, buttons without their symbol, shoulders that float, an outline unlike the maker's
millimetres) and puts the overlay, the drawing and the DualSense on one sheet:

    python review.py ../../assets/pads.json googleStadia out/googleStadia-overlay.png out/review.png 163x105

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
