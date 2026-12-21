# SPDX-License-Identifier: GPL-3.0-or-later
"""Group fixture evidence for review. Only Kit keys can identify controls across frames."""
import argparse
import json
import os
import re
from collections import Counter
from pathlib import Path
from urllib.parse import urlencode

import changes
import kitrules
import visibility
import suite

# Each reference is another capture at the same scale in the same suite.
REFERENCES = {
    'settings-long': 'settings',
    'settings-long-dark': 'settings-long',
    'auth-long': 'auth',
    'auth-long-dark': 'auth-long',
}
STEPS = {
    'initial': '',
    'calendar': 'Dar foco mediante AT-SPI al 29 de febrero de 2024 en el calendario.',
    'end': 'Dar foco a Records y pulsar Fin.',
    'home': 'Pulsar Inicio después de Fin.',
    'resize': 'Redimensionar la ventana.',
    'compact': 'Reducir la altura del diálogo.',
    'pointer': 'Redimensionar y pulsar el interruptor.',
    'keyboard': 'Redimensionar, pulsar el interruptor y después Tab.',
}


def reference(page):
    base, _, step = page.partition('/')
    if page == 'list/home':
        return 'list/end'
    if step == 'keyboard':
        return base + '/pointer'
    if step == 'pointer' and base != 'constraints':
        return base + '/resize'
    return base if step else REFERENCES.get(page)


def reproduce(sample):
    page, _, step = sample['page'].partition('/')
    if page == 'constraints' and step:
        return 'Pulsar «Show full document title».' + (' Después pulsar Tab.' if step == 'keyboard' else '')
    action = STEPS[step or 'initial']
    if page == 'auth':
        action = action.replace('el interruptor', '«Detalles»')
    if page == 'settings-long':
        return 'Mantener «1 min» seleccionado y alargar solo la otra opción.'
    if page.endswith('-dark'):
        return 'Repetir la muestra de texto largo en modo oscuro.'
    return action or 'Observar la apertura antes de usar el ratón o el teclado.'


def identities(sample):
    """Use a unique (view, key) or fall back to a sample-local identity."""
    result = {}
    for view, items in (sample.get('kit') or {}).get('views', {}).items():
        counts = Counter(i['key'] for i in items)
        for item in items:
            if counts[item['key']] == 1:
                result[item['ref']] = (view, item['key'])
    for node in sample['nodes']:
        if node.get('kit') in result:
            result[node['ref']] = result[node['kit']]
    return result


def focus_sequence(samples):
    """Expose actual focus separately from simulated Gallery states."""
    timeline = {}
    for sample in samples:
        kit = sample.get('kit')
        if not kit:
            continue
        page, _, step = sample['page'].partition('/')
        if page not in ('auth', 'settings', 'constraints'):
            continue
        controls = [i for items in kit['views'].values() for i in items
                    if i.get('focused') and i.get('visible') and not i.get('sample')]
        scale = sample['frame']['scale']
        timeline.setdefault((page, scale), []).append(dict(
            page=sample['page'], step=step or 'initial',
            controls=[dict(key=i['key'], ref=i['ref'], ring=i['ring_requested'],
                           stroke=i.get('stroke'), corners=i.get('corners')) for i in controls]))
    order = ['initial', 'resize', 'pointer', 'keyboard']
    for sequence in timeline.values():
        sequence.sort(key=lambda s: order.index(s['step']))
    for sample in samples:
        page = sample['page'].partition('/')[0]
        sample['sequence'] = timeline.get((page, sample['frame']['scale']), [])


