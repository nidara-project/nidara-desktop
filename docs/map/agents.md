# Agents

*Checked against the code on 2026-12-24.*

## What it is

What an AI agent can see and do in Nidara, and with whose permission. Two kinds: the one a person
uses to work on their computer, and the one that comes to improve Nidara itself.

## Where it lives

| Piece | Where |
|---|---|
| The tools an outside agent gets (MCP) | `bin/nidara-mcp` |
| Seeing and acting in other apps | `bin/nidara-a11y`, `bin/nidara-act`, `bin/nidara-type`, `bin/nidara-click` |
| The built-in Assistant | `bin/nidara-agent` |
| Who may do what | `crates/nidara-access/`, the switches in `session/daemon/src/config/ai.rs` |
| What each action asks for and risks | `crates/nidara-actions/` |
| Containing one task | `session/agent-broker/` |
| How the new Assistant will be | `session/design/ASSISTANT.md` |
| What an agent reads to work here | `AGENTS.md`, `.claude/skills/nidara/`, `.claude/skills/nidara-app/` |

Contributing: `.claude/skills/nidara/references/agent-contribution.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| Everything starts turned off, and only the person turns it on, in Settings → AI | 2026-11-29 | A file, a skill or a message is never a permission |
| An agent is contained, not trusted | 2026-11-11 | It must hold even when the agent is wrong or deceived by what it reads |
| A harmless action runs without a question, and the conversation shows it; a delicate one asks once, always or never; a dangerous one asks every time | 2026-12-24 | An action that does not declare its risk is not offered to the Assistant |
| One skill, the same for every agent | 2026-10-12 | `AGENTS.md` is the entry; nothing is copied |
| An agent proposes, a person sends | 2026-12-23 | `nidara-propose` never sends anything |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| Actions, settings, windows and pictures of the screen | `bin/nidara-mcp`, over `nidara-ipc` | Any agent that speaks MCP |
| The list of what can be done here and now | `nidara-ipc listActions` | Agents; an action not served says so |
| Stopping an agent at once | Super+Shift+Esc, `nidara-ipc disableComputerControl` | The person |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Kit | A name and a role in every control | An agent, like a blind person, cannot find what has no name |
| Compositor | Pointer and keyboard on its behalf, pictures | |
| Session services | Settings with their limits | A value out of limits is refused, whoever asks |

## If you touch this, also look at

- **An action or a setting:** which switch it needs, and what an agent could do with it if deceived.
  A new action goes in `crates/nidara-actions/`: declared, or kept from the Assistant with the
  reason. A test fails until it is in one of the two lists.
- **A tool:** its description costs every agent words in every conversation. Add few.
- **A door to the system:** whether a program that does not ask can use it all the same.

## How it is proven

| What | How | State |
|---|---|---|
| Refusals, without permission | `scripts/dev/check-ipc-policy-headless.sh`, and `cargo test` in `session/` | The second, on every pull request that changes a program |
| The Assistant's conversation, with a pretend model | The `agent-loop` job | On pull requests |
| Containing a task | `session/agent-broker/tests/` | With invented data only |

## Open

1. **The switches ask for consent, they do not contain** (#1069). A program running as the person
   can go round them. The broker is the first piece of the answer, and nothing uses it yet. No new
   power for agents before this.
2. **The Assistant has no place in the desktop** since the shell became Rust (#1070): its program is
   installed and nothing opens it.
3. **Who may listen to the keyboard** (#840).
4. **Contributing from outside is untried:** the way in exists, and no change from somebody else's
   agent has gone through it yet. The guide for people, `CONTRIBUTING.md`, names things that are
   gone, and much of the skill still describes the earlier desktop.
