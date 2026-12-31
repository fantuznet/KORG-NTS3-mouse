"""Tag-bound, manual NTS-3 notarization. No publishing or app execution on the signer."""
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import shlex
import stat
import subprocess
import sys
import tempfile
import time
import zipfile
from contextlib import contextmanager

REPO = "fantuznet/KORG-NTS3-mouse"
APP = "NTS-3 Mouse.app"
INNER = "nts3-mouse-macos-universal.zip"
ISSUER_SHA = "f16cd3c54c7f83cea4bf1a3e6a0819c8aaa8e4a1528fd144715f350643d2df3a"
VERSION = re.search(r'^version = "(\d+\.\d+\.\d+)"$', Path("Cargo.toml").read_text(), re.M)[1]
TAG = "v" + VERSION
PREFIX = "nts3-mouse-" + TAG + "-macos-universal"
UUID = r"[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}"


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def run(*args, private=False, timeout=180):
    # Never include arguments or keychain output in an exception.
    try:
        p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                           stdin=subprocess.DEVNULL, timeout=timeout)
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{args[0]} timed out") from None
    if p.returncode:
        if not private:
            print(p.stderr.decode(errors="replace")[-1200:], file=sys.stderr)
        raise RuntimeError(f"{args[0]} failed with exit {p.returncode}")
    return p.stdout


def workflow_context():
    env = os.environ
    require(env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_EVENT_NAME"] == "workflow_dispatch"
            and env["GITHUB_REF"] == f"refs/tags/{TAG}", "Dispatch on the matching version tag")
    sha = env["GITHUB_SHA"]
    require(re.fullmatch("[0-9a-f]{40}", sha) and
            run("git", "rev-parse", "HEAD").decode().strip() == sha, "Unexpected checkout")
    require(re.fullmatch("[1-9][0-9]*", env["BUILD_RUN"]), "Invalid Desktop adapter run")
    return sha, int(env["BUILD_RUN"])


def api(path):
    return json.loads(run("gh", "api", f"repos/{REPO}/{path}"))


def source(sha, build):
    require(api("git/ref/heads/main")["object"]["sha"] == sha and
            api("commits/" + TAG)["sha"] == sha, "Tag and current main must match")
    route = f"actions/runs/{build}"
    ci = api(route)
    require(ci["id"] == build and ci["event"] == "push" and
            ci["path"] == ".github/workflows/ci.yml" and
            ci["head_repository"]["full_name"] == REPO and
            ci["head_branch"] == "main" and ci["head_sha"] == sha and
            ci["conclusion"] == "success", "Expected successful main CI at this tag")
    jobs = api(route + "/jobs?per_page=100")
    require(jobs["total_count"] == 3 and {j["name"]: j["conclusion"] for j in jobs["jobs"]}
            == {name: "success" for name in ("Linux", "Windows", "macOS")}, "Incomplete platform checks")
    artifacts = api(route + "/artifacts?per_page=100")
    mac = [a for a in artifacts["artifacts"] if a["name"] == "nts3-mouse-macos-universal"]
    require(len(mac) == 1 and not mac[0]["expired"] and artifacts["total_count"] == 3,
            "Expected three packages and a single fresh Mac artifact")
    artifact = mac[0]
    require(0 < artifact["size_in_bytes"] <= 60_000_000 and
            re.fullmatch(r"sha256:[a-f0-9]{64}", artifact["digest"]), "Unexpected Mac artifact")
    return f"{artifact['id']}:{artifact['digest']}"


def check_plist(data):
    info = plistlib.loads(data)
    expected = dict(CFBundleExecutable="nts3-mouse", CFBundlePackageType="APPL",
                    CFBundleIdentifier="io.github.fantuznet.NTS3Mouse",
                    CFBundleName="NTS-3 Mouse", CFBundleVersion=VERSION,
                    CFBundleShortVersionString=VERSION, LSMinimumSystemVersion="12.0",
                    NSHighResolutionCapable=True)
    require(info == expected, "Unexpected app metadata")


