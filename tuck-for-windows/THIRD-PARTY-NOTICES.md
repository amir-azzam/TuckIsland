# Third-party notices

## Tuck Island
Tuck, his drawing and his behaviour (`src/core/tuck.rs`, `src/ui/tuck/`) are translated from Tuck Island by amir-azzam
(https://github.com/amir-azzam/TuckIsland), `extension/core/tuck.js` and `extension/shell/tuckArt.js`.
GNU General Public License, version 3 or any later version: the text is in [LICENSE](LICENSE). Changed on 30 Dec 2026:
rewritten in Rust, with rests, eyes that follow the mouse and the beat of the music added.
The icons in `src/ui/icons.rs` marked as Tuck Island's are the paths of its `extension/icons/`; the others were drawn to match.

## Inter
The typeface Inter, Copyright 2016 The Inter Project Authors (https://github.com/rsms/inter), SIL Open Font License 1.1:
see [assets/fonts/OFL.txt](assets/fonts/OFL.txt). `assets/fonts/inter-*.ttf` are version 4.001, cut down to Latin letters,
figures and signs with fontTools.

## tiny-skia
Shapes are drawn with tiny-skia (https://github.com/linebender/tiny-skia). The way `edge` in `src/ui/gfx.rs` works out covered
areas is that of font-rs by Raph Levien (https://github.com/raphlinus/font-rs), written anew.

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

## Atoll
Parts of `src/core` and `src/sys` are translated from Atoll (https://github.com/Fuwni/dynamic-island-windows).
Copyright (c) 2026 mykolaichechelnytskyi (tag v2.6.0) and Copyright (c) 2026 Fuwni (main).

MIT License

Copyright (c) 2026 mykolaichechelnytskyi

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

From the Windows version of Tuck Island (GPL-3.0-or-later, amir-azzam/TuckIsland, commit 3b3e72b), as ideas written anew:
choosing what Tuck does from the tray menu, paused music that stays in the pill for 45 seconds, pinning an app by dropping it on the island, and saying what a drop will do before it is let go.

## Muelle
https://github.com/crafter-station/Muelle. The curve by which the dock's icons grow and glide apart under the mouse (`src/core/dock.rs`).

```
MIT License

Copyright (c) 2026 Muelle contributors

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

## Widgets
The idea of noticing "Show desktop" through the desktop's place in the window order is Rainmeter's (https://github.com/rainmeter/rainmeter, GPL-2.0); written
anew, no code copied. Prayer times come from api.aladhan.com, only while that widget is on.

## DynamicNotchKit
https://github.com/MrKai77/DynamicNotchKit (MIT, Copyright (c) 2025 Kai Azim). The idea of the outline of the notch, a concave shoulder at the edge and a round foot, drawn anew in `src/ui/notch.rs`. No code taken.

## windows-capture
https://github.com/NiiightmareXD/windows-capture (MIT). Its public description was read for the usual shape of a screen recorder; `src/sys/record` is written on the `windows` crate. No code taken.

## Desktop companions
For Tuck's trips the behaviour of Shimeji-ee (https://github.com/gil/shimeji-ee, BSD style licence) was read: a fall with air drag, feet that lag behind the mouse when
carried, riding on what one stands on; and of desktopPet (https://github.com/Adrianotiger/desktopPet, MIT): looking for full-screen windows. Written anew in
`src/core/life.rs`. No code and no characters taken.
