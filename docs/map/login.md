# Login and lock

*Checked against the code on 2026-12-24.*

## What it is

The door. The login screen lets a person into their session; the lock screen keeps it closed while
they are away. They are the same program in two modes, so they look and behave alike.

## Where it lives

| Piece | Where |
|---|---|
| The screen, in both modes | `apps/lockscreen/` (`nidara-lock`) |
| The login manager, which opens each session | `session/login/` (`nidara-login`, a system service) |
| Checking the password | PAM: `config/pam/`, `lib/nidara-auth/` |
| The lock itself: what is hidden | `hyalo/compositor/src/lock.rs` |
| The machine's choices | `/etc/nidara/login.toml`, read by `session/login/src/config.rs` |

How to work on it: `.claude/skills/nidara/references/dev-workflow.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| Our own login manager, in place of greetd | 2026-11-28 | Another one the person already uses is left alone |
| Login and lock are one program | 2026-11-28 | A change is looked at in both |
| Each password check runs in a process of its own | 2026-11-28 | One that breaks does not take the door down |
| If the lock program dies, the screen stays locked | 2026-10-02 | Hyalo starts it again |
| A missing or broken configuration still gives a login screen | 2026-11-28 | Every value has a default |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| The session, with its language | `session/login/src/worker.rs`, `language.rs` | Every program |
| The unlocked keyring | `config/pam/nidara-login` | Saved passwords: Wi-Fi, browsers, apps |
| Switching person | `session/login/src/bus.rs` | Lock screen |
| The last person who came in | `/var/lib/nidara-login/last-user` | The next start |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Compositor | Its login mode, and the lock | A mistake here leaves a person outside: test before installing |
| Kit | Fields, menus and pictures on a surface with no window | [kit.md](kit.md) |
| Installer | The account, the keyboard, the language | |
| Session services | Sound, media and the person's appearance, only when locked | The login screen belongs to nobody and uses the defaults |

## If you touch this, also look at

- **PAM:** a wrong password, too many tries, an expired account, automatic login.
- **The hand-over:** from startup to login, from login to desktop, and signing out.
- **The screen:** several monitors, a long name, no network, the name of the keyboard in use.

## How it is proven

| What | How | State |
|---|---|---|
| The manager's rules | `cargo test` in `session/` | On every pull request that changes a program |
| The screen, in a private desktop | `apps/lockscreen/check-lock-headless.sh` | By hand |
| A real password, and signing out | A virtual machine, then the real one | By hand |

Never test by locking the session in use, and never type a password in a test: a wrong one counts
against the real account.

## Open

1. **Going into a session other than Nidara's** from the new chooser has not been seen on a real
   computer (#1314).
2. **Caps Lock** is not shown beside the password.
3. **No fingerprint or face.** Not designed.
4. **How the desktop arrives after login** (#1042).
5. **From startup to login without a jump:** being worked on, with the startup animation.
