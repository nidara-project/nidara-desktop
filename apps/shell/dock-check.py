#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Private nested-Hyalo look at the Rust dock (DOCK.md §8). Run via check-dock-headless.sh;
not a CI job. It starts a private Applications1, the dock and one client window, then
reads Hyalo's layers and takes a screenshot per dock position."""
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
SHELL = os.environ['NK_DOCK_BIN']
SESSIOND = os.environ['NK_SESSIOND_BIN']
REPO = Path(__file__).resolve().parents[2]


def ipc(*args):
    out = subprocess.run([*MSG, *map(str, args)], capture_output=True, text=True, timeout=5).stdout
    return json.loads(out)


def focused_title():
    """The title of the window Hyalo says holds the focus."""
    for w in ipc('windows').get('ok', {}).get('windows', []):
        if w.get('focused'):
            return w.get('title')
    return None


def until(what, check, timeout=10):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            value = check()
        except GLib.GError as e:
            # A node went between the walk that found it and the question to it: walk again.
            if 'Unknown object' not in e.message:
                raise
            value = None
        if value:
            return value
        time.sleep(.05)
    raise RuntimeError(f'timeout: {what}')


def docks():
    layers = ipc('layers').get('ok', {}).get('layers', [])
    return [l for l in layers if l.get('namespace') == 'nidara-dock']


def shot(path):
    """Hyalo's own screenshot needs a capture grant this checkout may not have; the
    private Cage under the nested Hyalo shows the same output, so grim reads Cage."""
    try:
        if 'ok' in ipc('screenshot', path):
            return
    except subprocess.TimeoutExpired:
        pass  # it waits for a frame, and an output where nothing moves may not draw one
    subprocess.run(['grim', str(path)], check=True, timeout=10, env={**os.environ, 'WAYLAND_DISPLAY': 'wayland-0'})


def gsettings(key, value):
    subprocess.run(['gsettings', 'set', 'org.nidara.dock', key, value], check=True, timeout=5)


# A stand-in for the desktop portal's Settings, on the private bus: the native Settings
# paints from it (the same answer scripts/dev/display-settings-check.py serves).
PORTAL = """
import gi
gi.require_version('Gio', '2.0')
from gi.repository import Gio, GLib
xml = ('<node><interface name="org.freedesktop.portal.Settings"><method name="ReadAll">'
       '<arg type="as" direction="in"/><arg type="a{sa{sv}}" direction="out"/></method>'
       '<signal name="SettingChanged"><arg type="s"/><arg type="s"/><arg type="v"/></signal>'
       '</interface></node>')
def answer(conn, sender, path, iface, method, params, invocation):
    invocation.return_value(GLib.Variant('(a{sa{sv}})', ({
        'org.freedesktop.appearance': {'accent-color': GLib.Variant('(ddd)', (0., 136/255, 1.)),
                                       'color-scheme': GLib.Variant('u', 1),
                                       'reduced-motion': GLib.Variant('u', 0)},
        'org.nidara.appearance': {'reduce-transparency': GLib.Variant('b', False),
                                  'window-background': GLib.Variant('s', 'opaque')},
        'org.gnome.desktop.interface': {'font-name': GLib.Variant('s', 'Inter Variable 11'),
                                        'text-scaling-factor': GLib.Variant('d', 1.)}},)))
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
bus.register_object('/org/freedesktop/portal/desktop',
                    Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0], answer, None, None)
Gio.bus_own_name_on_connection(bus, 'org.freedesktop.portal.Desktop', 0, None, None)
GLib.MainLoop().run()
"""

# A stand-in for Network1 (status.rs reads it): one Wi-Fi adapter on a network whose
# signal is the number in the file named by argv[1], announced through Updated when it
# changes. The real service would read this machine's NetworkManager, which may have no
# Wi-Fi at all.
NETWORK = """
import json, sys
import gi
gi.require_version('Gio', '2.0')
from gi.repository import Gio, GLib
xml = ('<node><interface name="org.nidara.Network1"><method name="Snapshot">'
       '<arg type="t" direction="out"/><arg type="t" direction="out"/><arg type="s" direction="out"/>'
       '</method><signal name="Updated"><arg type="t"/><arg type="t"/><arg type="s"/></signal>'
       '</interface></node>')
state = {'revision': 1, 'strength': None}
def doc():
    return json.dumps({'schemaVersion': 1, 'wirelessEnabled': True, 'devices': [
        {'kind': 2, 'state': 100, 'activeAp': '/ap/1',
         'accessPoints': [{'path': '/ap/1', 'strength': state['strength']}]}]})
def read():
    try:
        return int(open(sys.argv[1]).read())
    except (OSError, ValueError):
        return 90
state['strength'] = read()
def answer(conn, sender, path, iface, method, params, invocation):
    invocation.return_value(GLib.Variant('(tts)', (1, state['revision'], doc())))
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
bus.register_object('/org/nidara/Network', Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0],
                    answer, None, None)
def poll():
    s = read()
    if s != state['strength']:
        state['strength'] = s
        state['revision'] += 1
        bus.emit_signal(None, '/org/nidara/Network', 'org.nidara.Network1', 'Updated',
                        GLib.Variant('(tts)', (1, state['revision'], doc())))
    return True
GLib.timeout_add(200, poll)
Gio.bus_own_name_on_connection(bus, 'org.nidara.Network', 0, None, None)
GLib.MainLoop().run()
"""

if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
    from cc_check import NETWORK

# An app's tray icon (StatusNotifierItem + dbusmenu), registered with Tray1's watcher:
# its icon from its own IconThemePath, a menu with a submenu, and every call it gets
# written to the file named by argv[1] (one JSON line each).
TRAY_ITEM = """
import json, sys
import gi
gi.require_version('Gio', '2.0')
from gi.repository import Gio, GLib
log, icons = sys.argv[1], sys.argv[2]
def note(*what):
    with open(log, 'a') as f:
        f.write(json.dumps(what) + '\\n')
v = GLib.Variant
props = {'Id': v('s', 'check-item'), 'Title': v('s', 'Check item'), 'Status': v('s', 'Active'),
         'Category': v('s', 'ApplicationStatus'), 'IconName': v('s', 'check-tray'),
         'IconThemePath': v('s', icons), 'Menu': v('o', '/menu'), 'ItemIsMenu': v('b', False)}
def m(name, ins=(), outs=()):
    return ('<method name="%s">' % name + ''.join('<arg type="%s" direction="in"/>' % t for t in ins)
            + ''.join('<arg type="%s" direction="out"/>' % t for t in outs) + '</method>')
sni = ('<node><interface name="org.kde.StatusNotifierItem">' + m('Activate', 'ii') + m('SecondaryActivate', 'ii')
       + m('ContextMenu', 'ii') + m('Scroll', 'is')
       + ''.join('<property name="%s" type="%s" access="read"/>' % (k, x.get_type_string()) for k, x in props.items())
       + '</interface></node>')
menu = ('<node><interface name="com.canonical.dbusmenu">' + m('AboutToShow', 'i', 'b')
        + m('GetLayout', ['i', 'i', 'as'], ['u', '(ia{sv}av)']) + m('Event', ['i', 's', 'v', 'u']) + '</interface></node>')
def row(i, label, **more):
    p = {'label': v('s', label)}
    p.update(more)
    return v('(ia{sv}av)', (i, p, []))
def item(c, sender, path, iface, name, params, inv):
    note(name, *params.unpack())
    inv.return_value(None)
def dbusmenu(c, sender, path, iface, name, params, inv):
    a = params.unpack()
    if name == 'AboutToShow':
        inv.return_value(v('(b)', (False,)))
    elif name == 'GetLayout':
        if a[0] == 0:
            rows = [row(1, '_Open window'), row(2, 'More', **{'children-display': v('s', 'submenu')}),
                    row(3, '', type=v('s', 'separator')),
                    row(4, 'Muted', **{'toggle-type': v('s', 'checkmark'), 'toggle-state': v('i', 1)})]
        else:
            rows = [row(10, 'Inner')]
        inv.return_value(v('(u(ia{sv}av))', (1, (a[0], {}, rows))))
    else:
        note('Event', a[0], a[1])
        inv.return_value(None)
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
keep = [Gio.DBusNodeInfo.new_for_xml(sni), Gio.DBusNodeInfo.new_for_xml(menu)]
bus.register_object('/StatusNotifierItem', keep[0].interfaces[0], item, lambda *a: props.get(a[-1]), None)
bus.register_object('/menu', keep[1].interfaces[0], dbusmenu, None, None)
# Asynchronously, as apps do: the watcher reads the item's properties back before it
# answers, and a main loop blocked in a synchronous call could not reply.
def register():
    def done(bus, result):
        try:
            bus.call_finish(result)
            note('registered')
        except GLib.Error as e:
            print('register:', e, file=sys.stderr, flush=True)
            GLib.timeout_add(250, register)
    bus.call('org.kde.StatusNotifierWatcher', '/StatusNotifierWatcher', 'org.kde.StatusNotifierWatcher',
             'RegisterStatusNotifierItem', v('(s)', ('/StatusNotifierItem',)), None, 0, 3000, None, done)
    return False
register()
GLib.MainLoop().run()
"""

