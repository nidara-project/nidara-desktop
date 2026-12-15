#!/usr/bin/env python3
"""The export the native Settings reads (scripts/export-settings-data.mjs) is complete and exact.

usage: settings-data-check.py OUT_DIR
Compared against the sources: the manifest whole (apps/settings/manifest.json, data since #1204),
the page ids in order; every key AND value of every locale (each value is
one double-quoted line, read as a JSON string); Appearance's items, keys and predicates. CI also
runs it on copies with a key removed, a value changed, a predicate dropped and the version
file removed: each must fail.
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

manifest = json.loads((out / 'manifest.json').read_text())
source = json.loads((repo / 'apps/settings/manifest.json').read_text())
if manifest != source:
    fail.append('manifest: the export differs from apps/settings/manifest.json')
src_ids = [p['id'] for p in source]
ids = [p['id'] for p in manifest]
if ids != src_ids:
    fail.append(f'manifest: pages {ids} != source {src_ids}')

# Appearance is the page the native Settings draws (PHASE1.md D2); the whole-manifest
# comparison above already holds every item, key and predicate of it.
appearance = next((p for p in manifest if p['id'] == 'appearance'), None)
if not appearance or len(appearance.get('groups', [])) < 1:
    fail.append('manifest: no Appearance page with groups')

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
print(f'settings data OK: {len(ids)} pages, {len(locales)} locales')
