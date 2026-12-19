# SPDX-License-Identifier: GPL-3.0-or-later
import base64
import unittest
from unittest.mock import patch

import changes
import paint


def shape(radius, shade=20, inverted=False):
    """Opaque test rectangle with circular corners on a uniform background."""
    def pixel(x, y):
        dx = max(0, radius-x-.5, x+.5-(96-radius))
        dy = max(0, radius-y-.5, y+.5-(32-radius))
        value = shade if dx*dx+dy*dy <= radius*radius else 0
        return (255-value if inverted else value,)*3
    return pixel


def item(key, rect):
    return dict(ref=key, key=key, visible=rect, box=rect, pixels=rect)


def fixture(*items):
    return dict(page='auth', frame=dict(pixels=[200, 80], size=[200, 80], scale=1),
                kit=dict(views=dict(page=list(items))), nodes=[], findings=[])


class Paint(unittest.TestCase):
    def test_round_and_rectangular_controls(self):
        for dark in (True, False):
            for radius, expected in ((0, False), (8, False), (16, True)):
                value = paint.contour(shape(radius, inverted=dark), [0, 0, 96, 32])
                self.assertEqual(value['capsule'], expected)

    def test_register_edges_before_fitting(self):
        for radius in (8, 16):
            for shift in (-1, 0, 1):
                def pixel(x, y):
                    return shape(radius)(x, y-4-shift)
                result = paint.aligned_contour(pixel, [0, 4, 96, 32], 40)
                self.assertEqual(result['shift_y_px'], shift)
                self.assertEqual(result['capsule'], radius == 16)
        self.assertIsNone(paint.aligned_contour(shape(16), [0, 1, 96, 30], 40))

    def test_uncertain_evidence(self):
        self.assertIsNone(paint.contour(shape(16, 3), [0, 0, 96, 32]))
        self.assertIsNone(paint.contour(shape(16), [0, 0, 32, 32]))
        def mixed(x, y):
            return shape(16 if x < 48 else 4)(x, y)
        self.assertIsNone(paint.contour(mixed, [0, 0, 96, 32]))
        self.assertIsNone(paint.ink(lambda x, y: (x, y, 0), [2, 2, 8, 8]))
        self.assertIsNone(paint.ink(shape(8, 20), [0, 0, 96, 32]))

    def test_ink_inset_uses_physical_origin_and_scale(self):
        title = item(paint.HEADING, [4, 2, 100, 8])
        row = item(paint.ROW, [16, 22, 100, 8])
        sample = fixture(title, row)
        sample.update(page='settings-long')
        sample['frame']['scale'] = 1.25
        def pixel(x, y):
            first = 6 if y < 15 else 20
            return (180 if first <= x < first+12 else 0,)*3
        with patch('paint.decode', return_value=pixel):
            paint.analyze(sample)
        self.assertEqual(title['paint'], dict(ink_px=[6, 2, 12, 8], inset=11.2))

    def test_clipping_and_replay(self):
        field = item(paint.FIELD, [4, 2, 96, 32])
        sample = fixture(field)
        with patch('paint.decode', return_value=lambda x, y: shape(16)(x-4, y-2)):
            paint.analyze(sample)
            paint.analyze(sample)
            self.assertEqual([f['code'] for f in sample['findings']], [paint.RULE])
            field['visible'] = [4, 2, 96, 18]
            paint.analyze(sample)
            self.assertNotIn('paint', field)
            self.assertEqual(sample['frame']['paint'][paint.FIELD], 'clipped')
            self.assertFalse(sample['findings'])

    def test_protected_and_unlisted(self):
        sample = fixture()
        sample['nodes'] = [dict(role='password text', states=[])]
        with patch('paint.decode') as decode:
            with self.assertRaisesRegex(ValueError, 'Protected'):
                paint.analyze(sample)
            sample['page'] = 'entry'
            paint.analyze(sample)
            decode.assert_not_called()

    def test_missing_paint_is_not_a_fix(self):
        sample = fixture()
        left = dict(paint=dict(capsule=True, error_px=.1))
        right = dict(paint=dict(capsule=False, error_px=3.1))
        self.assertIsNone(changes.comparable(sample, sample, left, right, paint.RULE))
        self.assertEqual(changes.comparable(sample, sample, left, dict(ref='x'), paint.RULE), 'pixels')
        self.assertEqual(changes.measurement(left, {}), dict(error_px=.1))

    def test_image_size(self):
        sample = fixture()
        sample['image'] = base64.b64encode(b'\x89PNG\r\n\x1a\n'+bytes(16))
        with self.assertRaisesRegex(ValueError, 'dimensions'):
            paint.decode(sample)
