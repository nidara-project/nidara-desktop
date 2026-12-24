# Window identity (#998)

Applications1 owns one resolver; the dock consumes its WindowMatches and never
guesses from names. This is presentation identity, never permission to control a
window. Unknown windows retain their window-backed identity and processes without
windows cannot create running applications.

Ordered tiers: compositor activation binding, sandbox (Flatpak, Snap, Steam),
package ownership, launch unit, names, dialog parent. Each nonempty set intersects
the surviving candidates; an empty intersection cannot replace earlier evidence.
A singleton chooses immediately. Ambiguity is explicit and diagnostic candidates
remain bounded to 16 IDs / 8 KiB. Name subtier order preserves exact desktop ID,
StartupWMClass, verified Flatpak ID, ASCII case-insensitive ID/WMClass and initial
ID. Parent walks are bounded and cycle checked.

Package ownership means the pacman database lists the actual executable and the
desktop file in the same package; it is not an Exec substring. A package with an
HTTP handler is excluded from the package tier so browser PWAs cannot acquire the browser's
icon. Package evidence uses only the window PID's own executable, never an
ancestor's package. Launch units may choose only if that executable matches the
resolved Exec binary recorded at launch or the unit's actual main-process
executable. A terminal's unit cannot attribute a different child program. Unit
walks stop before session managers; Chromium's retained child unit needs the same
executable proof. A foreign scope cannot override conflicting names. Scope PID
suffixes also require current membership in that scope. MainPID reads are bounded
and cached (12 new queries per batch, 200 ms per query); unfinished batches
continue as queued work and leave those identities pending. Executable/unit
lookup caches are bounded to 8192 entries. No periodic systemd polling is
introduced.
No inherited environment marker, title heuristic or Chrome/PWA special rule is
used. A user override mechanism remains outside this change.

Process and package reads run outside GLib/H1 and painting. Evidence is cached for
an unchanged window identity and one exclusive collector prepares the package index when Applications1 starts, without
holding its bus name: a window that arrives first is `pending` until the index is read. Windows never initiate an index read. The package
monitor schedules the same collector even with zero windows; concurrent arrivals
share that version's preparation, and a version change during a read discards it.
No pacman subprocess is used. Only packages that install
a non-browser launcher are indexed (a few dozen of over a thousand on a desktop,
about 27,000 paths instead of 1.2 million), and one directory monitor on the
database's `local/` invalidates it: an install or upgrade creates a new package
directory there. Pending preparation waits outside actor/H1 while `db.lck`
exists, checking every 100 ms only during that wait, and rejects a read if a
transaction starts or the version changes before it finishes. This avoids freezing
a directory-created-but-files-not-yet-written index. A stale lock delays only
the naming of windows by package; we never remove the lock.
An unreadable entry skips only itself. An unavailable database is attempted once
per version, allowing the remaining resolver tiers to work without per-window retries. Late evidence is accepted
only for the same compositor connection and window identity. Token bindings live
until window close/connection loss; a consumed launch record cannot erase them.
Multiple Wayland windows can reuse a token only on the first presenting client's
connection. A different client cannot inherit identity from that token. The
foreground grant is single-use. X11 startup IDs remain single-use because
Xwayland shares a Wayland connection between independent X11 clients.

Validation must exercise each tier, ambiguity/narrowing, parent cycles, browser
exclusion, inherited markers, expiry/close/epoch boundaries, delayed workers and
the dock/ResolveWindow common result. Removing a tier must break its positive
case. Fixture evidence does not establish installed or physical-session behavior.

Registry refresh (#1127) is independent of window observation. Opening a known app or
receiving H1 does not invalidate the catalogue or artwork. Catalogue/default, artwork and
autostart invalidations are read by one bounded worker; the actor handles H1 meanwhile.
The 100 ms debounce is a pending deadline. Candidates have invalidation generations and
merge only filesystem metadata into the latest actor state, preserving current usage,
launches and window epochs. An unchanged catalogue keeps its identity index. Watch plans
are targeted and reused, including next-component recovery of missing custom roots;
GIO owns standard app/default notices and is rearmed by a query. See the README and
contract section 3 for coverage limits and recovery. This changes registry scheduling,
not the resolver tiers or the dock's separate pending-window safety net.
