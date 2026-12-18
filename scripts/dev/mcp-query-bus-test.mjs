#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the actual stdio request handler without opening a bus or reading any apps.
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import vm from "node:vm"

const source = readFileSync(new URL("../../bin/nidara-mcp", import.meta.url), "utf8")
const server = new vm.Script(source.slice(source.indexOf("const PROTOCOL_VERSION"), source.indexOf("const stdout ="))
    + "\n" + source.slice(source.indexOf("function handle(msg)"), source.indexOf("const loop ="))
    + "\nhandle(request)")

function query({ env = {}, uid = 1234, dirOwner = uid, busOwner = uid, mode = 0o40700,
                 socket = 0o140660, missing = false, denied = "", tool = "query_app" } = {}) {
    const set = {}
    let response, spawned = false, inspected = false
    const launcher = {
        setenv(key, value, overwrite) {
            assert.equal(overwrite, false)
            set[key] = value
        },
        spawnv() {
            spawned = true
            return { communicate_utf8: () => [true, "{}", ""], get_successful: () => true }
        },
    }
    const Gio = {
        SettingsSchemaSource: { get_default: () => ({ lookup: () => true }) },
        Settings: class {
            get_value(key) { return { recursiveUnpack: () => key !== denied } }
        },
        Credentials: { new: () => ({ get_unix_user: () => uid }) },
        FileQueryInfoFlags: { NOFOLLOW_SYMLINKS: 1 },
        File: { new_for_path: path => ({
            query_info(_, flags) {
                inspected = true
                assert.equal(flags, 1)
                if (missing) throw new Error("no runtime")
                const bus = path.endsWith("/bus")
                const attrs = { "unix::uid": bus ? busOwner : dirOwner, "unix::mode": bus ? socket : mode }
                return { get_attribute_uint32: name => attrs[name] }
            },
        }) },
        SubprocessLauncher: { new: () => launcher },
        SubprocessFlags: { STDOUT_PIPE: 1, STDERR_PIPE: 2 },
    }
    server.runInNewContext({
        Gio, GLib: { getenv: key => env[key] ?? null, find_program_in_path: name => name },
        request: { id: 1, method: "tools/call", params: { name: tool, arguments: { app: "fixture" } } },
        reply: (_, r) => { response = r },
    })
    if (denied) {
        assert.equal(response.isError, true)
        assert.equal(spawned || inspected, false)
    } else {
        assert.equal(spawned, true, JSON.stringify(response))
        assert.ok(!response.isError, JSON.stringify(response))
    }
    return set
}

assert.deepEqual(query(), { DBUS_SESSION_BUS_ADDRESS: "unix:path=/run/user/1234/bus" })
for (const key of ["DBUS_SESSION_BUS_ADDRESS", "DBUS_STARTER_ADDRESS", "XDG_RUNTIME_DIR",
                   "AT_SPI_BUS_ADDRESS", "NK_HARNESS_RUN"]) {
    assert.deepEqual(query({ env: { [key]: "private" } }), {})
}
for (const opts of [{ uid: 0 }, { dirOwner: 88 }, { busOwner: 88 }, { mode: 0o40755 },
                    { mode: 0o120700 }, { socket: 0o100600 }, { socket: 0o120777 },
                    { missing: true }, { denied: "allow-mcp" }, { denied: "allow-computer-use" },
                    { tool: "list_actions" }]) {
    assert.deepEqual(query(opts), {})
}
console.log("PASS query_app bus discovery, private sessions and gates")
