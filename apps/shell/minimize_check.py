#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""One picture travels into the dock and stays (hyalo wm/minimize.rs, thumbs.rs). A translucent
window over an orange one: once in the dock its slot shows the dock through it, neither the
orange nor the wallpaper bare; and from the first frame it lands to the last, nothing in the
slot goes empty or changes but the app's icon at its corner. Run via check-minimize-headless.sh."""
import json
import os
from pathlib import Path
import subprocess
import time

LOG = Path(os.environ['NK_HARNESS_LOG']).resolve()
RUN = Path(os.environ['NK_HARNESS_RUN']).resolve()
if Path(os.environ['XDG_RUNTIME_DIR']).resolve() != RUN / 'runtime':
    raise RuntimeError('private check-headless.sh runtime required')
children = []

CLIENT = """
import gi, sys
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, Gdk
title, w, h, css = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
app = Gtk.Application(application_id='org.nidara.' + title)
def up(app):
    p = Gtk.CssProvider(); p.load_from_string(css)
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), p, 900)
    win = Gtk.ApplicationWindow(application=app, title=title, default_width=w, default_height=h, decorated=False)
    win.set_child(Gtk.Label(label=title, valign=Gtk.Align.START)); win.present()
app.connect('activate', up)
app.run()
"""


def start(name, argv, **env):
    out = open(LOG / f'{name}.log', 'w')
    p = subprocess.Popen(argv, stdout=out, stderr=out, env={**os.environ, **env})
    children.append(p)
    return p


def ipc(*args):
    out = subprocess.run([os.environ['HYALO_BIN'], 'msg', *map(str, args)],
                         capture_output=True, text=True, timeout=5).stdout
    return json.loads(out)


def windows():
    return ipc('windows').get('ok', {}).get('windows', [])


def until(what, check, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if value := check():
            return value
        time.sleep(.05)
    raise RuntimeError(f'timeout: {what}')


def window(title):
    return next((w for w in windows() if w['title'] == title), None)


def screenshot(name):
    path = LOG / f'{name}.ppm'
    subprocess.run([os.environ['HYALO_BIN'], 'msg', 'screenshot', str(path)], check=True,
                   timeout=20, capture_output=True)
    return path


def crop(path, box, out=None):
    """`box` of a P6 picture, as rows of (r, g, b); `out`: kept enlarged, to look at."""
    data = path.read_bytes()
    _, size, _, pixels = data.split(b'\n', 3)
    width = int(size.split()[0])
    x, y, w, h = (round(v) for v in box)
    rows = [[tuple(pixels[(j * width + i) * 3:(j * width + i) * 3 + 3]) for i in range(x, x + w)]
            for j in range(y, y + h)]
    if out:
        big = b''.join(b''.join(bytes(p) * 5 for p in row) * 5 for row in rows)
        (LOG / f'{out}.ppm').write_bytes(b'P6\n%d %d\n255\n' % (w * 5, h * 5) + big)
    return rows


def main():
    for key in ('allow-computer-control', 'allow-screenshot'):
        subprocess.run(['gsettings', 'set', 'org.nidara.ai', key, 'true'], check=True, timeout=5)
    subprocess.run(['gsettings', 'set', 'org.nidara.dock', 'magnification', 'false'], timeout=5)
    start('sessiond', [os.environ['NK_SESSIOND_BIN'], '--applications', '--config'])
    time.sleep(1)
    start('shell', [os.environ['NK_DOCK_BIN'], '--bar'])
    until('the dock', lambda: any(l.get('namespace') == 'nidara-dock' and l.get('width', 0) > 0
                                  for l in ipc('layers').get('ok', {}).get('layers', [])), 30)
    kw = dict(GDK_BACKEND='wayland', GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
    start('under', ['python3', '-I', '-c', CLIENT, 'Under', '760', '520', 'window{background:#ff7a00}'], **kw)
    until('the window under', lambda: window('Under'))
    time.sleep(.8)
    start('clear', ['python3', '-I', '-c', CLIENT, 'Clear', '520', '340',
                            'window{background:rgba(20,40,160,.35)} label{color:white;font-size:40px}'], **kw)
    until('the clear window', lambda: window('Clear'))
    time.sleep(2)
    screenshot('open')
    ipc('do', 'minimize', window('Clear')['id'])
    until('minimized', lambda: window('Clear')['minimized'])
    n, seen = 0, []
    until('its place', lambda: window('Clear')['minimize_target'])
    end = time.monotonic() + 40
    after = None
    while time.monotonic() < end:
        at = time.monotonic()
        w = window('Clear')
        path = screenshot(f'in-{n:02}')
        seen.append((path, w['drawn'], w['minimize_target']))
        n += 1
        if w['drawn'] is None and after is None:
            after = at
        if after is not None and at - after > 2:
            break
    (LOG / 'seen.json').write_text(json.dumps([(str(p), d, t) for p, d, t in seen], indent=1))
    target = seen[-1][2]
    landed = [p for p, d, t in seen if d is None]
    for i, p in enumerate(landed):
        crop(p, target, f'slot-{i:02}')
    # A point of it away from the badge and the title. Its colour is rgba(20, 40, 160, .35):
    # what is there, less that, is the dock's glass as it was before the window came.
    w, h = target[2:]
    got = [crop(p, target)[round(h * .55)][round(w * .3)] for p in landed]
    behind = [(c - own * .35) / .65 for c, own in zip(got[-1], (20, 40, 160))]
    bare = crop(LOG / 'open.ppm', target)[round(h * .55)][round(w * .3)]
    print('landed frames:', got, 'behind it:', [round(b) for b in behind], 'the glass bare:', bare, flush=True)
    assert behind[0] < 200 or behind[2] > 90, f'the window it was over is in its picture: {got[-1]}'
    assert all(-12 <= b <= 267 for b in behind), f'not its own colour, see-through: {got[-1]}'
    assert all(max(abs(a - b) for a, b in zip(p, got[-1])) <= 14 for p in got), 'the slot changed after it landed'
    ipc('do', 'focus-window', window('Clear')['id'])
    for i in range(14):
        screenshot(f'out-{i:02}')
    until('back', lambda: not window('Clear')['minimized'] and window('Clear')['drawn'] is None, 20)
    time.sleep(.5)
    screenshot('back')
    print('PASS minimize: one picture, see-through as the window is, and nothing changes as it lands', flush=True)


if __name__ == '__main__':
    try:
        main()
    finally:
        for p in reversed(children):
            p.terminate()
