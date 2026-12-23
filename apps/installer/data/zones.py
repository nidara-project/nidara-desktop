# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh zones.tsv from the system's zone.tab; run names.py afterwards."""
from pathlib import Path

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
rows.sort(key=lambda row: row[0])  # stable: tzdata's order inside a country
(out/'zones.tsv').write_text(''.join('\t'.join(map(str, row))+'\n' for row in rows))
