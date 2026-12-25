// SPDX-License-Identifier: GPL-3.0-or-later
// node room.mjs screen.jpg out.png [samples] [camera x,y,z,target x] [width]
import http from 'node:http'; import { spawn, spawnSync } from 'node:child_process'; import { readFileSync, mkdtempSync, rmSync } from 'node:fs'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)), [screen, out, spp = 60, cam = '-.30,.44,1.02,.03', w = 1920] = process.argv.slice(2), width = +w, height = Math.round(width * 9 / 16);
const work = mkdtempSync(path.join(path.dirname(path.resolve(out)), '.room.')); let chrome;
const srv = http.createServer(async (q, r) => {
    const b = []; for await (const c of q) b.push(c); const body = Buffer.concat(b);
    if (q.url === '/frame') spawnSync('ffmpeg', ['-loglevel', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${width}x${height}`, '-i', '-', '-frames:v', '1', out], { input: body });
    else if (q.url === '/log' || q.url === '/done') { console.log(body.toString()); r.end(); try { process.kill(-chrome.pid); } catch { } setTimeout(() => { rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); process.exit(q.url === '/log' ? 1 : 0); }, 400); return; }
    else if (q.url === '/config.json') return r.end(JSON.stringify({ width, height, spp: +spp, ms: 55000, cam: cam.split(',').map(Number) }));
    else if (q.url === '/screen.jpg') return r.end(readFileSync(screen));
    else if (q.url === '/') { r.setHeader('content-type', 'text/html'); return r.end(readFileSync(path.join(here, 'room.html'))); }
    r.end();
}).listen(0, '127.0.0.1', () => { chrome = spawn('google-chrome-stable', ['--headless=new', '--no-first-run', '--ozone-platform=headless', '--ignore-gpu-blocklist', '--use-angle=vulkan', '--enable-features=Vulkan', '--user-data-dir=' + work, `http://127.0.0.1:${srv.address().port}/`], { stdio: 'ignore', detached: true, env: { ...process.env, HOME: work, XDG_CONFIG_HOME: work, XDG_CACHE_HOME: work } }); });
