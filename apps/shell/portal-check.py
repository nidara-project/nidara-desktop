#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Private Hyalo + portal backends + Rust shell. See apps/shell/PORTALS.md."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from itertools import count
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import time

import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib

RUN = Path(os.environ["NK_HARNESS_RUN"]).resolve()
LOG = Path(os.environ["NK_HARNESS_LOG"]).resolve()
REPO = Path(__file__).resolve().parents[2]
RUNTIME = RUN / "runtime"
if (Path(os.environ["XDG_RUNTIME_DIR"]).resolve() != RUNTIME
        or Path(os.environ["XDG_CONFIG_HOME"]).resolve() != RUN / "config"
        or Path(os.environ["XDG_DATA_HOME"]).resolve() != RUN / "data"
        or os.environ["GSETTINGS_BACKEND"] != "keyfile"
        or not os.environ["DBUS_SESSION_BUS_ADDRESS"].startswith(f"unix:path={RUNTIME}/")
        or (RUNTIME / os.environ["WAYLAND_DISPLAY"]).resolve().parent != RUNTIME
        or Path(os.environ["HYALO_SOCKET"]).resolve().parent != RUNTIME
        or Path(os.environ["HYALO_CONTROL"]).resolve() != RUN / "control"
        or os.environ.get("WAYLAND_SOCKET")):
    raise RuntimeError("only run under the private Kit harness")

# The Kit normally supplies a Settings-only mock. Start another private
# session bus to exercise the real desktop portal without displacing it.
if len(sys.argv) == 1:
    env = dict(os.environ, XDG_CURRENT_DESKTOP="Nidara", XDG_SESSION_TYPE="wayland",
               HOME=str(RUN), PIPEWIRE_RUNTIME_DIR=str(RUNTIME), GIO_USE_VFS="local",
               DBUS_SYSTEM_BUS_ADDRESS=f"unix:path={RUNTIME}/no-system-bus")
    for key in ("AT_SPI_BUS_ADDRESS", "PIPEWIRE_REMOTE", "PIPEWIRE_CORE", "DISPLAY"):
        env.pop(key, None)
    env.pop("DBUS_SESSION_BUS_ADDRESS")
    raise SystemExit(subprocess.call(["dbus-run-session", "--config-file", str(RUN / "bus.conf"),
                                     "--", sys.executable, __file__, "--private-bus"], env=env))
if sys.argv[1:] != ["--private-bus"]:
    raise SystemExit("unexpected argument")

DESKTOP = "org.freedesktop.portal.Desktop"
PORTAL = "/org/freedesktop/portal/desktop"
NIDARA = "org.freedesktop.impl.portal.desktop.nidara"
WLR = "org.freedesktop.impl.portal.desktop.wlr"
SHELL = "org.nidara.Shell"
SAMPLE = "Portal sample (draft)"
BUS = Gio.bus_get_sync(Gio.BusType.SESSION, None)
STATE = Atspi.StateType
ROLE = Atspi.Role
language = "es" if os.environ.get("LANG", "").startswith("es") else "en"
texts = json.loads((Path(os.environ["NK_SETTINGS_DATA"]) / "i18n" / f"{language}.json").read_text())
SHARE = texts["share.share"]


def call(dest, path, interface, method, args=None, client=BUS):
    flags = Gio.DBusCallFlags.NONE if dest == "org.a11y.Bus" else Gio.DBusCallFlags.NO_AUTO_START
    return client.call_sync(dest, path, interface, method, args, None, flags, 20000, None).unpack()


def owned(name):
    return call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                "NameHasOwner", GLib.Variant("(s)", (name,)))[0]


def windows():
    data = subprocess.check_output([os.environ["HYALO_BIN"], "msg", "windows"], timeout=8)
    return json.loads(data)["ok"]["windows"]


def prompts():
    return [w for w in windows() if w["app_id"] == "nidara-session-prompt"]


def wait(label, check, pending=None):
    end = time.monotonic() + 10
    while time.monotonic() < end:
        if isinstance(pending, str) and pending in replies:
            raise AssertionError(f"{label}: answered early {replies[pending]}")
        if pending and not isinstance(pending, str) and pending.done():
            raise AssertionError(f"{label}: answered early {pending.result()}")
        while GLib.MainContext.default().pending():
            GLib.MainContext.default().iteration(False)
        try:
            value = check()
            if value:
                return value
        except GLib.Error:  # an AT-SPI node retired during a rebuild
            pass
        time.sleep(.045)
    raise AssertionError(f"{label}: {[(w['app_id'], w['title']) for w in windows()]}")


