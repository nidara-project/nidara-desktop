// SPDX-License-Identifier: GPL-3.0-or-later
// What is drawn flat, on 2D canvases: windows (under the glass), and what stands on the glass.
// Shapes only: a bar for a word, a tile for an app. Nothing here is a real icon or real text.
import { W, H, DOCK, TILES, ACCENTS, cl, mix, sm, io, out, ga, card, holding, ripples, human, agent, CAPTIONS } from './timeline.mjs';

const TAU = Math.PI * 2;
export const WARM = '255,170,120', COOL = '110,240,225';
const white = a => `rgba(255,255,255,${a})`;
function box(c, x, y, w, h, r) { c.beginPath(); c.roundRect(x, y, Math.max(0, w), Math.max(0, h), Math.max(0, Math.min(r, w / 2, h / 2))); }
function fill(c, x, y, w, h, r, style) { if (w <= 0 || h <= 0) return; c.fillStyle = style; box(c, x, y, w, h, r); c.fill(); }
const word = (c, x, y, w, a = .8, h = 7) => fill(c, x, y - h / 2, w, h, h / 2, white(a));
function lin(c, x0, y0, x1, y1, ...stops) {
    const g = c.createLinearGradient(x0, y0, x1, y1);
    stops.forEach((s, i) => g.addColorStop(i / (stops.length - 1), s));
    return g;
}
function disc(c, x, y, r, style) { c.fillStyle = style; c.beginPath(); c.arc(x, y, Math.max(0, r), 0, TAU); c.fill(); }
function glow(c, x, y, r, rgb, a) {
    const g = c.createRadialGradient(x, y, 0, x, y, r);
    for (let i = 0; i <= 8; i++) g.addColorStop(i / 8, `rgba(${rgb},${a * (1 - i / 8) ** 2.4})`);
    c.fillStyle = g; c.fillRect(x - r, y - r, 2 * r, 2 * r);
}

const PAIRS = [['#ffd9a8', '#ff7d6b'], ['#8fe9ff', '#2a6cff'], ['#c8b4ff', '#6a43e8'], ['#a8ffe2', '#12a58e'], ['#ffc2dd', '#d9468f'],
               ['#ffe9a0', '#f09a2c'], ['#b9d4ff', '#4560d8'], ['#9ef0c0', '#2b8f6a'], ['#d4dcec', '#76839c'], ['#d4dcec', '#76839c']];
/** An app, told by its colour and one simple form. */
function app(c, i, x, y, s, a = 1) {
    const [p, q] = PAIRS[i % PAIRS.length];
    c.save(); c.globalAlpha *= a; c.translate(x, y); c.scale(s / 50, s / 50);
    c.shadowColor = 'rgba(0,0,12,.4)'; c.shadowBlur = 14; c.shadowOffsetY = 6;
    fill(c, -25, -25, 50, 50, 14, lin(c, -14, -25, 14, 25, p, q));
    c.shadowColor = 'transparent';
    c.strokeStyle = lin(c, 0, -25, 0, 25, white(.75), white(.05), white(.25)); c.lineWidth = 1; box(c, -24.5, -24.5, 49, 49, 13.5); c.stroke();
    c.fillStyle = white(.92); c.strokeStyle = white(.92); c.lineWidth = 5; c.lineCap = 'round'; c.lineJoin = 'round';
    c.beginPath();
    switch (i % 10) {
        case 0: c.arc(0, 0, 9.5, 0, TAU); c.stroke(); break;
        case 1: for (const [u, v] of [[-7, -7], [7, -7], [-7, 7], [7, 7]]) { c.moveTo(u + 4.4, v); c.arc(u, v, 4.4, 0, TAU); } c.fill(); break;
        case 2: c.arc(0, 0, 11, Math.PI, TAU); c.closePath(); c.fill(); fill(c, -11, 4.5, 22, 5, 2.5, white(.65)); break;
        case 3: c.moveTo(-9, 5); c.lineTo(-2, -5); c.lineTo(3, 2); c.lineTo(9, -6); c.stroke(); break;
        case 4: c.roundRect(-10, -8, 20, 16, 5); c.fill(); break;
        case 5: c.moveTo(-9, -7); c.lineTo(9, -7); c.moveTo(-9, 0); c.lineTo(5, 0); c.moveTo(-9, 7); c.lineTo(9, 7); c.stroke(); break;
        case 6: c.arc(-3.5, 0, 8, 0, TAU); c.fill(); c.beginPath(); c.arc(6, 0, 8, 0, TAU); c.fillStyle = white(.5); c.fill(); break;
        case 7: c.moveTo(-7, -9); c.lineTo(9, 0); c.lineTo(-7, 9); c.closePath(); c.fill(); break;
        case 8: c.roundRect(-11, -6, 22, 14, 4); c.fill(); fill(c, -11, -10, 10, 7, 3, white(.7)); break;
        default: c.moveTo(-8, -8); c.lineTo(-6, 9); c.lineTo(6, 9); c.lineTo(8, -8); c.closePath(); c.stroke();
    }
    c.restore();
}

