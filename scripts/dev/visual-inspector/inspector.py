# SPDX-License-Identifier: GPL-3.0-or-later
"""Read only static, synthetic Kit surfaces in the private Hyalo harness."""
import base64
import json
import math
import os
import struct
import time

import changes
import suite
from suite import GALLERY as PAGES, SCALES, SETTINGS, SETTINGS_IDS, SHELL, SHELL_TITLES, SURFACE_SCALES
import reconcile
import surfaces
import visibility
from review import write_report

LISTS = {'list': 'Long list'}
SURFACES = {
    'settings': 'Settings · opciones cortas',
    'settings-long': 'Settings · opción larga',
    'settings-long-dark': 'Settings · opción larga · oscuro',
    'auth': 'Autenticación simulada',
    'auth-long': 'Autenticación simulada · texto largo',
    'auth-long-dark': 'Autenticación simulada · texto largo · oscuro',
}
FIXTURE_TITLE = 'Nidara · Visual fixture'


def snap(value):
    # Hyalo screenshot.rs uses logical size and Rust round (ties away from zero).
    return math.floor(value + .5) if value >= 0 else math.ceil(value - .5)


def project(rect, origin, scale):
    """AT-SPI WINDOW logical units to screenshot pixels. Snap edges independently."""
    x, y, w, h = rect
    x += origin[0]
    y += origin[1]
    left, top = snap(x * scale), snap(y * scale)
    return [left, top, snap((x + w) * scale) - left, snap((y + h) * scale) - top]


def intersects(a, b):
    x, y, w, h = a
    u, v, s, t = b
    return (min(x + w, u + s) > max(x, u)
            and min(y + h, v + t) > max(y, v))


def contains(parent, child):
    x, y, w, h = parent
    u, v, s, t = child
    return x <= u and y <= v and u+s <= x+w and v+t <= y+h


def scroll_viewport(node, by_ref):
    """The nearest enclosing scroll pane's box, or None."""
    ref = node['ref'].rpartition('.')[0]
    while ref:
        parent = by_ref.get(ref)
        if parent and parent['role'] == 'scroll pane':
            return parent['box']
        ref = ref.rpartition('.')[0]
    return None


def audit(nodes, window, controls):
    """Only make claims about the application tree, never the whole desktop."""
    findings = []
    covered = False
    by_ref = {node['ref']: node for node in nodes}
    for node in nodes:
        role, states, box = node['role'], node['states'], node['box']
        if 'showing' not in states:
            continue
        def flag(code, kind='review'):
            findings.append(dict(code=code, kind=kind, ref=node['ref']))

        actionable = bool(node['actions']) or 'focusable' in states
        if not actionable:
            continue
        if controls and intersects(box, controls):
            covered = True
        if min(box[2:]) <= 0:
            flag('empty-bounds', 'geometry')
        elif not intersects(window, box):
            flag('outside-window', 'geometry')
        elif not contains(window, box):
            # A control cut at the top or bottom of a scroll pane that the window
            # shows whole is scrolled out of view, not clipped. Panes scroll only
            # vertically, so a cut at the side is still reported.
            viewport = scroll_viewport(node, by_ref)
            sideways = box[0] < window[0] or box[0] + box[2] > window[0] + window[2]
            if sideways or not (viewport and contains(window, viewport)):
                flag('partial-clip')
        if role in ('button', 'toggle button', 'push button', 'check box', 'combo box'):
            if not node['name'].strip():
                flag('no-name')
            if 'enabled' in states and not node['actions']:
                flag('no-action')
    if controls and not covered:
        findings.append(dict(code='window-controls', kind='review', ref='hyalo'))
    return findings


def check_dropdowns(nodes):
    # Only the Gallery's five deliberately comparable dropdown samples.
    group = [n for n in nodes if n['role'] == 'combo box' and 'showing' in n['states']
             and n['name'] in ('Rest', 'Hover', 'Pressed', 'Focus', 'Disabled')]
    if len(group) < 2:
        raise RuntimeError('Dropdown fixture missing')
    return [dict(code='dropdown-edge', kind='geometry', ref=n['ref']) for n in group[1:]
            if abs(n['box'][0]+n['box'][2]-group[0]['box'][0]-group[0]['box'][2]) > 1]