def children(node):
    node.clear_cache()
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield child


def walk(node):
    yield node
    for child in children(node):
        yield from walk(child)


def dialog():
    for app in children(Atspi.get_desktop(0)):
        app.set_cache_mask(Atspi.Cache.NONE)
        if app.get_process_id() == shell.pid:
            for node in children(app):
                if node.get_role() == ROLE.DIALOG:
                    return node
    return None


def state(node, key):
    node.clear_cache()
    return node.get_state_set().contains(key)


def find(role, name=None):
    root = dialog()
    if root:
        return next((n for n in walk(root) if n.get_role() == role
                     and (name is None or n.get_name() == name)), None)


def mapped(pending):
    def ready():
        found = prompts()
        assert len(found) <= 1, found
        return found and found[0]["focused"] and dialog()
    root = wait("focused portal dialog", ready, pending)
    assert state(root, STATE.MODAL)
    return root


def closed():
    wait("retired portal dialog", lambda: not prompts() and not dialog())


def key(code):
    control.write(f"key {code}\n")


def click(node):
    x, y = prompts()[0]["x"], prompts()[0]["y"]
    r = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    assert r.width > 0 and r.height > 0
    x, y = x + r.x + r.width // 2, y + r.y + r.height // 2
    control.write(f"move {x} {y}\nmove {x + 1} {y}\n")
    time.sleep(.1)
    control.write(f"click {x} {y}\n")


def start(name, argv, **kwargs):
    log = stack.enter_context((LOG / f"{name}.log").open("w"))
    process = subprocess.Popen(argv, stdout=log, stderr=log, **kwargs)

    def stop():
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=5)

    stack.callback(stop)
    return process


def access(case):
    handle = f"{PORTAL}/request/1_2/{case}"
    options = {
        "choices": GLib.Variant("a(ssa(ss)s)", [("remember", "Remember", [], "true"),
                                                 ("quality", "Quality", [("hi", "High")], "hi")]),
        "deny_label": GLib.Variant("s", "Refuse"),
        "grant_label": GLib.Variant("s", "Allow once"),
    }
    if case == "localized":
        options = {}
    args = GLib.Variant("(osssssa{sv})", (handle, "org.example.Camera", "", "Use the camera?",
                                          "Test app", "Video call", options))
    return handle, workers.submit(call, NIDARA, PORTAL, "org.freedesktop.impl.portal.Access",
                                  "AccessDialog", args)


def consent():
    _, answer = access("allow")
    root = mapped(answer)
    print("Consent", [(n.get_role_name(), n.get_name()) for n in walk(root)], flush=True)
    box = find(ROLE.CHECK_BOX, "Remember")
    assert box and state(box, STATE.CHECKED)
    assert not find(ROLE.CHECK_BOX, "Quality")
    key(57)  # Space toggles the first check box.
    wait("choice toggled", lambda: (n := find(ROLE.CHECK_BOX, "Remember")) and
         not state(n, STATE.CHECKED), answer)
    click(find(ROLE.PUSH_BUTTON, "Allow once"))
    code, results = answer.result(timeout=6)
    assert code == 0 and dict(results["choices"]) == {"remember": "false", "quality": "hi"}
    closed()
    print("PASS AccessDialog via nidara-portal, labels, choices, allow", flush=True)

    _, answer = access("localized")
    mapped(answer)
    assert find(ROLE.PUSH_BUTTON, texts["consent.allow"])
    click(find(ROLE.PUSH_BUTTON, texts["consent.deny"]))
    assert answer.result(timeout=6)[0] == 1
    closed()
    print("PASS localized consent", language, flush=True)

    for case in ("deny", "escape", "withdraw", "lock"):
        handle, answer = access(case)
        mapped(answer)
        if case == "deny":
            click(find(ROLE.PUSH_BUTTON, "Refuse"))
        elif case == "escape":
            key(1)
        elif case == "withdraw":
            call(NIDARA, handle, "org.freedesktop.impl.portal.Request", "Close")
        else:
            shell.stdin.write("lock\n")
            shell.stdin.flush()
        code, _ = answer.result(timeout=6)
        assert code == (1 if case in ("deny", "escape") else 2), (case, code)
        closed()
        print("PASS AccessDialog", case, code, flush=True)
    _, answer = access("locked")
    assert answer.result(timeout=5)[0] == 2 and not prompts()
    shell.stdin.write("unlock\n")
    shell.stdin.flush()
    wait("unlock", lambda: "processed unlock" in (LOG / "shell.log").read_text())


