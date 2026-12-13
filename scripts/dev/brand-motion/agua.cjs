// SPDX-License-Identifier: GPL-3.0-or-later
// Stereo at 48 kHz. A rising water drop and a short glass harmonic at pinch-off.
const rate = 48000, n = Math.round(5.7 * rate), out = Buffer.alloc(n * 4), pi = Math.PI,
      sin = Math.sin;
const bell = (t, f, decay) =>
    t <= 0 ? 0
           : (1 - Math.exp(-t * 115)) * Math.exp(-t / decay) *
                 (sin(t * 2 * pi * f) + .25 * sin(2 * pi * t * f * 2.002) * Math.exp(-t * 3) +
                  .135 * sin(2 * pi * t * f * 4.05) * Math.exp(-t * 8));
const clamp = x => Math.max(0, Math.min(x, 1));
const fade = x => .5 - .5 * Math.cos(pi * clamp(x));
const bump = x => Math.exp(-x * x);
const drop = (t, f) => t < 0 ? 0
                             : (1 - Math.exp(-t * 2200)) * Math.exp(-t * 21) *
                                   sin(2 * pi * f * (t - .023 * (1 - Math.exp(-t * 23))));
let seed = 61818;
for (let side of [-1, 1]) {
    let bass = 0, air = 0;
    const wet = new Float64Array(n);
    for (let i = 0; i < n; i++) {
        const t = i / rate, w = t * 2 * pi, d = t - 3.405;
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        let noise = seed / 2147483648 - 1;
        bass += .017 * (noise - bass);
        air += .074 * (noise - air);
        let swell = fade(t / 1.53) * fade((5.56 - t) / 2.37);
        let a = .064 * swell *
                (Math.sin(w * 146.832) + .58 * sin(w * 220 + side * .37) +
                 .38 * sin(w * 293.665 + side * .66) + .22 * sin(w * 440 + side * .4));
        a += .16 * drop(t - .18, 587.33) * (1 - .32 * side) + .049 * bell(t - .23, 587.33, .75);
        a += (air - bass) * (.091 * bump((t - 1.21) / .62) + .15 * bump((t - 3.18) / .37));
        a += .073 * bell(t - 1.007 - side * .011, 440, .7) +
             .062 * bell(t - 1.86 + side * .012, 659.255, .57);
        a += .225 * drop(d, 1174.66) + .065 * drop(d - .068, 1759);
        a += .112 * bell(d - .04, 880, .57) + .118 * bell(d - .051, 587.33, .54) +
             .075 * bell(d - .19, 1174.66, .47);
        if (d > 0)
            a += .086 * sin(2 * pi * (146.832 * d + 2.6 * (1 - Math.exp(-d * 22)))) *
                 (1 - Math.exp(-d * 190)) * Math.exp(-d * 6.2);
        wet[i] = a + .33 * (wet[i - 6431 - side * 286] || 0) +
                 .23 * (wet[i - 10297 + side * 458] || 0) + .14 * (wet[i - 14939] || 0);
        let s = (a * .66 + .34 * wet[i]) * fade((5.65 - t) / .8);
        out.writeInt16LE(Math.round(32767 * Math.tanh(s * 1.14)), 4 * i + side + 1);
    }
}
process.stdout.write(out);
