# SPDX-License-Identifier: GPL-3.0-or-later
"""Private review inventory: every page the Gallery has, read from its own source.

Never take page names from the CLI. A page added to the Gallery is inspected without
editing this file, so the review cannot silently fall behind the kit.
"""
import json
import os
import re
from pathlib import Path

_SOURCE = Path(__file__).resolve().parents[3] / 'toolkit/gallery/src/pages.rs'
# The Long list page has its own pass (--lists) with records and the agent coverage.
LIST_PAGES = {'list'}
_TABLE = re.search(r'pub const PAGES: \[[^\]]*\] = \[(.*?)\n\];', _SOURCE.read_text(), re.S).group(1)
GALLERY = {page: title for page, title in
           re.findall(r'\(\s*"([a-z-]+)",\s*"([^"]+)",\s*"nd-', _TABLE)
           if page not in LIST_PAGES}
# Every page Settings has, from its own pages.json, titled in English as its window shows
# them in the private run. Sample names are `settings.<id>`: a page id may hold a slash.
_ROOT = Path(__file__).resolve().parents[3]
_EN = Path(os.environ.get('NK_SETTINGS_DATA', _ROOT / 'build/settings-data')) / 'i18n/en.json'
_STRINGS = json.loads(_EN.read_text()) if _EN.exists() else {}
SETTINGS_IDS = {'settings.' + p['id'].replace('/', '.'): p['id']
                for p in json.loads((_ROOT / 'apps/settings/pages.json').read_text())}
SETTINGS = {name: _STRINGS.get(p['label'], p['label'])
            for name, p in zip(SETTINGS_IDS, json.loads((_ROOT / 'apps/settings/pages.json').read_text()))}
# The shell's surfaces, each as a person opens it: the surface's own name in its Kit records,
# its layer, the view that must be shown, and the IPC action that opens it.
SHELL = {
    'shell.bar': ('bar', 'nidara-bar', 'page', None),
    'shell.dock': ('dock', 'nidara-dock', 'page', None),
    'shell.cc': ('bar', 'nidara-bar', 'cc', 'toggleControlCenter'),
    'shell.nc': ('bar', 'nidara-bar', 'nc', 'toggleNotificationCenter'),
    'shell.apps': ('apps', 'nidara-apps', 'page', 'toggleAppGrid'),
}
SHELL_TITLES = {'shell.bar': 'Bar', 'shell.dock': 'Dock', 'shell.cc': 'Control center',
                'shell.nc': 'Notification center', 'shell.apps': 'Apps'}
SCALES = (1, 1.25)
SURFACE_SCALES = (*SCALES, 2)
LEAP_DAY = '2024-02-29'


def leap_day(nodes):
    matches = [n for n in nodes if n['role'] == 'radio button' and n['name'] == LEAP_DAY]
    return matches[0] if len(matches) == 1 else None


def calendar_ready(nodes):
    day = leap_day(nodes)
    if not day or not {'focused', 'showing'}.issubset(day['states']):
        return False
    x, y, w, h = day['box']
    u, v, width, height = nodes[0]['box']
    return min(w, h) > 0 and x >= u and y >= v and x+w <= u+width and y+h <= v+height


def expected():
    """The review contract is independent of which reports happened to load."""
    for scale in SCALES:
        for page in (*GALLERY, 'constraints/pointer', 'constraints/keyboard', 'time/calendar'):
            yield 'kit', page, scale
        for page in ('list', 'list/end', 'list/home'):
            yield 'lists', page, scale
        for page in SETTINGS:
            yield 'settings', page, scale
        for page in SHELL:
            yield 'shell', page, scale
    for scale in SURFACE_SCALES:
        for base in ('auth', 'settings'):
            for suffix in ('', '/resize', '/pointer', '/keyboard', '-long', '-long-dark'):
                yield 'surfaces', base+suffix, scale
        yield 'surfaces', 'auth-long/compact', scale


def inventory(samples):
    """Report only fixed identifiers and counts, separately from visual findings."""
    indexed = {(s['page'], s['frame']['scale']): s for s in samples}
    if len(indexed) != len(samples):
        raise ValueError('Duplicate suite capture')
    rows = []
    for mode, page, scale in expected():
        sample = indexed.get((page, scale))
        row = dict(mode=mode, page=page, scale=scale, missing=[])
        rows.append(row)
        if not sample:
            row['missing'].append('capture')
            continue
        frame = sample['frame']
        if (not sample.get('image') or not sample['nodes']
                or sample.get('step') != (page.partition('/')[2] or 'initial')):
            row['missing'].append('capture')
        if mode in ('kit', 'surfaces', 'settings', 'shell') and not (sample.get('kit') or {}).get('views', {}).get('page'):
            row['missing'].append('kit')
        if page == 'time/calendar' and not calendar_ready(sample['nodes']):
            row['missing'].append('calendar')
        if mode == 'lists' and not frame.get('records'):
            row['missing'].append('records')
        if mode == 'surfaces' and not frame.get('paint'):
            row['missing'].append('pixels')
        if page.startswith('constraints') and not any(
                i.get('stroke') for i in (sample.get('kit') or {}).get('views', {}).get('page', [])):
            row['missing'].append('pixels')
        status = frame.get('agent')
        coverage = sample['coverage']
        row.update(controls=coverage['showing'], findings=len(sample['findings']),
                   agent=status if status in ('observed', 'incomplete', 'disabled', 'excluded',
                                              'unavailable') else 'unknown')
        if mode not in ('surfaces', 'shell') and row['agent'] in ('unknown', 'excluded'):
            row['missing'].append('probe')
        if mode != 'surfaces' and status == 'observed':
            row.update(linked=coverage['agent'], differences=sum(
                f['code'].startswith('agent-') for f in sample['findings']))
    return dict(expected=len(rows), complete=sum(not r['missing'] for r in rows),
                observed=sum('linked' in r for r in rows),
                requested=sum(r['mode'] not in ('surfaces', 'shell') for r in rows), rows=rows)