def start_portals():
    start("pipewire", ["pipewire"])
    wait("private PipeWire", lambda: (RUNTIME / "pipewire-0").is_socket())
    config = RUN / "xdpw.conf"
    source = (REPO / "config/portal/xdpw-nidara.conf").read_text()
    helper = shlex.quote(str(REPO / "bin/nidara-share-chooser"))
    command = f"gjs -m {helper}"
    if os.environ.get("NK_PORTAL_WITHDRAW") == "chooser":
        # Give only this disposable chooser a short lifetime.
        command = f"exec timeout 5s {command}"
    config.write_text(source.replace("/usr/bin/nidara-share-chooser", command))
    backend = start("xdpw", ["/usr/lib/xdg-desktop-portal-wlr", "-c", str(config), "-l", "DEBUG"])
    wait("xdpw", lambda: owned(WLR))
    start("portal", ["gjs", "-m", REPO / "bin/nidara-portal"])
    wait("nidara-portal", lambda: owned(NIDARA))
    directory = RUN / "portals"
    directory.mkdir()
    for name in ("nidara.portal", "nidara-portals.conf"):
        (directory / name).write_bytes((REPO / "config/portal" / name).read_bytes())
    (directory / "wlr.portal").write_bytes(Path("/usr/share/xdg-desktop-portal/portals/wlr.portal").read_bytes())
    start("frontend", ["/usr/lib/xdg-desktop-portal", "-v"],
          env=dict(os.environ, XDG_DESKTOP_PORTAL_DIR=str(directory)))
    wait("desktop portal", lambda: owned(DESKTOP))
    return backend


# Subscribe before sending the request, including for immediate denials.
replies = {}
tokens = count()


def response(_conn, _sender, path, _interface, _member, parameters):
    replies[path] = parameters.unpack()


def subscribe(client):
    client.signal_subscribe(DESKTOP, "org.freedesktop.portal.Request", "Response", None,
                            None, Gio.DBusSignalFlags.NONE, response)


def separate_client():
    flags = (Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT |
             Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION)
    client = Gio.DBusConnection.new_for_address_sync(os.environ["DBUS_SESSION_BUS_ADDRESS"],
                                                     flags, None, None)
    subscribe(client)
    return client


def request(method, signature, args, interface="ScreenCast", client=BUS):
    args[-1]["handle_token"] = GLib.Variant("s", f"test{next(tokens)}")
    (path,) = call(DESKTOP, PORTAL, f"org.freedesktop.portal.{interface}",
                   method, GLib.Variant(signature, args), client)
    return path


def result(path):
    return wait(f"response to {path}", lambda: replies.pop(path, None))


def camera():
    # The portal can remember a refusal for the whole application. Each
    # scenario gets its own fresh harness bus, data and PermissionStore.
    case = os.environ.get("NK_PORTAL_CAMERA", "deny")
    client = separate_client() if case == "gone" else BUS
    path = request("AccessCamera", "(a{sv})", ({},), "Camera", client)
    mapped(path)
    if case == "gone":
        client.close_sync(None)
    elif case == "close":
        call(DESKTOP, path, "org.freedesktop.portal.Request", "Close")
    elif case == "allow":
        # PermissionStore and the bus are private. Never open a remote.
        click(find(ROLE.PUSH_BUTTON, texts["consent.allow"]))
        assert result(path)[0] == 0
    elif case == "deny":
        key(1)
        assert result(path)[0] == 1
    else:
        raise ValueError(case)
    closed()
    print("PASS Camera.AccessCamera", case, flush=True)


def screencast(case, kinds, client=BUS):
    options = {"session_handle_token": GLib.Variant("s", case)}
    code, results = result(request("CreateSession", "(a{sv})", (options,), client=client))
    assert code == 0, (code, results)
    session = results["session_handle"]
    args = (session, {"types": GLib.Variant("u", kinds)})
    return session, request("SelectSources", "(oa{sv})", args, client=client)


