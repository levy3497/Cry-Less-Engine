
import ctypes as ct
from ctypes import wintypes as win
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

u = ct.WinDLL("user32", use_last_error=True)
EnumProc = ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
u.EnumWindows.argtypes = [EnumProc, win.LPARAM]
u.GetWindowThreadProcessId.argtypes = [win.HWND, ct.POINTER(win.DWORD)]
u.GetWindowTextLengthW.argtypes = [win.HWND]
u.GetWindowTextW.argtypes = [win.HWND, win.LPWSTR, ct.c_int]
u.GetWindowRect.argtypes = [win.HWND, ct.POINTER(win.RECT)]
u.GetClientRect.argtypes = [win.HWND, ct.POINTER(win.RECT)]
u.ShowWindow.argtypes = [win.HWND, ct.c_int]
u.IsIconic.argtypes = [win.HWND]
u.SetWindowPos.argtypes = [win.HWND, win.HWND, ct.c_int, ct.c_int, ct.c_int, ct.c_int, win.UINT]
u.SetThreadDpiAwarenessContext.argtypes = [ct.c_void_p]
u.SetThreadDpiAwarenessContext.restype = ct.c_void_p
u.SetThreadDpiAwarenessContext(ct.c_void_p(-4))

def find_window(pid):
    handles = []
    @EnumProc
    def inspect(hwnd, unused):
        owner = win.DWORD()
        u.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid and u.GetWindowTextLengthW(hwnd):
            title = ct.create_unicode_buffer(200)
            u.GetWindowTextW(hwnd, title, len(title))
            if "It Was Right There" in title.value:
                handles.append(hwnd)
        return True
    u.EnumWindows(inspect, 0)
    assert len(handles) == 1, handles
    return handles[0]

def dimensions(hwnd, fn):
    rect = win.RECT()
    assert fn(hwnd, ct.byref(rect))
    return rect.right - rect.left, rect.bottom - rect.top

def check_backend(binary, backend):
    with tempfile.TemporaryDirectory(prefix="cryless-resize-e2e-") as tmp:
        dest = Path(tmp) / "captures"
        p = subprocess.Popen([binary, "session", "--project", "examples/projects/minimal",
                              "--captures", str(dest), "--backend", backend],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        request = 0

        def call(op, allow_error=False, **fields):
            nonlocal request
            request += 1
            p.stdin.write(json.dumps(dict(schema=1, request_id=str(request), op=op, **fields)) + "\n")
            p.stdin.flush()
            response = json.loads(p.stdout.readline())
            assert response["request_id"] == str(request)
            if allow_error:
                assert not response["ok"], response
                return response["error"]
            assert response["ok"], response
            return response["data"]

        try:
            level = json.loads(Path("examples/games/it-was-right-there/cena-de-referencia.json").read_text(encoding="utf-8"))["state"]
            project = call("project.open")["project_id"]
            call("scene.create", project_id=project, state=level)
            start = call("run.start", project_id=project, scene_id=level["id"], control="commanded", width=641, height=480)
            assert start["backend"].lower() == backend
            run = {"run_id": start["run_id"]}
            state = call("game.state", **run)
            for direction, steps in [("W",48),("D",48),("W",56),("A",39)]:
                state = call("game.step", direction=direction, steps=steps, round_id=state["round_id"],
                             expected_step=state["step"], **run)
            expected = call("game.state", **run)
            assert expected["step"] == 191 and expected["xz"] == [0.5625,-2.5]

            def shot(expected_size):
                frame = call("run.capture", **run)
                width, height = frame["width"], frame["height"]
                assert (width, height) == expected_size, (frame, expected_size)
                report = call("run.state", **run)
                assert (report["width"], report["height"]) == expected_size
                image = (dest / frame["path"]).read_bytes()
                header = f"P6\n{width} {height}\n255\n".encode()
                assert image.startswith(header) and len(image) == len(header) + width * height * 3
                assert call("game.state", **run) == expected

            hwnd = find_window(p.pid)
            client_w, client_h = dimensions(hwnd, u.GetClientRect)
            outer_w, outer_h = dimensions(hwnd, u.GetWindowRect)
            assert (client_w, client_h) == (641,480)
            shot((641,480))
            assert u.SetWindowPos(hwnd, None, 0, 0, 803 + outer_w - client_w,
                                  521 + outer_h - client_h, 0x0002 | 0x0004 | 0x0010)
            assert dimensions(hwnd,u.GetClientRect) == (803,521)
            shot((803,521))
            u.ShowWindow(hwnd, 6)
            assert u.IsIconic(hwnd)
            before = {item.name for item in dest.iterdir()}
            begin = time.monotonic()
            failed = call("run.capture", allow_error=True, **run)
            assert time.monotonic() - begin < 15
            assert failed["code"] in ("unavailable","capture"), failed
            assert {item.name for item in dest.iterdir()} == before
            assert call("game.state", **run) == expected
            u.ShowWindow(hwnd, 9)
            assert not u.IsIconic(hwnd)
            shot((803,521))
            victory = call("game.step", direction="A", steps=1, round_id=expected["round_id"], expected_step=191, **run)
            assert victory["step"] == 192 and victory["status"] == "vitoria" and victory["xz"] == [0.5,-2.5]
            reset = call("game.reset", round_id=victory["round_id"], expected_step=192, **run)
            assert reset["round_id"] != victory["round_id"] and reset["step"] == 0 and reset["xz"] == [0,3]
            call("run.stop", **run)
            print(f"{backend}: resize, minimize timeout, restore, 191/192 and reset passed", flush=True)
        finally:
            p.stdin.close()
            try:
                p.wait(timeout=15)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()

if __name__ == "__main__":
    import sys
    for backend in sys.argv[2:] or ("vulkan", "dx12"):
        check_backend(os.path.abspath(sys.argv[1]), backend)
