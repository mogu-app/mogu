"""Exercise main publication with temporary files and a simulated GitHub CLI."""

import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import call, patch

import release
import workflow


SHA = "a" * 40
REPO = "example/project"


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.dmg = self.folder / "Mogu-1.2.3-macos-arm64.dmg"
        self.msi = self.folder / "Mogu-1.2.3-windows-x64.msi"
        for path in (self.dmg, self.msi):
            path.write_bytes(path.name.encode("ascii"))
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            (self.folder / (path.name + ".sha256")).write_bytes(
                f"{digest}  {path.name}\n".encode("ascii"))
        env = patch.dict(os.environ, GITHUB_SHA=SHA, GITHUB_REF="refs/heads/main",
                         GITHUB_EVENT_NAME="push", GITHUB_REPOSITORY=REPO)
        env.start()
        self.addCleanup(env.stop)
        for name, value in (("git", SHA), ("desktop_version", "1.2.3"), ("output", "")):
            mock = patch.object(workflow, name, return_value=value)
            setattr(self, name, mock.start())
            self.addCleanup(mock.stop)

    def test_only_verified_files_after_create_only_tag_at_push_sha(self):
        self.output.side_effect = ["v1.2.2", SHA, "https://example.com"]
        with patch("builtins.print"):
            release.publish(self.folder)
        self.assertEqual(self.output.call_args_list, [
            call("gh", "api", f"repos/{REPO}/releases?per_page=100", "--paginate", "--jq",
                 ".[].tag_name"),
            call("gh", "api", f"repos/{REPO}/git/refs", "--method", "POST", "-f",
                 "ref=refs/tags/v1.2.3", "-f", f"sha={SHA}", "--jq", ".object.sha"),
            call("gh", "release", "create", "v1.2.3", "--verify-tag", "--target", SHA,
                 "--prerelease", "--title", "Mogu v1.2.3 alpha", "--generate-notes",
                 self.dmg, self.msi, self.folder / (self.dmg.name + ".sha256"),
                 self.folder / (self.msi.name + ".sha256"), "--repo", "github.com/" + REPO),
        ])

    def test_only_main_push_with_matching_head(self):
        for changes in (dict(GITHUB_EVENT_NAME="workflow_dispatch"), dict(GITHUB_REF="refs/heads/develop"),
                        dict(GITHUB_EVENT_NAME="pull_request"), dict(GITHUB_SHA="b" * 40)):
            with self.subTest(changes=changes), patch.dict(os.environ, **changes), self.assertRaises(SystemExit):
                release.publish(self.folder)
        self.output.assert_not_called()

    def test_extra_missing_or_tampered_files_stop_before_writes(self):
        extra = self.folder / "notes.txt"
        extra.touch()
        with self.assertRaises(SystemExit):
            release.publish(self.folder)
        extra.unlink()
        self.msi.write_bytes(b"changed")
        with self.assertRaisesRegex(SystemExit, "checksum"):
            release.publish(self.folder)
        self.dmg.unlink()
        with self.assertRaises(SystemExit):
            release.publish(self.folder)
        self.output.assert_not_called()

    def test_existing_release_or_tag_and_partial_failure_never_edit(self):
        failure = subprocess.CalledProcessError(1, "gh")
        for responses in (["v1.2.2\nv1.2.3"], ["", failure], ["", "b" * 40], ["", SHA, failure]):
            self.output.reset_mock()
            self.output.side_effect = responses
            with self.subTest(responses=responses), self.assertRaises((SystemExit, subprocess.CalledProcessError)):
                release.publish(self.folder)
            self.assertEqual(self.output.call_count, len(responses))
