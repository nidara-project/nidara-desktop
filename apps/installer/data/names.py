# SPDX-License-Identifier: GPL-3.0-or-later
"""Refresh names/<locale>.tsv: what the region page calls countries, zones and keyboards.

Run after zones.py or keyboards.py. Countries come from Node's Intl, zone cities from ICU
(both CLDR) and keyboards from xkeyboard-config's own translations, so nobody translates them by
hand. Needs node, g++ and icu. Each file lists countries (c) and layouts (k) in the order its
language sorts them; a layout's variants (v) follow it in the order of keyboards.tsv. Months (m),
weekdays (w) and the way dates are written (f) close it.
"""
from collections import Counter
import gettext
import json
from pathlib import Path
import subprocess
import tempfile

here = Path(__file__).parent
LOCALES = {"en": None, "es": "es", "de": "de", "fr": "fr", "it": "it", "nl": "nl", "pl": "pl",
           "pt-BR": "pt_BR", "pt-PT": "pt", "ru": "ru", "zh-CN": "zh_CN", "ja": "ja"}
zones = [line.split("\t") for line in (here / "zones.tsv").read_text().splitlines()]
layouts = [line.split("\t") for line in (here / "keyboards.tsv").read_text().splitlines()]

english, section = {}, ""
for line in Path("/usr/share/X11/xkb/rules/base.lst").read_text().splitlines():
    if line.startswith("!"):
        section = line.strip()
    elif line.strip() and section == "! layout":
        code, name = line.split(None, 1)
        english[code, ""] = name
    elif line.strip() and section == "! variant":
        code, name = line.split(None, 1)
        layout, name = name.split(":", 1)
        english[layout, code] = name.strip()

CITIES = r"""
#include <iostream>
#include <memory>
#include <string>
#include <unicode/locid.h>
#include <unicode/timezone.h>
#include <unicode/tznames.h>
int main() {
  std::string locale, id;
  while (std::getline(std::cin, locale, '\t') && std::getline(std::cin, id)) {
    UErrorCode e = U_ZERO_ERROR;
    std::unique_ptr<icu::TimeZoneNames> names(
        icu::TimeZoneNames::createInstance(icu::Locale::forLanguageTag(locale, e), e));
    icu::UnicodeString city, zone = icu::UnicodeString::fromUTF8(id), canonical;
    names->getExemplarLocationName(zone, city);
    if (city.isEmpty() || city == zone.tempSubString(zone.lastIndexOf('/') + 1).findAndReplace("_", " ")) {
      icu::TimeZone::getCanonicalID(zone, canonical, e);
      if (canonical != zone && U_SUCCESS(e)) {
        // tzdata renames a zone before CLDR does; only the same city may lend its name.
        icu::UnicodeString other;
        icu::TimeZone::getIanaID(zone, other, e);
        if (other == zone) names->getExemplarLocationName(canonical, city);
      }
    }
    std::string out;
    city.toUTF8String(out);
    std::cout << out << "\n";
  }
}
"""
with tempfile.TemporaryDirectory() as tmp:
    (Path(tmp) / "c.cc").write_text(CITIES)
    subprocess.run(["g++", "-std=c++17", "-o", f"{tmp}/c", f"{tmp}/c.cc", "-licuuc", "-licui18n"], check=True)
    ids = [row[1] for row in zones]
    asked = "".join(f"{loc}\t{i}\n" for loc in LOCALES for i in ids)
    lines = subprocess.check_output([f"{tmp}/c"], input=asked, text=True).split("\n")
cities = {(loc, i): lines[n * len(ids) + m] or i.rsplit("/", 1)[-1].replace("_", " ")
          for n, loc in enumerate(LOCALES) for m, i in enumerate(ids)}


def keyboards(loc):
    """Layout name and variant labels. A variant drops the layout's name when it repeats it."""
    catalogue = LOCALES[loc]
    translate = gettext.translation("xkeyboard-config", languages=[catalogue]).gettext if catalogue else str
    named = [(code, variant, translate(english[code, variant])) for code, variant, *_ in layouts]
    out = []
    for code, variant, name in named:
        if not variant:
            base = name
        else:
            for opening, closing in ("()", "（）"):
                for space in (" ", ""):
                    start = base + space + opening
                    if name.startswith(start) and name.endswith(closing):
                        name = name[len(start):-1]
                if base.endswith(closing) and name.startswith(base[:-1] + ","):
                    name = name[len(base):-1].strip()
        out.append((code, variant, name[:1].upper() + name[1:]))
    seen = Counter((code, name) for code, _, name in out)
    return [(code, variant, f"{name} · {variant}" if variant and seen[code, name] > 1 else name)
            for code, variant, name in out]


SORT = """
const d=JSON.parse(require('fs').readFileSync(0,'utf8')), out={};
// The calendar: months (m), short weekdays from Monday (w), and in f the first day of the week
// and the short date as strftime writes it.
function dates(loc) {
  const say=(o,d)=>new Intl.DateTimeFormat(loc,{timeZone:'UTC',...o}).format(d);
  const part={day:'%d',month:'%m',year:'%Y'};
  const short=new Intl.DateTimeFormat(loc,{day:'2-digit',month:'2-digit',year:'numeric'});
  const locale=new Intl.Locale(loc), week=locale.getWeekInfo?.() ?? locale.weekInfo;
  return [...Array.from({length:12},(_,i)=>['m',`${i+1}`,say({month:'long'},Date.UTC(2024,i,1))]),
          ...Array.from({length:7},(_,i)=>['w',`${i+1}`,say({weekday:'short'},Date.UTC(2024,0,i+1))]),
          ['f','week',`${week.firstDay}`],
          ['f','date',short.formatToParts(0).map(p=>part[p.type]??p.value).join('')]];
}
for (const [loc,k] of Object.entries(d.keyboards)) {
  const names=new Intl.DisplayNames([loc],{type:'region'}), by=new Intl.Collator(loc).compare;
  const upper=s=>s.charAt(0).toLocaleUpperCase(loc)+s.slice(1);
  out[loc]={c:d.codes.map(c=>[c,upper(names.of(c))]).sort((a,b)=>by(a[1],b[1])),
            k:k.sort((a,b)=>by(a[1],b[1])), d:dates(loc)};
}
console.log(JSON.stringify(out));
"""
tables = {loc: keyboards(loc) for loc in LOCALES}
request = {"codes": sorted({row[0] for row in zones}),
           "keyboards": {loc: [(c, n) for c, v, n in t if not v] for loc, t in tables.items()}}
ordered = json.loads(subprocess.check_output(["node", "-e", SORT], input=json.dumps(request), text=True))
(here / "names").mkdir(exist_ok=True)
for loc, table in tables.items():
    rows = [("c", *row) for row in ordered[loc]["c"]]
    rows += [("z", i, cities[loc, i]) for i in ids]
    for code, name in ordered[loc]["k"]:
        rows.append(("k", code, name))
        rows += [("v", v, n) for c, v, n in table if c == code and v]
    rows += [tuple(row) for row in ordered[loc]["d"]]
    text = "".join("\t".join(row) + "\n" for row in rows)
    assert all(len(r) == 3 and all(r) for r in rows), loc
    (here / "names" / f"{loc}.tsv").write_text(text)
