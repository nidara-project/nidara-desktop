# SPDX-License-Identifier: GPL-3.0-or-later
"""Rules over any Kit sample: geometry first, then the screenshot's own pixels.

Each rule reports what a person would notice and leaves the judgement to the review:
a button far wider than its label, a selected entry scrolled out of its list, an icon
slot with nothing painted in it, a state sample that paints like its resting control.
"""
import re

from interaction import distance

# A button this much wider than its label, beyond its own padding, is stretched by its
# container rather than sized by its content.
STRETCH_SLACK = 96
STRETCH_RATIO = 2.5
# A button this many times taller than its text holds more than a label.
TILE = 2.5
# Mean per-channel difference under which two crops of the same size look the same.
ALIKE = 1.5
# Spread of colours under which an icon slot shows nothing; smaller slots are spacers
# and reserved marks (an unchecked option's tick), empty by design.
BLANK = 12
GLYPH = 16
# Ink colours this close are the same colour to the eye.
SAME_INK = 16
STATES = ('Hover', 'Press')
# Controls that fill their row: their starts line up when they are stacked.
STACKED = ('Slider', 'Field')


def descendants(items, index):
    parents = {}
    for i, item in enumerate(items):
        parents[i] = item.get('parent')
    found = []
    for i in range(len(items)):
        p = parents[i]
        while p is not None:
            if p == index:
                found.append(i)
                break
            p = parents.get(p)
    return found


def stretched(items, findings):
    for index, item in enumerate(items):
        if item['kind'] != 'control' or item.get('role') != 'Button' or not item['visible']:
            continue
        inner = [items[i]['box'] for i in descendants(items, index)
                 if items[i]['kind'] in ('text', 'icon')]
        if not inner:
            continue
        left = min(b[0] for b in inner)
        right = max(b[0] + b[2] for b in inner)
        label = right - left
        width = item['box'][2]
        # A tile (a window's picture over its title) is as wide as its picture, not its text.
        if item['box'][3] > TILE * max(b[3] for b in inner):
            continue
        if width - label > STRETCH_SLACK and width > STRETCH_RATIO * label:
            findings.append(dict(ref=item['ref'], code='stretched-button', kind='review',
                                 delta=round(width - label)))


def hidden_selection(nodes, findings):
    """One checked or selected entry among like siblings, and it is not on screen."""
    groups = {}
    for node in nodes:
        parent = node['ref'].rpartition('.')[0]
        groups.setdefault((parent, node['role']), []).append(node)
    for (_, role), siblings in groups.items():
        if len(siblings) < 3 or role not in ('toggle button', 'list item', 'page tab',
                                              'radio button', 'menu item'):
            continue
        chosen = [n for n in siblings if {'checked', 'selected'} & set(n['states'])]
        # The list is on screen (an entry shows) and the chosen one was laid out (a closed
        # dropdown's options have no box) but scrolled away.
        if (len(chosen) == 1 and 'showing' not in chosen[0]['states'] and any(chosen[0]['box'][2:])
                and any('showing' in n['states'] for n in siblings)):
            findings.append(dict(ref=chosen[0]['ref'], code='selection-hidden', kind='review',
                                 family='selection'))


def uneven_start(items, findings):
    """Stacked controls of one kind that end together should start together too."""
    column = [i for i in items if i['kind'] == 'control' and i.get('role') in STACKED and i['visible']]
    column.sort(key=lambda i: (i['box'][0] + i['box'][2], i['box'][1]))
    for above, below in zip(column, column[1:]):
        a, b = above['box'], below['box']
        if (above.get('role') == below.get('role') and abs((a[0]+a[2]) - (b[0]+b[2])) <= 1
                and 0 < b[1] - (a[1]+a[3]) < 2*max(a[3], b[3]) and abs(a[0] - b[0]) > 2):
            findings.append(dict(ref=below['ref'], code='uneven-start', kind='review',
                                 delta=round(b[0] - a[0])))