/** The chart card. `m` 0: out of true and grey; 1: mended. */
function chart(c, r, m, t, a = 1) {
    c.save(); c.globalAlpha *= a;
    const cx = r.x + r.w / 2, cy = r.y + r.h / 2, off = 1 - m;
    c.translate(cx + off * 5, cy + off * 4); c.rotate(off * (.035 + .006 * Math.sin(t * 21) * (Math.sin(t * 3.1) > .2 ? 1 : 0))); c.translate(-r.w / 2, -r.h / 2);
    fill(c, 0, 0, r.w, r.h, 18, `rgba(${mix(74, 28, m)},${mix(76, 36, m)},${mix(88, 66, m)},.96)`);
    c.strokeStyle = m > .5 ? lin(c, 0, 0, r.w, r.h, `rgba(${COOL},${.7 * m})`, white(.12), `rgba(${WARM},${.6 * m})`) : white(.12);
    c.lineWidth = 1.2; box(c, .6, .6, r.w - 1.2, r.h - 1.2, 17.5); c.stroke();
    word(c, 20, 26, mix(58, 92, m), mix(.35, .9, m), 8); word(c, 20 + off * 9, 43, mix(110, 60, m), mix(.18, .45, m), 6);
    const bad = [.62, .2, .8, .33, .1, .55, .26], good = [.24, .33, .3, .48, .6, .76, .95], n = 7, bw = (r.w - 40 - 6 * 9) / n;
    for (let i = 0; i < n; i++) {
        const q = cl(m * 1.9 - i * .13), h = mix(bad[i], good[i], q) * (r.h - 92), x = 20 + i * (bw + 9) + (1 - q) * [3, -4, 5, -2, 4, -5, 2][i];
        const y = r.h - 20 + (1 - q) * [4, -7, 2, -12, 6, -3, 5][i];
        fill(c, x, y - h, bw, h, 6, '#6c7182');
        c.save(); c.globalAlpha *= q; fill(c, x, y - h, bw, h, 6, lin(c, 0, r.h - 20, 0, 60, '#2a6cff', '#6ef0e1', '#ffc79c')); c.restore();
    }
    c.restore();
}

