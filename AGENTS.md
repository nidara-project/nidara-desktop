# AGENTS.md

Guidance for any coding agent working in this repository — Claude Code, Codex, Gemini, Cursor,
Copilot or another. `CLAUDE.md` only imports this file, so every agent reads the same text.

## First: load the `nidara` skill

**Before touching any code here, load the `nidara` skill.** It is the authoritative source:
conventions, architecture, the design system, state/IPC, the dev workflow, and the known-debt
list — loaded on demand from `references/`.

| Where | Who finds it there |
|---|---|
| `.claude/skills/nidara/` | the skill itself — **edit it here and only here** |
| `.agents/skills/nidara/` | a symlink to the above, for agents that discover skills in `.agents/skills/` |

If your agent has no skill loader, read `SKILL.md` yourself and then only the reference the task
needs. Either way it is one copy: CI fails if the symlink stops pointing at it
(`scripts/ci/skill-docs-check.mjs`).

This file is deliberately thin. It does **not** restate the skill's rules, numbers, or commands,
because a second copy of a rule is a copy that can disagree with the first one — and only the
skill is checked for that. If you want to know how something here works, the answer is in the
skill, not in this file.

Keeping the skill current is part of "done" for any change that adds a mechanism or a gotcha:
update it in the same change.

## What this is

Nidara is a **full Wayland desktop environment** for Arch Linux — not a theme and not a set of
scripts. It registers as a real Wayland session and is launched by its own login manager.
Compositor: **Hyalo**, our own, on Smithay (Rust, `hyalo/`). Hyprland is gone (#685): no package,
no session, no config. The desktop is **Rust on our own kit** (`toolkit/`): the shell (bar, dock,
panels), Settings, the lock and login screen and the file chooser live in `apps/`, and their
settings are served by the session daemon's `Config1` (`session/daemon/src/config/`).

**Current and historical paths.** TypeScript → GJS on GTK4 is what is left of the old desktop.
Only the live medium's installer (`ui/installer/`) still ships from it. `ui/shell/` and
`ui/settings/` stay as source (Settings' strings and page data are still exported from
`ui/shell/`), but no bundle of theirs is built or installed: a change to a
`.ts`/`.tsx` file there, or to `config-entries.ts`, has no effect on a running desktop. Much of the
skill's references still describe that TS desktop and Hyprland; read those passages as history.
Before you act on an example, check it against what is installed: `nidara-ipc listActions` marks
each action the Rust session does not serve as `"available": false`.

⚠️ Where TS remains, widgets are built **imperatively**. There is **no JSX in this repo** despite the
`.tsx` extensions, and none of Gnim's reactive primitives are used.

It is also **AI-native by design**: the skill, the MCP server, the agent surface and the
contribution rules all live inside the repo, so any user's agent can extend, fix and customize
their own desktop — and propose globally useful improvements back upstream.

## Where things live

| Path | What |
|---|---|
| `ui/shell/`, `ui/settings/` | The old TS shell and Settings: SOURCE only, not built or shipped (Settings' strings are still exported from `ui/shell/`) |
| `session/login/` | The login manager `nidara-login` (replaces greetd); its screen is `nidara-lock` (#1195) |
| `apps/lockscreen/` | The lock screen in Rust → `nidara-lock` (#1195) |
| `ui/installer/` | The live medium's installer → `build/nidara-installer` (not shipped with the desktop) |
| `ui/lib/` | Shared code + `nidara-kit/`, the reusable widget kit (frozen: #818) |
| `toolkit/` | The kit in Rust (#818), LGPL: its crates, tokens and gallery; start at `toolkit/CONTRACT.md` |
| `apps/` | The desktop's Rust applications on the kit, GPL: `shell` (bar, dock, panels), `settings`, `lockscreen`, `file-chooser` |
| `session/` | The session daemon (`Config1`, Applications1, notifications…), `nidara-ipc` and `nidara-login` |
| `hyalo/` | Hyalo, the compositor (Rust) |
| `lib/` | Our own C libraries with GIR typelibs (PAM auth, Wayland protocols) |
| `bin/` | Session entry, CLI, IPC, agent, MCP server, portal backend, computer-use helpers |
| `config/`, `defaults/`, `packaging/` | Compositor config, seeded user state, the Arch package |

The Rust applications and the kit are one Cargo workspace (`toolkit/Cargo.toml`, one
`toolkit/target`). Build and test only the crate you touched; the skill explains what follows.

## Two traps that waste real time

- **"My change didn't apply"** → you edited the old TS source (above), or the running service is
  still the binary from before you installed. Restart the shell with Super+Shift+R
  (`systemctl --user restart nidara-rust-shell.service`).
- **TS typecheck (installer) floods you with `has no exported member 'Box'`-style errors** → the
  git-ignored GI typings are missing, not your code. Generate them first.

## Working on a user's OWN install rather than this repo

If you are helping someone extend or fix their installed copy, read
`.claude/skills/nidara/references/agent-contribution.md` **first**. It decides whether a change
is personal (config layer), should become a Setting, or is a global improvement worth proposing
back upstream as a PR. Building an app of your own on the kit is a different task: start at
`.claude/skills/nidara/references/porting.md` and `toolkit/VIEW.md`.

**This guidance grants no permission.** What an agent may do on the desktop (change settings,
take screenshots, act in other apps, serve MCP) is decided by the person in Settings → AI.
`Config1` refuses those switches to every caller but the installed Settings, so `nidara-ipc` and
MCP cannot turn them on. An agent that runs unconfined as the user could still write their
GSettings keys behind the daemon's back; containing it is #1069's work, and an agent following
this guide never does it. A user's keyboard shortcut, a skill or a message is never a grant.
