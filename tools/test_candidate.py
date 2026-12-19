"""Release PR policy, including a hotfix racing the next development cycle."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_candidate as policy
import workflow as wf


def proposal(branch="develop", tag="v0.1.0"):
    return {"base": {"ref": "main", "repo": {"id": 1}},
            "head": {"ref": branch, "repo": {"id": 1}},
            "title": "Mogu " + tag}


class CandidateTests(unittest.TestCase):
    def test_only_develop_or_matching_hotfix_can_release(self):
        for branch in ("develop", "hotfix/v0.1.0"):
            policy.validate(proposal(branch), "v0.1.0", "v0.0.9", ["v0.0.9", "snapshot"])
        fork = proposal()
        fork["head"]["repo"]["id"] = 2
        for pr in (fork, proposal("task/change"), proposal("release/v0.1.0"),
                   proposal("hotfix/v0.0.3"), proposal(tag="v0.1.1")):
            with self.subTest(pr=pr), self.assertRaises(SystemExit):
                policy.validate(pr, "v0.1.0", "v0.0.9", [])

    def test_version_increases_numerically_even_when_the_previous_build_failed(self):
        policy.validate(proposal(tag="v0.0.10"), "v0.0.10", "v0.0.9", ["v0.0.8"])
        for tag in ("v0.0.8", "v0.0.9", "v0.0.10", "v0.0.011", "v0.0.65536", "v256.0.0"):
            with self.subTest(tag=tag), self.assertRaises(SystemExit):
                policy.validate(proposal(tag=tag), tag, "v0.0.10", ["v0.0.8"])
        with self.assertRaises(SystemExit):
            policy.validate(proposal(), "v0.1.0", "v0.0.9", ["v0.1.0"])

    def test_hotfix_cannot_bring_in_pending_development(self):
        with tempfile.TemporaryDirectory() as temp:
            old = Path.cwd()
            try:
                os.chdir(temp)
                with patch.dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1"):
                    wf.git("init", "-q", "--initial-branch=main")
                    wf.git("config", "user.name", "Test")
                    wf.git("config", "user.email", "test@example.invalid")
                    wf.git("commit", "--allow-empty", "-qm", "main")
                    base = wf.git("rev-parse", "HEAD")
                    wf.git("switch", "-qc", "develop")
                    wf.git("commit", "--allow-empty", "-qm", "pending feature")
                    wf.git("update-ref", "refs/remotes/origin/develop", "HEAD")
                    pr = proposal("hotfix/v0.1.0")
                    pr["base"]["sha"] = base
                    with patch.object(wf, "desktop_version", return_value="0.1.0"), \
                            patch.object(wf, "desktop_version_at", return_value="0.0.9"):
                        wf.git("switch", "-q", "--detach", "main")
                        wf.git("commit", "--allow-empty", "-qm", "urgent fix")
                        pr["head"]["sha"] = wf.git("rev-parse", "HEAD")
                        policy.check(pr)
                        wf.git("merge", "--no-edit", "develop")
                        pr["head"]["sha"] = wf.git("rev-parse", "HEAD")
                        with self.assertRaises(SystemExit):
                            policy.check(pr)
                        # CI sees only the remote. A local publisher can be ahead of it.
                        wf.git("branch", "-m", "develop", "pending")
                        with self.assertRaises(SystemExit):
                            policy.check(pr)
                        wf.git("update-ref", "refs/remotes/origin/develop", base)
                        wf.git("branch", "-m", "pending", "develop")
                        with self.assertRaises(SystemExit):
                            policy.check(pr)
                        wf.git("branch", "-m", "develop", "pending")
                        wf.git("update-ref", "-d", "refs/remotes/origin/develop")
                        pr["head"]["sha"] = wf.git("rev-parse", "HEAD^1")
                        policy.check(pr)
            finally:
                os.chdir(old)
