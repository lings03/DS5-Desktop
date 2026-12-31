"""Runs the client on its own Windows desktop, which is never shown and cannot take
the focus, and saves pictures of its windows. For debug builds with DS5_DEMO.

  python tools/offscreen.py target/debug/ds5dongle-desktop.exe <out dir> --env DS5_DEMO=ds-80 DS5_DEMO_PAGE=buttons
      [--name shot] [--at 3000 ...] [--lang ja] [--dark] [--settings {json}] [--size 1120x1600] [--args "..."]
      [--steps "click 1227 568" "ctrl 53" "wait 800" "shot saved"]

--at: when to capture every window, in ms after the start. --size: logical pixels, for this run only.
--steps run afterwards, on the main window, in physical pixels of its client area: click X Y, wheel X Y NOTCHES,
key VK, ctrl VK (hexadecimal), text ABC, wait MS, shot NAME.
"""
import argparse, ctypes as c, ctypes.wintypes as w, json, os, struct, threading, time, zlib

u = c.WinDLL("user32", use_last_error=True); k = c.WinDLL("kernel32", use_last_error=True); g = c.WinDLL("gdi32")
class SI(c.Structure):
    _fields_ = [("cb", w.DWORD), ("r", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR)] + \
        [(n, w.DWORD) for n in ("x", "y", "cx", "cy", "xc", "yc", "fill", "flags")] + \
        [("show", w.WORD), ("r2", w.WORD), ("r3", c.c_void_p), ("i", w.HANDLE), ("o", w.HANDLE), ("e", w.HANDLE)]
class PI(c.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]
u.CreateDesktopW.restype = w.HANDLE
u.CreateDesktopW.argtypes = [w.LPCWSTR, c.c_void_p, c.c_void_p, w.DWORD, w.DWORD, c.c_void_p]
for f in (u.SetThreadDesktop, u.CloseDesktop, k.CloseHandle): f.argtypes = [w.HANDLE]
ENUM = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
u.EnumDesktopWindows.argtypes = [w.HANDLE, ENUM, w.LPARAM]
u.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
u.IsWindowVisible.argtypes = [w.HWND]; u.GetWindowRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
u.GetWindowDC.argtypes = [w.HWND]; u.GetWindowDC.restype = w.HDC; u.ReleaseDC.argtypes = [w.HWND, w.HDC]
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]; u.ClientToScreen.argtypes = [w.HWND, c.POINTER(w.POINT)]
u.PrintWindow.argtypes = [w.HWND, w.HDC, w.UINT]
u.SetWindowPos.argtypes = [w.HWND, w.HWND] + [c.c_int] * 4 + [w.UINT]
u.GetDpiForWindow.argtypes = [w.HWND]
u.SetThreadDpiAwarenessContext.argtypes = [c.c_void_p]
k.TerminateProcess.argtypes = [w.HANDLE, w.UINT]; k.GetExitCodeProcess.argtypes = [w.HANDLE, c.POINTER(w.DWORD)]
for f in (g.CreateCompatibleDC, g.CreateDIBSection, g.SelectObject): f.restype = c.c_void_p
g.CreateCompatibleDC.argtypes = [w.HDC]; g.SelectObject.argtypes = [w.HDC, c.c_void_p]
g.CreateDIBSection.argtypes = [w.HDC, c.c_void_p, w.UINT, c.POINTER(c.c_void_p), w.HANDLE, w.DWORD]
g.DeleteObject.argtypes = [c.c_void_p]; g.DeleteDC.argtypes = [w.HDC]

def png(path, width, height, bgra):
    rows = bytearray()
    for y in range(height):
        line = bgra[y * width * 4:(y + 1) * width * 4]
        rgb = bytearray(width * 3); rgb[0::3], rgb[1::3], rgb[2::3] = line[2::4], line[1::4], line[0::4]
        rows += b"\0" + rgb
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))

def rect(h):
    r = w.RECT(); u.GetWindowRect(h, c.byref(r)); return r.left, r.top, r.right - r.left, r.bottom - r.top

def capture(h, path):
    _, _, width, height = rect(h)
    dc = u.GetWindowDC(h); mem = g.CreateCompatibleDC(dc); bits = c.c_void_p()
    info = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    bitmap = g.CreateDIBSection(mem, info, 0, c.byref(bits), None, 0); old = g.SelectObject(mem, bitmap)
    ok = u.PrintWindow(h, mem, 2); data = c.string_at(bits, width * height * 4)
    g.SelectObject(mem, old); g.DeleteObject(bitmap); g.DeleteDC(mem); u.ReleaseDC(h, dc)
    png(path, width, height, data); return ok and any(data[i] != data[0] for i in range(0, len(data), 997))