def stage(temp, reference):
    ident, _, hashed = reference.split(":")
    data = run("gh", "api", f"repos/{REPO}/actions/artifacts/{ident}/zip")
    require(digest(data) == hashed, "CI download checksum mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as outer:
        require(sorted(outer.namelist()) == sorted([INNER, "nts3-preview.png"]) and
                outer.getinfo(INNER).file_size <= 60_000_000, "Unexpected artifact contents")
        archive = outer.read(INNER)
    unpack(temp, archive)
    issuer = run("curl", "-fsSL", "--proto", "=https", "--retry", "3",
                 "https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer")
    require(digest(issuer) == ISSUER_SHA, "Unexpected Developer ID issuer")
    (temp / "issuer.cer").write_bytes(issuer)
    (temp / "source.txt").write_text(reference)


def unpack(temp, archive):
    # Only import the fixed, single-executable bundle layout. Never run it here.
    expected = {"LICENSE", "README.md", "docs/preview.png",
                APP + "/Contents/MacOS/nts3-mouse", APP + "/Contents/Info.plist",
                APP + "/Contents/_CodeSignature/CodeResources"}
    payload = temp / "payload"
    payload.mkdir()
    with zipfile.ZipFile(io.BytesIO(archive)) as z:
        members = [i for i in z.infolist() if not i.is_dir()]
        require(len(members) == len(expected) and {i.filename for i in members} == expected and
                sum(i.file_size for i in members) < 128_000_000, "Unexpected bundle layout")
        for i in members:
            require(not stat.S_ISLNK(i.external_attr >> 16), "Refusing a symlink")
            path = payload / i.filename
            path.parent.mkdir(parents=True, exist_ok=True)
            data = z.read(i)
            if not i.filename.startswith(APP + "/"):
                require(data == Path(i.filename).read_bytes(), "Documentation differs from tag")
            path.write_bytes(data)
    app = payload / APP
    check_plist((app / "Contents/Info.plist").read_bytes())
    binary = app / "Contents/MacOS/nts3-mouse"
    binary.chmod(0o755)
    require(set(run("lipo", "-archs", binary).split()) == {b"arm64", b"x86_64"}, "Incomplete app")
    run("codesign", "--verify", "--strict", "--all-architectures", app)


@contextmanager
def identity(temp):
    names = ("CERTIFICATE_P12", "CERTIFICATE_PASSWORD", "SIGN_ID", "TEAM_ID",
             "API_ISSUER", "API_KEY_ID", "API_KEY_P8")
    p12, password, signer, team, issuer, key_id, p8 = (os.environ.pop("APPLE_" + n) for n in names)
    require(re.fullmatch("[A-Fa-f0-9]{40}", signer) and re.fullmatch("[A-Z0-9]{10}", team)
            and re.fullmatch(UUID, issuer) and re.fullmatch("[A-Z0-9]{10}", key_id) and password,
            "Incomplete Apple signing settings")
    with tempfile.TemporaryDirectory(dir=temp) as folder:
        private = Path(folder)
        cert, key = private / "identity.p12", private / "key.p8"
        keychain = private / "release.keychain-db"
        cert.touch(mode=0o600)
        key.touch(mode=0o600)
        cert.write_bytes(base64.b64decode(p12.strip(), validate=True))
        key.write_bytes(p8.encode() if p8.startswith("-----BEGIN ") else
                        base64.b64decode(p8.strip(), validate=True))
        require(key.read_bytes().startswith(b"-----BEGIN PRIVATE KEY-----"), "Unexpected key format")
        unlock = secrets.token_hex(32)
        previous = shlex.split(run("security", "list-keychains", "-d", "user").decode())
        require(previous, "Cannot restore the keychain search list")
        run("security", "create-keychain", "-p", unlock, keychain, private=True)
        try:
            run("security", "set-keychain-settings", "-lut", "7200", keychain)
            run("security", "unlock-keychain", "-p", unlock, keychain, private=True)
            run("security", "import", temp / "issuer.cer", "-k", keychain)
            run("security", "import", cert, "-P", password, "-k", keychain,
                "-T", "/usr/bin/codesign", private=True)
            cert.unlink()
            run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:",
                "-s", "-k", unlock, keychain, private=True)
            run("security", "list-keychains", "-d", "user", "-s", keychain, *previous)
            identities = run("security", "find-identity", "-v", "-p", "codesigning", keychain)
            require(any(signer.upper().encode() in line and b"Developer ID Application:" in line and
                        f"({team})".encode() in line for line in identities.splitlines()),
                    "The selected Developer ID Application identity is unavailable")
            run("xcrun", "notarytool", "store-credentials", "nts3", "--keychain", keychain,
                "--key", key, "--key-id", key_id, "--issuer", issuer, private=True)
            key.unlink()
            yield keychain, signer, team
        finally:
            try:
                run("security", "list-keychains", "-d", "user", "-s", *previous)
            finally:
                run("security", "delete-keychain", keychain)


