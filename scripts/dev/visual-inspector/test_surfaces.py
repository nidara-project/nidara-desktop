# SPDX-License-Identifier: GPL-3.0-or-later
import unittest

from surfaces import measure


def item(key, x=0, y=0, w=20, h=20, **fields):
    return dict(key=key, ref=key, box=[x, y, w, h], **fields)


def settings(width=800, group=776, dropdown=99, inset=0):
    return [item('frame', w=width), item('probe/0/group', w=group),
            item('probe/0/title', x=12), item('probe/0/0/title', x=12+inset),
            item('key/duration', w=dropdown)]


class Measurements(unittest.TestCase):
    def deltas(self, page, items, baseline=None):
        findings = []
        measure(page, items, findings, baseline)
        return {f['code']: f['delta'] for f in findings}

    def test_same_selection_and_window(self):
        before = settings()
        self.assertEqual(self.deltas('settings-long', settings(dropdown=485, inset=12), before),
                         {'heading-inset': 12, 'hidden-option': 386})
        self.assertFalse(self.deltas('settings-long', settings(dropdown=100), before))
        self.assertFalse(self.deltas('settings-long', settings(width=950, dropdown=485), before))

    def test_page_growth(self):
        self.assertEqual(self.deltas('settings', settings(width=950, group=926), settings()),
                         {'full-growth': 150})
        self.assertFalse(self.deltas('settings', settings(width=950, group=850), settings()))

    def test_prompt(self):
        items = [item('polkit/icon'), item('dialog/scroll', h=150, content_height=150),
                 item('dialog/pane', h=300), item('dialog/header', y=12),
                 item('dialog/responses', y=260)]
        self.assertFalse(self.deltas('auth', items))
        items[0]['box'][2] = 16
        items[1]['content_height'] = 203
        items[2]['box'][3] = 400
        self.assertEqual(self.deltas('auth', items),
                         {'icon-aspect': -4, 'body-overflow': 53, 'action-gap': 108})
