# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh the offline XKB catalogue on the Arch image builder, then run names.py.

Columns: layout, variant, console map, "us" where the US layout must go with it to type an
account name, regions. Like ui/lib/keyboards.ts, join the full xkeyboard-config catalogue with
systemd's optional bridge and the console maps actually provided by kbd.
"""
from collections import defaultdict
from pathlib import Path
import re
import subprocess

share = Path('/usr/share')
layouts = {}
section = ''
for line in (share / 'X11/xkb/rules/base.lst').read_text().splitlines():
    if line.startswith('!'):
        section = line.strip()
    elif line.strip() and section in ('! layout', '! variant'):
        code, name = line.split(None, 1)
        if section == '! layout':
            if code != 'custom':
                layouts[code] = {'': name}
        else:
            layout, label = name.split(':', 1)
            layouts[layout][code] = label.strip()

available = set()
for root in (share / 'keymaps', share / 'kbd/keymaps', Path('/usr/lib/kbd/keymaps')):
    for path in root.rglob('*.map*'):
        match = re.fullmatch(r'(.+)\.map(?:\.gz)?', path.name)
        if match:
            available.add(match[1])


def tokens(name):
    return sorted(re.split('[-_]', name))


def resolve(names):
    for name in names:
        if name in available:
            return name
    for name in names:
        matches = [k for k in available if tokens(k) == tokens(name)]
        if len(matches) == 1:
            return matches[0]
    return ''


bridge = defaultdict(list)
regions = defaultdict(set)
for line in (share / 'systemd/kbd-model-map').read_text().splitlines():
    row = line.split()
    if not line.startswith('#') and len(row) >= 4:
        code = row[1].split(',')[0]
        variant = '' if row[3] == '-' else row[3].split(',')[0]
        bridge[code, variant].append(row[0])
        if len(row) >= 6 and variant in layouts.get(code, {}):
            for tag in row[5].split(','):
                if '-' in tag and tag != '-':
                    regions[code].add(tag.split('-')[1].upper())


def latin(code, variant):
    """Whether the layout's first level writes a to z. Some national ones lack a letter or two."""
    text = subprocess.check_output(['xkbcli', 'compile-keymap', '--layout', code, '--variant', variant], text=True)
    letters = set()
    for body in re.findall(r'key\s+<\w+>\s*\{(.*?)\};', text[text.index('xkb_symbols'):], re.S):
        level = re.search(r'\[\s*([^],\s]+)', re.sub(r'\[(?:1|Group1)\]', '', body))
        if level and re.fullmatch('[a-z]', level[1]):
            letters.add(level[1])
    return len(letters) > 13


assert 'us' in available and len(layouts) > 90
with Path(__file__).with_name('keyboards.tsv').open('w') as stream:
    for code in sorted(layouts):
        fallback = resolve(bridge[code, '']) or 'us'
        for variant in layouts[code]:
            console = resolve(bridge[code, variant]) or fallback
            assert re.fullmatch(r'[a-zA-Z0-9_-]+', code + variant)
            assert re.fullmatch(r'[a-zA-Z0-9_-]+(?:[.][a-zA-Z0-9_-]+)*', console)
            print(code, variant, console, 'latin' if latin(code, variant) else 'us',
                  ','.join(sorted(regions[code])) or '-', sep='\t', file=stream)
