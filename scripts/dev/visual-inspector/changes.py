# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare review evidence across runs without using labels, PIDs or tree paths."""
from collections import Counter
from urllib.parse import urlencode

import interaction
import suite

# Bump when changing the meaning of a finding. Reports predating this field
# remain comparable with one another, but not with a versioned capture.
RULESET = 1


def index(samples):
    result = {}
    for sample in samples:
        key = sample['page'], sample['frame']['scale']
        if key in result:
            raise ValueError(f'Duplicate sample {key}')
        result[key] = sample
    return result


def target(sample, view, key):
    """Only a unique, visible Kit item or observed Hyalo controls are comparable."""
    if view == 'hyalo':
        if sample['frame'].get('controls'):
            return dict(ref='hyalo', box=sample['frame']['controls'])
        return None
    items = (sample.get('kit') or {}).get('views', {}).get(view, [])
    matches = [i for i in items if i['key'] == key]
    if len(matches) != 1:
        return None
    item, = matches
    if item.get('presentation') or not item.get('visible') or min(item['visible'][2:]) <= 0:
        return None
    return item


def measurement(item, finding):
    """Carry geometry only. Do not copy accessibility or agent payloads."""
    if item is None:
        return {}
    result = {k: [round(v, 2) for v in item[k]]
              for k in ('box', 'ring', 'ring_visible') if item.get(k)}
    if 'stroke' in item:
        result['stroke'] = item['stroke']
    if 'corners' in item:
        result['corners'] = item['corners']
    if 'spacing' in item:
        result.update({k: v for k, v in item['spacing'].items() if k != 'peer'})
    proof = item.get('paint', {})
    if 'ink_px' in proof:
        result['ink_size_px'] = proof['ink_px'][2:]
    for k in ('error_px', 'inset'):
        if k in proof:
            result[k] = proof[k]
    if finding and 'delta' in finding:
        result['delta'] = finding['delta']
    return result


def occurrences(groups, side):
    result = {}
    for g in groups:
        for item in g['occurrences']:
            # Even an identical local tree path cannot establish cross-run identity.
            local = side if g['view'] == 'local' else ''
            key = (item['page'], item['scale'], g['view'], g['key'], g['code'], g['kind'], local)
            if key in result:
                raise ValueError(f'Duplicate finding {key}')
            result[key] = item
    return result


def comparable(old, new, left, right, code):
    if old is None or new is None:
        return 'sample'
    if old.get('ruleset') != new.get('ruleset'):
        return 'rules'
    if old['frame']['size'] != new['frame']['size']:
        return 'size'
    if not left or not right:
        return 'target'
    if code in interaction.STROKE:
        if any('?' in i.get('stroke', '?') for i in (left, right)):
            return 'pixels'
        if code == 'missing-stroke' and not (left.get('focused') and right.get('focused')):
            return 'focus'
    if code in interaction.LAYOUT:
        a, b = left.get('spacing', {}), right.get('spacing', {})
        if not a or a.get('peer') != b.get('peer') or a.get('expected') != b.get('expected'):
            return 'reference'
        if code == 'uneven-inset' and not all('imbalance' in s for s in (a, b)):
            return 'reference'
    if code == 'field-capsule' and not all('capsule' in i.get('paint', {}) for i in (left, right)):
        return 'pixels'
    if code not in interaction.STROKE | interaction.LAYOUT and bool(left.get('paint')) != bool(right.get('paint')):
        return 'pixels'
    if code.startswith('agent-') and any(s['frame'].get('agent') != 'observed' for s in (old, new)):
        return 'agent'
    if code == 'agent-states':
        for sample, item in ((old, left), (new, right)):
            if not any(n.get('ref') == item.get('atspi') and 'states' in n.get('agent', {})
                       for n in sample['nodes']):
                return 'agent'
    if (code.startswith('agent-') or code in {'focus-mismatch', 'no-action', 'no-name',
                                             'partial-clip', 'dropdown-edge'}):
        if not (left.get('atspi') and right.get('atspi')):
            return 'binding'
    if code == 'ring-clipped' and not (left.get('ring') and right.get('ring')):
        return 'outline'
    if code == 'no-key-ring' and not (left.get('focused') and right.get('focused')):
        return 'focus'
    return None