def snapshot(root):
    from gi.repository import Atspi
    nodes = []

    def visit(node, path):
        node.clear_cache()
        role = node.get_role().value_nick.replace('-', ' ')
        states = sorted(s.value_nick for s in node.get_state_set().get_states())
        # No text/value interfaces. A protected field is measured, never read: its place,
        # size and states only; not its name, its actions or anything inside it.
        protected = node.get_role() == Atspi.Role.PASSWORD_TEXT or 'protected' in states
        component = node.get_component_iface()
        rect = component.get_extents(Atspi.CoordType.WINDOW) if component else None
        if protected:
            nodes.append(dict(ref=path, name='', role=role, actions=[], states=states,
                              redacted=True,
                              box=[rect.x, rect.y, rect.width, rect.height] if rect else [0]*4))
            return
        actions = [node.get_action_name(i) for i in range(node.get_n_actions())] if node.is_action() else []
        nodes.append(dict(ref=path, name=node.get_name() or '', role=role,
                          actions=actions, states=states,
                          box=[rect.x, rect.y, rect.width, rect.height] if rect else [0]*4))
        if role in ('list box', 'list item'):
            nodes[-1].update(visibility.list_attributes(node.get_attributes()))
        for i in range(node.get_child_count()):
            visit(node.get_child_at_index(i), f'{path}.{i+1}')
    visit(root, '1')
    return nodes


def geometry(ipc, pid, scale, app_id='nidara-kit-gallery'):
    outputs = ipc('outputs')['outputs']
    windows = ipc('windows')['windows']
    if len(outputs) != 1 or len(windows) != 1:
        raise RuntimeError('Expected exactly one private output and fixture window')
    output, window = outputs[0], windows[0]
    if (window['pid'] != pid or window['app_id'] != app_id
            or window['output'] != output['name'] or not window['focused']
            or not window['visible'] or output['scale'] != scale):
        raise RuntimeError('Unexpected fixture identity, focus or output scale')
    ox, oy = output['position']
    x, y = window['x'], window['y']
    controls = window.get('controls')
    if controls:
        # Hyalo supplies this rectangle relative to the desktop.
        controls = [controls[0]-x, controls[1]-y, *controls[2:]]
    return dict(pid=pid, window=window['id'], scale=scale, origin=[x-ox, y-oy],
                size=[window['width'], window['height']], controls=controls,
                pixels=[snap(length * scale) for length in output['logical_size']])


def layer_geometry(ipc, pid, scale, namespace):
    """A shell surface is a layer, not a window: its place and size from Hyalo's layer list."""
    outputs = ipc('outputs')['outputs']
    if len(outputs) != 1 or outputs[0]['scale'] != scale:
        raise RuntimeError('Expected exactly one private output at the asked scale')
    output = outputs[0]
    layer, = [l for l in ipc('layers')['layers'] if l['namespace'] == namespace]
    ox, oy = output['position']
    return dict(pid=pid, window=namespace, scale=scale,
                origin=[layer['x']-ox, layer['y']-oy], size=[layer['width'], layer['height']],
                controls=None, pixels=[snap(length * scale) for length in output['logical_size']])


