"""End-to-end checks on a disposable Android 15 emulator in Actions.

The Android view tree exposes a single drawing surface for the Rust interface.
The target rectangles below are a snapshot of the egui widget registry at the
default tablet layout (1280 x 800 points, 2 px/pt), relative to android:id/content.
Observe view changes in the canvas, not in the status bar or under the pointer.
"""

import hashlib
import io
import json
import os
from pathlib import Path
import re
import shlex
import struct
import subprocess
import sys
import time
from xml.etree import ElementTree
from zipfile import ZipFile, is_zipfile


APP = "app.pocketcad.native.v61"
OUTPUT = Path("tablet-checks")
LOCAL = "/sdcard/Android/data/" + APP + "/files/PocketCAD/"
PUBLIC = "/sdcard/Download/PocketCAD/"
TARGETS = {
    "home:sample:0": (576, 705, 1192, 1041),
    "bar:home": (223, 4, 311, 92),
    "bar:action:0": (425, 4, 513, 92),
    "bar:search": (2078, 4, 2360, 92),
    "palette:editor": (840, 112, 1688, 208),
    "palette:clear": (1708, 116, 1796, 204),
    # Negative ordinates are measured up from the bottom of the content.
    "nav:slot:display": (1485, -204, 1589, -116),
    "view:compass_toggle": (1499, 102, 2118, 190),
    "view:standard_views": (1499, 190, 2118, 278),
    "view:standard:front": (2150, 190, 2530, 278),
    "axis_view:-Y": (2390, 559, 2392, 561),
    "axis_view:arrow:+Z": (2425, 454, 2427, 456),
    "axis_view:home": (2324, 438, 2326, 440),
    "ribbon:labels": (2264, 118, 2442, 206),
    "ribbon:view.ribbon_tabs_only": (2450, 118, 2538, 206),
    "home:layout": (2341, 492, 2480, 580),
    "home:saved_files": (20, 616, 476, 704),
    "home:open_tile": (1220, 268, 1836, 436),
    "home:recent:0:more": (2376, 1018, 2464, 1106),
    "menu:copy_saved": (2166, 1120, 2546, 1208),
    "home:save_as": (20, 938, 476, 1026),
    "home:export": (20, 1030, 476, 1118),
    "home:export:step": (576, 337, 1192, 505),
    "home:export:mesh": (1220, 337, 1836, 505),
    # 390 x 844 points at the same density, with the rail folded.
    "home:files": (373, 868, 593, 956),
}


def adb(*args, timeout=90):
    return subprocess.check_output(["adb", "-s", "emulator-5554", *args], timeout=timeout)


def shell(*args):
    return adb("shell", *args).decode("utf8", errors="replace").strip()


def tree(system=False):
    for _ in range(4):
        data = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        start = data.find(b"<hierarchy")
        end = data.find(b"</hierarchy>")
        if 0 <= start < end:
            root = ElementTree.fromstring(data[start:end + len(b"</hierarchy>")])
            if system:
                nodes = [n for n in root.iter("node") if n.get("package", "").endswith((".documentsui", ".providers.downloads.ui"))]
            else:
                nodes = [n for n in root.iter("node") if n.get("package") == APP]
            if nodes:
                return nodes
        time.sleep(1)
    raise RuntimeError("The system file browser did not open" if system else "PocketCAD has no active Android UI")


def bounds(node):
    return tuple(map(int, re.findall(r"-?\d+", node.get("bounds"))))


def native_control(name):
    def matches(node):
        if node.get("enabled") != "true":
            return False
        text = node.get("text", "")
        if name.startswith("text:"):
            return text.casefold() == name[5:].casefold()
        if name.endswith((".sc", ".step", ".stl")):
            return text.splitlines()[:1] == [name]
        if name.startswith("id:"):
            return node.get("resource-id", "").endswith(":id/" + name[3:])
        return node.get("resource-id") == name

    # Rendering and a save worker both share the emulator CPUs. Wait for the
    # actual native dialog rather than guessing when a write will finish.
    for _ in range(10):
        current = tree()
        nodes = [node for node in current if matches(node)]
        if len(nodes) == 1:
            return nodes[0]
        if nodes:
            raise RuntimeError(f"Ambiguous control {name}")
        time.sleep(1)
    (OUTPUT / "missing-control.png").write_bytes(adb("exec-out", "screencap", "-p"))
    print("Visible controls", [(n.get("class"), n.get("resource-id"), n.get("text", "")[:90]) for n in current][:30])
    raise RuntimeError(f"Missing active control {name}")