function frame(c, r, w) {
    c.shadowColor = 'rgba(0,0,10,.55)'; c.shadowBlur = 46; c.shadowOffsetY = 18;
    fill(c, r.x, r.y, r.w, r.h, 20, 'rgba(17,20,36,.955)');
    c.shadowColor = 'transparent';
    c.strokeStyle = lin(c, 0, r.y, 0, r.y + r.h, white(.34), white(.07), white(.16)); c.lineWidth = 1; box(c, r.x + .5, r.y + .5, r.w - 1, r.h - 1, 19.5); c.stroke();
    for (let i = 0; i < 3; i++) {
        const x = r.x + r.w - 26 - i * 28, y = r.y + 26;
        disc(c, x, y, 9.5, white(.1)); c.strokeStyle = white(.24); c.lineWidth = .8; c.stroke();
    }
}
function side(c, r, sel, accent) {
    const w = Math.min(158, r.w * .28);
    fill(c, r.x + 9, r.y + 9, w, r.h - 18, 14, white(.05));
    for (let i = 0; i < 8 && 74 + i * 38 < r.h - 30; i++) {
        const y = r.y + 68 + i * 38;
        if (i === sel) fill(c, r.x + 17, y - 15, w - 16, 30, 9, accent);
        disc(c, r.x + 34, y, 5.5, white(i === sel ? .95 : .4)); word(c, r.x + 48, y, w * [.42, .3, .5, .36, .46, .28, .4, .33][i], i === sel ? .95 : .42);
    }
    return w + 9;
}
const ART = [['#ff9d7a', '#7b3ff2', '#1d2a78'], ['#75f0e0', '#1c6cf0', '#0d1846'], ['#ffd08a', '#ef5f86', '#4a1c80'], ['#b3a2ff', '#4a54ea', '#101a55'],
             ['#8ff5c1', '#128c9a', '#0c2350'], ['#ffc0d6', '#a24ae0', '#241458'], ['#ffe5a5', '#e9773a', '#5a1a4a'], ['#a4dcff', '#3b62e0', '#141c5c'], ['#ffb199', '#5964ef', '#12183f']];