def capture(directory, root, page, scale, ipc, pump, inspect_kit=False, step="initial", baseline=None,
            log_dir=None):
    fixture = page in SURFACES
    shell = page in SHELL
    titles = PAGES | LISTS | SURFACES | SETTINGS | SHELL_TITLES
    marker = FIXTURE_TITLE if fixture else None if shell else titles[page]
    probe_agent = (inspect_kit or page in LISTS or page in PAGES or page in SETTINGS) and not (
        fixture or shell)
    app_id = ('nidara-inspect-surfaces' if fixture else
              'nidara-settings' if page in SETTINGS else 'nidara-kit-gallery')
    # The client names its page by its own id; Settings' ids may hold a slash, and the
    # shell names the surface (its several views share one process and one log).
    own = SHELL[page][0] if shell else SETTINGS_IDS.get(page, page)
    pid = root.get_process_id()
    source = log_dir or directory

    def locate():
        if shell:
            return layer_geometry(ipc, pid, scale, SHELL[page][1])
        return geometry(ipc, pid, scale, app_id)
    if step != 'initial':
        directory = directory / step
        directory.mkdir()
    tmp = directory / 'probe.png'
    deadline = time.monotonic() + 10
    previous = None
    try:
        while time.monotonic() < deadline:
            pump(.15)
            frame = locate()
            nodes = snapshot(root)
            if step == 'calendar' and not suite.calendar_ready(nodes):
                previous = None
                continue
            # A shell surface's frame that misreports its size is a finding, not a wait.
            if ((nodes[0]['box'] != [0, 0, *frame['size']] and not shell)
                    or (marker is not None and not any(n['name'] == marker for n in nodes))):
                previous = None
                continue
            ipc('screenshot', tmp)
            data = tmp.read_bytes()
            tmp.unlink()
            if list(struct.unpack('>II', data[16:24])) != frame['pixels']:
                raise RuntimeError('Screenshot dimensions differ from scaled logical output')
            kit = reconcile.kit_frame(source, pid, own, shared=shell) if inspect_kit else None
            if inspect_kit and not kit:
                raise RuntimeError('Missing Kit geometry. Build the client with --features visual-inspector')
            current = frame, nodes, data, kit
            if previous == current:
                if probe_agent:
                    status, projection = reconcile.agent_projection()
                if inspect_kit and kit != reconcile.kit_frame(source, pid, own, shared=shell):
                    previous = None
                    continue
            if (previous == current and frame == locate()
                    and nodes == snapshot(root)):
                break
            previous = current
        else:
            raise RuntimeError(f'No stable tree and image for {page} at {scale}×')
    finally:
        tmp.unlink(missing_ok=True)
    findings = audit(nodes, [0, 0, *frame['size']] if shell else nodes[0]['box'], frame['controls'])
    if shell and nodes[0]['box'] != [0, 0, *frame['size']]:
        findings.append(dict(ref=nodes[0]['ref'], code='frame-extents', kind='review',
                             delta=nodes[0]['box'][2] - frame['size'][0]))
    if inspect_kit:
        reconcile.correlate(kit, nodes, findings)
        reconcile.focus_checks(kit, step, findings)
        if fixture:
            surfaces.measure(page, kit['views']['page'], findings, baseline)
        for items in kit['views'].values():
            for item in items:
                item['pixels'] = project(item['box'], frame['origin'], scale)
    if probe_agent:
        frame['agent'] = status
        if status == 'observed':
            reconcile.compare_agent(nodes, projection, findings)
    elif fixture or shell:
        frame['agent'] = 'excluded'
    if page in LISTS:
        frame['records'] = visibility.records(nodes, frame['size'], step, findings)
    if page == 'dropdown':
        findings.extend(check_dropdowns(nodes))
    for node in nodes:
        node['pixels'] = project(node['box'], frame['origin'], scale)
    if frame['controls']:
        frame['controls_px'] = project(frame['controls'], frame['origin'], scale)
    (directory / 'screen.png').write_bytes(data)
    labels = {'initial': '', 'end': ' · Fin', 'home': ' · Inicio', 'pointer': ' · clic', 'keyboard': ' · Tab',
              'calendar': ' · Calendario', 'resize': ' · redimensionado', 'compact': ' · compacto'}
    result = dict(ruleset=changes.RULESET, kit=kit, step=step, page=page if step == 'initial' else page + '/' + step,
                  title=titles[page] + labels[step],
                  frame=frame, nodes=nodes, findings=findings)
    (directory / 'tree.json').write_text(json.dumps(result, indent=2))
    print(f'{page}/{step} {scale}×: {len(nodes)} nodes, {len(findings)} findings', flush=True)
    return dict(**result, image=base64.b64encode(data).decode('ascii'))


def focus_calendar(root, sample):
    # Resolve the current AT-SPI path only inside this pilot and check its identity again.
    day = suite.leap_day(sample['nodes'])
    if not day:
        raise RuntimeError('Missing or ambiguous leap day in Calendar fixture')
    target = root
    for part in day['ref'].split('.')[1:]:
        target = target.get_child_at_index(int(part)-1)
    if (target.get_name() != suite.LEAP_DAY or target.get_role().value_nick != 'radio-button'
            or not target.get_component_iface().grab_focus()):
        raise RuntimeError('Calendar did not accept leap day focus')


