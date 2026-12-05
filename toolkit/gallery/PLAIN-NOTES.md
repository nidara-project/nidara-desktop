# Plain Note list and filtering

The Gallery's **Plain notes** page opens a pilot with three fictional notes.
Plain's [`SidebarView`](https://github.com/suroorwijdan/plain/blob/d74f7250e54b8c320e89a6b7d103ba83ab5ffc63/Plain/Views/SidebarView.swift)
marks rows by note identity, and [`NotesStore`](https://github.com/suroorwijdan/plain/blob/d74f7250e54b8c320e89a6b7d103ba83ab5ffc63/Plain/Stores/NotesStore.swift)
filters the visible projection by title or content while retaining the active note ID.
The reference revision `d74f7250` is [MIT-licensed](https://github.com/suroorwijdan/plain/blob/d74f7250e54b8c320e89a6b7d103ba83ab5ffc63/LICENSE).
The pilot uses original Rust code and fictional notes.

| Behaviour | Nidara Kit | Result |
| --- | --- | --- |
| Keep Ideas active as the filter changes its row | The app keeps the ID `ideas`. `nk::ListBox::with_keys` reports the chosen ID and marks the matching visible row | Direct in the optional keyed API |
| Type the filter while results rebuild | `nk::SearchEntry` keeps keyboard focus and the text editor. The app supplies a stable field key and filters its data | Direct in the Kit |
| Original app at runtime | Compared against the SwiftUI source | Not verified |

Open the notes list, select **Ideas** in row 2 and type `plan` in **Buscar notas**.
The visible rows should be **Ideas**, **Tareas**. The first row should stay marked and
the active note should still be **Ideas**. Escape should clear the filter and return
**Ideas** to row 2. Typing and clearing should keep keyboard focus in the search.
Type `camino` to leave only **Paseo** visible. The active note stays **Ideas** and
the list has no marked row. Escape brings **Ideas** back with its mark.

With the Gallery and Hyalo built, run the focused check in the isolated harness.
Set `NK_HARNESS_BIN`, `HYALO_BIN` and `NK_SETTINGS_DATA` as for the normal Gallery check.

```bash
NK_GALLERY_PLAIN_NOTES=1 NK_DEBUG=fatal-criticals \
  toolkit/gallery/check-headless.sh
```

The check drives pointer, keyboard and direct AT-SPI selection in Hyalo, and reads row
order, selection and focus via AT-SPI at scales 1 and 1.25. It saves the before, filtered
and hidden-selection frames under `NK_HARNESS_LOG`.
