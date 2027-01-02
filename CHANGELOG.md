# Changelog

Each release's section here is its release notes on GitHub. It says what changed for someone who
plays with OpenController, and whether settings carry over.

## Unreleased

- Hide a controller from the window: click the eye on it. Hidden at the top shows it again, greyed out, to bring it back. Virtual touch screens that Windows lists as controllers start hidden.
- Turn off a Bluetooth controller from the tray icon, in its menu on Windows and Linux. It is there for the controllers with the Turn off button on their page.
- A button that switches profiles now also switches back from a profile with native mode. Before, only the window or the tray icon could.
- Report a problem now also says whether a game asked for rumble and which effects the triggers have, to find out why a controller does not shake.
- Report a problem also lists the other controllers connected, which are hidden in the window, and your version of Linux or macOS.
- SCUF Valor Pro Wireless: its buttons and sticks work over Bluetooth on Windows without mapping them yourself.
- Logitech G29 and Driving Force GT: on Windows, the drawing now turns with the wheel and shows the pedals. They are still left to racing games as they are. To play a gamepad game with one, turn off Native mode on its page: the wheel steers as the left stick and the pedals are the triggers.
- BEITONG Pangu: known by name on its receiver.
- SCUF Omega in PS5 mode: known by name, with the cable or its receiver, and read like a DualSense.
- Wii Remote and Wii U Pro Controller: connecting one over Bluetooth with OpenController already open now works. Before, on Windows and macOS, it only showed up if it was connected before the app started.
- DualShock 4 over Bluetooth: when it connects with its own blue light and a touchpad that does nothing, OpenController now wakes it up by itself. Before, you had to change what games see it as and back.
- ShanWan pads named Twin USB Joystick (2563:0555): the right stick is no longer turned a quarter.
- Light brightness is now a bar from 1 to 100 %, and the light follows as you drag it.
- New: rumble strength, from 0 to 150 %, on the controller's page under Rumble. Try it shakes the controller at the strength picked. It does not apply in native mode.
- New: 8BitDo Ultimate 2 Wireless: set the lights around the sticks, on the controller's page under Lighting. Pick a theme, paint them light by light and save your own themes, have them react to the stick, choose fire or turn them off, with a bar for brightness. Each of the 3 profiles in the controller has its own colours, and you can change profile there too. It is saved in the controller, and works on its receiver.

Settings carry over.

## 1.0.6

- Windows: installing the requirements, checking for updates and sending a report work again on PCs whose Windows comes with curl 8.8.0. They failed with "the connection failed" even with the internet working. If that is your case, download this version from the site, since the update inside the app fails too.
- Linux: games no longer get button presses nobody made from a Flydigi Vader 5 Pro or Apex 5. The system lists these controllers a second time, as a generic Xbox controller, and that one is now closed to games. OpenController may ask for your password once to update its device rule.
- Linux: a Vader 5 Pro or Apex 5 keeps its player when Flydigi Space Station lets OpenController in or takes the controller back.
- Map it yourself and Map again: giving up halfway, closing the window or reconnecting the controller brings its layout back. Before, it stayed without one until OpenController was restarted. A layout you made now has its own Remove button.
- New drawings: 29 controllers now show as themselves instead of a similar one. Steam Deck, both Steam Controllers, ROG Ally and Ally X, Legion Go, Xbox One S, Xbox Elite Series 2, Switch 2 Pro, GameCube, Nintendo 64, Super Nintendo, 8BitDo Pro 3, SN30 Pro and M30, GameSir Super Nova and Tarantula Pro, Flydigi Direwolf 4 and Apex 6, Google Stadia, Amazon Luna, NVIDIA SHIELD, HORIPAD for Steam and for Switch, PowerA for Xbox and for Switch, ROG Raikiri II, Razer Wolverine V2 and arcade sticks.
- Redrawn: 30 controllers, most of them from their maker's own manual or pictures. They have the symbols printed on their buttons and the name on their front, and triggers that no longer float above the body.
- 75 more models are known by name.
- GameSir G7 Pro: L5 and R5 are drawn as buttons of their own.
- Names printed on buttons that are not round, like the back buttons, now sit in the middle of the button.

Settings carry over.

## 1.0.5

- DualShock 4 over Bluetooth: its buttons and sticks no longer stop working after a few minutes. 1.0.4 sent it its light again every few seconds, and that made it stop. The light is sent only when it changes again, as in 1.0.3.

Settings carry over.

## 1.0.4