MINIMIZER = """
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, GLib
app = Gtk.Application(application_id='org.nidara.DockCheckMinimizer')
def up(app):
    w = Gtk.ApplicationWindow(application=app, title='Minimized', default_width=480, default_height=320)
    w.set_child(Gtk.Label(label='A minimized window'))
    w.present()
    GLib.timeout_add(1500, lambda: (w.minimize(), False)[1])
app.connect('activate', up)
app.run()
"""

TWINS = """
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk
app = Gtk.Application(application_id='org.nidara.DockCheckTwins')
def up(app):
    for title in ('First twin', 'Second twin'):
        w = Gtk.ApplicationWindow(application=app, title=title, default_width=360, default_height=240)
        w.set_child(Gtk.Label(label=title))
        w.present()
app.connect('activate', up)
app.run()
"""

# A Unity sender (APPLICATIONS1-DOCK.md §5): the real LauncherEntry.Update SIGNAL, from a
# process that stays on the bus until it is stopped (losing it retires its entry).
UNITY = """
import sys
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
bus.emit_signal(None, '/org/nidara/DockCheck', 'com.canonical.Unity.LauncherEntry', 'Update',
                GLib.Variant('(sa{sv})', ('application://' + sys.argv[1], {
                    'count': GLib.Variant('x', 3), 'count-visible': GLib.Variant('b', True),
                    'progress': GLib.Variant('d', 0.5), 'progress-visible': GLib.Variant('b', True),
                    'urgent': GLib.Variant('b', True)})))
bus.flush_sync(None)
GLib.MainLoop().run()
"""

procs = []


def accessibility():
    """The private bus's own a11y bus and registry, as the kit's check sets them up."""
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
    # A child can go between the count and the fetch (the tree updates under the walk).
    found = (node.get_child_at_index(i) for i in range(node.get_child_count()))
    return [c for c in found if c is not None]


def descend(node):
    """Everything under `node`, at any depth: a list's rows sit inside it."""
    for child in children(node):
        yield child
        yield from descend(child)


def dock_node(name='Dock'):
    for app in children(Atspi.get_desktop(0)):
        try:
            app.set_cache_mask(Atspi.Cache.NONE)
            for node in children(app):
                if node and node.get_name() == name:
                    return node
        except GLib.Error:
            continue
    return None


def walk():
    """Every item as a reader sees it: role, name, description, states."""
    dock = dock_node()
    if not dock:
        return None
    items = []
    for n in children(dock):
        states = n.get_state_set()
        items.append({'role': n.get_role_name(), 'name': n.get_name(), 'description': n.get_description(),
                      'focused': states.contains(Atspi.StateType.FOCUSED),
                      'enabled': states.contains(Atspi.StateType.ENABLED)})
    return items


def menu_rows(owner='Dock'):
    """An open popup's rows, as its owner's tree carries them: (node, what a reader hears)."""
    dock = dock_node(owner)
    found = []

    def visit(node, depth):
        for c in children(node):
            role = c.get_role_name()
            if 'menu item' in role:
                st = c.get_state_set()
                found.append((c, {'role': role, 'name': c.get_name(),
                                  'enabled': st.contains(Atspi.StateType.ENABLED),
                                  'checked': st.contains(Atspi.StateType.CHECKED)}))
            elif depth < 3:
                visit(c, depth + 1)
    if dock:
        visit(dock, 0)
    return found


def extent(name):
    node = next(n for n in children(dock_node()) if n.get_name() == name)
    return node.get_component_iface().get_extents(Atspi.CoordType.WINDOW).width


