// SPDX-License-Identifier: GPL-3.0-or-later
// The score, synthesised from nothing: 90 beats a minute, in D, with every effect taken from the
// same list of events the picture obeys. `node sound.mjs out.wav`
import { writeFileSync } from 'node:fs';
import { LENGTH, BAR, BEAT, EVENTS, cl, sm, io } from './timeline.mjs';

const RATE = 48000, N = Math.ceil((LENGTH + .5) * RATE), TAU = Math.PI * 2;
const bus = () => [new Float32Array(N), new Float32Array(N)];
const dry = bus(), wet = bus(), pad = bus();
let seed = 61818; const noise = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2147483648 - 1;
const hz = n => 440 * 2 ** ((n - 69) / 12);
/** Adds `f(t since t0)` for `len` seconds, at `pan` (-1..1), with a share sent to the room. */
function add(t0, len, f, gain = 1, pan = 0, send = .35, to = dry) {
    const i0 = Math.max(0, Math.round(t0 * RATE)), i1 = Math.min(N, Math.round((t0 + len) * RATE)), l = Math.cos((pan + 1) * Math.PI / 4) * gain, r = Math.sin((pan + 1) * Math.PI / 4) * gain;
    for (let i = i0; i < i1; i++) { const x = f(i / RATE - t0) * Math.min(1, (i1 - i) / 400); to[0][i] += x * l; to[1][i] += x * r; wet[0][i] += x * l * send; wet[1][i] += x * r * send; }
}
const bell = (f, d) => t => (1 - Math.exp(-t * 400)) * Math.exp(-t / d) * (Math.sin(TAU * f * t) + .28 * Math.sin(TAU * f * 2.002 * t) * Math.exp(-t * 3) + .13 * Math.sin(TAU * f * 4.05 * t) * Math.exp(-t * 8));
const water = f => t => (1 - Math.exp(-t * 2200)) * Math.exp(-t * 19) * Math.sin(TAU * f * (t - .023 * (1 - Math.exp(-t * 23))));
const pluck = f => t => (1 - Math.exp(-t * 900)) * Math.exp(-t * 6.5) * (Math.sin(TAU * f * t) + .4 * Math.exp(-t * 14) * Math.sin(TAU * f * 2 * t) + .18 * Math.exp(-t * 26) * Math.sin(TAU * f * 3 * t));
const thump = (f, d, drop = 3) => t => (1 - Math.exp(-t * 500)) * Math.exp(-t / d) * Math.sin(TAU * (f * t + drop * (1 - Math.exp(-t * 26))));
/** Air: noise through a band that moves from `a` to `b` hertz. */
function air(a, b, len, shape) {
    let lo = 0, bd = 0; const q = .55;
    return t => { const x = cl(t / len), f = 2 * Math.sin(Math.PI * Math.min(.22, a * (b / a) ** x / RATE)), hi = noise() - lo - q * bd; bd += f * hi; lo += f * bd; return bd * shape(x); };
}
const swell = x => Math.sin(Math.PI * x) ** 2, rise = x => x ** 2.6, fall = x => (1 - x) ** 2.4 * Math.min(1, x * 30);

const D = [[50, 57, 62, 66, 69, 76]], CH = {
    D: [50, 57, 62, 66, 69, 76], G: [43, 55, 59, 62, 66, 74], A: [45, 57, 61, 64, 69, 76], B: [47, 54, 59, 62, 66, 73], E: [40, 55, 59, 64, 66, 74], O: [38, 50, 57, 62, 69, 69] };
