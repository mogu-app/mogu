"""Run against disposable repositories. No live credentials or hosted writes."""

from contextlib import redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import workflow as wf

HOOK = Path(__file__).resolve().parents[1] / ".githooks" / "pre-push"


def ready():
    return dict(number=123, url="https://github.com/example/project/pull/123",
                state="OPEN", isDraft=False, isCrossRepository=False,
                headRefName="issue/17", headRefOid="a" * 40, baseRefName="main",
                closingIssuesReferences=[dict(url="https://github.com/example/project/issues/17")],
                reviewDecision="", reviewRequests=[], latestReviews=[], mergeStateStatus="CLEAN",
                statusCheckRollup=[dict(__typename="CheckRun", workflowName="Rust CI", name=name,
                                        conclusion="SUCCESS", status="COMPLETED") for name in wf.JOBS])


class GuardTests(unittest.TestCase):
    def test_private_descriptions_are_rejected_before_reading(self):
        for name in ("Docs/Local/plan.md", "docs/local/notes.md", ".ENV", ".Env.test"):
            with self.subTest(name=name), self.assertRaises(SystemExit):
                wf.body(Path(name))

    def test_branches_and_main_guard(self):
        for name in ("issue/17", "issue/17-tools", "dev/issue-17-workflow"):
            self.assertEqual(wf.branch_issue(name), 17)
        for name in ("", "main", "issue/0", "dev/main", "issue/17/extra", "issue/latest"):
            with self.assertRaises(SystemExit):
                wf.branch_issue(name)
        with patch.object(wf, "git", return_value="main"), patch.object(wf, "gh") as gh:
            with self.assertRaises(SystemExit):
                wf.publish(None, None)
            gh.assert_not_called()

    def test_no_other_push_destination(self):
        url = "git@github.com:example/project.git"
        with patch.object(wf, "git", return_value=url):
            self.assertEqual(wf.repository(), "example/project")
        with patch.object(wf, "git", side_effect=[url, url + "\n" + url]):
            with self.assertRaises(SystemExit):
                wf.repository()

    def test_closed_issue_and_pull_request_are_not_work_items(self):
        for item in (dict(number=17, state="closed"),
                     dict(number=17, state="open", pull_request={})):
            with patch.object(wf, "output", return_value=json.dumps(item)):
                with self.assertRaises(SystemExit):
                    wf.open_issue("example/project", 17)

    def test_merge_checks_both_jobs_reviews_target_and_exact_head(self):
        pr = ready()
        head = pr["headRefOid"]
        self.assertEqual(wf.check_merge(pr, head), 17)
        checks = pr["statusCheckRollup"]
        for change in (
            dict(state="MERGED"), dict(isDraft=True), dict(isCrossRepository=True),
            dict(baseRefName="other"), dict(headRefOid="b" * 40), dict(mergeStateStatus="DIRTY"),
            dict(reviewDecision="REVIEW_REQUIRED"), dict(reviewRequests=[{"login": "tester"}]),
            dict(latestReviews=[{"state": "CHANGES_REQUESTED"}]), dict(closingIssuesReferences=[]),
            dict(closingIssuesReferences=[dict(url="https://github.com/other/repo/issues/17")]),
            dict(statusCheckRollup=checks[:1]), dict(statusCheckRollup=[]),
            dict(statusCheckRollup=[dict(c, workflowName="Other") for c in checks]),
            dict(statusCheckRollup=checks + [dict(state="PENDING")]),
            dict(statusCheckRollup=checks + [dict(checks[0], conclusion="FAILURE")]),
        ):
            with self.subTest(change=change), self.assertRaises(SystemExit):
                wf.check_merge(dict(pr, **change), head)
        with patch.object(wf, "open_issue"), patch.object(wf, "gh") as gh, redirect_stdout(StringIO()):
            wf.merge("example/project", pr, head)
            gh.assert_called_once_with("example/project", "pr", "merge", "123", "--squash",
                                       "--match-head-commit", head)

    @unittest.skipUnless(shutil.which("sh"), "Requires a POSIX shell")
    def test_hook_checks_each_destination_including_deletion(self):
        def push(lines):
            return subprocess.run(["sh", str(HOOK)], input=lines, text=True,
                                  capture_output=True).returncode
        branch = "HEAD a refs/heads/issue/17 b\n"
        self.assertEqual(push(branch), 0)
        self.assertNotEqual(push(branch + "HEAD a refs/heads/main c\n"), 0)
        self.assertNotEqual(push("(delete) 0 refs/heads/main c\n"), 0)


