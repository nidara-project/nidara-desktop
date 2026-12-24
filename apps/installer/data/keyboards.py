# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh the offline XKB catalogue on the Arch image builder, then run names.py.

Columns: layout, variant, console map, "us" where the US layout must go with it to type an
account name, the characters the console map puts on another key, regions.

The passphrase of an encrypted disk is typed twice under two different systems: in the installer
with the XKB layout, and at startup with the console map. So the two
are compared key by key: another console map replaces the bridge's when it types clearly more like
the layout, and what still differs is written down for the Disk page to refuse.
"""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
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
    """The console maps kbd has under these names of the bridge, or under them reordered."""
    found = [name for name in names if name in available]
    for name in names if not found else ():
        matches = [k for k in available if tokens(k) == tokens(name)]
        if len(matches) == 1:
            found.append(matches[0])
    return found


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


SYMBOLS = dict(
    space=' ', exclam='!', quotedbl='"', numbersign='#', dollar='$', percent='%', ampersand='&',
    apostrophe="'", parenleft='(', parenright=')', asterisk='*', plus='+', comma=',', minus='-',
    period='.', slash='/', colon=':', semicolon=';', less='<', equal='=', greater='>', question='?',
    at='@', bracketleft='[', backslash='\\', bracketright=']', asciicircum='^', underscore='_',
    grave='`', braceleft='{', bar='|', braceright='}', asciitilde='~')


def compiled(code, variant):
    """The ASCII each key of a layout types: plain, with Shift and with AltGr."""
    text = subprocess.check_output(['xkbcli', 'compile-keymap', '--layout', code, '--variant', variant], text=True)
    # An evdev key is its XKB code less eight, and the console counts in evdev keys.
    numbers = {name: int(number) - 8 for name, number in
               re.findall(r'<(\w+)>\s*=\s*(\d+);', text[:text.index('xkb_types')])}
    types = {}
    for name, body in re.findall(r'key\s+<(\w+)>\s*\{(.*?)\};', text[text.index('xkb_symbols'):], re.S):
        levels = re.search(r'\[\s*([^]]*)\]', re.sub(r'\[(?:1|Group1)\]', '', body))
        if levels and name in numbers and not name.startswith('KP'):
            for level, symbol in enumerate(levels[1].split(',')[:3]):
                symbol = symbol.strip()
                char = symbol if len(symbol) == 1 else SYMBOLS.get(symbol, '')
                if char and char.isascii():
                    types[numbers[name], level] = char
    return types


def console_types(name):
    """The same for a console map. `loadkeys --mktable` prints it without loading it."""
    text = subprocess.run(['loadkeys', '--unicode', '--mktable', name], capture_output=True, text=True).stdout
    types = {}
    for level, table in enumerate(('plain_map', 'shift_map', 'altgr_map')):
        found = re.search(rf'\b{table}\[NR_KEYS\] = \{{(.*?)\}}', text, re.S)
        for key, value in enumerate(re.findall('0x([0-9a-f]{4})', found[1]) if found else ()):
            # 0xf0 is a character and 0xfb a letter; the rest are functions and dead keys.
            if value[:2] in ('f0', 'fb') and 32 <= int(value[2:], 16) < 127:
                types[key, level] = chr(int(value[2:], 16))
    return types


def differs(types, console):
    """The characters that the keys typing them in the layout do not type at the console."""
    away = {char for char in map(chr, range(32, 127))
            if char not in (console.get(key) for key, typed in types.items() if typed == char)}
    # A dead key in both is typed the same way: twice, or with the space bar.
    return away - {char for char in away if char not in types.values() and char not in console.values()}


def closest(code, types, named, own):
    """The bridge's map, unless another of kbd's types clearly more like the layout.

    One the bridge names for this very layout also has its accented letters: it only goes if it
    moves plain letters or digits that another leaves in place.
    """
    def wrong(name):
        away = differs(types, consoles[name])
        plain = sum(char.isalnum() for char in away)
        return (plain, len(away)) if own else (len(away), plain)

    fallback = min(named, key=wrong)
    best = min(offered,
               key=lambda name: (*wrong(name), not name.startswith(code), name != 'us', len(name), name))
    return best if wrong(best)[0] + (0 if own else 5) < wrong(fallback)[0] else fallback


assert 'us' in available and len(layouts) > 90
pairs = [(code, variant) for code in sorted(layouts) for variant in layouts[code]]
with ThreadPoolExecutor() as pool:
    names = sorted(available)
    consoles = {name: types for name, types in zip(names, pool.map(console_types, names)) if types}
    typed = dict(zip(pairs, pool.map(lambda pair: compiled(*pair), pairs)))
us = typed['us', '']


def is_latin(pair):
    """Whether its first level writes a to z. Some national ones lack a letter or two."""
    return len({c for (_, level), c in typed[pair].items() if level == 0 and 'a' <= c <= 'z'}) > 13


# What a layout may be given in place of the bridge's: a map the bridge has for some other Latin
# one, or one of kbd's own for the arrangements the bridge leaves out.
offered = {name for pair in pairs if is_latin(pair) for name in resolve(bridge[pair])}
offered |= {name for name in consoles if re.match('dvorak(?!-ru)|colemak|mod-dh|fr-bepo|fr-afnor|neo|sg|us$', name)}
with Path(__file__).with_name('keyboards.tsv').open('w') as stream:
    for code, variant in pairs:
        types = typed[code, variant]
        latin = is_latin((code, variant))
        # Without Latin letters it goes second to the US layout, which is what is typed with.
        types = types if latin else us
        own = resolve(bridge[code, variant])
        console = closest(code, types, own or resolve(bridge[code, '']) or ['us'], own)
        assert re.fullmatch(r'[a-zA-Z0-9_-]+', code + variant)
        assert re.fullmatch(r'[a-zA-Z0-9_-]+(?:[.][a-zA-Z0-9_-]+)*', console)
        away = differs(types, consoles[console])
        print(code, variant, console, 'latin' if latin else 'us', ''.join(sorted(away)),
              ','.join(sorted(regions[code])) or '-', sep='\t', file=stream)
