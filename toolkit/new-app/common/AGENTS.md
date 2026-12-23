# Working on @NAME@

A Nidara app. It depends on one crate, `nidara-kit`, and writes `nk::`.

- **Only the kit's pieces.** Never draw a control by hand or choose a colour or a measure: the
  person's accent, mode, contrast and text size arrive through the kit. If a piece is missing, say
  so instead of imitating it. `nk::shell` is the desktop's, not an app's.
- **What exists:** `/usr/share/doc/nidara-kit/API.txt` lists every name with its signature;
  `examples.rs` beside it has a short, working example of each piece, and `VIEW.md` explains
  them. `nidara-kit-gallery` shows them all, each with its code.
- **State lives in the model.** `content` describes the page from it, `activate` changes it and
  returns whether anything changed. Nothing else touches the page.
- **Actions** are declared once in `nk::actions!`. The names in quotes do not change.
- **Keys:** a control, a field or a list has a key of its own that stays the same between pages.
- **Words** go in every file of `i18n/`, and in the code through `t`, `tf` and `tn`. Never write
  one in the code. `cargo test` fails when a language lacks one.
- **Questions** are the model's `alert`, files its `file_question`, and what else opens over the
  window (About, shortcuts, a font, a colour, a form) its `dialog`: never a page that imitates one.
  What edits files keeps an `nk::assemblies::Document`.
- Before finishing: `cargo fmt`, `cargo clippy`, `cargo test`, and open the app.