- With no controller connected, the window shows in its middle how to connect one, by cable or Bluetooth, with links to help when it does not show up and to the list of supported controllers.
- Linux: OpenController added to your desktop's Autostart by hand now starts in the tray at sign-in too, without opening the window. This works on Plasma, GNOME and other desktops that start their session with systemd.
- On a controller's page, pressing a button on its back turns the drawing over, and pressing one on the front turns it back.
- Linux: the 8BitDo Ultimate 2C Wireless over Bluetooth is known by its name when the system gives it no IDs, so L4 and R4 work and it shows under its own name.
- Profiles: Choose a file adds a game to a profile from its .exe, without running it first.
- Profiles: Native mode with this profile leaves the controller as it is while that profile is in use or one of its games is open. It switches as the game starts, so a game that knows a DualSense or a Switch Pro Controller finds it, and the rest keep the Xbox controller.
- DualShock 4 over Bluetooth: its light comes back on its own when it reconnects before Windows notices it was gone. Before, it kept the default blue until the light or the output was changed.
- A button can be Ctrl, Shift or Alt on its own, for games that use them as keys: while the app listens for a key, press it and let go.

Settings carry over.

## 1.0.3

- Linux: OpenController now has a tray icon, in Plasma and the other desktops that show one. A click opens the window, and its menu switches each controller's profile, hides the originals, starts it when you sign in and quits. On GNOME it needs the AppIndicator extension.
- Settings: Turn off unused controllers turns a Bluetooth controller off after a time without a button pressed or a stick moved, on Windows and Linux. Pick 5 to 30 minutes, or type any time from 1 minute to 4 hours. It is off until you pick one. It works on the controllers with the Turn off button on their page.
- Windows: Turn off no longer shows for controllers on Bluetooth LE, like the 8BitDo Ultimate 2, which Windows does not let OpenController turn off.
- Light effects: With rumble now turns the light the colour you pick as the game's rumble grows. It stays red until you pick another, and follows the brightness above.

Settings carry over.

## 1.0.2

- Reinstalling HidHide or BthPS3 now uninstalls it first and asks you to restart Windows before installing it again, as their maker advises. Installing over the old one before a restart could leave some devices unable to start.
- A controller you only renamed, with nothing else changed, now keeps its name.
- Controllers in XInput mode can now be renamed on their page. Only the name is kept: games still read them as they are. Two of the same model share the name, since XInput tells them apart by nothing else.
- A controller in XInput mode now says so on its tile and its page, with what another mode would give, how to switch on models the app knows, and a link to help.
- Each controller's tile now shows player numbers 1 to 4: click one to swap players with the controller that has it, as dragging does. On controllers Windows numbers itself, the number only shows.
- A controller connecting no longer nudges the sticks for a moment in games with little or no deadzone.

Settings carry over.

## 1.0.1

- Flydigi Apex 2: the ABXY wheel can now move the left stick, the mouse, four buttons you assign, the triggers and left stick for racing games, or a DualShock 4's touchpad. Holding X, Y or B can pick another of these. You can set how far it slides and how it responds, and the right stick lets go while it slides unless you turn that off. It is under Sticks.
- DualShock 4 on Windows: games now get the fingers on the touchpad, not only its click.

Settings carry over.

## 1.0.0

OpenController is out of beta.

- Flydigi Vader 5 Pro and Apex 5: no longer listed twice when Flydigi Space Station lets third-party apps in, and games no longer read buttons stuck down through the second listing.
- Flydigi Vader 5 Pro: no longer freezes for a few seconds in games that change rumble all the time.
- Light: the + after the colours opens a palette to pick any colour by dragging.
- DualShock 4 look-alikes that ignored the light bar colour now take it.
- Flydigi Vader 2 and Apex 2 over Bluetooth are now known. They share an ID, so pick yours on the controller's page to see the right name and drawing.
- GameSir Super Nova on its receiver is now called by its name, not "GameSir dongle".
- Logitech Driving Force GT: now known, with a drawing of its own and the same Xbox layout as the G29 on Linux and macOS. Before, it showed up as not mapped.
- Controller fixes from SDL 3.4.22, for 8BitDo Ultimate 2C and Ultimate 2 Bluetooth controllers. Joy-Cons joined in the charging grip are no longer taken for Switch 2 ones, and the Flydigi Apex 4 gets its gyro.
- Triggers: the rumble a game sends can also shake the triggers, always or only while you press them. Works on the DualSense, the Flydigi Vader 4 Pro and 5 Pro, and other controllers with motors in the triggers.
- Typing a value no longer waits for the settings to be written, and a button pressed on the controller meanwhile no longer switches the page.
- The Controller Lab is gone. Its tools now sit with the control they work with, marked Experimental, and the new Triggers and Touchpad sections hold theirs.
- Triggers show live how far each one is pressed, and Motion shows live what the gyro adds to your aim and when it is paused.
- Every setting marks its default and takes a value of your own, and each section can be put back to its defaults.
- Undo for every change to a controller's settings, with Ctrl+Z, and after deleting a profile.
- Next profile and Previous profile can be put on a button, to switch profiles in a game.
- The tray menu lists each controller's profiles, and its tooltip says which one is in use.
- The window can be used with the keyboard, and screen readers name its buttons, switches and tabs.
- Copy, paste and select all work in text boxes on macOS.
- The first start opens in Portuguese or Chinese when the system uses that language.
- Network, install and update errors are shown in your language.
- After a crash OpenController starts again on its own and shows your controllers. If it crashes three times in ten minutes it stays closed and says so in the window.
- Report a problem includes the last lines of a new diagnostic log.
- macOS: Report a problem includes the real IDs and raw input of controllers that macOS reads through its own game controller support.
- Flydigi Apex 3, 4 and 5: setting the force triggers no longer holds up the other controllers.
- Linux: a controller can be shown to games as a DualShock 4, gyro included.
- Linux: .deb and .rpm packages.
- Linux: updates no longer ask for your password again unless a newly supported controller is connected.
- Linux: a hidden controller no longer shows up in games such as TowerFall as a second controller that does nothing. OpenController asks for your password once to update its device rule.

