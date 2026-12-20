# SPDX-License-Identifier: GPL-3.0-or-later
import json
import re
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import Mock, patch

import changes
import inspector
import reconcile
import suite


def calendar():
    return [dict(role='window', box=[0, 0, 100, 100]),
            dict(name=suite.LEAP_DAY, role='radio button', ref='1.2',
                 states=['focused', 'showing'], box=[10, 10, 80, 20])]


def example():
    return dict(page='editor', step='initial', image='private', frame=dict(scale=1, agent='disabled'),
                kit=dict(views=dict(page=[dict(key='editor')])),
                nodes=calendar(), coverage=dict(showing=2), findings=[])


class Suite(unittest.TestCase):
    def test_inventory_is_every_gallery_page(self):
        rows = list(suite.expected())
        self.assertEqual(len({(p, s) for _, p, s in rows}), len(rows))
        rust = Path(__file__).resolve().parents[3] / 'toolkit/gallery/src/pages.rs'
        table = rust.read_text().split('pub const PAGES: [(&str, &str, &str); ')[1]
        count = int(table.split(']')[0])
        inventory = dict(re.findall(r'\(\s*"([a-z-]+)",\s*"([^"]+)",\s*"nd-', table.split('\n];')[0]))
        self.assertEqual(len(inventory), count)
        # Every page, the Long list included through its own pass: none left out by hand.
        self.assertGreater(len(inventory), 40)
        self.assertEqual(set(suite.GALLERY) | suite.LIST_PAGES, set(inventory))
        for page, title in suite.GALLERY.items():
            self.assertEqual(inventory[page], title)
        steps = len(suite.GALLERY) + 3
        self.assertEqual(Counter(m for m, _, _ in rows),
                         dict(kit=2 * steps, lists=6, surfaces=39, settings=2 * len(suite.SETTINGS),
                              shell=2 * len(suite.SHELL)))

    def test_inventory_is_every_settings_page(self):
        pages = json.loads((Path(suite.__file__).resolve().parents[3] / 'apps/settings/pages.json').read_text())
        self.assertGreater(len(pages), 20)
        self.assertEqual(sorted(suite.SETTINGS_IDS.values()), sorted(p['id'] for p in pages))
        self.assertTrue(all(name == 'settings.' + i.replace('/', '.') for name, i in suite.SETTINGS_IDS.items()))

    def test_missing_duplicate_and_wrong_step(self):
        sample = example()
        self.assertEqual(suite.inventory([sample])['complete'], 1)
        with self.assertRaises(ValueError):
            suite.inventory([sample, sample])
        sample['step'] = 'keyboard'
        self.assertEqual(suite.inventory([sample])['complete'], 0)

    def test_require_the_right_evidence(self):
        sample = example()
        for page, evidence in [('button', 'kit'), ('list', 'records'), ('settings', 'pixels')]:
            sample['page'] = page
            sample['kit'] = None if evidence == 'kit' else example()['kit']
            row = next(r for r in suite.inventory([sample])['rows'] if r['page'] == page)
            self.assertIn(evidence, row['missing'])
        sample.update(page='editor')
        del sample['frame']['agent']
        self.assertEqual(suite.inventory([sample])['complete'], 0)

    def test_visibility_requires_unique_focused_day(self):
        self.assertTrue(suite.calendar_ready(calendar()))
        self.assertFalse(suite.calendar_ready(calendar()+calendar()))
        for patch_day in [dict(states=['showing']), dict(box=[10, 99, 80, 20]),
                          dict(box=[0, 0, 0, 1]), dict(name='2024-02-28')]:
            nodes = calendar()
            nodes[1].update(patch_day)
            self.assertFalse(suite.calendar_ready(nodes))

    def test_stale_path_cannot_move_focus(self):
        root = Mock()
        target = root.get_child_at_index.return_value
        target.get_name.return_value = 'Other'
        with self.assertRaises(RuntimeError):
            inspector.focus_calendar(root, example())
        target.get_component_iface.assert_not_called()

    def test_agent_denied_does_not_count_as_missing_controls(self):
        sample = example()
        for status in ('disabled', 'unavailable', 'incomplete', 'observed'):
            sample['frame']['agent'] = status
            sample['coverage']['agent'] = 1
            report = suite.inventory([sample])
            self.assertEqual(report['observed'], int(status == 'observed'))
            self.assertNotIn('private', str(report))
            self.assertNotIn(suite.LEAP_DAY, str(report))
            row = next(r for r in report['rows'] if not r['missing'])
            self.assertEqual('linked' in row, status == 'observed')

    @patch('reconcile.subprocess.run')
    def test_agent_states_compare_only_public_subset(self, run):
        node = dict(ref='1', states=['showing', 'focusable', 'enabled'], actions=['click'],
                    role='button', box=[1, 2, 3, 4])
        row = dict(window='Gallery', bounds=dict(x=1, y=2, w=3, h=4), role='button',
                   actions=['click'], states=['showing', 'focusable', 'private'])
        for states, expected in [(row['states'], []), (['showing'], ['agent-states']), ([], ['agent-states'])]:
            row['states'] = states
            run.return_value.stdout = json.dumps(dict(source='atspi', app='nidara-kit-gallery',
                                                      count=1, nodes=[row]))
            status, projection = reconcile.agent_projection()
            self.assertEqual(status, 'observed')
            self.assertNotIn('private', str(projection))
            findings = []
            reconcile.compare_agent([node], projection, findings)
            self.assertEqual([f['code'] for f in findings], expected)

    def test_old_projection_cannot_clear_state_warning(self):
        sample = dict(frame=dict(size=[10, 10], agent='observed'), nodes=[dict(ref='a', agent={})])
        target = dict(atspi='a')
        self.assertEqual(changes.comparable(sample, sample, target, target, 'agent-states'), 'agent')
