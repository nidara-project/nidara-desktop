# SPDX-License-Identifier: GPL-3.0-or-later
import json
import tempfile
import unittest
from pathlib import Path

import review
import suite


def sample(page='auth', scale=1, ref='kit/page/0', key='details'):
    item = dict(key=key, ref=ref, focused=True, visible=[0, 0, 20, 20], ring_requested=True)
    return dict(page=page, frame=dict(scale=scale, pid=99999), kit=dict(views=dict(page=[item])),
                nodes=[dict(ref='1.2', kit=ref, name='fixture label', role='button', states=[])],
                findings=[dict(code='ring-clipped', kind='review', ref='1.2')])


class Review(unittest.TestCase):
    def test_group_by_key_across_scales_and_ref_changes(self):
        samples = [sample(), sample('auth/resize', 1.25, 'kit/page/7'), sample('settings')]
        groups = review.summarize(samples)
        self.assertEqual([len(g['occurrences']) for g in groups], [2, 1])
        self.assertEqual(groups[0]['key'], 'details')
        self.assertEqual(groups[0]['occurrences'][1]['link'], '#page=auth%2Fresize&scale=1.25&ref=1.2')
        self.assertNotIn('fixture label', str(groups))
        self.assertNotIn('99999', str(groups))

    def test_window_controls_are_one_group_per_run(self):
        samples = []
        for page in ('auth', 'settings', 'button'):
            s = sample(page)
            s['findings'] = [dict(code='window-controls', kind='review', ref='hyalo')]
            samples.append(s)
        groups = review.summarize(samples)
        self.assertEqual(len(groups), 1)
        self.assertEqual(groups[0]['family'], 'hyalo')
        self.assertEqual(len(groups[0]['occurrences']), 3)

    def test_missing_and_ambiguous_keys_stay_local(self):
        a, b = sample(), sample(scale=2)
        a['kit'] = None
        b['kit']['views']['page'].append(dict(key='details', ref='kit/page/2'))
        groups = review.summarize([a, b])
        self.assertEqual([g['view'] for g in groups], ['local', 'local'])

    def test_reference_never_crosses_scale(self):
        samples = [sample('settings'), sample('settings-long'), sample('settings-long', 2),
                   sample('auth/pointer'), sample('auth/keyboard'), sample('auth/resize')]
        review.summarize(samples)
        self.assertEqual([s['compare'] for s in samples],
                         [None, 'settings', None, 'auth/resize', 'auth/pointer', None])
        self.assertIn('Detalles', samples[4]['reproduce'])

    def test_sequence_omits_simulated_and_hidden_focus(self):
        a, b, c = sample(), sample('auth/resize'), sample('auth/pointer')
        a['kit']['views']['page'][0]['sample'] = 'Focus'
        b['kit']['views']['page'][0]['visible'] = None
        c['kit']['views']['page'][0]['ring_requested'] = False
        review.summarize([c, b, a, sample(scale=2)])
        steps = a['sequence']
        self.assertEqual([len(s['controls']) for s in steps], [0, 0, 1])
        self.assertFalse(steps[2]['controls'][0]['ring'])

    def test_duplicate_and_protected_samples_fail(self):
        with self.assertRaisesRegex(ValueError, 'Duplicate'):
            review.summarize([sample(), sample()])
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for role, states in [('password text', []), ('entry', ['protected'])]:
                s = sample()
                s['nodes'][0].update(role=role, states=states)
                (root / 'index.html').write_text('<script type="application/json" id="data">'
                                                + json.dumps([s]) + '</script>')
                with self.assertRaisesRegex(ValueError, 'Protected'):
                    review.load_run(root)

    def test_round_trip_payloads_are_inert(self):
        s = sample(key='</script><script>bad()</script>/*DATA*/')
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            review.write_report(root, [s])
            self.assertNotIn('<script>bad()', (root / 'index.html').read_text())
            self.assertNotIn('/*SUITE*/', (root / 'index.html').read_text())
            self.assertEqual(json.loads((root / 'coverage.json').read_text())['expected'],
                             len(list(suite.expected())))
            self.assertEqual(review.load_run(root), [s])
            self.assertEqual(json.loads((root / 'findings.json').read_text())[0]['key'],
                             s['kit']['views']['page'][0]['key'])
