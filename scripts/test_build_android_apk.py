#!/usr/bin/env python3
"""Unit tests for scripts/build_android_apk.sh."""

from __future__ import annotations

import os
import pathlib
import subprocess
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
SCRIPT = REPO_ROOT / "scripts" / "build_android_apk.sh"
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release-and-deploy-gcp.yml"


class BuildAndroidApkScriptTests(unittest.TestCase):
    def test_bash_syntax_and_executable_bit(self) -> None:
        self.assertTrue(SCRIPT.is_file())
        self.assertTrue(os.access(SCRIPT, os.X_OK), "script must be executable")
        res = subprocess.run(
            ["bash", "-n", str(SCRIPT)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, res.stderr)

    def test_dry_run_plan_output_release_and_debug(self) -> None:
        res_rel = subprocess.run(
            ["bash", str(SCRIPT), "--dry-run", "--release", "--output", "dist/android-apk/app.apk"],
            capture_output=True,
            text=True,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin")},
            check=False,
        )
        self.assertEqual(res_rel.returncode, 0, res_rel.stderr)
        self.assertIn("DRY RUN: build_android_apk.sh", res_rel.stdout)
        self.assertIn("aarch64-linux-android", res_rel.stdout)
        self.assertIn("dist/android-apk/app.apk.sha256", res_rel.stdout)
        self.assertIn("missing-signing-env", res_rel.stdout)

        res_dbg = subprocess.run(
            ["bash", str(SCRIPT), "--dry-run", "--debug", "dist/android-apk/dbg.apk"],
            capture_output=True,
            text=True,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin")},
            check=False,
        )
        self.assertEqual(res_dbg.returncode, 0, res_dbg.stderr)
        self.assertIn("unsigned-debug", res_dbg.stdout)
        self.assertIn("profile : debug", res_dbg.stdout)

    def test_check_prereqs_fails_closed_without_sdk_or_tools(self) -> None:
        minimal_env = {"PATH": ""}
        res = subprocess.run(
            ["/usr/bin/env", "bash", str(SCRIPT), "--check-prereqs"],
            capture_output=True,
            text=True,
            env=minimal_env,
            check=False,
        )
        # Fallback if /usr/bin/env bash can't resolve bash under empty PATH.
        if res.returncode == 127:
            bash_bin = subprocess.check_output(["which", "bash"], text=True).strip()
            res = subprocess.run(
                [bash_bin, str(SCRIPT), "--check-prereqs"],
                capture_output=True,
                text=True,
                env={"PATH": ""},
                check=False,
            )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("MISSING:", res.stderr)

    def test_rejects_traversal_and_invalid_output_paths(self) -> None:
        for bad_path in (
            "../evil.apk",
            "dist/../evil.apk",
            "/tmp/evil.apk",
            "dist\\evil.apk",
            "",
        ):
            res = subprocess.run(
                ["bash", str(SCRIPT), "--dry-run", "--output", bad_path],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(res.returncode, 0, f"expected rejection for {bad_path!r}")
            self.assertIn("ERROR:", res.stderr)

    def test_workflow_cli_invocation_matches_script(self) -> None:
        wf_text = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn("bash scripts/build_android_apk.sh dist/android-apk/elysianfields-android.apk", wf_text)
        res = subprocess.run(
            ["bash", str(SCRIPT), "--dry-run", "dist/android-apk/elysianfields-android.apk"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertIn("dist/android-apk/elysianfields-android.apk", res.stdout)

    def test_clean_room_hygiene_no_secrets(self) -> None:
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertTrue(all(ord(c) < 128 for c in text))
        self.assertNotIn("storePassword=", text)
        self.assertNotIn("keyPassword=", text)
        self.assertNotIn("\u2014", text)


if __name__ == "__main__":
    unittest.main()
