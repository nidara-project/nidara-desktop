# User hooks

The second of the desktop's two extension points that need no rebuild. `~/.config/nidara/hyalo.toml`
reaches the compositor; this reaches the session.

    ~/.config/nidara/hooks/<event>.d/*     executables, run in order, on a named desktop event

Everything about it is deliberately small: no third-party code inside the shell's process, no
transpiler on the user's machine, and no public API that has to stay frozen. The contract is only
*"we execute your file and pass it these arguments"*, which survives any refactor behind it.

## The contract, in five lines

- A hook is any **executable** file in `~/.config/nidara/hooks/<event>.d/`. Not executable = not
  run, which is the documented way to disable one in place (`chmod -x`).
- They run **sequentially, in C-collation order** — `10-` before `20-`, the same on every machine.
- Arguments arrive as `$1…$n`; the event's own name is in `$NIDARA_EVENT`, so one script symlinked
  into several directories can tell which event it is answering.
- A hook that fails, or hangs past `NIDARA_HOOK_TIMEOUT` (30 s), is logged and the rest still run.
  Their stdout and stderr are those of whoever fired them, so an `echo` lands in that service's
  journal (`journalctl --user -u nidara-sessiond` for `battery-low`).
- `nidara-hook <event> [args…]` fires an event by hand. That is how a user tests a hook without
  waiting for the real thing, and it is worth telling them.

⚠️ Hooks fired **by a session service** inherit its systemd cgroup, so anything long-lived a
hook starts dies when that service restarts. Such a hook must hand the work to
`systemd-run --user` or `uwsm app -s`, exactly like a launcher does.

## The event list is not in this file

`bin/nidara-hook` holds the table, and `nidara-hook --list` prints it. **Do not copy it here, into
`SKILL.md`, or into a user manual** — a second copy is a copy that can disagree, and the reason
this one place works is that everything else asks it: `nidara-setup` derives the directories to
seed from `--list`, and `scripts/ci/hook-events-check.mjs` fails the build when the table and the
call sites disagree in either direction.

Both directions matter, and both fail silently without the check:

| break | what the user sees |
|---|---|
| fired but not declared | the runner refuses the name; the event never happens, and `nidara-setup` never even creates its directory |
| declared but never fired | a documented directory, a correct script, and nothing ever runs it |

## Where each event is fired from

| event | fired by |
|---|---|
| `battery-low` | sessiond's Power1 (`session/daemon/src/power/`), a fixed-argv `nidara-hook` call |
| `update-completed` | `bin/nidara-update`, directly: it is bash and runs outside the session |
| `session-started`, `dark-mode-changed`, `accent-changed`, `wallpaper-changed` | **nothing yet**. The TS shell fired them and was deleted in #1204; the Rust session owes them (#1107). The check lists them in its `OWED` map and fails when one starts firing without leaving it |

- **`battery-low`** is enabled by packaged `--power`. It fires at a known downward crossing
  <=20%, rearmed >=25% or known AC; startup already low does not fabricate a crossing.
  `--power-read-only` produces no hooks.
- **`update-completed` does not fire on the DEV update path.** `nidara-update` `exec`s the
  registered clone's `install.sh` there — deliberately, so the updater updates with the repo — and
  an `exec`d process has nothing left to run afterwards. The package and stable paths fire it.

What the TS shell learned, for whoever brings the owed events back:

- **`session-started` is not "the process started".** A shell restarts on every reload
  (Super+Shift+R). The TS shell kept a stamp in `$XDG_RUNTIME_DIR` and fired only while it was
  NEWER than the compositor's display socket (`$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY`), which every
  login creates afresh and a reload never touches. 🔴 The directory alone is not a login: with
  lingering on it outlives every logout, and until 2026-10-11 a stamp that merely existed
  swallowed every login after the first since boot.
- **A setting changing fires from the change, never from the setter** (#573). A setter runs in
  whichever process calls it, and a write that bypasses it (`gsettings set`) passes through no
  setter at all, so a hook fired there runs in the wrong cgroup, twice, or never. Watch the
  value the HOOK cares about (`default` → `prefer-light` is no change of mode); dconf emits
  nothing for a value written equal to the stored one, so a repeated write is free. The TS shell
  watched from its own process, so a change made while it was down fired nothing; a watcher in
  sessiond (#574) closes that.

## Adding an event

1. Add its row to the `EVENTS` table in `bin/nidara-hook` (`name :: arguments :: what it means`).
2. Fire it — a direct Rust `Command::new("nidara-hook").args(["name", …])` with fixed argv, or `nidara-hook name …` from a bash helper.
3. `node scripts/ci/hook-events-check.mjs`.

There is nothing else. The directory is created by the next `nidara-setup`, the README beside it
already points at `--list`, and no documentation needs editing — which is the point.
