"""Build a drag-install image and check the exact Mac downloads on a native runner."""

import hashlib
import os
from pathlib import Path, PurePosixPath
import platform
import plistlib
import re
import stat
import subprocess
import sys
import tempfile
import zipfile


APP = "NTS-3 Mouse.app"
EXE = "nts3-mouse"
BUNDLE = "io.github.fantuznet.NTS3Mouse"
SLICES = ("x86_64", "arm64")
PAYLOAD = {APP, "README.md", "LICENSE", "docs"}


def _require(ok, reason):
    if not ok:
        raise ValueError(reason)


def _run(*args, **kwargs):
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, timeout=90, **kwargs)
    if result.returncode:
        print(result.stdout, file=sys.stderr)
        result.check_returncode()
    return result.stdout.strip()


def _contents(root, mounted=False):
    names = {p.name for p in root.iterdir()}
    if mounted:
        _require(os.readlink(root / "Applications") == "/Applications", "Wrong install link")
        names -= {"Applications", ".fseventsd", ".Trashes", ".Spotlight-V100"}
    _require(names == PAYLOAD, f"Unexpected package layout: {names}")
    files = {}
    for name in PAYLOAD:
        item = root / name
        _require(not item.is_symlink() and item.is_dir() == (name in {APP, "docs"}),
                 f"Wrong type: {item}")
        for path in (item, *item.rglob("*")):
            mode = path.lstat().st_mode
            _require(stat.S_ISREG(mode) or stat.S_ISDIR(mode), f"Unsafe entry: {path}")
            digest = None if stat.S_ISDIR(mode) else hashlib.sha256(path.read_bytes()).digest()
            files[path.relative_to(root)] = (stat.S_IMODE(mode), digest)
    return files


def create_dmg(payload: Path, image: Path) -> None:
    """Stage a copy so the ZIP stays flat and has no Applications link."""
    _require(not image.resolve().is_relative_to(payload.resolve()), "Image inside payload")
    _require(not image.is_symlink() and not image.exists(), "Image already exists")
    _contents(payload)
    with tempfile.TemporaryDirectory() as temp:
        stage = Path(temp) / "install"
        _run("ditto", payload, stage)
        (stage / "Applications").symlink_to("/Applications", target_is_directory=True)
        _run("hdiutil", "create", "-srcfolder", stage, "-volname", "NTS-3 Mouse",
             "-fs", "HFS+", "-format", "UDZO", image)


def _extract(archive, dest):
    with zipfile.ZipFile(archive) as package:
        for entry in package.infolist():
            path = PurePosixPath(entry.filename)
            kind = stat.S_IFMT(entry.external_attr >> 16)
            _require(not path.is_absolute() and ".." not in path.parts
                     and kind in (0, stat.S_IFREG, stat.S_IFDIR), f"Unsafe ZIP entry: {path}")
    _run("ditto", "-x", "-k", archive, dest)


def _notarized(path, app):
    team = os.environ["APPLE_TEAM_ID"]
    _require(re.fullmatch(r"[A-Z0-9]{10}", team), "Invalid Apple team")
    for arch in (SLICES if app else (None,)):
        options = ["--arch", arch] if arch else []
        details = _run("codesign", "--display", "--verbose=4", *options, path)
        identifier = BUNDLE if app else BUNDLE + ".dmg"
        _require("Authority=Developer ID Application:" in details and "Timestamp=" in details
                 and f"Identifier={identifier}" in details.splitlines()
                 and f"TeamIdentifier={team}" in details.splitlines(), f"Wrong signer: {path}")
        if app:
            _require(re.search(r"flags=0x[0-9a-fA-F]+\([^)]*\bruntime\b", details),
                     f"Missing hardened runtime: {path} ({arch})")
    _run("xcrun", "stapler", "validate", path)
    policy = (["--type", "execute"] if app else
              ["--type", "open", "--context", "context:primary-signature"])
    _run("spctl", "--assess", "--verbose=4", *policy, path)
    print(f"Verified Developer ID, ticket and Gatekeeper for {path}")