class LocalWorkflowTests(unittest.TestCase):
    def setUp(self):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(home.name)
        self.primary = Path.cwd() / "clone"
        self.dest = Path.cwd() / "issue 17"
        env = patch.dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
        env.start()
        self.addCleanup(env.stop)
        wf.git("init", "--quiet", "--bare", "--initial-branch=main", "origin.git")
        wf.git("init", "--quiet", "--initial-branch=main", "clone")
        os.chdir(self.primary)
        wf.git("config", "user.name", "Test")
        wf.git("config", "user.email", "test@example.invalid")
        wf.git("remote", "add", "origin", str(self.primary.parent / "origin.git"))
        Path(".gitignore").write_text(".scratch/\n", encoding="utf-8")
        wf.git("add", ".gitignore")
        wf.git("commit", "-qm", "base")
        wf.git("push", "-q", "origin", "main")
        self.base = wf.git("rev-parse", "HEAD")
        wf.git("commit", "--allow-empty", "-qm", "local only")
        Path("pending").write_text("untouched", encoding="utf-8")
        for name, value in (("repository", "example/project"),
                            ("open_issue", dict(title="Demo", html_url="test"))):
            stub = patch.object(wf, name, return_value=value)
            stub.start()
            self.addCleanup(stub.stop)
        with redirect_stdout(StringIO()):
            wf.start(17, self.dest, self.primary)
        os.chdir(self.dest)

    def test_start_uses_origin_and_publish_pushes_only_branch(self):
        self.assertEqual(wf.git("rev-parse", "HEAD"), self.base)
        self.assertFalse(Path("pending").exists())
        args = SimpleNamespace(body_file=Path("-"), title=None)
        with patch.object(wf, "gh", side_effect=["[]", "url"]) as gh, \
                patch("sys.stdin", StringIO("details")), redirect_stdout(StringIO()):
            with self.assertRaises(SystemExit):
                wf.publish(args, lambda: None)
            Path("feature").write_text("change", encoding="utf-8")
            with self.assertRaises(SystemExit):
                wf.publish(args, lambda: None)
            wf.git("add", "feature")
            wf.git("commit", "-qm", "feature")
            wf.publish(args, lambda: None)
            self.assertIn("Closes #17", gh.call_args.kwargs["input"])
            self.assertIn("issue/17", gh.call_args.args)
        self.assertEqual(wf.git("rev-parse", "origin/main"), self.base)
        self.assertEqual(wf.git("rev-parse", "origin/issue/17"), wf.git("rev-parse", "HEAD"))
        with patch.object(wf, "gh", side_effect=[json.dumps([ready()]), json.dumps(ready())]) as gh, \
                redirect_stdout(StringIO()):
            wf.publish(args, lambda: None)
            self.assertEqual([c.args[2] for c in gh.call_args_list], ["list", "view"])

    def merged_pr(self, squash=True):
        Path("feature").write_text("feature", encoding="utf-8")
        wf.git("add", "feature")
        wf.git("commit", "-qm", "change")
        head = wf.git("rev-parse", "HEAD")
        os.chdir(self.primary)
        if squash:
            wf.git("merge", "--squash", "issue/17")
            wf.git("commit", "-qm", "squash")
        else:
            wf.git("merge", "--no-ff", "-qm", "merge", "issue/17")
        wf.git("push", "-q", "origin", "main")
        return dict(ready(), headRefOid=head, state="MERGED",
                    mergeCommit={"oid": wf.git("rev-parse", "HEAD")})

    def test_finish_after_squash_removes_exact_ref_and_its_config(self):
        pr = self.merged_pr()
        self.assertIn(pr["headRefOid"], wf.git("rev-list", "origin/main..issue/17"))
        wf.git("config", "branch.issue/17.remote", "origin")
        wf.git("config", "branch.issue/170.remote", "origin")
        wf.finish(pr, self.primary)
        self.assertFalse(self.dest.exists())
        self.assertEqual(wf.git("branch", "--list", "issue/17"), "")
        self.assertNotIn("branch.issue/17.remote", wf.git("config", "--local", "--name-only", "-l"))
        self.assertEqual(wf.git("config", "branch.issue/170.remote"), "origin")
        self.assertEqual(Path("pending").read_text(encoding="utf-8"), "untouched")

    def test_finish_requires_verified_result_and_unchanged_branch(self):
        pr = self.merged_pr()
        for bad in (None, {}, {"oid": "HEAD"}, {"oid": pr["headRefOid"]}):
            with self.subTest(result=bad), self.assertRaises(SystemExit):
                wf.finish(dict(pr, mergeCommit=bad), self.primary)
        wf.git("-C", str(self.dest), "commit", "--allow-empty", "-qm", "later")
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        self.assertTrue(self.dest.exists())
        self.assertEqual(wf.git("log", "-1", "--format=%s", "issue/17"), "later")

    def test_finish_keeps_locked_or_duplicate_checkouts(self):
        pr = self.merged_pr()
        wf.git("worktree", "lock", str(self.dest))
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        wf.git("worktree", "unlock", str(self.dest))
        duplicate = self.primary.parent / "duplicate"
        wf.git("worktree", "add", "--force", str(duplicate), "issue/17")
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        self.assertTrue(self.dest.exists())
        self.assertTrue(duplicate.exists())

    def test_finish_preserves_files_masked_by_index_flags(self):
        pr = self.merged_pr()
        feature = self.dest / "feature"
        for flag in ("assume-unchanged", "skip-worktree"):
            with self.subTest(flag=flag):
                wf.git("-C", str(self.dest), "update-index", "--" + flag, "feature")
                feature.write_text("local change", encoding="utf-8")
                self.assertEqual(wf.git("-C", str(self.dest), "status", "--porcelain"), "")
                with self.assertRaises(SystemExit):
                    wf.finish(pr, self.primary)
                self.assertEqual(feature.read_text(encoding="utf-8"), "local change")
                wf.git("-C", str(self.dest), "update-index", "--no-" + flag, "feature")
                wf.git("-C", str(self.dest), "restore", "feature")

    def test_finish_rejects_case_only_branch_rename(self):
        pr = self.merged_pr()
        wf.git("-C", str(self.dest), "branch", "-m", "temporary")
        wf.git("-C", str(self.dest), "branch", "-m", "ISSUE/17")
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        self.assertEqual(wf.git("-C", str(self.dest), "symbolic-ref", "HEAD"), "refs/heads/ISSUE/17")
        self.assertEqual(wf.git("-C", str(self.dest), "rev-parse", "HEAD"), pr["headRefOid"])

    def test_finish_preserves_branch_in_detached_bisect(self):
        wf.git("commit", "--allow-empty", "-qm", "first")
        pr = self.merged_pr()
        wf.git("-C", str(self.dest), "bisect", "start", "HEAD", self.base)
        self.assertEqual(wf.git("-C", str(self.dest), "branch", "--show-current"), "")
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        self.assertEqual(wf.git("rev-parse", "issue/17"), pr["headRefOid"])

    def test_finish_preserves_late_commit_after_worktree_removal(self):
        pr = self.merged_pr()
        wf.git("worktree", "remove", str(self.dest))
        wf.git("commit", "--allow-empty", "-qm", "later")
        later = wf.git("rev-parse", "HEAD")
        git = wf.git

        def advance_before_delete(*args):
            if args[0] == "update-ref":
                git("update-ref", "refs/heads/issue/17", later)
            return git(*args)

        with patch.object(wf, "git", side_effect=advance_before_delete):
            with self.assertRaises(subprocess.CalledProcessError):
                wf.finish(pr, self.primary)
        self.assertEqual(wf.git("rev-parse", "issue/17"), later)

    def test_finish_requires_merger_and_preserves_local_content(self):
        pr = self.merged_pr(squash=False)
        with self.assertRaises(SystemExit):
            wf.finish(dict(pr, state="OPEN"), self.primary)
        wf.git("config", "status.showUntrackedFiles", "no")
        for name in ("untracked", "feature"):
            path = self.dest / name
            path.write_text("preserve", encoding="utf-8")
            with self.assertRaises(SystemExit):
                wf.finish(pr, self.primary)
            self.assertEqual(path.read_text(encoding="utf-8"), "preserve")
            if name == "feature":
                wf.git("-C", str(self.dest), "restore", "feature")
            else:
                path.unlink()
        note = self.dest / ".scratch" / "note"
        note.parent.mkdir()
        note.touch()
        with self.assertRaises(SystemExit):
            wf.finish(pr, self.primary)
        self.assertTrue(note.exists())
        note.unlink()
        note.parent.rmdir()
        wf.finish(pr, self.primary)
        self.assertFalse(self.dest.exists())
        self.assertEqual(Path("pending").read_text(encoding="utf-8"), "untouched")
