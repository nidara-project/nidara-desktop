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

## Rust installer and simulated execution

`apps/installer/` is the Rust workspace member `nidara-installer`. The seven pages
start at a full-width welcome. Continue shows Region and enables the step sidebar.
Hardware discovery and account credentials are real. Execution still uses the
simulated clock and never launches archinstall. The language choice describes the target in the summary.
The preview itself is in Spanish. Region draws the offline Natural Earth coastlines as dots
with `DrawingArea` and places shortcut buttons in an `Overlay`. Refresh the mask and
country-specific IANA zone points with `apps/installer/data/generate.py` (see its
docstring). Every zone is selectable via the two lists. The local time uses Jiff
with system tzdata. Keyboard choices are samples and the typing field uses the
current layout. The zoom map partitions overlapping reference points into groups.
Each group can be expanded or selected from a list. Test every zone for reachability.
While Region is open, read only NetworkManager's cached connectivity (nmcli,
without `check`). Show detection only for `full`. Only a click requests a time zone
over HTTPS from KDE GeoIP via curl. Validate it against the catalog and require
confirmation. Tests inject responses without contacting a service.

Disk starts a background inventory on entry and on explicit refresh. The live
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
bytes and logical sector size. A VM may have no serial or WWN. Rounded sizes
are display-only. The three historical preview disks are unit test fixtures.
A fresh scan before simulated progress must still match the selection and GPUs
and compile against the live base.json. Any future writer needs its own immediate
recheck, explicit confirmation and offline medium preflight.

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
no root password. It stays out of the config and is never written by the simulation. Planning does not establish that a device is safe
or authorize writes. Final confirmation, media preflight and execution remain
the responsibility of the future live integration.

Edit actions return directly to Summary after validation. The technical details are
illustrative. Review::Confirm requires an explicit confirmation for simulated
whole-drive erasure or partition replacement, including sidebar and keyboard
navigation. No confirmation here authorizes actual writes.

Installation uses the full window again. `installation.rs` drives five simulated
phases from an Instant, including USB verification and out-of-space failures.
The 32-second success path, failure cutoffs and package counts are design fixtures.
Never use them as a performance baseline. Real measurements need timestamps
from the actual phase transitions. Copying a report requires an explicit action
and includes only the simulated phase data. Power actions only display notices.

Build with `cd toolkit && cargo build --locked -p nidara-installer`. Unit tests
exercise the model, map geometry and simulated network state. The same VM-only rule above applies to launching the
preview. The ISO and the split PKGBUILD still use the GJS installer in
`ui/installer/`. Do not replace it with this binary.

The welcome mark uses the product SVG in white on dark and black on light,
independent of the accent. The entrance starts at Configure, uses three times
the slow duration with the standard ease, and finishes immediately on navigation
or reduced motion.
The PageDeck separates welcome, the intermediate steps and installation. Keep its keys
stable so editing an answer never restarts the transition.