const SONG = ['O', 'O', 'O', 'D', 'G', 'A', 'B', 'G', 'D', 'A', 'E', 'B', 'G', 'A', 'B', 'G', 'D', 'A', 'G', 'A', 'D', 'D', 'D'];
SONG.forEach((name, bar) => {
    const c = CH[name], t0 = bar * BAR, quiet = bar < 3 ? .55 : bar < 6 ? .85 : bar >= 18 ? .95 : 1, bright = bar < 3 ? .8 : bar < 10 ? 1.6 : bar < 14 ? 2.2 : 2.8;
    c.forEach((n, i) => {
        const len = bar === 22 ? BAR : BAR + 1.1;
        for (const side of [-1, 1]) {
            const f = hz(n) * (1 + side * .0016), ph = i * 1.7 + side;
            add(t0 - .25, len, t => { const e = sm(0, .7, t) * (1 - sm(len - 1.1, len, t)); let x = 0; for (let h = 1; h < 6; h++) x += Math.sin(TAU * f * h * t + ph * h) / h * Math.exp(-(h - 1) * 1.5 / bright); return x * e; }, .025 * quiet * (i ? 1 : 1.5), side * .75, .45, pad);
        }
    });
    if (bar >= 6 && bar < 18) {
        const top = [...c.slice(2), c[3] + 12, c[2] + 12], step = bar < 10 ? .5 : .25, pat = [0, 2, 1, 3, 4, 2, 5, 3];
        for (let k = 0; k < 4 / step; k++) {
            const m = top[pat[k % 8] % top.length] + 12;
            add(t0 + k * step * BEAT, .8, pluck(hz(m)), (bar < 10 ? .06 : .044) * (k % 4 ? .75 : 1.15), .6 * Math.sin(k * 2.4), .55);
        }
        for (let k = 0; k < 4; k++) {
            if (bar === 17 && k > 1) continue;
            add(t0 + k * BEAT, .45, thump(47, .13, 2.6), k % 2 ? .19 : .27, 0, .04);
            if (bar >= 10) add(t0 + (k + .5) * BEAT, .09, air(7000, 9000, .09, fall), .10, k % 2 ? .4 : -.4, .15);
            if (bar >= 10 && k % 2) add(t0 + k * BEAT, .22, air(1700, 1200, .22, fall), .12, .1, .5);
        }
        const b = hz(c[0] < 45 ? c[0] : c[0] - 12);
        [0, 1.5, 2.5].forEach(k => add(t0 + k * BEAT, .75, t => (1 - Math.exp(-t * 120)) * Math.exp(-t * 3.4) * (Math.sin(TAU * b * t) + .3 * Math.sin(TAU * 2 * b * t)), .16, 0, .03));
    }
});
// The melody says the same four notes three times: alone, with company, and home.
const tune = (t0, g) => [[0, 78], [1.5, 81], [3, 76], [4, 74]].forEach(([k, n]) => add(t0 + k * BEAT, 2.2, bell(hz(n), .8), g, .2, .6));
tune(3 * BAR, .07); [6, 8, 10, 12, 14, 16].forEach((b, i) => tune(b * BAR, .055 + .006 * i)); tune(20 * BAR + BEAT, .08);
[[.5, 62], [1.95, 69], [3.4, 66]].forEach(([t, n]) => add(t, 2.4, bell(hz(n), 1), .06, 0, .7));

