# SPDX-License-Identifier: GPL-3.0-or-later
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import reconcile as r


def control(**fields):
    box = [10.5, 20, 35, 40]
    return dict(dict(kind='control', box=box, visible=box, presentation=False, focused=False,
                     sample=None, ring_requested=False), **fields)


def node():
    return dict(box=[11, 20, 35, 40], states=['showing'], actions=['click'], role='button', ref='1.3')


def kit(*items):
    return {'views': {'page': list(items)}}


class Compare(unittest.TestCase):
    def test_a_shared_log_skips_the_other_surfaces(self):
        with tempfile.TemporaryDirectory() as d:
            def record(page, views):
                return 'KIT_GEOMETRY ' + json.dumps(dict(pid=7, page=page, commit=1, views=views))
            (Path(d) / 'client.log').write_text(
                record('bar', dict(page=[1])) + '\n' + record('dock', dict(page=[2])) + '\n')
            self.assertEqual(r.kit_frame(Path(d), 7, 'bar', shared=True)['views'], dict(page=[1]))
            with self.assertRaises(RuntimeError):
                r.kit_frame(Path(d), 7, 'bar')

    def test_a_repaint_with_the_same_geometry_is_settled(self):
        with tempfile.TemporaryDirectory() as d:
            log = Path(d) / 'client.log'
            def record(commit):
                return 'KIT_GEOMETRY ' + json.dumps(dict(pid=7, page='waiting', commit=commit,
                                                         views=dict(page=[])))
            log.write_text(record(1) + '\n')
            first = r.kit_frame(Path(d), 7, 'waiting')
            log.write_text(record(1) + '\n' + record(2) + '\n')
            self.assertEqual(first, r.kit_frame(Path(d), 7, 'waiting'))

    def test_pairing_uses_bounds_and_rejects_reuse(self):
        findings, a, b = [], node(), control()
        r.correlate(kit(b), [a], findings)
        self.assertEqual((a['kit'], b['atspi']), ('kit/page/0', '1.3'))
        self.assertEqual(findings, [])
        r.correlate(kit(control(), control()), [node()], findings)
        self.assertEqual([x['code'] for x in findings], ['ambiguous-control']*2)

    def test_a_disabled_control_pairs_with_a_node_that_offers_nothing(self):
        findings, inert = [], dict(node(), actions=[])
        r.correlate(kit(control(enabled=False)), [inert], findings)
        self.assertEqual(findings, [])
        r.correlate(kit(control()), [dict(inert)], findings)
        self.assertEqual([x['code'] for x in findings], ['kit-only'])

    def test_missing_and_decorative(self):
        findings = []
        r.correlate(kit(control(), control(presentation=True), control(visible=None)), [], findings)
        self.assertEqual([x['code'] for x in findings], ['kit-only'])

    def test_focus_mismatch(self):
        findings = []
        r.correlate(kit(control(focused=True)), [node()], findings)
        self.assertEqual(findings[0]['code'], 'focus-mismatch')

    def test_pointer_and_simulated_focus(self):
        findings = []
        sample = control(ref='fixture', sample='Focus', ring_requested=True)
        r.focus_checks(kit(sample, control()), 'pointer', findings)
        self.assertFalse(findings)
        r.focus_checks(kit(control(ref='actual', ring_requested=True)), 'pointer', findings)
        self.assertEqual(findings[0]['code'], 'pointer-ring')

    def test_keyboard_outline_clipping(self):
        findings = []
        item = control(ref='key', focused=True, ring_requested=True)
        r.focus_checks(kit(item), 'keyboard', findings)
        self.assertEqual(findings.pop()['code'], 'no-key-ring')
        item.update(ring=[6, 16, 43, 48], ring_visible=item['box'])
        r.focus_checks(kit(item), 'keyboard', findings)
        self.assertEqual(findings.pop()['code'], 'ring-clipped')
        item['ring_visible'] = item['ring']
        r.focus_checks(kit(item), 'keyboard', findings)
        self.assertFalse(findings)
        with self.assertRaises(RuntimeError):
            r.focus_checks(kit(control()), 'keyboard', findings)

    def test_agent_actions_and_ambiguity(self):
        findings = []
        hit = dict(box=node()['box'], actions=['click'], role='push button')
        for projection in [[hit], [], [hit, hit], [dict(hit, actions=[])]]:
            r.compare_agent([node()], projection, findings)
        self.assertEqual([f['code'] for f in findings],
                         ['agent-missing', 'agent-ambiguous', 'agent-actions'])

    @patch('reconcile.subprocess.run')
    def test_agent_disabled_or_partial_is_not_negative_evidence(self, run):
        run.return_value.stdout = '{"error":"computer-use is disabled"}'
        self.assertEqual(r.agent_projection(), ('disabled', []))
        run.return_value.stdout = '{"nodes":[],"count":3}'
        self.assertEqual(r.agent_projection(), ('incomplete', []))
        row = dict(window='Gallery', bounds=dict(x=1, y=2, w=3, h=4), role='button', actions=['click'], text='secret')
        run.return_value.stdout = json.dumps(dict(nodes=[row], count=1, source='atspi', app='nidara-kit-gallery'))
        self.assertEqual(r.agent_projection(), ('observed', [
            dict(box=[1, 2, 3, 4], role='button', actions=['click'])]))

    def test_reject_stale_trace(self):
        with tempfile.TemporaryDirectory() as d:
            directory = Path(d)
            (directory/'client.log').write_text('KIT_GEOMETRY {"pid":4,"page":"button"}\nKIT_GEOMETRY {')
            self.assertEqual(r.kit_frame(directory, 4, 'button')['pid'], 4)
            with self.assertRaises(RuntimeError):
                r.kit_frame(directory, 5, 'button')
            with self.assertRaises(RuntimeError):
                r.kit_frame(directory, 4, 'dropdown')


if __name__ == '__main__':
    unittest.main()