def tap(name):
    if name in TARGETS:
        surface = next(n for n in tree() if n.get("resource-id") == "android:id/content")
        x, y, r, b = bounds(surface)
        min_height = 620 if name.startswith("palette:") else 1350
        width = 780 if name == "home:files" else 2560
        if r - x != width or b - y < min_height:
            raise RuntimeError(f"Unexpected tablet bounds {bounds(surface)}")
        left, top, right, bottom = TARGETS[name]
        point = x + (left + right) // 2, (y if top >= 0 else b) + (top + bottom) // 2
    else:
        x, y, r, b = bounds(native_control(name))
        point = (x + r) // 2, (y + b) // 2
    print("Tap", name, point)
    if name in ("home:files", "ribbon:labels"):
        # A short stationary touch instead of back-to-back events with the same timestamp.
        shell("input", "swipe", *map(str, point + point), "105")
    else:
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


def pixels(width, height):
    capture = adb("exec-out", "screencap")
    w, h, fmt = struct.unpack_from("<III", capture)
    start = len(capture) - w * h * 4
    if (w, h) != (width, height) or start not in (12, 16) or fmt not in (1, 2, 5):
        raise RuntimeError(f"Unexpected raw screenshot {w} x {h}, format {fmt}, offset {start}")
    return memoryview(capture)[start:]


def canvas(region=(450, 520, 2050, 1250)):
    image = pixels(2560, 1600)
    left, top, right, bottom = region
    return bytes(image[(y*2560+x)*4+1] for y in range(top, bottom, 6) for x in range(left, right, 6))


def wait_for_model():
    # On SwiftShader the first model frame can precede both the fitted camera
    # and the end of the loading overlay by several seconds.
    last = None
    stable = 0
    for _ in range(24):
        time.sleep(2)
        frame = canvas()
        if last and sum(v < 188 for v in frame) > 1300 and sum(abs(a-b) > 9 for a, b in zip(last, frame)) < 40:
            stable += 1
            if stable == 3:
                return
        else:
            stable = 0
        last = frame
    raise RuntimeError("The model did not settle on screen")


def check_phone_fit():
    # The grey plate must be present and clear of both phone edges.
    image = pixels(780, 1688)
    def body_at(x):
        return sum(image[(y*780+x)*4+1] < 188 for y in range(640, 1390))
    sides = [body_at(x) for x in (4, 775)]
    middle = body_at(390)
    print("Plate pixels at sides and centre", sides, middle)
    if max(sides) >= 20 or middle < 35:
        raise RuntimeError("The fitted design is clipped or missing on the phone")


def require_change(first, second, action, changed=True):
    fraction = sum(abs(a-b) > 24 for a, b in zip(first, second)) / len(first)
    print(action, f"{fraction:.1%} of interior samples changed")
    if changed != (fraction >= 0.01):
        raise RuntimeError(f"Unexpected visual delta after {action}")


def standard_views(pid, reset, front):
    corner = (2290, 440, 2550, 724)
    shown = canvas(corner)
    tap("nav:slot:display")
    screen("05a-display", pid)
    tap("view:compass_toggle")
    screen("05b-hidden", pid)
    require_change(shown, canvas(corner), "Hide cube")
    require_change(reset, canvas(), "Hide cube keeps model", False)
    tap("nav:slot:display")
    tap("view:standard_views")
    screen("05c-directions", pid)
    tap("view:standard:front")
    screen("05d-front-without-cube", pid)
    require_change(reset, canvas(), "Front through menu")
    require_change(front, canvas(), "Front by face and by name agree", False)
    tap("nav:slot:display")
    tap("view:compass_toggle")
    tap("axis_view:home")
    screen("05e-restored", pid)
    require_change(shown, canvas(corner), "Restored cube", False)


