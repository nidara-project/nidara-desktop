# SPDX-License-Identifier: GPL-3.0-or-later
"""Accessibility coverage for private fixtures. SHOWING is not a pixel measurement."""


def list_attributes(attrs):
    """Only keep numeric set metadata, never arbitrary object attributes."""
    result = {}
    for field in ('setsize', 'posinset'):
        value = attrs.get(field, '')
        if value.isascii() and value.isdigit() and len(value) <= 10:
            result[field] = int(value)
    return result


def controls(nodes):
    return [n for n in nodes if 'showing' in n['states']
            and ('focusable' in n['states'] or n.get('actions'))]


def row_extent(row, viewport, window):
    x, y, w, h = row
    a, b, width, height = viewport
    visible_w = min(x+w, a+width, window[0]) - max(x, a, 0)
    visible_h = min(y+h, b+height, window[1]) - max(y, b, 0)
    if min(visible_w, visible_h) <= 0:
        return 'outside'
    return 'full' if (visible_w, visible_h) == (w, h) else 'partial'


def records(nodes, size, step, findings):
    """Validate the known Gallery list, not its disabled and empty siblings."""
    lists = [n for n in nodes if n['role'] == 'list box' and n['name'] == 'Records']
    if len(lists) != 1:
        raise RuntimeError('Expected exactly one Records list')
    parent, = lists
    rows = [n for n in nodes if n['ref'].rpartition('.')[0] == parent['ref']
            and n['role'] == 'list item']
    positions = [n.get('posinset') for n in rows]
    selected = [n for n in rows if 'selected' in n['states']]
    showing = [n for n in rows if 'showing' in n['states']]
    expected = 5000 if step == 'end' else 1

    def flag(code):
        findings.append(dict(ref=parent['ref'], code=code, kind='review'))

    if parent.get('setsize') != 5000 or any(n.get('setsize') != 5000 for n in rows):
        flag('list-size')
    if not 1 <= len(rows) <= 20:
        flag('list-window')
    if (any(p is None or not 1 <= p <= 5000 for p in positions)
            or positions != sorted(set(positions))):
        flag('list-positions')
    for row in rows:
        row['extent'] = row_extent(row['box'], parent['box'], size)
    if (len(selected) != 1 or selected[0].get('posinset') != expected
            or selected[0] not in showing or selected[0]['extent'] == 'outside'):
        flag('list-selection')
    return dict(ref=parent['ref'], total=parent.get('setsize'), published=len(rows),
                showing=len(showing), full=sum(n['extent'] == 'full' for n in showing),
                partial=sum(n['extent'] == 'partial' for n in showing),
                selected=[n.get('posinset') for n in selected],
                target=selected[0]['ref'] if len(selected) == 1 else parent['ref'])


def coverage(sample):
    """Summarize only evidence present in this capture, also for older runs."""
    active = controls(sample['nodes'])
    result = dict(showing=len(active), linked=sum('kit' in n for n in active))
    if sample['frame'].get('agent') == 'observed':
        result['agent'] = sum('agent' in n for n in active)
    if sample.get('kit'):
        items = [i for view in sample['kit']['views'].values() for i in view
                 if i.get('kind') == 'control' and not i.get('presentation')]
        result['eligible'] = sum(bool(i.get('visible')) and min(i['visible'][2:]) > 0
                                 for i in items)
        result['hidden'] = len(items) - result['eligible']
    return result


def unsafe(node):
    """A protected node that was read instead of only measured."""
    protected = node['role'] == 'password text' or 'protected' in node['states']
    return protected and (not node.get('redacted') or node['name'] or node['actions'])
