# Glasspit

**Website and live demo: https://aonedott.github.io/GlassMFD/**

Touchscreen MFD panels for Star Citizen, on the gaming PC or on another device over your home Wi-Fi.
Uses the game's official Telemetry API.
Unofficial fan project, not affiliated with or endorsed by Cloud Imperium Games.

| Part | Runs on | What it does |
|---|---|---|
| `GlasspitHub.exe` | the Star Citizen PC | Reads the game and serves paired devices. Can also fill a touchscreen on that PC. |
| `GlasspitCompanion.exe` | another Windows PC or tablet | Finds the hub, pairs, and shows the panels full screen, encrypted. |
| Web interface | any phone, tablet or computer | Open the hub's address in a browser. Nothing to install. |

## Get the programs

Download them from the [latest release](https://github.com/aonedott/GlassMFD/releases/latest). There is nothing to install.

- [GlasspitHub.exe](https://github.com/aonedott/GlassMFD/releases/latest/download/GlasspitHub.exe) for the gaming PC
- [GlasspitCompanion.exe](https://github.com/aonedott/GlassMFD/releases/latest/download/GlasspitCompanion.exe) for another Windows device

They aren't code-signed, so Windows may warn that the publisher is unknown. GitHub builds them from this code; to build them yourself, install [Rust](https://rustup.rs) and run `build.cmd`.

## Updates

The programs on this branch can't do this yet. Replace them by hand. The rest of this section is about the ones on `main`.

Glasspit keeps itself up to date. A few times a day the hub looks at this repository's [releases](https://github.com/aonedott/GlassMFD/releases). It downloads a newer one and installs it by itself.

- **Never while Star Citizen is running.** It waits until the game is closed and nobody has pressed anything for a minute. The panels close, and open again a few seconds later.
- **Companions follow the hub.** They go to exactly the version the hub has, so the two always match. Phones and other browsers load the new pages by themselves.
- **Your files stay:** settings, paired devices, trips and planet pictures.
- **If a new version doesn't start,** the one before comes back by itself, with the settings as they were, and Glasspit waits for the next version.
- **Update now:** in the hub's settings, or right-click its icon and choose **Check for updates**.
- **Turn it off** with **Keep Glasspit up to date** in the hub's settings, and **Update by itself together with the hub** in the companion's window.

Versions up to 0.8.2 can't do this yet. Replace both programs by hand one last time: quit them, download both and put them where the old ones are.

A download is used only if its size and SHA-256 are the ones GitHub lists for that release. That proves it is the file published here. The programs aren't code-signed, so it can't prove more than that.
GitHub sees your internet address, as with any download, and nothing else about you or your PC. The program before the last update is kept in the `update` folder, which you can delete.
If you changed the code and built your own, turn updates off, or the next release replaces it.

## Start

1. In Star Citizen: Options > Comms, FOIP, VR & Head Tracking. Set **Game Telemetry** and **Game Telemetry Actions** to **Yes**, then copy the **Game Telemetry Passphrase**.
2. On the same PC, run `GlasspitHub.exe`. A page opens and an icon appears by the clock. Paste the passphrase, or choose **Try the demo**.
3. Right-click the icon and choose **Add a device**. If Windows Firewall asks, allow **private networks** only.
4. Then either:
   - **Phone or tablet:** scan the QR code.
   - **Windows device:** copy `GlasspitCompanion.exe` to it, run it, pick the hub and type the code.

A code works once and lasts five minutes. Devices stay paired until you remove them in the hub's settings.

**Touchscreen on the gaming PC:** right-click the icon and pick the display, or choose **Open a single MFD window**. Touching these windows doesn't take focus from the game.

## Touching it while you fly

On the gaming PC, use the full-screen panel or single MFD windows. Taps, swipes, drags and two fingers all work there while the game stays the active window, and the mouse pointer doesn't move.

- **A normal browser tab takes focus on every touch**, and a page can't prevent that. Touch one on the gaming PC and it offers to open a panel instead.
- **Opening a window** takes focus for a moment and hands it back. The icon by the clock and its menu take focus too, so open your panels before you fly.
- **Typing in a text field**, such as the passphrase, needs the keyboard, so the window takes focus until you leave the field. The rest of the settings don't need it.
- **Windows' own touch gestures still take focus.** Turn them off under Windows Settings > Bluetooth & devices > Touch: **Three- and four-finger touch gestures**, and the left and right swipes under **Touch screen edge gestures**.
- Clicking a panel with the mouse doesn't take focus either, but the game sees the mouse move. Use touch while flying.
- Run the game in borderless window mode if touching another display disturbs it.

## If a device can't connect

- Both devices must be on the same network. Guest, school and office Wi-Fi often stop devices from reaching each other.
- In Windows, the network should be set to Private and Glasspit Hub allowed through the firewall. It uses port 8950: TCP for connections, UDP so companions can find it.
- If the companion doesn't list the hub, type the address shown under **Add a device**.

## Security

- Other devices are refused until you first choose **Add a device**. You can turn access off again in settings.
- Only home-network addresses are answered. Don't forward port 8950 on your router.
- The companion's connection is encrypted and tied to your hub's certificate when it pairs.
- The browser connection is plain HTTP, so someone on the same network could read it and reuse its pairing. Use it on a network you trust, or open the address with `https://` and accept the certificate warning.
- The clipboard and the screen are never read unless you turn on the star map's options, and only the position found is shared with your paired devices.
- Paired devices see telemetry, can press buttons, and can add, change and delete [your own pages](#your-own-pages). They can't see the passphrase or change the hub's settings.

## Several devices at once

Pair as many devices as you like; each one shows its own screens and they all stay live together.

- On the gaming PC, open **Settings > Paired devices > Set up** to name a device and pick its screens from there. A device that is switched off follows when it next connects.
- Or change pages on the device itself. The hub's settings show what each one has open.

## One MFD in a window

- **Fill a whole device with one MFD:** in its settings, set **Screens on this device** to **One MFD filling the window**.
- **Add a small window on a PC:** right-click the hub's icon and choose **Open a single MFD window**, or use the same button in the companion. Open several; each keeps its own page.
  Drag the bar above it to move it, drag its left corner to resize it, and tap the cross to close it. It stays on top of other windows.
- **Switch pages:** use the arrows beside the page name, swipe left or right, press the left and right arrow keys, or tap the page name for the full list and settings.

## Pages

The first ten are the MFD views the game itself has as of Alpha 5.0. They are redrawn from the data the game shares, so some show less than the real screen.

| Page | Shows | What the game doesn't share |
|---|---|---|
| SHIP Ship overview | The ship from behind inside its ring of shields, with shield faces, hull, the ten warning systems, heading, speed, climb, G-force, fuel, boost, countermeasures and doors | Heat, armor and damage to single parts; moving strength between faces |
| FLT Flight | Speed, heading, altitude and fuel; gear, VTOL, lights and landing; flight assists; quantum spool, calibration and destination; HUD settings | Setting a route |
| PWR Power management | The game's own power screen: a column of pips for weapons, thrusters, shields, quantum drive, radar, life support, coolers and gear, with the power plants and their output; switches; doors. See [Power management](#power-management) | Real pip levels, heat, live emissions |
| WPN Weapons | Weapons, active group, gimbals, decoys and noise, aiming marks; scan, focus, ping and hail buttons, radar state, surroundings | Ammo, missile counts and locks, changing groups; targets, contacts and scan results |
| CHAR Crew | Vitals, balance, tracked contract and mobiGlas; location, law, landing and docking requests; seat, operator modes and remote turrets | Contact list and calls |
| MAP Star map | Where you are among the planets, moons, stations and places of Stanton, Pyro and Nyx, in a 3D hologram like the game's own map, with real terrain, distances, and a guide to every planet and place | Your coordinates, so see [Star map](#star-map) |
| MINE Mining | Ship, vehicle and hand mining and salvage, each with its own buttons, the rocks found where you are, and a scan signature lookup: see [Mining](#mining) | Laser power, beam output, rock and cargo readings; any control of the multi-tool |
| WARN Warnings | What is wrong right now and what was earlier, with buttons to silence and choose them: see [Warnings](#warnings). The ten warning systems, hull, doors, gear, VTOL and wings | Health, wear and heat of single parts; Repair All |
| LOG Trip log | This trip and past ones: profit, money per hour, payments, time played, distance, ships; totals for 7 days, 30 days or all, see [Trip history](#trip-history) | What a payment was for |
| PERF Performance | Frame rate, time per frame, video memory, server, connection (needs **Game Telemetry Debug Info** set to Yes in the game) | |
| ALL All actions | Every action the game offers right now | |

Pages grow to fill their display, from a small window to a 4K monitor, and put their parts in as many columns as fit. A phone scrolls.
A device that had one of the older single pages open, such as Shields or Quantum, now opens the page that took it in.

Main power off, opening or unlocking doors, and jettisoning cargo need a press and hold.
Eject, emergency exit and self-destruct are deliberately left out.

## Your own pages

Put the buttons and readouts you use most on a page of your own.

1. Tap the page name at the bottom of an MFD and choose **New page**. Start blank, or from Cockpit, Combat, Landing, Travel or Mining.
2. Choose **Add** and tap what you want. There are about 60 readouts, from speed and shields to profit per hour, and every button the game offers.
3. Drag things into place and pull a corner to resize them. Whatever is in the way moves aside, and **Undo** takes back the last step.
4. Tap **Done**. The page gets a key of its own and shows up on every paired device.

- **Change it later:** tap the pencil beside it in the page list. **Page** holds its name, the number of columns, and buttons to copy or delete it.
- **Rename or remove one thing:** tap it while you change the page.
- **With a keyboard:** arrow keys move what is selected, Shift and arrow keys resize it, and Delete removes it.
- Buttons send nothing to the game while you change a page. After that, one tap is one action. There are no macros.
- A narrow screen shows fewer columns, in the same order.

You can have 20 pages with 40 things on each. The hub keeps them in `settings.json`, so keep that file when you update. Replace the hub and the companion together, because an older one doesn't know these pages.

## Styles

Pick one under **Style** in Settings. It shows at once, and each device keeps its own.

Ships don't share one kind of screen in the game, so there is a style per ship: 28 of them from 15 makers, grouped by maker in the list. Each was redrawn from in-game pictures (Alpha 3.24 to 5.0) of that ship's screens: their outline and frame, where the warning lamps sit, the title bar, the colors and the kind of lettering. The drawings are our own and use no game artwork or logos.

- **F7 Hornet Mk II** is the default.
- The **Drake** ships have slightly pixelated text and numbers, like an old tube screen.
- **Plain** is the simplest, in your device's own lettering.
- **Match the ship I fly** changes the style when you board. A ship without a style of its own uses the closest one from its maker. On foot, or in a ship it doesn't know, the last style stays.

**Color** replaces a style's main color. **Automatic** gives it back.

## Warnings

When something needs you, a bar covers the ship's name, or the page name when one MFD fills the window. It flashes twice and goes away by itself, even if the problem is still there. Serious ones are red in most styles and flash the edge of the screen too; the rest are yellow in most styles.
If several come at once, they take turns, the worst first. The same one comes back only after it has cleared or when it gets worse. Tap the bar to clear it sooner on every connected screen. The WARN page lists what is still wrong.

- **Combat:** missile, shields low or down, one shield side down, hull damage, taking hits, decoys or noise running out.
- **Ship:** hydrogen and quantum fuel, failing systems, doors open in flight, boost used up (off until you turn it on).
- **Flying:** ground ahead, something close, stall, landing gear still up, arriving from a quantum jump.
- **You:** health, oxygen, body temperature, radiation, food and water, CrimeStat, a contract running out.

Choose them in **Settings > Warnings and sounds** or on the WARN page. Each device keeps its own choices, and can change the levels at which some of them start.
**Sound is off until you turn it on** for a device: tones, or tones and a voice. The tones are made by the page itself, not taken from the game, and only voices that are on the device are used.
A phone or browser needs one tap on the page before it may play sound, and an iPhone's silent switch can mute it.

Warnings only tell you something. They never press anything in the game, and they can only be as good as what it sends: there are no part-by-part damage, ammo or target readings.
The rules are in `src/warnings.js`.

## Limits set by the game's API

It sends ship data, not pictures of the in-game MFDs, so these pages are drawn from that data.
There is no target information, missile control or cargo list, and the in-game MFDs can't be switched from here.
Greyed-out buttons are ones the game doesn't offer in your current situation or version.

## Power management

The PWR page follows the layout of the game's Power Management screen, with the columns in the game's order. A tall block is the least a part runs on,
and an open bracket is a pip with nothing to feed. Shields only take power in SCM and the quantum drive only in NAV.

- **From the ship's parts:** power plants and their output, pips for each system, and the highest IR, EM and cross-section. These come from the game files of the version named in `src/power.js`, for 333 ships and vehicles.
- **What you have fitted:** each ship starts with its stock parts. The game names your guns, so those are taken from there. It doesn't send the other parts, so if you have swapped one, open the drop-down under its column, or under **Output** for power plants, and pick the new one from the parts that fit. Pick for all of a kind at once or one by one. This changes only the figures on the page, never the ship. The hub remembers it for each kind of ship and shows it on every device, and **Undo** in the same list goes back to stock.
- **Live from the game:** which systems are on or off, and SCM or NAV.
- **An estimate:** which pips are lit. The game doesn't send its split, so the page starts from one of its own: the least each part needs, enough cooling, then the rest shared between weapons, shields, thrusters and radar. Your moves are added to it. The real split is on the ship's own screen.

After a game patch, refresh `src/power.js` with `tools/power.py`. See [THIRD-PARTY.md](THIRD-PARTY.md).

### Moving power

The API can only switch systems on and off. For priority, the hub presses the game's default keys: F5 weapons, F6 engines, F7 shields
(tap for more, hold for maximum, with Left Alt for less or minimum) and F8 to reset.

- Turn on **Power priority keys** in the hub's settings, or on the PWR page on the gaming PC. It is off until you do.
- Drag the weapons, thrusters or shields column on the PWR page: each pip is one press. Tapping above or below the arrow is one press too, and **Min** and **Max** hold the key.
- On a narrow window or a phone, swipe, drag or turn the mouse wheel over the columns to see the rest, or use the bar and arrows under them.
- Coolers, radar, life support and the quantum drive have no keys, so they can't be moved from here. Change their share on the ship's own screen.
- Nothing is sent unless Star Citizen is the active window.
- If you changed those keys in the game, set them back to the defaults. The keys are in `press` in `src/game.rs`.
- If the game runs as administrator, Windows drops the presses unless the hub does too.
- Moves count from when you boarded or pressed **Reset pips**. Moves made in the game itself aren't seen, so press **Reset pips** if the two drift apart.

## Star map

The map is laid out like the game's own star map: a blue 3D hologram that goes from the whole system to a planet and its moons, and down to the places on the ground.

- **Drag** to turn it, and drag with the right mouse button or two fingers to move it. **Pinch**, the wheel or + and - zoom, all the way from the system to the surface and back.
- **Tap** something to pick it, and tap it twice to fly there. An orange dotted line shows the way to it.
- **Step back** goes up one level, and **My location** flies to you. The names at the bottom left do the same, next to the position in degrees and distance from the star, as the game writes it.
- The search button, or the panel on the left of a wide screen, finds places and opens the guide.

Planets, moons and stars are drawn much larger than they are, as in the game, or you couldn't see them. The orbits and the positions along them are to scale. The orange line is a straight one, because the game doesn't share the stops and fuel its own route needs. Contracts, friends, other ships and the maps inside stations aren't shared either, so they aren't shown.

The planets and moons show the game's real terrain, lit from where their star stands right now. The pictures are our own drawings from its height data, because
the game's own artwork can't be shared here. Mountains are drawn four times too tall so they show. The main colors, and how much there is of each toward the poles and on high ground, are measured from the game's star map. Where each patch lies is ours. On Nyx I the colors are picked by eye.
Crusader, ArcCorp and Pyro V have no height data, so they are smooth. You can use [your own pictures](#planet-pictures) instead. The maps are about 1 to 7 km per dot, so buildings and small craters don't show.

The guide tells you about whatever you picked, or the planet you have open:

- **Planets and moons:** air, gravity, temperature, day length, ores, plants, and a list of every place there.
- **Places:** landing pads, hangars, services, who holds it, whether it's day or night there, and each shop with its goods and prices.
- **Find a place or a shop:** search for a place or something to buy, or tap a service such as Refinery to see the nearest ones.

Small dots are caves, camps, wrecks and other small sites. Zoom in to tap them. Many of them have no name of their own in the game.
Facts come from the files of Alpha 5.0. Shops and prices were reported by players to [UEX](https://uexcorp.space) and are a copy from the date shown, so nothing is looked up online while you play.
What neither source has says "Not known". To refresh it after a patch, run `tools/guide.py`; it leaves out price reports older than a year.

The API names the place you're at and gives speed and heading, but no coordinates. The map says which kind of position it shows:

- **Exact:** just read, in one of the two ways below.
- **Estimate:** moved along from the last reading or named place by speed and heading, or placed along a quantum jump by the distance left. The dashed circle is how far off it could be. An estimate that has drifted too far is dropped.
- **Area only:** the game names a planet or region and nothing more is known.

Two options in the hub's settings read an exact position. Both are off until you turn them on, and **neither is part of the game's official app support**.
There is no promise how Cloud Imperium Games treats them, so using them is your choice.

- **Location button:** each tap on **Show my location** opens the game's chat, types `/showlocation`, sends it and closes the chat, then reads the coordinates the game copies.
  It works only while Star Citizen is the active window, at most every three seconds, and never by itself. It replaces what you last copied.
  While this is on, the hub looks at newly copied text when the game is the active window, and ignores anything that isn't the game's exact coordinates line.
  Try it first while landed: if the chat doesn't open with Enter, the game would take the typed letters as its own keys.
- **Read my position from the screen:** open the game's console with `~`, type `r_DisplayInfo 2` and press Enter, once each time you start the game. Run the game in borderless window mode.
  The hub reads that text in the top right corner every two seconds while the game is the active window, with the text recognition in Windows. Pictures stay in memory and are never saved or sent.
  A position counts only when several readings agree.

Planets and moons spin, so after `/showlocation` the spot on the ground can be out by a few kilometers. A screen reading doesn't have that problem, and corrects it for that planet until you quit the hub.
The map is from Alpha 5.0 (build in `src/map.json`), and a patch can move things. `tools/planets.py` draws the terrain maps in `src/planets`. Its data comes from StarOrg Lab and StarOrg Codex, under the MIT license: see [THIRD-PARTY.md](THIRD-PARTY.md).

## Planet pictures

The globes can use flat maps of the planets and moons in place of the built-in ones. Right-click the icon by the clock, choose **Open in the browser**, and in the settings there, under **Planet pictures**, choose **Add pictures or a zip**.

Glasspit doesn't include or download any, because the known maps are made from Star Citizen's own artwork, which belongs to Cloud Imperium Games and which this project has no permission to share. Players have put sets online. Whether and how you may use them is between you and their owners:

- [VerseTime](https://github.com/dydrmr/VerseTime): all of Stanton and Pyro, the most detail. On that page choose **Code**, **Download ZIP** (about 170 MB).
- [SC Fleet Manager's star map data](https://github.com/elios134/sc-fleet-starmap-data): Stanton, Nyx I and all of Pyro except Pyro V, about 13 MB.

Add the zip as it is. Glasspit finds the maps in it by name, turns them so they line up with the terrain, and shades the mountains itself. Single pictures work too if they are PNG, JPEG or WebP, twice as wide as they are high, and named after the planet, such as `Daymar.png` or `Stanton_2b.png`.

They are kept in the `pictures` folder next to the hub and go only to your paired devices. **Remove them** deletes them there and brings the built-in maps back.

## Trip history

The hub logs each trip while you play, also when no page is open, and shows it on the LOG page. **Trip history** on the waiting screen opens it without the game.

- A trip starts when you spawn and ends once you have been out of the game for half an hour. Menus, loading screens and Arena Commander don't count as time played.
- Profit is what your balance gained minus what it lost while the hub was watching. Money that came or went while the hub or the game was closed isn't counted.
- Tap a payment to leave it out, such as a new ship or a gift, so that the profit and money per hour stay meaningful.
- The game doesn't say what a payment was for. When the contract you track ends within 15 seconds of a payment, the log calls it the likely source.

**Your data:** each trip is a small readable file in the `history` folder beside the hub, holding times, payments, ships, places, distance and deaths, but not your name. It is kept until you delete it.
Your paired devices can look at it and leave payments out; nothing is sent anywhere else. In the hub's settings, turn off **Keep a trip history** or delete all trips. One trip can be deleted from its own page on the gaming PC.
The demo uses made-up trips and never touches yours.

## Mining

The page has a mode for each kind of mining. **Auto** follows you: hand on foot, vehicle in a ground vehicle such as the ROC, ship otherwise. Tap a mode to stay on it.

- **Ship:** mining and scanning mode, fracture or extract, the three modules and the permanent one, ping, scan, lights, gear, and jettison (press and hold).
- **Vehicle:** the same without modules, gear and jettison.
- **Hand:** health, oxygen, temperature, air, gravity and radiation, with flashlight, helmet, visor and inventory buttons.

**Here** lists the rocks the game's files have for the planet, moon or belt you're at, most common first. Choose another place, or tap a rock to see everywhere it is found. The files put Lagrange points
and some asteroid fields in groups without saying which is which, so the page can't tell which group you are in there.

**Scan signature** turns the number a scan shows into the rock it can be. That a group of rocks shows the sum is how players know the scanner to behave; it isn't in the files.

After a game patch, refresh `src/mining.js` with `tools/mining.py`. Its data comes from StarOrg Lab: see [THIRD-PARTY.md](THIRD-PARTY.md).

## Ship outlines

The Ship overview page picks the drawing by the class name the game sends, and covers 250 ships and vehicles, with similar versions sharing one.
A ship that isn't in the list yet shows an arrow instead. `src/ships.js` holds two simplified line drawings of each: the outline from above, used on your own pages, and the ship from behind at an angle, which `tools/ships.py` works out from the outlines of the top, side and front views on
[Fleetyards](https://fleetyards.net). There are no game files or pictures in it. The ship designs belong to Cloud Imperium Games.

## Changing it

This branch holds the programs in Rust, which use less memory and processor time. Branch `main` holds the same programs in C#, which build with the compiler included in Windows. Both read each other's settings files, and either companion works with either hub.

The windows on this PC are drawn by the programs themselves (`src/draw/`, `src/face/` and `src/glass.rs`), with no browser behind them. They take their looks from the styles in `src/index.html`, but what is on each page is written again in `src/face/`, so a change to a page has to be made in both. Phones, tablets and browser tabs use the web pages. Adding devices and planet pictures is done in the browser. Start a program with `--edge` to get the windows in Edge back.

`build.cmd` rebuilds both programs. It needs [Rust](https://rustup.rs) with the C++ build tools that its installer offers. `test.cmd` runs the tests (one part contacts nghttp2.org), and `node tests/warnings.mjs` checks the warning rules.
After it, `cargo test --test touch` checks with simulated fingers that the panels leave a stand-in game in front. It uses the screen for a minute.
`tools/measure.ps1` compares the memory and processor use of two builds, and `tools/compat.ps1` checks that this version and the C# one work together.
The pages are in `src/index.html`, and your own pages with their list of readouts in `src/custom.js`. The website is in `site/`: `node site/build.mjs` puts it together, with the same pages running on a pretend ship.
If a game patch changes the API, update the field list in `src/schema.rs`
from the .proto files at https://github.com/cig-oss/starcitizen-sdk.

`settings.json` (hub) and `companion.json` (companion) sit next to the programs. The passphrase, certificate key and
companion token in them are encrypted for your Windows account, so pair again after moving to another PC.
They hold your private data, so `.gitignore` keeps them and the `history` folder out of the repository. Don't share them.