def inspect_gallery(log, pilot, ipc, pump, output, title, focus_steps):
    samples = []
    for scale in SCALES:
        ipc('output', output['name'], f'scale={scale}')
        for page in PAGES:
            directory = log / f'{page}-{scale}'
            with pilot(directory, page, None, title) as root:
                enabled = os.environ.get('NK_INSPECT_KIT') == '1'
                samples.append(capture(directory, root, page, scale, ipc, pump, enabled))
                if page == 'time':
                    focus_calendar(root, samples[-1])
                    samples.append(capture(directory, root, page, scale, ipc, pump, enabled, 'calendar'))
                if enabled and page == 'constraints':
                    for step in focus_steps(root):
                        samples.append(capture(directory, root, page, scale, ipc, pump, True, step))
    write_report(log, samples)


def inspect_lists(log, pilot, ipc, pump, output, title, list_steps):
    samples = []
    for scale in SCALES:
        ipc('output', output['name'], f'scale={scale}')
        directory = log / f'list-{scale}'
        with pilot(directory, 'list', None, title) as root:
            samples.append(capture(directory, root, 'list', scale, ipc, pump))
            for step in list_steps(root):
                samples.append(capture(directory, root, 'list', scale, ipc, pump, step=step))
    write_report(log, samples)


def inspect_settings(log, pilot, ipc, pump, output):
    """Every Settings page, as the real app draws it over a private Config1."""
    samples, undrawn = [], set()
    for scale in SCALES:
        ipc('output', output['name'], f'scale={scale}')
        for page in SETTINGS:
            directory = log / f'{page}-{scale}'
            try:
                with pilot(directory, SETTINGS_IDS[page]) as root:
                    samples.append(capture(directory, root, page, scale, ipc, pump, True))
            except inspect_settings.not_drawn:
                # The review lists it as missing: a page Settings declares and does not draw.
                undrawn.add(page)
                print(f'{page}: not drawn by Settings', flush=True)
    (log / 'undrawn.json').write_text(json.dumps(sorted(undrawn)))
    write_report(log, samples)


inspect_settings.not_drawn = Exception


def inspect_shell(log, pilot, ipc, pump, output):
    """The shell's surfaces, each opened as a person opens it, at every scale."""
    samples = []
    for scale in SCALES:
        ipc('output', output['name'], f'scale={scale}')
        directory = log / f'shell-{scale}'
        with pilot(directory) as shell:
            for page, (surface, layer, view, action) in SHELL.items():
                shell.open(action, surface, view)
                root = shell.root(layer)
                sample_dir = log / f'{page}-{scale}'
                sample_dir.mkdir()
                samples.append(capture(sample_dir, root, page, scale, ipc, pump, True,
                                       log_dir=directory))
                shell.close(action, surface, view, layer)
    write_report(log, samples)


def inspect_surfaces(log, pilot, ipc, pump, output, key, click):
    samples = []
    for scale in SURFACE_SCALES:
        ipc('output', output['name'], f'scale={scale}')
        baseline = None
        for page in SURFACES:
            directory = log / f'{page}-{scale}'
            with pilot(directory, page, None, FIXTURE_TITLE, fixture=True) as root:
                def take(step):
                    sample = capture(directory, root, page, scale, ipc, pump, True, step, baseline)
                    samples.append(sample)
                    return sample['frame']['size']
                width, height = take('initial')
                if page == 'settings':
                    baseline = samples[-1]['kit']['views']['page']
                if page in ('auth', 'settings'):
                    if page == 'auth':
                        ipc('do', 'resize', 0, 100 if height < 385 else -100)
                    else:
                        room = ipc('outputs')['outputs'][0]['logical_size'][0] - width
                        ipc('do', 'resize', -150 if room < 100 else 150, 0)
                    if take('resize') == [width, height]:
                        raise RuntimeError(f'{page} resize had no effect')
                    click(root, FIXTURE_TITLE, directory)
                    take('pointer')
                    key(15)
                    take('keyboard')
                elif page == 'auth-long':
                    ipc('do', 'resize', 0, -70)
                    if take('compact')[1] >= height:
                        raise RuntimeError('No reduction in dialog height')
    write_report(log, samples)
