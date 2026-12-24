# Containing a single task (#1069)

`nidara-agent-broker` is a private executable in the session workspace. A trusted
host starts it for **one** task. The host owns the human prompt and the application
connection. The broker owns the worker, the decisions it can reuse, and revocation.
Neither the shell nor sessiond loads inference code.

The executable has no public socket, bus name, install rule or Assistant route.
The current host and worker are fixtures with synthetic data. This lets us verify
the boundary before deciding the Assistant service contract (#1070) or exposing
app actions to agents. An independently launched process, including a terminal
client using MCP, stays outside this guarantee.

## What crosses the boundary

1. The host passes one end of an anonymous Unix socket pair as fd 0. Both ends
   must be unnamed and the peer must be the immediate parent under the same uid.
   The broker watches its pidfd and rechecks the executable before effects.
   The parent is trusted for **its own** offers and data. A caller starting a
   broker cannot give itself any authority over another host.
2. The host assigns the agent and task IDs, selects the worker and supplies up
   to 64 immutable offers. Each has an application, a declared action, a live
   instance, an object at a revision, a display label, an effect, risk and undo
   information. The worker receives only one-use slot numbers. A worker request
   can contain only `{"call":1}` with a slot chosen from that list. Unknown and
   repeated slots fail. Malformed input or extra fields end the task.
   A task may also declare **proposals**: actions the worker asks for by name with
   values it chooses while it works, `{"propose":"focusWorkspace","values":["3"]}`.
   The broker passes on only a declared name. The host checks the values and answers
   with one exact offer, or none. That offer must have the declared application,
   action, risk, undo and kind (it reads or it changes), or the task ends. From there
   it is an offer like any other. The values are the worker's words: untrusted.
3. The broker subscribes to Config1 before reading policy. Sight is required
   for every task. A task offering or declaring any change also needs control.
   Missing, unreadable and false policy deny the task. These are upper limits.
   They grant none of the concrete operations by themselves.
4. A prompt travels **only** on the host channel. It carries the precise offer,
   including a new value or named destination where applicable. A choice must
   match the outstanding serial and the observed instance, object and revision.
   Once is consumed. Within this task, Always and Never refer to the exact
   offer shown by the host. Only its one-use slot may differ. A change to the
   label, app, action, instance, object, revision, effect (including replacement
   value or delivery destination), risk or undo policy requires a new prompt.
   The broker remembers the same offer the host displays. There is no separate
   scope for the host to widen. Always takes effect only after a successful
   application. No choice or live reference is persisted across launches.
   **The risk decides the question.** Low runs without one and the host shows what was
   done; the audit says `low-risk`, not a person's choice. An offer is refused as low if
   it delivers something outside, or changes something that cannot be undone. Destructive
   is asked every time: "always" ends the task.
5. The broker rechecks Config1, the uninterrupted Hyalo session and the host
   before issuing an apply. **The application must compare and apply atomically**.
   An apply request may already be queued when the task ends. Cancel pending
   work on revocation or EOF. The original host channel must still be open,
   the session active and policy valid at the point of effect. Reject a stale
   revision, a different object or instance, or a failed precondition there.
   An unacknowledged effect is unknown and never retried. Only an authorized,
   successful read can return text. The broker rechecks policy before releasing
   that text.
6. Each side uses bounded newline-delimited JSON. The host has one request in
   flight and can revoke at any point, including while a worker is stalled.
   Interaction with a real service must preserve the separation between worker
   input and trusted decisions. See [the private types](src/protocol.rs).

## Operating-system boundary

The first profile targets x86-64 Arch Linux with unprivileged user namespaces,
pidfds, seccomp, Bubblewrap and util-linux. The launcher binds the selected
executable by file descriptor, a small fixed runtime and `/dev/null`. It clears
the environment, drops capabilities, prevents nested user namespaces and uses
a read-only root. The worker has no home, session or accessibility bus, Wayland
socket, general network, host processes, journal, credentials or tools from
the desktop. The human screen reader keeps its existing channel.

Only pipes connect the worker to the broker. The syscall profile allows native
startup, computation and subprocesses. Unknown calls are unavailable. CPU,
address space, open files and process count are limited. The process-count
limit is set **inside** the user namespace so the rest of the user's processes
do not exhaust it. Setup failure aborts the task. There is no unconfined retry.

The maximum lifetime is five minutes. Revocation, a lost parent or channel,
a relevant policy change, losing Config1 or an interrupted active session
ends the PID namespace. A child changing its process group or starting a new
session remains inside it. The launcher also dies if the broker crashes.
Revocation prevents further use. It cannot undo an effect that already happened.

The audit carries numeric agent/task IDs, internal app and action names, decision
and outcome. It excludes worker stderr, arguments, labels, destinations, returned
text and error strings. A bounded writer keeps revocation independent of a
slow reader. Failure to deliver the final audit fails the run after teardown.

## Reproduce

From the repository root, with the usual shared Cargo target and temporary
directory on disk, run the following separately.

```sh
cargo test --locked -j 1 --manifest-path session/Cargo.toml -p nidara-agent-broker --bin nidara-agent-broker
cargo test --locked -j 1 --manifest-path session/Cargo.toml -p nidara-agent-broker --features isolation-checks --test contained
```

The second command requires the target Linux profile above and `dbus-daemon`.
It runs the real broker and Bubblewrap with private H1 and Config1 fixtures.
It checks reads, changes and delivery separately, including rejection of an
alternate note and sink, forged choices, stale answers, missing policy and
replay, and proposals: undeclared, refused, or answered with another action. It pins the live descendants with pidfds before revocation, then
checks that the worker, a child in a new session and a grandchild have exited.
It also covers worker exit, broker crash and a full audit pipe. A missing
isolation primitive fails this check.

## Before enabling an entry point

A production host must authenticate the agent and app, display the prompt
outside the worker, own any durable preferences in Settings → AI, verify risk,
and enforce each destination at the actual sink. The fixture has an in-memory
sink and no network adapter. No new tool is allowlisted. Packaging a worker
with more runtime dependencies, choosing aggregate resource limits for an
inference service and proving each real entry point remain separate work.