function pictures(c, r, w, s) {
    const x0 = r.x + side(c, r, 1, s.accent) + 20, cw = r.x + r.w - 18 - x0, cols = cw > 620 ? 4 : 3, g = 14, iw = (cw - g * (cols - 1)) / cols, ih = iw * .82;
    word(c, x0, r.y + 26, 104, .9, 10);
    c.save(); box(c, r.x, r.y + 52, r.w, r.h - 53, 0); c.clip();
    for (let i = 0; i < cols * 6; i++) {
        const a = cl(w.content * 2.2 - i * .09), x = x0 + (i % cols) * (iw + g), y = r.y + 58 + Math.floor(i / cols) * (ih + g) - (w.scroll || 0) + (1 - a) * 26;
        if (y > r.y + r.h || a <= 0) continue;
        const [p, q, u] = ART[(i * 4 + s.v) % 9];
        c.save(); c.globalAlpha *= a; box(c, x, y, iw, ih, 13); c.clip();
        c.fillStyle = lin(c, x, y, x + iw * .5, y + ih, p, q, u); c.fillRect(x, y, iw, ih);
        c.fillStyle = white(.16); c.beginPath(); c.moveTo(x, y + ih * (.62 + .1 * Math.sin(i)));
        c.bezierCurveTo(x + iw * .35, y + ih * (.3 + .14 * Math.cos(i * 2)), x + iw * .6, y + ih * 1.02, x + iw, y + ih * (.5 + .12 * Math.sin(i * 3)));
        c.lineTo(x + iw, y + ih); c.lineTo(x, y + ih); c.fill();
        disc(c, x + iw * (.24 + .5 * ((i * 7 % 5) / 5)), y + ih * .27, iw * .075, white(.7));
        c.restore();
    }
    c.restore();
}
function desk(c, r, w, s) {
    const x0 = r.x + side(c, r, 0, s.accent) + 22, cw = r.x + r.w - 24 - x0;
    word(c, x0, r.y + 26, 88, .9, 10);
    // What is being written, one line after another.
    const L = [.94, .82, .97, .58, 0, .9, .72];
    let head = null;
    for (let i = 0; i < L.length; i++) {
        const q = cl((w.write ?? 1) * L.length - i), y = r.y + 92 + i * 23;
        if (!L[i]) continue;
        word(c, x0, y, cw * L[i], .07 * w.content, 9);
        if (q > 0) { word(c, x0, y, Math.max(9, cw * L[i] * q), .72, 9); if (q < 1) head = [x0 + cw * L[i] * q, y]; }
        if (q > .6 && i % 2 === 0) fill(c, x0 + cw * .22, y - 4.5, cw * .17 * cl(q * 2.5 - 1.5), 9, 4.5, s.accent);
    }
    if (head) { glow(c, head[0], head[1], 34, COOL, .5); fill(c, head[0] + 4, head[1] - 9, 2.4, 18, 1.2, `rgb(${COOL})`); }
    const k = card(r), a = w.content;
    c.save(); c.globalAlpha *= a;
    const lw = k.x - 18 - x0;
    if (lw > 60) {
        fill(c, x0, k.y, lw, k.h, 18, lin(c, x0, k.y, x0 + lw, k.y + k.h, 'rgba(60,72,150,.5)', 'rgba(36,40,84,.5)'));
        const R = Math.min(lw, k.h) * .29, cx = x0 + lw / 2, cy = k.y + k.h / 2;
        c.lineCap = 'round'; c.lineWidth = 13; c.strokeStyle = white(.09); c.beginPath(); c.arc(cx, cy, R, 0, TAU); c.stroke();
        c.strokeStyle = lin(c, cx - R, cy - R, cx + R, cy + R, '#8fe9ff', '#5a6cff'); c.beginPath(); c.arc(cx, cy, R, -TAU / 4, -TAU / 4 + TAU * .72 * out(0, 1, w.write ?? 1) + .01); c.stroke();
        word(c, cx - 17, cy, 34, .85, 9);
    }
    for (let i = 0; i < 2; i++) {
        const y = k.y + k.h + 16;
        if (y + 72 < r.y + r.h - 8) { const bw = (cw - 16) / 2, x = x0 + i * (bw + 16); fill(c, x, y, bw, 72, 16, white(.055)); disc(c, x + 36, y + 36, 16, PAIRS[i + 2][1]); word(c, x + 64, y + 28, bw * .4, .7); word(c, x + 64, y + 45, bw * .26, .32, 6); }
    }
    if (s.lifted) { c.setLineDash([5, 6]); c.strokeStyle = `rgba(${COOL},.35)`; c.lineWidth = 1.4; box(c, k.x, k.y, k.w, k.h, 18); c.stroke(); c.setLineDash([]); }
    else chart(c, k, w.mended ?? 1, s.t);
    c.restore();
}
function player(c, r, w, s) {
    c.save(); box(c, r.x + 9, r.y + 9, r.w - 18, r.h - 18, 14); c.clip();
    c.fillStyle = lin(c, r.x, r.y, r.x + r.w, r.y + r.h, '#ffb07c', '#c0439c', '#2b1c86'); c.fillRect(r.x, r.y, r.w, r.h);
    disc(c, r.x + r.w * .68, r.y + r.h * .4, r.h * .17, white(.75));
    c.fillStyle = 'rgba(20,12,70,.55)'; c.beginPath(); c.moveTo(r.x, r.y + r.h * .7); c.bezierCurveTo(r.x + r.w * .3, r.y + r.h * .4, r.x + r.w * .5, r.y + r.h, r.x + r.w, r.y + r.h * .55); c.lineTo(r.x + r.w, r.y + r.h); c.lineTo(r.x, r.y + r.h); c.fill();
    c.restore();
    word(c, r.x + 30, r.y + r.h - 34, r.w - 60, .25, 6); word(c, r.x + 30, r.y + r.h - 34, (r.w - 60) * .42, .95, 6); disc(c, r.x + 30 + (r.w - 60) * .42, r.y + r.h - 34, 8, '#fff');
}
/** The windows: everything the glass lies over, besides the sky. */
export function under(c, s) {
    c.clearRect(0, 0, W, H);
    for (const w of s.windows) {
        c.save(); c.globalAlpha = w.a;
        frame(c, w.r, w);
        // While it grows out of the dock its content is only a promise.
        if (w.r.w > 300 && w.content > 0) { c.globalAlpha = w.a * w.content; box(c, w.r.x, w.r.y, w.r.w, w.r.h, 20); c.save(); c.clip(); [pictures, desk, player][w.kind](c, w.r, w, s); c.restore(); }
        c.restore();
    }
}