Settings carry over.

## 0.9.13

- Linux: SDL games, such as TowerFall, no longer see a hidden controller next to its Xbox one. OpenController asks for your password once to update its device rule.

Settings carry over.

## 0.9.12

- A known controller without a button layout no longer shows as not on the list.
- Without ViGEmBus, the warning stays on a controller's page in native mode too.

Settings carry over.

## 0.9.11

- Flydigi Apex 2: every button and stick on the 2.4 GHz receiver while Flydigi's app is open.
- Flydigi and DualShock 3: nothing stays held or keeps turning when the controller switches off or the PC wakes from sleep.
- 8BitDo Ultimate 2: gyro and rumble keep working after reconnecting over Bluetooth.
- Controller fixes from SDL 3.4.20, for Switch, Flydigi Vader and Xbox One S controllers.
- PS2 adapters: an empty port no longer takes player 1, so games that only use the first controller see the one you hold.
- A controller whose buttons or sticks come out wrong can be mapped by hand on its page.

Settings carry over.

## 0.9.10

- The triggers can be remapped like any other button, under All buttons. Swapping LT and RT keeps them analog.

Settings carry over.

## 0.9.9

- Flydigi Apex 2: Home button on the 2.4 GHz receiver.

Thanks to the Apex 2 owner who sent a report after every version, until every button worked.

Settings carry over.

## 0.9.8

- Flydigi Apex 2: extra buttons and gyro on the 2.4 GHz receiver, and the ))) button.
- Legion Go S: extra buttons fixed.
- Added the Deltaco GAM-198.
- Switch controllers show Nintendo's letters on their drawing.

Settings carry over.

## 0.9.7

The Flydigi Apex 2 works fully over its cable. Its triggers no longer sit half pressed: SDL took
the ABXY wheel for them, and they now press all the way when you pull them. C, Z, M5, M6 and
Return can be assigned like the other extra buttons, and it has a drawing of its own, front and
back. On its 2.4 GHz receiver it takes one player instead of two, and once the controller is on
it gets the same fixes and the same drawing, with M1 to M4 too. Its air mouse works as a gyro, for
aiming like on a PlayStation controller. The gyro is new and untested on a real Apex 2: if it feels
too slow or too fast, change its sensitivity.

The older Flydigi controllers (Vader 2 to 4 Pro, Apex 2 to 4, Direwolf) show their battery, on the
cable and on the receiver.

The triggers of the Flydigi Apex 3, 4 and 5 push back. The Lab's trigger effects, until now for the
DualSense only, work on them too, and game mods made for Flydigi's adaptive triggers send their
effects to OpenController while Flydigi's app is closed. This is new and untested on these
controllers: if you have one, a problem report helps.

A Flydigi in its 360 mode has a button to switch it to Android mode, where its extra buttons can
be read, and says how to do it on the controller. While Flydigi's app is open, the controller's
page warns that applying a setting there switches it back to 360 mode. The hint about Flydigi
Space Station only shows when the controller really needs it, and says which firmware the Apex 5
and the Vader 5 Pro need. A problem report on a controller now reads every part of it, not only
the one games use.

Settings carry over.

## 0.9.6

The button being assigned is outlined on the drawing, and pressing a button on the controller opens it
while All buttons is open. A button can now repeat its Xbox button while held, or do nothing at all.
Esc can go into a macro, a key step in a macro can be changed by clicking it, and clicking the only
Xbox button picked lets it go. Restore defaults can be undone for a few seconds. A controller can
be given its own name, and a profile can be exported to a file and imported on another computer.

