# SPDX-License-Identifier: GPL-3.0-or-later
"""Read pixels only in the known synthetic Settings and mock Polkit samples."""
import base64
import io
import math
import struct
import sys

AUTH = {'auth', 'auth-long', 'auth-long-dark'}
SETTINGS = {'settings', 'settings-long', 'settings-long-dark'}
FIELD = 'polkit/input/mock'
BUTTON = 'dialog/response/cancel'
ICON = 'polkit/icon'
HEADING = 'probe/0/title'
ROW = 'probe/0/0/title'
RULE = 'field-capsule'


def distance(a, b):
    return max(abs(i-j) for i, j in zip(a, b, strict=True))


def background(pixel, rect):
    """Require a uniform strip immediately outside the left and right edges."""
    x, y, w, h = rect
    bg = pixel(x-2, y)
    if any(distance(pixel(u, v), bg) > 2
           for u in (x-2, x+w+1) for v in range(y, y+h)):
        return None
    return bg


def aligned_contour(pixel, rect, height):
    """Locate both edges independently of the shape, allowing one pixel of snapping."""
    x, y, w, h = rect
    bg = background(pixel, rect)
    if bg is None or y < 1 or y+h >= height or h < 20:
        return None

    def shift(v, direction):
        contrasts = [distance(pixel(x+w//2, v+j*direction), bg) for j in (-1, 0, 1)]
        threshold = max(5, max(contrasts)/2)
        return next((j for j, c in zip((-1, 0, 1), contrasts) if c >= threshold), None)

    start = shift(y, 1)
    end = shift(y+h-1, -1)
    if start is None or end is None or start != -end:
        return None
    result = contour(pixel, [x, y+start, w, h])
    if result is not None:
        result['shift_y_px'] = start
    return result


def contour(pixel, rect):
    """Compare four outer edge profiles to semicircular ends, in physical pixels."""
    x, y, w, h = rect
    r = h / 2
    if w < 2*h or h < 20:
        return None
    bg = background(pixel, rect)
    if bg is None:
        return None
    errors = []
    for u, dx in ((x, 1), (x+w-1, -1)):
        for v, dy in ((y, 1), (y+h-1, -1)):
            offsets = []
            for k in range(h//2):
                edge = next((j for j in range(math.ceil(r)+2)
                             if distance(pixel(u+dx*j, v+dy*k), bg) >= 5), None)
                if edge is None:
                    return None
                offsets.append(edge)
            # A rounded end approaches its vertical edge towards mid-height.
            if offsets[-1] > 1 or any(b > a+1 for a, b in zip(offsets, offsets[1:])):
                return None
            expected = [r - math.sqrt(r*r - (r-k-.5)**2) for k in range(len(offsets))]
            errors.append(math.sqrt(sum((a-b)**2 for a, b in zip(offsets, expected)) / len(offsets)))
    if max(errors)-min(errors) > 1:
        return None
    return dict(capsule=max(errors) <= 1, error_px=round(max(errors), 2))


def ink(pixel, rect):
    """Tight high-contrast bounds inside one isolated label or monochrome icon."""
    x, y, w, h = rect
    bg = background(pixel, rect)
    if bg is None:
        return None
    xs, ys = [], []
    for v in range(y, y+h):
        for u in range(x, x+w):
            if distance(pixel(u, v), bg) >= 64:
                xs.append(u)
                ys.append(v)
    if len(xs) < 4:
        return None
    return dict(ink_px=[min(xs), min(ys), max(xs)-min(xs)+1, max(ys)-min(ys)+1])


def decode(sample):
    data = base64.b64decode(sample['image'], validate=True)
    if (data[:8] != b'\x89PNG\r\n\x1a\n' or len(data) < 24
            or list(struct.unpack('>II', data[16:24])) != sample['frame']['pixels']):
        raise ValueError('Screenshot dimensions differ from inspector output')
    import cairo
    surface = cairo.ImageSurface.create_from_png(io.BytesIO(data))
    if surface.get_format() not in (cairo.FORMAT_ARGB32, cairo.FORMAT_RGB24):
        raise ValueError('Expected a 32-bit Cairo image')
    stride = surface.get_stride()
    data = surface.get_data()
    start = int(sys.byteorder == 'big')

    def pixel(x, y):
        pos = stride*y + 4*x + start
        return data[pos:pos+3]

    return pixel


def analyze(sample):
    page = sample['page'].partition('/')[0]
    if page not in AUTH | SETTINGS or not sample.get('kit'):
        return
    if any(n['role'] == 'password text' or 'protected' in n['states'] for n in sample['nodes']):
        raise ValueError('Protected content in fixture')
    items = sample['kit']['views']['page']
    keys = (ICON, FIELD, BUTTON) if page in AUTH else (HEADING, ROW)
    width, height = sample['frame']['pixels']
    pixel = decode(sample)
    results = {}
    sample['findings'] = [f for f in sample['findings'] if f['code'] != RULE]
    for key in keys:
        hits = [i for i in items if i['key'] == key]
        if len(hits) != 1:
            results[key] = 'missing'
            continue
        item, = hits
        item.pop('paint', None)
        x, y, w, h = item['pixels']
        if (item['visible'] != item['box'] or min(w, h) <= 0 or x < 2 or y < 0
                or x+w+2 > width or y+h > height):
            results[key] = 'clipped'
            continue
        if key in (FIELD, BUTTON):
            value = aligned_contour(pixel, item['pixels'], height)
        else:
            value = ink(pixel, item['pixels'])
        if value is None:
            results[key] = 'uncertain'
            continue
        results[key] = 'measured'
        item['paint'] = value
        if key == FIELD and value['capsule']:
            sample['findings'].append(dict(ref=item['ref'], code=RULE, kind='review'))
    if results.get(HEADING) == results.get(ROW) == 'measured':
        paint = {i['key']: i['paint'] for i in items if i.get('paint')}
        offset = paint[ROW]['ink_px'][0] - paint[HEADING]['ink_px'][0]
        paint[HEADING]['inset'] = round(offset / sample['frame']['scale'], 2)
    sample['frame']['paint'] = results
