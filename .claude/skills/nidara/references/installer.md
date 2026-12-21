# Nidara — The installer: packaging and who owns the disk

Moved out of `SKILL.md` (2026-12-18). The installer (`ui/installer/`) is the one TypeScript
bundle left; the long reference for it is `dev-workflow.md`. These are the rules that bite first.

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

⚠️ **archinstall owns the disk, in both modes.** Between 2026-08-28 and 2026-09-04 `steps/run.ts`
ran `sgdisk`/`mkfs.*`/`mount` itself; #310 gave partitioning back, and `lib/disk-config.ts` now
only EMITS the `disk_config` archinstall carries out. What the bundle still writes itself is the
boot side, after archinstall: `lib/bootloader.ts` edits the loader entries, the kernel cmdline
and the mkinitcpio hook. Read `references/dev-workflow.md` → "Who owns the disk — archinstall, in
both modes" and "The installer runs in a VM, or it does not run" (the arming rule) before
touching either file.

## Every refusal belongs on the page that asked

⚠️ **Every refusal belongs on the page that asked, never on the run page.** `assemblePlan` is
first called after Install is pressed, so a rule that lives only there refuses a disk the person
already confirmed erasing. The size floor was that bug until 2026-09-17: the disk page now asks
`entireDiskFits` (and `manualProblems` holds a manual `/` to the same `MIN_ROOT_MIB`), and the
throw inside `entireDiskConfig` is the last word, not the first.

## Rust preview and offline QEMU execution

`apps/installer/` is the Rust workspace member `nidara-installer`. The seven pages
start at a full-width welcome. Continue shows Region and enables the step sidebar.
The default build omits the writer and uses fixture disks, hardware and progress.
Account validation and hashing are real in both modes. Use dummy credentials.
With the qemu-offline feature, only the sole argument `--qemu-offline` can request
execution. Use `--dry-run` or set NIDARA_INSTALLER_DRY_RUN=1 to force preview.
Preview never calls archinstall, even for validation. The language choice describes the target in the summary.
The preview itself is in Spanish. Region uses the available page width after the
sidebar. Below 730 logical pixels the two groups stack. Keep the dropdowns
as the complete IANA picker, including small territories absent from the map.
The panoramic map in atlas.rs paints and picks the same Natural Earth 1:50m
rings. Regenerate countries.txt and zones.tsv with apps/installer/data/generate.py
and the admin-0 countries GeoJSON. Local time uses Jiff with system tzdata.
The typing field uses the current session layout. Never change the owner's
keyboard to preview a selection. On the Arch builder refresh keyboards.tsv
with apps/installer/data/keyboards.py. It joins xkeyboard-config base.lst,
the systemd bridge and installed kbd keymaps. Region and InstallPlan share
the same table, preserving case in XKB codes and falling back to the base
layout or us only for the console. Keep the offline helper in nidara-iso in
sync with these identifiers. The map queues DrawingArea::on_input
events for update_window. Wheel zoom anchors at the pointer. A captured drag
must never change the selected country. Respect reduced motion on recenter.
In preview while Region is open, read only NetworkManager's cached connectivity (nmcli,
without `check`). Show detection only for `full`. Only a click requests a time zone
over HTTPS from KDE GeoIP via curl. Validate it against the catalog and require
confirmation. Tests inject responses without contacting a service.

Every step takes its measures from one `Room` (`apps/installer/src/room.rs`): the
window's size less the open sidebar, measured on every frame. Region and Disk spread over
its width. Account, System and Summary are forms: they stand in the middle of a filled
`nk::Scroll` (`Scroll::fill`) and their widths, avatar, logo and icons grow with
`Room::scale` from the default 1100×680 window to a maximised 1920×1080, never past it.
Welcome and Installation grow their logo and widths the same way. Type sizes never scale.
Check a new page at both sizes.

