# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh the offline preview with python3 generate.py ne_110m_land.geojson.
Land polygons: Natural Earth 1:110m (public domain), https://www.naturalearthdata.com/
Country-specific reference points: IANA tzdata zone.tab (public domain).
Spanish country names: Node Intl.DisplayNames (CLDR). No network at build or runtime.
"""
import json
from pathlib import Path
import subprocess
import sys

out = Path(__file__).parent
land = json.loads(Path(sys.argv[1]).read_text())
# Sample a 120 x 48 equirectangular lattice. Keep the matching projection in region.rs.
grid = [['.'] * 120 for _ in range(48)]
for feature in land['features']:
    for ring in feature['geometry']['coordinates']:
        if max(y for x, y in ring) < -60:
            continue
        for row, line in enumerate(grid):
            lat = 85 - (row + .5) * 3
            crossings = sorted(x + (lat-y)*(u-x)/(v-y)
                               for (x,y),(u,v) in zip(ring, ring[1:])
                               if (y > lat) != (v > lat))
            for left, right in zip(crossings[::2], crossings[1::2]):
                for col in range(120):
                    if left <= (col + .5) * 3 - 180 < right:
                        line[col] = '#' if line[col] == '.' else '.'
(out/'land.txt').write_text(''.join(''.join(line)+'\n' for line in grid))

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