const FX = {
    drop: t => { add(t, .5, water(1174.66), .42, 0, .5); add(t + .068, .4, water(1759), .13, .3, .6); add(t + .04, 2.6, bell(880, .7), .13, -.2, .7); add(t + .05, 2.6, bell(587.33, .8), .15, .2, .7); add(t, 1, thump(55, .3), .34, 0, .2); },
    burst: t => { add(t - 1.6, 1.6, air(300, 3800, 1.6, rise), .16, 0, .4); add(t, 1.6, thump(44, .42, 4), .55, 0, .2); add(t, 1.7, air(5200, 500, 1.7, fall), .2, 0, .6); [587.33, 739.99, 880, 1174.66].forEach((f, i) => add(t + i * .07, .4, water(f), .14, i * .5 - .75, .6)); },
    melt: t => { add(t, .8, air(1500, 300, .8, swell), .12, 0, .5); add(t + .05, .7, t => Math.sin(TAU * (520 * t - 210 * t * t)) * swell(cl(t / .7)), .05, 0, .5); add(t + .4, .5, water(740), .2, .25, .5); },
    form: t => { add(t, .5, water(880), .12, .4, .6); add(t, 1.2, bell(1174.66, .35), .035, -.4, .6); },
    click: t => { add(t, .12, thump(210, .022, .6), .22, .1, .15); add(t, .04, air(2600, 2200, .04, fall), .16, .1, .1); add(t + .02, .8, bell(440, .22), .04, .1, .4); },
    open: t => { add(t, .5, air(500, 2400, .5, swell), .12, 0, .4); add(t + .06, 1, bell(739.99, .3), .045, 0, .5); },
    cascade: t => [74, 78, 81, 85, 86, 90, 93, 97, 98, 102].forEach((n, i) => add(t + i * .045, .8, pluck(hz(n)), .05, .2 + i * .06, .6)),
    light: t => { add(t, 1.3, air(400, 5200, 1.3, swell), .12, .3, .6); [0, 1, 2, 3, 4, 5].forEach(i => add(t + i * .15, .9, bell(hz(74 + [0, 4, 7, 12, 14, 19][i]), .3), .028, .5, .7)); },
    wake: t => { add(t, .5, water(1318.5), .3, -.6, .6); [81, 86, 90, 93].forEach((n, i) => add(t + .08 + i * .1, 1.6, bell(hz(n), .5), .06, -.6 + i * .3, .7)); add(t, 1.1, air(700, 3000, 1.1, swell), .1, -.2, .5); },
    scan: t => { add(t, 2, air(900, 6000, 2, swell), .11, 0, .7); for (let i = 0; i < 22; i++) add(t + .06 + i * .075, .3, pluck(hz([86, 90, 93, 98, 102][(i * 3) % 5])), .024, Math.sin(i * 2.1) * .9, .7); },
    touch: t => { add(t, .4, water(1567.98), .15, .2, .5); add(t, 1.3, bell(1174.66, .4), .05, .2, .6); },
    whoosh: t => add(t - .1, .9, air(350, 1900, .9, swell), .19, 0, .4),
    type: t => { for (let i = 0; i < 20; i++) add(t + i * .09 + .02 * Math.sin(i * 5), .1, thump(620 + 90 * Math.sin(i * 7), .012, .3), .055, .35 + .2 * Math.sin(i), .3); },
    lift: t => add(t, .9, t => Math.sin(TAU * (293.66 * t + 150 * t * t)) * swell(cl(t / .9)), .06, .3, .6),
    mend: t => [74, 76, 78, 81, 83, 86, 90].forEach((n, i) => add(t + i * .085, 1.4, bell(hz(n), .4), .055, -.3 + i * .12, .6)),
    set: t => { add(t, .8, thump(62, .2), .36, 0, .2); [62, 69, 74, 78, 81].forEach(n => add(t, 2.6, bell(hz(n), .8), .055, 0, .7)); },
    wave: t => { add(t - 1.2, 1.2, air(300, 3000, 1.2, rise), .15, 0, .4); add(t, 2.2, thump(40, .6, 4), .55, 0, .2); add(t, 3, air(700, 4200, 3, swell), .2, 0, .7); for (let i = 0; i < 26; i++) add(t + .12 + i * .09, 1, bell(hz([74, 78, 81, 86, 88, 90, 93][(i * 3) % 7]), .3), .026, Math.sin(i * 1.9), .8); },
    gather: t => { add(t, 1.9, air(260, 5200, 1.9, rise), .2, 0, .5); for (let i = 0; i < 24; i++) add(t + 1.9 * (1 - (1 - i / 24) ** 1.6), .5, pluck(hz(74 + [0, 2, 4, 7, 9][i % 5] + 12 * (i >> 3))), .032, Math.sin(i * 2.6) * (1 - i / 26), .7); },
    final: t => { [38, 50, 57, 62, 66, 69, 74, 81].forEach((n, i) => add(t - .6 + i * .012, 4.6, bell(hz(n), 1.7), .055, (i % 2 ? .4 : -.4), .8)); },
};
for (const [t, kind] of EVENTS) FX[kind](t);

// A small room: four combs and two all-passes a side.
const room = wet.map((x, s) => {
    const y = new Float32Array(N);
    for (const [d, g] of [[1687, .83], [1931, .81], [2309, .79], [2707, .77]]) { const D = d + s * 41, b = new Float32Array(D); let lp = 0; for (let i = 0; i < N; i++) { const o = b[i % D]; lp += .42 * (o - lp); b[i % D] = x[i] + lp * g; y[i] += o * .25; } }
    for (const d of [347, 113]) { const D = d + s * 13, b = new Float32Array(D); for (let i = 0; i < N; i++) { const o = b[i % D], v = y[i] + o * .6; b[i % D] = v; y[i] = o - v * .6; } }
    return y;
});
const pcm = Buffer.alloc(44 + N * 4), h = [0x46464952, 36 + N * 4, 0x45564157, 0x20746d66, 16];
h.forEach((v, i) => pcm.writeUInt32LE(v, i * 4)); pcm.writeUInt16LE(1, 20); pcm.writeUInt16LE(2, 22); pcm.writeUInt32LE(RATE, 24); pcm.writeUInt32LE(RATE * 4, 28); pcm.writeUInt16LE(4, 32); pcm.writeUInt16LE(16, 34); pcm.writeUInt32LE(0x61746164, 36); pcm.writeUInt32LE(N * 4, 40);
for (let i = 0; i < N; i++) {
    const t = i / RATE, beat = (t % BEAT) / BEAT, duck = t > 6 * BAR && t < 17.5 * BAR ? .62 + .38 * Math.min(1, beat * 2.2) : 1, end = 1 - io(LENGTH - 1.6, LENGTH, t);
    for (const s of [0, 1]) pcm.writeInt16LE(Math.round(32000 * Math.tanh((dry[s][i] + pad[s][i] * duck + room[s][i] * .75) * end)), 44 + i * 4 + s * 2);
}
writeFileSync(process.argv[2], pcm);
