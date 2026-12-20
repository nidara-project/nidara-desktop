#!/usr/bin/env node
/**
 * kit-usage-check.mjs — the Rust apps build with the kit, not around it.
 *
 * WHY THIS EXISTS (#1370, 2026-12-20). A review of `apps/` found the shell doing by
 * hand what the kit already does: a surface loop of its own beside
 * `nk::run_shell_surface`, a reader tree of invented roles beside
 * `HostView::semantics`, text sized by numbers beside the type scale, empty drawing
 * areas holding padding, colours written in the code. Each compiles, looks right
 * today, and stops following the kit the day the kit changes. Nothing checked it:
 * `kit-boundary-check.mjs` covers only the old TS kit.
 *
 * Every rule below names a thing an app must ask the kit for. The cases that were
 * there when the rule came are listed in `kit-usage-baseline.json`, file by file,
 * and the list only shrinks:
 *   - a file with MORE cases than listed fails: a new one came in;
 *   - a file with FEWER fails too, until its line in the list is lowered, so a case
 *     moved onto the kit cannot come back unnoticed.
 *
 * Tests are not read: a test may build any tree it checks. A file stops at its
 * first top-level `#[cfg(test)]`; files under `tests/` or `examples/`, and `tests.rs`
 * or `*_tests.rs`, are skipped. Comments are not read.
 *
 * Usage:
 *   node scripts/ci/kit-usage-check.mjs            check apps/ against the list
 *   node scripts/ci/kit-usage-check.mjs --update   rewrite the list from apps/ (only
 *                                                  after moving cases onto the kit)
 *   node scripts/ci/kit-usage-check.mjs --self-test  every rule catches its own case
 * CI: the "Widget registry freshness" job, with a control that plants a case.
 */
import { readFileSync, readdirSync, statSync, writeFileSync, existsSync } from "fs"
import { join, relative, resolve } from "path"

const REPO = resolve(new URL("../..", import.meta.url).pathname)
const APPS = join(REPO, "apps")
const BASELINE = join(REPO, "scripts/ci/kit-usage-baseline.json")

// The roles a surface may name itself, for the root it hangs the kit's tree from.
const ROOTS = "Panel|Window|Alert|Notification|Menu|Dialog|Application"

