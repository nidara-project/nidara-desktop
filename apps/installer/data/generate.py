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
# Horizontal coast crossings at quarter-degree intervals. The zoomed view
# samples the same contours at any scale, including Antarctica.
grid = [[] for _ in range(720)]
for feature in land['features']:
    for ring in feature['geometry']['coordinates']:
        for (x,y),(u,v) in zip(ring, ring[1:]):
            if y == v:
                continue
            for row in range(max(0,int((90-max(y,v))*4)), min(720,int((90-min(y,v))*4)+1)):
                lat = 90 - (row+.5)/4
                if (y > lat) != (v > lat):
                    grid[row].append(round(100*(180+x+(lat-y)*(u-x)/(v-y))))
assert all(len(line)%2==0 for line in grid)
(out/'land.txt').write_text(''.join(','.join(map(str,sorted(line)))+'\n' for line in grid))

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
