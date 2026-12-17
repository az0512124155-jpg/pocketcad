"""End-to-end checks on disposable Android 10 and 15 emulators in Actions.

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
    "bar:file": (329, 4, 417, 92),
    "file:saved_files": (343, 370, 723, 458),
    "file:copy_saved": (343, 744, 723, 832),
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
    "recovery:0:recover": (946, 638, 1107, 734),
    "recovery:0:discard": (1123, 638, 1277, 734),
    "menu:copy_saved": (2166, 1120, 2546, 1208),
    "home:save_as": (20, 938, 476, 1026),
    "home:export": (20, 1030, 476, 1118),
    "home:export:step": (576, 337, 1192, 505),
    "home:export:stl": (1220, 337, 1836, 505),
    "home:export:3mf": (1864, 337, 2480, 505),
    "home:export:obj": (576, 533, 1192, 701),
    "home:export:glb": (1220, 533, 1836, 701),
    "home:export:iges": (1864, 533, 2480, 701),
    "home:export:3dm": (576, 729, 1192, 897),
    "home:export:usd": (1220, 729, 1836, 897),
    "home:export:usdz": (1864, 729, 2480, 897),
    "home:export:mesh": (576, 925, 1192, 1093),
    "home:export:usda": (1220, 925, 1836, 1093),
    "home:export:usdc": (1864, 925, 2480, 1093),
    # 390 x 844 points at the same density, with the rail folded.
    "home:files": (373, 868, 593, 956),
    "phone:save": (192, 4, 280, 92),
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
        if name.endswith((".sc", ".step", ".stl", ".obj")):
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
        width = 780 if name in ("home:files", "phone:save") else 2560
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


def current_widgets(pid):
    log = adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I").decode("utf8", "replace")
    line = next((s.split("Tablet controls ", 1)[1] for s in reversed(log.splitlines()) if "Tablet controls " in s), "")
    return dict(item.split("=", 1) for item in line.split() if "=" in item)


def wait_widgets(pid, *names, missing=(), **values):
    for _ in range(50):
        data = current_widgets(pid)
        if (all(key in data for key in names) and not any(key in data for key in missing)
                and all(data.get(key) == str(value) for key, value in values.items())):
            return data
        if shell("pidof", APP, "||", "true") != pid:
            raise RuntimeError("PocketCAD exited while waiting for " + str(names))
        time.sleep(1)
    raise RuntimeError(f"Missing live controls {names} or state {values}. Last widget tree {data}")


def widget_tap(pid, name):
    # Observe the real egui widget for this exact file, not a screen-derived guess.
    wait_widgets(pid, name)
    time.sleep(1.5)
    current = wait_widgets(pid, name)
    point = tuple(map(int, current[name].split(",")))
    surface = next(node for node in tree() if node.get("resource-id") == "android:id/content")
    x, y, right, bottom = bounds(surface)
    if not (x <= point[0] < right and y <= point[1] < bottom):
        raise RuntimeError(f"Clipped control {name} at {point}")
    print("Tap live", name, point)
    shell("input", "swipe", *map(str, point + point), "105")
    time.sleep(2)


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
        if (last and sum(15 < v < 188 for v in frame) > 1300 and sum(v > 215 for v in frame) > 2000
                and sum(abs(a-b) > 9 for a, b in zip(last, frame)) < 40):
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
    sides = [body_at(x) for x in (4, 32, 747, 775)]
    middle = body_at(390)
    print("Plate pixels at sides and centre", sides, middle)
    if max(sides) >= 20 or middle < 35:
        raise RuntimeError("The fitted design is clipped or missing on the phone")


def require_change(first, second, action, changed=True):
    if not first or len(first) != len(second):
        raise RuntimeError("Inconsistent sample sizes for " + action)
    fraction = sum(abs(a-b) > 24 for a, b in zip(first, second)) / len(first)
    print(action, f"{fraction:.1%} of interior samples changed")
    if changed != (fraction >= 0.01):
        raise RuntimeError(f"Unexpected visual delta after {action}")


def toggle_ribbon(target):
    # Check a stable area of the *tools*, well away from the finger. A
    # resizing software surface can miss a short input. Never toggle a
    # second time if the controls already changed.
    region = (280, 278, 1820, 435)
    before = canvas(region)
    for attempt in range(2):
        tap(target)
        for _ in range(3):
            time.sleep(1)
            current = canvas(region)
            if sum(abs(a-b) > 24 for a, b in zip(before, current)) >= len(before) * .025:
                require_change(before, current, target)
                return
        print("No visible response to", target, "on attempt", attempt + 1)
    raise RuntimeError("The ribbon did not change for " + target)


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


def fast_keys(word):
    """Inject a real sequence of key presses without aging a prebuilt text batch."""
    if not re.fullmatch("[a-z]+", word):
        raise ValueError("Only simple letter sequences are supported")
    help_text = shell("input help 2>&1 || true")
    options = ["--async"] if "--async" in help_text else []
    start = time.monotonic()
    shell("input", "keyevent", *options, *["KEYCODE_" + letter.upper() for letter in word])
    print("Android keys", len(word), options, "seconds", round(time.monotonic() - start, 2))


def command_search(pid):
    before = canvas()
    tap("bar:search")
    screen("05f-search", pid)
    tap("palette:editor")
    fast_keys("extr")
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


def typing_scenario(pid):
    """Compare the same visible text with batched and individual Android key presses."""
    tap("bar:search")
    tap("palette:editor")
    surface = next(n for n in tree() if n.get("resource-id") == "android:id/content")
    x, y, _, _ = bounds(surface)
    left, top, right, bottom = TARGETS["palette:editor"]
    def ink():
        picture = pixels(2560, 1600)
        return {(u, v) for v in range(y + top + 8, y + bottom - 8)
                for u in range(x + left, x + right - 8) if picture[4 * (v * 2560 + u) + 1] < 130}
    def text_only():
        # The caret is 38 pixels tall and can remain on for two slow frames.
        # These lowercase letters cover at most 20 pixels in any column.
        points = ink()
        heights = {}
        for u, _ in points:
            heights[u] = heights.get(u, 0) + 1
        return {(u, v) for u, v in points if heights[u] < 30}
    def stale_count():
        return adb("logcat", "-d", "-s", "InputDispatcher:I").lower().count(b"stale")

    word = "extrude"
    # The shell text command constructs all key timestamps up front and
    # delivers them synchronously. Verify whether Android rejected stale
    # events before comparing independent fast and spaced key streams.
    before = stale_count()
    start = time.monotonic()
    shell("input", "text", word)
    print("Shell text seconds", round(time.monotonic() - start, 2))
    time.sleep(6)
    batch = text_only()
    dropped = stale_count() - before
    print("InputDispatcher stale records during shell text", dropped)
    screen("69-shell-text", pid)
    tap("palette:clear")
    wait_widgets(pid, letters=0)
    tap("palette:editor")
    fast_keys(word)
    time.sleep(3)
    screen("70-typing-fast", pid)
    wait_widgets(pid, letters=len(word))
    time.sleep(3)
    fast = text_only()
    screen("71-typing-settled", pid)
    tap("palette:clear")
    wait_widgets(pid, letters=0)
    tap("palette:editor")
    for letter in word:
        shell("input", "text", letter)
        time.sleep(2)
    wait_widgets(pid, letters=len(word))
    time.sleep(3)
    slow = text_only()
    screen("72-typing-spaced", pid)
    overlap = len(fast & slow) / max(1, len(fast | slow))
    batch_overlap = len(batch & slow) / max(1, len(batch | slow))
    print("Search ink pixels", len(fast), len(slow), "overlap", overlap, "shell text overlap", batch_overlap)
    if not slow or max(u for u, v in slow) - left < 78 or overlap < 0.78:
        raise RuntimeError("Fast and spaced typing did not show the same complete query")
    if batch_overlap < 0.78 and dropped <= 0:
        raise RuntimeError("The shell text query changed with no stale events reported")
    print("Verified fast and spaced search input")


def resize(pid, prefix):
    for name, width, height in [("phone", 780, 1688), ("portrait", 1600, 2560), ("tablet", 2560, 1600)]:
        shell("wm", "size", f"{width}x{height}")
        # Rotation can leave the new surface blank for more than seven
        # seconds. Check the light workspace in the requested size first.
        time.sleep(3)
        for _ in range(20):
            time.sleep(2)
            frame = pixels(width, height)
            if sum(frame[(y * width + x) * 4 + 1] > 215 for x in range(width//10, width, width//10)
                   for y in range(height//10, height, height//10)) >= 25:
                break
        else:
            raise RuntimeError(f"The {name} surface remained blank after resizing")
        time.sleep(3)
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
        if shell("pidof", APP, "||", "true") != pid:
            raise RuntimeError("PocketCAD exited before drawing its first frame")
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


def pick_public_document(filename):
    """Choose the downloaded document through Files, using only visible system nodes."""
    nodes = system_snapshot("56-open-external")
    for attempt in range(5):
        def named(label):
            return next((n for n in nodes if n.get("enabled") == "true" and n.get("text") == label), None)

        file = named(filename)
        if file is not None:
            system_tap(file)
            return
        folder = named("PocketCAD")
        if folder is not None:
            system_tap(folder)
        else:
            downloads = named("Downloads")
            if downloads is not None:
                system_tap(downloads)
            else:
                drawer = next((n for n in nodes if n.get("content-desc", "").lower() in
                               ("show roots", "show navigation drawer", "open navigation drawer")), None)
                if drawer is None:
                    print("Files actions", [n.get("content-desc") for n in nodes if n.get("content-desc")])
                    raise RuntimeError("No system navigation to Downloads")
                system_tap(drawer)
        nodes = system_snapshot(f"56b-open-{attempt}")
    raise RuntimeError("Could not select downloaded file in Android Files")


def hebrew_scenario(pid):
    # Only this test app on a disposable emulator uses Hebrew. Files stays in English.
    name = "מארז מחשב 12.sc"
    document = json.loads(Path("tests/action_matrix/designs/pi-case.sc").read_bytes())
    document["name"] = name[:-3]
    original = json.dumps(document, ensure_ascii=False, indent=2).encode()
    sample = OUTPUT / "source.sc"
    sample.write_bytes(original)
    shell("mkdir -p " + shlex.quote(LOCAL))
    adb("push", str(sample), LOCAL + name)
    sample.unlink()
    tap("home:saved_files")
    native_control("text:קבצים שמורים")
    screen("50-hebrew-list", pid)
    tap(name)
    native_control("text:פתיחה")
    screen("51-hebrew-actions", pid)
    tap("text:שמירת עותק בתיקיית PocketCAD בהורדות")
    native_control("text:פתיחת ההורדות")
    if native_control("id:file_name").get("text") != name:
        raise RuntimeError("The receipt changed a Hebrew filename")
    screen("52-hebrew-download", pid)
    tap("text:סיום")
    target = PUBLIC + name
    if adb("exec-out", "cat " + shlex.quote(target)) != original:
        raise RuntimeError("The Hebrew download is missing or different")
    tap("home:open_tile")
    pick_public_document(name)
    wait_for_model()
    screen("57-opened-download", pid)
    imports = shell("run-as", APP, "find", "files/design-imports", "-type", "f").splitlines()
    paths = [p for p in imports if p.startswith("files/design-imports/open-") and p.endswith("/" + name)]
    if len(paths) != 1:
        raise RuntimeError("Expected one working file from the Downloads picker")
    data = adb("exec-out", "run-as " + APP + " cat " + shlex.quote(paths[0]))
    if data != original:
        raise RuntimeError("Imported document did not match the downloaded design")
    tap("bar:action:0")
    native_control("text:נשמר ב־PocketCAD")
    if "עותק מיובא" not in native_control("id:file_details").get("text", ""):
        raise RuntimeError("The import was not distinguished from the original project")
    screen("58-hebrew-resaved", pid)
    tap("text:סיום")
    saved = adb("exec-out", "run-as " + APP + " cat " + shlex.quote(paths[0]))
    compare_design(original, saved)
    if adb("exec-out", "cat " + shlex.quote(target)) != original:
        raise RuntimeError("Opening and saving the download changed the external document")
    if adb("exec-out", "cat " + shlex.quote(LOCAL + name)) != original:
        raise RuntimeError("Saving the imported copy changed the same-name local project")
    tap("bar:home")
    time.sleep(4)
    screen("59-imported-recent", pid)
    tap("home:saved_files")
    native_control("text:קבצים שמורים")
    rows = tree()
    names = [n.get("text") for n in rows if n.get("resource-id", "").endswith(":id/file_name")]
    details = [n.get("text", "") for n in rows if n.get("resource-id", "").endswith(":id/file_details")]
    if names != [name, name] or len(details) != 2 or sum("עותק מיובא" in s for s in details) != 1:
        raise RuntimeError("The two same-name working files were not distinguished")
    screen("59a-same-name-projects", pid)
    tap("android:id/button2")
    print("Verified Hebrew filename, Android Files selection, working copy and independent download")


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


def restart(pid):
    # Only the disposable emulator created and checked in run() reaches here.
    shell("am", "force-stop", APP)
    shell("am", "start", "-W", "-n", APP + "/app.pocketcad.nativeapp.PocketActivity")
    new_pid = shell("pidof", APP)
    if not new_pid or new_pid == pid:
        raise RuntimeError("The test activity did not restart")
    wait_for_screen(new_pid)
    return new_pid


def restart_and_reopen(pid, title, document, download):
    new_pid = restart(pid)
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


def box_preview(pid):
    tap("bar:search")
    tap("palette:editor")
    # Search for the visible Box tool. Commit its preview in the same
    # way as a keyboard user and check that the command actually ran.
    for key in "box":
        shell("input", "text", key)
        time.sleep(1.5)
    time.sleep(6)
    screen("24-edit-command", pid)
    shell("input", "keyevent", "KEYCODE_ENTER")
    time.sleep(6)
    screen("24a-box-preview", pid)


def commit_box(pid):
    shell("input", "keyevent", "KEYCODE_ENTER")
    for _ in range(25):
        if b"command solid.box" in adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I"):
            break
        time.sleep(1)
    else:
        raise RuntimeError("Box preview was not committed before saving")
    time.sleep(3)
    screen("25-edited", pid)


def existing_version(filename):
    native_control("text:Copy saved version")
    if native_control("id:file_name").get("text") != filename:
        raise RuntimeError("Menu offered a copy of the wrong design")
    if "unsaved changes" not in native_control("id:file_details").get("text", ""):
        raise RuntimeError("A previous save must not look like a new save")


def edit_and_save(pid, local, previous, download):
    # Exercise the actual command search and Save on an existing, reopened
    # document. The download is a snapshot and must not be silently replaced.
    box_preview(pid)
    state = wait_widgets(pid, "dialog:ok", "dialog:cancel", dialog=1)
    # The model's temporary hover tint can change on the way back. Compare
    # the dialog and all of its fields, including the proposed dimensions.
    # Use the same frames we retain on failure. This also avoids comparing
    # a second raw frame taken during a hover or dialog animation.
    from PIL import Image
    def fields(name):
        with Image.open(OUTPUT / (name + ".png")) as shot:
            panel = shot.getchannel("G").crop((2040, 805, 2510, 1360))
            return panel.tobytes()
    draft = fields("24a-box-preview")
    before = canvas()
    tap("bar:action:0")
    time.sleep(4)
    screen("24b-preview-warning", pid)
    require_change(before, canvas(), "Save with an unconfirmed preview shows a question")
    shell("input", "keyevent", "KEYCODE_ENTER")
    time.sleep(5)
    wait_widgets(pid, "dialog:ok", "dialog:cancel", dialog=1, features=state["features"])
    screen("24c-return-to-tool", pid)
    require_change(draft, fields("24c-return-to-tool"), "Default returns to the same tool and values", False)
    if adb("exec-out", "cat " + shlex.quote(local)) != previous:
        raise RuntimeError("Returning to the tool saved a different project")
    if b"command solid.box" in adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I"):
        raise RuntimeError("The save question should not commit the live preview")
    commit_box(pid)
    edited = canvas()
    tap("bar:home")
    time.sleep(5)
    screen("25a-unsaved-home", pid)
    require_change(edited, canvas(), "Home after an edit")
    shell("input", "keyevent", "KEYCODE_BACK")
    wait_for_model()
    screen("25b-returned", pid)
    require_change(edited, canvas(), "Android Back resumes the edit", False)
    tap("bar:file")
    tap("file:copy_saved")
    existing_version(Path(local).name)
    screen("25c-existing-version", pid)
    tap("text:Done")
    if adb("exec-out", "cat " + shlex.quote(local)) != previous:
        raise RuntimeError("Inspecting the saved version silently committed changes")
    tap("bar:action:0")
    native_control("text:Saved in PocketCAD")
    screen("26-resaved", pid)
    tap("text:Done")
    old = read_design(previous)
    working = adb("exec-out", "cat " + shlex.quote(local))
    current = read_design(working)
    if len(current["features"]) != len(old["features"]) + 1:
        raise RuntimeError("Normal Save did not persist the additional feature")
    current["features"].pop()
    compare_design(previous, json.dumps(current).encode())
    path, expected = download
    if not shell("sha256sum " + shlex.quote(path)).startswith(expected):
        raise RuntimeError("Saving the working version changed the published download")
    print("Verified saved edit and independent download")
    if adb("exec-out", "cat " + shlex.quote(local + ".bak")) != previous:
        raise RuntimeError("Previous version does not match the pre-edit document")
    title = Path(local).name
    tap("bar:home")
    tap("home:saved_files")
    tap(title)
    native_control("id:copy_previous")
    screen("27-versions", pid)
    tap("id:copy_previous")
    native_control("text:Previous version")
    if any(n.get("text", "").casefold() == "open" for n in tree()):
        raise RuntimeError("A backup must not be opened as the working file")
    screen("28-previous-version", pid)
    confirm_download(pid, "Previous version - " + title, previous, "29-previous-copy")
    tap("text:Done")
    for name, data in ((local, working), (local + ".bak", previous), (path, previous)):
        if adb("exec-out", "cat " + shlex.quote(name)) != data:
            raise RuntimeError("Retrieving an old version modified an existing file")
    print("Verified copying the pre-edit version without replacing another file")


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


def recovery_scenario(pid):
    """Interrupt a real edit after autosave, before any explicit Save."""
    box_preview(pid)
    commit_box(pid)
    for _ in range(35):
        entries = shell("run-as", APP, "find", "files/recovery", "-type", "f").splitlines()
        designs = [p for p in entries if re.fullmatch(r"files/recovery/[a-zA-Z0-9-]{1,64}\.sc", p)
                   and p[:-3] + ".json" in entries]
        if len(designs) == 1:
            break
        time.sleep(1)
    else:
        raise RuntimeError("Expected a single recoverable design after editing the sample")
    path = designs[0]
    previous = adb("exec-out", "run-as", APP, "cat", path)
    record = json.loads(adb("exec-out", "run-as", APP, "cat", path[:-3] + ".json"))
    model = read_design(previous)
    if (record["name"] != "Sample Plate" or record["features"] != len(model["features"])
            or not model["features"] or model["features"][-1]["type"] != "box"):
        raise RuntimeError("Recovery did not record the new Box feature")
    print("Autosaved sample with", record["features"], "features")
    restarted = restart(pid)
    screen("80-recover", restarted)
    area = (850, 340, 1720, 1070)
    prompt = canvas(area)
    tap("recovery:0:discard")
    time.sleep(3)
    screen("81-review-discard", restarted)
    require_change(prompt, canvas(area), "Review discard")
    shell("input", "keyevent", "KEYCODE_ENTER")
    time.sleep(6)
    screen("82-cancel-discard", restarted)
    if adb("exec-out", "run-as", APP, "cat", path) != previous:
        raise RuntimeError("Default confirmation deleted or changed the autosave")
    tap("recovery:0:recover")
    wait_for_model()
    screen("83-recovered", restarted)
    tap("bar:home")
    tap("home:save_as")
    name_copy("RecoveredPlate")
    native_control("text:Done")
    screen("84-recovered-save", restarted)
    name = "RecoveredPlate.sc"
    saved = adb("exec-out", "cat", LOCAL + name)
    compare_design(previous, saved)
    confirm_download(restarted, name, saved, "85-recovered-copy")
    tap("text:Done")
    print("Verified recovery after process death, safe discard cancellation, Save As and public copy")
    return restarted


def large_type_scenario(pid):
    """Use Hebrew Android dialogs on a phone with larger system text."""
    phone = (780, 1688)
    shell("wm", "size", "780x1688")
    time.sleep(9)
    if float(shell("settings", "get", "system", "font_scale")) < 1.29:
        raise RuntimeError("Expected larger Android system text")
    screen("90-phone", pid, phone)
    check_phone_fit()
    tap("phone:save")
    native_control("android:id/button1")
    time.sleep(3)
    screen("91-large-name", pid, phone)
    if wait_for_field() != "Sample Plate":
        raise RuntimeError("The filename is not available to the keyboard")
    name_copy("PocketLarge")
    native_control("text:נשמר ב־PocketCAD")
    filename = "PocketLarge.sc"
    if native_control("id:file_name").get("text") != filename:
        raise RuntimeError("The new name is missing from the save receipt")
    def check_buttons(*names):
        for name in names:
            button = native_control(name)
            x, y, right, bottom = bounds(button)
            if (button.get("clickable") != "true" or x < 0 or right > phone[0] or y < 0 or
                    bottom > phone[1] or min(right-x, bottom-y) < 96):
                raise RuntimeError(f"Large type button {name} not usable at {bounds(button)}")
    check_buttons("id:copy_downloads", "id:copy_folder")
    screen("92-large-save", pid, phone)
    tap("id:copy_downloads")
    native_control("text:פתיחת ההורדות")
    check_buttons("id:copy_downloads")
    screen("93-large-download", pid, phone)
    local = adb("exec-out", "cat", LOCAL + filename)
    if not read_design(local)["features"] or adb("exec-out", "cat", PUBLIC + filename) != local:
        raise RuntimeError("The public project is incomplete")
    tap("text:סיום")
    print("Verified large Hebrew save controls and matching public document")


def compatibility_scenario(pid):
    # Oldest supported Android release. Exercise public storage through the
    # actual permission-free Download collection and Android's file manager.
    filename = "Sample Plate.sc"
    tap("bar:action:0")
    native_control("android:id/button1")
    screen("60-legacy-name", pid)
    tap("android:id/button1")
    native_control("text:Done")
    screen("61-legacy-save", pid)
    working = adb("exec-out", "cat " + shlex.quote(LOCAL + filename))
    if not read_design(working)["features"]:
        raise RuntimeError("Legacy device saved an empty model")
    confirm_download(pid, filename, working, "62-legacy-copy")
    show_in_downloads(pid, filename)
    tap("text:Done")
    tap("bar:file")
    tap("file:saved_files")
    native_control(filename)
    screen("63-legacy-list", pid)
    tap("android:id/button2")
    print("Verified the saved project on Android 10")


def run(apk, scenario):
    if scenario not in ("files", "views", "exports", "locations", "hebrew", "compat", "typing", "recovery", "large",
                        "models", "solids", "scenes", "colours"):
        raise RuntimeError("Unknown emulator scenario")
    adb("wait-for-device", timeout=150)
    for _ in range(120):
        if (shell("getprop", "sys.boot_completed") == "1" and
                shell("getprop", "init.svc.bootanim") != "running"):
            break
        time.sleep(2)
    else:
        raise RuntimeError("Android did not finish booting")
    if shell("getprop", "ro.kernel.qemu") != "1" or shell("pm", "list", "packages", APP):
        raise RuntimeError("A clean emulator is required")
    if shell("getprop", "ro.build.version.sdk") != ("29" if scenario == "compat" else "35"):
        raise RuntimeError("Unexpected Android API level")
    print("Graphics support", [s for s in shell("pm", "list", "features").splitlines()
                               if "vulkan" in s.lower() or "gles" in s.lower()])
    shell("input", "keyevent", "KEYCODE_WAKEUP")
    shell("wm", "dismiss-keyguard")
    shell("wm", "density", "320")
    shell("wm", "size", "2560x1600")
    print(adb("install", "--no-streaming", apk, timeout=180).decode())
    # The package manager can finish installing while the launcher still has
    # the old display and Android is preparing the user's unlocked storage.
    for _ in range(40):
        focus = shell("dumpsys", "window", "|", "grep", "mCurrentFocus", "||", "true")
        if (shell("getprop", "sys.user.0.ce_available") == "true" and
                "launcher" in focus.lower()):
            break
        time.sleep(1)
    print("Launch focus", focus)
    if scenario in ("models", "solids", "scenes", "exports", "files", "typing", "colours"):
        shell("run-as", APP, "mkdir", "-p", "files")
        shell("run-as", APP, "touch", "files/tablet-widget-check")
    if scenario == "models":
        model_scenario()
        return
    if scenario == "large":
        shell("settings", "put", "system", "font_scale", "1.3")
    if scenario in ("hebrew", "large"):
        shell("cmd", "locale", "set-app-locales", APP, "--locales", "he-IL")
        print(shell("cmd", "locale", "get-app-locales", APP))
    print(shell("am", "start", "-W", "-n", APP + "/app.pocketcad.nativeapp.PocketActivity"))
    pid = shell("pidof", APP)
    wait_for_screen(pid)
    startup = adb("logcat", "--pid", pid, "-d", "-s", "PocketCAD:I")
    backend = "Gl" if scenario == "compat" else "Vulkan"
    if ("PocketCAD graphics: " + backend + ",").encode() not in startup:
        raise RuntimeError("Expected the " + backend + " renderer on this emulator")
    print("Verified Android renderer", backend)
    screen("00-editor", pid)
    tap("bar:home")
    time.sleep(7)
    screen("01-home", pid)
    if scenario == "hebrew":
        hebrew_scenario(pid)
        check_crashes(pid)
        return
    if scenario == "colours":
        colour_scenario(pid)
        check_crashes(pid)
        return
    tap("home:sample:0")
    wait_for_model()
    screen("02-model", pid)
    if scenario == "solids":
        solid_scenario(pid)
        check_crashes(pid)
        return
    if scenario == "scenes":
        export_scenario(pid, ["3dm", "usd", "usdz", "usda", "usdc"])
        check_crashes(pid)
        return
    if scenario == "typing":
        typing_scenario(pid)
        check_crashes(pid)
        return
    if scenario == "recovery":
        restarted = recovery_scenario(pid)
        check_crashes(pid, restarted)
        return
    if scenario == "large":
        large_type_scenario(pid)
        check_crashes(pid)
        return
    if scenario == "compat":
        compatibility_scenario(pid)
        check_crashes(pid)
        return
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
    tools = canvas((280, 278, 1820, 435))
    toggle_ribbon("ribbon:labels")
    screen("06-labels", pid)
    toggle_ribbon("ribbon:view.ribbon_tabs_only")
    screen("07-folded", pid)
    toggle_ribbon("ribbon:view.ribbon_tabs_only")
    toggle_ribbon("ribbon:labels")
    require_change(tools, canvas((280, 278, 1820, 435)), "Restored ribbon layout", False)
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
    elif ext == "3mf":
        with ZipFile(io.BytesIO(data)) as package:
            if package.testzip() is not None or "[Content_Types].xml" not in package.namelist():
                raise RuntimeError("Damaged 3MF package")
            model = next((f for f in package.namelist() if f.lower().endswith(".model")), None)
            if not model:
                raise RuntimeError("Missing 3MF model")
            root = ElementTree.fromstring(package.read(model))
            if not root.findall(".//{*}vertex") or not root.findall(".//{*}triangle"):
                raise RuntimeError("Missing 3MF geometry")
    elif ext == "obj":
        if not re.search(rb"^v\s+[-+.\d]", data, re.M) or not re.search(rb"^f\s+\d+", data, re.M):
            raise RuntimeError("No mesh faces in OBJ")
    elif ext == "glb":
        if len(data) < 28 or struct.unpack_from("<4sII", data) != (b"glTF", 2, len(data)):
            raise RuntimeError("Missing glTF binary header")
        n, tag = struct.unpack_from("<I4s", data, 12)
        if tag != b"JSON" or n + 28 > len(data):
            raise RuntimeError("Truncated glTF document")
        model = json.loads(data[20:20+n])
        if not model.get("meshes") or not model.get("accessors") or not model.get("scenes"):
            raise RuntimeError("GLB does not contain a model")
    elif ext == "iges":
        records = [line[72:73] for line in data.splitlines() if len(line) >= 80]
        if not records or records[0] != b"S" or records[-1] != b"T" or not set(b"SGDPT") <= set(b"".join(records)):
            raise RuntimeError("Incomplete IGES document")
    elif ext == "3dm":
        if not data.startswith(b"3D Geometry File Format") or len(data) < 1024:
            raise RuntimeError("Missing Rhino 3DM header or body")
    elif ext in ("usd", "usda", "usdc"):
        if len(data) < 128 or not data.startswith(b"#usda" if ext == "usda" else b"PXR-USDC"):
            raise RuntimeError(f"Wrong OpenUSD encoding for {ext}")
    elif ext == "usdz":
        with ZipFile(io.BytesIO(data)) as package:
            if package.testzip() is not None or not package.namelist():
                raise RuntimeError("Damaged USDZ file")
            first = package.read(package.namelist()[0])
            if not first.startswith((b"PXR-USDC", b"#usda")):
                raise RuntimeError("Missing USDZ root layer")
    else:
        raise RuntimeError("No file format check for this type")


def export_scenario(pid, formats=("step", "stl", "3mf", "obj", "glb", "iges")):
    for ext in formats:
        tap("bar:home")
        tap("home:export")
        screen("30-" + ext + "-formats", pid)
        widget_tap(pid, "home:export:" + ext)
        native_control("android:id/button1")
        stem = "TabletPlate"
        # Separate basenames let the Downloads scanner keep every format.
        stem += "Test" + ext.upper()
        name_copy(stem)
        native_control("text:Done")
        screen("32-" + ext + "-saved", pid)
        filename = stem + "." + ext
        data = adb("exec-out", "cat " + shlex.quote(LOCAL + filename))
        validate_export(ext, data)
        confirm_download(pid, filename, data, "33-" + ext + "-download")
        tap("text:Done")
        time.sleep(3)
    if "stl" in formats:
        tap("bar:home")
        tap("home:export")
        widget_tap(pid, "home:export:mesh")
        wait_widgets(pid, "dialog:ok", dialog=1)
        screen("31-mesh-options", pid)
        widget_tap(pid, "dialog:cancel")


def colour_scenario(pid):
    # The red ABS case is a checked-in design with a real body appearance.
    shell("mkdir -p " + shlex.quote(LOCAL))
    adb("push", "tests/action_matrix/designs/pi-case.sc", LOCAL + "Case.sc")
    tap("home:saved_files")
    tap("Case.sc")
    tap("android:id/button1")
    wait_for_model()
    tap("bar:home")
    tap("home:export")
    widget_tap(pid, "home:export:obj")
    name_copy("ColourCase")
    if native_control("id:include_colours").get("checked") != "true":
        raise RuntimeError("OBJ material option missing")
    screen("95-obj-colours", pid)
    source = adb("exec-out", "cat " + LOCAL + "ColourCase.obj")
    library = adb("exec-out", "cat " + LOCAL + "ColourCase.mtl")
    validate_export("obj", source)
    if b"\nmtllib ColourCase.mtl\n" not in source or b"\nusemtl " not in source or b"\nnewmtl " not in library:
        raise RuntimeError("The test export needs an actual body material")
    tap("id:copy_downloads")
    native_control("text:Open Downloads")
    if native_control("id:file_name").get("text") != "ColourCase.zip":
        raise RuntimeError("Wrong colour archive name")
    screen("96-obj-archive", pid)
    raw = adb("exec-out", "cat " + PUBLIC + "ColourCase.zip")
    with ZipFile(io.BytesIO(raw)) as bundle:
        if (sorted(bundle.namelist()) != ["ColourCase.mtl", "ColourCase.obj"] or bundle.testzip() is not None
                or bundle.read("ColourCase.obj") != source or bundle.read("ColourCase.mtl") != library):
            raise RuntimeError("Incomplete colour archive")
    print("Verified original OBJ and material library in the public ZIP", len(raw))
    tap("text:Done")
    tap("bar:home")
    tap("home:saved_files")
    tap("ColourCase.obj")
    tap("id:include_colours")
    if native_control("id:include_colours").get("checked") != "false":
        raise RuntimeError("Cannot choose standalone OBJ")
    screen("97-obj-standalone", pid)
    single = re.sub(rb"^m(?=tllib )|^u(?=semtl )", b"#", source, flags=re.M)
    validate_export("obj", single)
    confirm_download(pid, "ColourCase.obj", single, "98-obj-copy")
    tap("text:Done")
    if adb("exec-out", "cat " + LOCAL + "ColourCase.obj") != source or adb("exec-out", "cat " + LOCAL + "ColourCase.mtl") != library:
        raise RuntimeError("The standalone copy replaced the colour pair")
    print("Verified standalone mesh and original colour files")


def box_stl():
    # A closed 32 x 20 x 12 mm test solid with outward triangle order.
    points = [(x, y, z) for z in (0, 12) for y in (0, 20) for x in (0, 32)]
    triangles = bytearray()
    for a, b, c, d in ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4),
                       (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)):
        for i, j, k in ((a, b, c), (a, c, d)):
            triangles += struct.pack("<12fH", 0, 0, 0, *points[i], *points[j], *points[k], 0)
    return bytes(80) + struct.pack("<I", 12) + triangles


def dimensions(data):
    validate_export("stl", data)
    points = [struct.unpack_from("<3f", data, start + offset)
              for start in range(84, len(data), 50) for offset in (12, 24, 36)]
    return sorted(round(max(axis) - min(axis), 3) for axis in zip(*points))


def incoming_source(name, content, mime):
    if not re.fullmatch(r"[A-Za-z0-9.]+", name):
        raise ValueError("Expected an isolated test filename")
    base = "content://media/external_primary/downloads"
    result = shell("content", "insert", "--uri", base, "--bind", "_display_name:s:" + name,
                   "--bind", "mime_type:s:" + mime, "--bind", "relative_path:s:Download/")
    rows = shell("content", "query", "--uri", base, "--projection", "_id:_display_name")
    match = re.search(r"_id=(\d+), _display_name=" + re.escape(name) + r"(?:$|,)", rows, re.M)
    if not match:
        raise RuntimeError("Could not prepare the test model " + str((result, rows)))
    uri = base + "/" + match[1]
    # exec-in returns as soon as the host finishes writing. Wait for
    # the provider process itself to close a multi-buffer STEP stream.
    subprocess.run(["adb", "-s", "emulator-5554", "shell", "-T", "content", "write", "--uri", uri],
                   input=content, timeout=35, check=True)
    readback = adb("exec-out", "content read --uri " + uri)
    if readback != content:
        raise RuntimeError(f"The input provider changed {name} from {len(content)} to {len(readback)} bytes")
    return uri


def open_external(uri, mime, share=False):
    args = ["-a", "android.intent.action." + ("SEND" if share else "VIEW"), "-t", mime,
            "-p", APP, "-d", uri, "--grant-read-uri-permission"]
    if share:
        args += ["--eu", "android.intent.extra.STREAM", uri]
    # No explicit component: the installed manifest must resolve the intent.
    result = shell("am", "start", "-W", *args)
    print("Android external open", result)
    if "Error" in result or "Exception" in result:
        raise RuntimeError("The supported model did not resolve to PocketCAD")
    return shell("pidof", APP)


def scale_twice(pid, expected):
    widget_tap(pid, "import_edit:solid.scale")
    # The optional base point, not the number, has focus initially. On a
    # fresh install Scale proposes 2. Confirm that dialog and check the
    # actual dimensions in the exported model below.
    wait_widgets(pid, "dialog:ok", "dialog:Scale_factor", dialog=1)
    screen("72-scale-preview", pid)
    widget_tap(pid, "dialog:ok")
    wait_widgets(pid, "import_edit:body", features=expected + 1, dialog=0)
    print("Confirmed 2x Scale as a new history feature")


def edited_export(pid, ext, stem):
    widget_tap(pid, "import_edit:export")
    widget_tap(pid, "home:export:" + ext)
    native_control("android:id/button1")
    name_copy(stem)
    native_control("text:Done")
    filename = stem + "." + ext
    data = adb("exec-out", "cat " + shlex.quote(LOCAL + filename))
    validate_export(ext, data)
    confirm_download(pid, filename, data, "74-edited-" + ext)
    tap("text:Done")
    return data


def model_scenario():
    source = box_stl()
    uri = incoming_source("Part.stl", source, "model/stl")
    pid = open_external(uri, "model/stl")
    wait_for_screen(pid)
    wait_widgets(pid, "mesh_units:ok")
    screen("70-cold-stl", pid)
    widget_tap(pid, "mesh_units:ok")
    widgets = wait_widgets(pid, "import_edit:mesh.convert", "import_edit:solid.scale", "import_edit:mesh.reduce")
    features = int(widgets["features"])
    if not features:
        raise RuntimeError("Missing original mesh")
    time.sleep(4)
    screen("71-edit-mesh", pid)
    widget_tap(pid, "import_edit:mesh.reduce")
    wait_widgets(pid, "dialog:cancel", dialog=1)
    screen("71a-reduce", pid)
    widget_tap(pid, "dialog:cancel")
    wait_widgets(pid, "import_edit:solid.scale", features=features)
    scale_twice(pid, features)
    scaled = edited_export(pid, "stl", "ScaledPart")
    if dimensions(scaled) != [24, 40, 64]:
        raise RuntimeError("Scale did not reach the export " + str(dimensions(scaled)))
    print("Verified real dimensions before/after", dimensions(source), dimensions(scaled))
    widget_tap(pid, "import_edit:mesh.convert")
    wait_widgets(pid, "dialog:ok", dialog=1)
    time.sleep(4)
    screen("75-convert-options", pid)
    widget_tap(pid, "dialog:ok")
    wait_widgets(pid, "import_edit:solid.press_pull", missing=("import_edit:mesh.convert",), features=features + 2)
    screen("76-converted", pid)
    shell("input", "keycombination", "KEYCODE_CTRL_LEFT", "KEYCODE_Z")
    wait_widgets(pid, "import_edit:mesh.convert", features=features + 1)
    screen("76a-undo", pid)
    shell("input", "keycombination", "KEYCODE_CTRL_LEFT", "KEYCODE_Y")
    wait_widgets(pid, "import_edit:solid.press_pull", features=features + 2)
    edited_export(pid, "step", "ConvertedPart")
    tap("bar:action:0")
    native_control("android:id/button1")
    name_copy("MeshProject")
    native_control("text:Done")
    saved = adb("exec-out", "cat " + LOCAL + "MeshProject.sc")
    doc = read_design(saved)
    history = [item["type"].lower().replace("_", "") for item in doc["features"]]
    print("Saved model history", history)
    if not {"meshimport", "scale", "meshconvert"}.issubset(history):
        raise RuntimeError("Saved project lost its editable history")
    confirm_download(pid, "MeshProject.sc", saved, "77-editable-project")
    tap("text:Done")
    reopened = restart(pid)
    tap("bar:home")
    tap("home:saved_files")
    tap("MeshProject.sc")
    tap("android:id/button1")
    wait_widgets(reopened, "import_edit:solid.press_pull", features=features + 2)
    screen("78-reopened-project", reopened)
    # Share an OBJ into the running activity and cancel. No previous tab is replaced.
    other = incoming_source("Triangle.obj", b"v 0 0 0\nv 0 8 0\nv 8 0 0\nf 1 2 3\n", "model/obj")
    widget_tap(reopened, "import_edit:solid.scale")
    wait_widgets(reopened, "dialog:cancel", dialog=1)
    if open_external(other, "model/obj", True) != reopened:
        raise RuntimeError("Sharing a model restarted the process")
    time.sleep(4)
    wait_widgets(reopened, "dialog:cancel", missing=("mesh_units:ok",), dialog=1, features=features + 2)
    screen("78b-share-during-scale", reopened)
    widget_tap(reopened, "dialog:cancel")
    wait_widgets(reopened, "mesh_units:ok")
    screen("79-share-obj", reopened)
    widget_tap(reopened, "mesh_units:cancel")
    wait_widgets(reopened, "import_edit:solid.press_pull", missing=("mesh_units:ok",), features=features + 2)
    if adb("exec-out", "content read --uri " + uri) != source:
        raise RuntimeError("Import or Save replaced the user's STL")
    check_crashes(pid, reopened)


def solid_scenario(pid):
    # Use real STEP output and the public content resolver to open it while
    # another design is active. Its preview and its source must survive.
    export_scenario(pid, ["step"])
    data = adb("exec-out", "cat " + PUBLIC + "TabletPlateTestSTEP.step")
    uri = incoming_source("Editable.step", data, "application/octet-stream")
    if open_external(uri, "application/octet-stream") != pid:
        raise RuntimeError("A second task replaced the original design")
    wait_widgets(pid, "import_options:ok")
    screen("80-step-options", pid)
    widget_tap(pid, "import_options:ok")
    live = wait_widgets(pid, "import_edit:solid.press_pull", "import_edit:solid.fillet", "import_edit:solid.move")
    before = int(live["features"])
    time.sleep(4)
    screen("81-step-tools", pid)
    for command in ["solid.move", "solid.fillet", "solid.press_pull"]:
        widget_tap(pid, "import_edit:" + command)
        wait_widgets(pid, "dialog:cancel", dialog=1)
        screen("82-" + command, pid)
        widget_tap(pid, "dialog:cancel")
        wait_widgets(pid, "import_edit:body", features=before, dialog=0)
    scale_twice(pid, before)
    edited_export(pid, "glb", "Enlarged")
    if adb("exec-out", "content read --uri " + uri) != data:
        raise RuntimeError("Modifying an imported design changed the STEP")
    shell("wm", "size", "780x1688")
    time.sleep(8)
    wait_widgets(pid, "import_edit:more", "import_edit:solid.move")
    screen("83-edit-phone", pid, (780, 1688))
    widget_tap(pid, "import_edit:more")
    screen("84-edit-more", pid, (780, 1688))
    shell("input", "keyevent", "KEYCODE_BACK")
    shell("wm", "size", "2560x1600")
    time.sleep(7)
    shell("am", "start", "-W", "-a", "android.settings.APPLICATION_DETAILS_SETTINGS", "-d", "package:" + APP)
    time.sleep(3)
    (OUTPUT / "85-android-icon.png").write_bytes(adb("exec-out", "screencap", "-p"))


def copy_through_files(pid, filename, source):
    # In the clean emulator DocumentsUI defaults to the Downloads root.
    # A separate copy there exercises the real ACTION_CREATE_DOCUMENT result.
    other = "/sdcard/Download/" + filename
    if shell("test -e " + shlex.quote(other) + " && echo exists || echo free") != "free":
        raise RuntimeError("The system Save destination is occupied")
    tap("id:copy_folder")
    nodes = system_snapshot("49a-save-document")
    fields = [n for n in nodes if n.get("class") == "android.widget.EditText"]
    if len(fields) != 1 or fields[0].get("text") != filename:
        raise RuntimeError("System picker did not receive the suggested filename")
    buttons = [n for n in nodes if n.get("text", "").casefold() == "save" and n.get("enabled") == "true"]
    if len(buttons) != 1:
        raise RuntimeError("No unique system Save button")
    system_tap(buttons[0])
    native_control("text:Copy saved in the selected folder")
    if native_control("id:file_name").get("text") != filename:
        raise RuntimeError("The document receipt is missing the provider's name")
    screen("49b-other-folder", pid)
    if adb("exec-out", "cat " + shlex.quote(other)) != source:
        raise RuntimeError("The copy from the system picker is missing or different")
    print("Verified the copy made through the Android folder picker")
    tap("text:Done")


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
    tap("bar:file")
    screen("39-file-menu", pid)
    tap("file:copy_saved")
    existing_version(filename)
    screen("39a-quick-copy", pid)
    tap("text:Done")
    tap("bar:home")
    time.sleep(4)
    tap("home:recent:0:more")
    time.sleep(3)
    screen("40-recent-menu", pid)
    tap("menu:copy_saved")
    existing_version(filename)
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
        raise RuntimeError(f"Duplicate did not get a separate project name: {second!r}")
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
    shell("input", "keyevent", "KEYCODE_BACK")
    native_control("id:find_saved")
    if native_control("id:search_src_text").get("text") != "plate":
        raise RuntimeError("Going back from file details lost the search query")
    screen("49-back-to-results", pid)
    tap(filename)
    copy_through_files(pid, filename, source)
    for name in (LOCAL + filename, first, PUBLIC + second):
        if adb("exec-out", "cat " + shlex.quote(name)) != source:
            raise RuntimeError("Saving in another folder changed an earlier file")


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
    tap("bar:file")
    screen("08b-file-menu", pid)
    tap("file:saved_files")
    native_control("Sample Plate.sc")
    screen("08c-editor-files", pid)
    tap("android:id/button2")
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
        log = adb("logcat", "-b", "crash", "--pid", active, "-d")
        if any(line.strip() and not line.startswith(b"--------- beginning of ") for line in log.splitlines()):
            raise RuntimeError("A crash was logged during the scenario")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise SystemExit("This test is for the disposable Actions emulator only")
    OUTPUT.mkdir(exist_ok=True)
    try:
        run(sys.argv[1], sys.argv[2])
    except Exception:
        (OUTPUT / "failed-screen.png").write_bytes(adb("exec-out", "screencap", "-p"))
        # Clean, disposable images only. Keep the app's process and window
        # lifecycle evidence even when the native logger never starts.
        for name, args in [
            ("native", ("logcat", "-b", "crash", "-d")),
            ("renderer", ("logcat", "-d", "-s", "RustStdoutStderr", "RustStdout", "RustStderr",
                          "android-activity", "NativeActivity", "AndroidRuntime", "EGL_emulation", "wgpu")),
            ("lifecycle", ("logcat", "-d", "-s", "ActivityManager", "ActivityTaskManager", "WindowManager",
                           "NativeActivity", "AndroidRuntime", "InputDispatcher", "BufferQueueProducer", "libEGL", "vulkan", "libc")),
            ("threads", ("shell", "ps", "-A", "-T", "-o", "PID,TID,STAT,WCHAN,NAME")),
        ]:
            try:
                (OUTPUT / (name + ".log")).write_bytes(adb(*args, timeout=30))
            except subprocess.SubprocessError as err:
                print(name, err)
        raise
    finally:
        log = adb("logcat", "-d", "-s", "PocketCAD:I", "AndroidRuntime:E", "libc:F", timeout=30)
        (OUTPUT / "android.log").write_bytes(log)
