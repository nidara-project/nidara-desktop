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

## Offline image (nidara-iso #20)

The ISO build with `-O` supplies `/usr/share/nidara-installer/offline/` on the live
medium. That directory selects the offline path even if the package volume is
missing. A damaged medium must fail before releaseTargetDisks. The normal arm
guard, preview and forced dry run still apply. The welcome page skips connectivity
and GeoIP. The assembled plan omits network mirrors, multilib and online custom
commands. The ISO helper checks the payload and archinstall plan before disk
release, runs archinstall with offline flags, then installs the product through
pacstrap from the live mount namespace and restores the target's update sources.
Keep kernel and NVIDIA choices in sync with nidara-iso/offline_plan.py.
Only exercise the installer in a disposable VM, including dry runs.
