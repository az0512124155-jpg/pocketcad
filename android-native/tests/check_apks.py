"""Check Gradle's Android preview packages before uploading them to Actions."""

import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import zipfile


ARCHES = {"arm64-v8a": 183, "x86_64": 62}


def certificate_digest(report):
    # Build Tools 36 uses "Signer #1", 37 uses "V2 Signer:". One key may
    # appear for more than one signature scheme. Exclude public-key digests.
    fingerprints = {
        digest.lower()
        for digest in re.findall(
            r"^(?:Signer #\d+|V\d+(?:\.\d+)? Signer:) certificate SHA-256 digest: ([a-fA-F0-9]{64})\r?$",
            report, re.M,
        )
    }
    if not re.search(r"^Number of signers: 1\r?$", report, re.M) or len(fingerprints) != 1:
        raise ValueError("Expected one verified APK signer and one unique certificate")
    return fingerprints.pop()


def check(path, expected, build_tools):
    signer = build_tools / ("apksigner.bat" if os.name == "nt" else "apksigner")
    report = subprocess.check_output([signer, "verify", "--verbose", "--print-certs", path], text=True)
    certificate = certificate_digest(report)
    aapt = build_tools / ("aapt.exe" if os.name == "nt" else "aapt")
    package = subprocess.check_output([aapt, "dump", "badging", path], text=True, encoding="utf-8").splitlines()[0]
    if not package.startswith("package: name=") or "versionCode=" not in package or "versionName=" not in package:
        raise ValueError(f"Missing application details for {path}")
    libraries = {}
    with zipfile.ZipFile(path) as archive:
        names = [f"lib/{abi}/libpocketcad_android.so" for abi in expected]
        found = [name for name in archive.namelist() if name.startswith("lib/") and name.endswith("/libpocketcad_android.so")]
        if sorted(found) != sorted(names):
            raise ValueError(f"Unexpected PocketCAD libraries in {path}: {found}")
        for abi, name in zip(expected, names):
            with archive.open(name) as stream:
                header = stream.read(64)
                if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != ARCHES[abi]:
                    raise ValueError(f"Wrong ELF architecture in {name}")
                digest = hashlib.sha256(header)
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
                libraries[abi] = digest.hexdigest()
    print(f"{path.name}  {path.stat().st_size:,} bytes  {', '.join(expected)}")
    return package, certificate, libraries


def main(folder):
    tools = Path(os.environ["ANDROID_HOME"]) / "build-tools"
    versions = [p for p in tools.iterdir() if re.fullmatch(r"\d+\.\d+\.\d+", p.name)]
    build_tools = max(versions, key=lambda p: tuple(map(int, p.name.split("."))))
    full = folder / "app-universal-debug.apk"
    package, signer, libraries = check(full, list(ARCHES), build_tools)
    for abi in ARCHES:
        device = folder / f"app-{abi}-debug.apk"
        if check(device, [abi], build_tools) != (package, signer, {abi: libraries[abi]}):
            raise ValueError(f"Package, signing key or library mismatch for {abi}")
        if device.stat().st_size >= full.stat().st_size:
            raise ValueError(f"Expected {abi} package to be smaller than the universal APK")
    print("Matching app version, signing certificate and native libraries verified.")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
