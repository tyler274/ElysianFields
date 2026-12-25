#!/usr/bin/env python3
"""Unit tests for scripts/check_pr_traceability.py."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import check_pr_traceability

SCRIPT_PATH = Path(__file__).resolve().parent / "check_pr_traceability.py"

VALID_PR_BODY = """\
<!-- Leading comment mentioning DAB-<n> is ignored. -->
## Summary
Add PR traceability template, validator, and Game CI workflow.
Refs DAB-1310

## Motivation & Linear Traceability
Tracks Milestone G19.1 under Linear ticket DAB-1310.

## Changes
- Added `.github/PULL_REQUEST_TEMPLATE.md`
- Added `scripts/check_pr_traceability.py` and unit tests
- Added `.github/workflows/ef-game-ci.yml`

## Verification
- Verified cursor movement and neon glow prose do not trigger trailer checks.
- Ran Python unittest discovery and clean-room wall check.

## Risks & Rollback
Low risk; revert the single commit to roll back CI checks.

## Follow-ups
None.
"""


def _git(repo: Path, *args: str) -> str:
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Test User",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "Test User",
        "GIT_COMMITTER_EMAIL": "test@example.com",
    }
    proc = subprocess.run(
        ["git", *args],
        cwd=str(repo),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=True,
    )
    return proc.stdout.strip()


def _init_temp_repo_with_commits(repo: Path, messages: list[str]) -> str:
    _git(repo, "init", "-b", "main")
    readme = repo / "README.md"
    readme.write_text("base\n", encoding="utf-8")
    _git(repo, "add", "README.md")
    _git(repo, "commit", "-m", "chore: initial commit")
    base_sha = _git(repo, "rev-parse", "HEAD")

    for idx, message in enumerate(messages, start=1):
        readme.write_text(f"change {idx}\n", encoding="utf-8")
        _git(repo, "add", "README.md")
        _git(repo, "commit", "-m", message)

    head_sha = _git(repo, "rev-parse", "HEAD")
    return f"{base_sha}..{head_sha}"


class TestCheckPrTraceability(unittest.TestCase):
    def test_valid_pr_body_passes(self) -> None:
        errors = check_pr_traceability.validate_pr_body(VALID_PR_BODY)
        self.assertEqual(errors, [])

    def test_valid_fixes_tyl_reference_passes(self) -> None:
        body = VALID_PR_BODY.replace("Refs DAB-1310", "Fixes TYL-42")
        self.assertEqual(check_pr_traceability.validate_pr_body(body), [])

    def test_valid_closes_dab_reference_passes(self) -> None:
        body = VALID_PR_BODY.replace("Refs DAB-1310", "Closes DAB-99")
        self.assertEqual(check_pr_traceability.validate_pr_body(body), [])

    def test_missing_or_empty_body_fails(self) -> None:
        self.assertTrue(check_pr_traceability.validate_pr_body(""))
        self.assertTrue(check_pr_traceability.validate_pr_body("   \n\t  "))

    def test_missing_section_fails(self) -> None:
        body = VALID_PR_BODY.replace(
            "## Risks & Rollback\nLow risk; revert the single commit to roll back CI checks.\n\n",
            "",
        )
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Risks & Rollback" in e and "Missing" in e for e in errors), errors)

    def test_duplicate_section_fails(self) -> None:
        body = VALID_PR_BODY + "\n## Follow-ups\nExtra section.\n"
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Duplicate" in e and "Follow-ups" in e for e in errors), errors)

    def test_out_of_order_sections_fails(self) -> None:
        body = VALID_PR_BODY.replace(
            "## Changes\n- Added `.github/PULL_REQUEST_TEMPLATE.md`\n"
            "- Added `scripts/check_pr_traceability.py` and unit tests\n"
            "- Added `.github/workflows/ef-game-ci.yml`\n\n"
            "## Verification\n- Verified cursor movement and neon glow prose do not trigger trailer checks.\n"
            "- Ran Python unittest discovery and clean-room wall check.",
            "## Verification\n- Ran checks.\n\n## Changes\n- Edited files.",
        )
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("out of order" in e for e in errors), errors)

    def test_heading_inside_fenced_code_block_ignored(self) -> None:
        body = VALID_PR_BODY.replace(
            "None.",
            "```markdown\n## Summary\nExample heading in code block.\n```",
        )
        self.assertEqual(check_pr_traceability.validate_pr_body(body), [])

    def test_empty_section_with_only_comments_fails(self) -> None:
        body = VALID_PR_BODY.replace(
            "None.",
            "<!-- Fill this in later -->\n   \n",
        )
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Follow-ups" in e and "empty" in e for e in errors), errors)

    def test_missing_ticket_reference_fails(self) -> None:
        body = VALID_PR_BODY.replace("Refs DAB-1310", "Tracks DAB-1310")
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Linear ticket reference" in e for e in errors), errors)

    def test_ticket_reference_only_in_comment_fails(self) -> None:
        body = VALID_PR_BODY.replace("Refs DAB-1310", "<!-- Refs DAB-1310 -->")
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Linear ticket reference" in e for e in errors), errors)

    def test_unreplaced_placeholders_fail(self) -> None:
        for token in ("DAB-<n>", "TYL-<n>", "<TODO>", "TBD"):
            with self.subTest(token=token):
                body = VALID_PR_BODY.replace("None.", f"Follow-up: {token}")
                errors = check_pr_traceability.validate_pr_body(body)
                self.assertTrue(any("placeholder" in e for e in errors), errors)

    def test_ai_attribution_in_pr_body_fails(self) -> None:
        cases = (
            "Co-Authored-By: Helper <noreply@example.com>",
            "co-authored-by: Assistant <a@b.com>",
            "Generated by an automated tool",
            "This change was AI-assisted during review.",
            "Assisted-By: Gemini Pro",
            "Model: neon-high",
            "Signed-Off-By: Claude <noreply@anthropic.com>",
        )
        for line in cases:
            with self.subTest(line=line):
                body = VALID_PR_BODY.replace("None.", line)
                errors = check_pr_traceability.validate_pr_body(body)
                self.assertTrue(any("disallowed" in e for e in errors), errors)

    def test_ai_attribution_in_html_comment_still_fails(self) -> None:
        body = VALID_PR_BODY + "\n<!-- Co-Authored-By: Bot <bot@example.com> -->\n"
        errors = check_pr_traceability.validate_pr_body(body)
        self.assertTrue(any("Co-Authored-By" in e for e in errors), errors)

    def test_commit_range_clean_and_dirty_temp_repo(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            clean_repo = Path(tmp) / "clean"
            clean_repo.mkdir()
            clean_range = _init_temp_repo_with_commits(
                clean_repo,
                ["feat(ci): add traceability check (DAB-1310)"],
            )
            self.assertEqual(
                check_pr_traceability.check_commits_range(clean_range, repo_dir=clean_repo),
                [],
            )

            dirty_repo = Path(tmp) / "dirty"
            dirty_repo.mkdir()
            dirty_range = _init_temp_repo_with_commits(
                dirty_repo,
                [
                    "feat(ci): valid commit (DAB-1310)",
                    "chore: bad commit\n\nCo-Authored-By: Bot <bot@example.com>",
                    "fix: another bad\n\nGenerated by assistant",
                ],
            )
            errors = check_pr_traceability.check_commits_range(dirty_range, repo_dir=dirty_repo)
            self.assertTrue(any("Co-Authored-By" in e for e in errors), errors)
            self.assertTrue(any("Generated by" in e for e in errors), errors)

    def test_commit_range_failure_mocked(self) -> None:
        fake = subprocess.CompletedProcess(
            args=["git", "log"],
            returncode=128,
            stdout="",
            stderr="fatal: bad revision",
        )
        with mock.patch("check_pr_traceability.subprocess.run", return_value=fake):
            errors = check_pr_traceability.check_commits_range("bad..range")
        self.assertEqual(len(errors), 1)
        self.assertIn("Failed to read commits", errors[0])

    def test_cli_body_file_and_env_var(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            body_path = Path(tmp) / "pr.md"
            body_path.write_text(VALID_PR_BODY, encoding="utf-8")

            proc_file = subprocess.run(
                [sys.executable, str(SCRIPT_PATH), "--body-file", str(body_path)],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                check=False,
            )
            self.assertEqual(proc_file.returncode, 0, proc_file.stderr)
            self.assertEqual(
                proc_file.stdout.strip(),
                "OK: PR traceability & hygiene checks passed.",
            )

            env = {**os.environ, "PR_BODY": VALID_PR_BODY}
            env.pop("COMMITS_RANGE", None)
            proc_env = subprocess.run(
                [sys.executable, str(SCRIPT_PATH)],
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                check=False,
            )
            self.assertEqual(proc_env.returncode, 0, proc_env.stderr)
            self.assertEqual(
                proc_env.stdout.strip(),
                "OK: PR traceability & hygiene checks passed.",
            )

    def test_cli_missing_body_exits_nonzero(self) -> None:
        env = {k: v for k, v in os.environ.items() if k not in ("PR_BODY", "COMMITS_RANGE")}
        proc = subprocess.run(
            [sys.executable, str(SCRIPT_PATH)],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            check=False,
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("PR body is missing or empty", proc.stderr)


if __name__ == "__main__":
    unittest.main()
