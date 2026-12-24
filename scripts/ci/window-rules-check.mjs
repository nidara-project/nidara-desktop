#!/usr/bin/env node
// window-rules-check — every window rule we ship names a window the source declares.
//
// A rule in config/hyalo/hyalo.toml (`[rules.NAME]`) is a string matched against the app id a
// window announces, and nothing else connects the two: rename one and the rule stops
// matching, with no error anywhere. So the app ids are read from the windows themselves
// (nk-wayland's `Options { app_id: "…" }`, the kit's `WindowOptions::new("…", …)`), and a rule
// that names one of ours nothing declares fails. (That the patterns compile is Hyalo's own
// check when it loads the file, covered by its unit tests.)
import { readFileSync, readdirSync, statSync } from "node:fs"
import { join } from "node:path"

const CONFIG = "config/hyalo/hyalo.toml"
let bad = 0
const fail = (msg) => { bad++; console.error(`  FAIL  ${msg}`) }

const declared = new Map()   // app id → the file that declares it
for (const file of [...walk("toolkit"), ...walk("apps")]) {
    if (!file.endsWith(".rs")) continue
    const src = readFileSync(file, "utf8")
    if (/\bnk_wayland\b/.test(src))
        for (const m of src.matchAll(/\bOptions\s*\{[^{}]*?\bapp_id\s*:\s*"([^"\\]+)"/g))
            declared.set(m[1], file)
    // The app id is the first argument: a literal, or a `const NAME: &str = "…"` of the file.
    const consts = new Map([...src.matchAll(/\bconst\s+([A-Z_][A-Z0-9_]*)\s*:\s*&str\s*=\s*"([^"\\]+)"/g)].map(m => [m[1], m[2]]))
    for (const m of src.matchAll(/\bWindowOptions::[a-z_]+\(\s*(?:"([^"\\]+)"|([A-Z_][A-Z0-9_]*))/g)) {
        const id = m[1] ?? consts.get(m[2])
        if (id) declared.set(id, file)
    }
}
console.log("app ids our windows declare:")
for (const [id, file] of [...declared].sort()) console.log(`  ${id}: ${file}`)

// `^(a\.b|c)$` → ["a.b", "c"]. A pattern that is not a plain list of names gives names that
// are not ours, which is right: that rule is about somebody else's windows.
const names = (pattern) => pattern.replace(/^\^/, "").replace(/\$$/, "").replace(/^\((.*)\)$/, "$1")
    .split("|").map(s => s.replace(/\\(.)/g, "$1"))

const toml = readFileSync(CONFIG, "utf8")
let rules = 0
for (const m of toml.matchAll(/^\[rules\.([\w-]+)\]\s*\n([\s\S]*?)(?=^\[|(?![\s\S]))/gm)) {
    rules++
    const where = `${CONFIG}:${toml.slice(0, m.index).split("\n").length}`
    const field = (key) => m[2].match(new RegExp(`\\b${key}\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`))?.[1].replace(/\\(.)/g, "$1")
    for (const key of ["app_id", "initial_app_id"])
        for (const id of names(field(key) ?? ""))
            if (/^(org\.nidara\.|nidara-)/.test(id) && !declared.has(id))
                fail(`rule ${m[1]} (${where}) names \`${id}\` in ${key}, which no window in toolkit/ or apps/ declares.`)
    // A title follows the window's content and its language: our own are never matched by it.
    for (const key of ["title", "initial_title"])
        if (field(key) !== undefined) fail(`rule ${m[1]} (${where}) matches a ${key}. Match the app id instead.`)
}
if (!rules) fail(`${CONFIG}: no [rules.NAME] read — the parser here and the file disagree`)

if (bad) { console.error(`\nwindow-rules-check: ${bad} problem(s).`); process.exit(1) }
console.log(`\nwindow-rules-check: ok — ${rules} rules, and every app id of ours they name is declared.`)

function walk(dir) {
    return readdirSync(dir).filter(e => e !== "target").flatMap(e => {
        const p = join(dir, e)
        return statSync(p).isDirectory() ? walk(p) : [p]
    })
}
