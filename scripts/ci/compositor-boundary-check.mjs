#!/usr/bin/env node
/**
 * compositor-boundary-check.mjs — no script in bin/ runs `hyprctl` (#682).
 *
 * They ask `bin/nidara-wm`, which answers from Hyalo's IPC in the shapes they read. The one
 * exception is nidara-doctor's version line.
 *
 * Usage:  node scripts/ci/compositor-boundary-check.mjs
 */

import { readFileSync, readdirSync, statSync } from "fs"
import { join, resolve } from "path"

const ROOT = resolve(new URL("../..", import.meta.url).pathname)
let failed = false
let read = 0

// Scripts in any language, so a line-based look — comments (# or //) skipped.
for (const name of readdirSync(join(ROOT, "bin"))) {
    if (name === "nidara-wm" || statSync(join(ROOT, "bin", name)).isDirectory()) continue
    read++
    readFileSync(join(ROOT, "bin", name), "utf8").split("\n").forEach((line, i) => {
        const code = line.replace(/(^|\s)(#|\/\/).*$/, "")
        if (!/\bhyprctl\b/.test(code) || /hyprctl version/.test(code)) return
        failed = true
        console.error(`✗ bin/${name}:${i + 1} runs hyprctl. Ask bin/nidara-wm instead; if it lacks the question, add it there.`)
    })
}

if (failed) process.exit(1)
console.log(`compositor-boundary-check: ok — none of the ${read} scripts in bin/ runs hyprctl (#682)`)