def play(main, steps, out):
    low = lambda x, y: (int(y) & 0xFFFF) << 16 | (int(x) & 0xFFFF)
    def post(message, wp=0, lp=0): u.PostMessageW(main, message, wp, lp); time.sleep(0.05)
    def key(vk): post(0x100, vk, 1); post(0x101, vk, 0xC0000001 - (1 << 32))
    for step in steps:
        kind, *v = step.split(" ")
        if kind == "wait": time.sleep(int(v[0]) / 1000)
        elif kind == "click": post(0x200, 0, low(*v)); post(0x201, 1, low(*v)); post(0x202, 0, low(*v))
        elif kind == "wheel":
            at = w.POINT(int(v[0]), int(v[1])); u.ClientToScreen(main, c.byref(at)); notches = int(v[2])
            for _ in range(abs(notches)): post(0x20A, ((120 if notches > 0 else -120) & 0xFFFF) << 16, low(at.x, at.y))
        elif kind == "key": key(int(v[0], 16))
        elif kind == "ctrl":
            # The modifier is read from the key state, which attached threads share.
            u.AttachThreadInput(k.GetCurrentThreadId(), u.GetWindowThreadProcessId(main, None), True)
            state = (c.c_ubyte * 256)(); state[0x11] = 0x80; u.SetKeyboardState(state)
            post(0x100, 0x11, 1); key(int(v[0], 16)); u.SetKeyboardState((c.c_ubyte * 256)()); post(0x101, 0x11, 0xC0000001 - (1 << 32))
        elif kind == "text":
            for character in " ".join(v): post(0x102, ord(character), 1)
        elif kind == "shot":
            path = os.path.join(out, v[0] + ".png"); print(path, "" if capture(main, path) else "BLANK")
        else: raise SystemExit("unknown step " + step)

def work(a):
    u.SetThreadDpiAwarenessContext(-4)
    name = f"ds5-test-{os.getpid()}"; desk = u.CreateDesktopW(name, None, None, 0, 0x10000000, None)
    if not desk or not u.SetThreadDesktop(desk): return print("no desktop", c.get_last_error())
    si = SI(); si.cb = c.sizeof(si); si.desktop = "WinSta0\\" + name; pi = PI()
    command = c.create_unicode_buffer(f'"{a.exe}" {a.args}')
    if not k.CreateProcessW(a.exe, command, None, None, False, 0, None, None, c.byref(si), c.byref(pi)): return print("start failed", c.get_last_error())
    def windows():
        found = []
        def visit(h, _):
            pid = w.DWORD(); u.GetWindowThreadProcessId(h, c.byref(pid))
            if pid.value == pi.pid and u.IsWindowVisible(h) and min(rect(h)[2:]) > 40: found.append(h)
            return True
        u.EnumDesktopWindows(desk, ENUM(visit), 0); return found
    start = time.monotonic(); size = a.size and [int(n) for n in a.size.split("x")]
    for at in sorted(a.at):
        while (time.monotonic() - start) * 1000 < at:
            if size and time.monotonic() - start > 1.2:
                for h in windows():
                    if rect(h)[2] > 800:
                        scale = u.GetDpiForWindow(h) / 96; u.SetWindowPos(h, None, 0, 0, round(size[0] * scale), round(size[1] * scale), 0x14)
                size = None
            time.sleep(0.004)
        shown = windows()
        for i, h in enumerate(shown):
            path = os.path.join(a.out, f"{a.name}-{at}-{i}.png"); drawn = capture(h, path)
            print(path, "%dx%d at %d,%d" % (rect(h)[2:] + rect(h)[:2]), "" if drawn else "BLANK")
        if not shown: print("no window at", at)
    if a.steps:
        main = max(windows(), key=lambda h: rect(h)[2] * rect(h)[3], default=None)
        play(main, a.steps, a.out) if main else print("no window for the steps")
    code = w.DWORD(); k.GetExitCodeProcess(pi.process, c.byref(code))
    if code.value == 259: k.TerminateProcess(pi.process, 0)
    else: print("exited with", code.value)
    k.CloseHandle(pi.process); k.CloseHandle(pi.thread); u.CloseDesktop(desk)

p = argparse.ArgumentParser(); p.add_argument("exe"); p.add_argument("out"); p.add_argument("--name", default="shot")
p.add_argument("--at", type=int, nargs="+", default=[3500]); p.add_argument("--args", default=""); p.add_argument("--env", nargs="*", default=[])
p.add_argument("--size"); p.add_argument("--steps", nargs="+", default=[]); p.add_argument("--dark", action="store_true"); p.add_argument("--lang"); p.add_argument("--settings"); a = p.parse_args()
a.exe = os.path.abspath(a.exe); a.out = os.path.abspath(a.out); os.makedirs(a.out, exist_ok=True)
for entry in a.env: key, value = entry.split("=", 1); os.environ[key] = value
settings = {}
if a.dark: settings["theme"] = "dark"
if a.lang: settings["language"] = a.lang
if a.settings: settings.update(json.loads(a.settings))
if settings: os.environ["DS5_DEMO_SETTINGS"] = json.dumps(settings)
t = threading.Thread(target=work, args=(a,)); t.start(); t.join()
