// SPDX-License-Identifier: GPL-3.0-or-later
// The film as pure functions of time: any frame can be drawn on its own, in any order.
// The picture (film.mjs) and the sound (sound.mjs) both read this file, so they stay together.
export const BPM = 90, BEAT = 60 / BPM, BAR = 4 * BEAT, LENGTH = 22.4 * BAR; // just under a minute
export const W = 1440, H = 810; // the desktop, in logical pixels

export const cl = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));
export const mix = (a, b, t) => a + (b - a) * t;
export const sm = (a, b, x) => { const q = cl((x - a) / (b - a)); return q * q * (3 - 2 * q); };
export const io = (a, b, x) => { const q = cl((x - a) / (b - a)); return q * q * q * (q * (6 * q - 15) + 10); };
export const out = (a, b, x) => 1 - (1 - cl((x - a) / (b - a))) ** 4;
export const ga = x => Math.exp(-x * x);
/** A spring let go at `t0`: 0 before, settling on 1. */
export function spring(t, t0, w = 13, z = .68) {
    const d = t - t0;
    if (d <= 0) return 0;
    const wd = w * Math.sqrt(1 - z * z);
    return 1 - Math.exp(-z * w * d) * (Math.cos(wd * d) + z * w / wd * Math.sin(wd * d));
}

// What is said, and when. Each word arrives on its own.
export const CAPTIONS = [
    { from: .45, to: 4.5, at: 'middle', lines: ['You’ve always adapted', 'to your desktop.'], step: 1.45 },
    { from: 8.05, to: 10.45, at: 'mark', lines: ['Time it adapted to you.'] },
    { from: 13.9, to: 16.2, lines: ['Nidara. A new desktop for Linux.'] },
    { from: 16.6, to: 20.6, lines: ['Yours to shape.'] },
    { from: 21.6, to: 26.0, lines: ['Make it feel like home.'] },
    { from: 27.0, to: 29.6, lines: ['Want a hand?'] },
    { from: 30.0, to: 32.2, lines: ['It understands your screen.'] },
    { from: 32.6, to: 36.9, lines: ['Just ask.'] },
    { from: 38.0, to: 41.9, lines: ['Fix it together.'] },
    { from: 42.7, to: 45.1, lines: ['One fix.'] },
    { from: 45.4, to: 48.0, lines: ['Shared with everyone.'] },
];

// Things that are heard as well as seen.
export const EVENTS = [
    [8.0, 'drop'], [10.55, 'melt'], [10.9, 'form'], [11.42, 'whoosh'], [12.02, 'form'], [12.1, 'form'], [12.667, 'burst'],
    [17.0, 'click'], [17.15, 'open'], [18.6, 'click'], [21.35, 'click'], [21.45, 'cascade'],
    [22.65, 'click'], [23.4, 'click'], [23.5, 'light'], [27.35, 'open'], [28.5, 'click'], [28.7, 'wake'],
    [30.0, 'scan'], [32.65, 'touch'], [32.75, 'open'], [33.9, 'touch'], [34.1, 'whoosh'],
    [35.2, 'type'], [38.25, 'click'], [39.0, 'touch'], [39.2, 'lift'], [40.1, 'mend'], [41.15, 'set'],
    [42.3, 'whoosh'], [44.65, 'wave'], [48.0, 'gather'], [53.333, 'drop'], [54.1, 'final'],
];