def _check_app(app, version, signed):
    contents = app / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    expected = {"CFBundleIdentifier": BUNDLE, "CFBundleExecutable": EXE,
                "CFBundlePackageType": "APPL", "CFBundleName": APP[:-4],
                "CFBundleShortVersionString": version, "CFBundleVersion": version,
                "LSMinimumSystemVersion": "12.0"}
    for key, value in expected.items():
        _require(info.get(key) == value, f"Unexpected {key} in {app}")
    binary = contents / "MacOS" / EXE
    _require(os.access(binary, os.X_OK), f"Missing executable: {binary}")
    _require(sorted(_run("lipo", "-archs", binary).split()) == sorted(SLICES),
             f"Expected a universal binary: {binary}")
    _run("codesign", "--verify", "--strict", "--all-architectures", app)
    if signed:
        _notarized(app, True)


def _preview(installed, version, arch, source):
    for mode in ("--smoke-window", "--smoke-draw", "--smoke-gestures"):
        work = installed.parent / mode
        work.mkdir()
        env = {"HOME": str(work), "TMPDIR": str(work), "PATH": "/usr/bin:/bin"}
        _run("/usr/bin/arch", "-" + arch, installed / "Contents" / "MacOS" / EXE,
             mode, "--snapshot", cwd=work, env=env)
        with (work / "nts3-preview.png").open("rb") as snapshot:
            _require(snapshot.read(8) == b"\x89PNG\r\n\x1a\n" and snapshot.read(1),
                     f"Missing {source} {mode} preview")
        print(f"Verified {version} native {arch} preview with {mode} from {source}")


def verify_pair(archive: Path, image: Path, version: str, arch: str, signed: bool) -> None:
    """Run only in a separate unprivileged job, never in the signing environment."""
    _require(platform.system() == "Darwin" and arch in SLICES and platform.machine() == arch
             and _run("sysctl", "-in", "sysctl.proc_translated") in ("", "0"),
             f"Expected native macOS {arch}")
    _run("hdiutil", "verify", image)
    if signed:
        _run("codesign", "--verify", "--strict", image)
        _notarized(image, False)
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp).resolve()
        extracted, volume = root / "ZIP download", root / "mounted"
        _extract(archive, extracted)
        manifest = _contents(extracted)
        _check_app(extracted / APP, version, signed)
        from_image = root / "DMG install" / APP
        from_image.parent.mkdir()
        volume.mkdir()
        try:
            _run("hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
                 "-mountpoint", volume, image)
            _require(volume.is_mount() and os.statvfs(volume).f_flag & os.ST_RDONLY,
                     "Expected a read-only disk image at the mount point")
            _require(_contents(volume, mounted=True) == manifest, "ZIP and DMG contents differ")
            _check_app(volume / APP, version, signed)
            _run("ditto", volume / APP, from_image)
        finally:
            if volume.is_mount():
                try:
                    _run("hdiutil", "detach", volume)
                except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
                    if volume.is_mount():
                        _run("hdiutil", "detach", "-force", volume)

        # Exercise each installation without the mounted image or adjacent docs.
        _require(not volume.is_mount(), "Disk image did not detach")
        _check_app(from_image, version, signed)
        from_zip = root / "ZIP install" / APP
        from_zip.parent.mkdir()
        (extracted / APP).rename(from_zip)
        _preview(from_image, version, arch, "DMG")
        _preview(from_zip, version, arch, "ZIP")


if __name__ == "__main__":
    if sys.argv[1:] != ["trial"]:
        sys.exit("Usage: python3 scripts/mac_packages.py trial")
    from apple_release import unpack, INNER
    version = re.search(r'^version = "([^"]+)"$', Path("Cargo.toml").read_text(), re.M).group(1)
    with tempfile.TemporaryDirectory() as temp:
        trial = Path(temp) / "trial.dmg"
        unpack(Path(temp), Path(INNER).read_bytes())
        create_dmg(Path(temp) / "payload", trial)
        verify_pair(Path(INNER), trial, version, "x86_64", False)
