import { join, resolve } from "node:path"

// The format version of build/settings-data (toolkit/PHASE1.md D4): manifest, strings and
// tokens together. Both exporters write it to <out>/version; the native Settings refuses a
// directory whose version is not the one it was built for — a start-up error, never a silent
// fallback. Bump it with any change a reader of the old format would misread.
export const SETTINGS_DATA_VERSION = 1

// The directory an exporter writes: its one argument, or build/settings-data. An option is
// refused, never taken for a directory: `--help` once wrote a whole export into a folder of
// that name at the repository root, and it was committed.
export function outDir(repo, script) {
    const arg = process.argv[2]
    if (arg?.startsWith("-")) {
        const help = arg === "--help" || arg === "-h"
        const usage = `usage: node --experimental-strip-types scripts/${script} [OUT]   (default build/settings-data)`
        ;(help ? console.log : console.error)(help ? usage : `${script}: unknown option ${arg}\n${usage}`)
        process.exit(help ? 0 : 2)
    }
    return resolve(arg ?? join(repo, "build/settings-data"))
}