def command_search(pid):
    before = canvas()
    tap("bar:search")
    screen("05f-search", pid)
    tap("palette:editor")
    shell("input", "text", "extr")
    time.sleep(2)
    screen("05g-query", pid)
    tap("palette:clear")
    screen("05h-clear", pid)
    # Depending on the virtual keyboard setting, Back first hides the IME.
    if "mInputShown=true" in shell("dumpsys", "input_method"):
        shell("input", "keyevent", "KEYCODE_BACK")
        time.sleep(2)
    shell("input", "keyevent", "KEYCODE_BACK")
    time.sleep(2)
    screen("05i-back", pid)
    require_change(before, canvas(), "Back restores canvas", False)


def resize(pid, prefix):
    for name, width, height in [("phone", 780, 1688), ("portrait", 1600, 2560), ("tablet", 2560, 1600)]:
        shell("wm", "size", f"{width}x{height}")
        time.sleep(7)
        if prefix == "07-editor" and name == "tablet":
            wait_for_model()
        screen(f"{prefix}-{name}", pid, (width, height))
        if name == "phone" and prefix == "07-editor":
            check_phone_fit()


def read_design(result):
    if is_zipfile(io.BytesIO(result)):
        with ZipFile(io.BytesIO(result)) as archive:
            result = archive.read("document.json")
    return json.loads(result)


def compare_design(source, result):
    old, new = read_design(source), read_design(result)
    if old["units"] != new["units"]:
        raise RuntimeError("Save As changed units")

    def features(doc):
        return [(f["id"], f["type"]) for f in doc["features"]]

    def parameters(doc):
        return [(p["name"], p["expr"]) for p in doc["params"]]

    if features(old) != features(new) or parameters(old) != parameters(new):
        raise RuntimeError("Save As changed feature identities or parameters")
    print("Checked", new["units"], len(features(new)), "features and", len(parameters(new)), "parameters")


def wait_for_screen(pid):
    for _ in range(75):
        if b"PocketCAD content bounds:" in adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I"):
            time.sleep(12)
            return
        time.sleep(2)
    raise RuntimeError("No usable native surface")


def confirm_download(pid, filename, original, capture="20-download"):
    action = "Save a copy in Downloads › PocketCAD"
    native_control("text:" + action)
    tap("text:" + action)
    native_control("text:Open Downloads")
    shown = native_control("id:file_name").get("text")
    if shown != filename:
        raise RuntimeError(f"Incorrect file name in download receipt {shown!r} instead of {filename!r}")
    target = PUBLIC + filename
    expected = hashlib.sha256(original).hexdigest()
    for _ in range(25):
        if shell("sha256sum " + shlex.quote(target) + " 2>/dev/null || echo pending").startswith(expected):
            print("Verified public download", filename, len(original), "bytes")
            screen(capture, pid)
            return target, expected
        time.sleep(1)
    raise RuntimeError("Cannot find a matching copy under Downloads/PocketCAD")


def system_snapshot(name):
    nodes = tree(system=True)
    (OUTPUT / (name + ".png")).write_bytes(adb("exec-out", "screencap", "-p"))
    print("File browser", name, [n.get("text") for n in nodes if n.get("text")][:28])
    return nodes


