// SPDX-License-Identifier: GPL-3.0-or-later
const fs = require('node:fs');
const original = fs.readFileSync(__dirname + '/nidara-v15.svg', 'utf8');
const body = original.match(/<path[^>]+>/)[0], dot = original.match(/<circle[^>]+>/)[0];
const trazo =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="29.83 29.39 140.28 140.28" role="img" aria-label="Nidara">
<title>Nidara · Trazo</title>
<style>
@media (prefers-color-scheme:dark){:root{color:#f4f7ff}}
@media (prefers-reduced-motion:no-preference){
 .linea{animation:dibujar .88s cubic-bezier(.44,.03,.22,1) both}
 .punto{transform-origin:141px 64px;animation:pulsar .43s .58s cubic-bezier(.25,.68,.28,1) both}
}
@keyframes dibujar{from{stroke-dashoffset:310}to{stroke-dashoffset:0}}
@keyframes pulsar{
 0%{opacity:0;transform:translateY(-13px) scale(.25)}
 52%{opacity:1;transform:translateY(1.7px) scale(1.035)}
 76%{transform:translateY(-.55px) scale(.99)}
 100%{opacity:1;transform:translateY(0) scale(1)}
}
</style>
<defs><mask id="ni-trazo" maskUnits="userSpaceOnUse" x="30" y="30" width="140" height="140">
<path class="linea" fill="none" stroke="white" stroke-width="46" stroke-linecap="round" stroke-linejoin="round" stroke-dasharray="310 310" d="M59 177 V70 Q59 61 70 73 L129 128 Q141 140 141 127 V91"/>
</mask></defs>
<g mask="url(#ni-trazo)">${body}</g>
${dot.replace('<circle', '<circle class="punto"')}
</svg>`;

fs.writeFileSync('Nidara-Trazo.svg', trazo);
// Sample the SVG's two CSS keyframes for players that need a video.
const svg = trazo.replace(/<style>[\s\S]*?<\/style>/, '').replaceAll("currentColor", "#101420");
function ease(x, a, b, c, d) {
    const spline = (t, p, q) => 3 * t * (1 - t) * ((1 - t) * p + t * q) + t ** 3;
    let lo = 0, hi = 1;
    for (let i = 0; i < 24; i++) {
        let t = (lo + hi) / 2;
        if (spline(t, a, c) < x)
            lo = t;
        else
            hi = t;
    }
    return spline((lo + hi) / 2, b, d);
}
for (let n = 0; n < 96; n++) {
    const t = n / 60, z = (t - .58) / .43;
    const q = ease(t / .88, .44, .03, .22, 1);
    let prev = [ 0, 0, -13, .25 ], next;
    for (next of [[ .52, 1, 1.7, 1.035 ], [ .76, 1, -.55, .99 ], [ 1, 1, 0, 1 ]]) {
        if (z <= next[0] || next[0] === 1)
            break;
        prev = next;
    }
    const r = ease((z - prev[0]) / (next[0] - prev[0]), .25, .68, .28, 1);
    const [, opacity, y, s] = prev.map((value, i) => value + (next[i] - value) * r);
    fs.writeFileSync('frame-' + n + '.svg',
                     svg.replace('class="linea"', 'stroke-dashoffset="' + 310 * (1 - q) + '"')
                         .replace('class="punto"', `opacity="${opacity}" transform="translate(141 ${
                                                       64 + y}) scale(${s}) translate(-141 -64)"`))
}
