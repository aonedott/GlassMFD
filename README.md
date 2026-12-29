# Glasspit

Touchscreen MFDs for Star Citizen. Run them on a second monitor, a tablet, your phone or another PC on your home Wi-Fi.

**[Try the demo in your browser](https://aonedott.github.io/GlassMFD/)**

Glasspit reads your ship through the game's official Telemetry API, so you need Alpha 5.0 or newer. So far it has only been tested with the built-in demo ship, not in the real game.

This is an unofficial fan project, not affiliated with or endorsed by Cloud Imperium Games.

## This branch

This is the Rust version of Glasspit. It does the same things as the C# version on [`main`](https://github.com/aonedott/GlassMFD) but uses less memory and processor time, because it draws its own windows instead of opening them in Edge. It hasn't been released yet, so the downloads below are the C# version. To try this one, [build it yourself](#building-and-changing-it).

You can switch between the two without losing your settings, and either companion works with either hub.

## Download

| File | Where it goes |
|---|---|
| [GlasspitHub.exe](https://github.com/aonedott/GlassMFD/releases/latest/download/GlasspitHub.exe) | The PC you play on. It reads the game and sends the data to your other devices. |
| [GlasspitCompanion.exe](https://github.com/aonedott/GlassMFD/releases/latest/download/GlasspitCompanion.exe) | Optional, for another Windows PC or tablet. It finds the hub and shows the panels full screen. |

Phones and other tablets only need a browser. Nothing has to be installed, just run the file.

Windows may warn about an unknown publisher because the programs aren't code-signed. GitHub builds them from the code here, or you can build them yourself.

## Start

1. In Star Citizen, go to Options > Comms, FOIP, VR & Head Tracking. Set **Game Telemetry** and **Game Telemetry Actions** to **Yes**, then copy the **Game Telemetry Passphrase**.
2. Run `GlasspitHub.exe` on the same PC. A page opens where you can paste the passphrase, or choose **Try the demo**.
3. To add another device, right-click the Glasspit icon by the clock and choose **Add a device**. If Windows Firewall asks, allow **private networks** only.
4. On a phone or tablet, scan the QR code. On a Windows device, run `GlasspitCompanion.exe`, pick your hub and type the code.

Each code works once and expires after five minutes. After that the device stays paired until you remove it in the hub's settings.

If you have a touchscreen on the gaming PC itself, right-click the icon and pick that display, or choose **Open a single MFD window**.

## Touching it while you fly

On the gaming PC, use the full-screen panel or the single MFD windows. You can tap, swipe and drag in them without the game losing focus or your mouse pointer moving.

A few things still take focus:

- A normal browser tab does it on every touch, and a web page can't prevent that. If you touch one on the gaming PC, Glasspit offers to open a panel instead.
- Opening a window takes focus for a moment, and so does the icon's menu. Open your panels before you fly.
- Typing in a text field needs the keyboard, so focus goes to the panel until you're done.
- Windows has its own touch gestures. Turn them off in Settings > Bluetooth & devices > Touch: **Three- and four-finger touch gestures**, plus the left and right swipes under **Touch screen edge gestures**.

Clicking a panel with the mouse keeps the game focused, but the game still sees the mouse move, so use touch in flight. If touching another display disturbs the game, try borderless window mode.

## Several devices and windows

You can pair as many devices as you like, and each one shows its own pages. Change pages on the device, or from the gaming PC under **Settings > Paired devices > Set up**. If a device is switched off, it picks up the change when it reconnects.

To fill a device with a single MFD, set **Screens on this device** to **One MFD filling the window** in its settings.

For small windows on a PC, right-click the hub's icon and choose **Open a single MFD window**. The companion has a button for the same thing. Open as many as you want. Drag the bar above a window to move it and its left corner to resize it. They stay on top of other windows.

To switch pages, use the arrows beside the page name, swipe, or press the left and right arrow keys. Tap the page name for the full list.

## Pages

These cover the ten MFD views in Alpha 5.0, plus some extras. They're drawn from the data the game sends, so some show less than the real screen.

| Page | What's on it | What the game doesn't send |
|---|---|---|
| SHIP Ship overview | Your ship from behind with its shield faces, hull, ten warning systems, heading, speed, climb, G-force, fuel, boost, countermeasures and doors | Heat, armor, damage to single parts, and any way to move shield strength between faces |
| FLT Flight | Speed, heading, altitude, fuel, gear, VTOL, lights, landing, flight assists, quantum travel and HUD settings | A way to set a route |
| PWR Power | Power plants, a column of pips per system, switches and doors ([more](#power-management)) | Real pip levels, heat and live emissions |
| WPN Weapons | Weapons, active group, gimbals, decoys and noise, aiming marks, scan, ping and hail buttons, radar state | Ammo, missile counts and locks, targets, contacts, scan results, and a way to change groups |
| CHAR Crew | Vitals, balance, tracked contract, mobiGlas, location, landing and docking requests, seat, operator modes and remote turrets | Contact list and calls |
| MAP Star map | A 3D map of Stanton, Pyro and Nyx with your position and a guide to every place ([more](#star-map)) | Your coordinates |
| MINE Mining | Ship, vehicle and hand mining and salvage, which rocks are found where, and a scan signature lookup ([more](#mining)) | Laser power, beam output, rock and cargo readings, and control of the multi-tool |
| WARN Warnings | Current and earlier warnings, the ten warning systems, hull, doors, gear, VTOL and wings ([more](#warnings)) | Health, wear and heat of single parts, and Repair All |
| LOG Trip log | Profit, money per hour, payments, time played, distance and ships for each trip ([more](#trip-history)) | What a payment was for |
| PERF Performance | Frame rate, frame time, video memory, server and connection. Set **Game Telemetry Debug Info** to Yes in the game first. | |
| ALL All actions | Every action the game offers right now | |

Pages resize to fit anything from a small window to a 4K monitor. On a phone they scroll.

Turning off main power, opening or unlocking doors and jettisoning cargo all need a press and hold. Eject, emergency exit and self-destruct are left out on purpose.

Greyed-out buttons are actions the game doesn't offer in your current situation or version. Glasspit also can't switch pages on the MFDs inside the game.

## Your own pages

You can build a page with just the buttons and readouts you use.

1. Tap the page name at the bottom of an MFD and choose **New page**. Start with a blank one, or from Cockpit, Combat, Landing, Travel or Mining.
2. Tap **Add** and pick what you want. There are about 60 readouts, and every button the game offers.
3. Drag things into place and pull a corner to resize them. **Undo** takes back the last step.
4. Tap **Done**. The page shows up on all your paired devices.

To change a page later, tap the pencil beside it in the page list. **Page** has its name, the number of columns, and buttons to copy or delete it. Tap a single item to rename or remove it. On a keyboard, the arrow keys move an item, Shift and the arrow keys resize it, and Delete removes it.

Buttons don't do anything in the game while you're editing. Afterwards each tap sends one action. There are no macros.

You can have up to 20 pages with 40 items each. They're saved in `settings.json` next to the hub.

## Styles

There are 28 styles from 15 ship makers, based on screenshots of each ship's own screens from Alpha 3.24 to 5.0. The frames, warning lamps, colors and fonts change to match. Everything was redrawn, so no game artwork or logos are used.

Pick one under **Style** in Settings. Each device remembers its own. The default is the F7 Hornet Mk II, and **Plain** is the simplest.

**Match the ship I fly** changes the style when you board a ship. If the ship doesn't have a style of its own, you get the closest one from the same maker.

**Color** overrides the style's main color. Set it back to **Automatic** to undo that.

## Warnings

When something needs your attention, a bar flashes twice over the ship or page name and then goes away. Serious warnings also flash the edge of the screen. If there are several, they take turns with the worst first. A warning only comes back if it clears and starts again, or gets worse. Tap the bar to dismiss it on every screen. Anything still wrong stays listed on the WARN page.

- **Combat:** missiles, shields low or down, one shield face down, hull damage, taking hits, low decoys or noise
- **Ship:** low hydrogen or quantum fuel, failing systems, doors open in flight, boost used up (off by default)
- **Flying:** ground ahead, something close, stall, landing gear still up, arriving from a quantum jump
- **You:** health, oxygen, body temperature, radiation, food and water, CrimeStat, a contract running out

Choose which ones you want in **Settings > Warnings and sounds**, or on the WARN page. You can also change when some of them trigger. Each device has its own settings.

Sound is off by default. You can turn on tones, or tones and a voice. Browsers need one tap on the page before they'll play sound, and an iPhone's silent switch may mute it.

Warnings never press anything in the game.

## Power management

The PWR page follows the game's Power Management screen, with the columns in the same order. A tall block is the minimum a part needs to run. An open bracket is a pip with nothing to feed. Shields only take power in SCM, and the quantum drive only in NAV.

The game says which systems are on and whether you're in SCM or NAV, but not how many pips each system has. **The lit pips are an estimate**, based on what each part needs plus any moves you make in Glasspit. Check the ship's own screen for the real split.

The power plants, pips, IR, EM and cross-section figures come from the game files and cover 333 ships and vehicles with stock parts. If you've swapped a part, pick the new one from the drop-down under its column, or under **Output** for power plants. Guns are filled in for you when the game names them. This only changes the figures on the page, not your ship. Your picks are saved per ship type and shown on every device, and **Undo** in the same list goes back to stock.

### Moving power

The API can only switch systems on and off. To move power, the hub presses the game's default keys for you: F5 for weapons, F6 for engines, F7 for shields and F8 to reset.

Turn on **Power priority keys** in the hub's settings first. Then drag the weapons, thrusters or shields column. Each pip is one key press. **Min** and **Max** hold the key. The other columns have no keys in the game, so you can't move them from here.

If it doesn't work:

- Star Citizen has to be the active window, otherwise nothing is sent.
- The keys have to be the game's defaults. If you changed them, change them back or edit `press` in `src/game.rs`.
- If the game runs as administrator, the hub has to as well.
- Glasspit can't see power you moved in the game itself. If the two don't match, press **Reset pips**.

On a narrow screen, swipe, drag or use the mouse wheel to see the rest of the columns.

## Star map

The map looks and works like the one in the game. It's a blue 3D hologram that zooms from the whole system down to places on a planet.

- Drag to turn it. Drag with two fingers or the right mouse button to move it.
- Pinch, use the mouse wheel, or tap + and - to zoom.
- Tap something to select it, or tap it twice to fly there. An orange line shows the way.
- **Step back** goes up a level, and **My location** takes you to yourself.

Planets, moons and stars are drawn much bigger than they are, but the orbits are to scale. The orange line is straight and leaves out the stops and fuel a real route needs. Contracts, friends and other ships aren't on the map because the game doesn't send them.

The terrain is drawn from the game's height data, with mountains four times taller so you can see them. The overall colors were measured from the game's star map, but the exact patches are made up, and Nyx I was colored by eye. Crusader, ArcCorp and Pyro V have no height data, so they're smooth. You can also [use your own pictures](#planet-pictures).

### Places and shops

Tap a planet, moon or place to read about it. You'll find air, gravity, temperature, ores and plants for planets, and landing pads, services, shops and prices for places. You can also search for a place or an item, or tap a service such as Refinery to see the nearest ones.

The facts come from the Alpha 5.0 game files. Shops and prices were reported by players to [UEX](https://uexcorp.space). They're a saved copy from the date shown, so they may be out of date.

### Your position

The game tells Glasspit the name of the place you're at, your speed and your heading, but not your coordinates. The map shows how sure it is:

- **Exact:** just read, using one of the two options below.
- **Estimate:** worked out from your last known position, speed and heading. The dashed circle shows how far off it could be.
- **Area only:** only the planet or region is known.

Two options in the hub's settings can read your exact position. **Neither is an official app feature, and there's no promise how Cloud Imperium Games sees them, so using them is up to you.** Both are off by default.

**Location button.** Tapping **Show my location** types `/showlocation` into the game's chat and reads the coordinates the game copies to your clipboard. That replaces whatever you had copied. It only works while the game is the active window, and at most once every three seconds. While it's on, the hub checks newly copied text when the game is active and ignores everything except the game's coordinates. Try it while landed first. If Enter doesn't open chat, the letters will be read as normal key presses.

**Read my position from the screen.** Open the game's console with `~`, type `r_DisplayInfo 2` and press Enter. You have to do this each time you start the game, and it needs borderless window mode. Every two seconds the hub reads the text in the top right corner using Windows' own text recognition. The pictures are never saved or sent.

Planets spin, so a `/showlocation` reading can be a few kilometers off on the ground. A screen reading corrects this for that planet until you quit the hub.

## Planet pictures

You can replace the built-in planet maps with flat maps of your own. Right-click the Glasspit icon, choose **Open in the browser**, then go to settings and choose **Add pictures or a zip** under **Planet pictures**.

None are included, because the maps people have made use Star Citizen's own artwork and this project doesn't have permission to share it. Players have put sets online. Whether you can use them is between you and their owners:

- [VerseTime](https://github.com/dydrmr/VerseTime) has all of Stanton and Pyro in the most detail. Choose **Code**, then **Download ZIP** (about 170 MB).
- [SC Fleet Manager's star map data](https://github.com/elios134/sc-fleet-starmap-data) has Stanton, Nyx I and all of Pyro except Pyro V (about 13 MB).

You can add the zip without unpacking it. Single pictures work too if they're PNG, JPEG or WebP, twice as wide as they are high, and named after the planet, like `Daymar.png` or `Stanton_2b.png`.

Pictures are saved in the `pictures` folder next to the hub and only sent to your paired devices. **Remove them** deletes them and brings back the built-in maps.

## Trip history

The hub logs your trips while you play, even with no page open. You can see them on the LOG page, or with **Trip history** on the waiting screen when the game isn't running.

A trip starts when you spawn and ends after you've been out of the game for half an hour. Menus, loading screens and Arena Commander don't count as time played.

Profit is the change in your balance while the hub was watching. The game doesn't say what a payment was for, so if your tracked contract ends within 15 seconds of one, the log lists it as the likely source. Tap a payment to leave it out of the profit, for example when you buy a ship.

Trips are saved as small text files in the `history` folder next to the hub and stay there until you delete them. They hold times, payments, ships, places, distance and deaths, but not your name. Your paired devices can view them, and nothing is sent anywhere else. You can turn off **Keep a trip history** or delete all trips in the hub's settings.

## Mining

There's a mode for ship, vehicle and hand mining. **Auto** picks one based on what you're doing, or you can tap a mode to stay on it.

- **Ship:** mining and scanning mode, fracture or extract, modules, ping, scan, lights, gear and jettison (press and hold)
- **Vehicle:** the same without modules, gear and jettison
- **Hand:** health, oxygen, temperature, air, gravity and radiation, plus flashlight, helmet, visor and inventory buttons

**Here** lists the rocks found where you are, most common first. Tap a rock to see where else it's found. The game files don't say which Lagrange point or asteroid field belongs to which group, so for those you only get the groups.

**Scan signature** tells you which rock a scan number could be. It assumes a cluster shows the sum of its rocks. That's how players say the scanner works, but it isn't in the game files.

## Updates

The Rust version can't update itself yet. To update it, quit both programs, build the new ones and replace the old files. Keep `settings.json` and `companion.json` so your devices stay paired, and the `history` and `pictures` folders.

The C# version does update itself. See [Updates](https://github.com/aonedott/GlassMFD#updates) on `main`.

## If a device can't connect

- Make sure both devices are on the same network. Guest, school and office Wi-Fi often block devices from seeing each other.
- Set the network to Private in Windows and allow Glasspit Hub through the firewall. It uses port 8950, TCP and UDP.
- If the companion doesn't find the hub, type in the address shown under **Add a device**.

## Security

- Other devices can't connect until you choose **Add a device**. You can turn access off again in settings.
- The hub only answers addresses on your home network. Don't forward port 8950 on your router.
- The companion's connection is encrypted and tied to your hub.
- Browsers connect over plain HTTP, so someone on the same network could read the traffic and reuse the pairing. Only use it on a network you trust, or open the address with `https://` and accept the certificate warning.
- Paired devices can see your telemetry, press buttons and edit [your own pages](#your-own-pages). They can't see the passphrase or change the hub's settings.
- The hub never reads your clipboard or screen unless you turn on the star map options above. Even then, only your position is sent to your devices.

`settings.json` (hub) and `companion.json` (companion) are saved next to the programs. The passphrase, certificate key and companion token in them are encrypted for your Windows account, so you'll need to pair again on a new PC. Don't share these files.

## Building and changing it

`build.cmd` builds both programs. Install [Rust](https://rustup.rs) first, along with the C++ build tools its installer offers.

| Command | What it does |
|---|---|
| `test.cmd` | Runs the tests. One of them contacts nghttp2.org. |
| `node tests/warnings.mjs` | Tests the warning rules |
| `cargo test --test touch` | Checks that touching a panel doesn't take focus. It uses your screen for about a minute. |
| `tools/measure.ps1` | Compares the memory and processor use of two builds |
| `tools/compat.ps1` | Checks that the Rust and C# versions work together |
| `node site/build.mjs` | Builds the website and demo |

| File | What's in it |
|---|---|
| `src/index.html` | The pages for browsers, and the styles for both |
| `src/face/` | The same pages for the windows on the PC |
| `src/draw/`, `src/glass.rs` | Drawing those windows, and moving and touching them |
| `src/custom.js` | Your own pages and their readouts |
| `src/warnings.js` | The warning rules |
| `src/ships.js` | Ship outlines for 250 ships and vehicles, simplified from [Fleetyards](https://fleetyards.net) views with `tools/ships.py`. Ships that aren't in it show an arrow. |
| `site/` | The website |

If you change a page, change it in both `src/index.html` and `src/face/`. To compare them, start either program with `--edge`, which opens its windows in Edge.

After a game patch:

- If the API changed, update the fields in `src/schema.rs` from the [.proto files](https://github.com/cig-oss/starcitizen-sdk).
- `tools/power.py` updates the power figures, `tools/mining.py` the rocks and `tools/guide.py` the places and prices. The guide skips price reports older than a year.
- `tools/planets.py` draws the terrain maps in `src/planets`.

See [THIRD-PARTY.md](THIRD-PARTY.md) for data sources and licenses. The ship designs belong to Cloud Imperium Games.
