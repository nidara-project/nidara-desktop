# SPDX-License-Identifier: GPL-3.0-or-later
import json
import unittest
from unittest.mock import patch

import reconcile
import visibility


def records():
    return [dict(ref='1.1', role='list box', name='Records', box=[0, 0, 120, 60], setsize=5000),
            dict(ref='1.1.1', role='list item', posinset=1, setsize=5000, box=[0, 0, 120, 30],
                 states=['selected', 'showing']),
            dict(ref='1.1.2', role='list item', posinset=2, setsize=5000, box=[0, 30, 120, 30],
                 states=['showing']),
            dict(ref='1.1.3', role='list item', posinset=3, setsize=5000, box=[0, 60, 120, 30],
                 states=[]),
            dict(ref='1.2.1', role='list item', posinset=1, setsize=20, states=['selected'])]


class Lists(unittest.TestCase):
    def examine(self, nodes, step='initial'):
        findings = []
        result = visibility.records(nodes, [120, 50], step, findings)
        return result, [f['code'] for f in findings]

    def test_numeric_metadata_only(self):
        attrs = dict(posinset='42', setsize='5000', title='private')
        self.assertEqual(visibility.list_attributes(attrs), dict(posinset=42, setsize=5000))
        self.assertFalse(visibility.list_attributes(dict(setsize='-1', posinset='1'*200)))

    def test_virtualization_and_clip(self):
        nodes = records()
        result, codes = self.examine(nodes)
        self.assertFalse(codes)
        self.assertEqual(result, dict(ref='1.1', total=5000, published=3, showing=2, full=1,
                                      partial=1, selected=[1], target='1.1.1'))
        self.assertEqual(nodes[3]['extent'], 'outside')
        self.assertNotIn('extent', nodes[4])

    def test_wrong_range_and_selection(self):
        nodes = records()
        nodes[2]['posinset'] = 1
        nodes[3].pop('setsize')
        self.assertEqual(self.examine(nodes, 'end')[1],
                         ['list-size', 'list-positions', 'list-selection'])
        nodes = records()
        nodes[1]['box'][1] = 61
        self.assertEqual(self.examine(nodes)[1], ['list-selection'])
        self.assertIn('list-window', self.examine(records()[:1])[1])
        self.assertIn('list-window', self.examine(records() + records()[1:4]*6)[1])
        with self.assertRaises(RuntimeError):
            self.examine([])

    def test_end_and_home(self):
        nodes = records()[:2]
        nodes[1]['posinset'] = 5000
        self.assertFalse(self.examine(nodes, 'end')[1])
        self.assertEqual(self.examine(nodes, 'home')[1], ['list-selection'])
        nodes[1]['posinset'] = 1
        self.assertFalse(self.examine(nodes, 'home')[1])


class Agent(unittest.TestCase):
    def test_coverage_excludes_decorations_and_hidden_nodes(self):
        visible = dict(kind='control', visible=[1, 1, 30, 30])
        items = [visible, dict(visible, presentation=True), dict(visible, visible=None),
                 dict(visible, kind='icon')]
        sample = dict(kit=dict(views=dict(page=items)), frame=dict(agent='disabled'),
                      nodes=[dict(kit='kit/page/0', states=['showing', 'focusable']),
                             dict(states=[], actions=['click'])])
        self.assertEqual(visibility.coverage(sample), dict(showing=1, linked=1, eligible=1, hidden=1))
        sample['frame']['agent'] = 'observed'
        self.assertEqual(visibility.coverage(sample)['agent'], 0)

    def test_shared_match_and_focusable_without_actions(self):
        node = dict(ref='1', states=['showing', 'focusable'], role='entry', actions=[], box=[1, 2, 3, 4])
        hit = dict(role='button', actions=[], box=node['box'])
        findings = []
        reconcile.compare_agent([node, dict(node, ref='2')], [hit], findings)
        self.assertEqual([f['code'] for f in findings], ['agent-ambiguous']*2)
        self.assertNotIn('agent', node)
        reconcile.compare_agent([node], [hit], findings)
        self.assertEqual(findings[-1]['code'], 'agent-role')

    @patch('reconcile.subprocess.run')
    def test_reject_ambiguous_partial_and_unusable_projection(self, run):
        row = dict(window='Gallery', bounds=dict(x=1, y=2, w=3, h=4), role='entry', actions=['click'])
        for rows in ([row]*500, [row, dict(row, window='Other')], [dict(row, bounds={})],
                     [dict(row, states=12)], [None]):
            run.return_value.stdout = json.dumps(dict(source='atspi', app='nidara-kit-gallery',
                                                      count=len(rows), nodes=rows))
            self.assertEqual(reconcile.agent_projection(), ('incomplete', []))
        run.return_value.stdout = json.dumps(dict(source='atspi', app='nidara-kit-gallery',
                                                  count=1, nodes=[row]))
        with patch('reconcile.time.monotonic', side_effect=[10, 14]):
            self.assertEqual(reconcile.agent_projection(), ('incomplete', []))
