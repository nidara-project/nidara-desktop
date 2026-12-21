# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh offline polygons with python3 generate.py ne_50m_admin_0_countries.geojson.
Natural Earth 1:50m public domain, github.com/nvkelso/natural-earth-vector/tree/master/geojson
IANA zone.tab and Node Intl.DisplayNames supply the zone picker. No runtime network.
"""
import json
from pathlib import Path
import subprocess
import sys

out = Path(__file__).parent

def angle(s, digits):
    return int(s[:digits]) + int(s[digits:digits+2])/60 + int(s[digits+2:] or 0)/3600

rows = []
for line in Path('/usr/share/zoneinfo/zone.tab').read_text().splitlines():
    if not line or line.startswith('#'):
        continue
    code, coord, zone = line.split('\t')[:3]
    split = max(coord.rfind('+'), coord.rfind('-'))
    lat = angle(coord[1:split], 2) * (-1 if coord[0]=='-' else 1)
    lon = angle(coord[split+1:], 3) * (-1 if coord[split]=='-' else 1)
    rows.append([code, zone, round(lon, 3), round(lat, 3)])
# Sort countries, keeping tzdata's order within each country.
js = """
const data=JSON.parse(require('fs').readFileSync(0,'utf8'));
const names=new Intl.DisplayNames(['es'],{type:'region'});
for (const row of data) row.unshift(names.of(row[0]));
data.sort((a,b)=>a[0].localeCompare(b[0],'es'));
for (const row of data) console.log(row.join('\\t'));
"""
(out/'zones.tsv').write_bytes(subprocess.check_output(['node','-e',js], input=json.dumps(rows).encode()))

# Separate islands grouped by Natural Earth that have their own zone.tab entry.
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

codes = {r[0] for r in rows}
with (out/'countries.txt').open('w') as stream:
    for feature in json.loads(Path(sys.argv[1]).read_text())['features']:
        geom = feature['geometry']
        polygons = geom['coordinates']
        if geom['type'] == 'Polygon':
            polygons = [polygons]
        for rings in polygons:
            code = territory(feature['properties'], rings[0][0])
            paths = [' '.join(f'{round(x*100)},{round(y*100)}' for x,y in ring) for ring in rings]
            print(code if code in codes else '-', *paths, sep=';', file=stream)
