# Nidara — History: Hyprland, AGS and the TypeScript desktop

Moved out of `SKILL.md` (2026-12-18) so the entry point stays short. Nothing here describes how
the desktop runs today; it is the record of what was there and why it went, so a passage in
another reference that still talks about Hyprland, AGS or the TS shell can be read in context.

## Hyprland is gone (#685)

⚠️ **Hyprland is GONE since #685** (owner's decision, 2026-11-28; the move was decided
2026-10-01). The compositor is **Hyalo**, Nidara's own, on Smithay (Rust), in `hyalo/`; the plan
with the parity table was issue #680, the evidence #679. The package no longer depends on
Hyprland, hypridle, hyprsunset or xdg-desktop-portal-hyprland; `config/hypr/`, the Hyprland
session (`bin/nidara`, `nidara.desktop`), the TS shell's launcher and units (`bin/nidara-ui`,
`nidara.service`, `nidara-sessiond-legacy.service`) and hypridle's sleep hooks are deleted. The
login is ours too (#1195): `nidara-login`, running `nidara-lock` on Hyalo in login mode. The
next release (Rust, Hyalo only) is a CLEAN INSTALL — no upgrade path from the TS release is
built; old personal config it does not understand is ignored, never fatal.

## The GTK desktop is gone, whole (#1204, 2026-12-24)

The TS shell and Settings went first (December 2026), then what was left: the old installer and
the GTK kit (`ui/lib/nidara-kit/`), with its stylesheets, the bundler (`scripts/bundle.sh`), the GI
typings and the checks that only read them. Three things had to move or be decided:

- **The measures.** The text sizes, spaces, radii, motion and window widths the Rust kit reads were
  still exported from the kit's SCSS and TypeScript. They are written in `toolkit/tokens/scale.json`
  now; the export was compared value by value and is the same. `static.json` keeps its two halves'
  old names, `scss` and `ts`: installed apps read them.
- **`libnidara-wl`**, the GTK programs' way to the compositor, is no longer installed. `lib/nidara-wl/`
  stays because two GJS probes of the Hyalo smoke test speak the protocols through it.
- **GJS stays** for the eight programs in `bin/` that serve agents and the portal. The package no
  longer depends on GTK, gtk4-layer-shell or libnma.

## AGS is gone (2026-08-18)

⚠️ **AGS is GONE, entirely, since 2026-08-18** — runtime first (`ui/lib/{host,process,file,app-id}.ts` replaced its four modules), toolchain the same day:

| was | is | what it actually was |
|---|---|---|
| `ags bundle` | `scripts/bundle.sh` | esbuild with a fixed flag set (the JS API, `scripts/bundle.mjs`, since #108 phase 3) + a bash wrapper around the JS. `--kit-external=<dir>` makes the app LOAD nidara-kit from `<dir>` instead of bundling it — the shell, greeter and lock ship that way (`architecture.md` → "The kit's CODE is loaded, not bundled") |
| `ags run` | `scripts/run.sh` | the same bundle; shell uses its native libgjs host, other entries use `gjs` |
| `ags types -d .` | `scripts/gen-types.sh` | one `npx @ts-for-gir/cli generate` call |
| `ags request` | `nidara-ipc` | a D-Bus call to `io.Astal.ags`, now `org.nidara.Shell` |

The flags in `bundle.sh` are AGS's, transcribed and **verified**: all three bundles come out
byte-identical to what `ags bundle` produced. Two of them are load-bearing and their comments say
so — `--tsconfig` (via `target: ES2020` it turns `useDefineForClassFields` OFF, and define-semantics
on a GObject subclass would shadow the property accessors) and the wrapper's `LD_PRELOAD` (no
gtk4-layer-shell ⇒ no bar, no dock, nothing in the log). See `references/architecture.md` →
"The application host is OURS" and `references/dev-workflow.md` → "The toolchain is ours".
