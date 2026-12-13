# Portal dialogs in a private Hyalo (#1194)

The Rust shell serves `Consent` and `ScreenShare` on its own bus connection.
The GJS helpers still ask the questions. Neither interface has an IPC, Shell1
or MCP action to answer it. The shell checks the caller before opening a
dialog. Consent requires the current backend owner and our UID. Sharing
requires the chooser's process ancestry to reach the installed xdpw by full
path, with our UID throughout. Loss of the chooser or its backend retires
the picker. The backend name alone cannot authorize a chooser.

The shared prompt slot keeps a portal question apart from alerts, polkit,
Wi-Fi, Bluetooth and other portal questions. Locking ends even a queued
request. Unlocking cannot revive it. Only Allow grants consent. For sharing,
a tile marks a source, then Share confirms it. Hyalo supplies both kinds of
preview before the dialog maps. Missing previews leave the source selectable.
No screenshot is saved.

## Local check

Run from the root of a Nidara worktree on Arch. Use an existing Kit target
on disk, a built Hyalo, the installed settings data and the usual Kit harness
dependencies. This also needs Bubblewrap, GJS, the AT-SPI PyGObject bindings,
PipeWire, xdg-desktop-portal and its wlr backend. No installation, access to
a real session, camera or physical output is needed. Check disk and memory
before building. Only the shell test executable drops its debug information.

```bash
# Set CARGO_TARGET_DIR and HYALO_BIN to absolute paths before this block.
: "${CARGO_TARGET_DIR:?existing toolkit/target}" "${HYALO_BIN:?built nidara-hyalo}"
export CARGO_TARGET_DIR HYALO_BIN CARGO_INCREMENTAL=0
export TMPDIR="$(mktemp -d "$CARGO_TARGET_DIR/portal.XXXXXX")"
export NK_SETTINGS_DATA="$TMPDIR/data"
cp -R /usr/share/nidara/settings-data "$NK_SETTINGS_DATA"
SASS=sass node --experimental-strip-types scripts/export-tokens.mjs "$NK_SETTINGS_DATA"
cargo test --manifest-path toolkit/Cargo.toml --locked --offline -j 1 \
    -p nidara-shell --lib --no-run \
    --config 'profile.test.package.nidara-shell.debug=0' \
    --config 'profile.test.package.nidara-shell.strip="debuginfo"'
# Set NK_HARNESS_BIN to the absolute executable path printed by cargo.
```

The test binary runs the regular private-bus tests with
`"$NK_HARNESS_BIN" portal:: --test-threads=1`. Its ignored test
`portal::headless::shell` starts the real shell bus service, one coloured
sample window and a test-only source of lock notifications. Start that
fixture only via the driver below. It checks the harness paths and bus
before using the nested compositor's input pipe.

```bash
check_portals() {
    : "${NK_HARNESS_BIN:?shell test executable}"
    local runtime="/run/user/$(id -u)"
    mkdir -p "$TMPDIR/home"
    timeout 160s bwrap --die-with-parent --unshare-pid --unshare-net \
        --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run/dbus \
        --tmpfs "$runtime" --bind "$TMPDIR" "$TMPDIR" --bind "$TMPDIR/home" "$runtime/nk" \
        --unsetenv WAYLAND_SOCKET --unsetenv WAYLAND_DISPLAY --unsetenv DISPLAY \
        --unsetenv AT_SPI_BUS_ADDRESS --unsetenv HYALO_SOCKET --unsetenv DBUS_SESSION_BUS_ADDRESS \
        --setenv DBUS_SYSTEM_BUS_ADDRESS unix:path=/run/dbus/no-system-bus \
        --setenv HOME "$runtime/nk" --setenv GIO_USE_VFS local --setenv LIBGL_ALWAYS_SOFTWARE 1 \
        --setenv LP_NUM_THREADS 4 --setenv MESA_SHADER_CACHE_DIR "$TMPDIR/mesa" \
        --setenv MESA_SHADER_CACHE_MAX_SIZE 24M --setenv NK_HARNESS_BIN "$NK_HARNESS_BIN" \
        --setenv NK_HARNESS_LOG "$TMPDIR/$1" --setenv NK_HARNESS_CHECK ../../apps/shell/portal-check.py \
        toolkit/harness/check-headless.sh
}
LANG=C.UTF-8 NK_PORTAL_CAMERA=deny check_portals en
LANG=C.UTF-8 NK_PORTAL_CAMERA=allow check_portals allow
LANG=es_ES.UTF-8 NK_PORTAL_CAMERA=close check_portals es
LANG=C.UTF-8 NK_PORTAL_CAMERA=gone check_portals gone
NK_PORTAL_WITHDRAW=chooser check_portals chooser
NK_PORTAL_WITHDRAW=backend check_portals backend
```