def system_tap(node):
    if not node.get("package", "").endswith((".documentsui", ".providers.downloads.ui")) or node.get("enabled") != "true":
        raise RuntimeError("Expected an available Files control")
    x, y, r, b = bounds(node)
    shell("input", "tap", str((x+r)//2), str((y+b)//2))
    time.sleep(3)


def show_in_downloads(pid, filename):
    tap("text:Open Downloads")
    nodes = system_snapshot("20a-downloads")
    if not any(n.get("text") == filename for n in nodes):
        folder = next((n for n in nodes if n.get("text") == "PocketCAD"), None)
        if folder is None:
            raise RuntimeError("PocketCAD folder missing in Android Downloads")
        system_tap(folder)
        nodes = system_snapshot("20b-in-files")
        if not any(n.get("text") == filename for n in nodes):
            raise RuntimeError("The saved design is missing in the system file manager")
    print("Found the saved document in Android Files", filename)
    for _ in range(5):
        shell("input", "keyevent", "KEYCODE_BACK")
        time.sleep(2)
        if any(APP in line and "mCurrentFocus=" in line for line in shell("dumpsys", "window").splitlines()):
            native_control("text:Done")
            screen("20c-back-to-receipt", pid)
            return
    raise RuntimeError("Cannot get back to the saved file")


def wait_for_field():
    fields = [n for n in tree() if n.get("class") == "android.widget.EditText" and n.get("focused") == "true"]
    if len(fields) != 1:
        raise RuntimeError("Expected exactly one focused filename")
    return fields[0].get("text")


def name_copy(stem):
    wait_for_field()
    shell("input", "keycombination", "KEYCODE_CTRL_LEFT", "KEYCODE_A")
    shell("input", "text", stem)
    if wait_for_field() != stem:
        raise RuntimeError("Cannot name the QA copy")
    tap("android:id/button1")


def restart_and_reopen(pid, title, document, download):
    # Only the disposable emulator created and checked in run() reaches here.
    shell("am", "force-stop", APP)
    shell("am", "start", "-W", "-n", APP + "/app.pocketcad.nativeapp.PocketActivity")
    new_pid = shell("pidof", APP)
    if not new_pid or new_pid == pid:
        raise RuntimeError("The test activity did not restart")
    wait_for_screen(new_pid)
    screen("21-restart", new_pid)
    tap("bar:home")
    tap("home:saved_files")
    screen("22-reopened-files", new_pid)
    tap(title)
    tap("android:id/button1")
    wait_for_model()
    screen("23-reopened-design", new_pid)
    require_change(document, canvas(), "Saved design after restart", False)
    path, expected = download
    if not shell("sha256sum " + shlex.quote(path)).startswith(expected):
        raise RuntimeError("Public copy changed during restart")
    return new_pid


def edit_and_save(pid, local, previous, download):
    # Exercise the actual command search and Save on an existing, reopened
    # document. The download is a snapshot and must not be silently replaced.
    tap("bar:search")
    tap("palette:editor")
    line = 'solid.box%s{"length":6,"width":7,"height":8}'
    adb("shell", "input text " + shlex.quote(line), timeout=240)
    time.sleep(6)
    screen("24-edit-command", pid)
    shell("input", "keyevent", "KEYCODE_ENTER")
    for _ in range(25):
        if b"command solid.box" in adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I"):
            break
        time.sleep(1)
    time.sleep(3)
    screen("25-edited", pid)
    tap("bar:action:0")
    native_control("text:Done")
    screen("26-resaved", pid)
    tap("text:Done")
    old = read_design(previous)
    current = read_design(adb("exec-out", "cat " + shlex.quote(local)))
    if len(current["features"]) != len(old["features"]) + 1:
        raise RuntimeError("Normal Save did not persist the additional feature")
    current["features"].pop()
    compare_design(previous, json.dumps(current).encode())
    path, expected = download
    if not shell("sha256sum " + shlex.quote(path)).startswith(expected):
        raise RuntimeError("Saving the working version changed the published download")
    print("Verified saved edit and independent download")


def check_save_as(pid):
    # Use only the checked-in fixture in the clean preview created by run().
    dest = LOCAL
    title = "מארז מחשב 12.sc"
    clone = "PocketQA61.sc"
    data = json.loads(Path("tests/action_matrix/designs/pi-case.sc").read_bytes())
    data["name"] = title[:-3]
    source = json.dumps(data, ensure_ascii=False, indent=2).encode()
    sample = OUTPUT / "fixture.sc"
    sample.write_bytes(source)
    shell("mkdir -p " + shlex.quote(dest))
    for name in (title, clone):
        if shell("test -e " + shlex.quote(dest + name) + " && echo exists || echo free") != "free":
            raise RuntimeError("A test file already exists")
    adb("push", str(sample), dest + title)
    sample.unlink()
    tap("home:saved_files")
    screen("15-files", pid)
    tap(title)
    tap("android:id/button1")
    wait_for_model()
    screen("16-hebrew-title", pid)
    reference = canvas()
    tap("bar:home")
    screen("17-hebrew-recent", pid)
    tap("home:save_as")
    native_control("android:id/button1")
    screen("18-name", pid)

    name_copy(clone[:-3])
    for _ in range(25):
        if shell("test -s " + shlex.quote(dest + clone) + " && echo ready || echo pending") == "ready":
            break
        time.sleep(1)
    native_control("text:Done")
    screen("19-copy", pid)
    if not shell("sha256sum " + shlex.quote(dest + title)).startswith(hashlib.sha256(source).hexdigest()):
        raise RuntimeError("Save As changed the source")
    copied = adb("exec-out", "cat " + shlex.quote(dest + clone))
    compare_design(source, copied)
    download = confirm_download(pid, clone, copied)
    show_in_downloads(pid, clone)
    tap("text:Done")
    reopened = restart_and_reopen(pid, clone, reference, download)
    edit_and_save(reopened, dest + clone, copied, download)
    return reopened


def run(apk, scenario):
    if scenario not in ("files", "views", "exports", "locations"):
        raise RuntimeError("Unknown emulator scenario")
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
    pid = shell("pidof", APP)
    wait_for_screen(pid)
    screen("00-editor", pid)
    tap("bar:home")
    time.sleep(7)
    screen("01-home", pid)
    tap("home:sample:0")
    wait_for_model()
    screen("02-model", pid)
    if scenario == "files":
        reopened_pid = file_scenario(pid)
        check_crashes(pid, reopened_pid)
        return
    if scenario == "exports":
        export_scenario(pid)
        check_crashes(pid)
        return
    if scenario == "locations":
        location_scenario(pid)
        check_crashes(pid)
        return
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
    standard_views(pid, reset, front)
    command_search(pid)
    tap("ribbon:labels")
    screen("06-labels", pid)
    tap("ribbon:view.ribbon_tabs_only")
    screen("07-folded", pid)
    tap("ribbon:view.ribbon_tabs_only")
    tap("ribbon:labels")
    resize(pid, "07-editor")
    require_change(original, front, "Front face")
    require_change(front, top, "Top arrow")
    require_change(top, reset, "Home view")
    require_change(reset, canvas(), "Returning to tablet size", False)
    check_crashes(pid)


def validate_export(ext, data):
    if ext == "step":
        text = data.strip()
        if not text.startswith(b"ISO-10303-21;") or not text.endswith(b"END-ISO-10303-21;"):
            raise RuntimeError("Invalid STEP header or trailer")
        if b"DATA;" not in text or b"ADVANCED_FACE" not in text:
            raise RuntimeError("Missing STEP surfaces")
        print("STEP faces", text.count(b"ADVANCED_FACE"))
    elif ext == "stl":
        if len(data) < 84:
            raise RuntimeError("Missing STL header")
        count, = struct.unpack_from("<I", data, 80)
        if not count or len(data) != 84 + 50 * count:
            raise RuntimeError("Binary STL triangles missing or truncated")
        print("Verified STL triangles", count)
    else:
        raise RuntimeError("No file format check for this type")


def export_scenario(pid):
    for ext, tile in (("step", "step"), ("stl", "mesh")):
        tap("bar:home")
        tap("home:export")
        screen("30-" + ext + "-formats", pid)
        tap("home:export:" + tile)
        if ext == "stl":
            time.sleep(4)
            screen("31-mesh-options", pid)
            shell("input", "keyevent", "KEYCODE_ENTER")
        native_control("android:id/button1")
        stem = "TabletPlate"
        name_copy(stem)
        native_control("text:Done")
        screen("32-" + ext + "-saved", pid)
        filename = stem + "." + ext
        data = adb("exec-out", "cat " + shlex.quote(LOCAL + filename))
        validate_export(ext, data)
        confirm_download(pid, filename, data, "33-" + ext + "-download")
        tap("text:Done")
        time.sleep(3)


def location_scenario(pid):
    filename = "Sample Plate.sc"
    tap("bar:action:0")
    native_control("android:id/button1")
    tap("android:id/button2")
    if shell("test -e " + shlex.quote(LOCAL + filename) + " && echo exists || echo free") != "free":
        raise RuntimeError("Cancelling Save As wrote a file")
    tap("bar:action:0")
    tap("android:id/button1")
    native_control("text:Done")
    tap("text:Done")
    source = adb("exec-out", "cat " + shlex.quote(LOCAL + filename))
    if not read_design(source)["features"]:
        raise RuntimeError("The saved sample is empty")
    tap("bar:home")
    time.sleep(4)
    tap("home:recent:0:more")
    time.sleep(3)
    screen("40-recent-menu", pid)
    tap("menu:copy_saved")
    native_control("text:Done")
    screen("41-recent-copy", pid)
    tap("text:Save a copy in another folder…")
    system_snapshot("42-choose-folder")
    shell("input", "keyevent", "KEYCODE_BACK")
    time.sleep(3)
    native_control("text:Done")
    if adb("exec-out", "cat " + shlex.quote(LOCAL + filename)) != source:
        raise RuntimeError("Cancelling the folder picker damaged the working copy")
    first, expected = confirm_download(pid, filename, source, "43-download")
    tap("text:Done")
    shell("wm", "size", "780x1688")
    time.sleep(6)
    screen("44-phone-recent", pid, (780, 1688))
    tap("home:files")
    native_control(filename)
    screen("45-phone-files", pid, (780, 1688))
    tap(filename)
    native_control("text:Done")
    screen("46-phone-location", pid, (780, 1688))
    tap("text:Save a copy in Downloads › PocketCAD")
    native_control("text:Open Downloads")
    second = native_control("id:file_name").get("text", "")
    screen("47-phone-named-copy", pid, (780, 1688))
    if second == filename or "/" in second or not second.lower().endswith(".sc"):
        raise RuntimeError("Duplicate did not get a separate project name")
    for target in (first, PUBLIC + second):
        if not shell("sha256sum " + shlex.quote(target)).startswith(expected):
            raise RuntimeError("Both independent downloads must still exist")
    print("Verified independent copies", filename, second)
    tap("text:Done")
    shell("wm", "size", "2560x1600")
    time.sleep(6)
    for stem in ("Alpha", "Beta", "Third"):
        adb("push", "tests/action_matrix/designs/pi-case.sc", LOCAL + stem + ".sc")
    tap("home:saved_files")
    native_control("id:find_saved")
    screen("48-saved-list", pid)
    tap("id:search_src_text")
    shell("input", "text", "plate")
    time.sleep(2)
    screen("49-filtered", pid)
    names = [n.get("text") for n in tree() if n.get("resource-id", "").endswith(":id/file_name")]
    if names != [filename]:
        raise RuntimeError(f"Wrong results after filtering {names!r}")
    tap(filename)
    if native_control("id:file_name").get("text") != filename:
        raise RuntimeError("Filtered selection opened a different project")
    tap("text:Done")


def file_scenario(pid):
    tap("bar:action:0")
    native_control("android:id/button1")
    time.sleep(2)
    screen("08-save", pid)
    if not any(n.get("class") == "android.widget.EditText" for n in tree()):
        raise RuntimeError("Save name editor missing")
    tap("android:id/button1")
    native_control("text:Done")
    screen("08a-saved", pid)
    tap("text:Done")
    tap("bar:home")
    screen("09-recent", pid)
    tap("home:layout")
    screen("10-list", pid)
    tap("home:saved_files")
    native_control("Sample Plate.sc")
    screen("11-files", pid)
    if not any(n.get("text", "").lower().partition("\n")[0].endswith(".sc") for n in tree()):
        raise RuntimeError("The saved design did not appear")
    tap("android:id/button2")
    resize(pid, "12-home")
    return check_save_as(pid)


def check_crashes(*pids):
    for active in pids:
        if adb("logcat", "-b", "crash", "--pid", active, "-d").strip():
            raise RuntimeError("A crash was logged during the scenario")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise SystemExit("This test is for the disposable Actions emulator only")
    OUTPUT.mkdir(exist_ok=True)
    try:
        run(sys.argv[1], sys.argv[2])
    except Exception:
        (OUTPUT / "failed-screen.png").write_bytes(adb("exec-out", "screencap", "-p"))
        raise
    finally:
        log = adb("logcat", "-d", "-s", "PocketCAD:I", "AndroidRuntime:E", "libc:F", timeout=30)
        (OUTPUT / "android.log").write_bytes(log)