Controllers with buttons on the back are drawn from behind too: the 8BitDo Ultimate 2, Ultimate 2C
and Pro 2, the DualSense Edge, the Flydigi Vader and Apex and the GameSir G7 Pro and Cyclone 2. The
drawing turns over while a back button is being assigned, and a button on it turns it by hand. The
Ultimate 2 shows L4 and R4 from the front as well, and the DualShock 4's and DualSense's triggers sit
closer to their shoulders.

Settings carry over.

## 0.9.5

A DualShock 4 is called DualShock 4 and an 8BitDo Ultimate 2 by its own name, and one set to show
itself to games as a DualShock 4 says just that on its card. Bluetooth shows as its symbol on the
cards.

Settings carry over.

## 0.9.4

A button can now press Esc: pick it under "Keys you can't press here", since pressing Esc stops
the recording. On Windows, ViGEmBus and HidHide have a Reinstall button in Settings, for when one
is installed but stops working, and so do the PlayStation 3 drivers. Plugging in a DualShock 3
without its driver now says so on the home screen, with a button that installs it. A problem
report also carries what the controller itself sends, so buttons and triggers that never show up
can be found and fixed.

Settings carry over.

## 0.9.3

The window moves more smoothly: pages, sections, menus and the report dialog ease in instead of
appearing at once. A controller's Information page no longer repeats its header, and resting the
pointer on the grade at the top explains it. The connection label is readable again in the light
theme.

Settings carry over.

## 0.9.2

Controllers in Xbox mode (XInput) now show "Extra buttons not showing up?" under Extra buttons.
Rest the pointer on it to see why: that mode only sends the Xbox buttons, and the controller's
manual or app usually has another mode that sends the rest. The tips for specific controllers
moved to the same small line, so the page no longer opens with a box on top.

New versions are found even on a VPN or a shared network, where GitHub sometimes turned the
question away and the update never showed. A window left open also checks again every few hours.

Settings carry over.

## 0.9.1

Report a problem tells more about your controller. If you send it without pressing anything, it
asks you once to press the buttons that don't work. It also notes buttons the controller sends
that OpenController doesn't use yet, and for controllers made for Xbox it lists the Xbox devices
connected, so the real model can be found.

PlayStation style pads in their Xbox/PC mode, like the HORI Fighting Commander OCTA, Nacon's
Revolution Unlimited Pro and Asymmetric and the Astro C40, now say that only the Xbox buttons
reach programs in that mode. Some Nacon pads also show their real names.

Joy-Cons, as a pair or alone, are now verified: tested on the controllers themselves.

Settings carry over.

## 0.9.0

Each controller has a new Lab page with optional tools, all off until you turn them on. A
DualSense's triggers can get resistance, vibration or a click. On Windows, the touchpad can move
the mouse, and Flick Stick turns the camera with the right stick, with the gyro for fine aim. The
triggers can work as Hair Trigger, in two stages or as Hip Fire, a filter can ignore the double
presses of a worn button, emulators like Cemu can read the motion over DSU, and the light bar can
cycle colours, breathe or follow the rumble. Thanks to slkass, who built all of it.

On Windows, a DualSense's mic button can now mute the PC's microphone. The light can take a colour
typed as a code, and can be set while a controller is kept native.

Touching the touchpad now shows your fingers on the controller's drawing.

The window got simpler: the long explanations under each setting moved behind a small info mark,
and on Windows it has its own title bar. The DualShock 4's face buttons are drawn bigger.

Settings carry over.

## 0.8.22

The ShanWan pad that calls itself Twin USB Joystick, id 2563:0555, now works as a controller.
Before, it showed up as not mapped.

The Logitech G29 now also has its Xbox layout on Linux systems that read it through the kernel's
own driver, like Ubuntu. Before, it showed up there as not mapped.

On Windows, controller names no longer start with "(Standard system devices)" or the same words in
the system's language.

## 0.8.21

On the DualShock 3, L1 and R1 can now move a stick as hard as they are pressed, one each way, to
turn the camera like older games did. Pick the stick and the direction under Pressure-sensitive
buttons. Thanks to eVenent for the idea.

Pressure-sensitive buttons also have a range now. Counts from sets how light a press is ignored,
and All the way at how hard is already the full press, so you don't have to squeeze.

On any controller, the triggers can move a stick instead, LT one way and RT the other. It is
under Sticks, as Triggers as a stick.

Settings carry over.

## 0.8.20

The window is now also in Simplified Chinese, picked in Settings under Language. Thanks to
slkass for the translation.

