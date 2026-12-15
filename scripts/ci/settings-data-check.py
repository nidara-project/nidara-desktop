#!/usr/bin/env python3
"""The strings the native programs read (scripts/export-settings-data.mjs) is complete and exact.

usage: settings-data-check.py OUT_DIR
Compared against an INDEPENDENT reading of the sources — taken from the .ts text by pattern,
not by importing it: every key AND value of every locale (each value is one double-quoted line,
read as a JSON string). CI also runs it on copies with a key removed, a value changed and the
version file removed: each must fail.
"""
import json, re, sys
from pathlib import Path

repo = Path(__file__).resolve().parents[2]
out = Path(sys.argv[1])
fail = []

# The format version both exporters write (scripts/settings-data-version.mjs, PHASE1.md D4).
want_version = re.search(r'SETTINGS_DATA_VERSION = (\d+)', (repo / 'scripts/settings-data-version.mjs').read_text()).group(1)
got_version = (out / 'version').read_text().strip() if (out / 'version').exists() else None
if got_version != want_version:
    fail.append(f'version: {got_version!r} != {want_version!r} (scripts/settings-data-version.mjs)')

locales = sorted((repo / 'i18n/locales').glob('*.json'))
for ts in locales:
    pairs = re.findall(r'^\s*"([^"]+)"\s*:\s*("(?:[^"\\]|\\.)*")\s*,?\s*(?://.*)?$', ts.read_text(), re.M)
    source = {k: json.loads(v) for k, v in pairs}
    keys = set(source)
    if len(re.findall(r'^\s*"[^"]+"\s*:', ts.read_text(), re.M)) != len(pairs):
        fail.append(f'i18n {ts.stem}: a value the pattern cannot read (not one double-quoted line)')
    path = out / 'i18n' / ts.name
    if not path.exists():
        fail.append(f'i18n: {path.name} missing')
        continue
    got = json.loads(path.read_text())
    if set(got) != keys:
        missing, extra = sorted(keys - set(got))[:5], sorted(set(got) - keys)[:5]
        fail.append(f'i18n {ts.stem}: {len(got)} keys vs {len(keys)} in source (missing {missing}, extra {extra})')
    if any(not isinstance(v, str) or not v for v in got.values()):
        fail.append(f'i18n {ts.stem}: a value is empty or not a string')
    wrong = [k for k in keys & set(got) if got[k] != source[k]][:5]
    if wrong:
        fail.append(f'i18n {ts.stem}: values differ from the source for {wrong}')

if fail:
    print('\n'.join(f'FAIL: {f}' for f in fail))
    sys.exit(1)
print(f'settings data OK: {len(locales)} locales')
