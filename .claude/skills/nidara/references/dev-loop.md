# Nidara — Dev loop commands for agents, and the CI jobs

Moved out of `SKILL.md` (2026-12-18). `SKILL.md` keeps the everyday commands (install, restart,
logs, `nidara-ipc` basics, `nidara-doctor`); this file holds the agent and computer-use commands
with their full notes, and the CI jobs with the rules for adding a check.

## The agent, computer-use and hook commands

```bash
nidara-a11y [app]                       # computer-use perception: a THIRD-PARTY app's UI via AT-SPI, read-only (gated by allowComputerUse, default OFF)
nidara-act <app> <node> <action>        # computer-use action: invoke a named AT-SPI action on a named control (deterministic, no synthetic input; gated by allowComputerControl, default OFF, requires perception)
nidara-type text|key <app> <payload>    # computer-use synthetic keyboard via wtype (focus-verified: <app> must be the active window); same allowComputerControl gate. Focus the WINDOW with focusWindow — NOT with nidara-act … SetFocus (a control-level action GTK4 mostly does not expose; a refusal hands back the target's address in `focus`). A number goes in with nidara-act … set-value=N, no keyboard at all
nidara-click <mode> <app> …            # computer-use synthetic POINTER. EVERY verb has both forms — *-app names an AT-SPI node, *-at takes a window-relative point: app/at = left-click; rclick-app/rclick-at = right-click; hover-app/hover-at = pointer move, NO button; scroll-app/scroll-at = wheel scroll (signed dx/dy notches); drag-app/drag-at = press→glide→release between two nodes / two points (DnD / rubber-band / sliders). nidara-input.c (zwlr_virtual_pointer, compiled by install.sh) is the injector; the CLI mode is the wrapper's vocabulary and MODES[mode].action the injector's (hover-* → the C verb `move`). Focus-verified; same gate. HOVER is not a lesser click: it is the only way to reach state that does not exist until the pointer is there (tooltips, hover-revealed controls, submenus) — read the a11y tree AFTER hovering. Every action plays the fake-AI-cursor visual (accent arrow + AI badge, `agentPointer` IPC, land→confirm; a hover lingers and does NOT ripple — it pressed nothing) and ABORTS if the user moves the mouse >10 px or the kill switch fires during the animation — the user always wins; the visual is an enhancement, never a gate (shell down = silent no-op)
nidara-ipc listWindows                  # window/workspace mgmt (UNGATED — shell driving its own compositor, not computer-use): open windows as JSON [{address,class,title,workspace,floating,…}]
nidara-ipc listWorkspaces               # workspaces as JSON [{id,name,windows,active,special}]; focusWorkspace <id|±1|name>/focusDirection <l|r|u|d>/focusWindow/closeWindow/moveWindowToWorkspace/getWorkspaceMode <id>/setWorkspaceMode <id> <floating|tiling>/toggleWorkspaceMode [id]/toggleFloat|toggleFullscreen/… act on them (window arg = address from listWindows OR class/title); each goes to Hyalo over its IPC. `setLayout` and the group commands are listed as unavailable
nidara-ipc focusWindow <window>         # raise/focus a window by address or class — a WM op Hyalo authorizes: for an agent it needs allowComputerControl, and success means accepted, not that focus stayed (check `focused` in listWindows); also the precondition for the synthetic keyboard (which stays gated)
nidara-agent                      # the built-in Assistant's BRAIN: a BYOK LLM tool-use loop (Anthropic Messages / OpenAI-compatible via curl-SSE) whose desktop tools ARE `nidara-ipc` — so for those the assistant is just another client of the gated surface. It was a stdio child of the TS shell (core/AgentService, the island's Agent mode); the Rust shell does not start it yet (#1070 decides its service), so today it is NOT reachable from the desktop and is not run by hand; API key in the DE keyring (libsecret schema org.nidara.Assistant), brain config in GSettings org.nidara.ai (brain-backend/brain-model/brain-endpoint). Test with scripts/dev/fake-brain.py
                                  # ALSO reaches THIRD-PARTY apps through the same four computer-use helpers as nidara-mcp, with the same tool names — but only while the matching gate is on (`query_app` behind allowComputerUse; the ten action tools behind allowComputerControl), because the schemas cost ~2.2k tokens per step and a model told about a tool it cannot use promises what it cannot deliver. Gate re-read at the TURN boundary (grants mid-conversation take effect); a helper refusal is reported as a FAILED tool result, not an "ok" containing an error
                                  # ALSO owns a DAEMON-LOCAL file layer ("tier 1", 2026-07-27) that does NOT go through `nidara-ipc` — read_file/list_dir/search_files/edit_file/write_file/load_skill, implemented with GLib/Gio (no subprocess; only search_files spawns grep, fixed argv, never a shell). Deliberate exception to the IPC rule: MCP clients bring their own file tools, and file contents through the IPC socket would put blocking I/O on the shell's main loop. Two frontiers in the daemon — READ = prefix roots (~/.config/{nidara,uwsm,hypr}, /usr/share/nidara, the shell log), WRITE = an EXACT 3-file allowlist. Gated by allowFileRead / allowFileWrite (both default OFF since F7, like every gate; write implies read). Paths are canonicalised before the prefix check; writes refuse symlinks and refuse to touch the @autostart block; write_file refuses a file not read this session; every write commits to a git repo auto-created in ~/.config/nidara (baseline BEFORE the first write — see references/state-and-ipc.md)
nidara-mcp                        # all of the above as MCP tools over stdio (incl. list_windows/list_workspaces (reads), focus_window (Hyalo-authorized WM op), query_app → nidara-a11y, do_app_action → nidara-act, type_text/press_key → nidara-type, click_app/click_at (left + button:"right") / hover_app/hover_at / scroll_app/scroll_at / drag_app/drag_at → nidara-click; WM action verbs via run_action; .mcp.json: repo root for dev; installer-managed copy in ~/.config/nidara/ for users)
                                  # Native Rust shell and Settings expose their UI through query_app (AT-SPI); query_ui (`queryUI`) is not served by the Rust session: `listActions` marks it unavailable.
                                  # A refusal is an ERROR to the client: a helper's `{error}` or `ok:false` answer and a non-zero nidara-ipc exit come back with isError (`helperResult`, the Assistant's rule). launch_app waits for DISPATCH only and reports `windowConfirmed`/`focusConfirmed`; a timeout is an unknown result, never a reason to launch again
```