When the virtual controller driver is missing, a controller's page now says so and takes you to
the install button. Before, only the home screen did, and the switches on the page did nothing.

Reporting a problem with nothing written under "What goes wrong?" now asks for a line once.
Pressing Send again sends it as it is.

GreenAsia pads that show up as PS3 Controller (0e8f:0003) now move the right stick up and down.
Before, it only went sideways. They are also on the list of known controllers now.

The Logitech RS50 Base for PlayStation/PC is now known as a wheel, so games made for wheels read
it as it is, force feedback included. Before, it showed up as a gamepad with no layout.

The 8BitDo Pro 2 Wired for Xbox that reports 2dc8:201e is now known, and both versions of it say
that P1 and P2 only copy other buttons, set in 8BitDo's app.

Aiming with the gyro while holding a button now starts on an extra button you have not assigned
anything to. If the button you pick does have an assignment, the Motion page says the game gets it
too every time you hold it.

Older Flydigi pads, like the Apex 2 and the Vader 2, no longer ask you to turn on "Allow
third-party apps to take over mappings" in Space Station. Only the newer ones need it.

Settings carry over.

## 0.8.19

The Logitech G29 now has its name and an Xbox layout on Linux and Mac. It is still left to racing
games as it is. To play a gamepad game with it, turn off Keep native on its page: the wheel steers
as the left stick, the throttle and the brake are the triggers and the paddles are the bumpers.

The G29 also has its own drawing, which turns as you steer and fills its pedals as you press them.
Other racing wheels are drawn as the G29 too, instead of as a gamepad.

Settings carry over.

## 0.8.18

The d-pad now works on the Wii U Pro Controller, the Classic Controller and the Wii Remote paired
over Bluetooth. Before, it did nothing while every other button worked.

Settings carry over.

## 0.8.17

Wii Remotes paired over Bluetooth on a Mac now work as controllers, with what is plugged into them
like the Classic Controller Pro. Before, they showed up with no buttons at all.

Settings carry over.

## 0.8.16

The 8BitDo Ultimate Bluetooth on its receiver is no longer told to move a mode switch it does not
have. Its back buttons only copy other buttons, set in 8BitDo's app. The first 8BitDo Ultimate on
its receiver is now drawn as itself, not as the Ultimate 2. If yours is the Ultimate Bluetooth, pick
it under Model on the Information page to see its own name and Nintendo's letters on the buttons.

Settings carry over.

## 0.8.15

A button can now press several Xbox buttons at once, like A and B together. Turn on Press several
at once under Xbox button and pick them.

Macros can now press Xbox buttons too, not only keys. While a macro records, the buttons you press
on the controller become steps, and the ones pressed together are one step.

On a DualShock 3, the d-pad can now move a stick: the harder you press a direction, the further
the stick goes. Pick a stick under D-pad as a stick, with the other pressure-sensitive buttons.

Settings carry over. An older version reading them leaves out the buttons that press several at
once, the macros with Xbox buttons and the d-pad stick.

## 0.8.14

Wii Remotes paired over Bluetooth on Windows now work as controllers. Before, they showed up with no
buttons at all.

Settings carry over.

## 0.8.13

VIIPER now starts. Before, it always stopped with code 80 and ViGEmBus was used instead.

Settings carry over.

## 0.8.12

usbip-win2, which VIIPER needs, now shows as installed once Windows restarts. Before, Requirements
kept showing it as not installed even though it was.

Settings carry over.

## 0.8.11

PC pads that show up as Microntek USB Joystick (0079:0006), like the KTS ones shaped as a
DualShock, now work as controllers. Before, they showed up as not mapped.

A controller whose buttons OpenController cannot read can now be mapped on its page. Map the
buttons asks for each part in turn, lights it on the drawing, and the controller then works as an
Xbox controller. Map again, under Information, starts over. A controller like this also shows its
model's name and drawing when its ids are known.

Settings carry over.

## 0.8.10

The Logitech Extreme 3D Pro now has its own drawing, with the grip leaning and turning as you
move it and the throttle filling as you push it. It is left to flight games as it is. To play a
gamepad game with it, turn off Keep native on its page and it becomes an Xbox controller: the
stick and its twist as the sticks, the throttle as the right trigger, the trigger and the thumb
button as A and B.

Flight sticks, throttles and racing wheels are no longer turned into Xbox controllers on their
own, so flight and racing games keep reading them with their twist, throttle and force feedback.
One that OpenController does not know says so on its page, with a way to send its details.

A report on a controller OpenController does not know now records the buttons, axes and hats it
sends, and names the Linux drivers as they are.

Settings carry over.

## 0.8.9

Updating HidHide now warns that its installer asks to restart Windows and opens again afterwards
to finish. That second window is expected.

