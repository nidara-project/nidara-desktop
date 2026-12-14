# Hyalo's IPC contract (#1071)

What goes over Hyalo's JSON socket, as Rust types: every `Request`, every `Reply` and
`Response`, every `Event` with its stamp (`Stamped`), the socket's path, and a client in two
forms, blocking (`client`) and on Tokio (`tokio_client`, feature `tokio`). Hyalo writes these
types and every Rust client reads them: Hyalo itself, the shell (`apps/shell/src/hyalo.rs`),
sessiond (followers, power, the applications observer) and `nidara-ipc`. A field renamed or
retyped here fails to compile on both sides at once, instead of reading as nothing in one
client.

The wire is unchanged from before the crate: one JSON object per line, both ways. A reply is
`{"ok": {"kind": …}}`, `{"error": "…"}` or `{"error": "…", "code": "AccessDenied"}`. An event
is its fields plus `epoch`, `serial` and `time_us` at the top level. `event_stream` answers
`{"ok": {"kind": "handled"}}` first, and with `snapshot: true` a `snapshot` event next.

## What a reader tolerates

Hyalo and its clients ship in one package, but a client may meet a Hyalo older or newer than
itself for as long as a session runs across an update. Each rule has a test in `src/tests.rs`,
and each test has been checked to fail without its rule.

| Case | Read as |
| --- | --- |
| A field this reader does not know | ignored |
| A field the writer did not have yet | its default, except a window's or workspace's `id`, an output's `name` and a workspace's `mode`, without which the item is not read |
| An idle step not reported (`IdleInfo`) | `None`, never 0, which would read as "never" |
| An item of a REPLY's list it cannot read | dropped, the rest kept (`windows`, `workspaces`, `outputs`, `layers`) |
| An item of an EVENT's list it cannot read | the whole event fails: a stream that missed a window must reconnect, not go on without it |
| An event it does not know | `Event::Unknown`, which takes its serial and changes nothing |
| A known event missing a field | the line fails; the applications observer reconnects |

`config`, `stats` and `power_info` stay free-form JSON (`serde_json::Value`): their shape is
the configuration file's or the renderer's own, and they are read field by field where used.

## One uninterrupted session (#1069)

A permission request can outlive a lock and unlock. Two reads of the current lock state
would accept the old answer. The Tokio client's `ActiveSession` subscribes with a snapshot
and ends at the first lock, sleep, seat change, missing event, unknown event or stream loss.
For a delayed decision, `current()` obtains a second snapshot and waits for the original
stream to reach its serial in the same epoch. A failed check ends the request. Keep the
watch alive through the effect and test `valid()` on the thread applying it.
This checks continuity of the trusted caller's compositor connection. Process identity
and the permission for a particular action need separate checks.

## Changing it

- A new field, request or event goes here, in Hyalo and in the readers that need it, in the
  same change. Hyalo re-exports the types at their old paths (`ipc/mod.rs`, `wm/mod.rs`,
  `outputs.rs`, `render/window.rs`, `config.rs`, `ipc/observe.rs`).
- Hyalo's idle configuration (`config::IdleConfig`, which refuses unknown fields) stays Hyalo's;
  `IdleConfig::info` turns it into `IdleInfo` naming every field, so a new step does not compile
  until it is reported.
- A test's fake Hyalo answers what Hyalo answers: a reply with its `kind`, the stream's
  acknowledgement, stamped events. Two fakes did not before this crate, and nothing noticed.

## Where it is built and tested

The crate is a member of the **session** workspace: CI's sessiond job formats, lints and tests
it with sessiond's own crates. Also check the optional Tokio client by itself. Workspace and
test dependencies can otherwise mask missing runtime features.

```bash
cargo check --manifest-path session/Cargo.toml -p nidara-hyalo-ipc --lib
cargo check --manifest-path session/Cargo.toml -p nidara-hyalo-ipc --lib --features tokio
cargo test --manifest-path session/Cargo.toml -p nidara-hyalo-ipc --features tokio
```

Hyalo and the shell use it as a path dependency. ⚠️ Never make it a member of Hyalo's
workspace: `cargo fmt --all` follows a path dependency into its workspace, so the session and
toolkit format checks would then reach `hyalo/`, which is formatted by hand (measured: 1,504
diffs in Hyalo, both checks failing).
