# Contributing to Nidara

Nidara is **AI-native by design**. It ships an agent skill inside the repo
(`.claude/skills/nidara/`, also reachable as `.agents/skills/nidara/`) so that anyone running a
coding agent — [Claude Code](https://claude.com/claude-code), Codex, Gemini, Cursor or another —
can extend, customize, and fix their own desktop, and propose globally-useful improvements back
upstream. Every agent starts from the same [`AGENTS.md`](AGENTS.md). You don't need to be a git expert: your agent
can handle the mechanics, with your consent.

You can of course also contribute the traditional way. Both paths are welcome.

All participation in the project — issues, PRs, discussions — is governed by our
[Code of Conduct](CODE_OF_CONDUCT.md).

## The one question that decides everything: is your change personal or global?

Before contributing, classify the change:

- 🟦 **Personal** — your taste, hardware, or workflow (accent colour, pinned apps, dock size,
  keybinds, wallpaper, keyboard layout, monitor setup). **This stays on your machine.** It
  lives in the user config layer (`~/.config/nidara/`, `hyalo.toml` in it included, or
  Settings) — never in a PR.
- 🟩 **Make it a setting** — you want a specific value, but other users would want a different
  one. Don't hardcode it: add the knob to Settings. Your value stays personal; the **new
  knob** is a global improvement worth a PR.
- 🟥 **Global** — correctness, hardware compatibility, performance, accessibility, or a
  genuinely reusable capability. **This is what we want as a PR.** The highest-value
  contributions are hardware/compatibility fixes the maintainers can't reproduce alone
  (NVIDIA quirks, WiFi/Bluetooth edge cases, per-device workarounds).

When unsure, ask yourself: *would another user reasonably want this different?* If yes, it's
personal (or a setting). If no, it's global.

The full heuristic, with examples, lives in `.claude/skills/nidara/references/agent-contribution.md`.

## Contributing with an agent

If you use Claude Code, just open this repo (or your installed copy) and work normally — the
skill is auto-discovered. When you make a global improvement, the agent will offer to open a
PR on your behalf. It will:

1. Self-review against the project conventions (the "inviolable commandments" in `SKILL.md`).
2. Build the crate it touched and run its tests.
3. Gather evidence — especially your hardware and what you verified.
4. **Ask for your explicit confirmation** before opening anything.
5. Open the PR with the personal bits stripped out, forking on your behalf if you don't already
   have one (you don't need push access to this repo). A maintainer applies the `agent-submitted`
   label — you don't need label permissions.

You stay in control: nothing is pushed or opened without your say-so, and nothing is merged
automatically — a maintainer always reviews.

## Contributing the traditional way

1. Fork the repo to your account, then clone your fork. (If you already cloned this repo
   directly, you don't need to re-clone — `gh pr create` will offer to create the fork and push
   your branch to it when you open the PR.) Run `./install.sh --dev` for a source-running dev setup.
2. Read `.claude/skills/nidara/SKILL.md` and the relevant reference under
   `.claude/skills/nidara/references/`. The conventions there are strict and easy to
   violate without context (interfaces made only of the kit's components, no hardcoded colours or
   measures, glass drawn only by the compositor, IPC via `nidara-ipc`, …).
3. Make your change on a topic branch (it lives on your fork — you can't push branches to this
   repo without write access). Keep personal preferences out of the diff.
4. Build the crate you touched and run its tests (`cargo test -p <crate>` in its workspace:
   `toolkit/`, `session/` or `hyalo/`); CI runs the rest.
5. If your change alters behaviour or conventions, **update the relevant skill reference in
   the same PR** — the skill is versioned with the code and is the single source of truth.
6. Open a PR using the template. Provide hardware/environment details and testing evidence.

## Review & merge policy

- `main` is protected; **CI is required; nothing auto-merges.** Every PR is human-reviewed.
- Maintainers triage `agent-submitted` PRs by the evidence in the template.
- Behaviour/convention changes must come with the corresponding skill-reference update.

### Automated triage

Every PR from a branch of this repository gets a deterministic triage pass (a GitHub Action —
no AI reads your PR, and none of your PR's code is executed). GitHub gives the Action no
permission to label a PR from a fork, so there a maintainer applies the same labels by hand. It applies labels and maintains **one** summary comment that
updates in place whenever you edit the PR description or push commits:

| Label | Meaning | What you should do |
|---|---|---|
| `agent-submitted` | Prepared with an AI coding agent (template checkbox or commit trailer) | Nothing — it's informational, applied for you |
| `guardian-files` | The diff touches protected paths (`.claude/skills/`, `.agents/`, `AGENTS.md`, `CLAUDE.md`, `.github/`, `CONTRIBUTING.md`, `install.sh`, `scripts/`, `bin/`) | Nothing — just expect a closer, slower review |
| `needs-evidence` | The PR template is incomplete (unticked classification boxes, missing hardware details on a compat fix, missing user approval on an agent PR) | Edit the PR **description** to complete the template — the label and the comment clear automatically |

Complete the template honestly: never tick a box that isn't true. The triage comment is
metadata for the human reviewer, not a gate you need to argue with.

## License & sign-off (DCO)

By contributing, you agree your contributions are licensed under the licence of the part you
change (inbound = outbound): **GPL-3.0-or-later**, except the kit in `toolkit/`, which is
**LGPL-3.0-or-later**. You keep the copyright to what you wrote — you're licensing it to the
project and its users under those terms.

Every commit must carry a **`Signed-off-by`** line certifying the
[Developer Certificate of Origin](https://developercertificate.org/) (DCO 1.1; full text in
the [`DCO`](DCO) file). In short, it states that **you have the right to submit the code**
under that licence. Add it automatically with the `-s` flag:

```bash
git commit -s -m "your message"
```

That appends a trailer like `Signed-off-by: Your Name <you@example.com>` — it must match your
commit author identity. A maintainer will not merge commits that aren't signed off (an
automated DCO check can be enabled to flag this on each PR).

**For agent-assisted / AI-generated contributions:** the sign-off is **you, the human, taking
responsibility** that the contribution is yours to submit under that licence — this matters
because copyright in purely AI-generated code is legally unsettled. Keep the agent's
`Co-Authored-By` trailer **in addition to** your `Signed-off-by` (your agent can add both for
you, with your consent).
