"""Opt-in Linux test. Requires python3-xlib, xvfb and xauth. Run from repo root:
xvfb-run -a python3 -O tools/benchmarks/window-close-x11.py target/debug/cryless
"""
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import time

from Xlib import X, display, protocol


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def log(**fields):
    print(json.dumps(fields), flush=True)


def private_display():
    # Require the Xvfb server and this test to share the xvfb-run parent.
    name = os.environ.get("DISPLAY", "")
    require(re.fullmatch(r":\d+", name), "launch with xvfb-run -a")
    pid = int(Path(f"/tmp/.X{name[1:]}-lock").read_text())
    proc = Path(f"/proc/{pid}")
    args = (proc / "cmdline").read_bytes().decode().split("\0")
    require(Path(args[0]).name == "Xvfb" and args[1] == name and
            (proc / "stat").read_text().split()[3] == str(os.getppid()) and
            "-auth" in args and args[args.index("-auth") + 1] == os.environ["XAUTHORITY"],
            "expected a dedicated authenticated xvfb-run server")
    os.environ.pop("WAYLAND_DISPLAY", None)
    os.environ.pop("WAYLAND_SOCKET", None)
    return display.Display(name)


def timeout(*_):
    raise TimeoutError("session request timed out")


def exercise(p, d):
    seq = 0

    def call(op, error=None, **args):
        nonlocal seq
        seq += 1
        request = dict(schema=1, request_id=str(seq), op=op, **args)
        signal.alarm(15)
        try:
            print(json.dumps(request), file=p.stdin, flush=True)
            reply = json.loads(p.stdout.readline())
        finally:
            signal.alarm(0)
        log(request_id=seq, op=op, ok=reply["ok"], error=reply.get("error"))
        require(reply["request_id"] == str(seq) and reply["ok"] is (error is None), reply)
        if error:
            require(reply["error"]["code"] == error, reply)
        return reply.get("data")

    project = call("project.open")["project_id"]
    state = json.loads(Path("examples/scenes/pair.json").read_text())["state"]
    scene = call("scene.create", project_id=project, state=state)["state"]["id"]

    def start():
        run = call("run.start", project_id=project, scene_id=scene)
        log(start=run)
        return run["run_id"]

    rid = start()
    call("run.state", run_id=rid)
    root = d.screen().root
    atom = d.intern_atom

    def owned(w):
        pid = w.get_full_property(atom("_NET_WM_PID"), X.AnyPropertyType)
        return (pid is not None and list(pid.value) == [p.pid] and
                w.get_attributes().map_state == X.IsViewable)

    window, = [w for w in root.query_tree().children if owned(w)]
    delete = atom("WM_DELETE_WINDOW")
    require(delete in window.get_wm_protocols(), "missing WM_DELETE_WINDOW")
    log(pid=p.pid, xid=window.id, display=d.get_display_name())
    window.send_event(protocol.event.ClientMessage(
        window=window, client_type=atom("WM_PROTOCOLS"),
        data=(32, [delete, X.CurrentTime, 0, 0, 0])))
    d.sync()

    def check(poll=False):
        history = call("diagnostics.list")
        require(history["dropped"] == 0, history)
        events = [e for e in history["events"] if e["op"] == "run" or e["code"] == "interrupted"]
        if poll and not events:
            return False
        require(len(events) == 1, history)
        e = events[0]
        require((e["code"], e["message"], e["request_id"], e["run_id"]) ==
                ("interrupted", "Window closed", None, rid), history)
        log(terminal=e)
        return True

    deadline = time.monotonic() + 5
    while not check(poll=True):
        require(time.monotonic() < deadline, "missing close event")
        time.sleep(.03)
    require(window.id not in [w.id for w in root.query_tree().children], "window remains")
    for op in ("run.state", "run.capture", "run.stop"):
        call(op, "run_not_found", run_id=rid)
    check()
    new = start()
    require(new != rid, "run ID reused")
    call("run.state", "run_not_found", run_id=rid)
    running = call("run.state", run_id=new)
    require(running["run_id"] == new and running["status"] == "running", running)
    stopped = call("run.stop", run_id=new)
    require(stopped["run_id"] == new and stopped["status"] == "stopped", stopped)
    check()


def main():
    binary = Path(sys.argv[1]).resolve()
    log(revision=subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        dirty=bool(subprocess.check_output(["git", "status", "--porcelain"])),
        binary=str(binary), sha256=hashlib.sha256(binary.read_bytes()).hexdigest())
    signal.signal(signal.SIGALRM, timeout)
    d = private_display()
    with tempfile.TemporaryDirectory() as tmp:
        p = subprocess.Popen([binary, "session", "--project", "examples/projects/minimal",
                              "--captures", tmp, "--backend", "vulkan"],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        try:
            exercise(p, d)
            p.stdin.close()
            require(p.wait(timeout=5) == 0, f"engine exit {p.returncode}")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait()
            d.close()
    log(result="PASS", exit_code=p.returncode)


if __name__ == "__main__":
    main()
