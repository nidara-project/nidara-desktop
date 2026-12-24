#!/usr/bin/env node
// The design tokens the native Settings paints with (toolkit/PHASE1.md D4), from
// the toolkit's own token files and the old kit's sheet:
//
//   <out>/tokens/static.json   mode-independent: every variable of the kit's `_tokens.scss`
//                              (sass enumerates them itself, `meta.module-variables`) and
//                              every plain-data export of `platform/tokens.ts`
//   <out>/tokens/glass.json    the glass, from toolkit/tokens/glass.json: each kind of pane's tone,
//                              ink tone and shadow by its shorter side, dark/light × reduce
//                              transparency, its lens, ink, veil and blur. Each step of the
//                              control piece also carries `toolkit/tokens/control.json`: how a
//                              control answers its backdrop, its states' washes, its inks.
//   <out>/tokens/components.json common geometry, named content widths and D8 list data,
//                              per dark/light × reduce transparency, separate from material.
//
// A loader stubs `gi://` and resolves the kit's extension-less imports, so the kit (frozen, #818) is
// run as it is, untouched.
// usage: node --experimental-strip-types scripts/export-tokens.mjs [OUT]   (default build/settings-data)
//        SASS="…" overrides the compiler (default: npx --yes sass@1.97.3, as the styles job)
import { execSync } from "node:child_process"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { register } from "node:module"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"
import { SETTINGS_DATA_VERSION, outDir } from "./settings-data-version.mjs"

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..")
const out = outDir(repo, "export-tokens.mjs")
const kit = join(repo, "ui/lib/nidara-kit")
const write = (path, data) => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, JSON.stringify(data, null, 1) + "\n")
}
// Shared by both exporters: the same number, whichever ran last.
mkdirSync(out, { recursive: true })
writeFileSync(join(out, "version"), `${SETTINGS_DATA_VERSION}\n`)

register("data:text/javascript," + encodeURIComponent(`
    import { existsSync } from "node:fs"
    import { fileURLToPath } from "node:url"
    export async function resolve(spec, ctx, next) {
        if (spec.startsWith("gi://")) return { url: "data:text/javascript,export default {}", shortCircuit: true }
        if (/^\\.\\.?\\//.test(spec) && !/\\.[cm]?[jt]s$/.test(spec) && ctx.parentURL?.startsWith("file:")) {
            const u = new URL(spec + ".ts", ctx.parentURL)
            if (existsSync(fileURLToPath(u))) return { url: u.href, shortCircuit: true }
        }
        return next(spec, ctx)
    }`))

// ── static ───────────────────────────────────────────────────────────────
const sass = process.env.SASS || "npx --yes sass@1.97.3"
const css = execSync(`${sass} --stdin --no-source-map --load-path=${join(kit, "styles")}`, {
    input: '@use "sass:meta";\n@use "tokens";\n'
        + ':root { @each $k, $v in meta.module-variables("tokens") { --#{$k}: #{meta.inspect($v)}; } }\n',
    encoding: "utf8",
})
const scss = Object.fromEntries([...css.matchAll(/^\s*--([\w-]+):\s*(.*);$/gm)].map(m => [m[1], m[2]]))
const tsTokens = await import(pathToFileURL(join(kit, "platform/tokens.ts")).href)
const ts = Object.fromEntries(Object.entries(tsTokens).filter(([, v]) => typeof v !== "function"))
write(join(out, "tokens/static.json"), { scss, ts })

