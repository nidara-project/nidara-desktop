# SPDX-License-Identifier: GPL-3.0-or-later
import unittest

import kitrules as k


def item(key, kind, box, parent=None, **extra):
    return dict(dict(key=key, kind=kind, box=box, visible=box, parent=parent, ref=f'kit/page/{key}',
                     pixels=box, enabled=True, sample=None), **extra)


def codes(findings):
    return sorted(f['code'] for f in findings)


def canvas(paint):
    """A pixel source from {(x, y): colour}; grey elsewhere."""
    return lambda x, y: paint.get((x, y), (40, 40, 48))


class Geometry(unittest.TestCase):
    def test_a_button_far_wider_than_its_label_is_stretched(self):
        items = [item('wide', 'control', [0, 0, 600, 32], role='Button'),
                 item('label', 'text', [270, 8, 60, 16], parent=0),
                 item('fit', 'control', [0, 40, 100, 32], role='Button'),
                 item('label2', 'text', [20, 48, 60, 16], parent=2),
                 item('tile', 'control', [0, 80, 208, 158], role='Button'),
                 item('title', 'text', [74, 210, 60, 18], parent=4)]
        findings = []
        k.stretched(items, findings)
        self.assertEqual([f['ref'] for f in findings], ['kit/page/wide'])
        self.assertEqual(findings[0]['delta'], 540)

    def test_a_chosen_entry_scrolled_out_of_its_visible_list(self):
        def entry(i, *states, box=None):
            return dict(ref=f'1.2.{i}', role='toggle button', name=str(i),
                        box=list(box or (0, 40*i, 200, 36)),
                        states=['visible', *states])
        nodes = [entry(1, 'showing'), entry(2, 'showing'), entry(3, 'checked')]
        findings = []
        k.hidden_selection(nodes, findings)
        self.assertEqual([f['ref'] for f in findings], ['1.2.3'])
        # A closed dropdown: nothing shows and its options have no box.
        closed = [entry(i, box=(0, 0, 0, 0)) for i in (1, 2)] + [entry(3, 'selected', box=(0, 0, 0, 0))]
        findings = []
        k.hidden_selection(closed, findings)
        self.assertEqual(findings, [])
        # On screen: nothing to report.
        findings = []
        k.hidden_selection([entry(1, 'showing'), entry(2, 'showing'), entry(3, 'checked', 'showing')], findings)
        self.assertEqual(findings, [])

    def test_stacked_controls_that_end_together_start_together(self):
        items = [item('a', 'control', [100, 0, 500, 18], role='Slider'),
                 item('b', 'control', [120, 30, 480, 18], role='Slider'),
                 item('c', 'control', [120, 60, 480, 18], role='Slider')]
        findings = []
        k.uneven_start(items, findings)
        self.assertEqual([(f['ref'], f['delta']) for f in findings], [('kit/page/b', 20)])


    def test_text_a_person_should_never_read(self):
        names = ['Lets `nidara-mcp` serve tools', 'en_US.UTF-8', 'es_ES', '1.00',
                 'English (United States)', 'Text size 100%', 'Version 0.14.1', 'mail_to']
        nodes = [dict(ref=str(i), name=n) for i, n in enumerate(names)]
        findings = []
        k.raw_text(nodes, findings)
        self.assertEqual([names[int(f['ref'])] for f in findings], names[:4])


class Pixels(unittest.TestCase):
    def test_an_icon_slot_with_nothing_in_it(self):
        drawn = {(x, y): (230, 230, 230) for x in range(24, 30) for y in range(4, 10)}
        items = [item('empty', 'icon', [0, 0, 20, 20]), item('glyph', 'icon', [20, 0, 20, 20]),
                 item('tick', 'icon', [40, 0, 14, 14]), item('day', 'icon', [0, 40, 46, 28])]
        findings = []
        k.blank_icons(items, canvas(drawn), [100, 100], findings)
        self.assertEqual([f['ref'] for f in findings], ['kit/page/empty'])

    def test_a_hover_sample_painted_like_its_resting_control(self):
        items = [item('rest', 'control', [0, 0, 10, 10], role='Toggle'),
                 item('hover', 'control', [0, 20, 10, 10], role='Toggle', sample='Hover'),
                 item('press', 'control', [0, 40, 10, 10], role='Toggle', sample='Press')]
        pressed = {(x, y): (90, 90, 120) for x in range(10) for y in range(40, 50)}
        findings = []
        k.states_alike(items, canvas(pressed), [100, 100], findings)
        self.assertEqual([f['ref'] for f in findings], ['kit/page/hover'])

    def test_a_disabled_control_in_the_enabled_colours(self):
        accent, white = (40, 120, 250), (255, 255, 255)

        items = [item('on', 'control', [0, 0, 30, 5], role='Slider'),
                 item('off', 'control', [0, 10, 26, 5], role='Slider', enabled=False),
                 item('dim', 'control', [0, 20, 26, 5], role='Slider', enabled=False),
                 item('well', 'control', [0, 10, 26, 5], role='Slider', enabled=False,
                      presentation=True)]
        paint = {**{(x, 2): accent for x in range(20)}, (20, 2): white,
                 **{(x, 12): accent for x in range(15)}, (15, 12): white,
                 **{(x, 22): (90, 110, 140) for x in range(15)}, (15, 22): (150, 150, 150)}
        findings = []
        k.states_alike(items, canvas(paint), [100, 100], findings)
        self.assertEqual([(f['ref'], f['state']) for f in findings], [('kit/page/off', 'Disabled')])


if __name__ == '__main__':
    unittest.main()
