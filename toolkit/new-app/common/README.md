# @NAME@

An app for the Nidara desktop, on its kit.

    cargo run                       # open it
    cargo test                      # its own tests, and the kit's: its words, its code, its windows
    NK_PICTURES=target/pictures cargo test   # and pictures of its windows there
    cd packaging && makepkg -si     # build its Arch package and install it

| Path | What |
|---|---|
| `src/main.rs` | The app |
| `i18n/` | Its words, one file per language |
| `data/` | Its launcher and its icon |
| `packaging/PKGBUILD` | Its Arch package; choose a licence there |

A new language is a file in `i18n/` and its code in `nk::strings!`.