Twin USB Joystick adapters that report the id 0815:0005 now work as controllers. Before, they
showed up as not mapped.

Windows on ARM gets its own build, and an update moves an ARM PC to it. HidHide has no ARM
version yet, so there the original controller can't be hidden. Linux also gets an ARM build, and
macOS is now one app for both Apple Silicon and Intel Macs.

The Windows build no longer needs the Visual C++ runtime installed to start.

If ViGEmBus stops or is updated while OpenController runs, the controllers come back on their
own once it is there again. Before, they stayed gone until OpenController was restarted. Adding a
controller over VIIPER that fails no longer freezes the other controllers for seconds.

With more than one Windows user signed in, only the one at the screen gets the controllers.

The window no longer closes when OpenController stops unexpectedly: it waits and connects again.
If the window and OpenController are different versions, it says so and offers to restart.
Renaming a profile takes accents, paste and the cursor keys like any other text box.

A macro now plays without holding up the keys of other buttons, and pressing it again while it
plays does nothing. Two buttons holding shortcuts that share a key, like Ctrl+C and Ctrl+V, no
longer let go of Ctrl when one of them is released. On Linux, keys from extra buttons work as
soon as device access is set up, without signing out first.

On macOS, profiles now switch with the program in front, and Start at login uses Login Items.
The Mac app now keeps the same signature across updates, so the Accessibility permission carries
over from here on. Updating to this version asks for it once more.
On Linux, Start with the system restarts OpenController if it stops, where the desktop allows it.
On a Steam Deck, setting up device access says to set a password first.

When OpenController quits, it leaves HidHide on if another program is still hiding a controller
with it. Uninstalling keeps your settings if a hidden controller could not be shown again. A
crash is written to crash.log in the settings folder, and the hidden controllers come back.

Settings are safer. If the file can't be read at startup, it is no longer replaced by the
defaults. A value this version can't read costs only that value, not the controller's profiles,
and settings from a newer version are kept when an older one saves. Settings carry over.

## 0.8.8

Joy-Cons can now be two controllers instead of one. On a pair's page, Split Joy-Cons makes each
Joy-Con a controller of its own, held sideways: the stick on the left, the four buttons on the
right, SL and SR as the bumpers, and the shoulder button and trigger on the end free to assign.
Join Joy-Cons puts them back together. The left Joy-Con keeps the pair's player, so games see no
controller leave. This is experimental.

A face button, bumper or any other regular button set to a key or a macro now types it. Since
0.8.6 it did nothing. Two controllers can no longer swap players when one is shown to games as a
DualShock 4 and the other as an Xbox controller, as each ended up as the other kind. When another
program held HidHide at the wrong moment, a controller could stay visible to games twice, or
hidden. OpenController now tries again until it works.

Updating from the window and installing drivers no longer fail on a slow connection. Start with
Windows now shows as off when it was turned off in Task Manager, and turning it on here works
again. Settings that an antivirus held for a moment at sign-in are no longer replaced by the
defaults. Report a problem no longer includes the address of a Bluetooth LE controller. The window
does less work while a game is in front of it. Settings carry over.

## 0.8.7

Sticks get more settings. Full tilt at makes a worn stick that no longer reaches its edge count as
pushed all the way, and the response curve slows the middle of the travel for fine aiming, or
speeds it up. Every stick setting also takes any value typed in, not only the ones offered. Each
stick can have its own settings, such as a precise curve on the right one only, and the page shows
live what games get from each stick. Measure finds where a drifting stick rests and how far it
reaches, then sets its centre, deadzone and full tilt from that, so a stick that always leans the
same way no longer needs a large deadzone. Settings carry over. If you go back to 0.8.6, both
sticks keep the left one's deadzones.

## 0.8.6

Every button can now be remapped, not only the extra ones. On a controller's Buttons page, All
buttons lists the face buttons, bumpers, stick clicks, d-pad and the middle buttons, and each can
become another Xbox button, a key or a macro. Games then stop seeing it as itself. It is kept per
profile, so a profile tied to a game gives that game its own layout without Steam. On a Switch
controller, Use the controller's letters makes the B at the bottom B in games, as printed. A tile
says Remapped while its profile changes one of these buttons, and Restore defaults puts everything
back. A touchpad click given something else no longer clicks the touchpad of a virtual DualShock 4
too. Settings carry over. If you go back to 0.8.5, it keeps them but presses both buttons.

## 0.8.5

The DualShock 3 gets more out of DsHidMini's SXS mode, all of it experimental. Its
pressure-sensitive buttons can move the triggers, as on the PlayStation 2 and 3: on its Buttons
page, pick which button moves LT and which moves RT, such as Cross to accelerate in a racing game.
Its gyro can now aim too. It only turns sideways, so tilting up and down comes from the
accelerometer. If something reads wrong, Report a problem on its Information page sends what the
controller measured.

