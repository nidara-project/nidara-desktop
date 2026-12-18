# SPDX-License-Identifier: LGPL-3.0-or-later
"""Private close tests. Give check-headless.sh the nk-view --lib test executable
as NK_HARNESS_BIN and ../../toolkit/harness/close-check.py as NK_HARNESS_CHECK.
"""
import json
import os
from pathlib import Path
import socket
import subprocess
import time
from gi.repository import Gio, GLib

runtime = Path(os.environ["XDG_RUNTIME_DIR"]).resolve()
display = (runtime / os.environ["WAYLAND_DISPLAY"]).resolve()
if (runtime != Path(os.environ["NK_HARNESS_RUN"]).resolve() / "runtime"
        or os.environ["GSETTINGS_BACKEND"] != "keyfile"
        or Path(os.environ["XDG_CONFIG_HOME"]).resolve() != runtime.parent / "config"
        or display.parent != runtime or Path(os.environ["HYALO_SOCKET"]).resolve().parent != runtime):
    raise RuntimeError("only run under the private Kit harness")


def ipc(*args):
    out = subprocess.check_output([os.environ["HYALO_BIN"], "msg", *args], timeout=12)
    return json.loads(out)["ok"]


def run(case, control):
    log = Path(os.environ["NK_HARNESS_LOG"]) / (case + ".log")
    with socket.socket(socket.AF_UNIX) as link, log.open("w") as out:
        # Keep a duplicate of just this client's socket to simulate transport loss.
        link.connect(str(display))
        env = dict(os.environ, WAYLAND_SOCKET=str(link.fileno()), NK_CLOSE_CASE=case)
        command = [os.environ["NK_HARNESS_BIN"], "--ignored", "--exact",
                   "window::tests::close::toplevel_close", "--nocapture"]
        app = subprocess.Popen(command, env=env, pass_fds=(link.fileno(),),
                               stdout=out, stderr=out)

        def windows():
            return [w for w in ipc("windows")["windows"]
                    if w["pid"] == os.getpid() and w["app_id"] == "nk-close-test"]

        def wait(predicate, label):
            until = time.monotonic() + 8
            while app.poll() is None and time.monotonic() < until:
                if predicate():
                    return
                time.sleep(.035)
            raise AssertionError(f"{case}: {label}\n{log.read_text()[-1500:]}")

        def close(window):
            assert window in [w["id"] for w in windows()]
            ipc("do", "close-window", str(window))

        try:
            wait(lambda: len(current := windows()) == 1 and current[0]["focused"], "toplevel did not map")
            parent = windows()[0]["id"]
            if case == "auxiliary":
                # The child connects directly, so its peer PID is the test binary's.
                control.write("key 15\nkey 28\n")
                wait(lambda: any(w["pid"] == app.pid and w["parent"] == parent
                                 and w["title"] == "Inspector" and w["focused"]
                                 for w in ipc("windows")["windows"]), "auxiliary did not map")
                close(parent)
                assert app.wait(timeout=8) == 0 and "AUXILIARY_ENDED" in log.read_text(), log.read_text()
                print("PASS auxiliary: owner teardown ends the child loop", flush=True)
                return
            if case == "standalone":
                close(parent)
                wait(lambda: "CHILD_CANCEL 1" in log.read_text(), "dialog must be able to refuse")
                close(parent)
                assert app.wait(timeout=8) == 0 and "CHILD_CANCEL 2" in log.read_text(), log.read_text()
                print("PASS standalone: refuse the first close, accept the second", flush=True)
                return
            if case == "model":
                control.write("key 15\nkey 30\n")  # Tab, A
                wait(lambda: "EDIT a" in log.read_text(), "edit draft")
                control.write("key 1\n")  # Escape
                wait(lambda: "ASK a" in log.read_text(), "Escape should ask")
                close(parent)
                control.write("key 1\nkey 28\n")  # repeat Escape, Enter to cancel
                wait(lambda: "KEEP a" in log.read_text(), "cancel and preserve draft")
                assert log.read_text().count("ASK a") == 1
                control.write("key 48\n")  # B
                wait(lambda: "EDIT ab" in log.read_text(), "continue editing")
                close(parent)
                assert app.wait(timeout=8) == 0 and "ACCEPT ab" in log.read_text(), log.read_text()
                print("PASS model: edit, Escape, repeat close, cancel, edit and accept", flush=True)
                return
            if case == "independent":
                control.write("key 28\n")  # open an unrelated modal before the first close
            else:
                close(parent)
            wait(lambda: len(windows()) == 2, "question did not open")
            child = next(w["id"] for w in windows() if w["parent"] == parent)
            if case == "loss":
                link.shutdown(socket.SHUT_RDWR)
            elif case == "final":
                close(child)
            else:
                if case == "repeat":
                    close(parent)
                    close(parent)
                close(parent if case == "independent" else child)
                wait(lambda: "CHILD_CANCEL 1" in log.read_text(), "child must be able to refuse")
                if case == "independent":
                    close(parent)
                close(child)
                wait(lambda: "PARENT_CANCEL" in log.read_text() and len(windows()) == 1,
                     "only the child should close")
                assert log.read_text().count("PARENT_ASK") == 1
                if case == "independent":
                    events = log.read_text()
                    assert events.index("CHILD_DONE") < events.index("PARENT_ASK")
                close(parent)
            assert app.wait(timeout=8) == 0, log.read_text()
            if case == "loss":
                assert "SHARED_LOSS" in log.read_text() and "PARENT_CANCEL" not in log.read_text()
            elif case == "final":
                assert "PARENT_FINAL" in log.read_text()
            else:
                assert "PARENT_ACCEPT" in log.read_text()
            print("PASS", case, flush=True)
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=5)


with open(os.environ["HYALO_CONTROL"], "w", buffering=1) as control:
    # Only the disposable harness keyfile, as for the other private Kit checks.
    subprocess.run(["gsettings", "set", "org.nidara.ai", "allow-computer-control", "true"],
                   check=True, timeout=5)
    session = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    os.environ["AT_SPI_BUS_ADDRESS"] = session.call_sync(
        "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", None,
        GLib.VariantType.new("(s)"), Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
    registry = next(p for p in (Path("/usr/lib/at-spi2-registryd"),
                                Path("/usr/libexec/at-spi2-registryd")) if p.exists())
    reader = subprocess.Popen([registry])
    try:
        for scenario in ("child", "repeat", "independent", "final", "loss", "standalone", "model", "auxiliary"):
            run(scenario, control)
    finally:
        reader.terminate()
        reader.wait(timeout=5)
