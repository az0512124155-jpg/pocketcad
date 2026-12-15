"""End-to-end checks on a disposable Android 15 emulator in Actions.

The Android view tree exposes a single drawing surface for the Rust interface.
The target rectangles below are a snapshot of the egui widget registry at the
default tablet layout (1280 x 800 points, 2 px/pt), relative to android:id/content.
Observe view changes in the canvas, not in the status bar or under the pointer.
"""

import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import time
from xml.etree import ElementTree


APP = "app.pocketcad.native.v61"
OUTPUT = Path("tablet-checks")
TARGETS = {
    "home:sample:0": (576, 705, 1192, 1041),
    "bar:home": (223, 4, 311, 92),
    "bar:action:0": (425, 4, 513, 92),
    "axis_view:-Y": (2390, 559, 2392, 561),
    "axis_view:arrow:+Z": (2425, 454, 2427, 456),
    "axis_view:home": (2324, 438, 2326, 440),
    "ribbon:labels": (2264, 118, 2442, 206),
    "ribbon:view.ribbon_tabs_only": (2450, 118, 2538, 206),
    "home:layout": (2341, 492, 2480, 580),
    "home:saved_files": (20, 616, 476, 704),
}


def adb(*args, timeout=90):
    return subprocess.check_output(["adb", "-s", "emulator-5554", *args], timeout=timeout)


def shell(*args):
    return adb("shell", *args).decode("utf8", errors="replace").strip()


def tree():
    for _ in range(4):
        data = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        end = data.find(b"</hierarchy>")
        if end >= 0:
            root = ElementTree.fromstring(data[:end + len(b"</hierarchy>")])
            nodes = [n for n in root.iter("node") if n.get("package") == APP]
            if nodes:
                return nodes
        time.sleep(1)
    raise RuntimeError("PocketCAD has no active Android UI")


def bounds(node):
    return tuple(map(int, re.findall(r"-?\d+", node.get("bounds"))))


def tap(name):
    nodes = tree()
    if name in TARGETS:
        surface = next(n for n in nodes if n.get("resource-id") == "android:id/content")
        x, y, r, b = bounds(surface)
        if r - x != 2560 or b - y < 1350:
            raise RuntimeError(f"Unexpected tablet bounds {bounds(surface)}")
        left, top, right, bottom = TARGETS[name]
        point = x + (left + right) // 2, y + (top + bottom) // 2
    else:
        matches = [n for n in nodes if n.get("resource-id") == name and n.get("enabled") == "true"]
        if len(matches) != 1:
            raise RuntimeError(f"Expected one active Android control for {name}")
        x, y, r, b = bounds(matches[0])
        point = (x + r) // 2, (y + b) // 2
    print("Tap", name, point)
    shell("input", "tap", *map(str, point))
    time.sleep(2)


def screen(name, pid, dimensions=(2560, 1600)):
    if shell("pidof", APP) != pid or not any(APP in s and "mCurrentFocus=" in s for s in shell("dumpsys", "window").splitlines()):
        raise RuntimeError(f"PocketCAD left the foreground at {name}")
    png = adb("exec-out", "screencap", "-p")
    if png[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack_from(">II", png, 16) != dimensions:
        raise RuntimeError(f"Wrong surface dimensions for {name}")
    (OUTPUT / f"{name}.png").write_bytes(png)
    print("Captured", name, dimensions)


def canvas():
    capture = adb("exec-out", "screencap")
    w, h, fmt = struct.unpack_from("<III", capture)
    start = len(capture) - w * h * 4
    if (w, h) != (2560, 1600) or start not in (12, 16) or fmt not in (1, 2, 5):
        raise RuntimeError(f"Unexpected raw screenshot {w} x {h}, format {fmt}, offset {start}")
    return bytes(capture[start + (y*w+x)*4+1] for y in range(520, 1250, 6) for x in range(450, 2050, 6))


def require_change(first, second, action):
    fraction = sum(abs(a-b) > 24 for a, b in zip(first, second)) / len(first)
    print(action, f"{fraction:.1%} of interior samples changed")
    if fraction < 0.01:
        raise RuntimeError(f"No substantial model change after {action}")


def run(apk):
    adb("wait-for-device", timeout=150)
    for _ in range(120):
        if shell("getprop", "sys.boot_completed") == "1":
            break
        time.sleep(2)
    else:
        raise RuntimeError("Android did not finish booting")
    if shell("getprop", "ro.kernel.qemu") != "1" or shell("pm", "list", "packages", APP):
        raise RuntimeError("A clean emulator is required")
    shell("input", "keyevent", "KEYCODE_WAKEUP")
    shell("wm", "dismiss-keyguard")
    shell("wm", "density", "320")
    shell("wm", "size", "2560x1600")
    print(adb("install", "--no-streaming", apk, timeout=180).decode())
    print(shell("am", "start", "-W", "-n", APP + "/app.pocketcad.nativeapp.PocketActivity"))
    time.sleep(10)
    pid = shell("pidof", APP)
    screen("01-home", pid)
    tap("home:sample:0")
    time.sleep(6)
    screen("02-model", pid)
    original = canvas()
    tap("axis_view:-Y")
    screen("03-front", pid)
    front = canvas()
    tap("axis_view:arrow:+Z")
    screen("04-top", pid)
    top = canvas()
    tap("axis_view:home")
    screen("05-home-view", pid)
    reset = canvas()
    tap("ribbon:labels")
    screen("06-labels", pid)
    tap("ribbon:view.ribbon_tabs_only")
    screen("07-folded", pid)
    tap("ribbon:view.ribbon_tabs_only")
    tap("ribbon:labels")
    tap("bar:action:0")
    screen("08-save", pid)
    if not any(n.get("class") == "android.widget.EditText" for n in tree()):
        raise RuntimeError("Save name editor missing")
    tap("android:id/button1")
    time.sleep(3)
    tap("bar:home")
    screen("09-recent", pid)
    tap("home:layout")
    screen("10-list", pid)
    tap("home:saved_files")
    screen("11-files", pid)
    if not any(".sc\n" in n.get("text", "").lower() for n in tree()):
        raise RuntimeError("The saved design did not appear")
    tap("android:id/button2")
    for name, width, height in [("12-phone", 780, 1688), ("13-portrait", 1600, 2560), ("14-tablet", 2560, 1600)]:
        shell("wm", "size", f"{width}x{height}")
        time.sleep(4)
        screen(name, pid, (width, height))
    require_change(original, front, "Front face")
    require_change(front, top, "Top arrow")
    require_change(top, reset, "Home view")
    if adb("logcat", "-b", "crash", "--pid", pid, "-d").strip():
        raise RuntimeError("A crash was logged during the scenario")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise SystemExit("This test is for the disposable Actions emulator only")
    OUTPUT.mkdir(exist_ok=True)
    try:
        run(sys.argv[1])
    finally:
        log = adb("logcat", "-d", "-s", "PocketCAD:I", "AndroidRuntime:E", "libc:F", timeout=30)
        (OUTPUT / "android.log").write_bytes(log)
