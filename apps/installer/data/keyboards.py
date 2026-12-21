# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh the Spanish offline XKB catalogue on the Arch image builder.

Like ui/lib/keyboards.ts, join the full xkeyboard-config catalogue with
systemd's optional bridge and the console maps actually provided by kbd.
"""
from collections import defaultdict
from pathlib import Path
import gettext
import re
import unicodedata

share = Path('/usr/share')
translate = gettext.translation('xkeyboard-config', languages=['es']).gettext
layouts = {}
section = ''
for line in (share / 'X11/xkb/rules/base.lst').read_text().splitlines():
    if line.startswith('!'):
        section = line.strip()
    elif line.strip() and section in ('! layout', '! variant'):
        code, name = line.split(None, 1)
        if section == '! layout':
            if code != 'custom':
                layouts[code] = {'': translate(name)}
        else:
            layout, label = name.split(':', 1)
            layouts[layout][code] = translate(label.strip())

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


def sort_key(code):
    return unicodedata.normalize('NFD', layouts[code][''].lower())


assert 'us' in available and len(layouts) > 90
with Path(__file__).with_name('keyboards.tsv').open('w') as stream:
    for code in sorted(layouts, key=sort_key):
        base = layouts[code]['']
        fallback = resolve(bridge[code, '']) or 'us'
        for variant, name in layouts[code].items():
            console = resolve(bridge[code, variant]) or fallback
            if variant and name.startswith(base + ' (') and name.endswith(')'):
                name = name[len(base)+2:-1]
                name = name[:1].upper() + name[1:]
            if variant and base.endswith(')') and name.startswith(base[:-1] + ', '):
                name = name[len(base)+1:-1]
                name = name[:1].upper() + name[1:]
            if variant and list(layouts[code].values()).count(layouts[code][variant]) > 1:
                name += f' · {variant}'
            assert re.fullmatch(r'[a-zA-Z0-9_-]+', code + variant)
            assert re.fullmatch(r'[a-zA-Z0-9_-]+(?:[.][a-zA-Z0-9_-]+)*', console)
            print(code, variant, name, console, ','.join(sorted(regions[code])) or '-', sep='\t', file=stream)
