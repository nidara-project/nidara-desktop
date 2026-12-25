// SPDX-License-Identifier: GPL-3.0-or-later
// Draws the film in a headless Chrome of its own (private profile and home) and hands each frame to
// FFmpeg. `node render.mjs` makes the whole film; `--shots 3,9.5,24` a picture of each instant.
import http from 'node:http';
import { spawn, spawnSync } from 'node:child_process';
import { readFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { LENGTH } from './timeline.mjs';

const here = path.dirname(fileURLToPath(import.meta.url)), root = path.resolve(here, '../../../..');
const arg = (n, d) => { const i = process.argv.lastIndexOf('--' + n); return i < 0 ? d : process.argv[i + 1]; };
const out = path.resolve(arg('out', path.join(root, 'target/brand-motion'))); mkdirSync(out, { recursive: true });
const height = +arg('height', 1080), width = Math.round(height * 16 / 9), fps = +arg('fps', 60), shots = arg('shots'), from = +arg('from', 0), to = +arg('to', LENGTH);
const times = shots ? shots.split(',').map(Number) : Array.from({ length: Math.round((to - from) * fps) }, (_, i) => from + i / fps);
if (!shots && !arg('part')) {
    // Two halves at once, joined without encoding again; then the sound.
    const mid = Math.round((from + to) / 2 * fps) / fps, tmp = mkdtempSync(path.join(out, '.film.')), ends = [[from, mid], [mid, to]];
    const codes = await Promise.all(ends.map(([a, b], i) => new Promise(k => spawn(process.execPath, [fileURLToPath(import.meta.url), ...process.argv.slice(2), '--out', tmp, '--from', a, '--to', b, '--part', `p${i}`], { stdio: 'inherit' }).on('close', k))));
    const ok = c => { if (c.status) { rmSync(tmp, { recursive: true, force: true }); process.exit(1); } };
    ok({ status: codes.some(Boolean) });
    writeFileSync(path.join(tmp, 'list'), "file 'p0.mp4'\nfile 'p1.mp4'\n");
    ok(spawnSync(process.execPath, [path.join(here, 'sound.mjs'), path.join(tmp, 'sound.wav')], { stdio: 'inherit' }));
    const film = path.join(out, arg('name', 'Nidara-Film') + '.mp4');
    ok(spawnSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-y', '-f', 'concat', '-i', path.join(tmp, 'list'), '-ss', from, '-t', times.length / fps, '-i', path.join(tmp, 'sound.wav'), '-map', '0:v', '-map', '1:a',
        '-af', 'volume=5.5dB,alimiter=limit=0.84:level=false', '-c:v', 'copy', '-c:a', 'aac', '-b:a', '256k', '-movflags', '+faststart', '-metadata', 'title=Nidara', film], { stdio: 'inherit' }));
    rmSync(tmp, { recursive: true, force: true }); console.log(film); process.exit(0);
}
const work = mkdtempSync(path.join(out, '.film.'));
const raw = ['-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${width}x${height}`];
const silent = path.join(out, arg('part') + '.mp4');
const ff = shots ? null : spawn('ffmpeg', ['-nostdin', '-loglevel', 'error', '-y', ...raw, '-framerate', fps, '-i', '-', '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p',
    '-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-c:v', 'libx264', '-threads', '4', '-preset', arg('preset', 'slow'), '-crf', arg('crf', '16'), silent], { stdio: ['pipe', 'inherit', 'inherit'] });
const TYPES = { '.html': 'text/html', '.mjs': 'text/javascript', '.svg': 'image/svg+xml' };
let chrome, started = Date.now();
const server = http.createServer(async (q, r) => {
    const u = new URL(q.url, 'http://x');
    if (q.method === 'POST') {
        const parts = []; for await (const p of q) parts.push(p);
        const body = Buffer.concat(parts);
        if (u.pathname === '/frame') {
            const i = +u.searchParams.get('i');
            if (shots) spawnSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-y', ...raw, '-i', '-', '-frames:v', '1', '-q:v', '2', path.join(out, `shot-${times[i].toFixed(2).padStart(5, '0')}.jpg`)], { input: body });
            else { if (!ff.stdin.write(body)) await new Promise(k => ff.stdin.once('drain', k)); if (i % 300 === 0) console.log(`${i}/${times.length} · ${((Date.now() - started) / 1000).toFixed(0)} s`); }
        } else if (u.pathname === '/log') { console.error(body.toString()); r.end(); return finish(1); }
        else if (u.pathname === '/done') { console.log('Drawn on', body.toString()); r.end(); return finish(0); }
        return r.end();
    }
    if (u.pathname === '/config.json') return r.end(JSON.stringify({ width, height, density: +arg('density', 2), flat: process.argv.includes('--flat'), desk: process.argv.includes('--desk'), times }));
    const f = u.pathname === '/logo.svg' ? path.join(root, 'assets/brand/nidara-logo.svg') : path.join(here, path.basename(u.pathname === '/' ? 'index.html' : u.pathname));
    try { const b = readFileSync(f); r.setHeader('content-type', TYPES[path.extname(f)] || 'application/octet-stream'); r.end(b); } catch { r.statusCode = 404; r.end(); }
}).listen(0, '127.0.0.1', () => {
    chrome = spawn('google-chrome-stable', ['--headless=new', '--no-first-run', '--no-default-browser-check', '--ozone-platform=headless', '--ignore-gpu-blocklist', '--enable-gpu', '--use-angle=' + arg('angle', 'vulkan'), '--enable-features=Vulkan',
        '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--user-data-dir=' + path.join(work, 'profile'), `http://127.0.0.1:${server.address().port}/`],
        { stdio: 'ignore', detached: true, env: { ...process.env, HOME: work, XDG_CONFIG_HOME: work, XDG_CACHE_HOME: work } });
});
async function finish(code) {
    try { process.kill(-chrome.pid); } catch { }
    if (ff) {
        ff.stdin.end(); await new Promise(k => ff.on('close', k));
    }
    await new Promise(k => setTimeout(k, 500)); rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); process.exit(code);
}