function pointer(c, x, y, press) {
    c.save(); c.translate(x, y); c.scale(1.5 - press * .2, 1.5 - press * .2);
    c.shadowColor = 'rgba(0,0,12,.5)'; c.shadowBlur = 8; c.shadowOffsetY = 3;
    c.beginPath(); c.moveTo(0, 0); c.lineTo(0, 19.5); c.quadraticCurveTo(.3, 21.4, 1.9, 20); c.lineTo(6.1, 15.9); c.lineTo(13, 15.6); c.quadraticCurveTo(15.4, 15.2, 13.8, 13.6); c.lineTo(1.6, .4); c.quadraticCurveTo(.3, -.8, 0, 0); c.closePath();
    c.fillStyle = '#fff'; c.fill(); c.shadowColor = 'transparent'; c.strokeStyle = 'rgba(20,16,40,.85)'; c.lineWidth = 1.1; c.lineJoin = 'round'; c.stroke();
    c.restore();
}
function toggle(c, x, y, q, rgb = '0,136,255') {
    fill(c, x, y, 46, 26, 13, white(.2)); c.save(); c.globalAlpha *= cl(q); fill(c, x, y, 46, 26, 13, `rgb(${rgb})`); c.restore();
    disc(c, x + 13 + 20 * q, y + 13, 10.5, '#fff');
}
function tile(c, T, s) {
    const { x, y, w, h } = T.r, cy = y + h / 2, a = T.show;
    if (a <= 0) return;
    c.save(); c.globalAlpha *= a;
    if (T.id === 'media') {
        fill(c, x + w / 2 - 27, y + 16, 54, 54, 13, lin(c, x + 40, y + 16, x + 100, y + 70, '#ffb48a', '#d7489a', '#4b36d8'));
        word(c, x + w / 2 - 30, y + 84, 60, .9); word(c, x + w / 2 - 19, y + 98, 38, .45, 6);
        [-30, 0, 30].forEach((d, i) => disc(c, x + w / 2 + d, y + 118, i === 1 ? 7.5 : 4.5, white(i === 1 ? .95 : .6)));
    } else if (T.w === 4) {
        const q = T.id === 'light' ? s.slide : .62, x0 = x + 42, L = 210;
        disc(c, x + 22, cy, 5, white(.55)); disc(c, x + w - 22, cy, 8, white(.85));
        word(c, x0, cy, L, .22, 7); fill(c, x0, cy - 3.5, L * q, 7, 3.5, T.id === 'light' ? lin(c, x0, 0, x0 + L, 0, '#6ef0e1', '#0088ff') : '#0088ff');
        c.shadowColor = 'rgba(0,0,20,.4)'; c.shadowBlur = 8; c.shadowOffsetY = 2; disc(c, x0 + L * q, cy, 9, '#fff');
    } else if (T.w === 2) {
        disc(c, x + 31, cy, 20, white(.16)); c.save(); c.globalAlpha *= cl(T.on); disc(c, x + 31, cy, 20, '#0088ff'); c.restore();
        fill(c, x + 24, cy - 7, 14, 14, { wifi: 7, bt: 3, dark: 7, night: 4, focus: 2 }[T.id], white(.95));
        word(c, x + 60, cy - 7, { wifi: 38, bt: 52, dark: 44, night: 50, focus: 36 }[T.id], .92); word(c, x + 60, cy + 8, { wifi: 54, bt: 30, dark: 24, night: 34, focus: 46 }[T.id], .42, 6);
    } else { c.strokeStyle = white(.92); c.lineWidth = 3.4; if (T.id === 'shot') { box(c, x + 21, cy - 10, 20, 20, 6); c.stroke(); } else { c.beginPath(); c.arc(x + 31, cy, 10.5, 0, TAU); c.stroke(); disc(c, x + 31, cy, 4.5, '#ff5b52'); } }
    c.restore();
}