On Windows, a controller can now be shown to games as a DualShock 4 instead of an Xbox controller,
so Steam Input and games that read a gyro get its motion sensors, the DualShock 3's included. Games
that only know Xbox controllers don't see it, so it stays off until you turn it on, under
Information or Motion. This is experimental too.

Any controller can also have a stick press the d-pad, for games played on it. It is under Sticks.
Settings carry over.

## 0.8.4

The LeadJoy Xeno Pro and Xeno Plus are now known by name and drawn as themselves. In Switch mode
the Xeno Pro reports itself as a Switch Pro Controller, so pick it under Model on its Information
page. Settings carry over.

## 0.8.3

Some controllers copy another one's USB id, so OpenController can't tell them apart. A controller
that does can now be told which model it is, under Model on its Information page, and from then
on it shows with its own name and drawing. The Onikuma C1, which reports itself as a Switch Pro
Controller, is the first one listed.

Reporting a problem with a controller that has a gyro now also sends what the gyro does while
the report is open, so a gyro that doesn't aim can be looked into without the controller in hand.
Turn the controller around a bit before pressing Send. Settings carry over.

## 0.8.2

Each controller can now be kept native from its page. Games then see the real controller, with
its own button prompts, adaptive triggers and, over the cable, haptic feedback. This also lets
OpenController work alongside a DS5Dongle. Profiles, gyro and remapping are off while a controller
stays native. Close the game before switching.

Gyro aiming has finer tuning: its own sensitivity while aiming with LT, a separate up and down
speed, a button that pauses it while held, and a press to turn it on and off instead of holding.
Under Advanced there is acceleration for fast turns, steadying for slow movements and an
adjustable anti-deadzone.

On Windows, Settings has a new Advanced section where the virtual controllers can be made with
VIIPER instead of ViGEmBus. It is experimental and off by default, and ViGEmBus stays the
recommended choice. Trying the other one can help if a game doesn't see your controller or your
PC gets blue screens. With VIIPER chosen, Requirements installs usbip-win2 and the VIIPER server.
If VIIPER does not start, OpenController goes back to ViGEmBus and tells you.

Linux got a round of fixes. A DualSense connected after OpenController starts, as over Bluetooth,
is now hidden from games. On GNOME and other Wayland desktops that leave the frame to the app, the
window has its own title bar to move, resize, maximize and close it. Players are numbered past
four. The window says when the kernel has no uinput, as on WSL, and when it couldn't ask for the
password. install.sh and uninstall.sh say when something failed, work under sudo and list missing
libraries. Setting up device access no longer writes a file to /tmp first. DualSense buttons are
right when read through their event node. The dock shows the right icon, a window that fails to
open says so, and quitting leaves no files behind.

On macOS, closing the window now ends it, as on Windows and Linux. Only the small part that keeps
your controllers working stays in the background. OpenController's own files on macOS moved to a
shorter folder, since the long one could keep it from starting. A controller slow to take rumble
no longer freezes the others. Settings carry over.

## 0.8.0

A controller that misbehaves, or that OpenController does not know, can now be reported from the
window. Report a problem, on its Information page, sends its technical details so it can be added
or fixed without having it in hand. You see everything before it is sent, and you can add the
model and what goes wrong. Each controller now shows how sure OpenController is that it works:
verified, compatible, works with a note, or not on the list yet. 320 more controllers are
recognised by name: GameSir, PowerA, Turtle Beach, Razer, SCUF, Nacon, HORI, Redragon, EasySMX
and MSI pads, the Atari VCS controllers, the Sega and NeoGeo mini consoles' pads, old Logitech,
Saitek, Thrustmaster and SideWinder pads, the original Xbox controller, and adapters for
PlayStation, GameCube, N64, Saturn and Wii controllers. 22 controllers now have a drawing of their
own, traced like the others from pictures of the real thing: the Xbox 360 controller and the original
Xbox Controller S, GameSir G7 SE, G7 Pro, Nova Lite and Cyclone 2, Flydigi Vader and Apex, Redragon
Harrow, Saturn and Darkflame G820, Razer Wolverine V3, Victrix Pro BFG, Nacon Revolution 5 Pro,
Turtle Beach Stealth Ultra, Logitech F310, HORI Fighting Commander OCTA, Atari VCS, 8BitDo 64, the
Sega Genesis and Mega Drive pads and the PlayStation Classic controller. Their buttons light up as
they are pressed, white and black, C and Z included. Settings carry over.

## 0.7.1