def start_stream(session, source_type):
    code, results = result(request("Start", "(osa{sv})", (session, "", {})))
    assert code == 0 and len(results["streams"]) == 1, (code, results)
    node, stream = results["streams"][0]
    assert node > 0 and stream["source_type"] == source_type, (node, stream)
    call(DESKTOP, session, "org.freedesktop.portal.Session", "Close")
    print("PASS private PipeWire stream", source_type, node, flush=True)


def withdraw(target):
    # A separate regression probe. Only this test deliberately confirms
    # after withdrawal, and only on the private, synthetic output.
    assert target in ("request", "session", "chooser", "app", "backend")
    client = separate_client() if target == "app" else BUS
    session, answer = screencast("withdraw", 1, client)
    mapped(answer)
    if target == "backend":
        xdpw.terminate()
        xdpw.wait(timeout=5)
        closed()
        print("PASS SelectSources backend disconnected", flush=True)
        return
    if target == "app":
        client.close_sync(None)
        closed()
        assert shell.poll() is None and xdpw.poll() is None
        print("PASS SelectSources app disconnected", flush=True)
        return
    if target == "chooser":
        assert result(answer)[0] == 1
        closed()
        print("PASS SelectSources chooser disconnected", flush=True)
        return
    path, interface = ((answer, "Request") if target == "request" else (session, "Session"))
    close = workers.submit(call, DESKTOP, path, f"org.freedesktop.portal.{interface}", "Close")
    deadline = time.monotonic() + 2
    while time.monotonic() < deadline and prompts():
        time.sleep(.05)
    stale = bool(prompts())
    if stale:
        print(f"Picker still open two seconds after {interface}.Close", flush=True)
        key(28)
        wait("late mark", lambda: state(find(ROLE.PUSH_BUTTON, SHARE), STATE.ENABLED))
        click(find(ROLE.PUSH_BUTTON, SHARE))
    closed()
    try:
        close.result(timeout=6)
        error = None
    except GLib.Error as ex:
        error = str(ex)
    print(f"{interface}.Close:", error or "ok", flush=True)
    time.sleep(.2)
    while GLib.MainContext.default().pending():
        GLib.MainContext.default().iteration(False)
    print("SelectSources after withdrawal:", replies.get(answer), flush=True)
    try:
        code, results = result(request("Start", "(osa{sv})", (session, "", {})))
    except GLib.Error as ex:
        # A timeout, backend crash or missing method is not a refusal.
        print("Start after withdrawal:", ex, flush=True)
        assert Gio.DBusError.get_remote_error(ex) == "org.freedesktop.DBus.Error.AccessDenied"
    else:
        print("Start after withdrawal:", code, results, flush=True)
        if code == 0:
            call(DESKTOP, session, "org.freedesktop.portal.Session", "Close")
            raise AssertionError("Start succeeded after withdrawal")
        assert code in (1, 2) and "streams" not in results
    assert not error and not stale, "withdrawal should dismiss the chooser"
    if target == "request":
        assert answer not in replies, "Request.Close must suppress Response"
    else:
        assert answer not in replies or replies[answer][0] != 0
    assert shell.poll() is None and xdpw.poll() is None
    print(f"PASS SelectSources {interface}.Close", flush=True)


