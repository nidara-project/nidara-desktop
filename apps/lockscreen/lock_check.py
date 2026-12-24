#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""The lock screen's menus on its host (#1296 step 2d). Run via check-lock-headless.sh. It
locks the nested session with nidara-lock in login mode, opens the power menu with the pointer
(a view of the host lifted onto a layer), moves over its rows, closes it with Escape, opens it again
and closes it with a press outside. Nothing is ever chosen."""
import json
import os
from pathlib import Path
import subprocess
import time
import gi

gi.require_version('Atspi', '2.0')
from gi.repository import Atspi, Gio, GLib

LOG = Path(os.environ['NK_HARNESS_LOG']).resolve()
RUN = Path(os.environ['NK_HARNESS_RUN']).resolve()
if Path(os.environ['XDG_RUNTIME_DIR']).resolve() != RUN / 'runtime':
    raise RuntimeError('private check-headless.sh runtime required')
MSG = [os.environ['HYALO_BIN'], 'msg']
procs = []


def ipc(*args):
    out = subprocess.run([*MSG, *map(str, args)], capture_output=True, text=True, timeout=5).stdout
    return json.loads(out)


def until(what, check, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(.05)
    raise RuntimeError(f'timeout: {what}')


def shot(path):
    try:
        if 'ok' in ipc('screenshot', path):
            return
    except subprocess.TimeoutExpired:
        pass
    subprocess.run(['grim', str(path)], check=True, timeout=10, env={**os.environ, 'WAYLAND_DISPLAY': 'wayland-0'})


def start(name, argv, **env):
    out = (LOG / f'{name}.log').open('w')
    p = subprocess.Popen(argv, stdout=out, stderr=out, env={**os.environ, **env})
    procs.append(p)
    return p


def accessibility():
    session = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    address = session.call_sync('org.a11y.Bus', '/org/a11y/bus', 'org.a11y.Bus', 'GetAddress', None,
                                GLib.VariantType.new('(s)'), Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
    os.environ['AT_SPI_BUS_ADDRESS'] = address
    registry = next(p for p in [Path('/usr/lib/at-spi2-registryd'), Path('/usr/libexec/at-spi2-registryd')] if p.exists())
    start('registry', [str(registry)])
    time.sleep(.5)
    session.call_sync('org.a11y.Bus', '/org/a11y/bus', 'org.freedesktop.DBus.Properties', 'Set',
                      GLib.Variant('(ssv)', ('org.a11y.Status', 'IsEnabled', GLib.Variant('b', True))),
                      None, Gio.DBusCallFlags.NONE, 5000, None)


def children(node):
    node.clear_cache()
    found = (node.get_child_at_index(i) for i in range(node.get_child_count()))
    return [c for c in found if c is not None]


def find(name):
    """A node named `name` anywhere in the lock's tree."""
    def visit(node, depth):
        if node.get_name() == name:
            return node
        if depth > 6:
            return None
        for c in children(node):
            hit = visit(c, depth + 1)
            if hit:
                return hit
        return None
    for app in children(Atspi.get_desktop(0)):
        try:
            app.set_cache_mask(Atspi.Cache.NONE)
            hit = visit(app, 0)
            if hit:
                return hit
        except GLib.Error:
            continue
    return None


def expanded(node):
    node.clear_cache()
    return node.get_state_set().contains(Atspi.StateType.EXPANDED)


result = {}
try:
    accessibility()
    start('lock', [os.environ['NK_LOCK_BIN']], NIDARA_LOGIN_SOCKET=str(RUN / 'no-manager.sock'),
          NIDARA_LOGIN_SESSIONS=json.dumps([{'id': 'nidara-hyalo', 'name': 'Nidara'}, {'id': 'gnome', 'name': 'GNOME'}]))
    until('the session locked', lambda: ipc('lock').get('ok', {}).get('locked'))
    power = until('the power menu button', lambda: find('Power') or find('lock.power'), timeout=30)
    time.sleep(1.5)
    shot(LOG / 'lock.png')
    e = power.get_component_iface().get_extents(Atspi.CoordType.WINDOW)  # the lock surface covers its output from (0, 0)
    x, y = e.x + e.width // 2, e.y + e.height // 2
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)
        pipe.write(f'click {x} {y}\n')
        until('the menu opens from a click', lambda: expanded(power))
        # The pointer onto the list's first row, on the layer the host lifted it onto.
        pipe.write(f'move {x - 20} {e.y + e.height + 24}\n')
        time.sleep(1.5)
        shot(LOG / 'lock-menu.png')
        pipe.write('key 1\n')  # Escape
        until('Escape closes it', lambda: not expanded(power))
        time.sleep(.5)
        pipe.write(f'click {x} {y}\n')
        until('it opens again', lambda: expanded(power))
        time.sleep(1)
        shot(LOG / 'lock-menu-again.png')
        # A press outside the list closes it, and presses nothing.
        pipe.write('move 40 400\n')
        time.sleep(.3)
        pipe.write('click 40 400\n')
        until('a press outside closes it', lambda: not expanded(power))
        time.sleep(1)
        shot(LOG / 'lock-closed.png')
        # A reader's action opens it too, answered at once (the surface wakes for it).
        power.get_action_iface().do_action(0)
        until('a reader opens it', lambda: expanded(power), timeout=5)
        pipe.write('key 1\n')  # Escape
        until('Escape closes what the reader opened', lambda: not expanded(power))
        # Another desktop is chosen, and its row is the one ticked next time (#1314).
        session = until('the session menu button', lambda: find('Session'))
        s = session.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        sx, sy = s.x + s.width // 2, s.y + s.height // 2
        pipe.write(f'move {sx} {sy}\n')
        time.sleep(.3)
        pipe.write(f'click {sx} {sy}\n')
        until('the session menu opens', lambda: expanded(session))
        pipe.write('key 108\n')  # Down: from Nidara, lit first, to GNOME
        time.sleep(.3)
        pipe.write('key 28\n')  # Enter
        until('choosing closes it', lambda: not expanded(session))

        def chosen():
            rows = {c.get_name(): c.get_state_set().contains(Atspi.StateType.SELECTED) for c in children(session)}
            return rows == {'Nidara': False, 'GNOME': True}
        until('GNOME is the one chosen', chosen)
        pipe.write(f'click {sx} {sy}\n')
        until('the session menu opens again', lambda: expanded(session))
        time.sleep(1)
        shot(LOG / 'lock-session.png')
        pipe.write('key 1\n')
        until('Escape closes it too', lambda: not expanded(session))
    lock_log = (LOG / 'lock.log').read_text()
    assert 'the menu did not open' not in lock_log, lock_log
    assert 'panicked' not in lock_log, lock_log
    result['ok'] = True
    print('PASS lock menus: opened by click, Escape, reopened, closed by a press outside, opened by a reader; another desktop chosen', flush=True)
finally:
    (LOG / 'result.json').write_text(json.dumps(result))
    for p in procs:
        p.kill()
