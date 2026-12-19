# SPDX-License-Identifier: GPL-3.0-or-later
import unittest

import changes
import interaction as probe
from test_paint import fixture, item


def stroke(scale, mask, contrast=180):
    def pixel(x, y):
        distances = (20*scale-y, x-60*scale+1, y-44*scale+1, 20*scale-x)
        hit = any(enabled == '1' and 2*scale < d <= 4*scale
                  for enabled, d in zip(mask, distances, strict=True))
        return (contrast if hit else 0,)*3
    return pixel


def codes(sample, pixel):
    probe.analyze(sample, pixel)
    return [f['code'] for f in sample['findings']]


class Interaction(unittest.TestCase):
    def test_sides_and_scales(self):
        for scale in (1, 1.25, 2):
            for mask in ('0000', '1111', '1000', '0101', '0010'):
                rect = [round(scale*n) for n in (20, 20, 40, 24)]
                self.assertEqual(probe.edges(stroke(scale, mask), rect, [200, 120], scale), mask)

    def test_partial_before_keyboard_and_replay(self):
        control = item(probe.DETAILS, [20, 20, 40, 24])
        sample = fixture(control)
        for _ in range(2):
            self.assertEqual(codes(sample, stroke(1, '1000')), ['early-stroke', 'partial-stroke'])
        sample['page'] = 'auth/pointer'
        self.assertEqual(codes(sample, stroke(1, '1111')), ['pointer-stroke'])
        self.assertFalse(codes(sample, stroke(1, '0000')))
        sample['page'] = 'auth/keyboard'
        control['focused'] = True
        self.assertEqual(codes(sample, stroke(1, '0000')), ['missing-stroke'])
        self.assertFalse(codes(sample, stroke(1, '1111')))

    def test_uncertain_protected_edges_and_simulated_focus(self):
        control = item(probe.RESET, [20, 20, 40, 24])
        control['focused'] = True
        sample = fixture(control)
        sample['page'] = 'constraints/keyboard'
        self.assertFalse(codes(sample, stroke(1, '1111', 18)))
        self.assertEqual(control['stroke'], '????')
        sample['frame']['pixels'] = [60, 44]
        self.assertFalse(codes(sample, lambda *_: self.fail('out of bounds')))
        control['sample'] = 'focus'
        self.assertFalse(codes(sample, stroke(1, '0000')))
        self.assertNotIn('stroke', control)

    def test_corner_remnants_with_side_midpoints_clipped(self):
        control = item(probe.RESET, [20, 20, 40, 24])
        control['focused'] = True
        sample = fixture(control)
        sample['page'] = 'constraints/keyboard'

        def fragments(x, y):
            return (180 if x in (21, 22, 57, 58) and y in (21, 22, 41, 42) else 0,)*3

        self.assertEqual(codes(sample, fragments), ['missing-stroke'])
        self.assertEqual(control['corners'], 4)
        sample['page'] = 'constraints/pointer'
        self.assertFalse(codes(sample, stroke(1, '0000')))
        self.assertEqual(control['corners'], 0)

    def test_neighbor_gap_overlap_and_clipping(self):
        icon = item(probe.ICON, [10, 10, 16, 20])
        label = item('polkit/message', [34, 10, 100, 20])
        sample = fixture(icon, label)
        self.assertFalse(codes(sample, None))
        self.assertEqual(label['spacing']['gap'], 8)
        label['box'][0] = 38
        self.assertEqual(codes(sample, None), ['pair-gap'])
        label['box'][0] = 24
        self.assertEqual(codes(sample, None), ['pair-overlap'])
        label['visible'] = [24, 10, 80, 20]
        self.assertFalse(codes(sample, None))
        self.assertNotIn('spacing', label)
        label['visible'] = label['box']
        label['box'][1] = 30
        self.assertFalse(codes(sample, None))

    def test_row_margins_and_duplicate_targets(self):
        row = item('probe/0/0', [0, 0, 100, 60])
        text = item('probe/0/0/text', [12, 20, 36, 20])
        toggle = item(probe.TOGGLE, [60, 20, 28, 20])
        sample = fixture(row, text, toggle)
        sample['page'] = 'settings'
        self.assertFalse(codes(sample, stroke(1, '0000')))
        row['box'][2] += 4
        self.assertEqual(codes(sample, stroke(1, '0000')), ['uneven-inset'])
        sample['kit']['views']['page'].append(toggle.copy())
        self.assertFalse(codes(sample, None))
        self.assertNotIn('stroke', toggle)

    def test_unknown_is_not_fixed(self):
        sample = fixture()
        known = dict(stroke='1111', focused=True)
        for other in (dict(stroke='?111'), dict(ref='x')):
            self.assertEqual(changes.comparable(sample, sample, known, other, 'early-stroke'), 'pixels')
        self.assertEqual(changes.comparable(sample, sample, known, dict(stroke='0000'),
                                            'missing-stroke'), 'focus')
        self.assertEqual(changes.comparable(sample, sample, known, known, 'pair-gap'), 'reference')
