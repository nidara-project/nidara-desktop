# The map of Nidara

One page to see the whole: what the parts are, what each one answers for, and where they meet.
Start here before a change that could reach another part. The detail of an area is in its sheet;
how to write code in it is in the `nidara` skill.

## The areas

| Area | Answers for | Lives in | Sheet |
|---|---|---|---|
| **Compositor** (Hyalo) | Windows, screens, input, glass and motion | `hyalo/`, `protocols/` | [compositor.md](compositor.md) |
| **Kit** | The pieces every window and surface is built from, and their look | `toolkit/` | [kit.md](kit.md) |
| **Shell** | Bar, dock, panels, search, notifications on screen | `apps/shell/` | [shell.md](shell.md) |
| **Session services** | What the desktop knows and remembers: settings, apps, network, sound, power | `session/daemon/`, `session/ipc/` | [services.md](services.md) |
| **Settings** | Where a person changes the system | `apps/settings/` | [settings.md](settings.md) |
| **Login and lock** | Who gets in, and into which session | `session/login/`, `apps/lockscreen/` | [login.md](login.md) |
| **Installer and image** | A computer that starts Nidara | `apps/installer/`, [nidara-iso](https://github.com/nidara-project/nidara-iso) | [installer.md](installer.md) |
| **System policy** | What Nidara changes about Arch: boot splash, journal, printing | [nidara-repo](https://github.com/nidara-project/nidara-repo), `packages/nidara-system` | [system.md](system.md) |
| **Agents** | What an AI agent can see and do, with whose permission | `bin/nidara-mcp`, `bin/nidara-agent`, `session/agent-broker/` | [agents.md](agents.md) |
| **Making apps** | Someone else's app, built on the kit | `toolkit/crates/nidara-kit/` | [apps.md](apps.md) |

## Where the parts meet

A change to one of these is a change to every part in its row.

| Meeting point | Decided in | Used by |
|---|---|---|
| Glass, layers, window buttons | `protocols/*.xml` | compositor, kit, shell, every app |
| Questions and orders to the compositor | `crates/nidara-hyalo-ipc/` | shell, session services, agents |
| Settings and their values | `session/daemon/src/config/` | Settings, shell, compositor, agents |
| The list of apps, and opening them | `session/daemon/src/applications/` | dock, Apps, search, Settings, agents |
| Colours, sizes, spaces, motion | `toolkit/tokens/` | kit, shell, every app |
| Texts in 12 languages | `i18n/locales/` | every program |
| Disk layout, keyboard and boot of a new system | [installer.md](installer.md) | installer, image, login, compositor, updates |

## How it is kept

- **A sheet has the same seven parts:** what it is, where it lives, what is decided, what it gives,
  what it needs, how it is proven, what is open. Two pages at most.
- **A sheet says what is true today.** When something is replaced, its line is rewritten. Git and
  `.claude/skills/nidara/references/history.md` keep the past.
- **A decision is written in the sheet in the change that carries it out,** with its date. One that
  is only in a conversation or an issue does not bind anybody.
- **"Gives" and "needs" name the file** where the thing is decided, so it can be checked.
- **A change that alters a "gives" line** updates the parts that rely on it, or says in its pull
  request which ones are left behind.