// ---- pointers ---------------------------------------------------------------------------------
// A move between two rests is a minimum-jerk arc, which is how a hand moves.
function along(keys, t, bend) {
    if (t <= keys[0][0]) return [keys[0][1], keys[0][2]];
    for (let i = 1; i < keys.length; i++) {
        const [t1, x1, y1] = keys[i], [t0, x0, y0] = keys[i - 1];
        if (t <= t1) {
            const q = io(t0, t1, t), arc = Math.sin(Math.PI * q) * bend * (i % 2 ? 1 : -1);
            return [mix(x0, x1, q) - (y1 - y0) * arc, mix(y0, y1, q) + (x1 - x0) * arc];
        }
    }
    const k = keys.at(-1);
    return [k[1], k[2]];
}
const HUMAN = [
    [15.6, 930, 560], [16.9, 556, 764], [17.3, 556, 764], [18.5, 520, 132], [18.65, 520, 132],
    [20.0, 400, 118], [20.2, 400, 118], [21.3, 1290, 28], [21.6, 1290, 28], [22.55, 1322, 90],
    [22.8, 1322, 90], [23.35, 1247, 248], [23.5, 1247, 248], [24.4, 1368, 248], [24.9, 1310, 248], [25.2, 1310, 248],
    [26.4, 980, 420], [27.2, 980, 420], [28.35, 858, 62], [28.9, 858, 62], [30.2, 620, 520], [34.6, 560, 470],
    [36.2, 330, 420], [37.2, 330, 420], [38.15, 1206, 520], [38.6, 1206, 520], [39.5, 1330, 640],
    [40.55, 1330, 640], [41.05, 1236, 560], [47, 1236, 560],
];
const AGENT = [
    [28.82, 41.2, 19.9], [29.8, 1070, 330], [31.9, 1070, 330], [32.6, 741, 742], [32.85, 741, 742],
    [33.75, 880, 128], [34.0, 880, 128], [35.0, 1040, 84], [35.25, 850, 236], [36.0, 1180, 262], [36.1, 850, 290],
    [36.9, 1230, 330], [38.3, 1000, 300], [38.95, 1180, 470], [39.2, 1180, 470], [39.7, 1190, 330], [40.7, 1190, 330],
    [41.1, 1180, 470], [41.7, 1262, 408], [47, 1262, 408],
];
export const human = t => ({ p: along(HUMAN, t, .07), on: sm(15.6, 16.0, t) * (1 - sm(41.9, 42.5, t)) });
export function agent(t) {
    const p = along(AGENT, t, .14), q = along(AGENT, t - .02, .14);
    const v = [(p[0] - q[0]) / .02, (p[1] - q[1]) / .02];
    const bob = 3 * Math.sin(t * 2.3) * sm(29.8, 30.4, t);
    return { p: [p[0], p[1] + bob], v, r: mix(1.6, 18, spring(t, 28.72, 7, .6)), on: sm(28.62, 28.75, t) * (1 - sm(42.0, 42.6, t)) };
}
const CLICKS = [[17.0, 0], [18.62, 0], [21.35, 0], [22.65, 0], [23.4, 0], [28.5, 0], [38.25, 0], [41.15, 0],
                [32.65, 1], [33.9, 1], [39.0, 1], [41.15, 1]];
/** Rings where something was pressed: warm for the person, cool for the agent. */
export const ripples = t => CLICKS.filter(c => t > c[0] && t < c[0] + .9).map(([t0, who]) => ({
    who, q: (t - t0) / .9, p: who ? along(AGENT, t0, .14) : along(HUMAN, t0, .07),
}));
const pressed = (t, t0, t1 = t0 + .1) => sm(t0 - .06, t0, t) * (1 - sm(t1, t1 + .14, t));
export const holding = t => Math.max(pressed(t, 17), pressed(t, 18.62, 20.05), pressed(t, 21.35), pressed(t, 22.65),
                                     pressed(t, 23.4, 24.95), pressed(t, 28.5), pressed(t, 38.25), pressed(t, 41.15));

