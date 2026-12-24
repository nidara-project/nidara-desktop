#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""The momentary indicator and the screenshot keys in a private nested Hyalo. Run via
check-indicator-headless.sh. Keys go through HYALO_CONTROL, so Hyalo's own bindings decide;
the sound is a stand-in `wpctl`, never the machine's."""
import json
import os
from pathlib import Path
import struct
import subprocess
import time

LOG = Path(os.environ['NK_HARNESS_LOG']).resolve()
RUN = Path(os.environ['NK_HARNESS_RUN']).resolve()
if Path(os.environ['XDG_RUNTIME_DIR']).resolve() != RUN / 'runtime':
    raise RuntimeError('private check-headless.sh runtime required')
MUTE, DOWN, UP, SHIFT, PRINT, ESC = 113, 114, 115, 42, 99, 1
TAB, ENTER, LEFT, RIGHT = 15, 28, 105, 106
children = []


def start(name, argv, **env):
    out = open(LOG / f'{name}.log', 'w')
    p = subprocess.Popen(argv, stdout=out, stderr=out, env={**os.environ, **env})
    children.append(p)
    return p


def ipc(*args):
    out = subprocess.run([os.environ['HYALO_BIN'], 'msg', *map(str, args)],
                         capture_output=True, text=True, timeout=5).stdout
    return json.loads(out)


