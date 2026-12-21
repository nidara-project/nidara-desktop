# SPDX-License-Identifier: GPL-3.0-or-later
"""Correlate observations without using labels as unique identities."""
import json
import subprocess
import time
from collections import Counter
from pathlib import Path

import visibility


def kit_frame(directory, pid, page, shared=False):
    """The last committed geometry of `page`. A `shared` log is one process's several
    surfaces (the shell's bar, dock and apps): its other surfaces' records are skipped."""
    # Ignore an incomplete trailing record while the client is still writing.
    log = (directory / 'client.log').read_bytes()
    for line in reversed(log.split(b'\n')[:-1]):
        if line.startswith(b'KIT_GEOMETRY '):
            sample = json.loads(line.split(b' ', 1)[1])
            if shared and sample['pid'] == pid and sample['page'] != page:
                continue
            if sample['pid'] != pid or sample['page'] != page:
                raise RuntimeError('Kit snapshot belongs to a different process or page')
            # A page that keeps animating (a spinner) commits a frame every tick with the
            # same geometry: settled means the geometry stopped changing, not the count.
            sample.pop('commit', None)
            return sample
    return None


def close_box(a, b):
    # AT-SPI rounds logical coordinates, including fractional-scale extents.
    return all(abs(x-y) <= 1 for x, y in zip(a, b, strict=True))


def correlate(kit, nodes, findings):
    """Match only unambiguous boxes. Keep unmatched visible controls inspectable."""
    candidates = visibility.controls(nodes)
    # A disabled control takes no focus and offers no action: any node on show may be it.
    shown = [n for n in nodes if 'showing' in n['states']]
    matches = {}
    pending = []
    for view, items in kit['views'].items():
        for i, item in enumerate(items):
            item['ref'] = f'kit/{view}/{i}'
            if item['kind'] != 'control' or item['presentation'] or not item['visible']:
                continue
            if min(item['visible'][2:]) <= 0:
                continue
            pool = candidates if item.get('enabled', True) else shown
            hits = [n for n in pool if close_box(item['box'], n['box'])
                    or close_box(item['visible'], n['box'])]
            pending.append((item, hits))
            for n in hits:
                matches.setdefault(n['ref'], []).append(item)
    for item, hits in pending:
        if len(hits) != 1 or len(matches[hits[0]['ref']]) != 1:
            code = 'ambiguous-control' if hits else 'kit-only'
            findings.append(dict(ref=item['ref'], code=code, kind='review'))
            continue
        node = hits[0]
        node['kit'] = item['ref']
        item['atspi'] = node['ref']
        if item['focused'] != ('focused' in node['states']):
            findings.append(dict(ref=node['ref'], code='focus-mismatch', kind='review'))


# Only states emitted by bin/nidara-a11y STATE_CHECKS are comparable.
AGENT_STATES = {'focused', 'focusable', 'editable', 'selected', 'checked',
                'expanded', 'active', 'sensitive', 'showing'}


def agent_projection():
    """Use the existing permission-checked query_app helper, never edit its gate."""
    helper = Path(__file__).resolve().parents[3] / 'bin/nidara-a11y'
    started = time.monotonic()
    try:
        proc = subprocess.run(['gjs', '-m', str(helper), 'nidara-kit-gallery'],
                              capture_output=True, timeout=7, check=True)
        data = json.loads(proc.stdout)
    except (OSError, ValueError, subprocess.SubprocessError):
        return 'unavailable', []
    if not isinstance(data, dict):
        return 'unavailable', []
    if 'error' in data:
        disabled = 'computer-use is disabled' in str(data['error'])
        return ('disabled' if disabled else 'unavailable'), []
    projected = data.get('nodes')
    # nidara-a11y stops walking at 500 nodes or 4 seconds, before it counts
    # the returned nodes. A matching count alone cannot prove completeness.
    if (not isinstance(projected, list) or not projected or data.get('count') != len(projected)
            or len(projected) >= 500 or time.monotonic() - started >= 4
            or data.get('source') != 'atspi' or data.get('app') != 'nidara-kit-gallery'):
        return 'incomplete', []
    # Never persist raw helper output, descriptions, names, values or text.
    result = []
    windows = set()
    for n in projected:
        if not isinstance(n, dict):
            return 'incomplete', []
        bounds = n.get('bounds')
        actions = n.get('actions')
        if (not isinstance(bounds, dict) or not isinstance(n.get('role'), str)
                or not isinstance(n.get('window'), str) or not isinstance(actions, list)
                or not all(isinstance(a, str) for a in actions)):
            return 'incomplete', []
        windows.add(n['window'])
        box = [bounds.get(k) for k in ('x', 'y', 'w', 'h')]
        states = n.get('states', [])
        if not isinstance(states, list) or not all(isinstance(s, str) for s in states):
            return 'incomplete', []
        if not all(type(v) is int for v in box) or min(box[2:]) <= 0:
            if actions or 'focusable' in states:
                return 'incomplete', []
            continue
        item = dict(box=box, actions=actions, role=n['role'])
        if 'states' in n:
            item['states'] = sorted(AGENT_STATES.intersection(states))
        result.append(item)
    if not result or len(windows) != 1:
        return 'incomplete', []
    return 'observed', result


def compare_agent(nodes, projection, findings):
    candidates = []
    for node in visibility.controls(nodes):
        if min(node['box'][2:]) <= 0:
            continue
        hits = [i for i, p in enumerate(projection) if close_box(p['box'], node['box'])]
        candidates.append((node, hits))
    owners = Counter(i for _, hits in candidates for i in hits)
    for node, hits in candidates:
        if len(hits) == 1 and owners[hits[0]] == 1:
            match = projection[hits[0]]
            node['agent'] = match
            if set(node['actions']) != set(match['actions']):
                findings.append(dict(ref=node['ref'], code='agent-actions', kind='review'))
            if 'states' in match and set(match['states']) != AGENT_STATES.intersection(node['states']):
                findings.append(dict(ref=node['ref'], code='agent-states', kind='review'))
            # AT-SPI's enum nickname and role name can differ.
            aliases = {'push button': 'button'}
            if aliases.get(match['role'], match['role']) != aliases.get(node['role'], node['role']):
                findings.append(dict(ref=node['ref'], code='agent-role', kind='review'))
        else:
            code = 'agent-ambiguous' if hits else 'agent-missing'
            findings.append(dict(ref=node['ref'], code=code, kind='review'))


def focus_checks(kit, step, findings):
    """Only assert modality in an explicitly driven fixture."""
    controls = [item for items in kit['views'].values() for item in items
                if item['kind'] == 'control' and item['visible'] and not item['sample']]
    for item in controls:
        if step == 'pointer' and item['ring_requested']:
            findings.append(dict(ref=item['ref'], code='pointer-ring', kind='review'))
        if step == 'keyboard' and item['focused'] and not item.get('ring'):
            findings.append(dict(ref=item['ref'], code='no-key-ring', kind='review'))
        if item.get('ring') and item['ring_visible'] != item['ring']:
            findings.append(dict(ref=item['ref'], code='ring-clipped', kind='review'))
    if step == 'keyboard' and not any(i['focused'] for i in controls):
        raise RuntimeError('Tab fixture did not acquire control focus')
