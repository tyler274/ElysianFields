#!/usr/bin/env python3
"""Unit tests for scripts/verify_gcp_deploy_readiness.py including negative tamper tests."""

from __future__ import annotations

import pathlib
import shutil
import tempfile
import unittest

from scripts.verify_gcp_deploy_readiness import check_repo_readiness

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent


def _copy_contract_artifacts(dst: pathlib.Path) -> None:
    shutil.copytree(REPO_ROOT / "infra" / "opentofu", dst / "infra" / "opentofu")
    wf_dst = dst / ".github" / "workflows" / "release-and-deploy-gcp.yml"
    wf_dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(REPO_ROOT / ".github" / "workflows" / "release-and-deploy-gcp.yml", wf_dst)
    sc_dst = dst / "scripts" / "package_release_manifest.py"
    sc_dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(REPO_ROOT / "scripts" / "package_release_manifest.py", sc_dst)


class GcpDeployReadinessTests(unittest.TestCase):
    def test_live_repo_contract_passes(self) -> None:
        report = check_repo_readiness(REPO_ROOT)
        self.assertTrue(report.passed, f"unexpected errors: {report.errors}")

    def test_tamper_mismatched_platform_key_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _copy_contract_artifacts(root)
            manifest = root / "scripts" / "package_release_manifest.py"
            text = manifest.read_text(encoding="utf-8")
            manifest.write_text(text.replace('"android-apk"', '"android-arm"'), encoding="utf-8")
            report = check_repo_readiness(root)
            self.assertFalse(report.passed)
            self.assertTrue(any("platforms" in e for e in report.errors), report.errors)

    def test_tamper_missing_secret_ref_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _copy_contract_artifacts(root)
            gw = root / "infra" / "opentofu" / "modules" / "game_server_cloud_run" / "main.tf"
            text = gw.read_text(encoding="utf-8")
            gw.write_text(text.replace("secret_key_ref", "plain_value_ref"), encoding="utf-8")
            report = check_repo_readiness(root)
            self.assertFalse(report.passed)
            self.assertTrue(any("GEMINI_API_KEY" in e for e in report.errors), report.errors)

    def test_tamper_static_json_key_regression_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _copy_contract_artifacts(root)
            iam = root / "infra" / "opentofu" / "modules" / "observability_iam" / "main.tf"
            with iam.open("a", encoding="utf-8") as fh:
                fh.write('\nresource "google_service_account_key" "bad" {}\n')
            report = check_repo_readiness(root)
            self.assertFalse(report.passed)
            self.assertTrue(any("static-key" in e for e in report.errors), report.errors)

    def test_tamper_enable_gpu_llm_default_true_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            _copy_contract_artifacts(root)
            vars_tf = root / "infra" / "opentofu" / "variables.tf"
            text = vars_tf.read_text(encoding="utf-8")
            patched = text.replace(
                'variable "enable_gpu_llm" {\n  description = "Enable optional scale-to-zero Cloud Run v2 NVIDIA L4 (24 GiB VRAM) local LLM service (paid GCP only)."\n  type        = bool\n  default     = false',
                'variable "enable_gpu_llm" {\n  description = "Enable optional scale-to-zero Cloud Run v2 NVIDIA L4 (24 GiB VRAM) local LLM service (paid GCP only)."\n  type        = bool\n  default     = true',
            )
            self.assertNotEqual(text, patched)
            vars_tf.write_text(patched, encoding="utf-8")
            report = check_repo_readiness(root)
            self.assertFalse(report.passed)
            self.assertTrue(any("enable_gpu_llm" in e for e in report.errors), report.errors)


if __name__ == "__main__":
    unittest.main()
