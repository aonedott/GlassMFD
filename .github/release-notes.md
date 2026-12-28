**New in this version**
- The page keys down the sides are gone in every style, and each page uses the space. The page name at the bottom, with an arrow on each side, is now there in every style. Tap it for the full page list.
- Small windows show much more of each page. The warning lamps take one row, and Ship overview keeps its readings beside the ship. On tall screens Power is larger.
- Fixed: with a few MFD windows open, the full-screen panel could sit a little too high and its buttons could stop answering.
- A new MFD window opens beside the others where there is room, and always fully on the screen.
- Fixed: a Star map panel on your own pages stayed black.
- Fixed: the Trip log was slightly too wide on some screens, and place names on the star map ran under the zoom buttons.

**From v0.9.0**
- Glasspit now keeps itself up to date from GitHub, never while Star Citizen is running. Companions follow the hub's version. If a new version doesn't start, the old one comes back. Turn it off in the hub's settings and the companion's window. Coming from v0.8.2 or older, replace both programs by hand one last time. See [Updates](https://github.com/aonedott/GlassMFD#updates).

**From v0.8.2**
- Warnings flash twice, sound once and go away by themselves. The warning lamps blink twice, then stay lit. What is still wrong is listed on the WARN page.

**From v0.8.1**
- Fixed: the columns on Power couldn't be scrolled sideways with a mouse. The wheel, dragging, and a bar with arrows under the columns all work now, and so does a drag that starts on a column in a panel window. All columns fit without scrolling on most screens.

**From v0.8.0**
- Power has a drop-down under each heading, and under Output for the power plants, to pick the parts you have really fitted. Pips, output, IR and EM then follow your loadout. It lists the parts that fit your ship, about 500 in all, remembers your picks for each ship and shows them on every device. Guns are read from the game when it names them. It changes only what the page shows, not your ship. See [Power management](https://github.com/aonedott/GlassMFD#power-management).
- Pages now change only the parts that are different instead of redrawing whole blocks, so they ask less of the device showing them.
- Fixed: the IR and EM maximums for NAV counted the quantum drive twice, and the shields, which are off in NAV.

**From v0.7.0**
- Power (PWR) is laid out like the game's own Power Management screen, with columns for the quantum drive, radar, life support, coolers and gear beside weapons, thrusters and shields. It shows your ship's power plants, their output and the pips each system takes, for 333 ships and vehicles with stock parts. The lit pips are an estimate, because the game doesn't send the real split. See [Power management](https://github.com/aonedott/GlassMFD#power-management).
- The star map (MAP) is redrawn to look and move like the game's own: one blue 3D hologram from the whole system down to the places on a planet, with the game's orbit rings, slanted names, icons, orange route line, position readout, Step back and My location. Pyro IV now circles Pyro V, as in the game. See [Star map](https://github.com/aonedott/GlassMFD#star-map).
- Planets and moons have much richer colors, measured from the game's star map.
- 22 pages became 11 fuller ones: Ship overview, Flight, Power, Weapons, Crew, Star map, Mining, Warnings, Trip log, Performance and All actions. Every reading and button is still there, and a device that had an old page open now opens the one that took it in. Pages grow to fill the display, from a small window to a 4K monitor.
- Build your own pages. Tap the page name and choose **New page**, then pick from about 60 readouts and every button, drag them into place and pull a corner to resize. The page shows up on all your devices.
- 28 ship styles from 15 makers, redrawn from in-game pictures of each ship's own screens: frame, lamps, title bar, colors and lettering. They replace the nine maker styles, and a saved style moves to that maker's best known ship. **Match the ship I fly** now follows the ship, not just its maker. Drake ships have slightly pixelated text and numbers.
- All 196 ship drawings on Ship overview are redrawn as line drawings.
- The frame, warning lamps, page keys and settings grow on big windows.
- Fixed: two cases where a swipe between pages was lost.

**From v0.6.0**
- Touching the app on the gaming PC no longer takes focus from the game. Single MFD windows and settings now work like the full-screen panel, with a bar to move, resize and close each window. A normal browser tab still takes focus on touch, so it offers to open a panel instead. See [Touching it while you fly](https://github.com/aonedott/GlassMFD#touching-it-while-you-fly).
- Ship overview (SHIP): your ship from behind inside its ring of shields, with shield faces, hull, heading, speed, climb, G-force, fuel, boost, decoys and noise on one page.

**From v0.5.0**
- Your own planet pictures: add flat maps of the planets, as files or a zip, under **Planet pictures** in the hub's settings, opened in a normal browser. Glasspit lines them up with the terrain. None are included: see [Planet pictures](https://github.com/aonedott/GlassMFD#planet-pictures).
- The built-in planets and moons have colors closer to the game's.
- **Match the ship I fly** changes the style when you board. Pick it under **Style** in Settings.
- Mining has a mode each for ship, vehicle and hand mining, which can follow what you're doing. It lists the rocks found where you are and turns a scan signature into the rock it can be.
- The LOG page keeps a trip history: profit, money per hour, payments, time played and ships for each trip, plus totals for 7 days, 30 days or all. Tap a payment to leave it out of the profit. It also opens from the waiting screen when the game isn't running. Trips are saved in a `history` folder beside the hub, on your PC only; turn it off or delete it in the hub's settings.
- Warnings: a flashing bar for missiles, shields, hull, fuel, stall, ground ahead, oxygen, CrimeStat and more. Tap it to silence it on every screen. Choose which ones you want, and turn on tones or a voice, in **Settings > Warnings and sounds**. Sound is off until you turn it on. Warnings never press anything in the game.
- The star map has a guide for every planet and place, with landing pads, services, shops and prices, and a search for places and goods. It has about 2,000 more sites, and you can look at another star system without being in it.

**From v0.4.0**
- The star map is in 3D. Planets and moons show the game's real terrain, drawn from its height data, and turn when you drag them. The whole system can be turned too.

**From v0.3.0**
- Star map: your position among the planets, moons, stations and places of Stanton, Pyro and Nyx, marked as exact or as an estimate with its margin.
- Two optional ways to read an exact position, both off until you turn them on: a button that sends `/showlocation`, and reading the `r_DisplayInfo 2` text from the screen. They aren't part of the game's official app support. See [Star map](https://github.com/aonedott/GlassMFD#star-map).

**From v0.2.0**
- Shields shows the ship you're flying, with outlines for about 250 ships and vehicles.
- Power has drag columns for weapons, thrusters and shields, and shows every system the game reports. Moving power presses the game's F5 to F8 keys, so turn on **Power priority keys** in the hub's settings first.

| File | Run it on |
|---|---|
| `GlasspitHub.exe` | The PC that runs Star Citizen (Alpha 5.0 or newer) |
| `GlasspitCompanion.exe` | Another Windows PC or tablet. Phones and other tablets just use their browser. |

There is nothing to install. The [README](https://github.com/aonedott/GlassMFD#start) has the setup steps.

- The programs aren't code-signed, so Windows may warn that the publisher is unknown. They are built from this repository by GitHub, and you can build them yourself with `build.cmd`.
- Shop goods and prices are reported by players through [UEX](https://uexcorp.space), so they can be out of date.
- The star map's data is from [StarOrg](https://github.com/voidput/starorg-lab) under the [MIT license](https://github.com/aonedott/GlassMFD/blob/main/THIRD-PARTY.md).
- They have been tested with the built-in demo ship, not yet with the real game.
- **Updating:** from v0.9.0 on, both programs update themselves. To go from an older version to this one, quit both programs and replace both files. Keep `settings.json` and `companion.json` so your devices stay paired, and the `history` and `pictures` folders.