/** What stands on the glass, and the two who work there. `logo` is the mark as a Path2D. */
export function over(c, s, logo) {
    c.clearRect(0, 0, W, H);
    const { t } = s;
    if (!s.leftOn && !s.dockOn && !s.midOn) return;
    c.save(); c.globalAlpha = s.leftOn;
    c.save(); c.translate(33, 27); c.scale(.2, .2); c.translate(-99.97, -99.5); c.fillStyle = '#fff'; c.fill(logo);
    // The agent is born of the dot of the i: the dot lights, swells, lets it go and stays in the mark.
    const lit = s.v ? 0 : sm(27.4, 28.5, t) * (1 - sm(28.95, 29.7, t));
    disc(c, 141, 64, 14 * (1 + .22 * (s.v ? 0 : sm(28.3, 28.68, t) - out(28.72, 29.1, t))), '#fff');
    c.globalAlpha *= lit; disc(c, 141, 64, 14, `rgb(${COOL})`); c.restore();
    if (lit > 0) glow(c, 41.2, 19.9, 20, COOL, .9 * lit);
    word(c, 60, 27, 72, .85, 8);
    c.globalAlpha = s.midOn * cl(1 - (s.island || 0) * 2.4);
    for (let i = 0; i < 5; i++) { const w = i === 1 ? 20 : 7, x = 720 + [-37, -23, 7, 23, 39][i]; fill(c, x - 3.5, 23.5, w, 7, 3.5, white(i === 1 ? .98 : .42)); }
    if (s.island > .5) {
        c.globalAlpha = sm(.7, 1, s.island);
        disc(c, 582, 62, 21, `rgba(${COOL},.14)`); glow(c, 582, 62, 28, COOL, .8); disc(c, 582, 62, 8.5, '#eafffb');
        word(c, 620, 49, 128, .95, 9); word(c, 620, 68, 168, .45, 7); word(c, 620, 83, 104, .45, 7);
        toggle(c, 828, 49, s.approved);
    }
    c.globalAlpha = s.rightOn;
    disc(c, 1224, 27, 6.5, white(.85)); fill(c, 1247, 20.5, 13, 13, 3.5, white(.85)); fill(c, 1275, 20, 15, 5.5, 2.75, white(.85)); fill(c, 1275, 28.5, 15, 5.5, 2.75, white(.5));
    if (!s.v && t > 29) { const a = sm(29, 29.6, t); glow(c, 1311, 27, 15, COOL, .8 * a); disc(c, 1311, 27, 5 * a, '#dffffa'); } else disc(c, 1311, 27, 5.5, white(.4));
    word(c, 1334, 27, 44, .6, 8); word(c, 1385, 27, 30, .92, 8);
    if (s.dock) {
        c.globalAlpha = s.dockOn * .3; fill(c, s.dock.sepX, 740, 1.5, 42, .75, '#fff');
        s.dock.icons.forEach((k, i) => {
            const pop = s.v ? 1 : cl(s.dockOn * 2.4 - i * .13), jump = (s.bounce || []).find(b => b[0] === i)?.[1] || 0;
            if (pop <= 0) return;
            c.globalAlpha = pop; app(c, i, k.x, 786 - k.s / 2 - jump - (1 - pop) * -14, k.s * mix(.6, 1, pop));
            const run = s.v ? i % 3 === 1 : i === 2 ? sm(17.4, 17.7, t) : i === 5 ? sm(33, 33.3, t) : 0;
            if (run) { c.globalAlpha = run; disc(c, k.x, 794, 2.4, '#fff'); }
        });
    }
    c.globalAlpha = 1;
    for (const T of s.tiles) tile(c, T, s);
    if (s.v) { c.restore(); return; }

    if (s.scan) {
        const { r, a } = s.scan, [ax, ay] = agent(t).p, seen = [], see = (x, y, w, h, q) => seen.push([x, y, w, h, q]);
        see(10, 8, 146, 38, 19); see(658, 8, 124, 38, 19); see(1196, 8, 234, 38, 19);
        [1224, 1253, 1282, 1311].forEach(x => see(x - 13, 14, 26, 26, 8)); see(1328, 14, 94, 26, 8);
        s.dock.icons.forEach(k => see(k.x - 29, 732, 58, 58, 16));
        for (const w of s.windows) {
            const R = w.r, sw = Math.min(158, R.w * .28); see(R.x, R.y, R.w, R.h, 20);
            for (let i = 0; i < 8 && 74 + i * 38 < R.h - 30; i++) see(R.x + 17, R.y + 53 + i * 38, sw - 16, 30, 9);
            const x0 = R.x + sw + 29, cw = R.x + R.w - 18 - x0, g = 14, iw = (cw - 28) / 3, ih = iw * .82;
            for (let i = 0; i < 9; i++) { const y = R.y + 58 + Math.floor(i / 3) * (ih + g); if (y + ih < R.y + R.h) see(x0 + (i % 3) * (iw + g), y, iw, ih, 13); }
        }
        c.strokeStyle = `rgba(${COOL},${.26 * a})`; c.lineWidth = 2; c.beginPath(); c.arc(ax, ay, r, 0, TAU); c.stroke();
        for (const [x, y, w, h, q] of seen) {
            const d = r - Math.hypot(x + w / 2 - ax, y + h / 2 - ay), k = a * (sm(0, 40, d) * .62 + ga((d - 50) / 60) * .5);
            if (k < .01) continue;
            c.strokeStyle = `rgba(${COOL},${k})`; c.lineWidth = 1.6; box(c, x - 1, y - 1, w + 2, h + 2, q); c.stroke();
            fill(c, x, y, w, h, q, `rgba(${COOL},${k * .1})`);
            fill(c, x + w / 2 - 9, y - 4, 18, 5, 2.5, `rgba(${COOL},${k})`);
        }
    }
    // The card in the air between the two of them.
    const win = s.windows.find(w => w.kind === 1);
    if (win && s.lifted) {
        const k = card(win.r), u = s.lift;
        c.save(); c.translate(k.x + k.w / 2, k.y + k.h / 2 - 54 * u); c.scale(1 + .2 * u, 1 + .2 * u); c.translate(-k.x - k.w / 2, -k.y - k.h / 2);
        glow(c, k.x + k.w / 2, k.y + k.h / 2, 260, COOL, .26 * u); c.shadowColor = 'rgba(0,0,14,.6)'; c.shadowBlur = 50 * u; c.shadowOffsetY = 26 * u;
        chart(c, k, win.mended, t); c.restore();
    }
    for (const { who, q, p } of ripples(t)) {
        const rgb = who ? COOL : WARM, e = out(0, 1, q);
        c.strokeStyle = `rgba(${rgb},${.9 * (1 - q) ** 1.6})`; c.lineWidth = 3.5 * (1 - q) + .5; c.beginPath(); c.arc(p[0], p[1], 8 + 46 * e, 0, TAU); c.stroke();
        glow(c, p[0], p[1], 90, rgb, .5 * (1 - q) ** 2);
    }
    const h = human(t);
    if (h.on > 0) { c.globalAlpha = h.on; glow(c, h.p[0] + 6, h.p[1] + 8, 62, WARM, .34 + .25 * holding(t)); pointer(c, ...h.p, holding(t)); c.globalAlpha = 1; }
    // Its wake.
    const g = agent(t);
    if (g.on > 0) for (let i = 42; i > 0; i--) { const q = agent(t - i * .0053); if (q.on > .5) glow(c, ...q.p, q.r * 2.1 * (1 - i / 51), COOL, .045 * g.on * cl(Math.hypot(...g.v) / 500)); }
    c.restore();
}

