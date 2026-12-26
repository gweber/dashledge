# Third-party notices

Dashledge is MIT-licensed (see `LICENSE`). Parts of it are ported from the projects below, under their own licenses.

## pylutron-caseta

`src-tauri/src/leap/` (the LEAP protocol, pairing and Lutron's public pairing certificates) is ported from [pylutron-caseta](https://github.com/gurumitts/pylutron-caseta), Copyright the pylutron-caseta authors, licensed under the Apache License, Version 2.0. You may obtain a copy of the license at <https://www.apache.org/licenses/LICENSE-2.0>. Changes: rewritten in Rust for Dashledge's host, with Dashledge's limits, error text and vault storage.

The bundled Lutron certificates and key (`src-tauri/src/leap/assets.rs`) are Lutron Electronics' public application identity, which every LEAP client presents to start pairing.

## QuickJS

Package connectors run in [QuickJS-ng](https://github.com/quickjs-ng/quickjs), compiled into the app through the [rquickjs](https://github.com/DelSkayn/rquickjs) crate. QuickJS is Copyright Fabrice Bellard and Charlie Gordon, QuickJS-ng is Copyright its contributors, and rquickjs is Copyright its contributors, all under the MIT License.

## m1ddc

`src-tauri/ddc.m` (commands to a display over its video cable, on Apple silicon) is ported from [m1ddc](https://github.com/waydabber/m1ddc), Copyright (c) 2021 waydabber, licensed under the MIT License. Changes: finds the display by its EDID alone, with Dashledge's own error values.

> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

## Fader

The tap set-up and the grouping of helper processes in `src-tauri/mixer/mixer.swift` follow Fader, Copyright (c) 2026 pantafive, licensed under the MIT License, whose terms are those quoted under m1ddc above.
