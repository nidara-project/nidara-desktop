# SPDX-License-Identifier: GPL-3.0-or-later
"""Check external focus strokes and spacing in controlled private fixtures."""
AUTH = {'auth', 'auth-long', 'auth-long-dark'}
SETTINGS = {'settings', 'settings-long', 'settings-long-dark'}
FIELD = 'polkit/input/mock'
BUTTON = 'dialog/response/cancel'
ICON = 'polkit/icon'
DETAILS = 'polkit/details/header'
TOGGLE = 'key/toggle'
RESET = 'rel/back'
STROKE = {'early-stroke', 'pointer-stroke', 'missing-stroke', 'partial-stroke'}
LAYOUT = {'pair-overlap', 'pair-gap', 'uneven-inset'}
PAGES = AUTH | SETTINGS | {'constraints'}


def distance(a, b):
    return max(abs(i-j) for i, j in zip(a, b, strict=True))


def edges(pixel, rect, size, scale):
    """Sample three perpendicular profiles near the middle of each straight edge."""
    x, y, w, h = rect
    pad = round(6*scale)
    if (scale not in (1, 1.25, 2) or min(w, h) < 12*scale or min(x, y, size[0]-x-w, size[1]-y-h) < pad):
        return None

    def profile(u, v, dx, dy):
        colors = [pixel(u+dx*j, v+dy*j) for j in range(1, pad+1)]
        bg = colors[-1]
        if distance(bg, colors[-2]) > 8:
            return '?'
        contrast = [distance(bg, c) for c in colors]
        # Ignore the first pixel (the control itself can snap outwards).
        band = contrast[round(scale):round(4.5*scale)]
        if max(band) <= 8:
            return '0'
        if sum(c >= 48 for c in band) >= max(1, round(scale)):
            return '1'
        return '?'

    result = ''
    for a, b, dx, dy in ((x+w//2, y, 0, -1), (x+w-1, y+h//2, 1, 0),
                         (x+w//2, y+h-1, 0, 1), (x, y+h//2, -1, 0)):
        votes = {profile(a+k*dy, b+k*dx, dx, dy) for k in (-1, 0, 1)}
        result += votes.pop() if len(votes) == 1 else '?'
    return result


def corners(pixel, rect, scale):
    """Check inside the four clipped corners of the rounded Reset fixture."""
    x, y, w, h = rect
    signals = 0
    for u, dx in ((x, 1), (x+w-1, -1)):
        for v, dy in ((y, 1), (y+h-1, -1)):
            bg = pixel(u-3*dx, v-3*dy)
            # A single antialiased pixel is insufficient.
            depth = round(3*scale)
            hits = sum(distance(pixel(u+dx*j, v+dy*k), bg) >= 64
                       for j in range(depth) for k in range(depth))
            signals += hits >= 3
    return signals


def analyze(sample, pixel):
    page, _, step = sample['page'].partition('/')
    if page not in PAGES or not sample.get('kit'):
        return
    frame = sample['frame']
    items = sample['kit']['views']['page']
    sample['findings'] = [f for f in sample['findings'] if f['code'] not in STROKE | LAYOUT]
    for i in items:
        i.pop('stroke', None)
        i.pop('spacing', None)
        i.pop('corners', None)

    def unique(key):
        hits = [i for i in items if i['key'] == key]
        if len(hits) == 1 and not hits[0].get('sample') and hits[0].get('visible'):
            return hits[0]

    def flag(item, code, **data):
        sample['findings'].append(dict(ref=item['ref'], code=code, kind='review', **data))

    targets = (DETAILS, BUTTON) if page in AUTH else (TOGGLE,) if page in SETTINGS else (RESET,)
    for key in targets:
        i = unique(key)
        if not i or i['visible'] != i['box']:
            continue
        mask = edges(pixel, i['pixels'], frame['pixels'], frame['scale'])
        i['stroke'] = mask or '????'
        if '?' in i['stroke']:
            continue
        if key == RESET:
            i['corners'] = corners(pixel, i['pixels'], frame['scale'])
        count = mask.count('1')
        if count and step in ('', 'resize', 'compact'):
            flag(i, 'early-stroke')
        if count and step == 'pointer':
            flag(i, 'pointer-stroke')
        if count == 0 and step == 'keyboard' and i.get('focused'):
            flag(i, 'missing-stroke')
        if 0 < count < 4:
            flag(i, 'partial-stroke')

    # Only known adjacent elements. Never compare a wrapper with its children.
    pairs = []
    if page in AUTH:
        pairs = [(ICON, 'polkit/message', 0, 8), (FIELD, DETAILS, 1, 12),
                 (BUTTON, 'dialog/response/authenticate', 0, 8)]
    elif page in SETTINGS:
        pairs = [('probe/0/0/text', TOGGLE, 0, 12), ('probe/0/1/text', 'key/duration', 0, 12)]
    for first, last, axis, expected in pairs:
        left, right = unique(first), unique(last)
        if not left or not right or any(i['visible'] != i['box'] for i in (left, right)):
            continue
        a, b = left['box'], right['box']
        cross = 1-axis
        if min(a[cross]+a[cross+2], b[cross]+b[cross+2]) <= max(a[cross], b[cross]):
            continue
        gap = round(b[axis]-a[axis]-a[axis+2], 2)
        right['spacing'] = dict(peer=first, gap=gap, expected=expected)
        if gap < 0 and b[axis]+b[axis+2] > a[axis]:
            flag(right, 'pair-overlap', delta=gap)
        elif abs(gap-expected) > 1:
            flag(right, 'pair-gap', delta=round(gap-expected, 2))
        if page in SETTINGS:
            row = unique(first.removesuffix('/text'))
            if not row or row['visible'] != row['box']:
                continue
            x, _, width, _ = row['box']
            diff = round(x+width-b[0]-b[2]-(a[0]-x), 2)
            right['spacing']['imbalance'] = diff
            if abs(diff) > 1:
                flag(right, 'uneven-inset', delta=diff)