// ---- the mark ---------------------------------------------------------------------------------
/** The Gota study's own clock (gota.cpp's Scene), sent to the shader as numbers. */
export function gota(T) {
    const t = T - .28 * sm(2.94, 3.74, T);
    return {
        t, travel: 209.7 * sm(.25, 2.3, t), settle: sm(1.95, 2.6, t),
        cy: 106 - 42 * sm(2.12, 3.53, t) - 3.35 * ga((t - 3.48) * 6.8) + 1.2 * ga((t - 3.77) * 8) - .43 * ga((t - 4.02) * 8),
        stretch: .22 * ga((t - 3.09) * 5.5) - .102 * ga((t - 3.36) * 9) + .056 * ga((t - 3.55) * 10) - .021 * ga((t - 3.74) * 10),
        drop: 14 * sm(2.05, 2.78, t), bridge: 15.4 * sm(2.27, 2.88, t) * (1 - sm(3.06, 3.39, t)) + .001,
        breath: 3 * ga((t - 2.45) * 5) - 1.75 * ga((t - 3.36) * 10) + .65 * ga((t - 3.57) * 10),
        glint: ga((t - 3.27) * 6.2), lift: sm(.02, .42, t), flow: sm(0, 5.25, t), erode: 0,
        zoom: 3.4 + .55 * (1 - sm(0, 3.8, t)), x: 720, y: 372, on: T > 0 ? 1 : 0,
    };
}
export const GOTA_AT = 4.72; // its drop lands (3.28 s in) on the bar line at 8.0
// The mark becomes the bar, one piece out of another: the letter is the system menu, its dot the
// activity island; the island gives the capsule on the right, and lets the dock fall.
const MELT = 10.5, RISE = 11.33, ISLE = 12.0, LAND = 12.667;
function pill(t) {
    const x = io(RISE + .06, ISLE + .06, t), y = io(RISE, ISLE - .04, t), w = spring(t, MELT + .3, 14, .72);
    return [mix(665, 83, x), mix(372, 27, y), mix(mix(84, 124, w), 73, x), mix(mix(58, 46, w), 19, y)];
}
function isle(t) {
    const d = t - MELT, y = io(RISE, ISLE - .04, t), x = io(RISE, ISLE, t);
    const fall = d < .4 ? (d / .4) ** 2 : 1 - .10 * Math.exp(-(d - .4) * 7) * Math.abs(Math.sin((d - .4) * 13));
    const land = d > .4 ? Math.exp(-(d - .4) * 8) * Math.cos((d - .4) * 20) : 0, r = mix(47.6, 46, sm(0, .4, d));
    return { x: mix(mix(861, 853, sm(0, .4, d)) + 20 * Math.sin(Math.PI * cl(d / .5)), 720, x), y: mix(mix(249, 372, fall), 27, y), rx: mix(r * (1 + .09 * land), 19, y), ry: mix(r * (1 - .09 * land), 19, y) };
}
const GOTA_END = 20 * BAR - 3.28;
function mark(t) {
    if (t < 16) {
        // The letter melts into a lying capsule and its dot comes to rest beside it (`bar` has them from there).
        const m = gota(t - GOTA_AT);
        m.settle *= 1 - sm(MELT - .3, MELT, t); m.melt = io(MELT, MELT + .62, t); m.pill = pill(t); m.dotOff = t > MELT;
        m.on = t > GOTA_AT && t < MELT + .62 ? 1 : 0;
        return m;
    }
    // The end is the beginning again: the desktops flow into one drop, and it writes the mark.
    const m = gota(Math.max(.02, t - GOTA_END)), q = io(53.55, 54.6, t);
    m.lift = sm(48.85, 50.1, t); m.y = mix(372, 300, q); m.zoom = mix(m.zoom, 2.7, q);
    m.on = t > 48.85 ? 1 : 0;
    return m;
}

