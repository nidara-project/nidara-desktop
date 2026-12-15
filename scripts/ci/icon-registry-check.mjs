#!/usr/bin/env node
/*
 * icon-registry-check — every interface icon Nidara asks for can be drawn.
 *
 *   node scripts/ci/icon-registry-check.mjs [--theme <built theme dir>]
 *
 * ── Why this exists ──────────────────────────────────────────────────────────
 *
 * The Nidara icon spec (#587), `assets/icons/nidara/SPEC.md`, lists the interface
 * icon names the desktop asks for, every one an `nd-` name. Its table is THE list
 * since #1204 step 4 (2026-12-15); it was `ICON_NAMES` in the TS shell's
 * `core/Icons.ts`, kept equal to it by this check. A
 * name is looked for in the user's interface icon theme — only one that declares
 * the spec — first, and in `assets/…/<name>-symbolic.svg` second, so the
 * shipped drawing is the end of the chain and the chain must never end in a gap.
 *
 * It breaks silently. A missing icon file is not a compile error and not a
 * runtime error either: GTK hands back `image-missing` (or, for a `Gio.FileIcon`
 * to a path that is not there, nothing at all) and the surface draws a hole where
 * a glyph should be. Nobody finds out until they look at the pixel.
 *
 * So this checks, mechanically:
 *
 *   1. every listed name has its drawing, under `<name>-symbolic.svg`. The suffix
 *      is load-bearing, not a convention: GTK gates recolouring on the FILENAME,
 *      so a drawing that loses it renders black with no error anywhere;
 *   2. no drawing is orphaned — a file no name points at is either dead weight or
 *      a name somebody forgot to list;
 *   3. the spec holds together: every name is `nd-`, none is listed twice, and the
 *      spec version is the same in SPEC.md, the kit's `ICON_SPEC_VERSION`
 *      (`toolkit/crates/nk-icons`) and the Nidara theme's index.theme (without it
 *      Settings would not list our own theme). The spec is what theme authors
 *      build against — a name the desktop asks for that it does not list is an
 *      icon no theme will ever draw.
 *
 * With `--theme <dir>` it also checks an icon theme DIRECTORY as a spec theme:
 * it declares the spec version, and every name resolves in it in BOTH size
 * directories. CI runs it on `assets/icons/nidara`, our own theme, which
 * must be complete. The second half matters on its own: an earlier alias pass
 * wrote names only into `scalable/`, and at 16px GTK then silently drew the thin one.
 */

import { readFileSync, readdirSync, existsSync } from "node:fs"
import { join } from "node:path"

const SPEC = "assets/icons/nidara/SPEC.md"
const KIT = "toolkit/crates/nk-icons/src/lib.rs"
const ASSETS = "assets/icons/nidara/scalable/actions"

let failed = false
const log = s => console.log(s)
const pass = s => log(`  ✓ ${s}`)
const error = s => { failed = true; log(`  ✗ ${s}`) }

// ── 1. Read the list: the spec's table ───────────────────────────────────────
// One row per name, `| \`nd-…\` | …`. Anchored to that shape so a reformat fails
// loudly rather than quietly matching nothing.
const specSrc = readFileSync(SPEC, "utf8")
const names = [...specSrc.matchAll(/^\| `(nd-[^`]+)` \|/gm)].map(m => m[1])
if (names.length < 50) {
    log(`icon-registry-check: only ${names.length} names parsed from ${SPEC}'s table — reformatted?`)
    process.exit(1)
}
log(`${SPEC}: ${names.length} icon names`)

// ── 2. Every name has its drawing ────────────────────────────────────────────
log("\nEvery name has its shipped drawing:")
for (const name of names) {
    if (existsSync(join(ASSETS, `${name}-symbolic.svg`))) pass(`${name}-symbolic.svg`)
    else error(`"${name}" has no ${name}-symbolic.svg in ${ASSETS}: the end of the chain is missing, so this icon draws nothing when the interface theme has no icon for it either.`)
}

// ── 3. No orphaned drawing ───────────────────────────────────────────────────
log("\nEvery shipped drawing is a name somebody asks for:")
const used = new Set(names.map(n => `${n}-symbolic`))
const files = readdirSync(ASSETS).filter(f => f.endsWith(".svg")).map(f => f.slice(0, -4))
for (const file of files) {
    if (used.has(file)) continue
    error(`${file}.svg is in ${ASSETS} but no name points at it — dead weight, a name missing from the spec, or a drawing that lost its -symbolic suffix.`)
}
if (files.every(f => used.has(f))) pass(`${files.length} files, all asked for`)

// ── 4. The spec holds together ───────────────────────────────────────────────
const THEME_INDEX = "assets/icons/nidara/index.theme"
log("\nThe spec's names are nd- names, each listed once:")
for (const name of names) {
    if (!name.startsWith("nd-")) error(`"${name}" is not an nd- name. Interface icons use Nidara's icon spec only; freedesktop names belong to APP icons.`)
}
const dupes = names.filter((n, i) => names.indexOf(n) !== i)
for (const n of dupes) error(`"${n}" is listed twice in ${SPEC}.`)
if (dupes.length === 0) pass(`${names.length} names, none twice`)

const versions = {
    [SPEC]: specSrc.match(/^\*\*Version (\d+)\.\*\*/m)?.[1],
    [KIT]: readFileSync(KIT, "utf8").match(/^pub const ICON_SPEC_VERSION: u32 = (\d+);$/m)?.[1],
    [THEME_INDEX]: readFileSync(THEME_INDEX, "utf8").match(/^X-Nidara-Icon-Spec=(\d+)$/m)?.[1],
}
const specVersion = versions[SPEC]
for (const [file, v] of Object.entries(versions)) {
    if (!v) error(`${file}: spec version not found — reformatted?`)
    else if (v !== specVersion) error(`${file} says spec version ${v}, ${SPEC} says ${specVersion}.`)
}
if (Object.values(versions).every(v => v && v === specVersion)) pass(`spec version ${specVersion} everywhere`)

// ── 5. A built theme covers every standard name, in both sizes ───────────────
const themeFlag = process.argv.indexOf("--theme")
if (themeFlag !== -1) {
    const theme = process.argv[themeFlag + 1]
    if (!theme) {
        log("icon-registry-check: --theme needs a directory")
        process.exit(1)
    }
    const SIZES = ["scalable/actions", "16x16/actions"]
    const declared = readFileSync(join(theme, "index.theme"), "utf8").match(/^X-Nidara-Icon-Spec=(\d+)$/m)?.[1]
    log(`\n${theme}: declares the spec, so Settings lists it:`)
    if (declared === specVersion) pass(`X-Nidara-Icon-Spec=${declared}`)
    else error(`index.theme declares X-Nidara-Icon-Spec=${declared ?? "(nothing)"}, expected ${specVersion}.`)
    log(`\n${theme}: every name resolves, in both size directories:`)
    for (const name of names) {
        // existsSync follows symlinks, which is what we want: the standard names
        // ARE symlinks, and a broken one is exactly the failure being hunted.
        const missing = SIZES.filter(s => !existsSync(join(theme, s, `${name}-symbolic.svg`)))
        if (missing.length === 0) pass(`${name}`)
        else error(`"${name}" is not in the theme's ${missing.join(" or ")}. Nidara's own theme is the end of the chain — a gap here is a glyph nobody can supply.`)
    }
}

if (failed) {
    log("\nicon-registry-check: FAILED")
    process.exit(1)
} else {
    log("\nicon-registry-check: ALL CHECKS PASSED")
}
