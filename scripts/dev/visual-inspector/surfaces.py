# SPDX-License-Identifier: GPL-3.0-or-later
"""Rules specific to the controlled Settings and simulated prompt layouts."""


def measure(page, items, findings, baseline=None):
    def flag(item, code, delta):
        findings.append(dict(ref=item['ref'], code=code, kind='review', delta=round(delta, 2)))

    by_key = {item['key']: item for item in items}
    if page.startswith('auth'):
        icon = by_key['polkit/icon']
        _, _, width, height = icon['box']
        if abs(width - height) > 1:
            flag(icon, 'icon-aspect', width - height)
        scroll = by_key['dialog/scroll']
        overflow = scroll['content_height'] - scroll['box'][3]
        if overflow > 1:
            flag(scroll, 'body-overflow', overflow)
        actions = by_key['dialog/responses']
        _, top, _, height = by_key['dialog/pane']['box']
        padding = by_key['dialog/header']['box'][1] - top
        bottom = actions['box'][1] + actions['box'][3]
        excess = top + height - bottom - padding
        if excess > padding + 1:
            flag(actions, 'action-gap', excess)
        return
    heading = by_key['probe/0/title']
    inset = by_key['probe/0/0/title']['box'][0] - heading['box'][0]
    if abs(inset) > 1:
        flag(heading, 'heading-inset', inset)
    if baseline:
        before = {item['key']: item for item in baseline}
        group = by_key['probe/0/group']
        growth = group['box'][2] - before['probe/0/group']['box'][2]
        window_growth = by_key['frame']['box'][2] - before['frame']['box'][2]
        if window_growth > 1 and abs(growth - window_growth) <= 1:
            flag(group, 'full-growth', growth)
        if page == 'settings-long' and abs(window_growth) <= 1:
            dropdown = by_key['key/duration']
            delta = dropdown['box'][2] - before['key/duration']['box'][2]
            if delta > 1:
                flag(dropdown, 'hidden-option', delta)
