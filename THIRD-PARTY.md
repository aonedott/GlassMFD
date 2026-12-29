# Third-party data and code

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

## Rust libraries

The programs contain these libraries, all used under the MIT license, whose text is above:

- [windows](https://github.com/microsoft/windows-rs) and its parts, Copyright (c) Microsoft Corporation
- [schannel](https://github.com/steffengy/schannel-rs), Copyright (c) 2015 steffengy
- [serde_json](https://github.com/serde-rs/json), [serde_core](https://github.com/serde-rs/serde), [itoa](https://github.com/dtolnay/itoa) and [zmij](https://github.com/dtolnay/zmij), by David Tolnay, Erick Tryzelaar and others
- [regex-lite](https://github.com/rust-lang/regex), Copyright (c) 2014 The Rust Project Developers
- [memchr](https://github.com/BurntSushi/memchr), Copyright (c) 2015 Andrew Gallant
- [taffy](https://github.com/DioxusLabs/taffy), Copyright (c) 2018 Visly Inc., Copyright (c) 2026 Taffy Authors
- [smallvec](https://github.com/servo/rust-smallvec), Copyright (c) 2018 The Servo Project Developers
- [arrayvec](https://github.com/bluss/arrayvec), Copyright (c) Ulrik Sverdrup "bluss" 2015-2023
- [bytemuck](https://github.com/Lokathor/bytemuck), Copyright (c) 2019 Daniel "Lokathor" Gee
- [strict-num](https://github.com/RazrFalcon/strict-num), Copyright (c) 2022 Yevhenii Reizner
- [image-webp](https://github.com/image-rs/image-webp), by the image-rs developers
- [quick-error](https://github.com/tailhook/quick-error), Copyright (c) 2015 The quick-error Developers
- [byteorder-lite](https://github.com/image-rs/byteorder-lite), Copyright (c) 2015 Andrew Gallant
- [cfg-if](https://github.com/rust-lang/cfg-if) and [log](https://github.com/rust-lang/log), Copyright (c) 2014 Alex Crichton and the Rust Project Developers

They also contain [tiny-skia](https://github.com/linebender/tiny-skia), under this license:

```
Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

and [arrayref](https://github.com/droundy/arrayref), under this one:

```
Copyright (c) 2015 David Roundy
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the
   distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