/** The desktops everybody knows: a grid of boxes, already decided. */
function rigid(c, a) {
    c.save(); c.globalAlpha = a; c.strokeStyle = 'rgb(150,160,185)'; c.lineWidth = 1.6;
    const R = (...b) => c.strokeRect(...b);
    R(160, 90, 1600, 900); R(160, 942, 1600, 48); for (let i = 0; i < 9; i++) R(176 + i * 52, 951, 36, 30); R(1620, 951, 124, 30);
    for (let i = 0; i < 6; i++) R(196, 126 + i * 112, 66, 66);
    R(420, 190, 760, 560); R(420, 190, 760, 44); R(420, 234, 190, 516); R(880, 330, 700, 500); R(880, 330, 700, 44);
    for (let i = 0; i < 8; i++) { R(910 + (i % 4) * 166, 410 + (i >> 2) * 190, 138, 150); if (i < 7) R(440, 262 + i * 58, 150, 30); }
    c.restore();
}
const FACE = (w, px) => `${w} ${px}px "Inter Display", "Inter Variable", sans-serif`;
function say(c, text, cx, y, px, t, from, to, weight = 500) {
    c.font = FACE(weight, px); c.letterSpacing = `${-px * .022}px`; c.textBaseline = 'alphabetic';
    const words = text.split(' '), space = c.measureText(' ').width, ws = words.map(w => c.measureText(w).width);
    let x = cx - (ws.reduce((a, b) => a + b) + space * (words.length - 1)) / 2;
    const gone = io(to - .42, to, t);
    words.forEach((w, i) => {
        const q = out(from + i * .085, from + i * .085 + .85, t), a = q * (1 - gone);
        if (a > .003) {
            const b = (1 - q) * px * .16 + gone * px * .1;
            c.save(); c.globalAlpha = a; if (b > .3) c.filter = `blur(${b.toFixed(2)}px)`;
            c.fillStyle = '#fff'; c.fillText(w, x, y + (1 - q) * px * .42 - gone * px * .16); c.restore();
        }
        x += ws[i] + space;
    });
}
/** The words, over everything. Returns how much the picture below them should dim. */
/** The first words, over the desk the film opens on; `words` leaves them out of the desk's screen. */
export function opening(c, t, w, h) {
    c.setTransform(w / 1920, 0, 0, h / 1080, 0, 0); c.clearRect(0, 0, 1920, 1080);
    say(c, CAPTIONS[0].lines.join(' '), 960, 1004, 66, t, .9, CAPTIONS[0].to);
    return sm(.6, 1.2, t) * (1 - sm(4.2, 4.7, t));
}
export function words(c, t, w, h, onDesk) {
    c.setTransform(w / 1920, 0, 0, h / 1080, 0, 0); c.clearRect(0, 0, 1920, 1080);
    if (t < 5) rigid(c, (onDesk ? .75 : .3) * sm(.0, .7, t) * (1 - sm(4.05, 4.75, t)));
    let dim = 0;
    for (const k of CAPTIONS) {
        if (t < k.from - .1 || t > k.to + .1 || (onDesk && k.at === 'middle')) continue;
        const mid = k.at === 'middle', y = mid ? 512 : k.at === 'mark' ? 962 : 1004;
        k.lines.forEach((l, i) => say(c, l, 960, y + i * 108, mid ? 92 : k.at === 'mark' ? 84 : 66, t, k.from + i * (k.step || 0), k.to));
        if (!mid && !k.at) dim = Math.max(dim, sm(k.from - .3, k.from + .3, t) * (1 - sm(k.to - .3, k.to + .2, t)));
    }
    if (t > 53) {
        say(c, 'Nidara', 960, 742, 132, t, 54.1, 70, 600);
        say(c, 'The desktop that improves with you.', 960, 838, 54, t, 54.9, 70, 400);
        c.save(); c.globalAlpha = .62 * sm(55.9, 56.7, t); c.font = FACE(500, 28); c.letterSpacing = '0.3px'; c.textAlign = 'center'; c.fillStyle = '#fff';
        c.fillText('Open source  ·  github.com/nidara-project', 960, 984); c.restore();
    }
    return dim;
}
