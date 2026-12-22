# SPDX-License-Identifier: LGPL-3.0-or-later
"""Refresh the outlines with python3 generate.py ne_50m_admin_0_countries.geojson.
Natural Earth 1:50m, public domain:
github.com/nvkelso/natural-earth-vector/tree/master/geojson
A line is one piece of land: its ISO 3166 code (- when it has none in tzdata's list), then its
rings, in hundredths of a degree.
"""
import json
from pathlib import Path
import sys

# Separate islands Natural Earth groups with a country and ISO 3166 gives a code of their own.
def territory(props, point):
    code = props['ISO_A2_EH']
    x, y = point
    if code == 'FR':
        if -55 < x < -50: return 'GF'
        if 54 < x < 57: return 'RE'
        if 44 < x < 46: return 'YT'
        if -63 < x < -60: return 'GP' if y > 15 else 'MQ'
    if code == 'NO' and y > 74: return 'SJ'
    if props['ADMIN'] == 'Indian Ocean Territories':
        return 'CX' if x > 100 else 'CC'
    return code

codes = {line.split('\t')[0] for line in Path('/usr/share/zoneinfo/zone.tab').read_text().splitlines()
         if line and not line.startswith('#')}
with (Path(__file__).parent/'countries.txt').open('w') as stream:
    for feature in json.loads(Path(sys.argv[1]).read_text())['features']:
        geom = feature['geometry']
        polygons = geom['coordinates']
        if geom['type'] == 'Polygon':
            polygons = [polygons]
        for rings in polygons:
            code = territory(feature['properties'], rings[0][0])
            paths = [' '.join(f'{round(x*100)},{round(y*100)}' for x, y in ring) for ring in rings]
            print(code if code in codes else '-', *paths, sep=';', file=stream)
