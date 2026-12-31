"""Offline release contract tests. Never open an account, keychain or desktop."""
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import apple_release as release
import mac_packages as mac


class ReleaseTests(unittest.TestCase):
    sha = "a" * 40
    artifact = "9:sha256:" + "b" * 64
    first = {"status": "Accepted", "id": "a3456789-1234-4567-8123-123456789abc"}
    second = {"status": "Accepted", "id": "b3456789-1234-4567-8123-123456789abc"}

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.temp = Path(tmp.name)
        env = patch.dict(os.environ, dict(GITHUB_REPOSITORY=release.REPO, GITHUB_RUN_ID="7",
                         GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_SHA=self.sha,
                         GITHUB_REF="refs/tags/" + release.TAG, BUILD_RUN="5",
                         APPROVED_SOURCE=self.artifact, ARCH="arm64"))
        env.start()
        self.addCleanup(env.stop)

    @patch.object(release, "run")
    def test_tag_required(self, run):
        run.return_value = self.sha.encode()
        self.assertEqual(release.workflow_context(), (self.sha, 5))
        for key, wrong in [("GITHUB_REPOSITORY", "example/fork"), ("GITHUB_EVENT_NAME", "push"),
                           ("GITHUB_REF", "refs/heads/main"), ("GITHUB_SHA", "f" * 40),
                           ("BUILD_RUN", "-1")]:
            with patch.dict(os.environ, {key: wrong}), self.assertRaises(RuntimeError):
                release.workflow_context()

    @patch.object(release, "api")
    def test_source_binding(self, api):
        ci = dict(id=5, head_repository=dict(full_name=release.REPO), head_branch="main",
                  head_sha=self.sha, event="push", path=".github/workflows/ci.yml", conclusion="success")
        jobs = [dict(name=n, conclusion="success") for n in ("macOS", "Linux", "Windows")]
        mac_art = dict(id=9, name="nts3-mouse-macos-universal", expired=False,
                       size_in_bytes=10000, digest="sha256:" + "b" * 64)
        head = dict(sha=self.sha)
        tag = dict(sha=self.sha)
        def check():
            api.side_effect = [dict(object=head), tag, ci, dict(jobs=jobs, total_count=3),
                               dict(artifacts=[mac_art, dict(name="other"), dict(name="win")], total_count=3)]
            return release.source(self.sha, 5)
        self.assertEqual(check(), self.artifact)
        for obj, key, wrong in [(head, "sha", "moved"), (tag, "sha", "moved"),
                                (ci, "event", "pull_request"), (ci, "head_sha", "other"),
                                (ci, "conclusion", "failure"), (ci, "path", "other.yml"),
                                (jobs[1], "conclusion", "cancelled"), (mac_art, "expired", True),
                                (mac_art, "digest", "")]:
            with patch.dict(obj, {key: wrong}), self.assertRaises(RuntimeError):
                check()

    @patch.object(release, "run", return_value=b"changed")
    def test_download_integrity(self, run):
        with self.assertRaisesRegex(RuntimeError, "checksum"):
            release.stage(self.temp, self.artifact)
        self.assertFalse((self.temp / "payload").exists())

    def test_refuse_extra_bundle_content(self):
        z = io.BytesIO()
        with zipfile.ZipFile(z, "w") as archive:
            archive.writestr("../unexpected", "bad")
        with self.assertRaisesRegex(RuntimeError, "bundle layout"):
            release.unpack(self.temp, z.getvalue())
        self.assertFalse(any((self.temp / "payload").iterdir()))
        z.seek(0)
        with self.assertRaisesRegex(ValueError, "Unsafe ZIP"):
            mac._extract(z, self.temp)

    @patch.object(release, "run")
    def test_require_apple_acceptance_before_stapling(self, run):
        for value in [dict(self.first, status="Invalid"), dict(self.first, status="In Progress"),
                      dict(self.first, id=""), {}]:
            run.reset_mock()
            run.return_value = json.dumps(value).encode()
            with self.assertRaises(RuntimeError):
                release.notarize("submission", self.temp, "dummy")
            self.assertEqual(run.call_count, 1)

    @patch.object(release, "run")
    def test_failed_ticket_stops_signing(self, run):
        run.side_effect = [json.dumps(self.first).encode(), b"", RuntimeError("validate")]
        with self.assertRaisesRegex(RuntimeError, "validate"):
            release.notarize("submission", self.temp, "dummy")

    @patch.object(mac, "verify_pair")
    def test_both_notarizations_and_exact_files_required(self, verify):
        folder = self.temp / "signed"
        folder.mkdir()
        files = {}
        for ext in (".zip", ".dmg"):
            path = folder / (release.PREFIX + ext)
            path.write_bytes(ext.encode())
            files[path.name] = release.digest(path.read_bytes())
        manifest = dict(tag=release.TAG, build=5, sha=self.sha, source=self.artifact, run="7",
                        files=files, app=self.first, dmg=self.second, team="A123456789")
        def check(**changes):
            (folder / "manifest.json").write_text(json.dumps(dict(manifest, **changes)))
            release.verify(self.temp, self.sha, 5)
        check()
        for bad in [dict(dmg=self.first), dict(source="changed"), dict(build=4), dict(run="1"),
                    dict(app=dict(self.first, status="Invalid")), dict(files={})]:
            with self.assertRaises(RuntimeError):
                check(**bad)
        path.write_bytes(b"changed")
        with self.assertRaisesRegex(RuntimeError, "differ"):
            check()
        verify.assert_called_once()
