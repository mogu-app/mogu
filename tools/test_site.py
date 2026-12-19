"""Exercise Vercel's ignore command in a temporary Git history."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.name == "posix", "Vercel runs the ignore command in a POSIX shell")
class SiteDeploymentTests(unittest.TestCase):
    def test_deploys_only_site_changes_with_short_history(self):
        config = Path(__file__).resolve().parents[1] / "site" / "vercel.json"
        command = json.loads(config.read_text(encoding="utf-8"))["ignoreCommand"]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "source"
            site = root / "site"
            site.mkdir(parents=True)

            def git(*args):
                return subprocess.check_output(
                    ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com",
                     "-c", "commit.gpgSign=false", *args], cwd=root, text=True
                ).strip()

            def commit(path, content):
                path.write_text(content, encoding="utf-8")
                git("add", ".")
                git("commit", "-qm", "fixture")
                return git("rev-parse", "HEAD")

            def check(previous, expected, cwd=site):
                result = subprocess.run(
                    ["sh", "-c", command], cwd=cwd, capture_output=True, text=True,
                    env={**os.environ, "VERCEL_GIT_PREVIOUS_SHA": previous},
                )
                self.assertEqual(result.returncode, expected, result.stderr)

            # 0 skips deployment. 1 allows it. A missing object must never return 128.
            git("init", "-q")
            first = commit(site / "index.html", "one")
            check("", 1)
            commit(root / "Cargo.toml", "app")
            check(first, 0)
            check("", 0)
            second = commit(site / "index.html", "two")
            commit(root / "Cargo.toml", "new app")
            check(first, 1)
            check(second, 0)
            commit(root / "Cargo.toml", "latest app")
            # The clone contains only app commits. Both earlier deploys are in origin.
            shallow = Path(directory) / "shallow"
            git("clone", "-q", "--depth=2", root.as_uri(), str(shallow))
            check(first, 1, shallow / "site")
            check(second, 0, shallow / "site")
            # If the previous deploy is unavailable even in origin, allow a build.
            check("f" * 40, 1, shallow / "site")