// ---- the desktop ------------------------------------------------------------------------------
export const ACCENTS = ['#0088ff', '#2190a4', '#79b757', '#f3ba4b', '#e9873a', '#ed5f5d', '#e55e9c', '#9a57a3', '#6f8396'];
const rect = (x, y, w, h) => ({ x, y, w, h });
const lerpRect = (a, b, q) => rect(mix(a.x, b.x, q), mix(a.y, b.y, q), mix(a.w, b.w, q), mix(a.h, b.h, q));
export const DOCK = { n: 10, size: 50, pitch: 62, pad: 14, sep: 8, top: 722, h: 78 };
export function dock(t, hx, on) {
    const D = DOCK, base = [], sizes = [];
    for (let i = 0; i < D.n; i++) {
        const c = 392 + D.pad + 25 + D.pitch * i + (i >= D.sep ? 20 : 0);
        base.push(c);
        sizes.push(D.size * (1 + .5 * on * ga((c - hx) / 74)));
    }
    const total = sizes.reduce((a, b) => a + b) + (D.n - 1) * 12 + 20;
    let x = 720 - total / 2;
    const icons = sizes.map((s, i) => {
        if (i === D.sep) x += 20;
        const r = { x: x + s / 2, s }; x += s + 12; return r;
    });
    return { icons, half: total / 2 + D.pad, sepX: icons[D.sep].x - icons[D.sep].s / 2 - 16 };
}
const CELL = 62, GAP = 16, CCX = 1134, CCY = 60;
// The Control Center's own default grid (apps/shell/src/cclayout.rs, DEFAULT_LAYOUT).
export const TILES = [['media', 0, 0, 2, 2], ['wifi', 2, 0, 2, 1], ['bt', 2, 1, 2, 1], ['light', 0, 2, 4, 1], ['volume', 0, 3, 4, 1],
    ['shot', 0, 4, 1, 1], ['rec', 1, 4, 1, 1], ['dark', 2, 4, 2, 1], ['night', 0, 5, 2, 1], ['focus', 2, 5, 2, 1]]
    .map(([id, c, r, w, h]) => ({ id, w, h, r: rect(CCX + c * (CELL + GAP), CCY + r * (CELL + GAP), w * CELL + (w - 1) * GAP, h * CELL + (h - 1) * GAP) }));

const RIGHT = rect(726, 62, 700, 644), LEFT = rect(14, 62, 700, 644);
/** The card that is out of true, inside the agent's window. */
export const card = w => rect(w.x + w.w - 262, w.y + w.h - 324, 236, 210);

