<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Native Settings implementation

The contract is [PHASE1.md](../../toolkit/PHASE1.md) and [CONTRACT.md](../../toolkit/CONTRACT.md).
Settings is `nidara-settings-view` (`src/bin/settings-view.rs`), a window of the kit's
`AppWindow`: `view_settings` draws the ordinary pages and one module per page has code of its
own. It is installed as `/usr/lib/nidara/nidara-settings-native` and owns the bus entry
`org.nidara.Settings` (`src/entry.rs`) since #1103 8z. Development build, from `toolkit/`:

```sh
cargo build -p nk-settings --bin nidara-settings-view
```

The first native window (`window.rs`, `render.rs`, the page builders, `application.rs` and
the `nk-settings` binary, with its Router) was deleted in #1103 8z (c); [EVIDENCE.md](EVIDENCE.md)
keeps its history. What is left on nk-widgets until 8z (d): the display selector
(`src/display/selector.rs`, `nidara-display-selector`) and the font chooser behind the
`ime-gates` check (`nk-settings-ime`).

The Config1 integration tests use Client::start with their private bus connection.
Their daemon sockets live under toolkit/target/config-bus-<pid>-<counter>, with
scoped cleanup after exit; they never replace the live session bus address.

FontChooser metadata is available through font_catalog::Load: start only on chooser
open with Operation { mount, request }, poll nonblockingly with the current token,
and cancel on hide/unmount or a newer open. A single worker serializes actual
Fontconfig enumeration with one queued job maximum. Catalogue preserves primary
family/style names, exact files and full face indices, and supports family-name
filtering. It reads metadata without loading the font files. Empty style names from
Fontconfig stay unnamed. font_chooser::choose consumes this in the existing modal
DIALOG with SearchInput, embedded family/style LISTs, point-size SpinButton and
retained selected-family sample. It returns Selection { family, points, attributes },
never Apply. Caller supplies the point range, portal text scale, labels, icon
preparation and staged-notice hook. Supported standard style attributes and canonical
point descriptions share font_description with Styles. Unsupported styles/named
instances are disabled, and an unsupported initial style is preserved without
acceptance. Exact face/index selection remains pending;
CPU paint/semantic tests are not native chooser or Orca acceptance.

The font-description integration test requires Python 3 and installed libpango-1.0
for an independent metadata oracle. No Pango dependency was added to production
rendering or startup; all glyphs still come from the shared Parley Layout.

image_load::Load supplies bounded off-UI wallpaper decoding. One worker and four
queued requests; queue-full is retryable Busy. Callers supply absolute path,
physical target, Contain/Cover, mount/request token and input/output byte budgets.
Cancel on hide/unmount/replacement. Only target pixels survive completion; obsolete
results are dropped. PNG/JPEG/GIF(first frame)/WebP/AVIF decode here; AVIF links
dav1d. Decoder-internal allocations are not a hard memory guarantee. Native
wallpaper parity, colour-profile/HDR validation and startup/PSS remain pending.

file_chooser::Chooser is the asynchronous OpenFile transport over Editor's existing
connection. Supply nonzero Operation and translated Open labels plus the actual
Window portal-parent identifier. It never Applies. Poll accepts only the current
mount/request; cancel/Drop requests Close. One process worker, Busy retryable.
Subscribes before OpenFile, pins the portal unique owner, checks the returned path
and owner before acceptance, and rejects multiple/remote/malformed URIs. Local
file URI escapes decode before returning the absolute UTF-8 path. Config1 remains
the image validator. The caller must enforce mount/visibility/write/baseline guards,
focus restoration and parent accessibility; these are not transport acceptance.
Protocol references: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html
and https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html

The native sidebar now also draws Display, using Display1 and DisplayBrightness1
directly rather than Config1. The diagram, accessible controls, draft/preview/
confirmation lifecycle and separate Super+P selector are described in
[src/display/README.md](src/display/README.md). This is a consumer in the isolated
Rust session; it does not enable a global Settings takeover. The standalone
selector is packaged for factory Super+P, with pseudo on Super+Shift+P, and has a
floating/centered window rule.
`rust-session.sh` accepts exact binary overrides for reproducible tests and uses
the factory configuration unchanged.

## AppWindow entry: step 7a of #1103

`nidara-settings-view` began as a second, uninstalled entry point beside the old
`nk-settings` window; since 8z it is the only one, installed (see the top of this file).

The new window uses `nk_view::AppWindow` for frame, sidebar, history controls,
scrolling, menus, keyboard and accessibility. Its rows are switches, segments,
presets, slider ends and dropdowns; disclosures contain the same ordinary items.
The page rule is recursive and all-or-nothing: no page/browser/header builder,
custom group, custom/decoration item or unknown/missing Describe control may slip
through. Pages are selected by that rule, never by a list of page names.

Pages come from the app's own list, `pages.json` (built in). It was copied from the
TypeScript manifest on 18-11 and has its own life since: the owner froze the TS list, and
its Power page now names the native idle keys, with suspend split into battery and
AC rows. A `format: duration` dropdown words its seconds with `settings.power.time.*`,
and a number key's options are compared and applied as numbers.
Texts, labels, fonts, geometry and appearance come from that list,
locale/Describe and portal/WindowLook. As in the old renderer, a failed write
replaces a row's subtitle until a later change. A Failed+Changed reply batch must
restore the canonical value **and** keep the failure. Footer predicates and item
visibility/sensitivity use Session's shown values. Empty group headers draw no text.
The old renderer's value conversions and Editor interface are shared, not copied.

The app holds only slider debounce/release intent, errors, disclosures and page
history. Session still owns one write in flight per key and canonical replies.
Dragging means that slider owns the pointer capture, not merely that any pointer
button is down. Leaving a page or losing the service cancels unsent intent.
External Config1 notices cancel an open/queued menu before committing replacement
metadata, preventing old option input from reaching the new context. Idle commits
do not rebuild an unchanged Page.

### Step 7a validation and historical service limit

On main d3fe60be, the actual Rust Config1 snapshot declares 43 keys. **Dock is the
only complete ordinary page** under the new rule; Input, Notifications and other
pages have undeclared keys. This entry does not fill in those keys, implement their
backend, or fall back to TypeScript. That service work is outside 7a.

The private graphical run therefore distinguishes two inputs: `native-schema.json`
(the actual private daemon snapshot), and `fixture-schema.json` (the same metadata
with nine explicit Input test keys). The latter exercises the real, unchanged Dock
and Input manifest pages against a private Config1, including canonical replies,
writer identity, switch/segment/preset/slider/dropdown, menu invalidation and refusal
text. Captures at 1 and 1.25 are renderer/transport evidence, **not native Input or
physical/Orca acceptance**. The new Rust tests also exercise recursive admission,
release/debounce, unknown values, navigation, sensitivity and owner loss. Existing
Settings tests are unchanged. No new headless checker or CI job was added.


### Native ordinary-page service: step 7b of #1103

Config1 now adds the fourteen existing Notifications, Accessibility and Input
keys, so these pages and Dock are eligible against the native service without
fixture keys. The AppWindow editor and admission rule are unchanged. Input writes
go through Hyalo and are checked against its effective merged configuration;
GSettings keys keep their existing homes and followers. Missing capabilities still
exclude their page. See `session/daemon/src/config/README.md` for the complete
key/home/consumer table, keyboard catalogue boundary and validation limits. The
7a fixture results above remain historical renderer/transport evidence.