def summarize(samples):
    focus_sequence(samples)
    groups = {}
    seen = set()
    for sample in samples:
        page, scale = sample['page'], sample['frame']['scale']
        if (page, scale) in seen:
            raise ValueError(f'Duplicate sample {page} at {scale}×')
        seen.add((page, scale))
        sample['coverage'] = visibility.coverage(sample)
        ids = identities(sample)
        family = page.split('/')[0].removesuffix('-dark').removesuffix('-long')
        for finding in sample['findings']:
            ref = finding['ref']
            group_family = family
            if ref == 'hyalo':
                # The same compositor strip on every page: one group per run.
                identity = ('hyalo', 'window-controls')
                group_family = 'hyalo'
            elif 'family' in finding:
                # A rule that names its own family is one group per run, whatever the page.
                identity = (finding['family'], finding['code'])
                group_family = finding['family']
            else:
                identity = ids.get(ref, ('local', f'{page}@{scale}/{ref}'))
            key = (group_family, finding['kind'], finding['code'], *identity)
            group = groups.setdefault(key, dict(family=group_family, kind=finding['kind'],
                                      code=finding['code'], view=identity[0],
                                      key=identity[1], occurrences=[]))
            link = urlencode(dict(page=page, scale=scale, ref=ref))
            occurrence = dict(page=page, scale=scale, ref=ref, link='#' + link)
            if 'delta' in finding:
                occurrence['delta'] = finding['delta']
            group['occurrences'].append(occurrence)
    for sample in samples:
        previous = reference(sample['page'])
        sample['compare'] = previous if (previous, sample['frame']['scale']) in seen else None
        sample['reproduce'] = reproduce(sample)
    return sorted(groups.values(), key=lambda g: (g['kind'] != 'geometry',
                  g['view'] == 'hyalo', -len(g['occurrences']), g['code'], g['key']))


def encode(data):
    return json.dumps(data, ensure_ascii=False, allow_nan=False).replace('<', r'\u003c')


def write_report(log, samples, baseline=None):
    groups = summarize(samples)
    inventory = suite.inventory(samples)
    (log / 'coverage.json').write_text(encode(inventory) + '\n')
    comparison = None
    if baseline is not None:
        comparison = changes.compare(baseline, samples, summarize(baseline), groups)
        (log / 'changes.json').write_text(encode(comparison) + '\n')
    template = Path(__file__).with_name('report.html').read_text()
    labels = json.loads(Path(__file__).with_name('explanations.json').read_text())
    (log / 'review.md').write_text(changes.review_notes(samples, groups, labels))
    (log / 'findings.json').write_text(encode(groups) + '\n')
    payloads = {'/*GROUPS*/': groups, '/*DATA*/': samples, '/*CHANGES*/': comparison,
                '/*LABELS*/': labels, '/*SUITE*/': inventory}
    markers = '|'.join(map(re.escape, payloads))
    html = re.sub(markers, lambda m: encode(payloads[m[0]]), template)
    (log / 'index.html').write_text(html)
    return inventory


def load_run(directory):
    # Read only the original JSON payload. Never execute or copy an input template.
    html = (directory / 'index.html').read_text()
    _, marker, tail = html.partition('<script type="application/json" id="data">')
    payload, end, _ = tail.partition('</script>')
    if not marker or not end:
        raise ValueError(f'Missing inspector data in {directory}')
    samples = json.loads(payload)
    if not samples:
        raise ValueError('Empty run')
    for sample in samples:
        for node in sample['nodes']:
            if visibility.unsafe(node):
                raise ValueError('Protected content in fixture')
    return samples


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Review completed private inspector runs offline')
    parser.add_argument('runs', nargs='+', type=Path)
    parser.add_argument('--pixels', action='store_true',
                        help='Measure synthetic contours, focus strokes, spacing and ink bounds offline (pycairo)')
    parser.add_argument('--check-suite', action='store_true',
                        help='Measure pixels and fail if the private review inventory has gaps')
    parser.add_argument('--baseline', type=Path, help='Previous report directory to compare')
    parser.add_argument('--out', required=True, type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    frames = [s for run in args.runs for s in load_run(run)]
    previous = load_run(args.baseline) if args.baseline else None
    for sample in frames + (previous or []):
        kitrules.geometry(sample)
    if args.pixels or args.check_suite:
        import paint
        try:
            for sample in frames + (previous or []):
                paint.analyze(sample)
                if sample.get('kit'):
                    kitrules.pixels(sample, paint.decode(sample))
        except ModuleNotFoundError as error:
            if error.name != 'cairo':
                raise
            parser.error('--pixels requires pycairo')
    args.out.mkdir(mode=0o700)
    inventory = write_report(args.out, frames, previous)
    print(args.out / 'index.html')
    if args.check_suite:
        print(f"Review evidence {inventory['complete']}/{inventory['expected']}, "
              f"agent responses {inventory['observed']}/{inventory['requested']}")
        if inventory['complete'] != inventory['expected']:
            parser.exit(1, 'Missing review evidence. See coverage.json\n')
