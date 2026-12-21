# SPDX-License-Identifier: GPL-3.0-or-later
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import inspector as tool


def control(**changes):
    node = dict(ref='1.2', name='Open', role='button', box=[10, 10, 60, 30],
                states=['showing', 'enabled', 'focusable'], actions=['click'])
    return {**node, **changes}


class Rules(unittest.TestCase):
    def codes(self, node, controls=None):
        return [f['code'] for f in tool.audit([node], [0, 0, 100, 100], controls)]

    def test_bounds_and_scroll(self):
        for box, expected in [
            ([0, 0, 100, 100], []),
            ([30, 20, 0, 10], ['empty-bounds']),
            ([100, 20, 30, 10], ['outside-window']),
            ([-2, 0, 5, 10], ['partial-clip']),
        ]:
            self.assertEqual(self.codes(control(box=box)), expected)
        self.assertEqual(self.codes(control(states=['visible'], box=[0, 200, 30, 30])), [])

    def test_scrolling_explains_a_cut_at_the_pane_edge(self):
        def audit(pane_box, box=(10, 90, 40, 30)):
            pane = dict(ref='1.1', name='', role='scroll pane', box=pane_box,
                        states=['showing', 'enabled'], actions=[])
            child = control(ref='1.1.4', box=list(box))
            return [f['code'] for f in tool.audit([pane, child], [0, 0, 100, 100], None)]
        self.assertEqual(audit([0, 0, 100, 100]), [])
        # Panes scroll vertically: content wider than the window is cut, not scrolled.
        self.assertEqual(audit([0, 0, 100, 100], (80, 40, 40, 20)), ['partial-clip'])
        # A pane the window itself cuts does not explain the clip.
        self.assertEqual(audit([0, 0, 100, 140]), ['partial-clip'])
        # Without a pane above it the cut is still reported.
        self.assertEqual(self.codes(control(ref='1.1.4', box=[10, 90, 40, 30])), ['partial-clip'])

    def test_only_enabled_buttons_need_actions(self):
        self.assertEqual(self.codes(control()), [])
        self.assertEqual(self.codes(control(name=' ')), ['no-name'])
        self.assertEqual(self.codes(control(actions=[])), ['no-action'])
        self.assertEqual(self.codes(control(actions=[], states=['showing', 'focusable'])), [])
        self.assertEqual(self.codes(control(role='text', actions=[])), [])

    def test_compositor_region(self):
        self.assertEqual(self.codes(control(), [10, 10, 20, 20]), [])
        self.assertEqual(self.codes(control(), [80, 10, 20, 20]), ['window-controls'])

    def test_dropdown_edge_tolerance(self):
        rows = [control(role='combo box', name=name) for name in ('Rest', 'Hover')]
        rows[1]['box'][0] += 1
        self.assertFalse(tool.check_dropdowns(rows))
        rows[1]['box'][0] += 1
        self.assertEqual(tool.check_dropdowns(rows)[0]['code'], 'dropdown-edge')
        with self.assertRaises(RuntimeError):
            tool.check_dropdowns([])

    def test_fractional_scale(self):
        self.assertEqual(tool.project([1, 0, 1, 4], [1, 2], 1.25), [3, 3, 1, 5])
        self.assertEqual(tool.snap(-2.5), -3)
        output = dict(name='nested', scale=1.25, position=[100, 0], logical_size=[1018, 551])
        window = dict(x=105, y=5, pid=42, app_id='nidara-kit-gallery', output='nested',
                      focused=True, visible=True, width=1008, height=540, id=1)
        def ipc(key):
            return {key: [output if key == 'outputs' else window]}
        frame = tool.geometry(ipc, 42, 1.25)
        self.assertEqual(frame['pixels'], [1273, 689])
        self.assertEqual(frame['origin'], [5, 5])
        with self.assertRaises(RuntimeError):
            tool.geometry(ipc, 43, 1.25)
        with self.assertRaises(RuntimeError):
            tool.geometry(ipc, 42, 1)

    def test_protected_node_is_measured_never_read(self):
        import gi
        gi.require_version('Atspi', '2.0')
        from gi.repository import Atspi
        import visibility
        root = Mock()
        root.get_role.return_value = Atspi.Role.PASSWORD_TEXT
        root.get_state_set.return_value.get_states.return_value = []
        extents = root.get_component_iface.return_value.get_extents.return_value
        extents.x, extents.y, extents.width, extents.height = 10, 20, 200, 32
        nodes = tool.snapshot(root)
        self.assertEqual(nodes[0]['box'], [10, 20, 200, 32])
        self.assertEqual((nodes[0]['name'], nodes[0]['actions']), ('', []))
        root.get_name.assert_not_called()
        root.get_n_actions.assert_not_called()
        root.get_child_count.assert_not_called()
        self.assertFalse(visibility.unsafe(nodes[0]))
        # A protected node that carries what was read is refused downstream.
        self.assertTrue(visibility.unsafe(dict(nodes[0], name='hunter2')))
        self.assertTrue(visibility.unsafe(dict(role='password text', states=[], name='', actions=[])))

    def test_changing_frames_produce_no_report(self):
        frame = dict(size=[100, 100], pixels=[100, 100])
        nodes = [control(name='Button', box=[0, 0, 100, 100])]
        count = 0

        def ipc(_, path):
            nonlocal count
            count += 1
            path.write_bytes(bytes(16) + struct.pack('>II', 100, 100) + bytes([count]))

        with tempfile.TemporaryDirectory() as d, patch.object(tool, 'geometry', return_value=frame), \
                patch.object(tool, 'snapshot', return_value=nodes), \
                patch.object(tool.time, 'monotonic', side_effect=[0, 1, 2, 11]):
            with self.assertRaisesRegex(RuntimeError, 'No stable'):
                tool.capture(Path(d), Mock(), 'button', 1, ipc, lambda _: None)
            self.assertEqual(count, 2)
            self.assertFalse(list(Path(d).iterdir()))


if __name__ == '__main__':
    unittest.main()