**MCP and AT-SPI.** A stdio client may omit both `XDG_RUNTIME_DIR` and
`DBUS_SESSION_BUS_ADDRESS`. The gates can still be readable while libatspi
fails to find the registry. After the MCP and perception gates pass,
`query_app` can supply the caller's own systemd user bus to its helper only.
It preserves explicit session, runtime, starter and accessibility addresses
and skips the private harness. A successful empty query can take the
no-match path without initializing libatspi. Check the registry separately
when diagnosing discovery. Run `node scripts/dev/mcp-query-bus-test.mjs`
for isolated routing and gate tests.

## The CI jobs

The CI jobs stand in for a test runner (`.github/workflows/ci.yml`, every
one with a `timeout-minutes`):

| job | gates |
|---|---|
| `styles` | (named for the old stylesheets, kept because it is a required check) the kit's tokens export whole: `scripts/export-tokens.mjs`, then `settings-tokens-check.py`, with a control per piece |
| `typecheck` | (named for the old TypeScript, kept because it is a required check) every GJS program in `bin/` parses (`node --check`), with a control: nothing compiles them, so a stray character would only show in a session |
| `widgets-gen` | (named for the old shell's widget registry, kept because it is a required check) **no script in `bin/` runs a compositor's own tool** (`compositor-boundary-check.mjs`: they ask `nidara-wm`), and **the Rust apps ask the kit** for surface loops, reader roles, text, spacing and colour (`kit-usage-check.mjs`). Each with a control |
| `smoke` | ("Headless boot smoke", a required check) official Arch packages in a container: the gsettings schemas compile strictly, `libnidara-auth` builds with its eight signals, and the native runners of `bin/`'s programs build and behave as gjs does (`native-host-check.py`). It boots nothing: the boot that counts is the `hyalo` job's |
| `i18n` | translation parity + the ledger (`scripts/ci/i18n-check.mjs --check`) — see `dev-workflow.md` — **and the exports the native programs read**: `scripts/export-tokens.mjs` (styles job) writes `tokens/static.json` (the steps of `toolkit/tokens/scale.json`; its two halves are still called `scss` and `ts`, the names installed apps read), the component tokens, and `tokens/glass.json`, the glass by pane side as steps, per dark/light × reduce transparency (a dropped-`panel` copy must fail). The COLOURS are not exported: they are the Rust rules (`nk_platform::colors`), held by their test to the old engine's last export (`old_colors.json`), and `settings-tokens-check.py` reads that copy for the component colours. `scripts/export-settings-data.mjs` → `build/settings-data/i18n/*.json`, from `i18n/locales/*.json`; `settings-data-check.py` compares it with a pattern reading of the sources, and a dropped-key copy must fail. The strings are DATA since #1204 step 1: `i18n/locales/<locale>.json`, one pair per line (`i18n/README.md`); edit those, never the exported copy |
| `skill-docs` | five prose/consistency checks: no repeated headings anywhere under `.claude/skills` (a duplicated section is how a reference comes to contradict itself) — and ONE copy of the skill: `.agents/skills/nidara` must be a symlink to it, `AGENTS.md` must exist and `CLAUDE.md` must only import it (`@AGENTS.md`), so every agent, Claude Code or not, starts from the same text (until 2026-10-12 another agent read a hand-made copy weeks behind); `same-app-check` (the four `bin/nidara-{a11y,act,click,type}` copies of `sameApp`/`nameTokens` must not drift from each other, or perception and action disagree about what an app is called), `hook-events-check` (the user-hook event table in `bin/nidara-hook` and the `fireHook(…)` call sites must be the same set — an event fired but undeclared is refused by the runner, one declared but never fired is a directory that can only stay empty), and `icon-registry-check` (every name in the table of `assets/icons/nidara/SPEC.md` — the Nidara icon spec theme authors build against, and THE list since #1204 — is an `nd-` name listed once with its shipped drawing, no drawing is orphaned, and the spec version is the same in SPEC.md, nk-icons and the theme's index.theme; a missing glyph is never an error, just a hole on screen) |
| `icons` | the committed icon theme `assets/icons/nidara`: its 16x16 variant matches the scalable drawings (`scripts/icons/nidara-icons.py sync --check`), and every name of the spec resolves in both sizes |
| `pkgbuild` | `bash -n` on the PKGBUILD + `depends=()` still sources as an array of ≥40 (v0.6.0 shipped with an unquoted `hyprland>=0.56` that bash read as a redirection and silently truncated the array) + **config migrations are valid bash, no-op on a fresh install and idempotent with the marker cleared** (`migrations-check.mjs`; a migration mutates a user's config once, on a machine nobody can inspect afterwards) |
| `hypr-config` | (named for Hyprland, kept because it is a required check) **every window rule names something the source declares** — Hyalo's, in `config/hyalo/hyalo.toml` (`window-rules-check.mjs`: a rule is a string matched against the app id a window announces, read here from the windows' own source) |
| `sessiond` | `session/` (and `crates/nidara-hyalo-ipc`, a member of its workspace: Hyalo's IPC contract): locked Rust build, clippy `-D warnings`, unit tests and a private D-Bus integration of the notification server (the TS shell's GJS client went with it in #1204; the test still takes one with `--client`). A prior step disables `replaces_id` adoption and requires the integration to catch it. Tests history compatibility, sender signals/history retention/actions, images, and shell/daemon restart without banner replay. |
| `toolkit` | `toolkit/`: font preflight (`fc-match` must not substitute a required family), locked build and clippy `-D warnings` for the whole workspace, then nk-text's corpus on Parley and nk-render's pixel tests. The native Settings' tests read the real exports (`NK_REQUIRE_EXPORT`, generated in the job) and run a `Config1` on a private `dbus-daemon`. Two prior steps break a rule and require it caught: backspace by scalar (`combining-marks`, `scripts/ci/nk-text-control.py`) and a renderer that drops glyph runs (`scripts/ci/nk-render-control.py`). The window itself is checked in the `hyalo` job (`scripts/ci/nk-phase0-check.py`: mapped, committed glass, virtual keyboard, preedit, clipboard, at scale 1 and 1.25, each with its control). **Not required** yet |
| `agent-loop` | drives `bin/nidara-agent` against a mock provider (`scripts/ci/agent-loop-test.py`) |
| `hyalo` | Hyalo (`hyalo/`, the compositor of our own): clippy `-D warnings` and unit tests, then **the package** — `packaging/nidara/PKGBUILD` built by `makepkg -e` in the checkout and installed with `pacman -U` (desktop, kit, Hyalo) — and a boot of its tty backend (DRM/KMS through seatd) on the same vkms with the INSTALLED shell on it (`nidara-shell --bar`, `XDG_CURRENT_DESKTOP=Nidara`); a file the package lacks fails here, not at release; held to the smoke's log bar; screenshots over Hyalo's IPC. **Not required** while Hyalo is a preview (`scripts/ci/hyalo-smoke.sh`, `references/hyalo.md`). Its Rust builds are cached in `hyalo/target`, `session/target` and `toolkit/target`; a PR can only restore its own branch's cache or main's, and `ci.yml` has no push trigger, so `hyalo-cache.yml` warms main's on every push that touches `hyalo/`, `session/`, `toolkit/` or `crates/` — it tests nothing. The job's own toolkit build takes makepkg's `RUSTFLAGS` (`makepkg_rustflags`): with other flags, it and the package's build threw each other's crates away, the toolkit compiling twice per run |

⚠️ A REQUIRED check skipped by a path filter never reports, and that **stalls the merge queue** —
skip the *work* inside a job, never the job. A job skipped by its `if:` DOES report (as a pass),
which is how `scope` (`scripts/ci/ci-scope.sh`, its own self-test first) gates the long jobs:
`code=false` (every changed path a `.md`) skips smoke/hyalo/hyalo-real/toolkit/sessiond. `gates=true`
starts `hyalo-real`, the job with the real fcitx5/Orca matrices (~40 min of checks, split out of
the Hyalo job in #1126 so the nightly run fits its ceiling) ONLY when a changed path is one
they use — `needs_gates()`, a list of what RUNS them: Hyalo's input, focus, a11y, handlers,
shortcuts, binds, control, layers and focus-grab files and its Cargo files; the toolkit (not the
Settings slice); the layers protocol; Hyalo's config; the matrix checks. `full=true` adds their
controls (each assertion re-run with a fault) and scale 1.25, and the AT-SPI check's controls
(`nk-a11y-check.py`, ~2 of its ~3 min; `NK_A11Y_CONTROLS=0` otherwise) — only when the checks or the test
window's faults change (`needs_full()`; `NK_REAL_FULL=false` → `NK_FCITX5_SCALES=1
NK_REAL_CONTROLS=0`). Until 2026-10-19 `gates` was a SKIP list and almost every Hyalo PR ran
the 35 minutes (owner: "we can't lose an hour on tests that give the same result"). What a skip
lets through, the **nightly** full run on main finds (`schedule`, no base, so everything runs);
`nightly-report` opens/updates the issue "Nightly CI failed", and closes it when green. A file
the matrices start depending on? Add it to `needs_gates()` with a self-test line.

🔑 **The PR budget** (owner, 2026-10-19: "we keep adding tests and have more and more CI
problems"). A PR's CI aims at **15 minutes**. A NEW check goes to the nightly run by default;
it runs on PRs only scoped to the paths it can catch (a `ci-scope.sh` output with self-test
lines), and only if its result does not depend on the runner's speed — CI's GL is software,
and a check that races an animation, a capture or a `gjs` start against the clock fails on a
correct change and teaches everyone to re-run. Such a check is fixed (read the moment from
Hyalo — a capture's `capture.json` says where moving windows were in it) or removed, never
retried. A check's CONTROLS prove it can fail: they belong with the check's own changes and
the nightly run, not every PR. **The checks that watch an animation on screen** — minimize, motion, layer
motion (Hyalo's and the toolkit's) — run only nightly (`HYALO_ANIMATION_CHECKS`, true on
`schedule`/`workflow_dispatch` and in a local run): CI's software GL draws a frame in 2-4 s at
times, and they failed correct PRs for a whole day (owner: "I want to work on the project, not
on the CI"). A PR touching animation is checked locally (the headless cage) and by the night.

⚠️ **`apt-get` in CI only through `scripts/ci/apt.sh install …`.** A bare `apt-get update` waits
forever on a stalled Ubuntu mirror: twice on 2026-10-01 a job sat silent for 45 minutes until
Actions cancelled it, and the merge queue threw the entry out. The script sets apt's network
timeouts, caps each attempt and tries three times. Details in `references/dev-workflow.md`. vkms is loaded by `scripts/ci/load-vkms.sh`: the module if the kernel
already has it, else `linux-modules-extra-$(uname -r)`, else a plain error — on 2026-10-19 some
runners booted a kernel (7.0.0-1017-azure) with no such package in the archive at all, which
apt.sh used to report as "the mirror is not answering" while every retry was doomed.