def compare(previous, current, previous_groups, groups):
    before, after = index(previous), index(current)
    old = occurrences(previous_groups, 'before')
    new = occurrences(groups, 'after')
    rows = []
    for identity in sorted(old.keys() | new.keys()):
        page, scale, view, key, code, kind, local = identity
        a, b = before.get((page, scale)), after.get((page, scale))
        left = target(a, view, key) if a and not local else None
        right = target(b, view, key) if b and not local else None
        prior, now = old.get(identity), new.get(identity)
        reason = comparable(a, b, left, right, code)
        if not reason and code in ('hidden-option', 'full-growth'):
            x = before.get(('settings', scale))
            y = after.get(('settings', scale))
            if not x or not y or x['frame']['size'] != y['frame']['size']:
                reason = 'reference'
        first, last = measurement(left, prior), measurement(right, now)
        if reason:
            status = 'unknown'
        elif not prior:
            status = 'new'
        elif not now:
            status = 'absent'
        else:
            status = 'same' if first == last else 'changed'
        row = dict(page=page, scale=scale, view=view, key=key, code=code, kind=kind,
                   status=status, before=first, after=last)
        if reason:
            row['reason'] = reason
        if now:
            row['link'] = now['link']
        elif right:
            row['link'] = '#' + urlencode(dict(page=page, scale=scale, ref=right['ref']))
        rows.append(row)
    return dict(matched=len(before.keys() & after.keys()),
                added=sorted(after.keys() - before.keys()),
                missing=sorted(before.keys() - after.keys()),
                counts=dict(Counter(r['status'] for r in rows)), rows=rows)


def review_notes(samples, groups, labels):
    """One local reproduction per group, with links to every actual occurrence."""
    by_sample = index(samples)
    lines = ['# Revisión visual del toolkit · #1370', '',
             f'{len(samples)} capturas · {len(groups)} grupos de observaciones.',
             'Las medidas sin indicación de px se expresan en unidades lógicas. Revisar cada caso antes de abrir una incidencia.', '']
    for group in groups:
        occurrences = group['occurrences']
        example = max(occurrences, key=lambda o: abs(o.get('delta', 0)))
        sample = by_sample[example['page'], example['scale']]
        page = example['page'].partition('/')[0]
        if page in suite.CATALOGUE:
            mode = ' --catalogue'
        elif page == 'list':
            mode = ' --lists'
        elif page.startswith(('auth', 'settings')):
            mode = ' --surfaces'
        else:
            mode = ' --kit' if sample.get('kit') else ''
        item = target(sample, group['view'], group['key'])
        metrics = measurement(item, example)
        # Keep arbitrary labels, descriptions, paths and user text out of the notes.
        kind = 'Geometría' if group['kind'] == 'geometry' else 'Revisar'
        description = labels.get(group['code'], safe(group['code']))
        lines.extend([f"## {kind} · {safe(group['family'])} · {safe(group['key'])}", '',
                      description, '',
                      f"1. Ejecutar `scripts/dev/inspect-gallery{mode}` en Hyalo privado.",
                      f"2. Seleccionar `{safe(example['page'])}` a {example['scale']}×.",
                      f"3. {sample['reproduce']}", ''])
        if item and any(k in item for k in ('paint', 'spacing', 'stroke')):
            lines.extend(['4. Ejecutar `python3 -B scripts/dev/visual-inspector/review.py --pixels '
                          '--out NUEVO INFORME` con las rutas de salida y de entrada.', ''])
        if metrics:
            names = dict(box='Caja', delta='Diferencia', ring='Anillo', ring_visible='Parte visible',
                         ink_size_px='Tamaño pintado (px)', error_px='Error del contorno (px)',
                         stroke='Trazo arriba/derecha/abajo/izquierda (1 visible, 0 sin señal, ? incierto)',
                         corners='Esquinas con contraste', gap='Separación', expected='Referencia', imbalance='Margen derecho menos izquierdo',
                         inset='Desfase de los textos')
            lines.append(' · '.join(f'{names[name]} `{value}`' for name, value in metrics.items()))
            lines.append('')
        links = {}
        for o in occurrences:
            links.setdefault(o['page'], []).append(f"[{o['scale']}×](index.html{o['link']})")
        for page, anchors in links.items():
            lines.append(f"- {safe(page)} · " + ' · '.join(anchors))
        lines.append('')
    return '\n'.join(lines)


def safe(value):
    return ''.join(c if c.isalnum() or c in '-_./@' else '?' for c in value)
