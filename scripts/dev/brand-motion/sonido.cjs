// SPDX-License-Identifier: GPL-3.0-or-later
// Stereo, 48 kHz. A glassy fifth resolves as the dot comes to rest.
const rate = 48000, n = 5.6 * rate, out = Buffer.alloc(n * 4), pi = Math.PI, sin = Math.sin;
const bell = (t, f, decay) =>
    t <= 0 ? 0
           : (1 - Math.exp(-t * 115)) * Math.exp(-t / decay) *
                 (sin(t * 2 * pi * f) + .29 * sin(2 * pi * t * f * 2.002) * Math.exp(-t * 3) +
                  .135 * sin(2 * pi * t * f * 4.05) * Math.exp(-t * 8));
const clamp = x => Math.max(0, Math.min(x, 1));
const fade = x => .5 - .5 * Math.cos(pi * clamp(x));
const bump = x => Math.exp(-x * x);
let seed = 2026;
for (let side of [-1, 1]) {
    let bass = 0, air = 0;
    const wet = new Float64Array(n);
    for (let i = 0; i < n; i++) {
        const t = i / rate, w = t * 2 * pi, d = t - 3.286;
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        let noise = seed / 2147483648 - 1;
        bass += .017 * (noise - bass);
        air += .104 * (noise - air);
        let swell = fade(t / 1.94) * fade((4.8 - t) / 1.92);
        let a = .065 * swell *
                (Math.sin(w * 110) + .6 * sin(w * 165 + side * .37) +
                 .42 * sin(w * 220.1 + side * .66) + .24 * sin(w * 329.63 + side * .4));
        a += .04 * bump((t - 1.6) / .78) * sin(w * 440 + .64 * sin(t * 4 + side));
        a += (air - bass) * (.087 * bump((t - 1.69) / .59) + .14 * bump((t - 3.09) / .18));
        a += .084 * bell(t - 1.44 - side * .014, 329.63, .69) +
             .084 * bell(t - 2.12 + side * .012, 493.88, .57);
        a +=
            .19 * bell(d, 880, .53) + .13 * bell(d, 440, .47) + .071 * bell(d - .119, 1318.51, .45);
        if (d > 0)
            a += .135 * sin(2 * pi * (110 * d + 3.1 * (1 - Math.exp(-d * 22)))) *
                 (1 - Math.exp(-d * 190)) * Math.exp(-d * 6.2);
        wet[i] = a + .33 * (wet[i - 6431 - side * 286] || 0) +
                 .23 * (wet[i - 10297 + side * 458] || 0) + .14 * (wet[i - 14939] || 0);
        let s = (a * .66 + .34 * wet[i]) * fade((5.56 - t) / .8);
        out.writeInt16LE(Math.round(32767 * Math.tanh(s * 1.14)), 4 * i + side + 1);
    }
}
process.stdout.write(out);
