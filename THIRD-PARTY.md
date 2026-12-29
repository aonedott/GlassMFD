# Third-party data

`src/map.json`, which is built into both programs, has the names and positions of planets, moons, stations and places. It comes from
[StarOrg Lab](https://github.com/voidput/starorg-lab) (`public/map.json`) and [StarOrg Codex](https://github.com/voidput/starorg-codex)
(`places.json` and `turn-offsets.json`), rounded and shortened. Caves, bunkers and other sites come from StarOrg Lab's `public/map-sites.json`.

`src/guide.json` is made by `tools/guide.py`. Planet facts, services, landing pads, law and ores come from StarOrg Lab (`public/map.json`).
Shop goods, prices, and the services and pads marked as reported by players come from the [UEX](https://uexcorp.space) API, which UEX lets any project use. UEX is a community project and isn't affiliated with Cloud Imperium Games. The descriptions were written for this project.

`src/planets` was drawn by `tools/planets.py` from the terrain heights in StarOrg Lab's `public/terrain`. Its main colors, and how much there is of each by latitude and height, were measured from the planet pictures in [sc-fleet-starmap-data](https://github.com/elios134/sc-fleet-starmap-data) and [VerseTime](https://github.com/dydrmr/VerseTime). The patches are placed with random noise. No pictures from the game are included.
`src/mining.js`, the rocks on the Mining page, was made by `tools/mining.py` from the mining part of StarOrg Lab's `public/map.json`.

`src/power.js`, the power figures of each ship and of the parts that fit it, was made by `tools/power.py` from the game data the [Star Citizen Wiki](https://github.com/StarCitizenWiki/scunpacked-data) unpacks after each patch. It only has numbers and part names.

`src/fonts` has the fonts used by the styles: Barlow Semi Condensed, Chakra Petch, Exo 2, Oxanium, Quantico, Rajdhani, Saira Semi Condensed, Share Tech, Tektur, Titillium Web and VT323, unchanged from [Fontsource](https://fontsource.org). They are under the SIL Open Font License 1.1: see [`src/fonts/OFL.txt`](src/fonts/OFL.txt) for the license and the names of the authors.

The places, terrain, rocks and power figures are facts about Star Citizen, which belongs to Cloud Imperium Games. This is an unofficial fan project.

StarOrg Lab and StarOrg Codex both use this license:

```
MIT License

Copyright (c) 2026 voidput (StarOrg Lab)
Copyright (c) 2026 StarOrg Tools (StarOrg Codex)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
