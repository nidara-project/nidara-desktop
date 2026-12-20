# SPDX-License-Identifier: GPL-3.0-or-later
"""Private review inventory: every page the Gallery has, read from its own source.

Never take page names from the CLI. A page added to the Gallery is inspected without
editing this file, so the review cannot silently fall behind the kit.
"""
import re
from pathlib import Path

_SOURCE = Path(__file__).resolve().parents[3] / 'toolkit/gallery/src/pages.rs'
# The Long list page has its own pass (--lists) with records and the agent coverage.
LIST_PAGES = {'list'}
_TABLE = re.search(r'pub const PAGES: \[[^\]]*\] = \[(.*?)\n\];', _SOURCE.read_text(), re.S).group(1)
GALLERY = {page: title for page, title in
           re.findall(r'\(\s*"([a-z-]+)",\s*"([^"]+)",\s*"nd-', _TABLE)
           if page not in LIST_PAGES}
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
        if mode in ('kit', 'surfaces') and not (sample.get('kit') or {}).get('views', {}).get('page'):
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
        if mode != 'surfaces' and row['agent'] in ('unknown', 'excluded'):
            row['missing'].append('probe')
        if mode != 'surfaces' and status == 'observed':
            row.update(linked=coverage['agent'], differences=sum(
                f['code'].startswith('agent-') for f in sample['findings']))
    return dict(expected=len(rows), complete=sum(not r['missing'] for r in rows),
                observed=sum('linked' in r for r in rows),
                requested=sum(r['mode'] != 'surfaces' for r in rows), rows=rows)
