// SPDX-License-Identifier: GPL-3.0-or-later
// node room.mjs screen.mp4 out.mp4 [--from 0] [--to 9.6] [--spp 72] [--width 1920] [--shots t1,t2]
// The desk with the film on its screen, from one of the film's instants to another. With --shots,
// `out` is a folder and gets a picture of each instant (seconds into the shot).
import http from 'node:http'; import { spawn, spawnSync } from 'node:child_process'; import { readFileSync, mkdtempSync, rmSync } from 'node:fs'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)), [film, out] = process.argv.slice(2);
const arg = (k, d) => { const i = process.argv.indexOf('--' + k); return i < 0 ? d : process.argv[i + 1]; };
const fps = 60, from = +arg('from', 0), length = +arg('to', 9.6) - from, width = +arg('width', 1920), height = Math.round(width * 9 / 16), shots = arg('shots');
const list = shots ? shots.split(',').map(t => Math.round(+t * fps)) : [...Array(Math.round(length * fps)).keys()];
const work = mkdtempSync(path.join(path.dirname(path.resolve(out)), '.room.')), clean = () => rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
const raw = ['-loglevel', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${width}x${height}`];
spawnSync('ffmpeg', ['-loglevel', 'error', '-ss', from, '-i', film, '-t', length + .1, '-vf', 'scale=out_color_matrix=bt601:out_range=pc', '-q:v', '1', '-start_number', '0', path.join(work, 's%d.jpg')], { stdio: 'inherit' });
const enc = shots ? null : spawn('ffmpeg', [...raw, '-r', fps, '-i', '-', '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'medium', '-crf', '12', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', out], { stdio: ['pipe', 'inherit', 'inherit'] });
const t0 = Date.now(); let chrome, count = 0;
const end = code => { try { process.kill(-chrome.pid); } catch { } setTimeout(() => { clean(); process.exit(code); }, 400); };
const srv = http.createServer(async (q, r) => {
    const b = []; for await (const c of q) b.push(c); const body = Buffer.concat(b), [, what, i] = q.url.split('/');
    if (what === 'frame') {
        if (shots) spawnSync('ffmpeg', [...raw, '-i', '-', '-frames:v', '1', path.join(out, `room-${(i / fps).toFixed(2)}.png`)], { input: body });
        else if (!enc.stdin.write(body)) await new Promise(k => enc.stdin.once('drain', k));
        if (++count % 30 === 0 || shots) console.log(`${count}/${list.length}  ${((Date.now() - t0) / 1000).toFixed(0)} s`);
    } else if (what === 'log') { console.log(body.toString()); r.end(); return end(1); }
    else if (what === 'done') { console.log(body.toString()); r.end(); if (enc) { enc.stdin.end(); enc.on('close', () => end(0)); } else end(0); return; }
    else if (what === 'config.json') return r.end(JSON.stringify({ width, height, fps, length, still: !!shots, spp: 2 * Math.round(arg('spp', 72) / 2), frames: list.map(i => ({ i, t: i / fps })) }));
    else if (what === 'screen') return r.end(readFileSync(path.join(work, `s${i}.jpg`)));
    else if (what.endsWith('.mjs')) { r.setHeader('content-type', 'text/javascript'); return r.end(readFileSync(path.join(here, '..', path.basename(what)))); }
    else if (!what) { r.setHeader('content-type', 'text/html'); return r.end(readFileSync(path.join(here, 'room.html'))); }
    r.end();
}).listen(0, '127.0.0.1', () => { chrome = spawn('google-chrome-stable', ['--headless=new', '--no-first-run', '--ozone-platform=headless', '--ignore-gpu-blocklist', '--use-angle=vulkan', '--enable-features=Vulkan', '--user-data-dir=' + work, `http://127.0.0.1:${srv.address().port}/`], { stdio: 'ignore', detached: true, env: { ...process.env, HOME: work, XDG_CONFIG_HOME: work, XDG_CACHE_HOME: work } }); });
