#!/usr/bin/env node
// The strings the native programs read (Settings, the shell, the lock), exported from the
// SAME files — never a second copy to keep in step:
//
//   <out>/i18n/<locale>.json   i18n/locales/<locale>.json — flat key → string
//
// Settings' pages are its own (apps/settings/pages.json, compiled in); nothing is exported for them.
// usage: node --experimental-strip-types scripts/export-settings-data.mjs [OUT]   (default build/settings-data)
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { SETTINGS_DATA_VERSION, outDir } from "./settings-data-version.mjs"

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..")
const out = outDir(repo, "export-settings-data.mjs")
const write = (path, data) => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, JSON.stringify(data, null, 1) + "\n")
}
// Shared by both exporters: the same number, whichever ran last.
mkdirSync(out, { recursive: true })
writeFileSync(join(out, "version"), `${SETTINGS_DATA_VERSION}\n`)

const localeDir = join(repo, "i18n/locales")
const locales = readdirSync(localeDir).filter(f => f.endsWith(".json")).sort()
for (const file of locales) {
    const strings = JSON.parse(readFileSync(join(localeDir, file), "utf8"))
    for (const [key, value] of Object.entries(strings))
        if (typeof value !== "string") throw new Error(`${file}: ${key} is not a string`)
    write(join(out, "i18n", file), strings)
}
console.log(`export-settings-data: ${locales.length} locales → ${out}`)