The harness starts Cage and Hyalo. The driver uses a second private bus
for the real desktop portal, its backends and PermissionStore. It starts
its own PipeWire daemon and uses the repository's routing and GJS helpers.
See `check.log`, `shell.log`, `frontend.log` and `xdpw.log` in each log directory.

- The public Camera request covers Allow, refusal, Request.Close and the app
  leaving the bus. It never opens a camera or requests a PipeWire remote.
  Use a fresh run for each because the decision can be remembered.
  Direct impl.Access calls also cover custom labels, a checkbox, returning
  a non-boolean choice unchanged, Allow, Escape, lock and shell exit.
- ScreenCast exercises SelectSources and Start. AT-SPI checks modality, focus,
  both lists, the selected option and the disabled Share button. The sample
  colour must cover most of the window preview and less of the screen
  preview. A private PipeWire node of the requested kind must be returned.
  The test closes each session without reading frames. Separate runs end
  the private chooser and the private xdpw process while the picker is up.
- The lock signal is simulated. Trusted placement of the installed shell,
  real lock-screen transitions and hardware streaming need separate acceptance.
  The owner deferred virtual input and AT-SPI action restrictions to #1069.

## Upstream withdrawal probes

Run these separately. Each should close the picker. **All three fail with
xdg-desktop-portal 1.22.1 and xdg-desktop-portal-wlr 0.8.4.** The first two
attempt Start after withdrawal. If the picker is still present after two
seconds, they deliberately confirm it on the synthetic output first.

```bash
NK_PORTAL_WITHDRAW=request check_portals request
NK_PORTAL_WITHDRAW=session check_portals session
NK_PORTAL_WITHDRAW=app check_portals app
```

- Request.Close waits for the chooser and returns UnknownObject after late
  confirmation. SelectSources and Start can both succeed in this case.
- Session.Close invalidates the session. Start is refused even after a late
  confirmation, but the picker stays up until answered.
- Disconnecting the app closes its portal session but leaves the chooser
  waiting and the prompt slot occupied.

In xdpw 0.8.4 [SelectSources](https://github.com/emersion/xdg-desktop-portal-wlr/blob/v0.8.4/src/screencast/screencast.c#L493-L512)
[waits synchronously for its chooser](https://github.com/emersion/xdg-desktop-portal-wlr/blob/v0.8.4/src/screencast/chooser.c#L166-L174).
The helper receives source lines only. `Choose(as)` has neither the application
identity nor a request handle. The shell cannot infer these withdrawals while
both backend and chooser remain connected. A backend fix must propagate
cancellation and discard a late choice. No permission is granted by timeout.

### Comparison with the asynchronous chooser

The same probes passed with [xdpw PR #415](https://github.com/emersion/xdg-desktop-portal-wlr/pull/415)
at [2e1f487e](https://github.com/emersion/xdg-desktop-portal-wlr/commit/2e1f487e3f033797b53bb58aa166df3da5d77c2c).
The candidate was built separately and exposed read-only at the backend's
normal path inside a private mount namespace. The installed package, caller
checks and GJS helpers were unchanged.

- Request.Close dismissed the picker without a Response signal.
- Session.Close dismissed it and SelectSources answered 2.
- Start failed with AccessDenied (invalid session) after either close.
- Disconnecting the app dismissed the picker while the shell and backend
  stayed alive. The ordinary screen and window paths still returned streams.

These results apply to the tested revision. Repeat all three probes on the
backend shipped in a release candidate before accepting withdrawal support.
