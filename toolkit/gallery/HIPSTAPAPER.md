# Hipstapaper bookmark table pilot

The **Hipstapaper** Gallery page opens the bookmark table with three fictional entries.
The source reference is Jeffrey Bergier's Hipstapaper at commit `2632929a`, under
the [MIT license](https://github.com/jeffreybergier/Hipstapaper/blob/2632929a3a65dc9dc8ee4a8b67dfd03cb268c436/LICENSE).

The macOS table presents website identifiers as rows and synchronizes its selected
raw identifiers with the app's website identifier set in both directions. Its sort
picker changes the query and the detail view binds the search field to that query.
Neither the query binding nor the store's sort and search code explicitly clears the
selection. The SwiftUI table can itself send a changed selection through its binding.
We read the source and did not run the original, so selection and focus in macOS
remain unverified. [Table](https://github.com/jeffreybergier/Hipstapaper/blob/2632929a3a65dc9dc8ee4a8b67dfd03cb268c436/Hipstapaper/Packages/V3Interface/Sources/V3Interface/Main/Detail/DetailTable.swift) ·
[Detail view](https://github.com/jeffreybergier/Hipstapaper/blob/2632929a3a65dc9dc8ee4a8b67dfd03cb268c436/Hipstapaper/Packages/V3Interface/Sources/V3Interface/Main/Detail/Detail.swift) · [Query](https://github.com/jeffreybergier/Hipstapaper/blob/2632929a3a65dc9dc8ee4a8b67dfd03cb268c436/Hipstapaper/Packages/V3Store/Sources/V3Store/PropertyWrappers/WebsiteListQuery.swift)

| Behaviour | Nidara Kit | Result |
| --- | --- | --- |
| Refresh rows while typing in search | `nk::SearchEntry` retains keyboard focus on a stable key. The app builds a filtered projection using title or URL | Direct in the Kit |
| Choose most recent or title order | `nk::DropDown` presents the two choices. The model sorts by creation date or title | Adapted |
| Keep the active bookmark while it moves | `nk::ListView::with_keys` reports the chosen bookmark key and marks the active key in the current projection | Direct in the optional keyed API |
| Column layout | `nk::ListView::header` and rows composed from Kit labels show title, URL and creation date. AT-SPI exposes a list and names each item with the three values | Adapted |
| Table roles and sortable column headers | `nk::Table` (#1271). The Gallery's **Table and tree** page shows these bookmarks with headers that sort by pointer, keyboard and reader, and table, row, cell and column-header semantics. This pilot keeps its list and sort picker, which its isolated check drives | In the Kit; the pilot is not moved |
| Select a row by a reader action | `ListView` handles AT-SPI activation for its option's key. The model accepts `hyalo-manual` and AT-SPI reports the matching marked row | Direct in the optional keyed API |
| Operate the sort picker by a reader action | An attempt to open it by AT-SPI with search still focused led to a rejected semantic update. Tab and keyboard sorting passed | Reader path not verified |
| Runtime selection and focus in the original | Checked the SwiftUI source only | Not verified |

The pilot covers a single active bookmark. The original source supports selection of
multiple IDs. Images, live URLs and data services are outside the pilot.

## Selection by key

The [Plain notes pilot](PLAIN-NOTES.md) uses `ListBox` and
the Hipstapaper pilot uses `ListView`. With their original index-based
constructors, both needed to translate indices and IDs in both directions. The
keyed constructors now accept the active key and emit the chosen key. The app
keeps that key across filtering and sorting. In the virtualized list, provide the
current ordered projection of keys as metadata alongside the row source.
See [the Kit contract](../VIEW.md#18-long-list-and-cost-measurement-1103-step-5)
for costs and supported input.

## Reproduce the test

Open the bookmarks pilot and select **Manual de Hyalo** in row 2. Type `hyalo` in
**Buscar marcadores**. The first row should be **Manual de Hyalo**, still selected.
Escape should clear the filter and return it to row 2 without moving search focus.
Type `zonas` to hide the active bookmark and leave **Zonas de render** visible and
unmarked. Escape should restore the active bookmark's mark.
Choose **Título A–Z** from the sort picker. **Manual de Hyalo** should move to row 1
and stay active.

Use the existing isolated Hyalo harness with the local Gallery binary.

```bash
NK_GALLERY_HIPSTAPAPER=1 NK_DEBUG=fatal-criticals \
  toolkit/gallery/check-headless.sh
```

As for the normal Gallery check, set `NK_HARNESS_BIN`, `HYALO_BIN`, `NK_SETTINGS_DATA`
and `NK_HARNESS_LOG` for the local build and evidence. The test first activates the
row directly through AT-SPI and checks both the resulting active bookmark and the
marked row. It then drives the pointer and keyboard and reads row position and
focus at 1 and 1.25 scale. The model tests check the exact active ID. The Kit's virtualized-list
test jumps to a distant key and checks that no extra row content or metadata was
requested from the row source.
