# Installer and image

*Checked against the code on 2026-12-24.*

## What it is

A person starts the computer from a USB stick, tries Nidara, answers a few questions, and ends up
with a machine that starts Nidara on its own. The installer asks and shows; `archinstall` writes
the disk; a helper on the image finishes what makes it Nidara.

## Where it lives

| Piece | Where |
|---|---|
| The window, its questions and the plan | `apps/installer/` (package `nidara-installer`, only on the image) |
| What gets installed | nidara-iso, `profile/airootfs/usr/share/nidara-installer/base.json` |
| The helper that carries the plan out | nidara-iso, `install.py`, on the branch `claude/20-live-install` (see *Open*) |
| The image itself | nidara-iso, `build.sh` and `profile/` |

How to work on it: `.claude/skills/nidara/references/installer.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| `archinstall` partitions, formats and installs; we never do | 2026-09-04 | We send it a complete plan, written for the version we checked (4.5) |
| The system partition is always Btrfs, with a place for snapshots | 2026-09-05 | It cannot be added later without reinstalling |
| systemd-boot is the boot loader | 2026-12-21 | Only UEFI computers. Kernels stay outside snapshots, so going back must also restore the kernel |
| The boot partition is 1 GiB and always new | 2026-12-21 | No update can enlarge it. Windows keeps its own and is chosen from the firmware's menu |
| Two ways to install: the whole disk, or the free space beside another system | 2026-12-21 | No manual partitioning; no other partition is moved or shrunk |
| Encryption is the person's choice and has its own passphrase | 2026-09-09 | It is typed at startup, before the desktop's keyboard exists |
| Installing works without a network | 2026-12-21 | Every package travels on the image |

## What it gives, and who relies on it

| What is left on the machine | Decided in | Who relies on it |
|---|---|---|
| Partitions: 1 GiB boot (`/boot`) and Btrfs with `@`, `@home`, `@log`, `@pkg`, `@snapshots` | `apps/installer/src/lib.rs` (`ESP_MIB`, `disk_config`); the helper refuses anything else | Startup, updates (each kernel goes in `/boot`), future snapshots |
| Compressed swap in memory (zram) | `base.json` | Computers with little memory. It cannot hold a hibernated system |
| The desktop's keyboard, `/etc/X11/xorg.conf.d/00-keyboard.conf` | the helper (`keyboard_conf`) | Compositor (`hyalo/compositor/src/config.rs`), login, `bin/nidara-setup` |
| The startup keyboard | `apps/installer/data/keyboards.tsv` | The encrypted disk's passphrase |
| Language, time zone, clock | the plan | `bin/nidara-setup`, every program |
| The person's account and name; no root password | the plan | Login, lock screen, Settings → Users |
| A boot entry called "Nidara", hidden menu, silent startup | the helper (`boot_entry`, `loader_conf`) | The splash in `nidara-system` |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Kit | Every control on its pages, and the world map | Look at all pages in 12 languages, at 1100×680 and 360 wide |
| Compositor | Rereads the live session's `hyalo.toml` when the keyboard is chosen | Passwords would be typed on another layout |
| System policy | The splash and its startup hook | The passphrase question loses its screen |
| Packages | `nidara-desktop`, `nidara-apps`, `nidara-system`, `nidara-release` | The set on the image is planned again and checked |
| `archinstall` | The version checked, 4.5, named in `base.json` | The plan refuses a `base.json` written for another |

## If you touch this, also look at

- **Partitions or subvolumes:** the numbers are in two places, `apps/installer/src/lib.rs` and
  the helper. Then updates, and the snapshot design.
- **The boot loader or `/boot`:** encryption, the splash, starting beside Windows, Secure Boot.
- **Keyboards:** the live session, the encrypted disk at startup, the login screen, Settings.
- **The list of packages:** `base.json`, the offline set, and the size of the image.

## How it is proven

| What | How | State |
|---|---|---|
| The plan, the pages and the 12 languages | `cargo test -p nidara-installer` (in `toolkit/`) | On every pull request that changes a program |
| The look | `scripts/dev/preview-installer.sh`, which never writes to a disk | By hand |
| Whole disk, encrypted, and beside Windows | A real installation in a virtual machine | Done by hand 2026-12-21 and 22 |
| The installer's window inside the complete image | Build the image and install from it | **Not done** |
| An encrypted disk with a Swiss, Dvorak or Colemak keyboard | A virtual machine | **Not done** |
| A real computer; trying again after a failure | | **Not done** |

Before an image is given to anyone:
[RELEASE-GATE.md](https://github.com/nidara-project/nidara-iso/blob/main/RELEASE-GATE.md).

## Open

1. **The helper is not in nidara-iso's `main`.** The installer calls `install.py`, which is only on
   the branch `claude/20-live-install`. Without it the installer opens as a preview and cannot
   install, so no image can be released with it. This comes first.
2. **Nothing uses the snapshots yet** (#432). Still to design: who takes them, how to go back with
   the kernel outside them, and their page in Settings. An update has no way back today (#368).
3. **No hibernation:** swap lives in memory (#622).
4. **Secure Boot:** a computer that enforces it cannot start Nidara (#493).
5. **Two texts disagree with this sheet:** nidara-iso's `INSTALLER.md` still describes the earlier
   GTK installer, with manual partitioning.
