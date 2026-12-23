#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Alt+Tab in a private nested Hyalo (switcher.rs, #669). Run via check-switcher-headless.sh.
Keys go through HYALO_CONTROL, so Hyalo's own bindings decide; what has the focus is Hyalo's
word, and the panel is looked at in the captures."""
import json
import os
from pathlib import Path
import subprocess
import time

LOG = Path(os.environ['NK_HARNESS_LOG']).resolve()
RUN = Path(os.environ['NK_HARNESS_RUN']).resolve()
if Path(os.environ['XDG_RUNTIME_DIR']).resolve() != RUN / 'runtime':
    raise RuntimeError('private check-headless.sh runtime required')
ALT, SHIFT, TAB, ABOVE, ESC, RIGHT, DOWN, Q = 56, 42, 15, 41, 1, 106, 108, 16
children = []

CLIENT = """
import gi, sys
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk
app = Gtk.Application(application_id=sys.argv[1])
def up(app):
    for title in sys.argv[2:]:
        w = Gtk.ApplicationWindow(application=app, title=title, default_width=420, default_height=280)
        text = Gtk.TextView(); w.set_child(text); w.present()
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


def focused():
    return next((w['title'] for w in windows() if w['focused']), None)


def until(what, check, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if value := check():
            return value
        time.sleep(.05)
    raise RuntimeError(f'timeout: {what}; focus on {focused()!r}')


def shot(name):
    subprocess.run(['grim', str(LOG / f'{name}.png')], check=True, timeout=10,
                   env={**os.environ, 'WAYLAND_DISPLAY': 'wayland-0'})


def main():
    # A shell that is not installed moves the focus only with this gate, off by default: on in
    # this disposable keyfile, as the harness says.
    subprocess.run(['gsettings', 'set', 'org.nidara.ai', 'allow-computer-control', 'true'],
                   check=True, timeout=5)
    start('sessiond', [os.environ['NK_SESSIOND_BIN'], '--applications', '--config'])
    time.sleep(1)
    start('shell', [os.environ['NK_DOCK_BIN'], '--bar'])
    until('the bar', lambda: any(l.get('namespace') == 'nidara-bar'
                                 for l in ipc('layers').get('ok', {}).get('layers', [])))
    for n, (app, *titles) in enumerate([('org.gnome.Nautilus', 'Files one'),
                                        ('org.gnome.TextEditor', 'notes.md', 'letter.txt', 'draft.md'),
                                        ('org.nidara.Nobody', 'Of nobody'),
                                        ('kitty', 'A terminal')]):
        start(f'client-{n}', ['python3', '-I', '-c', CLIENT, app, *titles],
              GDK_BACKEND='wayland', GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
        until(titles[-1], lambda: titles[-1] in [w['title'] for w in windows()])
        time.sleep(.5)
    until('the last one opened in use', lambda: focused() == 'A terminal')
    time.sleep(1.5)
    pipe = open(os.environ['HYALO_CONTROL'], 'w', buffering=1)

    def send(*lines, wait=.1):
        for line in lines:
            pipe.write(line + '\n')
        time.sleep(wait)

    # A tap: the application used before, and back.
    send(f'keydown {ALT}', f'key {TAB}', f'keyup {ALT}')
    until('a tap goes to the one before', lambda: focused() == 'Of nobody')
    send(f'keydown {ALT}', f'key {TAB}', f'keyup {ALT}')
    until('and back', lambda: focused() == 'A terminal')
    # Held: it shows, goes on, and another key does nothing.
    send(f'keydown {ALT}', f'key {TAB}', wait=1.2)
    shot('apps')
    assert focused() == 'A terminal', 'nothing moves until the keys are let go'
    send(f'key {RIGHT}', f'key {Q}', wait=.5)
    shot('apps-next')
    send(f'keyup {ALT}')
    until('the third application', lambda: focused() in ('draft.md', 'letter.txt', 'notes.md'))
    chosen = focused()
    # Its windows, with the key above Tab.
    # The first picture of a window makes a software renderer build its shaders: over a second.
    send(f'keydown {ALT}', f'key {ABOVE}', wait=3)
    shot('windows')
    send(f'keyup {ALT}')
    until('another window of the same application',
          lambda: focused() in ('draft.md', 'letter.txt', 'notes.md') and focused() != chosen)
    here = focused()
    # Escape leaves everything as it was; the keyboard goes back to where it was.
    send(f'keydown {ALT}', f'key {TAB}', wait=.4)
    send(f'key {ESC}', f'keyup {ALT}', wait=.4)
    assert focused() == here
    # Shift goes the other way: the application used longest ago.
    send(f'keydown {ALT}', f'keydown {SHIFT}', f'key {TAB}', f'keyup {SHIFT}', f'keyup {ALT}')
    until('the last of the list', lambda: focused() == 'Files one')
    # One minimized comes back.
    ident = next(w['id'] for w in windows() if w['title'] == 'Files one')
    ipc('do', 'minimize', ident)
    until('minimized', lambda: any(w['id'] == ident and w['minimized'] for w in windows()))
    time.sleep(.6)
    for _ in range(4):
        send(f'keydown {ALT}', f'key {TAB}', f'keydown {SHIFT}', f'key {TAB}', f'key {TAB}',
             f'keyup {SHIFT}', f'keyup {ALT}', wait=.5)
        if focused() == 'Files one':
            break
    assert focused() == 'Files one', focused()
    # Over a fullscreen window.
    ipc('do', 'fullscreen')
    time.sleep(1)
    send(f'keydown {ALT}', f'key {TAB}', wait=1)
    shot('fullscreen')
    send(f'key {ESC}', f'keyup {ALT}')
    # Without modifiers held (an agent's), a step is the whole switch.
    before = focused()
    ipc('do', 'switch-apps', 'next')
    until('at once', lambda: focused() != before)
    print('PASS')


try:
    main()
finally:
    for p in reversed(children):
        p.terminate()
