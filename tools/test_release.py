"""Exercise main publication with temporary files and a simulated GitHub CLI."""

import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import call, patch

import release
import workflow


SHA = "a" * 40
REPO = "example/project"
PUBLIC_KEY = "RWQ" + "A" * 53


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
        self.signatures = [self.folder / (p.name + ".minisig") for p in (self.dmg, self.msi)]
        for signature in self.signatures:
            signature.write_bytes(b"fixture")
        env = patch.dict(os.environ, MOGU_UPDATE_PUBLIC_KEY=PUBLIC_KEY,
                         MOGU_UPDATE_SECRET_KEY="", GITHUB_SHA=SHA, GITHUB_REF="refs/heads/main",
                         GITHUB_EVENT_NAME="push", GITHUB_REPOSITORY=REPO)
        env.start()
        self.addCleanup(env.stop)
        for name, value in (("git", SHA), ("desktop_version", "1.2.3"), ("output", "")):
            mock = patch.object(workflow, name, return_value=value)
            setattr(self, name, mock.start())
            self.addCleanup(mock.stop)

    @patch("release.minisign", return_value=b"version:1.2.3\n")
    def test_only_verified_files_after_create_only_tag_at_push_sha(self, verify):
        uploaded = "\n".join(f"{p.name}\tuploaded\tsha256:{hashlib.sha256(p.read_bytes()).hexdigest()}"
                             for p in self.folder.iterdir())
        self.output.side_effect = ["v1.2.2", SHA, "https://example.com", uploaded]
        with patch("builtins.print"):
            release.publish(self.folder)
        self.assertEqual(verify.call_args_list, [
            call("-V", "-H", "-Q", "-P", PUBLIC_KEY, "-x", sig, "-m", path)
            for path, sig in zip((self.dmg, self.msi), self.signatures)
        ])
        self.assertEqual(self.output.call_args_list, [
            call("gh", "api", f"repos/{REPO}/releases?per_page=100", "--paginate", "--jq",
                 ".[].tag_name"),
            call("gh", "api", f"repos/{REPO}/git/refs", "--method", "POST", "-f",
                 "ref=refs/tags/v1.2.3", "-f", f"sha={SHA}", "--jq", ".object.sha"),
            call("gh", "release", "create", "v1.2.3", "--verify-tag", "--target", SHA,
                 "--prerelease", "--title", "Mogu v1.2.3 alpha", "--generate-notes",
                 self.dmg, self.msi, self.folder / (self.dmg.name + ".sha256"),
                 self.folder / (self.msi.name + ".sha256"), *self.signatures,
                 "--repo", "github.com/" + REPO),
            call("gh", "api", f"repos/{REPO}/releases/tags/v1.2.3", "--jq",
                 ".assets[] | [.name, .state, .digest] | @tsv"),
        ])

    @patch("release.minisign", return_value=b"version:1.2.3\n")
    def test_published_assets_without_digests_stop_without_editing(self, _verify):
        self.output.side_effect = ["", SHA, "https://example.com", "missing metadata"]
        with patch("builtins.print"), self.assertRaisesRegex(SystemExit, "published assets"):
            release.publish(self.folder)
        self.assertEqual(self.output.call_count, 4)
        self.assertEqual(self.output.call_args.args[:3], ("gh", "api", f"repos/{REPO}/releases/tags/v1.2.3"))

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

    @patch("release.minisign", return_value=b"version:1.2.3\n")
    def test_existing_release_or_tag_and_partial_failure_never_edit(self, _verify):
        failure = subprocess.CalledProcessError(1, "gh")
        for responses in (["v1.2.2\nv1.2.3"], ["", failure], ["", "b" * 40], ["", SHA, failure]):
            self.output.reset_mock()
            self.output.side_effect = responses
            with self.subTest(responses=responses), self.assertRaises((SystemExit, subprocess.CalledProcessError)):
                release.publish(self.folder)
            self.assertEqual(self.output.call_count, len(responses))

    def test_missing_key_or_wrong_version_stops_before_tag(self):
        for key in ("", PUBLIC_KEY + "\n", "A" * 56, PUBLIC_KEY[:-1], PUBLIC_KEY + "A"):
            with patch.dict(os.environ, MOGU_UPDATE_PUBLIC_KEY=key), self.assertRaisesRegex(
                    SystemExit, "public key"):
                release.publish(self.folder)
        with patch("release.minisign", side_effect=[b"version:1.2.3", b"version:1.2.2"]):
            with self.assertRaisesRegex(SystemExit, "Wrong signed version"):
                release.publish(self.folder)
        self.signatures[1].unlink()
        with self.assertRaises(SystemExit):
            release.publish(self.folder)
        self.output.assert_not_called()

    def test_signing_requires_clean_assets_and_limits_key_lifetime(self):
        with self.assertRaisesRegex(SystemExit, "Missing MOGU_UPDATE_SECRET_KEY"):
            release.sign(self.folder)
        with patch.dict(os.environ, MOGU_UPDATE_SECRET_KEY="test fixture"), self.assertRaises(
                SystemExit):
            release.sign(self.folder)  # already signed
        for sig in self.signatures:
            sig.unlink()

        def failed_sign(*args):
            self.assertNotIn("MOGU_UPDATE_SECRET_KEY", os.environ)
            self.assertNotIn("test fixture", args)
            self.assertTrue(args[2].is_file())
            raise SystemExit("Signing failed")

        with patch("release.minisign", side_effect=failed_sign) as sign:
            with patch.dict(os.environ, MOGU_UPDATE_SECRET_KEY="test fixture"), self.assertRaisesRegex(
                    SystemExit, "Signing failed"):
                release.sign(self.folder)
        self.assertFalse(sign.call_args.args[2].exists())
        self.output.assert_not_called()

    @unittest.skipUnless(shutil.which("minisign"), "minisign not on PATH")
    def test_real_minisign_roundtrip_and_tamper_detection(self):
        for sig in self.signatures:
            sig.unlink()
        with tempfile.TemporaryDirectory() as temp:
            public = Path(temp) / "test.pub"
            private = Path(temp) / "test.key"
            # Newer minisign uses a different default algorithm.
            help_text = subprocess.run(["minisign", "-h"], stdout=subprocess.PIPE,
                                       stderr=subprocess.STDOUT).stdout
            algorithm = ["-E"] if b"-E " in help_text else []
            release.minisign("-G", *algorithm, "-W", "-p", public, "-s", private)
            os.environ["MOGU_UPDATE_PUBLIC_KEY"] = public.read_text().splitlines()[1]
            os.environ["MOGU_UPDATE_SECRET_KEY"] = private.read_text()
            release.sign(self.folder)
        self.assertNotIn("MOGU_UPDATE_SECRET_KEY", os.environ)
        self.assertEqual(len(release.verified_assets(self.folder, "1.2.3", signed=True)), 6)
        self.signatures[1].write_bytes(self.signatures[0].read_bytes())
        with self.assertRaisesRegex(SystemExit, "Minisign failed"):
            release.publish(self.folder)
        self.output.assert_not_called()