// ── glass ────────────────────────────────────────────────────────────────
// The glass's values and their sources: toolkit/tokens/glass.json; its rules: toolkit/GLASS.md.
const glass = JSON.parse(readFileSync(join(repo, "toolkit/tokens/glass.json"), "utf8"))
/** One face of a piece's tone at a shorter side of `side` px, as the protocol takes it. */
const faceOf = (piece, face, side, reduceTransparency) => {
    const { sizedCeiling, ...faces } = glass.pieces[piece]
    let t = { saturation: 1, ceiling: 1, lift: 0, gain: 1, wash: [0, 0, 0, 0], ambient: 0, ambientLift: 0, ambientGain: 1 }
    if (reduceTransparency) t.wash = [...glass.solid[face], glass.solid.opacity]
    else {
        t = { ...t, ...faces[face] }
        if (sizedCeiling && face === "dark") {
            const c = glass.sizedCeiling
            const grown = Math.min(Math.max((side - c.smallSide) / (c.largeSide - c.smallSide), 0), 1)
            t.ceiling = c.small + (c.large - c.small) * grown
        }
    }
    const [r, g, b, a] = t.wash
    return { ...t, wash: { r, g, b, a } }
}
/** A pane of `piece` in a mode: its tone, the light one its text's ink takes, its shadow. */
const paneTone = (piece, light, side, reduceTransparency) => ({
    tone: faceOf(piece, light ? "light" : "dark", side, reduceTransparency),
    inkTone: light ? null : faceOf(piece, "light", side, reduceTransparency),
    shadow: glass.shadows[glass.pieces[piece].shadow]?.[light ? "light" : "dark"] ?? null,
})
// Every whole side from 0 to past the widest ramp the material sizes by; a step where the
// answer changes, so a reader takes the last step at or under its pane's side (rounded, as the
// material rounds it).
const SIDES = 400
// A control on glass (toolkit/CONTRACT.md, "Floating control capsule"): `default`, then every
// entry of `variants` whose dark/reduceTransparency match, field by field.
const control = JSON.parse(readFileSync(join(repo, "toolkit/tokens/control.json"), "utf8"))
const focus = JSON.parse(readFileSync(join(repo, "toolkit/tokens/focus.json"), "utf8"))
const list = JSON.parse(readFileSync(join(repo, "toolkit/tokens/list.json"), "utf8"))
const choices = JSON.parse(readFileSync(join(repo, "toolkit/tokens/choices.json"), "utf8"))
const range = JSON.parse(readFileSync(join(repo, "toolkit/tokens/range.json"), "utf8"))
const switchLook = JSON.parse(readFileSync(join(repo, "toolkit/tokens/switch.json"), "utf8"))
const bar = JSON.parse(readFileSync(join(repo, "toolkit/tokens/bar.json"), "utf8"))
const badge = JSON.parse(readFileSync(join(repo, "toolkit/tokens/badge.json"), "utf8"))
const shortcut = JSON.parse(readFileSync(join(repo, "toolkit/tokens/shortcut.json"), "utf8"))
const frame = JSON.parse(readFileSync(join(repo, "toolkit/tokens/frame.json"), "utf8"))
const status = JSON.parse(readFileSync(join(repo, "toolkit/tokens/status.json"), "utf8"))
const structure = JSON.parse(readFileSync(join(repo, "toolkit/tokens/structure.json"), "utf8"))
const adaptive = JSON.parse(readFileSync(join(repo, "toolkit/tokens/adaptive.json"), "utf8"))
const table = JSON.parse(readFileSync(join(repo, "toolkit/tokens/table.json"), "utf8"))
const tabs = JSON.parse(readFileSync(join(repo, "toolkit/tokens/tabs.json"), "utf8"))
const tooltip = JSON.parse(readFileSync(join(repo, "toolkit/tokens/tooltip.json"), "utf8"))
const popover = JSON.parse(readFileSync(join(repo, "toolkit/tokens/popover.json"), "utf8"))
const chooser = JSON.parse(readFileSync(join(repo, "toolkit/tokens/chooser.json"), "utf8"))
const cropper = JSON.parse(readFileSync(join(repo, "toolkit/tokens/cropper.json"), "utf8"))
const map = JSON.parse(readFileSync(join(repo, "toolkit/tokens/map.json"), "utf8"))
const color = JSON.parse(readFileSync(join(repo, "toolkit/tokens/color.json"), "utf8"))
const check = JSON.parse(readFileSync(join(repo, "toolkit/tokens/check.json"), "utf8"))
const wallpaper = JSON.parse(readFileSync(join(repo, "toolkit/tokens/wallpaper.json"), "utf8"))
const search = JSON.parse(readFileSync(join(repo, "toolkit/tokens/search.json"), "utf8"))
const dropdown = JSON.parse(readFileSync(join(repo, "toolkit/tokens/dropdown.json"), "utf8"))
const button = JSON.parse(readFileSync(join(repo, "toolkit/tokens/button.json"), "utf8"))
const scrollbar = JSON.parse(readFileSync(join(repo, "toolkit/tokens/scrollbar.json"), "utf8"))
const rows = JSON.parse(readFileSync(join(repo, "toolkit/tokens/rows.json"), "utf8"))

const header = JSON.parse(readFileSync(join(repo, "toolkit/tokens/header.json"), "utf8"))
const capsule = JSON.parse(readFileSync(join(repo, "toolkit/tokens/capsule.json"), "utf8"))
const tile = JSON.parse(readFileSync(join(repo, "toolkit/tokens/tile.json"), "utf8"))
const iconGrid = JSON.parse(readFileSync(join(repo, "toolkit/tokens/icon-grid.json"), "utf8"))
const notification = JSON.parse(readFileSync(join(repo, "toolkit/tokens/notification.json"), "utf8"))
const picture = JSON.parse(readFileSync(join(repo, "toolkit/tokens/picture.json"), "utf8"))
const variantFor = (recipe, dark, reduceTransparency) => recipe.variants
    .filter(o => (o.dark ?? dark) === dark && (o.reduceTransparency ?? reduceTransparency) === reduceTransparency)
    .reduce((acc, o) => ({ ...acc, ...Object.fromEntries(Object.entries(o).filter(([k]) => k !== "dark" && k !== "reduceTransparency")) }),
        recipe.default)