def share():
    # llvmpipe can spend the first preview deadline compiling its shaders.
    # This first request must be cancellable even with missing pictures.
    _, answer = screencast("escape", 3)
    mapped(answer)
    key(1)
    assert result(answer)[0] == 1
    closed()
    print("PASS SelectSources escape", flush=True)

    # Hyalo keeps the old window's closing picture for 400 ms even
    # after it leaves the window list. The pixel check needs the plain
    # sample underneath, not a frame halfway through that fade.
    time.sleep(.5)
    before = len((LOG / "shell.log").read_text())
    session, answer = screencast("window", 3)
    root = mapped(answer)
    assert root.get_name() == texts["share.title"]
    assert find(ROLE.LIST_BOX, texts["share.screens"]) and find(ROLE.LIST_BOX, texts["share.windows"])
    assert find(ROLE.PUSH_BUTTON, texts["share.cancel"])
    print("PASS localized picker", language, flush=True)
    pictures = (LOG / "shell.log").read_text()[before:]
    coverage = {kind: int(pct) for kind, pct in
                re.findall(r"preview before map: (screen|window) (\d+)% sample", pictures)}
    assert 0 < coverage.get("screen", 0) < 60 < coverage.get("window", 0), coverage
    print("PASS sample pixels in both previews", coverage, flush=True)
    assert not state(find(ROLE.PUSH_BUTTON, SHARE), STATE.ENABLED)
    assert not any(state(n, STATE.SELECTED) for n in walk(root) if n.get_role() == ROLE.LIST_ITEM)
    key(28)
    wait("Enter marks a screen", lambda: state(find(ROLE.PUSH_BUTTON, SHARE), STATE.ENABLED), answer)
    click(find(ROLE.LIST_ITEM, SAMPLE))
    wait("marked window", lambda: state(find(ROLE.LIST_ITEM, SAMPLE), STATE.SELECTED), answer)
    marked = [n.get_name() for n in walk(dialog()) if n.get_role() == ROLE.LIST_ITEM
              and state(n, STATE.SELECTED)]
    assert marked == [SAMPLE], marked
    click(find(ROLE.PUSH_BUTTON, SHARE))
    assert result(answer)[0] == 0
    closed()
    start_stream(session, 2)
    print("PASS SelectSources via xdpw, both previews, exclusive selection, Share", flush=True)

    session, answer = screencast("screen", 1)
    mapped(answer)
    key(57)
    wait("Space marks a screen", lambda: state(find(ROLE.PUSH_BUTTON, SHARE), STATE.ENABLED),
         answer)
    key(15)  # Tab to Cancel, then to Share. A mark alone never answers.
    wait("focus Cancel", lambda: state(find(ROLE.PUSH_BUTTON, texts["share.cancel"]), STATE.FOCUSED),
         answer)
    key(15)
    wait("focus Share", lambda: state(find(ROLE.PUSH_BUTTON, SHARE), STATE.FOCUSED), answer)
    key(28)
    assert result(answer)[0] == 0
    closed()
    start_stream(session, 1)
    print("PASS keyboard selection and confirmation", flush=True)

    _, answer = screencast("lock", 2)
    mapped(answer)
    handle, other = access("queued")
    wait("consent queued behind picker",
         lambda: "org.freedesktop.impl.portal.Request" in
         call(NIDARA, handle, "org.freedesktop.DBus.Introspectable", "Introspect")[0], other)
    assert len(prompts()) == 1 and not other.done()
    shell.stdin.write("lock\n")
    shell.stdin.flush()
    assert result(answer)[0] == 1
    closed()
    assert other.result(timeout=6)[0] == 2
    print("PASS SelectSources lock and queued consent", flush=True)


with ThreadPoolExecutor(max_workers=2) as workers, ExitStack() as stack:
    control = stack.enter_context(open(os.environ["HYALO_CONTROL"], "w", buffering=1))
    os.environ["AT_SPI_BUS_ADDRESS"] = call("org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus",
                                             "GetAddress")[0]
    registry = next(p for p in (Path("/usr/lib/at-spi2-registryd"),
                                Path("/usr/libexec/at-spi2-registryd")) if p.exists())
    start("registry", [registry])
    call("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set",
         GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", True))))
    shell = start("shell", [os.environ["NK_HARNESS_BIN"], "--ignored", "--exact",
                            "portal::headless::shell", "--nocapture"], stdin=subprocess.PIPE, text=True)
    wait("shell", lambda: owned(SHELL) and any(w["title"] == SAMPLE for w in windows()))
    xdpw = start_portals()
    subscribe(BUS)
    if target := os.environ.get("NK_PORTAL_WITHDRAW"):
        withdraw(target)
        sys.exit(0)
    consent()
    share()
    shell.stdin.write("unlock\n")
    shell.stdin.flush()
    wait("unlock for camera", lambda: (LOG / "shell.log").read_text().count("processed unlock") == 2)
    camera()
    _, pending = access("exit")
    mapped(pending)
    shell.stdin.write("stop\n")
    shell.stdin.flush()
    assert shell.wait(timeout=5) == 0
    assert pending.result(timeout=6)[0] == 2
    print("PASS shell exit denies pending AccessDialog", flush=True)
