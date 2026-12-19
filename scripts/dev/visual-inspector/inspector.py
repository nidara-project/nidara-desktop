# SPDX-License-Identifier: GPL-3.0-or-later
"""Read only static, synthetic Kit Gallery pages in the private Hyalo harness."""
import base64
import json
import math
import os
import reconcile
import struct
import time
from pathlib import Path

PAGES = {'constraints': 'Constraint layout', 'dropdown': 'Dropdown', 'button': 'Button'}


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


def audit(nodes, window, controls):
    """Only make claims about the application tree, never the whole desktop."""
    findings = []
    covered = False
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
        # No text/value interfaces. Refuse the entire screenshot on protected input.
        if node.get_role() == Atspi.Role.PASSWORD_TEXT or 'protected' in states:
            raise RuntimeError('Protected content in fixture')
        component = node.get_component_iface()
        rect = component.get_extents(Atspi.CoordType.WINDOW) if component else None
        actions = [node.get_action_name(i) for i in range(node.get_n_actions())] if node.is_action() else []
        nodes.append(dict(ref=path, name=node.get_name() or '', role=role,
                          actions=actions, states=states,
                          box=[rect.x, rect.y, rect.width, rect.height] if rect else [0]*4))
        for i in range(node.get_child_count()):
            visit(node.get_child_at_index(i), f'{path}.{i+1}')
    visit(root, '1')
    return nodes


def geometry(ipc, pid, scale):
    outputs = ipc('outputs')['outputs']
    windows = ipc('windows')['windows']
    if len(outputs) != 1 or len(windows) != 1:
        raise RuntimeError('Expected exactly one private output and Gallery window')
    output, window = outputs[0], windows[0]
    if (window['pid'] != pid or window['app_id'] != 'nidara-kit-gallery'
            or window['output'] != output['name'] or not window['focused']
            or not window['visible'] or output['scale'] != scale):
        raise RuntimeError('Unexpected Gallery identity, focus or output scale')
    ox, oy = output['position']
    x, y = window['x'], window['y']
    controls = window.get('controls')
    if controls:
        # Hyalo supplies this rectangle relative to the desktop.
        controls = [controls[0]-x, controls[1]-y, *controls[2:]]
    return dict(pid=pid, window=window['id'], scale=scale, origin=[x-ox, y-oy],
                size=[window['width'], window['height']], controls=controls,
                pixels=[snap(length * scale) for length in output['logical_size']])


def capture(directory, root, page, scale, ipc, pump, inspect_kit=False, step="initial"):
    pid = root.get_process_id()
    source = directory
    if step != 'initial':
        directory = directory / step
        directory.mkdir()
    tmp = directory / 'probe.png'
    deadline = time.monotonic() + 10
    previous = None
    try:
        while time.monotonic() < deadline:
            pump(.15)
            frame = geometry(ipc, pid, scale)
            nodes = snapshot(root)
            if (nodes[0]['box'] != [0, 0, *frame['size']]
                    or not any(n['name'] == PAGES[page] for n in nodes)):
                previous = None
                continue
            ipc('screenshot', tmp)
            data = tmp.read_bytes()
            tmp.unlink()
            if list(struct.unpack('>II', data[16:24])) != frame['pixels']:
                raise RuntimeError('Screenshot dimensions differ from scaled logical output')
            kit = reconcile.kit_frame(source, pid, page) if inspect_kit else None
            if inspect_kit and not kit:
                raise RuntimeError('No Kit geometry. Build nk-gallery with --features visual-inspector')
            current = frame, nodes, data, kit
            if previous == current and inspect_kit:
                status, projection = reconcile.agent_projection()
                if kit != reconcile.kit_frame(source, pid, page):
                    previous = None
                    continue
            if (previous == current and frame == geometry(ipc, pid, scale)
                    and nodes == snapshot(root)):
                break
            previous = current
        else:
            raise RuntimeError(f'No stable tree and image for {page} at {scale}×')
    finally:
        tmp.unlink(missing_ok=True)
    findings = audit(nodes, nodes[0]['box'], frame['controls'])
    if inspect_kit:
        reconcile.correlate(kit, nodes, findings)
        reconcile.focus_checks(kit, step, findings)
        frame['agent'] = status
        if status == 'observed':
            reconcile.compare_agent(nodes, projection, findings)
        for items in kit['views'].values():
            for item in items:
                item['pixels'] = project(item['box'], frame['origin'], scale)
    if page == 'dropdown':
        findings.extend(check_dropdowns(nodes))
    for node in nodes:
        node['pixels'] = project(node['box'], frame['origin'], scale)
    if frame['controls']:
        frame['controls_px'] = project(frame['controls'], frame['origin'], scale)
    (directory / 'screen.png').write_bytes(data)
    labels = {'initial': '', 'pointer': ' · clic', 'keyboard': ' · Tab'}
    result = dict(kit=kit, step=step, page=page if step == 'initial' else page + '/' + step, title=PAGES[page] + labels[step],
                  frame=frame, nodes=nodes, findings=findings)
    (directory / 'tree.json').write_text(json.dumps(result, indent=2))
    print(f'{page}/{step} {scale}×: {len(nodes)} nodes, {len(findings)} findings', flush=True)
    return dict(**result, image=base64.b64encode(data).decode('ascii'))


def inspect_gallery(log, pilot, ipc, pump, output, title, focus_steps):
    samples = []
    for scale in (1, 1.25):
        ipc('output', output['name'], f'scale={scale}')
        for page in PAGES:
            directory = log / f'{page}-{scale}'
            with pilot(directory, page, None, title) as root:
                enabled = os.environ.get('NK_INSPECT_KIT') == '1'
                samples.append(capture(directory, root, page, scale, ipc, pump, enabled))
                if enabled and page == 'constraints':
                    for step in focus_steps(root):
                        samples.append(capture(directory, root, page, scale, ipc, pump, True, step))
    write_report(log, samples)


def write_report(log, samples):
    template = Path(__file__).with_name('report.html').read_text()
    (log / 'index.html').write_text(template.replace('/*DATA*/', json.dumps(samples).replace('<', r'\u003c')))