def until(what, check, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if value := check():
            return value
        time.sleep(.05)
    raise RuntimeError(f'timeout: {what}')


def shot(name):
    # The picture to look at, and what to compare: all of it but the clock.
    whole, still = LOG / f'{name}.png', RUN / 'still.png'
    for args in ([str(whole)], ['-g', '0,0 1080x680', str(still)]):
        subprocess.run(['grim', *args], check=True, timeout=10,
                       env={**os.environ, 'WAYLAND_DISPLAY': 'wayland-0'})
    return still.read_bytes()


def show(*args):
    return subprocess.run(['gdbus', 'call', '--session', '--dest', 'org.nidara.Shell',
                           '--object-path', '/org/nidara/Shell', '--method',
                           'org.nidara.Shell1.ShowOsd', *args], capture_output=True, text=True)


def desktop():
    private_folders()
    start('sessiond', [os.environ['NK_SESSIOND_BIN'], '--applications', '--config'])
    time.sleep(1)
    start('shell', [os.environ['NK_DOCK_BIN'], '--bar'])
    until('the bar', lambda: any(l.get('namespace') == 'nidara-bar'
                                 for l in ipc('layers').get('ok', {}).get('layers', [])))
    until('Shell1', lambda: show('nothing', '0', 'false', '').stderr.find('Invalid') >= 0)
    # The bar and the dock drawn, and nothing moving.
    first = shot('empty')
    until('the bar drawn', lambda: shot('empty') != first)
    time.sleep(1.5)
    pipe = open(os.environ['HYALO_CONTROL'], 'w', buffering=1)

    def send(*lines, wait=.1):
        for line in lines:
            pipe.write(line + '\n')
        time.sleep(wait)
    return send


def indicator():
    send = desktop()
    # A value outside the range is refused, and nothing is drawn by it.
    before = shot('empty')
    assert 'Invalid' in show('volume', '1.5', 'false', '').stderr
    assert shot('empty') == before
    # The sound keys, through Hyalo's bindings.
    volume = RUN / 'volume'
    send(f'key {UP}', f'key {UP}', wait=.9)
    assert volume.read_text().split() == ['0.60', '0'], volume.read_text()
    assert shot('volume') != before
    # Another change while it shows keeps it there.
    send(f'key {DOWN}', wait=1)
    send(f'key {MUTE}', wait=1)
    assert shot('muted') != before
    time.sleep(1.5)
    assert shot('gone') == before, 'it is gone a moment after the last change'
    # Raising it is asking to hear it.
    send(f'key {UP}', wait=.5)
    assert volume.read_text().split() == ['0.60', '0'], volume.read_text()
    show('brightness', '0.3', 'false', '')
    time.sleep(.8)
    shot('brightness')
    show('keyboard-light', '1', 'false', '')
    time.sleep(.8)
    shot('keyboard-light')
    show('microphone', '0.4', 'true', '')
    time.sleep(.8)
    shot('microphone')
    show('game-mode', '1', 'false', '')
    time.sleep(.8)
    shot('game-mode')


def size(path):
    # A PNG says its size in its first bytes.
    data = Path(path).read_bytes()
    assert data[1:4] == b'PNG', data[:8]
    return struct.unpack('>II', data[16:24])


def picking():
    return any(l.get('namespace') == 'nidara-capture'
               for l in ipc('layers').get('ok', {}).get('layers', []))


# Never the person's own folders.
PICTURES, VIDEOS = RUN / 'pictures', RUN / 'videos'


def private_folders():
    for folder in (PICTURES, VIDEOS):
        folder.mkdir(exist_ok=True)
    config = Path(os.environ['XDG_CONFIG_HOME'])
    if RUN not in config.resolve().parents:
        raise RuntimeError('private configuration required')
    (config / 'user-dirs.dirs').write_text(
        f'XDG_PICTURES_DIR="{PICTURES}"\nXDG_VIDEOS_DIR="{VIDEOS}"\n')


def hands(send):
    # What a person does with the picker, and what it leaves.
    def ask(*keys):
        send(*keys)
        until('the picker', picking)
        time.sleep(.6)

    def gone():
        until('the picker gone', lambda: not picking())

    def drag(a, b, let_go=True):
        send(f'move {a[0]} {a[1]}', wait=.05)
        send(f'press {a[0]} {a[1]} 272', wait=.05)
        for i in range(1, 9):
            send(f'move {a[0] + (b[0] - a[0]) * i // 8} {a[1] + (b[1] - a[1]) * i // 8}', wait=.02)
        time.sleep(.2)
        if let_go:
            send('release 272', wait=.3)

    def pasted():
        path = LOG / 'pasted.png'

        def there():
            with open(path, 'wb') as out:
                subprocess.run(['wl-paste', '--type', 'image/png'], stdout=out, timeout=10,
                               stderr=subprocess.DEVNULL,
                               env={**os.environ, 'WAYLAND_DISPLAY': 'wayland-1'})
            return path.stat().st_size

        until('the copied picture', there)
        return size(path)

    def saved(act):
        had = set(PICTURES.glob('*.png'))
        act()
        new = until('the picture', lambda: [p for p in set(PICTURES.glob('*.png')) - had
                                            if p.stat().st_size])
        time.sleep(.6)
        return new[0]

    return ask, gone, drag, pasted, saved


def area():
    send = desktop()
    ask, gone, drag, pasted, saved = hands(send)
    before = shot('empty')

    # Opened again and again, the shell gives back what each one took.
    def held():
        status = Path(f'/proc/{children[-1].pid}/status').read_text()
        return int(status.split('RssAnon:')[1].split()[0]) // 1024

    at_first = held()
    for _ in range(8):
        ask(f'key {PRINT}')
        send(f'key {ESC}')
        gone()
        time.sleep(.2)
    print(f'memory: {at_first} MB, {held()} MB after eight')
    assert held() < at_first + 30
    # Nothing chosen, then let go: no picture and nothing said.
    ask(f'key {PRINT}')
    shot('picker')
    send(f'key {ESC}')
    gone()
    time.sleep(.5)
    assert shot('after-escape') == before
    # Free: what was drawn, copied by Enter.
    ask(f'key {PRINT}')
    drag((200, 150), (600, 350))
    shot('free')
    send(f'key {ENTER}')
    gone()
    since = time.monotonic()
    got = pasted()
    print(f'copied {got} after {time.monotonic() - since:.2f} s')
    assert got == (400, 200), got
    time.sleep(.6)
    shot('copied')
    # Each proportion, chosen in the bar with the keys: Tab reaches it, the arrows change it.
    # It is remembered, so each time one step more. Shift+Print saves.
    for n, (name, w, h) in enumerate([('square', 1, 1), ('wide', 16, 9), ('vertical', 9, 16)]):
        ask(f'keydown {SHIFT}', f'key {PRINT}', f'keyup {SHIFT}')
        send(f'key {TAB}', f'key {RIGHT}', wait=.4)
        shot(f'{name}-chosen')
        drag((420, 80), (900, 420))
        shot(name)
        new = saved(lambda: send(f'key {ENTER}'))
        got = size(new)
        assert abs(got[0] / got[1] - w / h) < .004, (name, got)
        print(name, got)
        (LOG / f'saved-{name}.png').write_bytes(new.read_bytes())
    # Moved by the pointer and by the keys, under the lock nothing.
    ask(f'key {PRINT}')
    drag((300, 60), (500, 400))
    drag((380, 200), (700, 260))
    shot('moved')
    send(f'key {LEFT}', f'key {LEFT}')
    shot('nudged')
    send(f'key {ESC}')
    gone()


CLIENT = """
import gi, sys
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk
app = Gtk.Application(application_id=sys.argv[1])
def up(app):
    w = Gtk.ApplicationWindow(application=app, title=sys.argv[2], default_width=420, default_height=280)
    w.set_child(Gtk.TextView()); w.present()
app.connect('activate', up)
app.run()
"""


def windows():
    # The screen and a window; and the Control Center, which comes to the same picker.
    # A shell that is not installed moves the focus only with this gate, off by default: on in
    # this disposable keyfile, as the harness says.
    subprocess.run(['gsettings', 'set', 'org.nidara.ai', 'allow-computer-control', 'true'],
                   check=True, timeout=5)
    send = desktop()
    ask, gone, drag, pasted, saved = hands(send)

    def there():
        return {w['title']: w for w in ipc('windows').get('ok', {}).get('windows', [])}

    for title in ('One', 'Two'):
        start(title, ['python3', '-I', '-c', CLIENT, f'org.nidara.{title}', title],
              GDK_BACKEND='wayland', GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
        until(title, lambda: there().get(title, {}).get('focused'))
        time.sleep(.6)
    # The whole screen: Tab reaches the proportions, then what is taken.
    ask(f'key {PRINT}')
    send(f'key {TAB}', f'key {TAB}', f'key {RIGHT}', wait=.5)
    shot('screen')
    send(f'key {ENTER}')
    gone()
    got = pasted()
    bar = next(l for l in ipc('layers')['ok']['layers'] if l['namespace'] == 'nidara-bar')
    print('screen', got)
    assert got[0] == bar['width'], (got, bar)
    # A window: the one in use is chosen; a click chooses another, which comes forward.
    ask(f'keydown {SHIFT}', f'key {PRINT}', f'keyup {SHIFT}')
    send(f'key {TAB}', f'key {RIGHT}', wait=.5)
    shot('window')
    one, two = there()['One'], there()['Two']
    assert two['focused'] and not one['focused']
    # A side of it that the other does not cover.
    x = one['x'] + 8 if one['x'] < two['x'] else one['x'] + one['width'] - 8
    y = one['y'] + 60
    send(f'move {x} {y}', f'press {x} {y} 272', 'release 272', wait=.4)
    shot('window-clicked')
    new = saved(lambda: send(f'key {ENTER}'))
    got = size(new)
    (LOG / 'saved-window.png').write_bytes(new.read_bytes())
    print('window', got)
    assert got == (one['width'], one['height'] + one['title_bar']), one
    assert there()['One']['focused']
    # The Control Center's tile opens it with no page between.
    subprocess.run(['nidara-ipc', 'toggleCC'], timeout=5)
    time.sleep(1.2)
    shot('cc')

    def click(x, y, wait=.6):
        send(f'move {x} {y}', f'press {x} {y} 272', 'release 272', wait=wait)

    click(1117, 98)
    until('the picker from the tile', picking)
    time.sleep(.6)
    shot('from-cc')
    send(f'key {ESC}')
    gone()
    # A recording's page: only its sound and its button; what it takes is chosen in the picker.
    subprocess.run(['nidara-ipc', 'toggleCC'], timeout=5)
    time.sleep(1.2)
    click(1213, 98, wait=1)
    shot('record-page')
    click(1069, 182)
    until('the picker of a recording', picking)
    time.sleep(.6)
    shot('record-picker')
    send(f'key {ESC}')
    gone()
    # Let go: no recording, and nothing said to have failed.
    subprocess.run(['nidara-ipc', 'toggleCC'], timeout=5)
    time.sleep(1.2)
    click(1213, 98, wait=1)
    shot('record-page-after')
    assert not list(VIDEOS.glob('*'))

try:
    {'indicator': indicator, 'area': area, 'windows': windows}[os.environ.get('NK_WALK', 'indicator')]()
    print('PASS')
finally:
    for p in reversed(children):
        p.terminate()
