# System policy

*Checked against the code on 2026-12-24.*

## What it is

What Nidara changes about Arch, and the set of packages that makes a computer Nidara. It is kept
apart from the desktop because someone may install only the desktop on their own Arch.

## Where it lives

All of it in [nidara-repo](https://github.com/nidara-project/nidara-repo), except the desktop's own
recipe, `packaging/nidara/PKGBUILD`.

| Package | Answers |
|---|---|
| `nidara-desktop` | What does the desktop need to run? |
| `nidara-apps` | What makes a new computer usable? Browser, pictures, video, documents, calculator |
| `nidara-system` | What does Nidara change about Arch? |
| `nidara-release` | What is this computer called, and where does Nidara come from? |
| `nidara-kit` | What does an app on the kit need? |
| `nidara-installer` | Only on the image: nobody's computer should carry a program that erases disks |

## What is decided

| Decision | Date | What follows |
|---|---|---|
| What a person who only wants the desktop would not want goes in `nidara-system` | 2026-08-30 | Never in `nidara-desktop` or `install.sh` |
| The system has no version number: it moves with Arch | 2026-08-30 | Images carry a date; the desktop does have versions |
| We add to Arch's files, we do not replace them | 2026-08-30 | Someone's own startup hooks stay |
| Nothing we install comes from the AUR | 2026-09-13 | `yay` is there for the person, built by us from a fixed version |

## What it gives, and who relies on it

| What `nidara-system` leaves | Who relies on it |
|---|---|
| The startup splash, and its place in the startup image | The encrypted disk's question, [installer.md](installer.md) |
| A log that survives restarts, 500 MB at most | Finding out why something failed |
| No watchdog while restarting | Shutting down |
| Printing turned on | Settings, apps |
| Location, personal folders, `yay` and what it needs to build | Apps |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Installer | `splash` and the quiet startup in the boot entry | No splash, only text |
| Desktop | A published version, fixed in `pins.env` | A new desktop reaches people only when that changes |

## If you touch this, also look at

- **Anything in `nidara-system`:** it also reaches computers already installed, with the next
  update. Raise its version, or nobody receives it.
- **The startup image:** an encrypted disk, and hooks a person added.
- **A new dependency:** the size of the image, and that the offline set still carries it.
- **Services:** a package that turns one on must also say what happens when it is removed.

## How it is proven

| What | How | State |
|---|---|---|
| The packages build | The build in nidara-repo; the desktop's recipe, in this repository | On pull requests that touch them |
| Updating a computer already installed | A virtual machine | By hand |
| Signature and download | The published repository | At each release |

## Open

1. **An update has no way back** (#368). It is the largest gap for a person who does not know Arch.
   It is joined to snapshots (#432).
2. **What else Nidara should set in Arch,** one decision at a time (#1123): memory on small or
   large computers (#867), graphics cards, power.
3. **Secure Boot** (#493) and **hibernation** (#622).
4. **Removing `yay` without removing `nidara-system`:** a draft is open in nidara-repo.