const controlFor = (dark, reduceTransparency) => {
    const { response, states, ink } = variantFor(control, dark, reduceTransparency)
    return { response, states, ink }
}
const variants = []
const componentVariants = []
for (const dark of [true, false])
    for (const reduceTransparency of [false, true]) {
        const pieces = {}
        for (const piece of Object.keys(glass.pieces)) {
            const steps = []
            for (let side = 0; side <= SIDES; side++) {
                const answer = JSON.stringify(paneTone(piece, !dark, side, reduceTransparency))
                if (steps.at(-1)?.answer !== answer) steps.push({ side, answer })
            }
            if (steps.at(-1).side === SIDES) throw new Error(`glass: ${piece} still changes at ${SIDES} px`)
            const extra = piece === "control" ? controlFor(dark, reduceTransparency) : {}
            pieces[piece] = steps.map(({ side, answer }) => ({ fromSide: side, ...JSON.parse(answer), ...extra }))
        }
        // The ink: when a pane's text turns dark (Hyalo measures the darkest point under it, WCAG
        // luminance), as the shell asks it — null with reduce transparency (no ink). The veil the
        // Control Center's panes lie on (`trackVeilRegion`) — null with reduce transparency too.
        const lens = reduceTransparency ? { ...glass.lens, refraction: 0, lensing: 0 } : glass.lens
        variants.push({ dark, reduceTransparency, glass: lens, ink: reduceTransparency ? null : glass.ink,
            veil: reduceTransparency ? null : glass.veil, pieces })
        const pixels = key => {
            const value = Number.parseFloat(scss[key])
            if (!Number.isFinite(value)) throw new Error(`missing component geometry: ${key}`)
            return value
        }
        componentVariants.push({ dark, reduceTransparency,
            focus: variantFor(focus, dark, reduceTransparency),
            list: variantFor(list, dark, reduceTransparency),
            choices: variantFor(choices, dark, reduceTransparency),
            range: variantFor(range, dark, reduceTransparency),
            switch: variantFor(switchLook, dark, reduceTransparency),
            bar: variantFor(bar, dark, reduceTransparency),
            badge: variantFor(badge, dark, reduceTransparency),
            shortcut: variantFor(shortcut, dark, reduceTransparency),
            frame: variantFor(frame, dark, reduceTransparency),
            status: variantFor(status, dark, reduceTransparency),
            structure: variantFor(structure, dark, reduceTransparency),
            adaptive: variantFor(adaptive, dark, reduceTransparency),
            table: variantFor(table, dark, reduceTransparency),
            tabs: variantFor(tabs, dark, reduceTransparency),
            tooltip: variantFor(tooltip, dark, reduceTransparency),
            popover: variantFor(popover, dark, reduceTransparency),
            chooser: variantFor(chooser, dark, reduceTransparency),
            cropper: variantFor(cropper, dark, reduceTransparency),
            map: variantFor(map, dark, reduceTransparency),
            color: variantFor(color, dark, reduceTransparency),
            check: variantFor(check, dark, reduceTransparency),
            rows: variantFor(rows, dark, reduceTransparency),
            dropdown: variantFor(dropdown, dark, reduceTransparency),
            button: variantFor(button, dark, reduceTransparency),
            scrollbar: variantFor(scrollbar, dark, reduceTransparency),

            capsule: variantFor(capsule, dark, reduceTransparency),
            tile: variantFor(tile, dark, reduceTransparency),
            iconGrid: variantFor(iconGrid, dark, reduceTransparency),
            notification: variantFor(notification, dark, reduceTransparency),
            picture: variantFor(picture, dark, reduceTransparency),
            header: variantFor(header, dark, reduceTransparency),
            search: variantFor(search, dark, reduceTransparency),
            wallpaper: variantFor(wallpaper, dark, reduceTransparency),
            common: { padding: pixels("space-3"), gap: pixels("space-1"),
                radius: ts.RADIUS.sm, groupRadius: ts.RADIUS.md },
            widths: { form: { preferred: ts.WINDOW_LAYOUT.content, floor: ts.WINDOW_LAYOUT.contentFloor },
                reading: null, none: null },
        })
    }
write(join(out, "tokens/glass.json"), {
    inputs: { dark: "appearance.darkMode", reduceTransparency: "accessibility.reduceTransparency" },
    blur: glass.blur,
    variants,
})

write(join(out, "tokens/components.json"), {
    inputs: { dark: "appearance.darkMode", reduceTransparency: "accessibility.reduceTransparency" },
    variants: componentVariants,
})

console.log(`export-tokens: ${Object.keys(scss).length} scss + ${Object.keys(ts).length} ts static, `
    + `${variants.length} glass variants of ${Object.keys(variants[0].pieces).length} pieces, `
    + `${componentVariants.length} component variants → ${out}/tokens`)
