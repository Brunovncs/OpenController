# Verification candidates

`Verified` (`crates/open-controller-core/src/rating.rs`) means someone tested OpenController on the
controller itself and everything it has works. A capture from a report is not that: it shows what
the system and SDL saw at one moment, usually with a few buttons pressed. This page lists the
controllers with real captures in the private controllers data (`controllers-data/captures` and
`catalog.md`), what those showed, and what is still to test before one is promoted.

Nothing here is promoted yet. Seven ids are verified today: DualShock 4 (`054c:05c4`, `054c:09cc`),
the Joy-Con (`057e:2006`, `057e:2007`, `057e:2008`) and the 8BitDo Ultimate 2 Wireless (`2dc8:310b`,
`2dc8:6012`).

## What a test covers

For each connection the controller has (USB, receiver, Bluetooth), on a released build:

1. It shows up with a player number, and games see one controller, not two (HidHide on Windows).
2. Every button, the extra ones included, reaches the virtual controller or can be mapped.
3. Sticks rest at the centre and reach every edge; triggers move through their whole range.
4. Rumble works, and so does each feature the catalog lists: gyro (Motion), touchpad, light bar or
   player lights, battery, pressure buttons, adaptive triggers.
5. It comes back on its own after being turned off and on, and after the PC sleeps.

Two things to keep in mind when promoting:

- `rating()` puts `Verified` before `Caveats`, so a verified model no longer shows its hint's grade.
  That is right only when the test covered the caveat too (as for `2dc8:310b`, tested in both modes).
- A verified id verifies every model that shares it. Generic ids (`045e:028e`, `0079:0006`,
  `1949:0402`) can never be promoted.

## Candidates

Ordered from the closest to verified to the furthest.

| Controller | Ids | Rating now | Captures | What they showed | Still to test |
|---|---|---|---|---|---|
| Flydigi Apex 2, Android mode | `04b4:2411` receiver, `04b4:2412` USB, `1915:0040` Bluetooth | Compatible | 5 (Windows, 0.9.3 to 0.9.13) | Every face button, sticks, triggers, D-pad, the four back buttons and C, Z and the M buttons through SDL and the app's own HID reading; air mouse gyro moved on the receiver | Rumble, battery, the air mouse in Motion, each connection end to end. `04b4:2412` is shared with the Vader 2/3 dongle (V1 protocol), which would be verified with it: test one of those too, or promote only `04b4:2411`. `045e:028e` (its 360 mode) is generic: leave it |
| Flydigi Vader 5 Pro | `37d7:2401` receiver | Caveats (`FlydigiThirdParty`) | 2 (Windows 10 and 11, 0.9.13) | The XInput listing alone, then the app's HID reading with gyro and accelerometer, gyro moving | Every button with third-party access on and off, triggers and trigger rumble, battery, gyro aiming. Promoting drops the Caveats grade: only if the test shows the note is no longer needed |
| Sony DualSense | `054c:0ce6` Bluetooth | Compatible | 1 (Windows 11, 0.9.9) | SDL's own PS5 driver, gyro, accelerometer and touchpad present; only the triggers moved | Every button, sticks, gyro aiming, touchpad, light bar and player lights, rumble, adaptive triggers, battery, and USB as well as Bluetooth |
| Sony DualShock 3 | `054c:0268` | Compatible | none | The catalog comes from DsHidMini in SXS mode and the app's own reading (`ds3.rs`), not from a report | A capture first (Report a problem), then every button and its pressure, sixaxis, rumble, player lights, battery, over USB and over Bluetooth with BthPS3 |
| Flydigi Vader 5S | `37d7:2801` | Compatible | 1 (Linux, 0.9.12) | No SDL mapping, nothing moved; on Windows it showed only as an XInput listing (`045e:02ff`) | A mode where the app reads it, then everything |
| ShanWan Twin USB Joystick | `2563:0555` USB | Compatible | 1 (Windows 10, 0.9.10) | SDL's standard mapping, both sticks moving, two HID reports | Every button on both pads of the adapter, rumble |
| PowerA Nintendo Switch wired | `20d6:a713` USB | Compatible | 1 (Linux, 0.9.12) | SDL's Switch Pro driver, one HID report, no input moved | Everything, on Windows too. The same id names the PowerA Super Mario Controller |
| Deltaco GAM-198 | `413d:2131` | Compatible | 1 (Windows 11, 0.9.1) | Read through XInput only, A pressed | A mode the app reads directly, then everything |
| Logitech Driving Force GT | `046d:c29a` USB | Compatible | 1 (Linux, 0.9.13) | A wheel left to games as it is, one button moved | Whether `Verified` should cover wheels at all: games read it directly |

Not candidates, though the data has them: the DragonRise board (`0079:0006`) and the ShanWan
BM-763 (`1949:0402`), whose ids many boards share; the Xbox ids the Flydigi pads borrow in XInput
mode (`045e:028e`, `045e:02ff`); the GameSir Super Nova and the 8BitDo Ultimate 2C, with catalog
entries but no capture.

## Promoting one

Once a test is confirmed:

1. Add the ids to `VERIFIED` in `crates/open-controller-core/src/rating.rs`, with what was tested
   in the comment, and an assertion in its `grades` test.
2. In `controllers-data`, run `python -I scripts/build.py` (it must end with `ok`).
3. Regenerate the website's list from `open-controller`:
   `cargo run -p open-controller-core --example models_json > ../open-controller-site/data/models.json`,
   then `node scripts/data-drift.mjs` in the site to compare with the last release's copy.
