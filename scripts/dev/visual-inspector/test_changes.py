# SPDX-License-Identifier: GPL-3.0-or-later
import json
import tempfile
import unittest
from pathlib import Path

import changes
import review


def sample(delta=12, ref='kit/page/7', scale=1, **fields):
    item = dict(key='heading', ref=ref, box=[12, 4, 90, 20], visible=[12, 4, 90, 20], **fields)
    findings = [] if delta is None else [dict(ref=ref, kind='review', code='heading-inset', delta=delta)]
    return dict(page='settings', frame=dict(size=[820, 490], scale=scale),
                nodes=[], kit=dict(views=dict(page=[item])), findings=findings)


def compare(a, b):
    return changes.compare(a, b, review.summarize(a), review.summarize(b))


class Changes(unittest.TestCase):
    def test_positions_and_scale(self):
        before = sample()
        for delta, status in [(12, 'same'), (4, 'changed'), (None, 'absent')]:
            after = sample(delta, ref='kit/page/19')
            row, = compare([before], [after])['rows']
            self.assertEqual(row['status'], status)
            self.assertIn('ref=kit%2Fpage%2F19', row['link'])
        diff = compare([sample(None)], [before])
        self.assertEqual(diff['counts'], {'new': 1})
        diff = compare([before], [sample(scale=2)])
        self.assertEqual(diff['counts'], {'unknown': 2})
        self.assertEqual(diff['missing'], [('settings', 1)])
        self.assertEqual(diff['added'], [('settings', 2)])

    def test_coverage_loss_is_not_a_fix(self):
        for case in ('missing', 'duplicate', 'hidden', 'resize', 'rules'):
            after = sample(None)
            items = after['kit']['views']['page']
            if case == 'missing':
                items.clear()
            elif case == 'duplicate':
                items.append(dict(items[0], ref='kit/page/8'))
            elif case == 'hidden':
                items[0]['visible'] = None
            elif case == 'resize':
                after['frame']['size'][0] += 100
            else:
                after['ruleset'] = 2
            with self.subTest(case=case):
                self.assertEqual(compare([sample()], [after])['counts'], {'unknown': 1})

    def test_missing_evidence(self):
        for code, reason in [('ring-clipped', 'outline'), ('agent-missing', 'agent'),
                             ('focus-mismatch', 'binding'), ('no-key-ring', 'focus'),
                             ('hidden-option', 'reference')]:
            before = sample()
            before['findings'][0]['code'] = code
            after = sample(None)
            if code == 'hidden-option':
                before['page'] = after['page'] = 'settings-long'
            row, = compare([before], [after])['rows']
            self.assertEqual(row['reason'], reason)

    def test_no_path_matching(self):
        a, b = sample(), sample()
        for s in (a, b):
            s['findings'][0]['ref'] = '1.2'
        self.assertEqual(compare([a], [b])['counts'], {'unknown': 2})

    def test_empty_samples_and_missing_clean_pages(self):
        result = compare([sample(None)], [])
        self.assertEqual(result['missing'], [('settings', 1)])
        self.assertFalse(result['rows'])
        with self.assertRaises(ValueError):
            changes.index([sample(), sample()])

    def test_reports_do_not_copy_previous_payload(self):
        before = sample()
        before['image'] = 'old-private-image'
        before['nodes'] = [dict(ref='1', states=[], name='private label')]
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            review.write_report(root, [sample(6)], [before])
            info = json.loads((root/'changes.json').read_text())
            self.assertEqual(info['counts'], {'changed': 1})
            notes = (root/'review.md').read_text()
            self.assertIn('inspect-gallery --surfaces', notes)
            self.assertIn('index.html#page=settings', notes)
            for path in root.iterdir():
                self.assertNotIn('old-private-image', path.read_text())
                self.assertNotIn('private label', path.read_text())