def accepted(report):
    require(report.get("status") == "Accepted" and re.fullmatch(UUID, report.get("id", "")),
            "Apple did not accept this submission")
    return {"status": "Accepted", "id": report["id"]}


def notarize(file, target, chain):
    result = json.loads(run("xcrun", "notarytool", "submit", file, "--keychain-profile", "nts3",
                            "--keychain", chain, "--wait", "--timeout", "35m",
                            "--output-format", "json", timeout=2250))
    print(f"Apple submission for {target.name}: {result.get('id')} ({result.get('status')})", flush=True)
    report = accepted(result)
    for attempt in range(3):
        try:
            run("xcrun", "stapler", "staple", target)
            break
        except RuntimeError:
            if attempt == 2:
                raise
            time.sleep(10)
    run("xcrun", "stapler", "validate", target)
    return report


def sign(temp, sha, build):
    from mac_packages import create_dmg
    payload = temp / "payload"
    app = payload / APP
    reference = (temp / "source.txt").read_text()
    require(reference == os.environ["APPROVED_SOURCE"], "Unexpected input artifact")
    out = temp / "signed"
    out.mkdir()
    archive, image = out / (PREFIX + ".zip"), out / (PREFIX + ".dmg")
    with identity(temp) as (chain, signer, team):
        command = ("codesign", "--force", "--sign", signer, "--keychain", chain, "--timestamp")
        run(*command, "--options", "runtime", app)
        run("codesign", "--verify", "--strict", "--all-architectures", app)
        submission = temp / "submission.zip"
        run("ditto", "-c", "-k", "--keepParent", "--sequesterRsrc", app, submission)
        bundle_report = notarize(submission, app, chain)
        run("ditto", "-c", "-k", "--sequesterRsrc", payload, archive)
        create_dmg(payload, image)
        run(*command, "--identifier", "io.github.fantuznet.NTS3Mouse.dmg", image)
        run("codesign", "--verify", "--strict", image)
        image_report = notarize(image, image, chain)
    manifest = dict(tag=TAG, sha=sha, build=build, run=os.environ["GITHUB_RUN_ID"], source=reference,
                    team=team, app=bundle_report, dmg=image_report,
                    files={p.name: digest(p.read_bytes()) for p in (archive, image)})
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")


def verify(temp, sha, build):
    from mac_packages import verify_pair
    out = temp / "signed"
    archive, image, report = out / (PREFIX + ".zip"), out / (PREFIX + ".dmg"), out / "manifest.json"
    require(set(out.iterdir()) == {archive, image, report} and
            all(p.is_file() and not p.is_symlink() for p in out.iterdir()), "Unexpected signed files")
    data = json.loads(report.read_bytes())
    require(data["sha"] == sha and data["tag"] == TAG and data["build"] == build and
            data["run"] == os.environ["GITHUB_RUN_ID"] and
            data["source"] == os.environ["APPROVED_SOURCE"], "Wrong release source")
    require(accepted(data["app"])["id"] != accepted(data["dmg"])["id"], "Missing second submission")
    require(data["files"] == {p.name: digest(p.read_bytes()) for p in (archive, image)},
            "Signed downloads differ from manifest")
    os.environ["APPLE_TEAM_ID"] = data["team"]
    verify_pair(archive, image, VERSION, os.environ["ARCH"], True)


def main():
    temp = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True)
    sha, build = workflow_context()
    command, = sys.argv[1:]
    if command == "plan":
        reference = source(sha, build)
        with open(os.environ["GITHUB_OUTPUT"], "a") as outputs:
            print("source=" + reference, file=outputs)
        print(f"Validated {TAG} at {sha}, CI {build}, artifact {reference}")
    elif command == "stage":
        reference = source(sha, build)
        require(reference == os.environ["APPROVED_SOURCE"], "Artifact changed since approval")
        stage(temp, reference)
    elif command == "sign":
        sign(temp, sha, build)
    elif command == "verify":
        verify(temp, sha, build)
    else:
        sys.exit("Expected plan, stage, sign or verify")


if __name__ == "__main__":
    main()
