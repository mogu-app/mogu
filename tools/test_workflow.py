"""Run against disposable repositories. No live credentials or hosted writes."""

import argparse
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
                title="Mogu v0.0.3", headRefName="develop", headRefOid="a" * 40, baseRefName="main",
                reviewDecision="", reviewRequests=[], latestReviews=[], mergeStateStatus="CLEAN",
                statusCheckRollup=[dict(__typename="CheckRun", workflowName=workflow, name=name,
                                        conclusion="SUCCESS", status="COMPLETED") for workflow, name in (
                    ("Rust CI", "Rust (macos-latest)"), ("Rust CI", "Rust (windows-latest)"),
                    ("Release policy", "Release candidate"))])


class GuardTests(unittest.TestCase):
    def test_private_descriptions_are_rejected_before_reading(self):
        for name in ("Docs/Local/plan.md", "docs/local/notes.md", ".ENV", ".Env.test"):
            with self.subTest(name=name), self.assertRaises(SystemExit):
                wf.body(Path(name))

    def test_only_develop_can_publish(self):
        self.assertEqual(wf.task_branch("scroll-month"), "task/scroll-month")
        self.assertEqual(wf.task_branch("17"), "issue/17")
        for name in ("", "../main", "0", "refs/heads/develop", "release/v1.0.0"):
            with self.assertRaises(SystemExit):
                wf.task_branch(name)
        for name in ("", "main", "issue/17", "task/scroll", "release/v0.0.1"):
            with self.subTest(name=name), patch.object(wf, "git", return_value=name), patch.object(wf, "gh") as gh:
                with self.assertRaises(SystemExit):
                    wf.publish(None)
                with self.assertRaises(SystemExit):
                    wf.release(None, None)
                gh.assert_not_called()

    def test_no_other_push_destination(self):
        url = "git@github.com:example/project.git"
        with patch.object(wf, "git", return_value=url):
            self.assertEqual(wf.repository(), "example/project")
        with patch.object(wf, "git", side_effect=[url, url + "\n" + url]):
            with self.assertRaises(SystemExit):
                wf.repository()


    def test_merge_checks_both_jobs_policy_reviews_target_and_exact_head(self):
        pr = ready()
        head = pr["headRefOid"]
        wf.check_merge(pr, head)
        checks = pr["statusCheckRollup"]
        for change in (
            dict(state="MERGED"), dict(isDraft=True), dict(isCrossRepository=True),
            dict(baseRefName="other"), dict(headRefOid="b" * 40), dict(mergeStateStatus="DIRTY"),
            dict(reviewDecision="REVIEW_REQUIRED"), dict(reviewRequests=[{"login": "tester"}]),
            dict(latestReviews=[{"state": "CHANGES_REQUESTED"}]), dict(headRefName="issue/17"),
            dict(headRefName="release/v0.0.3"), dict(headRefName="hotfix/v0.0.2"),
            dict(title="v0.0.3"), dict(title="Mogu v00.0.3"), dict(title="Mogu v0.0.3 extra"),
            dict(statusCheckRollup=checks[1:]), dict(statusCheckRollup=checks[:2]),
            dict(statusCheckRollup=[checks[0], checks[2]]), dict(statusCheckRollup=[]),
            dict(statusCheckRollup=[dict(c, workflowName="Other") for c in checks]),
            dict(statusCheckRollup=checks + [dict(state="PENDING")]),
            dict(statusCheckRollup=checks + [dict(checks[0], conclusion="FAILURE")]),
        ):
            with self.subTest(change=change), self.assertRaises(SystemExit):
                wf.check_merge(dict(pr, **change), head)
        with self.assertRaises(SystemExit):
            wf.check_merge(pr, head[:8])

    def test_auto_delete_must_be_explicitly_disabled(self):
        with patch.object(wf, "output", return_value="false") as api:
            wf.require_develop_retention("example/project")
            api.assert_called_once_with("gh", "api", "--hostname", "github.com",
                                        "repos/example/project", "--jq", ".delete_branch_on_merge")
            for answer in ("true", "", "null"):
                api.return_value = answer
                with self.assertRaisesRegex(SystemExit, "Automatically delete"):
                    wf.require_develop_retention("example/project")

    def test_conflicting_release_prs_and_hotfix_priority(self):
        normal = ready()
        fix = dict(normal, headRefName="hotfix/v0.0.2", title="Mogu v0.0.2", number=124)
        with patch.object(wf, "gh", return_value=json.dumps([normal, fix])) as gh:
            self.assertEqual(wf.open_release("repo", "hotfix/v0.0.2", "v0.0.2"), fix)
            with self.assertRaises(SystemExit):
                wf.open_release("repo", "develop", "v0.0.3")
            for other in (normal, fix, dict(normal, headRefName="release/v0.0.3")):
                gh.return_value = json.dumps([other])
                with self.assertRaises(SystemExit):
                    wf.open_release("repo", "hotfix/v0.0.3", "v0.0.3")

    @unittest.skipUnless(shutil.which("sh"), "Requires a POSIX shell")
    def test_hook_checks_each_destination_including_deletion(self):
        def push(lines):
            return subprocess.run(["sh", str(HOOK)], input=lines, text=True,
                                  capture_output=True).returncode
        branch = "HEAD a refs/heads/develop b\n"
        self.assertNotEqual(push("HEAD a refs/heads/issue/17 b\n"), 0)
        self.assertNotEqual(push("HEAD a refs/heads/task/panel b\n"), 0)
        self.assertNotEqual(push("HEAD a refs/heads/release/v1.0.0 b\n"), 0)
        self.assertNotEqual(push("HEAD a refs/heads/hotfix/v01.0.0 b\n"), 0)
        self.assertEqual(push("HEAD a refs/heads/hotfix/v1.0.0 b\n"), 0)
        self.assertNotEqual(push("(delete) 0 refs/heads/develop c\n"), 0)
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
        self.original = wf.git("rev-parse", "HEAD")
        wf.git("switch", "-qc", "develop")
        wf.git("commit", "--allow-empty", "-qm", "local only")
        self.base = wf.git("rev-parse", "HEAD")
        Path("pending").write_text("untouched", encoding="utf-8")
        stub = patch.object(wf, "repository", return_value="example/project")
        stub.start()
        self.addCleanup(stub.stop)
        with redirect_stdout(StringIO()):
            wf.start("17", self.dest, self.primary)
        os.chdir(self.dest)

    def integrate(self):
        Path("feature").write_text("feature", encoding="utf-8")
        wf.git("add", "feature")
        wf.git("commit", "-qm", "change")
        head = wf.git("rev-parse", "HEAD")
        os.chdir(self.primary)
        wf.git("merge", "--ff-only", "issue/17")
        wf.git("push", "-q", "origin", "develop")
        return head

    def test_desktop_version_requires_workspace_and_one_matching_package(self):
        with self.assertRaisesRegex(SystemExit, "Cargo.toml"):
            wf.desktop_version()
        Path("Cargo.toml").touch()
        desktop = {"name": "mogu-desktop", "version": "0.0.3"}
        other = {"name": "mogu-core", "version": "0.0.1"}
        with patch.object(wf.shutil, "which", return_value="cargo"), patch.object(wf, "output") as run:
            run.return_value = json.dumps({"packages": [other, desktop]})
            self.assertEqual(wf.desktop_version(), "0.0.3")
            run.assert_called_once_with("cargo", "metadata", "--locked", "--no-deps",
                                        "--format-version=1", cwd=Path("."))
            for packages in ([], [other], [desktop, desktop], [{"name": "mogu-desktop"}]):
                run.return_value = json.dumps({"packages": packages})
                with self.subTest(packages=packages), self.assertRaises(SystemExit):
                    wf.desktop_version()

    def test_release_version_mismatch_stops_before_network_or_push(self):
        self.integrate()
        Path("pending").unlink()
        args = SimpleNamespace(version="v0.0.4", body_file=Path("-"))
        with patch.object(wf, "desktop_version", return_value="0.0.3"), \
                patch.object(wf, "fetch") as fetch, patch.object(wf, "gh") as gh, \
                patch.object(wf, "push") as push:
            with self.assertRaisesRegex(SystemExit, "does not match mogu-desktop v0.0.3"):
                wf.release(args, lambda: None)
            fetch.assert_not_called()
            gh.assert_not_called()
            push.assert_not_called()

    @patch.object(wf, "desktop_version", return_value="0.0.3")
    def test_work_is_local_until_develop_publish_and_release_is_explicit(self, version):
        self.assertEqual(wf.git("rev-parse", "HEAD"), self.base)
        self.assertFalse(Path("pending").exists())
        os.chdir(self.primary)
        args = SimpleNamespace(version="v0.0.3", body_file=Path("-"))
        with patch.object(wf, "gh") as gh:
            with self.assertRaises(SystemExit):
                wf.publish(lambda: None)
            Path(".scratch").mkdir()
            Path("pending").rename(".scratch/pending")
            Path("feature").write_text("feature", encoding="utf-8")
            wf.git("add", "feature")
            wf.git("commit", "-qm", "integration")
            wf.publish(lambda: None)
            gh.assert_not_called()
        head = wf.git("rev-parse", "HEAD")
        self.assertEqual(wf.git("rev-parse", "origin/main"), self.original)
        self.assertEqual(wf.git("rev-parse", "origin/develop"), head)
        self.assertEqual(wf.git("ls-remote", "--heads", "origin", "issue/*", "release/*"), "")
        with patch.object(wf, "gh", side_effect=["[]", "url"]) as gh, \
                patch("sys.stdin", StringIO("details")), patch.object(wf, "push") as push, \
                redirect_stdout(StringIO()):
            wf.release(args, lambda: None)
            gh.assert_called_with("example/project", "pr", "create", "--base", "main",
                                  "--head", "develop", "--title", "Mogu v0.0.3",
                                  "--body-file", "-", input="details")
            push.assert_not_called()
        self.assertEqual(wf.git("ls-remote", "--heads", "origin", "release/*"), "")
        with patch.object(wf, "gh", return_value=json.dumps([ready()])) as gh, redirect_stdout(StringIO()):
            wf.release(args, lambda: None)
            self.assertEqual([c.args[2] for c in gh.call_args_list], ["list"])
            version.return_value = "0.0.4"
            args.version = "v0.0.4"
            with self.assertRaises(SystemExit):
                wf.release(args, lambda: None)

    def test_no_push_if_head_changes_and_no_pr_for_unpublished_work(self):
        self.integrate()
        Path("pending").unlink()
        def change():
            wf.git("commit", "--allow-empty", "-qm", "concurrent change")
        with self.assertRaises(SystemExit):
            wf.publish(change)
        self.assertNotEqual(wf.git("rev-parse", "HEAD"), wf.git("rev-parse", "origin/develop"))
        with patch.object(wf, "gh") as gh, patch.object(wf, "desktop_version", return_value="0.0.4"):
            for version in ("latest", "v01.2.3", "v0.0.4"):
                with self.subTest(version=version), self.assertRaises(SystemExit):
                    wf.release(SimpleNamespace(version=version), lambda: None)
            gh.assert_not_called()

    def test_hotfix_starts_and_ships_from_main_without_remote_develop(self):
        parser = argparse.ArgumentParser()
        wf.commands(parser.add_subparsers(dest="action"))
        args = parser.parse_args(["start", "--hotfix", "v0.0.3"])
        with self.assertRaises(SystemExit):
            wf.start("v00.0.3", None, self.primary, hotfix=True)
        with redirect_stdout(StringIO()):
            wf.run(args, self.primary, None)
        os.chdir(self.primary.with_name("clone-hotfix-v0.0.3"))
        self.assertEqual(wf.git("rev-parse", "HEAD"), self.original)
        self.assertEqual(wf.git("branch", "--show-current"), "hotfix/v0.0.3")
        with self.assertRaises(SystemExit):
            wf.publish(None)
        Path("fix").write_text("fix", encoding="utf-8")
        wf.git("add", "fix")
        wf.git("commit", "-qm", "urgent fix")
        head = wf.git("rev-parse", "HEAD")
        args = parser.parse_args(["pr", "create", "v0.0.3", "--body-file", "-"])
        with patch.object(wf, "desktop_version", return_value="0.0.3"), \
                patch.object(wf, "gh", side_effect=["[]", "url"]) as gh, \
                patch("sys.stdin", StringIO("fix details")), redirect_stdout(StringIO()):
            with self.assertRaisesRegex(SystemExit, "Hotfix branch"):
                wf.release(SimpleNamespace(version="v0.0.4"), None)
            with self.assertRaisesRegex(SystemExit, "pending"):
                wf.run(args, self.primary, lambda: Path("untracked").touch())
            Path("untracked").unlink()
            gh.assert_not_called()
            wf.run(args, self.primary, lambda: None)
            gh.assert_called_with("example/project", "pr", "create", "--base", "main",
                                  "--head", "hotfix/v0.0.3", "--title", "Mogu v0.0.3",
                                  "--body-file", "-", input="fix details")
        self.assertEqual(wf.git("rev-parse", "origin/hotfix/v0.0.3"), head)
        self.assertEqual(wf.git("ls-remote", "--heads", "origin", "develop", "release/*"), "")
        pr = dict(ready(), headRefName="hotfix/v0.0.3", headRefOid=head)
        with patch.object(wf, "desktop_version", return_value="0.0.3"), \
                patch.object(wf, "gh", side_effect=[json.dumps([pr]), "merged"]) as gh, \
                patch.object(wf, "require_available_release") as available, \
                patch.object(wf, "require_develop_retention") as retention, redirect_stdout(StringIO()):
            wf.merge("example/project", pr, head)
            available.assert_called_once_with("example/project", "v0.0.3")
            retention.assert_not_called()
            gh.assert_called_with("example/project", "pr", "merge", "123", "--squash",
                                  "--match-head-commit", head)
        self.assertEqual(wf.git("rev-parse", "origin/main"), self.original)

    def test_hotfix_rejects_unpublished_develop_before_pushing(self):
        with redirect_stdout(StringIO()):
            wf.start("v0.0.3", self.primary.parent / "urgent", self.primary, hotfix=True)
        os.chdir(self.primary.parent / "urgent")
        wf.git("merge", "--ff-only", "develop")
        wf.git("commit", "--allow-empty", "-qm", "fix")
        args = SimpleNamespace(version="v0.0.3", body_file=Path("-"))
        with patch.object(wf, "desktop_version", return_value="0.0.3"), \
                patch.object(wf, "push") as push, patch.object(wf, "gh") as gh:
            with self.assertRaisesRegex(SystemExit, "origin/main"):
                wf.release(args, lambda: None)
            push.assert_not_called()
            gh.assert_not_called()

    def test_merge_uses_reviewed_snapshot_and_requires_retention(self):
        head = self.integrate()
        pr = dict(ready(), headRefOid=head)
        # A different local checkout must not determine the release version.
        wf.git("switch", "-q", "main")
        self.assertFalse(Path("feature").exists())

        def version(root):
            self.assertEqual((root / "feature").read_text(encoding="utf-8"), "feature")
            return "0.0.3"

        with patch.object(wf, "desktop_version", side_effect=version), \
                patch.object(wf, "gh", return_value=json.dumps([pr])) as gh, \
                patch.object(wf, "require_available_release") as available, \
                patch.object(wf, "require_develop_retention") as retention, redirect_stdout(StringIO()):
            retention.side_effect = SystemExit("auto delete")
            with self.assertRaisesRegex(SystemExit, "auto delete"):
                wf.merge("example/project", pr, head)
            self.assertEqual([c.args[2] for c in gh.call_args_list], ["list"])
            retention.side_effect = None
            available.side_effect = SystemExit("release or draft already exists")
            with self.assertRaisesRegex(SystemExit, "draft"):
                wf.merge("example/project", pr, head)
            self.assertTrue(all(c.args[2] == "list" for c in gh.call_args_list))
            available.side_effect = None
            wf.merge("example/project", pr, head)
            retention.assert_called_with("example/project")
            gh.assert_called_with("example/project", "pr", "merge", "123", "--squash",
                                  "--match-head-commit", head)

    def test_merge_rejects_bad_version_existing_tag_and_remote_advance(self):
        head = self.integrate()
        pr = dict(ready(), headRefOid=head)
        with patch.object(wf, "gh") as gh, patch.object(wf, "desktop_version", return_value="0.0.4"):
            with self.assertRaisesRegex(SystemExit, "does not match"):
                wf.merge("example/project", pr, head)
            wf.git("push", "-q", "origin", head + ":refs/tags/v0.0.3")
            with self.assertRaisesRegex(SystemExit, "already has a tag"):
                wf.merge("example/project", pr, head)
            wf.git("commit", "--allow-empty", "-qm", "advance")
            wf.git("push", "-q", "origin", "develop")
            with self.assertRaisesRegex(SystemExit, "published head"):
                wf.merge("example/project", pr, head)
            gh.assert_not_called()

    def test_next_release_requires_sync_after_squash(self):
        head = self.integrate()
        Path("pending").unlink()
        wf.git("switch", "-q", "main")
        wf.git("merge", "--squash", "develop")
        wf.git("commit", "-qm", "squash")
        wf.git("push", "-q", "origin", "main")
        wf.git("switch", "-q", "develop")
        with self.assertRaisesRegex(SystemExit, "origin/main"):
            wf.merge("example/project", dict(ready(), headRefOid=head), head)
        with self.assertRaises(SystemExit):
            wf.publish(lambda: None)
        wf.git("merge", "--no-edit", "origin/main")
        self.assertEqual(wf.git("diff", "--name-only", head), "")
        wf.publish(lambda: None)

    def test_local_finish_only_removes_clean_integrated_folder_without_network(self):
        wf.git("commit", "--allow-empty", "-qm", "offline")
        head = wf.git("rev-parse", "HEAD")
        os.chdir(self.primary)
        with patch.object(wf, "fetch") as fetch:
            with self.assertRaises(SystemExit):
                wf.finish("17", self.primary, local_only=True)
            wf.git("merge", "--ff-only", "issue/17")
            note = self.dest / ".scratch" / "keep"
            note.parent.mkdir()
            note.touch()
            with self.assertRaises(SystemExit):
                wf.finish("17", self.primary, local_only=True)
            self.assertTrue(note.exists())
            note.unlink()
            wf.finish("17", self.primary, local_only=True)
            fetch.assert_not_called()
        self.assertFalse(self.dest.exists())
        self.assertEqual(wf.git("rev-parse", "issue/17"), head)
        self.assertEqual(wf.git("rev-parse", "develop"), head)

    def test_finish_after_integration_removes_exact_ref_and_its_config(self):
        self.integrate()
        wf.git("config", "branch.issue/17.remote", "origin")
        wf.git("config", "branch.issue/170.remote", "origin")
        wf.finish("17", self.primary)
        self.assertFalse(self.dest.exists())
        self.assertEqual(wf.git("branch", "--list", "issue/17"), "")
        self.assertNotIn("branch.issue/17.remote", wf.git("config", "--local", "--name-only", "-l"))
        self.assertEqual(wf.git("config", "branch.issue/170.remote"), "origin")
        self.assertEqual(Path("pending").read_text(encoding="utf-8"), "untouched")

    def test_finish_requires_verified_result_and_unchanged_branch(self):
        self.integrate()
        wf.git("-C", str(self.dest), "commit", "--allow-empty", "-qm", "later")
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        self.assertTrue(self.dest.exists())
        self.assertEqual(wf.git("log", "-1", "--format=%s", "issue/17"), "later")

    def test_finish_keeps_locked_or_duplicate_checkouts(self):
        self.integrate()
        wf.git("worktree", "lock", str(self.dest))
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        wf.git("worktree", "unlock", str(self.dest))
        duplicate = self.primary.parent / "duplicate"
        wf.git("worktree", "add", "--force", str(duplicate), "issue/17")
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        self.assertTrue(self.dest.exists())
        self.assertTrue(duplicate.exists())

    def test_finish_preserves_files_masked_by_index_flags(self):
        self.integrate()
        feature = self.dest / "feature"
        for flag in ("assume-unchanged", "skip-worktree"):
            with self.subTest(flag=flag):
                wf.git("-C", str(self.dest), "update-index", "--" + flag, "feature")
                feature.write_text("local change", encoding="utf-8")
                self.assertEqual(wf.git("-C", str(self.dest), "status", "--porcelain"), "")
                with self.assertRaises(SystemExit):
                    wf.finish("17", self.primary)
                self.assertEqual(feature.read_text(encoding="utf-8"), "local change")
                wf.git("-C", str(self.dest), "update-index", "--no-" + flag, "feature")
                wf.git("-C", str(self.dest), "restore", "feature")

    def test_finish_rejects_case_only_branch_rename(self):
        head = self.integrate()
        wf.git("-C", str(self.dest), "branch", "-m", "temporary")
        wf.git("-C", str(self.dest), "branch", "-m", "ISSUE/17")
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        self.assertEqual(wf.git("-C", str(self.dest), "symbolic-ref", "HEAD"), "refs/heads/ISSUE/17")
        self.assertEqual(wf.git("-C", str(self.dest), "rev-parse", "HEAD"), head)

    def test_finish_preserves_branch_in_detached_bisect(self):
        wf.git("commit", "--allow-empty", "-qm", "first")
        head = self.integrate()
        wf.git("-C", str(self.dest), "bisect", "start", "HEAD", self.base)
        self.assertEqual(wf.git("-C", str(self.dest), "branch", "--show-current"), "")
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        self.assertEqual(wf.git("rev-parse", "issue/17"), head)

    def test_finish_preserves_late_commit_after_worktree_removal(self):
        self.integrate()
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
                wf.finish("17", self.primary)
        self.assertEqual(wf.git("rev-parse", "issue/17"), later)

    def test_finish_requires_merger_and_preserves_local_content(self):
        self.integrate()
        wf.git("config", "status.showUntrackedFiles", "no")
        for name in ("untracked", "feature"):
            path = self.dest / name
            path.write_text("preserve", encoding="utf-8")
            with self.assertRaises(SystemExit):
                wf.finish("17", self.primary)
            self.assertEqual(path.read_text(encoding="utf-8"), "preserve")
            if name == "feature":
                wf.git("-C", str(self.dest), "restore", "feature")
            else:
                path.unlink()
        note = self.dest / ".scratch" / "note"
        note.parent.mkdir()
        note.touch()
        with self.assertRaises(SystemExit):
            wf.finish("17", self.primary)
        self.assertTrue(note.exists())
        note.unlink()
        note.parent.rmdir()
        wf.finish("17", self.primary)
        self.assertFalse(self.dest.exists())
        self.assertEqual(Path("pending").read_text(encoding="utf-8"), "untouched")