export const RULES = [
    {
        id: "own-surface-loop",
        re: /\bimpl\s+(?:nk_wayland::)?Application\s+for\b/g,
        fix: "run the surface with the kit's host: nk::run_shell_surface (a layer) or nk::run_window",
    },
    {
        id: "hand-reader-role",
        // A role the app gives a node it builds; comparing with one, or handing one to a
        // kit piece (`.role(...)`), is fine.
        re: new RegExp(
            `(?<!==\\s*(?:\\w+::)?)(?<!\\.role\\(\\s*(?:\\w+::)?)\\bRole::(?!(?:${ROOTS})\\b)[A-Z]\\w*`,
            "g",
        ),
        fix: "let the kit describe its pieces to the reader (HostView::semantics); name only the root",
    },
    {
        id: "hand-text-style",
        // A literal or a field set; `-> TextStyle {` is a function returning one.
        re: /(?<!->\s*(?:\w+::)?)\bTextStyle\s*\{|\b(?:s|style|base|t)\.(?:size|weight)\s*=(?!=)/g,
        fix: "take the text style from the type scale: TypeScale::style(Type, Weight)",
    },
    {
        id: "spacer-drawing-area",
        re: /\bDrawingArea::new\s*\(/g,
        fix: "space with the stack's gap, padding or margin; a slot an app paints is DrawingArea::painted",
    },
    {
        id: "colour-in-code",
        re: /\bColor::new\s*\(\s*\[|\b(?:wash|accent|colou?r|ink|tint|fill)\s*:\s*\[\s*[0-9]/g,
        fix: "take the colour from the tokens (nk::Ink, the look's palette), not a literal",
    },
]

function* sources(dir) {
    for (const entry of readdirSync(dir)) {
        const full = join(dir, entry)
        if (statSync(full).isDirectory()) {
            if (entry === "tests" || entry === "examples" || entry === "target") continue
            yield* sources(full)
        } else if (entry.endsWith(".rs") && entry !== "tests.rs" && !entry.endsWith("_tests.rs")) {
            yield full
        }
    }
}

/** The code a rule reads: up to the first top-level test module, without comments. */
export function code(src) {
    const cut = src.search(/^#\[cfg\(test\)\]/m)
    const body = cut >= 0 ? src.slice(0, cut) : src
    return body
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .split("\n")
        .map((line) => line.replace(/\/\/.*$/, ""))
        .join("\n")
}

export function count(text) {
    const out = {}
    for (const rule of RULES) {
        const n = (text.match(rule.re) ?? []).length
        if (n) out[rule.id] = n
    }
    return out
}

function measure() {
    const found = Object.fromEntries(RULES.map((r) => [r.id, {}]))
    for (const app of readdirSync(APPS)) {
        const src = join(APPS, app, "src")
        if (!existsSync(src)) continue
        for (const file of sources(src)) {
            const rel = relative(REPO, file)
            for (const [id, n] of Object.entries(count(code(readFileSync(file, "utf8"))))) {
                found[id][rel] = n
            }
        }
    }
    for (const id of Object.keys(found)) {
        found[id] = Object.fromEntries(Object.entries(found[id]).sort(([a], [b]) => a.localeCompare(b)))
    }
    return found
}

function selfTest() {
    const planted = {
        "own-surface-loop": "impl nk_wayland::Application for Bar {}",
        "hand-reader-role": "let role = if on { Role::ToggleButton } else { Role::Panel };",
        "hand-text-style": "let s = TextStyle { size: 14., ..base };",
        "spacer-drawing-area": "nk::DrawingArea::new(\"top\", 12.)",
        "colour-in-code": "let c = Color::new([1., 1., 1., 0.5]);",
    }
    const allowed = [
        "let root = Node::new(1, Role::Panel, \"Control Center\");",
        "let s = types.style(Type::Body, Weight::Medium);",
        "fn body(&self) -> nk_text::TextStyle {",
        "let row = nk::ListRow::new(k, t, s).role(nk::Role::Toggle);",
        "let n = tree.find(|n| n.role == Role::Label);",
        "let n = tree.find(|n| n.role == nk_a11y::Role::Label);",
        "nk::DrawingArea::painted(\"dots\", \"\", (w, h), paint)",
        "// Color::new([1., 1., 1., 0.5]) in a comment",
        "#[cfg(test)]\nmod tests { impl Application for Fake {} }",
    ]
    let failed = 0
    for (const rule of RULES) {
        const got = count(code(planted[rule.id] ?? ""))[rule.id] ?? 0
        if (got !== 1) {
            console.error(`self-test: ${rule.id} caught ${got} of its planted case`)
            failed++
        }
    }
    for (const line of allowed) {
        const got = count(code(line))
        if (Object.keys(got).length) {
            console.error(`self-test: allowed code flagged: ${JSON.stringify(line)} → ${JSON.stringify(got)}`)
            failed++
        }
    }
    if (failed) process.exit(1)
    console.log(`kit-usage-check self-test: ${RULES.length} rules catch their case; ${allowed.length} allowed cases pass`)
}

function main() {
    if (process.argv.includes("--self-test")) return selfTest()
    const found = measure()
    if (process.argv.includes("--update")) {
        writeFileSync(BASELINE, JSON.stringify(found, null, 2) + "\n")
        console.log(`kit-usage-check: wrote ${relative(REPO, BASELINE)}`)
        return
    }
    const listed = JSON.parse(readFileSync(BASELINE, "utf8"))
    const errors = []
    let total = 0
    for (const rule of RULES) {
        const now = found[rule.id]
        const was = listed[rule.id] ?? {}
        for (const file of new Set([...Object.keys(now), ...Object.keys(was)])) {
            const n = now[file] ?? 0
            const m = was[file] ?? 0
            total += n
            if (n > m) {
                errors.push(`${file}: ${rule.id} ${m} → ${n} (new case). Instead: ${rule.fix}.`)
            } else if (n < m) {
                errors.push(
                    `${file}: ${rule.id} ${m} → ${n}: moved onto the kit, good. Lower its line in ` +
                        `${relative(REPO, BASELINE)} (node scripts/ci/kit-usage-check.mjs --update).`,
                )
            }
        }
    }
    if (errors.length) {
        for (const e of errors) console.error(`::error::${e}`)
        process.exit(1)
    }
    console.log(`kit-usage-check: ok — ${total} listed cases left, none new (${RULES.length} rules)`)
}

main()