/** Everything on the desktop at `t`. `v` picks one of the other desktops of the last act. */
export function desktop(t, v = 0) {
    const s = { t, v, shapes: [], windows: [], accent: '#0088ff', gloss: 0, k: .01 };
    s.mark = v ? { on: 0 } : mark(t);
    const end = !v && t > 48.4, started = v || t > MELT;
    s.hue = v ? [0, .95, -.55, -1.25][v] : 0;
    // The person's slider moves the light of the whole desktop.
    const slide = t < 23.4 ? .34 : cl((human(Math.min(t, 24.95)).p[0] - 1176) / 210, .1, .98);
    s.slide = v ? .7 : slide;
    s.sky = v ? 1.75 : end ? 1 : mix(1, mix(1.05, 2.35, s.slide), sm(11, 13, t));
    if (!started || end) return s;

    const q = v ? 1 : 0;
    s.k = v ? .01 : mix(.01, 34, sm(ISLE - .02, ISLE + .1, t) * (1 - sm(12.45, 12.95, t)));
    s.gloss = v ? 0 : 1 - sm(12.35, 14.0, t);
    const h = human(t);
    const near = v ? 0 : sm(640, 730, h.p[1]) * h.on * (1 - sm(18, 18.5, t));
    s.dock = dock(t, h.p[0], near);
    const add = (x, y, hx, hy, r) => s.shapes.push({ x, y, hx, hy, r, a: 1 }), shown = (a, b) => v ? 1 : sm(a, b, t), T = v ? 99 : t;
    if (T >= MELT + .62) { const p = pill(T); add(...p, p[3]); }
    s.leftOn = shown(ISLE + .1, ISLE + .5);
    // The island: the bar's middle, which opens to ask before any agent wakes.
    const isl = v ? 0 : cl(spring(t, 27.35, 12, .74) - spring(t, 29.0, 13, .9), 0, 1.08);
    s.island = isl;
    const I = isle(T), wide = spring(T, ISLE + .02, 11, .62);
    add(mix(I.x, 720, wide), mix(I.y, mix(27, 62, isl), cl(wide)), mix(I.rx, mix(62, 180, isl), wide), mix(I.ry, mix(19, 54, isl), cl(wide)), mix(Math.min(I.rx, I.ry), mix(19, 32, isl), cl(wide)));
    s.midOn = shown(ISLE + .25, ISLE + .65);
    if (T > ISLE + .04) {
        const a = io(ISLE + .04, LAND + .02, T), b = spring(T, LAND - .08, 11, .68), r = 17 + 2 * a;
        add(mix(742, 1313, a), 27, mix(r + 16 * Math.sin(Math.PI * a), 117, b), mix(r - 2.5 * Math.sin(Math.PI * a), 19, cl(b)), 19);
    }
    s.rightOn = shown(LAND + .2, LAND + .6);
    if (T > ISLE + .1) {
        const q = cl((T - ISLE - .1) / (LAND - ISLE - .1)), b = spring(T, LAND, 11, .66), g = sm(0, .6, q), r = mix(15, 34, g), long = 1 + .22 * Math.sin(Math.PI * q);
        add(720, mix(34, 761, q * q), mix(r / long, s.dock.half, b), mix(r * long, 39, cl(b)), mix(r / long, 26, cl(b)));
    }
    s.dockOn = shown(LAND + .12, LAND + .7);
    s.approved = v ? 0 : spring(t, 28.52, 16, .8);
    // The Control Center comes out of the bar as drops.
    s.tiles = [];
    if (!v && t > 21.4 && t < 26.4) TILES.forEach((T, i) => {
        const a = spring(t, 21.42 + i * .045, 11, .72) * (1 - io(25.35 + (9 - i) * .012, 25.75 + (9 - i) * .012, t));
        if (a < .01) return;
        const c = [1300, 27], r = T.r, on = ({ wifi: 1, bt: spring(t, 22.68, 16, .8), dark: 1 })[T.id] || 0;
        const hx = mix(9, r.w / 2, a), hy = mix(9, r.h / 2, a);
        s.shapes.push({ x: mix(c[0], r.x + r.w / 2, a), y: mix(c[1], r.y + r.h / 2, a), hx, hy, r: T.w === 2 && T.h === 2 ? 31 * a + 9 * (1 - a) : T.w === 4 ? 22 : 31, a: sm(0, .25, a), tile: 1 });
        s.tiles.push({ ...T, on, show: sm(.75, .98, a) });
    });
    if (s.tiles.length) s.k = Math.max(s.k, 22 * (1 - sm(21.5, 22.3, t)) + 22 * sm(25.3, 25.5, t));

    // Windows.
    const icon = i => { const c = 392 + DOCK.pad + 25 + 62 * i; return rect(c - 25, 736, 50, 50); };
    if (v) {
        const lay = [[], [[rect(14, 62, 460, 644), 0], [rect(486, 62, 940, 644), 1]], [[rect(180, 100, 1080, 580), 1]],
                     [[rect(14, 62, 700, 644), 1], [rect(726, 62, 700, 316), 2], [rect(726, 390, 700, 316), 0]]][v];
        s.windows = lay.map(([r, kind]) => ({ r, kind, a: 1, write: 1, mended: 1, content: 1 }));
        return s;
    }
    const drag = h.p, hold = [520, 132];
    if (t > 17.1) {
        const o = spring(t, 17.12, 10, .78);
        let r = rect(260, 112, 660, 480);
        if (t > 18.62) { const p = t < 20.05 ? drag : [400, 118]; r = rect(r.x + p[0] - hold[0], r.y + p[1] - hold[1], r.w, r.h); }
        r = lerpRect(r, LEFT, spring(t, 34.15, 9, .82));
        s.windows.push({ r: lerpRect(icon(2), r, o), kind: 0, a: sm(17.1, 17.35, t), content: sm(17.3, 17.8, t), scroll: 46 * io(36.2, 37.2, t) - 0, pick: t > 36.1 });
    }
    if (t > 32.7) {
        const o = spring(t, 32.75, 10, .78);
        const r = lerpRect(rect(620, 106, 660, 520), RIGHT, spring(t, 34.0, 8, .84));
        s.windows.push({ r: lerpRect(icon(5), r, o), kind: 1, a: sm(32.72, 32.95, t), content: sm(32.95, 33.4, t), write: sm(35.2, 37.0, t), agent: 1, mended: sm(39.9, 40.7, t) });
        // The card on its way out of the window, mended, and back.
        const up = spring(t, 39.12, 9, .72) - spring(t, 40.72, 10, .8);
        s.lift = t > 39.0 && t < 41.9 ? cl(up, -.06, 1.1) : 0;
        s.lifted = t > 39.05 && t < 41.6;
    }
    s.bounce = [[2, 17.0], [5, 32.65]].map(([i, t0]) => [i, t > t0 && t < t0 + 1 ? Math.abs(Math.sin((t - t0) * 7)) * Math.exp(-(t - t0) * 3.2) * 24 : 0]);
    // What the agent reads: the outline of every piece, as its wave reaches it.
    s.scan = t > 29.95 && t < 32.5 ? { r: 1100 * sm(29.7, 31.7, t) ** 1.2, a: sm(29.95, 30.1, t) * (1 - sm(31.8, 32.4, t)) } : null;
    return s;
}