def popup_presence():
    # Magnification (D2): resting on an item grows it toward the configured maximum, its
    # neighbours making room; the reader's bounds follow what is drawn; leaving undoes it.
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        layer = docks()[0]
        outside = (1, max(49, (layer['y'] + layer['height']) // 2))
        pipe.write(f'move {outside[0]} {outside[1]}\n')
    until('the dock settled before popup checks', lambda: extent('kitty') == extent('Files'))
    rest = extent('kitty')
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        x, y = item_point('kitty')
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        # How far depends on the room the output leaves (a small logical output at scale 2
        # leaves little): it grows, and settles where the envelope allows.
        grown = until('kitty grows under the pointer', lambda: (e := extent('kitty')) > rest + 4 and e)
        time.sleep(.5)
        grown = extent('kitty')
        time.sleep(.3)
        shot(LOG / 'dock-magnified.png')
        layer = docks()[0]
        pipe.write(f'move {x} {layer["y"] - 300}\n')
        until('kitty back at rest', lambda: extent('kitty') == rest)
    result['magnification'] = {'rest': rest, 'grown': grown}
    # #1030: a modal menu filters the root's motion/leave; closing it must
    # reconcile the transport's actual pointer focus, without waiting for re-entry.
    result['popup_presence'] = {}
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        def magnified_menu():
            x, y = item_point('kitty')
            pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
            try:
                until('kitty magnifies before its menu', lambda: extent('kitty') > rest + 4)
            except RuntimeError:
                (LOG/'popup-reentry-failure.json').write_text(json.dumps({'point':[x,y], 'rest':rest, 'extent':extent('kitty'), 'layers':docks(), 'items':walk()},indent=2))
                shot(LOG/'popup-reentry-failure.png')
                raise
            time.sleep(.5)
            x, y = item_point('kitty')
            pipe.write(f'rclick {x} {y}\n')
            until('the magnified kitty menu opens', menu_rows)
            return x, y

        magnified_menu()
        # The menu is kitty's (VIEW.md §34): kitty is heard expanded, its rows under it.
        kitty = next(n for n in children(dock_node()) if n.get_name() == 'kitty')
        assert kitty.get_state_set().contains(Atspi.StateType.EXPANDED), 'kitty not expanded'
        assert any('menu item' in c.get_role_name() for c in children(kitty)), \
            'the menu rows are not under kitty'
        # (10,10) is the bar's System menu button, not background. Its new
        # grab correctly prevents dock re-entry and was the false #1040 failure.
        pipe.write(f'move {outside[0]} {outside[1]}\nclick {outside[0]} {outside[1]}\n')
        until('outside click dismisses the menu', lambda: not menu_rows())
        assert not menu_rows('Bar'), 'outside click opened another modal menu'
        until('outside dismissal restores resting bounds', lambda: extent('kitty') == rest)
        result['popup_presence']['outside'] = extent('kitty')
        shot(LOG / 'dock-menu-dismissed-outside.png')

        # Popup-local coordinates must not become root coordinates when its ID
        # is retired. Escape with the pointer still on a menu above the dock.
        magnified_menu()
        row = menu_rows()[0][0]
        r = row.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        layer = docks()[0]
        mx, my = layer['x'] + r.x + r.width // 2, layer['y'] + r.y + r.height // 2
        pipe.write(f'move {mx} {my}\nmove {mx + 1} {my}\n')
        time.sleep(.6)
        assert extent('kitty') > rest + 4, 'the dock shrank away from its open menu'
        # The hand goes on moving: what is on its way when the menu goes is in its coordinates.
        pipe.write('key 1\n')
        for n in range(200):
            pipe.write(f'move {mx + n % 5} {my + n % 3}\n')
            time.sleep(.002)
        until('Escape closes the menu under the pointer', lambda: not menu_rows())
        time.sleep(.6)
        assert extent('Files') == rest, 'a closed menu left its coordinates to the dock'
        until('popup focus is not stale root focus', lambda: extent('kitty') == rest)
        result['popup_presence']['popup_escape'] = extent('kitty')

        for how in ('click', 'escape'):
            x, y = magnified_menu()
            pipe.write(f'click {x} {y}\n' if how == 'click' else 'key 1\n')
            until(f'{how} dismisses the menu over the root', lambda: not menu_rows())
            time.sleep(.5)
            assert extent('kitty') > rest + 4, f'{how} shrank the dock under the pointer'
            result['popup_presence'][how] = extent('kitty')
            pipe.write('move 10 10\n')
            until('leaving still restores resting bounds', lambda: extent('kitty') == rest)


def item_point(name):
    """The middle of a dock item, in global logical pixels."""
    layer = docks()[0]
    node = next(n for n in children(dock_node()) if n.get_name() == name)
    r = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    return layer['x'] + r.x + r.width // 2, layer['y'] + r.y + r.height // 2


def shell1(method, args=None, quiet=True):
    """A Shell1 call on the private bus; None while nobody owns the name (quiet)."""
    try:
        reply = Gio.bus_get_sync(Gio.BusType.SESSION, None).call_sync(
            'org.nidara.Shell', '/org/nidara/Shell', 'org.nidara.Shell1', method, args,
            None, Gio.DBusCallFlags.NONE, 3000, None)
    except GLib.Error:
        if quiet:
            return None
        raise
    return reply.unpack()[0] if reply.n_children() == 1 else reply.unpack()


def start(name, argv, **env):
    out = (LOG / f'{name}.log').open('w')
    p = subprocess.Popen(argv, stdout=out, stderr=out, env={**os.environ, **env})
    procs.append(p)
    return p


def catalogue():
    """A small catalogue of real entries, so one odd system entry cannot stop the check."""
    data = RUN / 'apps'
    (data / 'applications').mkdir(parents=True)
    for name in ['kitty.desktop', 'org.gtk.Demo4.desktop', 'org.gnome.Nautilus.desktop',
                 'firefox.desktop', 'org.gnome.Zenity.desktop']:
        source = Path('/usr/share/applications') / name
        if source.exists():
            (data / 'applications' / name).write_bytes(source.read_bytes())
    if os.environ.get('NK_ICON_CHECK') == '1':
        from icon_check import catalogue as real_catalogue
        real_catalogue(data)
    if os.environ.get('NK_DOCK_DROP_CHECK') == '1':
        from drop_check import catalogue as drop_catalogue
        drop_catalogue(data)
    (data / 'applications' / 'mimeapps.list').write_text(
        '[Default Applications]\ninode/directory=org.gnome.Nautilus.desktop\n')
    (data / 'icons').symlink_to('/usr/share/icons')
    (data / 'pixmaps').symlink_to('/usr/share/pixmaps')
    return str(data)


def schemas():
    """This checkout's schemas over the installed ones: A1's dock layout keys may be newer
    than what is installed."""
    out = RUN / 'schemas'
    out.mkdir()
    # The enums too: without them every schema that names one (org.gnome.desktop.interface,
    # the icon theme's home) is dropped, and the service resolves icons with no theme.
    installed = Path('/usr/share/glib-2.0/schemas')
    for f in [*installed.glob('*.gschema.xml'), *installed.glob('*.enums.xml')]:
        if f.name != 'org.nidara.gschema.xml':
            (out / f.name).symlink_to(f)
    (out / 'org.nidara.gschema.xml').symlink_to(REPO / 'config/gsettings/org.nidara.gschema.xml')
    subprocess.run(['glib-compile-schemas', str(out)], check=True, timeout=30)
    return str(out)


def tree_of(node, depth):
    """A node's roles and names, `depth` levels down: what a failed check saw."""
    return {'role': node.get_role_name(), 'name': node.get_name(),
            'children': [tree_of(c, depth - 1) for c in children(node)] if depth else []}


def cc_edit(pipe, layer):
    """Edit mode (#1296 step 2b): its panel and its size menu are two views of one host, the
    menu lifted onto a layer of its own whose pointer the host routes to it. Edit and Done are
    clicked, a tile's Resize opens the menu, and a row of it is clicked on its layer."""
    def nodes():
        panel = next((n for n in children(dock_node('Bar'))
                      if n.get_name() == 'Control Center' and n.get_role_name() == 'panel'), None)
        return below(panel) if panel else []

    def below(node):
        # The tiles are in the grid's scroll pane, a size in the menu.
        return [n for c in children(node) for n in (c, *below(c))]

    def actions(n):
        a = n.get_action_iface()
        return [a.get_action_name(i) for i in range(a.get_n_actions())] if a else []

    def click(n):
        e = n.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        x, y = layer['x'] + e.x + e.width // 2, layer['y'] + e.y + e.height // 2
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)
        pipe.write(f'click {x} {y}\n')

    TOGGLE = ('Edit', 'Done', 'Editar', 'Hecho', 'Listo')

    def toggle():
        return next((n for n in nodes() if n.get_role_name() == 'button'
                     and n.get_name() in TOGGLE), None)

    def tiles():
        return [n for n in nodes() if 'Resize' in actions(n)]

    click(until('the Edit button', toggle))
    shown = until('edit mode, its tiles taking Resize', lambda: tiles())
    time.sleep(1.5)
    shot(LOG / 'cc-edit.png')
    before = {n.get_name() for n in nodes()}
    tile = shown[0]
    name = tile.get_name()
    size = tile.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    a = tile.get_action_iface()
    a.do_action(actions(tile).index('Resize'))

    def rows():
        return [n for n in nodes() if n.get_name() not in (*before, *TOGGLE)
                and n.get_role_name() == 'radio menu item']
    menu = until('the size menu', lambda: rows())
    time.sleep(1.5)
    shot(LOG / 'cc-edit-menu.png')
    states = lambda n: n.get_state_set()
    row = next((n for n in menu if states(n).contains(Atspi.StateType.ENABLED)
                and not states(n).contains(Atspi.StateType.CHECKED)), None)
    assert row is not None, [(n.get_name(), states(n).get_states()) for n in menu]
    chosen = row.get_name()
    click(row)

    def grown():
        t = next((n for n in tiles() if n.get_name() == name), None)
        if t is None:
            return False
        e = t.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        return (e.width, e.height) != (size.width, size.height) and (e.width, e.height)
    after = until('a row clicked on the menu\'s layer resizes the tile', grown)
    until('and the menu closes', lambda: not rows())
    click(until('Done', toggle))
    until('edit mode ends', lambda: not tiles())
    return {'tile': name, 'row': chosen, 'from': (size.width, size.height), 'to': after}


def apps_check():
    # Apps (launcher.rs): Shell1 opens the layer, a reader finds the search and the apps,
    # typing narrows them through Applications1's Search, Escape clears then closes, and
    # a second toggle closes an open layer.
    def apps_layers():
        return [l for l in ipc('layers').get('ok', {}).get('layers', []) if l.get('namespace') == 'nidara-apps']

    def apps_node():
        for app in children(Atspi.get_desktop(0)):
            try:
                app.set_cache_mask(Atspi.Cache.NONE)
                for node in children(app):
                    if node and node.get_name() == 'Apps':
                        return node
            except GLib.Error:
                continue
        return None

    def apps_shown():
        root = apps_node()
        if not root:
            return None
        # The apps' list (a scroll pane since the kit's Scroll speaks for itself), under the
        # root or inside the panel that holds it.
        level = children(root)
        for _ in range(3):
            lists = [c for c in level if c.get_role_name() in ('list', 'scroll pane')]
            if lists:
                return [c.get_name() for c in children(lists[0])]
            level = [g for c in level for g in children(c)]
        return None

    shell1('ToggleSurface', GLib.Variant('(sb)', ('app-grid', True)), quiet=False)
    until('the Apps layer', apps_layers)
    assert shell1('GetState')[1] == [('app-grid', True), ('nc', False)], shell1('GetState')
    try:
        every = until('Apps in AT-SPI', lambda: (a := apps_shown()) and len(a) >= 3 and a)
    except RuntimeError:
        shot(LOG / 'apps-failed.png')
        root = apps_node()
        (LOG / 'apps-failed.json').write_text(json.dumps({
            'root': root is not None,
            'tree': tree_of(root, 4) if root else None,
            'apps': [a.get_name() for a in children(Atspi.get_desktop(0))]}, indent=2))
        raise
    assert every == sorted(every, key=str.lower), every
    time.sleep(2)  # icons and glass (software Hyalo)
    shot(LOG / 'apps.png')
    # The pointer reaches the panel through the surface's host: a press and release outside
    # the panel close Apps.
    layer = apps_layers()[0]
    corner = (layer['x'] + 12, layer['y'] + layer['height'] - 12)
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        pipe.write(f'move {corner[0]} {corner[1]}\nmove {corner[0] + 1} {corner[1]}\n')
        time.sleep(.3)
        pipe.write(f'click {corner[0]} {corner[1]}\n')
        until('a click outside the panel closes Apps', lambda: not apps_layers())
    shell1('ToggleSurface', GLib.Variant('(sb)', ('app-grid', True)), quiet=False)
    until('Apps open again for the keys', lambda: (a := apps_shown()) and len(a) >= 3)

    def apps_active():
        root = apps_node()
        if not root:
            return False
        root.clear_cache()
        return root.get_state_set().contains(Atspi.StateType.ACTIVE)

    def search_control(name):
        root = apps_node()
        level = [root] if root else []
        while level:
            next_level = []
            for node in level:
                if node.get_name() == name:
                    return node
                if node.get_role_name() not in ('list', 'scroll pane'):
                    next_level.extend(children(node))
            level = next_level
        return None

    def query_is(value):
        entry = search_control('Search')
        return (entry and entry.get_state_set().contains(Atspi.StateType.FOCUSED)
                and Atspi.Text.get_text(entry.get_text_iface(), 0, -1) == value)

    # Hyalo gives the layer the keyboard once it is mapped, a beat after the reader sees
    # it (software Hyalo: ~200 ms); keys sent before then reach whatever had it.
    until('Apps has the keyboard', apps_active)
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        for code in (37, 23, 20):  # k i t
            pipe.write(f'key {code}\n')
        # A list read mid-update carries rows without their names yet: wait for a settled one.
        narrowed = until('typing narrows Apps',
                         lambda: (a := apps_shown()) and len(a) < len(every) and all(a) and a)
        assert narrowed[0] == 'kitty', narrowed
        time.sleep(1.5)  # software Hyalo draws the answer late
        shot(LOG / 'apps-search.png')
        # Exercise the layer's real data device and the search's lifted clear button.
        # Both the reader's field and the app model (the list) must change.
        def ctrl(code):
            pipe.write(f'keydown 29\nkey {code}\nkeyup 29\n')

        until('focused Apps query', lambda: query_is('kit'))
        ctrl(30)  # A
        until('Apps query selected', lambda: (n := search_control('Search')) and
              Atspi.Text.get_n_selections(n.get_text_iface()) == 1)
        ctrl(45)  # X
        until('Cut clears Apps', lambda: query_is('') and apps_shown() == every)
        ctrl(47)  # V
        until('Paste restores the cut query', lambda: query_is('kit') and apps_shown() == narrowed)
        clear = until('Apps clear button', lambda: search_control('Clear search'))
        rect = clear.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        layer = apps_layers()[0]
        x, y = layer['x'] + rect.x + rect.width // 2, layer['y'] + rect.y + rect.height // 2
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\nclick {x} {y}\n')
        until('clear returns focus to Apps search', lambda: query_is('') and apps_shown() == every)
        pipe.write('key 37\nkey 23\nkey 20\n')
        until('typing after clear filters again', lambda: query_is('kit') and apps_shown() == narrowed)
        pipe.write('key 1\n')  # Escape: clears the search
        until('Escape clears the search', lambda: apps_shown() == every)
        pipe.write('key 1\n')  # Escape again: closes
        until('Escape closes Apps', lambda: not apps_layers())
    shell1('ToggleSurface', GLib.Variant('(sb)', ('app-grid', True)), quiet=False)
    until('Apps again', apps_layers)
    shell1('ToggleSurface', GLib.Variant('(sb)', ('app-grid', True)), quiet=False)
    until('a second toggle closes Apps', lambda: not apps_layers())
    until('Shell1 says Apps closed', lambda: shell1('GetState')[1] == [('app-grid', False), ('nc', False)])
    result['apps'] = {'listed': every, 'kit': narrowed}


def section_drags():
    """Focused #1026 check: real pointer drags, native layout readback, AT-SPI order."""
    gsettings('magnification', 'false')
    time.sleep(.8)
    def order():
        nodes = walk() or []
        assert all(a['role'] != 'slider' or b['role'] != 'slider'
                   for a, b in zip(nodes, nodes[1:])), nodes
        assert not nodes or (nodes[0]['role'] != 'slider' and nodes[-1]['role'] != 'slider'), nodes
        assert sum(n['role'] == 'slider' for n in nodes) <= 2, nodes
        return nodes
    def layout():
        raw = subprocess.run(['gsettings', 'get', 'org.nidara.dock', 'layout'],
                             capture_output=True, text=True, check=True, timeout=5).stdout.strip()
        return raw
    def drag(name, target, expected_lines):
        x,y = item_point(name)
        with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
            pipe.write(f'move {x} {y}\nmove {x+1} {y}\n')
            time.sleep(.2)
            pipe.write(f'press {x} {y} 272\n')
            time.sleep(.65)
            tx,ty = target()
            for n in range(1, 31):
                pipe.write(f'move {x+(tx-x)*n/30} {y+(ty-y)*n/30}\n')
                time.sleep(.025)
                order()
            time.sleep(.7)
            nodes = order()
            assert sum(n['role']=='slider' for n in nodes)==expected_lines, nodes
            shot(LOG / f'sections-preview-{name}.png')
            pipe.write('release 272\n')
        time.sleep(.8)
        order()
    initial = layout()
    nodes = until('the running demo is accessible', lambda: (v:=order()) and any(n['name']=='GTK Demo' for n in v) and v)
    assert sum(n['role']=='slider' for n in nodes)==2, nodes
    first = next(n['name'] for n in nodes if n['role']=='button')
    # The lone running app enters pins: its empty running group loses its boundary,
    # including while the picked icon is still in the air.
    drag('GTK Demo', lambda: item_point(first), 1)
    until('demo is pinned', lambda: 'org.gtk.Demo4.desktop' in layout())
    assert sum(n['role']=='slider' for n in order())==1
    # A real running group is needed as the unpin destination. The second client
    # uses the existing twins fixture, giving a group with stable readback.
    before_twins = {n['name'] for n in order()}
    twin = RUN / 'sections-twins.py'
    twin.write_text(TWINS)
    start('sections-twins', ['python', str(twin)], GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
    running_name = until('the second running group', lambda: next((n['name'] for n in order() if n['role']=='button' and n['name'] not in before_twins), None))
    drag('GTK Demo', lambda: item_point(running_name), 2)
    until('demo is unpinned but still running', lambda: 'org.gtk.Demo4.desktop' not in layout())
    assert any(n['name']=='GTK Demo' for n in order()), order()
    # A pinned app without windows disappears when dropped among running apps.
    drag('kitty', lambda: item_point(running_name), 2)
    until('kitty unpinned', lambda: 'kitty.desktop' not in layout())
    until('kitty disappears', lambda: not any(n['name']=='kitty' for n in order()))
    shot(LOG / 'sections-unpinned.png')
    report={'initial':initial,'final':layout(),'items':order(),'windows':ipc('windows')}
    (LOG / 'sections.json').write_text(json.dumps(report, indent=2))
    print('PASS #1026: lone-running pin preview; live and non-running unpin; no adjacent/end separators', flush=True)


try:
    os.environ['GSETTINGS_SCHEMA_DIR'] = schemas()
    prompt_cc_only = (os.environ.get('NK_SESSION_PROMPTS_ONLY') == '1' and
                      os.environ.get('NK_SESSION_PROMPT_CC') == '1')
    accessibility()
    if os.environ.get('NK_ICON_CHECK') == '1':
        from icon_check import setup
        setup(RUN)
    if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
        from cc_check import setup
        setup(RUN)
    # The dock menu writes its preferences through Config1; an unidentified development
    # binary is External there, so the private session grants the consent gates.
    subprocess.run(['gsettings', 'set', 'org.nidara.ai', 'allow-computer-control', 'true'], check=True, timeout=5)
    subprocess.run(['gsettings', 'set', 'org.nidara.ai', 'allow-config-write', 'true'], check=True, timeout=5)
    # With the bar, its widgets' services too: Power1 read-only (it only reads this
    # machine's UPower), Network1 the stand-in above.
    readers = ['--power-read-only', '--tray'] if os.environ.get('NK_SHELL_BAR') == '1' else []
    if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
        readers.append('--media')
    start('sessiond', [SESSIOND, '--applications', '--config', *readers], XDG_DATA_DIRS=catalogue())
    def snapshot():
        r = subprocess.run(['busctl', '--user', '--json=short', 'call', 'org.nidara.Applications',
                            '/org/nidara/Applications', 'org.nidara.Applications1', 'GetSnapshot'],
                           capture_output=True, text=True, timeout=10)
        return r.returncode == 0 and r.stdout
    (LOG / 'snapshot.json').write_text(until('Applications1 answering', snapshot))
    result = {}
    # The Trash's art comes from the icon theme (GetTrashIcon), both looks.
    epoch = json.loads((LOG / 'snapshot.json').read_text())['data'][0]
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    result['trash_art'] = {}
    for full in (False, True):
        try:
            _, w, h, px = bus.call_sync(
                'org.nidara.Applications', '/org/nidara/Applications', 'org.nidara.Applications1',
                'GetTrashIcon', GLib.Variant('(tbud)', (epoch, full, 64, 1.0)),
                GLib.VariantType('(suuay)'), Gio.DBusCallFlags.NONE, 5000, None).unpack()
            result['trash_art']['full' if full else 'empty'] = f'{w}x{h}'
        except GLib.Error as e:
            result['trash_art']['full' if full else 'empty'] = e.message
    assert result['trash_art'] == {'empty': '64x64', 'full': '64x64'}, result['trash_art']
    # NK_SHELL_BAR=1 (check-bar-headless.sh): the bar too (bar.rs, B1), along the top.
    with_bar = os.environ.get('NK_SHELL_BAR') == '1'
    shell = start('shell', [SHELL, '--bar'] if with_bar else [SHELL],
                  **({'WAYLAND_DEBUG': 'client'} if os.environ.get('NK_DOCK_DROP_CHECK') == '1' or os.environ.get('NK_DOCK_POINTER_TRACE') == '1' else {}))
    first = until('a dock layer', docks)
    if with_bar:
        bars = until('a bar layer', lambda: [l for l in ipc('layers').get('ok', {}).get('layers', [])
                                             if l.get('namespace') == 'nidara-bar' and l.get('width', 0) > 0 and l.get('height', 0) > 0])
        assert bars[0]['y'] == 0 and bars[0]['height'] == 48, bars
        if not prompt_cc_only:
            time.sleep(1.5)  # the glass and the text (software Hyalo)
            shot(LOG / 'bar.png')
        result['bar'] = {'layer': bars}
    # Shell1 (crates/nidara-shell-ipc): this process owns the name, says what it can do,
    # and refuses what it cannot rather than doing nothing.
    until('Shell1 answering', lambda: shell1('GetState') is not None)
    if os.environ.get('NK_SESSION_PROMPTS_ONLY') == '1':
        from cc_check import run_prompts
        run_prompts(globals())
        raise SystemExit(0)
    if os.environ.get('NK_ICON_CHECK') == '1':
        from icon_check import run as icon_check
        icon_check(globals())
        raise SystemExit(0)
    if os.environ.get('NK_APPS_ONLY') == '1':
        # A cold dock can publish an empty frame before its strip is laid out.
        # Give it a pointer turn, then leave before opening the launcher.
        d = docks()[0]
        with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
            pipe.write(f"move {d['x'] + d['width'] // 2} {d['y'] + d['height'] - 35}\n")
            pipe.write('move 10 150\n')
        until('the dock ready', lambda: (items := walk()) and any(i['name'] == 'kitty' for i in items))
        apps_check()
        (LOG / 'layers.json').write_text(json.dumps(result, indent=2))
        print('PASS Apps: listed, search, Cut, Paste, clear and refocus, Escape, outside click, toggle', flush=True)
        raise SystemExit(0)
    if os.environ.get('NK_DOCK_POPUP_ONLY') == '1':
        until('the dock ready for popup checks', lambda: (items := walk()) and any(i['name'] == 'kitty' for i in items))
        popup_presence()
        (LOG/'popup-presence.json').write_text(json.dumps(result,indent=2))
        print('PASS popup presence and re-entry',flush=True)
        raise SystemExit(0)
    if os.environ.get('NK_DOCK_DROP_CHECK') == '1':
        from drop_check import run as drop_check
        drop_check(globals())
        raise SystemExit(0)
    state = shell1('GetState')
    assert state == (False, [('app-grid', False), ('nc', False)], ''), state
    for surface, error in [('bar', 'Unavailable'), ('Dock', 'Invalid')]:
        try:
            shell1('FocusSurface', GLib.Variant('(s)', (surface,)), quiet=False)
            raise AssertionError(f'FocusSurface({surface}) was accepted')
        except GLib.Error as e:
            assert f'org.nidara.Shell1.Error.{error}' in e.message, e.message
    result['shell1'] = {'state': list(state), 'refusals': 'bar Unavailable, Dock Invalid'}
    if with_bar:
        # The bar's tree (bar.rs): its items in the order drawn; the mark opens the system
        # menu, whose ending rows ask first; the island waits for the overview (disabled).
        bar = until('the bar in the reader', lambda: dock_node('Bar'))
        heard = [(n.get_role_name(), n.get_name()) for n in children(bar)]
        assert [h[1] for h in heard][:1] == ['System menu'], heard
        assert ('button', 'Desktops') in heard, heard
        result['bar']['atspi'] = heard
        layer = bars[0]

        def bar_point(name):
            node = next(n for n in children(dock_node('Bar')) if n.get_name() == name)
            e = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
            return layer['x'] + e.x + e.width // 2, layer['y'] + e.y + e.height // 2

        with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
            x, y = bar_point('System menu')
            pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
            time.sleep(.3)
            pipe.write(f'click {x} {y}\n')
            rows = until('the system menu', lambda: (r := menu_rows('Bar')) and r)
            shot(LOG / 'bar-menu.png')
            names = [r['name'] for _, r in rows]
            assert any(n in ('Bloquear pantalla', 'Lock Screen', 'Lock screen') for n in names), names
            result['bar']['menu'] = names
            ending = next(n for n, r in rows if r['name'] in ('Cerrar sesión…', 'Log Out…', 'Log out…',
                                                              'Cerrar sesión', 'Log Out', 'Log out'))
            ending.get_action_iface().do_action(0)
            # The ending row asks in a system alert, a parentless window of its own (#1185:
            # a dialog is always a window), not in rows on the bar; the menu goes.
            from cc_check import prompt_button, prompt_nodes, prompt_window
            ctx = globals()
            title = 'Log out?'
            until('the confirmation window', lambda: prompt_window(ctx, title))
            until('the menu closes for it', lambda: not menu_rows('Bar'))
            alert = until('the confirmation in the reader', lambda: dock_node(title))
            assert alert.get_role() == Atspi.Role.ALERT, alert.get_role_name()
            # A reader tree read while it fills in has nodes without their actions yet.
            cancel = until('its Cancel', lambda: (b := prompt_button(ctx, title, 'Cancel'))
                           and b.get_action_iface() is not None and b)
            assert prompt_button(ctx, title, 'Log out'), [n.get_name() for n in prompt_nodes(ctx, title)]
            time.sleep(1.5)  # software Hyalo draws the window late
            shot(LOG / 'bar-confirm.png')
            result['bar']['confirm'] = [n.get_name() for n in prompt_nodes(ctx, title)
                                        if n.get_role_name() == 'button']
            assert cancel.get_action_iface().do_action(0)
            until('the confirmation closes', lambda: prompt_window(ctx, title) is None
                  and dock_node(title) is None)
            time.sleep(.5)  # an accepted answer would run the command now
            log = (LOG / 'shell.log').read_text()
            assert 'uwsm' not in log and 'system menu: Logout' not in log, 'Cancel logged out'
        island = next(n for n in children(dock_node('Bar')) if n.get_name() == 'Desktops')
        assert island.get_state_set().contains(Atspi.StateType.ENABLED), 'the island opens the overview'
        result['bar']['island'] = 'opens the overview'
        # The widgets (status.rs): Wi-Fi only with an adapter, the battery only with one;
        # focus only while Do Not Disturb is on, and its click turns it off.
        def bar_names():
            return [n.get_name() for n in children(dock_node('Bar'))]
        signal = RUN / 'wifi-strength'
        signal.write_text('90')
        start('network', ['python3', '-I', '-c', NETWORK, str(signal)])
        has_wifi = True
        has_battery = any(Path(p, 'type').read_text().strip() == 'Battery'
                          for p in Path('/sys/class/power_supply').glob('*'))
        until('the widgets this machine has', lambda: (('Wi-Fi' in bar_names()) == has_wifi
                                                       and ('Battery' in bar_names()) == has_battery))
        assert 'Do Not Disturb' not in bar_names(), bar_names()
        subprocess.run(['gsettings', 'set', 'org.nidara.notifications', 'do-not-disturb', 'true'],
                       check=True, timeout=5)
        until('focus while Do Not Disturb is on', lambda: 'Do Not Disturb' in bar_names())
        time.sleep(1.5)  # software Hyalo draws the answer late
        shot(LOG / 'bar-widgets.png')
        result['bar']['widgets'] = [(n.get_name(), n.get_description()) for n in children(dock_node('Bar'))]

        def wifi_said():
            return next((n.get_description() for n in children(dock_node('Bar')) if n.get_name() == 'Wi-Fi'), None)
        assert wifi_said() == 'Connected, signal 3 of 3', wifi_said()
        signal.write_text('40')
        until('the Wi-Fi icon follows Updated', lambda: wifi_said() == 'Connected, signal 1 of 3')
        time.sleep(1.5)  # software Hyalo draws the answer late
        shot(LOG / 'bar-wifi-weak.png')
        focus = next(n for n in children(dock_node('Bar')) if n.get_name() == 'Do Not Disturb')
        focus.get_action_iface().do_action(0)
        until('its click turns it off', lambda: 'Do Not Disturb' not in bar_names())
        # The shell sees its own write at once; the keyfile another process reads is
        # written a moment later (GSettings' keyfile backend delays it).
        until('and the setting is stored off', lambda: subprocess.run(
            ['gsettings', 'get', 'org.nidara.notifications', 'do-not-disturb'],
            capture_output=True, text=True, timeout=5).stdout.strip() == 'false')
        # The tray (tray.rs): an app's item, its icon from its own theme path; a click asks
        # the app (no window of its process); a right click opens its menu, a submenu in
        # its place, a row clicked through dbusmenu.
        calls = RUN / 'tray-calls'
        icons = RUN / 'tray-icons'
        icons.mkdir()
        (icons / 'check-tray.svg').write_text(
            '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">'
            '<circle cx="8" cy="8" r="7" fill="#ff9500"/></svg>')
        start('tray-item', ['python3', '-I', '-c', TRAY_ITEM, str(calls), str(icons)])

        def tray_calls():
            return [json.loads(l) for l in calls.read_text().splitlines()] if calls.exists() else []
        until('the tray item in the bar', lambda: 'Check item' in bar_names())
        time.sleep(1.5)  # software Hyalo draws the answer late
        shot(LOG / 'bar-tray.png')
        node = next(n for n in children(dock_node('Bar')) if n.get_name() == 'Check item')
        node.get_action_iface().do_action(0)
        until('a click asks the app', lambda: any(c[0] == 'Activate' for c in tray_calls()))
        with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
            x, y = bar_point('Check item')
            pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
            time.sleep(.3)
            pipe.write(f'rclick {x} {y}\n')
            rows = until('the item\'s menu', lambda: (r := menu_rows('Bar')) and r)
            time.sleep(1.5)
            shot(LOG / 'bar-tray-menu.png')
            heard = [r for _, r in rows]
            assert [r['name'] for r in heard] == ['Open window', 'More  ›', 'Muted'], heard
            assert heard[2]['checked'], heard
            more = next(n for n, r in rows if r['name'] == 'More  ›')
            more.get_action_iface().do_action(0)
            inner = until('the submenu in its place', lambda: (r := menu_rows('Bar'))
                          and [x['name'] for _, x in r] == ['Inner'] and r)
            inner[0][0].get_action_iface().do_action(0)
            until('the row clicked through dbusmenu', lambda: ['Event', 10, 'clicked'] in tray_calls())
            until('and the menu closed', lambda: not menu_rows('Bar'))
        result['bar']['tray'] = {'menu': [r['name'] for r in heard],
                                 'calls': [c[0] for c in tray_calls() if c[0] != 'registered']}
        # The Control Center (cc.rs, B2.1): its button opens it on the bar's own surface,
        # which grows to the output; its tiles are the TS grid's; a toggle tile toggles; a
        # click outside the panel closes it and the surface goes back to its strip.
        def bar_layer():
            return next(l for l in ipc('layers').get('ok', {}).get('layers', [])
                        if l.get('namespace') == 'nidara-bar')

        def cc_tiles():
            panel = next((n for n in children(dock_node('Bar'))
                          if n.get_name() == 'Control Center' and n.get_role_name() == 'panel'), None)
            if not panel:
                return {}
            # A name said twice is the control, not the words beside it.
            said = {}
            for n in descend(panel):
                if n.get_name() not in said or n.get_action_iface():
                    said[n.get_name()] = n
            return said

        with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
            x, y = bar_point('Control Center')
            pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
            time.sleep(.3)
            pipe.write(f'click {x} {y}\n')
            tiles = until('the Control Center', lambda: cc_tiles())
            grown = until('the surface grows for the panel', lambda: (l := bar_layer())['height'] > 48 and l)
            time.sleep(1.5)  # software Hyalo draws the glass late
            # It grows only down to the panel and its shadow's room (#1296 step 2c): the focus
            # grab closes it on a click outside, so the windows below keep the rest.
            cc_panel = next(n for n in children(dock_node('Bar'))
                            if n.get_name() == 'Control Center' and n.get_role_name() == 'panel')
            e = cc_panel.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
            grown = bar_layer()
            assert e.y + e.height < grown['height'] <= e.y + e.height + 49, (e.y, e.height, grown)
            shot(LOG / 'cc.png')
            names = sorted(tiles)
            for wanted in [('Focus', 'Enfoque'), ('Appearance', 'Apariencia'), ('Screenshot', 'Captura')]:
                assert any(w in names for w in wanted), (wanted, names)
            assert 'Wi-Fi · Details' in names, names
            focus = next(n for k, n in tiles.items() if k in ('Focus', 'Enfoque'))
            assert not focus.get_state_set().contains(Atspi.StateType.CHECKED), 'focus already on'
            focus.get_action_iface().do_action(0)

            def dnd():
                return subprocess.run(['gsettings', 'get', 'org.nidara.notifications', 'do-not-disturb'],
                                      capture_output=True, text=True, timeout=5).stdout.strip()
            until('the Focus tile turns Do Not Disturb on', lambda: dnd() == 'true')
            until('and the tile says so', lambda: any(
                n.get_state_set().contains(Atspi.StateType.CHECKED)
                for k, n in cc_tiles().items() if k in ('Focus', 'Enfoque')))
            time.sleep(1.5)
            shot(LOG / 'cc-focus-on.png')
            subprocess.run(['gsettings', 'set', 'org.nidara.notifications', 'do-not-disturb', 'false'],
                           check=True, timeout=5)
            if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
                from cc_check import run as cc_check
                cc_check(globals())
            if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
                result['bar']['cc_edit'] = cc_edit(pipe, layer)
            # Outside the panel and the bar's glass: it closes.
            pipe.write(f'click {layer["x"] + 40} {layer["y"] + grown["height"] - 40}\n')
            until('a click outside closes it', lambda: not cc_tiles() and bar_layer()['height'] == 48)
            if os.environ.get('NK_CC_DETAILS_CHECK') == '1':
                # The Wi-Fi capsule opens a panel of its own (#1305): its page's rows, under
                # the capsule, with no way back to a centre that never opened.
                def own_panel(name):
                    return next((n for n in children(dock_node('Bar'))
                                 if n.get_name() == name and n.get_role_name() == 'panel'), None)
                x, y = bar_point('Wi-Fi')
                pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
                time.sleep(.3)
                pipe.write(f'click {x} {y}\n')
                panel = until('the Wi-Fi capsule\'s own panel', lambda: own_panel('Wi-Fi'))
                def join(verb, network):
                    # A network's button, described by the network it joins or leaves.
                    return next((n for n in descend(own_panel('Wi-Fi') or panel)
                                 if n.get_name() == verb and n.get_description() == network), None)
                rows = [n.get_name() for n in descend(panel)]
                assert any('Secure test' in r for r in rows), rows
                if not join('Connect', 'Home'):
                    others = next(n for n in descend(panel)
                                  if n.get_name() == 'Other Networks' and n.get_action_iface())
                    assert others.get_action_iface().do_action(0)
                assert not any(r == 'Back' or r.endswith(' · Back') for r in rows), rows
                assert not cc_tiles(), 'the Control Center stays closed'
                time.sleep(1.5)
                shot(LOG / 'bar-wifi.png')
                # On a layer of its own: the bar's surface stays its strip and its shadow's
                # room, and the panel still takes its pointer — a press on a network asks to
                # connect to it.
                assert bar_layer()['height'] <= 96, bar_layer()
                from cc_check import network_actions
                home = until('the other networks unfold', lambda: join('Connect', 'Home'))
                time.sleep(.5)
                e = home.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
                hx, hy = layer['x'] + e.x + e.width // 2, layer['y'] + e.y + e.height // 2
                pipe.write(f'move {hx} {hy}\nmove {hx + 1} {hy}\n')
                time.sleep(.3)
                pipe.write(f'click {hx} {hy}\n')
                until('a press on the panel reaches it', lambda: any(
                    m.startswith('Connect') and '/ap/1' in json.dumps(a) for m, a in network_actions(LOG)))
                until('the panel says it is connected', lambda: join('Disconnect', 'Home'))
                time.sleep(1.5)
                shot(LOG / 'bar-wifi-home.png')
                pipe.write(f'click {x} {y}\n')
                until('its capsule closes it', lambda: own_panel('Wi-Fi') is None)
                result['bar']['wifi_panel'] = rows
        result['bar']['cc'] = {'tiles': names, 'grown': grown['height']}
        if os.environ.get('NK_CC_ONLY') == '1':
            raise SystemExit(0)
    # Software Hyalo cannot take a GL client's dmabufs here (it crashes); draw on the CPU.
    start('client', ['gtk4-demo'], GDK_BACKEND='wayland', GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
    until('a client window', lambda: ipc('windows').get('ok', {}).get('windows'))
    time.sleep(1.5)  # icons, the running dot and the glass settle
    result['first'] = first
    if os.environ.get('NK_DOCK_SECTIONS_ONLY') == '1':
        section_drags()
        raise SystemExit(0)
    for position in ['bottom', 'left', 'right']:
        gsettings('position', position)
        time.sleep(1.0)
        result[position] = docks()
        shot(LOG / f'dock-{position}.png')
    gsettings('position', 'bottom')
    gsettings('icon-size', '48')
    time.sleep(1.0)
    result['icon48'] = docks()
    shot(LOG / 'dock-48.png')
    # Keyboard (DOCK.md §7): focus:dock over Shell1 — through the real CLI when one is
    # given (NK_IPC_BIN, built from session/), else straight on the bus — Right, Escape.
    gsettings('icon-size', '64')
    time.sleep(1.0)
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        if os.environ.get('NK_IPC_BIN'):
            r = subprocess.run([os.environ['NK_IPC_BIN'], '--session=rust', 'focusDock'],
                               capture_output=True, text=True, timeout=10)
            assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
            result['shell1']['cli'] = 'nidara-ipc --session=rust focusDock'
        else:
            shell1('FocusSurface', GLib.Variant('(s)', ('dock',)), quiet=False)
        until('the dock takes the keyboard', lambda: 'takes the keyboard' in (LOG / 'shell.log').read_text())
        time.sleep(.5)
        pipe.write('key 106\n')  # Right: the ring moves to kitty
        until('Right moves the focus to kitty', lambda: any(
            i['focused'] and i['name'] == 'kitty' for i in (walk() or [])))
        shot(LOG / 'dock-keyboard.png')
        pipe.write('key 1\n')  # Escape
        until('the dock lets the keyboard go', lambda: 'lets the keyboard go' in (LOG / 'shell.log').read_text())
        # The keyboard goes back to the window: a key now reaches the client, not the dock.
    result['keyboard'] = {'took': True, 'escape_released': True}
    # The screen reader's view: one button per item, the app's window running, and Activate
    # on the running app asks Hyalo to focus its window (as a click does).
    items = until('the dock in AT-SPI', lambda: (w := walk()) and len(w) >= 6 and w)
    result['atspi'] = items
    names = [i['name'] for i in items if i['role'] in ('push button', 'button')]
    assert names[:2] == ['Files', 'kitty'] and names[-1] == 'Trash', items
    assert any(i['description'] == 'running' for i in items), items
    # The Trash says whether it holds anything (or that it cannot tell), never nothing.
    trash = next(i for i in items if i['name'] == 'Trash')
    assert trash['description'].split(',')[0] in ('empty', 'empty in the home folder'), trash
    # Filling it (the check's own file, into the private session's Trash) is seen and said.
    junk = RUN / 'junk.txt'
    junk.write_text('x')
    subprocess.run(['gio', 'trash', str(junk)], check=True, timeout=10)
    until('the Trash says it holds items', lambda: any(
        i['name'] == 'Trash' and i['description'].startswith('contains items')
        for i in (walk() or [])))
    shot(LOG / 'dock-trash-full.png')
    result['trash'] = 'empty, then contains items'
    # Unity (D2, DOCK.md §6): a count, a progress and urgency reach kitty's slot through
    # Applications1, painted and said; the sender's exit takes them all away.
    def kitty():
        return next((i['description'] for i in (walk() or []) if i['name'] == 'kitty'), '')
    unity = start('unity', ['python3', '-I', '-c', UNITY, 'kitty.desktop'])
    until('kitty says its count, progress and attention', lambda: all(
        w in kitty() for w in ('3 pending', '50% done', 'wants attention')))
    time.sleep(.5)  # a lift of the bounce, mid-way
    shot(LOG / 'dock-unity-bounce.png')
    time.sleep(3)  # the bounce is over: the still mark stays
    shot(LOG / 'dock-unity.png')
    result['unity'] = {'said': kitty()}
    unity.terminate()
    unity.wait(timeout=5)
    until('the sender gone, nothing stale stays', lambda: 'pending' not in kitty()
          and 'attention' not in kitty())
    result['unity']['after_exit'] = kitty()
    # Tooltip (D2): resting on an item names it beside the dock after the dwell; it takes
    # no input (no grab), so the dock's own walk and clicks are unchanged under it.
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        x, y = item_point('kitty')
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(1.2)
        shot(LOG / 'dock-tooltip.png')
        bx, by = item_point('Trash')
        pipe.write(f'move {bx} {by}\n')
        time.sleep(.4)  # warm: the next item at once
        shot(LOG / 'dock-tooltip-next.png')
        pipe.write(f'move {bx} {by - 200}\n')
    result['tooltip'] = 'shown, see dock-tooltip.png'
    popup_presence()
    # Auto-hide (D2): on, the dock slides out past the screen edge once the pointer is
    # away; the pointer at that edge, along the dock, brings it back; away again, it hides
    # after the delay; off, it stays.
    placed = docks()[0]
    edge = placed['y'] + placed['height'] + 4  # the screen gap below the surface
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        gsettings('hide-delay', '300')
        gsettings('auto-hide', 'true')
        out = until('the dock slides out', lambda: (d := docks()[0])['y'] >= placed['y'] + 40 and d)
        time.sleep(.6)  # settled
        out = docks()[0]
        assert out['y'] + out['height'] > edge, (placed, out)
        shot(LOG / 'dock-hidden.png')
        mid = placed['x'] + placed['width'] // 2
        pipe.write(f'move {mid} {edge - 1}\nmove {mid + 1} {edge - 1}\n')
        until('the screen edge brings it back', lambda: docks()[0]['y'] == placed['y'])
        time.sleep(.4)
        shot(LOG / 'dock-revealed.png')
        pipe.write(f'move {mid} {placed["y"] - 300}\n')
        until('it hides again after the delay', lambda: docks()[0]['y'] == out['y'])
        gsettings('auto-hide', 'false')
        gsettings('hide-delay', '500')
        until('off: the dock stays', lambda: docks()[0]['y'] == placed['y'])
    result['auto_hide'] = {'rest_y': placed['y'], 'out_y': out['y']}
    # Resize (D2): a separator is the size adjuster. Dragged away from the edge it grows
    # the icons through Config1, which the dock then shows; another button mid-drag puts
    # back the size it started from; a reader sets it through its Value.
    def icon_size():
        return subprocess.run(['gsettings', 'get', 'org.nidara.dock', 'icon-size'],
                              capture_output=True, text=True, timeout=5).stdout.strip()

    def adjuster():
        return next(n for n in children(dock_node()) if n.get_role_name() == 'slider')
    assert icon_size() == '64', icon_size()
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        assert adjuster().get_name() == 'Icon size', adjuster().get_name()
        x, y = item_point(adjuster().get_name())
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)
        pipe.write(f'press {x} {y} 272\n')
        for dy in range(2, 18, 2):
            pipe.write(f'move {x} {y - dy}\n')
            time.sleep(.05)
        pipe.write('release 272\n')
        until('the drag grows the icons to 80', lambda: icon_size() == '80')
        until('the dock shows 80', lambda: adjuster().get_value_iface().get_current_value() == 80)
        shot(LOG / 'dock-resized.png')
        pipe.write(f'move {x} {y - 300}\n')
        time.sleep(.8)  # at rest
        x, y = item_point(adjuster().get_name())
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)
        pipe.write(f'press {x} {y} 272\n')
        for dy in range(4, 24, 4):
            pipe.write(f'move {x} {y + dy}\n')
            time.sleep(.05)
        until('the drag shrinks the icons', lambda: int(icon_size()) < 80)
        pipe.write(f'press {x} {y + 20} 273\nrelease 273\nrelease 272\n')
        until('cancel puts back 80', lambda: icon_size() == '80')
        pipe.write(f'move {x} {y - 300}\n')
    adjuster().get_value_iface().set_current_value(56)
    until('a reader sets 56', lambda: icon_size() == '56')
    adjuster().get_value_iface().set_current_value(64)
    until('and back to 64', lambda: icon_size() == '64')
    result['resize'] = {'dragged': 80, 'cancelled_to': 80, 'reader': 56}
    # The Dock page of the native Settings (D2): every preference row is there, a row that
    # only matters with another one on is insensitive until it is, and a switch on the
    # page writes through Config1 to the dock.
    if os.environ.get('NK_SETTINGS_BIN'):
        strings = {}
        for locale in ('en', 'es'):
            path = Path(os.environ['NK_SETTINGS_DATA']) / 'i18n' / f'{locale}.json'
            if path.exists():
                for k, v in json.loads(path.read_text()).items():
                    strings.setdefault(k, set()).add(v)

        def names(key):
            return strings.get(key, set())

        def settings_nodes():
            found = []

            def visit(node, depth):
                for c in children(node):
                    if c is None:
                        continue
                    found.append(c)
                    if depth < 40:
                        visit(c, depth + 1)
            for app in children(Atspi.get_desktop(0)):
                if app and app.get_name() not in ('nidara-shell',):
                    app.set_cache_mask(Atspi.Cache.NONE)
                    visit(app, 0)
            return found

        def row(key, role=None):
            return next((n for n in settings_nodes() if n.get_name() in names(key)
                         and (role is None or n.get_role_name() == role)), None)
        start('portal', ['python3', '-I', '-c', PORTAL])
        until('the portal stand-in', lambda: Gio.bus_get_sync(Gio.BusType.SESSION, None).call_sync(
            'org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'NameHasOwner',
            GLib.Variant('(s)', ('org.freedesktop.portal.Desktop',)), None,
            Gio.DBusCallFlags.NONE, 3000, None).unpack()[0])
        start('settings', [os.environ['NK_SETTINGS_BIN'], 'page', 'dock'])
        toggle = until('the Dock page with its auto-hide switch',
                       lambda: row('settings.dock.autohide', 'toggle button')
                       or row('settings.dock.autohide', 'check box')
                       or row('settings.dock.autohide', 'switch'), 60)
        present = {key: row(key) is not None for key in (
            'settings.dock.position', 'settings.dock.icon-size', 'settings.dock.magnification',
            'settings.dock.max-size', 'settings.dock.indicators', 'settings.dock.autohide',
            'settings.dock.hide-delay')}
        assert all(present.values()), present

        def states(key):
            return [(n.get_role_name(), n.get_state_set().contains(Atspi.StateType.ENABLED),
                     n.get_state_set().contains(Atspi.StateType.SENSITIVE))
                    for n in settings_nodes() if n.get_name() in names(key)]

        def enabled(key):
            return any(e for role, e, _ in states(key)
                       if role not in ('label', 'static', 'heading', 'panel', 'filler'))
        assert not enabled('settings.dock.hide-delay'), states('settings.dock.hide-delay')
        time.sleep(1)
        shot(LOG / 'settings-dock.png')
        assert toggle.get_action_iface().do_action(0), 'the switch refused'
        until('the page turns auto-hide on', lambda: subprocess.run(
            ['gsettings', 'get', 'org.nidara.dock', 'auto-hide'], capture_output=True,
            text=True, timeout=5).stdout.strip() == 'true')
        until('the dock slides out', lambda: docks()[0]['y'] > placed['y'])
        until('hide delay sensitive once it is on', lambda: enabled('settings.dock.hide-delay'))
        shot(LOG / 'settings-dock-autohide.png')
        toggle = row('settings.dock.autohide', toggle.get_role_name())
        assert toggle.get_action_iface().do_action(0), 'the switch refused'
        until('and off again', lambda: docks()[0]['y'] == placed['y'])
        result['settings_page'] = present
    # Menus (D2, DOCK.md §8): a right click opens the item's menu on the dock's own popup,
    # its rows in the dock's tree; Escape closes it; the dock's own menu writes through
    # Config1 and shows what Config1 took.
    result['menus'] = {}
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        def open_menu(x, y, what):
            # A hand moves there first: Hyalo ends a closed menu's pointer grab on the first
            # motion, which the dock then does not see (hyalo shell/mod.rs).
            pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
            time.sleep(.3)  # the pointer is the dock's again before the press
            pipe.write(f'rclick {x} {y}\n')
            return until(what, lambda: (r := menu_rows()) and r)

        def settled_point(name):
            # Aim where the item rests: a hand left over the dock from the step before
            # keeps it magnified, and the item drawn there is not where it rests.
            pipe.write('move 10 10\n')
            last = None
            for _ in range(50):
                time.sleep(.1)
                now = item_point(name)
                if now == last:
                    return now
                last = now
            raise AssertionError(f'{name} never came to rest')

        def close_menu():
            pipe.write('key 1\n')  # Escape
            until('the menu closes', lambda: not menu_rows())

        rows = open_menu(*settled_point('Trash'), 'the Trash menu')
        shot(LOG / 'dock-menu-trash.png')
        heard = [r for _, r in rows]
        empty = next((r for r in heard if r["name"] in ("Vaciar papelera", "Empty trash", "Empty Trash")), None)
        assert empty, heard
        assert empty['enabled'], heard
        result['menus']['trash'] = heard
        close_menu()
        rows = open_menu(*settled_point('kitty'), 'the kitty menu')
        shot(LOG / 'dock-menu-app.png')
        heard = [r for _, r in rows]
        names = [r['name'] for r in heard]
        assert names[0] in ('Abrir', 'Open') or 'kitty' in (LOG / 'shell.log').read_text(), heard
        assert any(n in ('Desanclar del dock', 'Unpin from dock') for n in names), heard
        result['menus']['app'] = heard
        close_menu()
        # The separator opens the dock's own menu (the surface's edges are room for
        # magnification, outside the glass, and take no input).
        # Read it at rest: under the pointer the strip is magnified around it.
        layer = docks()[0]
        pipe.write(f'move {layer["x"] + layer["width"] // 2} {layer["y"] - 300}\n')
        until('the dock at rest', lambda: extent('kitty') == extent('Files'))
        sep = next(n for n in children(dock_node()) if n.get_role_name() == 'slider')
        r = sep.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
        rows = open_menu(layer['x'] + r.x + r.width // 2, layer['y'] + r.y + r.height // 2,
                         'the dock menu')
        shot(LOG / 'dock-menu-dock.png')
        result['menus']['dock'] = [r for _, r in rows]
        left = next(n for n, r in rows if r['name'] in ('Izquierda', 'Left'))
        left.get_action_iface().do_action(0)
        until('Config1 moves the dock left', lambda: (d := docks()) and d[0]['height'] > d[0]['width'])
        stored = subprocess.run(['gsettings', 'get', 'org.nidara.dock', 'position'],
                                capture_output=True, text=True, timeout=5).stdout.strip()
        assert stored == "'left'", stored
        until('the menu closed after its choice', lambda: not menu_rows())
        shot(LOG / 'dock-menu-left.png')
        result['menus']['chosen'] = 'left, through Config1'
    gsettings('position', 'bottom')
    time.sleep(1.0)
    dock = dock_node()
    running = next(n for n in children(dock) if n.get_description() == 'running')
    # A click focuses the window, or puts it away when it already has the focus (D1).
    def demo():
        return next(w for w in ipc('windows')['ok']['windows'] if w.get('title') == 'GTK Demo')
    had_focus = demo()['focused']
    running.get_action_iface().do_action(0)  # "click": Activate
    if had_focus:
        until('the click puts the focused demo away', lambda: demo()['minimized'])
        result['activate'] = 'minimized the focused window'
    else:
        until('the click focuses the demo', lambda: demo()['focused'])
        result['activate'] = 'focused the window'
    # Minimized: the window gets its own slot, drawn from its picture (thumbs.rs), and no
    # capture fails on the way.
    # (Hyalo's own `do minimize` is refused to an unidentified caller in this harness: the
    # window minimizes itself, as its minimize button would.)
    start('minimizer', ['python3', '-I', '-c', MINIMIZER], GDK_BACKEND='wayland',
          GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')
    until('a minimized slot', lambda: any(
        i['description'] == 'minimized window' for i in (walk() or [])))
    time.sleep(1)
    log = (LOG / 'shell.log').read_text()
    assert 'no picture of window' not in log and 'window picture failed' not in log, log[-2000:]
    shot(LOG / 'dock-minimized.png')
    result['minimized'] = 'slot with its picture'
    # The chooser (D2): a click on an app with two visible windows offers both, by picture
    # and title, as a list of buttons in the dock's tree; choosing one focuses it.
    start('twins', ['python3', '-I', '-c', TWINS], GDK_BACKEND='wayland',
          GSK_RENDERER='cairo', GDK_DISABLE='gl,vulkan')

    def twins():
        return next((n for n in children(dock_node())
                     if 'twin' in (n.get_name() or '').lower()), None)

    def chooser():
        # The kit's chooser (VIEW.md §31) is heard under the item it opened over (§34) as a
        # scroll pane holding a list box (named by the app) of one button per window.
        for c in (c for item in children(dock_node()) for c in children(item)):
            if c.get_role_name() != 'scroll pane':
                continue
            for box in children(c):
                if box.get_role_name() == 'list box':
                    return {b.get_name(): b for b in children(box)}
        return None

    def subtree(node, depth=0):
        return [{'role': c.get_role_name(), 'name': c.get_name(),
                 'children': subtree(c, depth + 1) if depth < 6 else []} for c in children(node)]
    until('both twins mapped', lambda: {'First twin', 'Second twin'} <= {
        w.get('title') for w in ipc('windows')['ok']['windows']})
    until('the twins in the dock', twins)
    time.sleep(1)
    with open(os.environ['HYALO_CONTROL'], 'w', buffering=1) as pipe:
        # Measured at rest: the dock anchors magnification at the pointer within its rest
        # slot, so a point read from the rest strip stays on its item once the strip grows.
        layer = docks()[0]
        pipe.write(f'move {layer["x"] + layer["width"] // 2} {layer["y"] - 300}\n')
        until('the dock at rest', lambda: extent('kitty') == extent('Files'))
        x, y = item_point(twins().get_name())
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)  # after a grab ends, Hyalo gives the pointer back on motion
        pipe.write(f'click {x} {y}\n')
        try:
            offered = until('the chooser offers both windows',
                            lambda: (c := chooser()) and {'First twin', 'Second twin'} <= set(c) and c)
        except RuntimeError:
            # What the dock and Hyalo held when the click did not offer a choice.
            (LOG / 'chooser-failed.json').write_text(json.dumps(
                {'dock': walk(), 'tree': subtree(dock_node()), 'windows': ipc('windows'), 'focused': focused_title()}, indent=2))
            shot(LOG / 'dock-chooser-failed.png')
            raise
        time.sleep(4)  # the pictures (software Hyalo is slow to draw them)
        shot(LOG / 'dock-chooser.png')
        pipe.write('key 1\n')  # Escape
        until('Escape closes the chooser', lambda: not chooser())
        pipe.write(f'move {x} {y}\nmove {x + 1} {y}\n')
        time.sleep(.3)  # after a grab ends, Hyalo gives the pointer back on motion
        pipe.write(f'click {x} {y}\n')
        try:
            offered = until('the chooser again', lambda: (c := chooser()) and len(c) == 2 and c)
        except RuntimeError:
            (LOG / 'chooser-again-failed.json').write_text(json.dumps(
                {'dock': walk(), 'windows': ipc('windows'), 'focused': focused_title()}, indent=2))
            shot(LOG / 'dock-chooser-again-failed.png')
            raise
        other = next(t for t in ('First twin', 'Second twin') if t != focused_title())
        offered[other].get_action_iface().do_action(0)
        until('the chooser closes on a choice', lambda: not chooser())
        until('the chosen window is focused', lambda: focused_title() == other)
    result['chooser'] = sorted(offered)
    apps_check()
    assert shell.poll() is None, 'the dock exited'
    (LOG / 'layers.json').write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))
finally:
    for p in reversed(procs):
        if p.poll() is None:
            p.terminate()
            try:
                p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                p.kill()
