# SPDX-License-Identifier: GPL-3.0-or-later
"""Correlate observations without using labels as unique identities."""
import json
import subprocess
from pathlib import Path


def kit_frame(directory, pid, page):
    # Ignore an incomplete trailing record while the client is still writing.
    log = (directory / 'client.log').read_bytes()
    for line in reversed(log.split(b'\n')[:-1]):
        if line.startswith(b'KIT_GEOMETRY '):
            sample = json.loads(line.split(b' ', 1)[1])
            if sample['pid'] != pid or sample['page'] != page:
                raise RuntimeError('Kit snapshot belongs to a different process or page')
            return sample
    return None


def close_box(a, b):
    # AT-SPI rounds logical coordinates, including fractional-scale extents.
    return all(abs(x-y) <= 1 for x, y in zip(a, b, strict=True))


def correlate(kit, nodes, findings):
    """Match only unambiguous boxes. Keep unmatched visible controls inspectable."""
    candidates = [n for n in nodes if 'showing' in n['states'] and
                  ('focusable' in n['states'] or n['actions'])]
    matches = {}
    pending = []
    for view, items in kit['views'].items():
        for i, item in enumerate(items):
            item['ref'] = f'kit/{view}/{i}'
            if item['kind'] != 'control' or item['presentation'] or not item['visible']:
                continue
            if min(item['visible'][2:]) <= 0:
                continue
            hits = [n for n in candidates if close_box(item['box'], n['box'])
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


def agent_projection():
    """Use the existing permission-checked query_app helper, never edit its gate."""
    helper = Path(__file__).resolve().parents[3] / 'bin/nidara-a11y'
    try:
        proc = subprocess.run(['gjs', '-m', str(helper), 'nidara-kit-gallery'],
                              capture_output=True, timeout=7, check=True)
        data = json.loads(proc.stdout)
    except (OSError, ValueError, subprocess.SubprocessError):
        return 'unavailable', []
    if 'error' in data:
        return ('disabled' if 'computer-use is disabled' in data['error'] else 'unavailable'), []
    projected = data.get('nodes', [])
    if not projected or data.get('count') != len(projected):
        return 'incomplete', []
    # Never persist raw helper output, descriptions, names, values or text.
    result = []
    for n in projected:
        b = n['bounds']
        if 'x' in b and 'y' in b:
            result.append(dict(box=[b['x'], b['y'], b['w'], b['h']],
                               actions=n['actions'], role=n['role']))
    return 'observed', result


def compare_agent(nodes, projection, findings):
    for node in nodes:
        if not node['actions'] or 'showing' not in node['states']:
            continue
        hits = [p for p in projection if close_box(p['box'], node['box'])]
        if len(hits) == 1:
            node['agent'] = hits[0]
            if set(node['actions']) == set(hits[0]['actions']):
                continue
            code = 'agent-actions'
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
