#!/usr/bin/env python3
"""Offline validator for the OpenTofu GCP hosting IaC stack under infra/opentofu/."""

from __future__ import annotations

import pathlib
import re
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
IAC_ROOT = REPO_ROOT / "infra" / "opentofu"

REQUIRED_ROOT_FILES = [
    "versions.tf",
    "providers.tf",
    "variables.tf",
    "outputs.tf",
    "main.tf",
    "backend.tf.example",
    "envs/starter-free.tfvars.example",
    "envs/prod.tfvars.example",
    "tests/iac_unit.tftest.hcl",
]

REQUIRED_MODULES = [
    "artifact_registry",
    "downloads_cdn",
    "game_server_cloud_run",
    "ai_inference_gpu",
    "observability_iam",
]

SECRET_PATTERNS = [
    ("gcp-api-key", re.compile(r"AIza[0-9A-Za-z_\-]{35}")),
    ("private-key-pem", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
    ("gh-token", re.compile(r"gh[pousr]_[A-Za-z0-9]{30,}")),
    ("static-sa-key", re.compile(r'"private_key_id"\s*:')),
]


def check_balanced_braces(text: str) -> bool:
    """Checks balanced curly braces while skipping comments and quoted strings."""
    depth = 0
    in_str = False
    escape = False
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if in_str:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == '"':
                in_str = False
        else:
            if ch == "#" or (ch == "/" and i + 1 < n and text[i + 1] == "/"):
                newline = text.find("\n", i)
                if newline == -1:
                    break
                i = newline
            elif ch == '"':
                in_str = True
            elif ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth < 0:
                    return False
        i += 1
    return depth == 0 and not in_str


class OpenTofuIacValidationTests(unittest.TestCase):
    def test_required_root_files_and_modules_exist(self) -> None:
        for rel in REQUIRED_ROOT_FILES:
            path = IAC_ROOT / rel
            self.assertTrue(path.is_file(), f"missing root file: {rel}")

        for mod in REQUIRED_MODULES:
            mod_dir = IAC_ROOT / "modules" / mod
            self.assertTrue(mod_dir.is_dir(), f"missing module dir: {mod}")
            for fname in ("main.tf", "variables.tf", "outputs.tf"):
                self.assertTrue(
                    (mod_dir / fname).is_file(),
                    f"missing {mod}/{fname}",
                )

    def test_balanced_hcl_braces_and_clean_room_hygiene(self) -> None:
        all_files = sorted(
            p for p in IAC_ROOT.rglob("*") if p.is_file()
        )
        self.assertGreaterEqual(len(all_files), 24)
        for path in all_files:
            content = path.read_text(encoding="utf-8")
            rel = path.relative_to(REPO_ROOT)
            self.assertTrue(
                all(ord(c) < 128 for c in content),
                f"non-ASCII character found in {rel}",
            )
            self.assertNotIn("/" + "home" + "/", content, f"host path found in {rel}")
            self.assertNotIn("Co-Authored" + "-By:", content, f"AI attribution in {rel}")
            self.assertNotIn("\u2014", content, f"em dash in {rel}")
            for name, pat in SECRET_PATTERNS:
                self.assertIsNone(
                    pat.search(content),
                    f"secret pattern {name} matched in {rel}",
                )
            if path.suffix in (".tf", ".hcl") or path.name.endswith(".tfvars.example") or path.name.endswith(".tf.example"):
                self.assertTrue(
                    check_balanced_braces(content),
                    f"unbalanced HCL braces or unclosed string in {rel}",
                )

    def test_versions_constraints_and_required_env_examples(self) -> None:
        versions = (IAC_ROOT / "versions.tf").read_text(encoding="utf-8")
        self.assertIn('required_version = ">= 1.9.0"', versions)
        self.assertIn('source  = "hashicorp/google"', versions)
        self.assertIn('version = "~> 6.0"', versions)
        self.assertIn('source  = "hashicorp/google-beta"', versions)

        starter = (IAC_ROOT / "envs" / "starter-free.tfvars.example").read_text(encoding="utf-8")
        self.assertIn("starter_tier_mode         = true", starter)
        self.assertIn("max_instance_count        = 1", starter)
        self.assertIn("min_instance_count        = 0", starter)
        self.assertIn("enable_gpu_llm            = false", starter)

        prod = (IAC_ROOT / "envs" / "prod.tfvars.example").read_text(encoding="utf-8")
        self.assertIn("starter_tier_mode         = false", prod)
        self.assertIn("enable_gpu_llm            = false", prod)

    def test_security_and_architecture_invariants(self) -> None:
        root_main = (IAC_ROOT / "main.tf").read_text(encoding="utf-8")
        self.assertIn("effective_max_instances = var.starter_tier_mode ? 1 : var.max_instance_count", root_main)
        self.assertIn("count = var.enable_gpu_llm ? 1 : 0", root_main)
        self.assertIn("google_monitoring_uptime_check_config", root_main)
        self.assertIn("google_monitoring_alert_policy", root_main)

        gateway_tf = (IAC_ROOT / "modules" / "game_server_cloud_run" / "main.tf").read_text(encoding="utf-8")
        self.assertIn('timeout                          = "3600s"', gateway_tf)
        self.assertIn("secret_key_ref", gateway_tf)
        self.assertIn("GEMINI_API_KEY", gateway_tf)
        self.assertIn('path = "/healthz"', gateway_tf)
        self.assertIn("EF_DOWNLOADS_BASE_URL", gateway_tf)
        self.assertIn("EF_AI_BACKEND", gateway_tf)

        gpu_tf = (IAC_ROOT / "modules" / "ai_inference_gpu" / "main.tf").read_text(encoding="utf-8")
        self.assertIn('accelerator = "nvidia-l4"', gpu_tf)
        self.assertIn('"nvidia.com/gpu" = "1"', gpu_tf)
        self.assertIn("min_instance_count = 0", gpu_tf)

        iam_tf = (IAC_ROOT / "modules" / "observability_iam" / "main.tf").read_text(encoding="utf-8")
        self.assertIn("google_iam_workload_identity_pool", iam_tf)
        self.assertIn("https://token.actions.githubusercontent.com", iam_tf)
        self.assertIn("roles/secretmanager.secretAccessor", iam_tf)
        self.assertNotIn("google_service_account_key", iam_tf)

        cdn_tf = (IAC_ROOT / "modules" / "downloads_cdn" / "main.tf").read_text(encoding="utf-8")
        self.assertIn("uniform_bucket_level_access = true", cdn_tf)
        self.assertIn("google_compute_backend_bucket", cdn_tf)

        tftest = (IAC_ROOT / "tests" / "iac_unit.tftest.hcl").read_text(encoding="utf-8")
        self.assertIn("mock_provider", tftest)
        self.assertIn("starter_tier_clamps_instances_and_disables_gpu", tftest)
        self.assertIn("prod_with_gpu_llm_provisions_single_l4_service", tftest)

    def test_required_outputs_exported(self) -> None:
        outputs_tf = (IAC_ROOT / "outputs.tf").read_text(encoding="utf-8")
        for output_name in (
            "artifact_registry_repository_url",
            "downloads_bucket_name",
            "downloads_cdn_backend_name",
            "game_gateway_service_uri",
            "effective_max_instance_count",
            "ai_gpu_service_uri",
            "runtime_service_account_email",
            "github_wif_provider_name",
        ):
            self.assertIn(f'output "{output_name}"', outputs_tf)


if __name__ == "__main__":
    unittest.main()