# What a person should never read: a program's own words. Markdown code quotes, a POSIX
# locale name, a factor printed with two decimals.
RAW = re.compile(r'`|^[a-z]{2,3}_[A-Z]{2}(\.[A-Za-z0-9-]+)?$|^\d+\.\d{2}$')


def raw_text(nodes, findings):
    for node in nodes:
        if node['name'] and RAW.search(node['name']):
            findings.append(dict(ref=node['ref'], code='raw-text', kind='review', family='text'))


def geometry(sample):
    """Rules that need no pixels."""
    hidden_selection(sample['nodes'], sample['findings'])
    raw_text(sample['nodes'], sample['findings'])
    kit = sample.get('kit')
    # Every view: a window's page and band, the shell's bar with its CC and NC.
    for items in (kit or {}).get('views', {}).values():
        stretched(items, sample['findings'])
        uneven_start(items, sample['findings'])


def crop(pixel, rect):
    x, y, w, h = rect
    return [bytes(pixel(u, v)) for v in range(y, y + h) for u in range(x, x + w)]


def mean_difference(a, b):
    return sum(sum(abs(i - j) for i, j in zip(p, q)) for p, q in zip(a, b)) / (3 * len(a))


def chroma(pixels):
    """The most saturated colour: a control's accent, if it paints one."""
    return max(pixels, key=lambda p: max(p) - min(p))


def ink(pixels):
    """The colour that stands out most from the crop's own first pixel (its corner)."""
    ground = pixels[0]
    return max(pixels, key=lambda p: distance(p, ground))


def inside(item, size):
    x, y, w, h = item['pixels']
    return (item['visible'] == item['box'] and w > 0 and h > 0 and x >= 0 and y >= 0
            and x + w <= size[0] and y + h <= size[1])


def blank_icons(items, pixel, size, findings):
    for item in items:
        w, h = item['box'][2:]
        # A glyph's slot is square: a wider box is a shape (a calendar day's background).
        if item['kind'] != 'icon' or not inside(item, size) or min(w, h) < GLYPH or abs(w - h) > 2:
            continue
        pixels = crop(pixel, item['pixels'])
        if distance(ink(pixels), pixels[0]) < BLANK:
            findings.append(dict(ref=item['ref'], code='blank-icon', kind='review'))


def states_alike(items, pixel, size, findings):
    controls = [i for i in items if i['kind'] == 'control' and not i.get('presentation') and inside(i, size)]
    resting = [i for i in controls if i['enabled'] and not i['sample']]
    for item in controls:
        state = item['sample'] if item['sample'] in STATES else (
            'Disabled' if not item['enabled'] and not item['sample'] else None)
        if not state:
            continue
        peers = [r for r in resting if r.get('role') == item.get('role')
                 and (r['pixels'][2:] == item['pixels'][2:] if state != 'Disabled'
                      else r['pixels'][3] == item['pixels'][3])]
        if not peers:
            continue
        mine = crop(pixel, item['pixels'])
        if state == 'Disabled':
            # A disabled control may hold another value or size: compare its colours (the
            # brightest and the most saturated), not its shape.
            colours = ink(mine), chroma(mine)
            alike = any(all(distance(a, b) < SAME_INK for a, b in zip(colours, (ink(c), chroma(c))))
                        for c in (crop(pixel, r['pixels']) for r in peers))
        else:
            alike = min(mean_difference(mine, crop(pixel, r['pixels'])) for r in peers) < ALIKE
        if alike:
            findings.append(dict(ref=item['ref'], code='state-alike', kind='review',
                                 state=state))


def pixels(sample, pixel):
    """Rules on the screenshot. `pixel` is the decoder from paint.decode."""
    kit = sample.get('kit')
    if not kit:
        return
    size = sample['frame']['pixels']
    codes = ('blank-icon', 'state-alike')
    sample['findings'] = [f for f in sample['findings'] if f['code'] not in codes]
    for items in kit['views'].values():
        blank_icons(items, pixel, size, sample['findings'])
        states_alike(items, pixel, size, sample['findings'])
