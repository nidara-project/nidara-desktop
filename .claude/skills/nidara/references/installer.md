# Nidara — The installer: packaging and who owns the disk

The installer that ships is the Rust one, `apps/installer/` (package `nidara-installer`). The old
TypeScript one (`ui/installer/`) is still in the tree and in CI, but no package carries it; what
`dev-workflow.md` says about `steps/run.ts`, `lib/disk-config.ts` or `lib/bootloader.ts` is about
that one. These are the rules that bite first.

## The installer is a split package, never shipped with the desktop

⚠️ **The installer does not ship with the desktop.** `packaging/nidara/PKGBUILD` is a SPLIT
package (since 2026-08-25): it builds `nidara-desktop`, `nidara-kit` (the platform library the
desktop depends on and outside apps can too — since 2026-09-23, `architecture.md` → "The kit's own
package") and `nidara-installer`, and only nidara-iso's `packages.x86_64` ever names the last — a
system somebody is using must not carry a program whose job is to erase a disk. Two consequences
that bite silently:

- anything picking "the package makepkg just built" has to say WHICH. `install.sh` installs
  `nidara-desktop` + `nidara-kit` by name, in one `pacman -U`; nidara-repo's `build-repo.sh` copies
  every package produced instead of the newest one. The old `ls -t … | head -1` would have
  installed an installer onto somebody's Arch.
- `install=` and `backup=` live INSIDE `package_nidara-desktop()`. At the top level of a split PKGBUILD
  they apply to every package.

The installer is a bundle of the desktop's toolkit, but **what it installs is not in this repo**:
its base archinstall config is airootfs content in nidara-iso
(`/usr/share/nidara-installer/base.json`), so the product's package list changes without
rebuilding anything here. `nidara-iso/INSTALLER.md` is the decision record — including why it is
not Calamares.

## archinstall owns the disk, in both modes

⚠️ **archinstall owns the disk, in both modes.** The installer only EMITS the `disk_config` and
the encryption that archinstall carries out (`apps/installer/src/lib.rs`). What happens after
archinstall is nidara-iso's `install.py`: the boot entry's title and silent options, the desktop
keyboard, the clock service and the download mirrors.

## Every refusal belongs on the page that asked

⚠️ **Every refusal belongs on the page that asked, never on the run page.** A disk that is too
small, a missing passphrase or an unusable drive is said on Disk, before anybody confirms an
erase. The same check inside the plan and the helper is the last word, not the first.

## Preview, live and the helper

`apps/installer/` is the Rust workspace member `nidara-installer`. The seven pages
start at a full-width welcome. Continue shows Region and enables the step sidebar.
The default build omits the writer and uses fixture disks, hardware and progress.
Account validation and hashing are real in both modes. Use dummy credentials.
The `live` feature compiles the real installation in, and only the sole argument `--live` on
Nidara's own live medium (`/run/archiso/bootmnt/nidara/manifest.json` and the helper present) turns
it on. `--dry-run` or NIDARA_INSTALLER_DRY_RUN=1 force preview.
Preview never calls archinstall, even for validation.

**Languages.** The installer speaks the 12 languages of `i18n/locales/` (keys `installer.*`), embedded
at build time by `apps/installer/src/i18n.rs`. It starts in the session's language and the Welcome
choice changes every text at once, the installed system's locale, and the proposed region and keyboard
until the person picks those by hand. `t`/`tf` take the key; its tests fail on a key that is unused,
missing in a language or with other placeholders. The words are the kit's (`nk::strings`): choosing
one is `nk::strings::speak`. `every_step_works_in_every_language` builds every step and state in all
12, at the window's size and 360 wide, and fails on what falls out or does not fit; a new state goes
in its `STATES`. `NK_PICTURES=DIR` leaves the pictures, at NIDARA_INSTALLER_SIZE. Text only the preview shows stays in English,
outside the catalogue. Names of countries, cities, layouts and variants are data, not catalogue:
`data/names/<locale>.tsv`, each sorted in its own language, written by `data/names.py`. A model index
always refers to the tables sorted by code; `region.rs` maps the dropdown's order. Look at every page
in German and Russian (the widest) before calling a layout done: `LANG=de_DE.UTF-8`.

**Region.** It uses the available page width after the
sidebar. Below 730 logical pixels the two groups stack. Keep the dropdowns
as the complete IANA picker, including small territories absent from the map.
The map is the kit's (`nk::Map`, VIEW.md §43) over the countries of `nk-world`; the page only
says what is chosen and where to look. `region::proposed` turns a click into a country and a zone:
the nearest reference city, islands and exclaves left out on the mainland (`main_zone` answers the list). Refresh zones.tsv
with apps/installer/data/zones.py, then names.py. Local time uses Jiff with system tzdata.
names.py also writes the month and weekday names, the first day of the week and the short date.
The date and time are `clock.rs`. While `timedatectl` says the clock is not synchronised they can be
corrected; the system takes the correction a second after the last edit (`backend::clock`: network
time off, set, on again, so the next connection corrects it) and the computer's own clock with it.
Once synchronised they are only shown. It needs `systemd-timesyncd` enabled in nidara-iso's live
medium. The preview keeps its correction to itself: it never changes the clock of the machine it runs on.
On the live medium the chosen keyboard is applied to the session at once
(`backend::keyboard` replaces only `[input.keyboard]` in the live user's `hyalo.toml`, which Hyalo
rereads; nidara-iso's `nidara-live-setup` keeps the idle lock off in that same file): the passwords are typed
with it, so a layout applied only to the target would lock the person out. The preview never changes
the session's keyboard. A layout without Latin letters (`us` in keyboards.tsv) is installed second,
after `us`, with Alt+Shift to switch (`Keyboard::xkb`): names and passwords need Latin letters. The
page says so, and the login screen offers both. On the Arch builder refresh keyboards.tsv
with apps/installer/data/keyboards.py, then names.py. It joins xkeyboard-config base.lst,
the systemd bridge and installed kbd keymaps, and compares each layout with the console maps key by
key: the passphrase of an encrypted disk is typed with the layout here and with the console map at
startup. A layout the bridge has no close map for (Swiss, Dvorak, Colemak) gets the one that types
most like it. The fifth column holds the characters that map still moves (`Keyboard::away`), and the
Disk page refuses a passphrase with one of them, showing the whole list and never which of them the
hidden text has. Region and InstallPlan share the same table, preserving case in XKB codes. Keep the offline helper in nidara-iso in
sync with these identifiers. The map queues DrawingArea::on_input
events for update_window. Wheel zoom anchors at the pointer. A captured drag
must never change the selected country. Respect reduced motion on recenter.
In preview while Region is open, read only NetworkManager's cached connectivity (nmcli,
without `check`). Show detection only for `full`. Only a click requests a time zone
over HTTPS from KDE GeoIP via curl. Validate it against the catalog and require
confirmation. Tests inject responses without contacting a service.

Every step takes its measures from one `Room` (`apps/installer/src/room.rs`): the
window's size less the open sidebar, measured on every frame. Region and Disk spread over
its width. Columns and drive cards take equal widths from `Room::column`, so a long
translation wraps instead of widening the page. Account, System and Summary are forms: they stand in the middle of a filled
`nk::Scroll` (`Scroll::fill`) and their widths, avatar, logo and icons grow with
`Room::scale` from the default 1100×680 window to a maximised 1920×1080, never past it.
Welcome and Installation grow their logo and widths the same way. Type sizes never scale.
Check a new page at both sizes.

Disk uses the content area after the sidebar to lay out drive cards and the current
and proposed partitions. Each card is an `nk::Group` whose whole child is one radio
button: the kit gives it the card's corner and paints the chosen one (`choices.card`).
The drives stand in as many columns as fit, in even rows (`disk::columns`: four are two and two),
and the page scrolls down: a sideways strip would hide drives in a choice that can erase one. The
two methods are cards as well, each saying what it does to the disk or why it cannot be chosen.
Every drive shows the theme's `nd-drive-harddisk`; the card says NVMe, SSD or HDD in
words. Never paint a card's state or a drive picture in the installer. Check 1100×680 and 1920×1080, including manual replacement
and an empty drive. The preview has three synthetic drives (Windows, Linux, empty) with real
partition tables in memory. Keep TargetKind::Preview with no identity.
Two methods, both computed by `Target::area(mode)`: `Entire` (the whole disk; asked explicitly
when it holds data, chosen by itself on an empty one) and `Alongside` (the largest free gap; it
never moves or shrinks a neighbour, and needs GPT). There is no manual partitioning. Disk and Summary
share the same slices and root bytes. The EFI partition is 1 GiB (`ESP_MIB`), mounted at /boot:
systemd-boot is the boot loader (owner, 2026-12-21) and keeps every kernel and its
initramfs there, and no update can grow it later. nidara-iso's helper checks
the same size. It is always a new partition: Windows keeps its own, so systemd-boot does not list
Windows and the page says to choose it from the firmware's menu. Never derive a real layout from the rounded labels or bar widths.
The root is always Btrfs with the five subvolumes in `disk_config` (owner, 2026-09-05): snapshots
need `@snapshots`, and adding it later means reinstalling. The page shows it in the plan and never asks;
the card under the plan is only about encryption.

Encryption is LUKS over the root partition with its own passphrase (printable ASCII, so the early
console can type it; eight characters or more). `LUKS_ITER_MS` is cryptsetup's default of 2 s:
archinstall's own 10 s would be paid at every boot.

On the live medium, Disk starts a background inventory on entry and on explicit refresh. The
probe in `apps/installer/src/hardware.rs` requires archiso, UEFI and the ISO profile.
Identify the physical boot device through the lsblk tree, including child mounts,
archisosearchuuid and archisolabel (copytoram can unmount the USB). A loop mount
alone does not establish the source. Never offer the source, or any target if
the source cannot be identified. Show blocked disks with their reason: read-only, mounted,
unreadable or too small. A disk with data is offered. lsblk's START counts 512-byte units
whatever the logical sector size.

The model tracks a selection by the full target, including DISK-SEQ, path, exact
bytes and logical sector size. Rounded sizes are display-only.
After confirmation the helper repeats the inventory and compares it with the snapshot the person
saw: path, identity, bytes, sector size and every partition. Any difference refuses before the
first write.

Account in `apps/installer/src/account.rs` shows the name's `nk::Avatar` and suggests login and host
names until each is edited. Clearing an override resumes suggestions on the next edit.
Start empty. Only accept `Value::Secret` from the two `PasswordEntry` fields.
An empty or mismatched password blocks all routes forward. Below eight characters
warn without blocking, as in the live TS installer. Reject embedded NUL, line
breaks and inputs above libxcrypt's 511-byte limit without truncation. Leaving
the page clears both inputs, rotates the retained field keys and hides both eyes.
Keep only the salted SHA-512 crypt verifier in `nk::Secret`. A changed login or
explicit password replacement invalidates it. The installer uses libxcrypt in
process, with no password in command arguments, environment, files or reports.
Use synthetic secrets for tests, including any VM preview.

System uses the PCI display controllers from `lspci -Dnn`, including hybrid
graphics. Only recognized NVIDIA chip families enable the Open option.
The model preserves the opt-out on refresh for an unchanged adapter list.
CPU and memory come from procfs. Low memory and enforcing Secure Boot are
advisory. Unknown firmware variables do not imply enforcement.

Summary rebuilds an `InstallPlan` from the current validated choices and shares the
allocation bar with Disk. The pure library in `apps/installer/src/lib.rs` compiles
the ISO's base.json for offline archinstall 4.5.
Keep the XKB layout and variant for desktop setup, distinct from the console map.
The borrowed credential payload for archinstall --creds has one sudo user, no root password and,
when encrypting, the passphrase. It stays out of the config. It goes once, over stdin, to
`sudo -n python3 -I -B /usr/share/nidara-installer/offline/install.py`, which writes private
temporary files in /run for archinstall and answers with one event per line: `disk`, `base`,
`packages N TOTAL`, `desktop`, `finish`, `log …`, `complete`. Its full log is
`/var/log/nidara-installer.log` on the live system. `NIDARA_PLAN_DUMP=DIR cargo test
-p nidara-installer --lib dump_requests` writes real requests to feed to the helper's `validate`.

Edit actions return directly to Summary after validation. Review::Confirm gates
destructive choices including keyboard navigation; its question is a kit `Alert` over the
window (`summary::question`, `WindowModel::alert`), never a page. During real execution,
backend.rs receives phase events and times them. Success requires completion
and a clean exit. A failure can be retried from the same screen: the helper unmounts what it left
and the disk is read again. No automatic reboot.
The 32-second simulation and its error examples are design fixtures.

Build the interactive preview with
`cd toolkit && cargo build --release --locked -p nidara-installer` and open it with
`scripts/dev/preview-installer.sh`. The preview (never the live
installer) reads NIDARA_INSTALLER_SIZE=1800x960, NIDARA_INSTALLER_DISKS=8 (every case a disk can be in) and
NIDARA_INSTALLER_OFFLINE=1 (as if there were no network), to look at a page in other conditions.
Always measure map interactions with optimizations enabled. CPU path rendering
in debug builds can take hundreds of milliseconds per frame.
`scripts/dev/build-installer-pkg.sh` packages this tree for a test ISO; follow OFFLINE.md in
nidara-iso. The installer runs for real only in a VM or on the machine being installed, never on
the development machine.

The welcome mark uses the product SVG in white on dark and black on light,
independent of the accent. The entrance starts at Configure, uses three times
the slow duration with the standard ease, and finishes immediately on navigation
or reduced motion.
The PageDeck separates welcome, the intermediate steps and installation. Keep its keys
stable so editing an answer never restarts the transition.