// ---- the camera -------------------------------------------------------------------------------
/** The desktop as a sheet in space: scale, place, lean. */
export function camera(t) {
    const full = { s: 1, x: 0, y: 0, rx: 0, ry: 0 };
    const keys = [
        [13.1, full], [14.5, { s: .8, x: 0, y: .066, rx: -.1, ry: .16 }], [16.4, { s: .81, x: 0, y: .066, rx: -.03, ry: -.07 }],
        [20.6, { s: .82, x: 0, y: .066, rx: -.03, ry: .05 }], [21.7, { s: 1.32, x: -.31, y: -.155, rx: -.02, ry: -.12 }],
        [25.2, { s: 1.35, x: -.33, y: -.17, rx: -.02, ry: -.05 }], [26.6, { s: 1.13, x: .09, y: -.06, rx: .02, ry: 0 }],
        [28.9, { s: 1.16, x: .12, y: -.075, rx: .02, ry: 0 }], [30.0, { s: .81, x: 0, y: .066, rx: -.06, ry: .1 }],
        [32.4, { s: .82, x: 0, y: .066, rx: -.05, ry: -.1 }], [37.0, { s: .84, x: 0, y: .066, rx: -.02, ry: .03 }],
        [38.7, { s: 1.6, x: -.62, y: .19, rx: -.02, ry: -.1 }], [41.4, { s: 1.66, x: -.63, y: .2, rx: -.02, ry: -.04 }],
        [44.2, { s: 1, x: 0, y: 0, rx: 0, ry: 0 }], [60, full],
    ];
    let c = full;
    for (let i = 1; i < keys.length; i++) if (t >= keys[i - 1][0]) {
        const [t0, a] = keys[i - 1], [t1, b] = keys[i], q = io(t0, t1, t);
        c = Object.fromEntries(Object.keys(full).map(k => [k, mix(a[k], b[k], q)]));
    }
    return c;
}
/** The wall of desktops: how far out we are, the news travelling, and the way home into the mark. */
export function wall(t) {
    return { on: t > 41.6 && t < 50.4, back: io(41.7, 44.6, t), drift: (t - 44) * .02,
             wave: t > 44.65 ? 13 * ((t - 44.65) / 2.6) ** 1.25 : -9, home: t - 48 };
}