Every controller is drawn as it really looks. The drawings are traced from each maker's own
pictures, so a DualSense, a DualShock 4, an 8BitDo Ultimate 2 or a Switch Pro Controller has its
real outline and its buttons where they really are. The 8BitDo Ultimate 2C and the first Ultimate
have drawings of their own. Settings carry over.

## 0.7.0

A controller on its receiver no longer shows up three times. Windows sometimes lists an Xbox-style
controller a second way while it connects, and those copies appeared as extra controllers with no
button layout. Receivers that only say the controller is plugged in no longer show it as charging
at 100%. The window has a new layout: everything is centered, the controllers fill the width of
the window, players are listed in order, the battery reads 80% with a bolt while charging, and
connecting a controller is a button at the top. Settings that a newer version wrote can no longer
wipe your profiles when you go back to an older one; what can be read is kept, and the original
file is saved next to it as settings.json.bad. Connecting a controller in the middle of a game no
longer makes the others freeze for a moment: creating its Xbox controller and hiding the original
now happen apart from everyone's input. Settings carry over.

## 0.6.1

Updating or uninstalling right after OpenController opens works every time. A copy that was
still starting could miss the request to quit, so the uninstaller left the program behind and an
update could fail to replace it. Settings carry over.

## 0.6.0

Pick the language in Settings, English or Portuguese. OpenController starts in English and keeps
your choice across updates, so after updating it opens in English once until you pick again.
Uninstalling now asks whether to delete your settings and controller profiles too; choose No to
keep them for a future installation. Settings carry over.

## 0.5.0

The name is now written as one word, OpenController, in the window, the installer and the
shortcuts. The old Start menu shortcut is replaced and "Start with Windows" keeps working. The
window shows its version at the top, and the settings have a back button. Settings carry over.

## 0.4.1

"Update now" works. Until now the window closed before it could start the installer, so the
update was downloaded but never installed. From 0.3.0 or 0.4.0, download this version from the
website or this page once; from here on the button installs the next one by itself. Settings
carry over.

## 0.4.0

Controllers look like themselves. The window draws each one in its own shape, with its controls
where the real one has them: the DualSense with its touchpad and light strips, the DualShock 4,
the Xbox and Switch Pro controllers, Joy-Cons, the 8BitDo Ultimate with its star and the 8BitDo
SN30 Pro, among others. The icons are drawn instead of taken from a Windows font, so they show
on Linux and macOS too. Settings from 0.3.0 carry over.

## 0.3.0

A Windows installer, and updates. `open-controller-0.3.0-windows-x64-setup.exe` installs for your
user without administrator rights, appears in the Start menu and in Apps, where it uninstalls, and
updates an existing installation in place (including one made with `install.ps1`), keeping your
settings. When a newer version is out, the window says so in a bar at the top: on Windows "Update
now" downloads the installer, checks it and runs it; on Linux and macOS it opens the download page.
The check asks GitHub once when the window opens and can be turned off in Settings. The zip stays
for running without installing. Settings from 0.2.0 carry over.

## 0.2.0

Linux and macOS. On Linux every controller becomes an Xbox 360 controller through the kernel's
uinput, hidden from games with an exclusive grab, with the same window, extra buttons, gyro,
profiles and lights as on Windows; a tarball installs it for the user along with a udev rule. On
macOS, which lets no app create controllers, Open Controller adds keys and macros for extra buttons,
the light bar and the battery to controllers games already read.

Also new on every system: drag one controller onto another to swap players, gyro aiming added to
the right stick (always, while aiming or while a button is held), the touchpad's halves and
two-finger touch as buttons, a stick deadzone and anti-deadzone, profiles that switch with the
program in front, a light bar that blinks below 15 % battery, 268 more known controllers (602 in
all), and on Windows the extra buttons of AYANEO, ZOTAC Zone, OneXPlayer and Legion Go handhelds as
keys and macros. Settings from 0.1.0 carry over.

## 0.1.0

The first release. Any controller SDL 3 reads (PlayStation 3 to 5, Switch, 8BitDo, Steam, Flydigi
and hundreds of generic pads, over USB, Bluetooth or a receiver) becomes an Xbox 360 controller
through ViGEmBus, keeps its player slot across cables and pairings, and can be hidden from games
with HidHide. Extra buttons (back paddles, L4 and R4, Capture, the touchpad click) can press an
Xbox button, hold a key or type a macro, in up to eight profiles per controller, and DualShock 4
and DualSense light bars take the player's colour, a chosen one or the battery's. The window shows
every controller drawn live, and installs the drivers it needs when asked, checked against pinned
hashes. Tested on hardware with an 8BitDo Ultimate 2 Wireless.
