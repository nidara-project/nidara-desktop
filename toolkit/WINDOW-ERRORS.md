# Errors at a native window boundary

A Wayland connection or protocol failure ends its window loop. The app also needs
its required resources and protocols to show the first window. During use,
bad view data and failures of optional services belong to the operation that
failed. Record them once for the affected context and keep the window running.
A close request or the compositor retiring a surface is ordinary lifecycle.

The inventory follows the exit points. Calls grouped under a callback can all
reach the same exit through `?`. The “still propagates” entries are open parts of
[#1244](https://github.com/nidara-project/nidara-desktop/issues/1244).

## Wayland transport

| Path | Classification and current handling |
| --- | --- |
| `run_inner` and the toplevel, layer, popup, modal and lock entry points | Startup can stop on failure to connect, discover a required global, allocate a queue or create a role. Invalid startup options stop before the surface starts. |
| `run_inner` dispatch, read, poll and flush, and `modal::pump_parent` | Connection loss, protocol errors, dead event queues and persistent socket failures end the affected loop. Interrupted polling and a temporarily non-writable socket already retry. The write deadline still ends a stalled connection. |
| Optional protocol notifications | Invalid keymaps and window-control layouts report the local fault and keep their last valid state. Invalid popup scale leaves the last usable scale in use. An invalid configured rectangle dismisses its overlay or nested popup and returns control to the parent. |
| `Window::transfers`, clipboard receipt, drag and drop | Both paste paths discard invalid UTF-8, reads over 16 MiB, failed pipes and transfers that outlast five seconds. An identified request completes without text when it fails, is replaced or the window closes. Drag reads end their own transfer. |
| `Window::finish_turn`, `Window::paint` and layer or popup buffer preparation | AppWindow retires faulty chrome layers and menu overlays. After the first valid root frame, an ordinary AppWindow or a shell surface that opts in preserves that frame through a local size, raster or allocation error and retries after a short delay. Other callback errors, first-frame failures and shared connection failures still propagate. |
| Buffer attachment, child commits, `Window::end_requests` and destruction | Requests go through the connection. A transport failure here ends the window. Release and frame callbacks govern buffer reuse. A callback can still return an error while the loop delivers cancellations and terminal replies on close. |

## View and window host

| Path | Classification and current handling |
| --- | --- |
| `StateStore::expand` and `AppWindow::commit_once` | Component preparation can reject malformed data or fail to build text. The view logs the error once, keeps an empty layout slot and leaves that component out of input and accessibility. Other controls keep working and a later build can re-enable the component. |
| `AppWindow::idle` and `publish`, including modal publication | AT-SPI startup and worker failures pause accessibility publication. The open window retries after two seconds, even at rest. A rejected update leaves the last valid snapshot available and the host drops requests for older revisions. The modal window carries the parent's reader and retry deadline until it restores the parent. |
| `AppWindow::event`, `commit_once` and `prepare_paint` | AppWindow retires the chrome layers together after a local setup or paint error and draws their controls on the root for the rest of the window's life. A local menu error dismisses the menu, restores eligible owner focus and leaves the selection unchanged. Wayland connection errors still stop the window. |
| `ViewState::paint`, `paint_with_glyphs` and the app window, layer and popup paint callbacks | Missing themed glyphs leave empty ink. When a text layout fails to rasterize, the retained view logs the affected node and draws the rest. The ordinary AppWindow root also keeps its committed pixels on a local frame preparation failure. |
| `AppWindow::run_modal` and the modal runner | A dialog-local setup, sizing, paint or model failure logs the error and returns cancellation. Teardown retires the dialog's surfaces and semantic namespace, resumes the parent and restores focus to the same eligible launcher. Parent-loop and shared Wayland failures still propagate. Independent dialogs report errors to their own caller. |

## Application entry points

Startup failures below stop only that launch. At runtime the error reaches the
window through the named callbacks unless that path already handles it locally.

| Consumer | Startup and runtime exits |
| --- | --- |
| Settings, `apps/settings/src/bin/settings-view.rs` | Startup requires the entry bus, exports, appearance, model and text engine. Runtime appearance refresh keeps the last valid look in the window and its dialogs while a portal read or token selection fails. Config1 notices and rejected writes show their status locally, using fallback text if a diagnostic translation is missing. Invalid ordinary row metadata leaves a disabled row and logs a diagnostic. Settings drops actions rejected while decoding that metadata. A runtime page or search build failure logs once and replaces the content with an unavailable label. Sidebar and history navigation remain usable, including after a modal rebuild. Instance navigation reports an unavailable page separately from an unknown one. Region keeps the confirmed value after a rejected write, and a missing area label uses the tzdata name. Settings drops an action when app dialog preparation fails, a file chooser cannot start or return a valid result, or the chosen font cannot be serialized. `idle` and `event` still propagate from instance requests, actions and the common host. Parent-loop and shared Wayland errors propagate from app dialogs. |
| `run_single_page` | If a content-fit resize is rejected locally, the host keeps the current size, logs the error and retries when content or bounds change. Startup and shared connection failures propagate. |
| About and display selector, `apps/settings/src/bin/about.rs` and `apps/settings/src/display/selector.rs` | Bus ownership, initial data and look can stop startup. Both use the kit's recoverable appearance refresh. About's graphics worker handles a disconnected result locally. A rejected projection is shown in the selector, whose controls and notices have fallback labels. About uses the shared single-page host. Both propagate unrecoverable host errors. |
| File chooser, `apps/file-chooser/src/main.rs` | An unreadable or invalid initial request can stop launch. Failed location lookups, listing starts and save destination checks report the failure within the dialog. A listing start failure preserves the current location, history and options. A destination that cannot be checked produces no response, including in a SaveFiles batch. The chooser and its replacement alert keep the applied appearance through a failed portal update. Sizing, host callbacks and the final response write can still fail the request. |
| Toplevel startup activation | `Application::take_startup_activation` hands the launch token to nk-wayland. The host tries it once after the first painted root commit is flushed. A rejected token or missing xdg-activation leaves the window mapped and logs the reason. Settings, About and parentless system dialogs share this path. Settings reports the result of later activation requests in the corresponding instance reply. |
| Shell bar, dock and launcher, `apps/shell/src` | Surfaces launch through `nk-wayland`. A Control Center editor layer failure retires the tile and menu layers and puts the current edit on the bar root. Apps retires its search and blur layers when either fails to initialise or render, and draws the search on its root with the current query and focus. Bar, banner and Control Center text errors are reported at the affected label. The dock cancels a reorder if the floating icon's layer fails and keeps the original order. Surface, buffer and other rendering errors can still propagate through callbacks. The shell logs failed surface workers. The bar, dock and launcher handle accessibility publication errors in their own paths. Optional bus and icon discovery failures have local fallbacks in the shell. |
| Wi-Fi, Bluetooth and polkit prompts, `apps/shell/src/prompts` | Startup requires a valid first look and a live request. The shared appearance reader retains the prompt's dark look and input during a portal refresh failure. The prompt still ends on withdrawal, and the parentless dialog can fail on window host or conversation errors. |
| Bar and dock menu appearance, `apps/shell/src/popup.rs` | A menu needs a valid first look. Subsequent portal reads run on the kit's appearance worker. An open menu keeps the look it was laid out with, and a valid replacement applies between popups. |
| Display and power confirmation, `apps/shell/src/session_alert.rs` | Once open, the alert keeps its last dark look and its countdown through a portal refresh failure. The initiating request still owns the effects, and lock, cancellation and countdown expiry keep their existing responses. |
| Lock and login screen, `apps/lockscreen/src/main.rs` and `surface.rs` | Startup requires a lock connection, outputs, text and the lock scene. A refused lock or a failed required surface exits through the lock supervision path. Paint and compositor errors can stop a surface. An authentication or lock failure must keep the session locked. It cannot be handled like closing an ordinary window. |
| Phase 0, gallery, Settings IME probe and Settings slice | Test programs can intentionally propagate errors so failures reach their harness. They also exercise the transport, host, text and reader paths above. |

For a new path, name the failed operation and its recovery boundary when adding
an error return. An optional service failure can preserve the last committed
state. Only report an action as complete when its result was delivered.