Disk uses the content area after the sidebar to lay out drive cards and the current
and proposed partitions. Each card is an `nk::Group` whose whole child is one radio
button: the kit gives it the card's corner and paints the chosen one (`choices.card`).
Every drive shows the theme's `nd-drive-harddisk`; the card says NVMe, SSD or HDD in
words. Never paint a card's state or a drive picture in the installer. Check 1100×680 and 1920×1080, including manual replacement
and an empty drive. The preview has three synthetic drives (Windows, Linux, empty).
Their device names and existing partitions are illustrative. Keep TargetKind::Preview
with no identity and require explicit drive and method selection. Disk and Summary
share the same slices and root bytes. Use Target::empty_root_mib for a verified
whole disk. The EFI partition is 1 GiB (`ESP_MIB`), mounted at /boot:
systemd-boot is the boot loader (owner, 2026-12-21) and keeps every kernel and its
initramfs there, and no update can grow it later. nidara-iso's offline helper checks
the same size. Never derive a real layout from the rounded labels or bar widths.

In the QEMU guest, Disk starts a background inventory on entry and on explicit refresh. The live
probe in `apps/installer/src/hardware.rs` requires archiso, UEFI and the ISO profile.
Identify the physical boot device through the lsblk tree, including child mounts,
archisosearchuuid and archisolabel (copytoram can unmount the USB). A loop mount
alone does not establish the source. Never offer the source, or any target if
the source cannot be identified. Show blocked disks with their reason. Only
unmounted, writable disks without children, partition metadata or known signatures
qualify. On the ISO only, the worker lists signatures with non-interactive sudo
and `wipefs --no-act --json --output TYPE`. Failure means unavailable. Absence of
signatures cannot rule out arbitrary raw data. Never claim that it can.

The model tracks a selection by the full target, including DISK-SEQ, path, exact
bytes and logical sector size. Rounded sizes are display-only.
The sole installation target is an empty 32 GiB virtio /dev/vda with serial
NIDARA-QEMU-TEST and 512-byte logical sectors. After explicit confirmation,
repeat inventory, match the selection and GPUs and compile against live base.json.
The helper independently checks guest, media, disk identity and signatures.

Account in `apps/installer/src/account.rs` derives initials and suggests login and host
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
the ISO's base.json for offline archinstall 4.5. It takes a fresh target snapshot,
rejects changed identities, preview devices, live media, partitions, occupied drives,
manual layouts, alongside and encryption. Only a whole empty disk is supported.
Keep the XKB layout and variant for desktop setup, distinct from the console map.
The borrowed credential payload for archinstall --creds has one sudo user and
no root password. It stays out of the config. Only the guest sends the
verifier via stdin to the privileged helper, which creates private temporary
files in /run for archinstall.

Edit actions return directly to Summary after validation. Review::Confirm gates
destructive choices including keyboard navigation. During real execution,
backend.rs receives phase events and times them. Success requires completion
and a clean exit. Use a fresh VM disk after a failed write. No automatic reboot.
The 32-second simulation and its error examples are design fixtures.

Build the interactive preview with
`cd toolkit && cargo build --release --locked -p nidara-installer`.
Always measure map interactions with optimizations enabled. CPU path rendering
in debug builds can take hundreds of milliseconds per frame.
For a disposable VM, use scripts/dev/build-qemu-installer.sh and follow OFFLINE.md
in nidara-iso. The helper requires the NidaraOfflineTest DMI product, UEFI,
QEMU/KVM and an offline archiso CD on /dev/sr0. Keep agent launches in a VM
as above. The regular split PKGBUILD still ships ui/installer/ (GJS).

The welcome mark uses the product SVG in white on dark and black on light,
independent of the accent. The entrance starts at Configure, uses three times
the slow duration with the standard ease, and finishes immediately on navigation
or reduced motion.
The PageDeck separates welcome, the intermediate steps and installation. Keep its keys
stable so editing an answer never restarts the transition.
