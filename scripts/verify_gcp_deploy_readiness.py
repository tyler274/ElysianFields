#!/usr/bin/env python3
"""Cross-artifact GCP OpenTofu, release workflow, and manifest contract checker.

Pure Python stdlib validator verifying alignment across:
  1. infra/opentofu/
  2. .github/workflows/release-and-deploy-gcp.yml
  3. scripts/package_release_manifest.py
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
from dataclasses import dataclass, field
from typing import List, Set

REQUIRED_MODULES = (
    "artifact_registry",
    "downloads_cdn",
    "game_server_cloud_run",
    "ai_inference_gpu",
    "observability_iam",
)

EXPECTED_PLATFORMS = (
    "wasm-web",
    "linux-x86_64",
    "windows-x86_64",
    "macos-arm64",
    "macos-x86_64",
    "android-apk",
)

REQUIRED_ENV_EXAMPLES = (
    "envs/starter-free.tfvars.example",
    "envs/prod.tfvars.example",
)

EXPECTED_OPENTOFU_VERSION = "1.13.9"

STATIC_KEY_PATTERNS = (
    ("google_service_account_key", re.compile(r"\bgoogle_service_account_key\b")),
    ("static-private-key-id", re.compile(r'"private_key_id"\s*:')),
    ("pem-private-key", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
    ("gcp-api-key-literal", re.compile(r"AIza[0-9A-Za-z_\-]{35}")),
    ("credentials-json-env", re.compile(r"credentials_json\s*:")),
)


@dataclass
class ReadinessReport:
    errors: List[str] = field(default_factory=list)
    warnings: List[str] = field(default_factory=list)

    @property
    def passed(self) -> bool:
        return not self.errors


def _read_text(path: pathlib.Path, report: ReadinessReport, label: str) -> str:
    if not path.is_file():
        report.errors.append(f"missing required artifact: {label} ({path.name})")
        return ""
    return path.read_text(encoding="utf-8")


def _extract_manifest_platforms(manifest_text: str) -> Set[str]:
    block_match = re.search(
        r"SUPPORTED_PLATFORMS\s*(?::[^=]+)?=\s*\((.*?)\)",
        manifest_text,
        re.DOTALL,
    )
    if not block_match:
        return set()
    return set(re.findall(r'"([a-z0-9_-]+)"', block_match.group(1)))


def _extract_workflow_platforms(workflow_text: str) -> Set[str]:
    found: Set[str] = set()
    if "dist/wasm-web/" in workflow_text:
        found.add("wasm-web")
    if "dist/android-apk/" in workflow_text:
        found.add("android-apk")
    for m in re.finditer(r"^\s*-\s*platform:\s*([a-z0-9_-]+)\s*$", workflow_text, re.MULTILINE):
        found.add(m.group(1))
    return found


def check_repo_readiness(repo_root: pathlib.Path) -> ReadinessReport:
    report = ReadinessReport()
    iac_root = repo_root / "infra" / "opentofu"
    workflow_path = repo_root / ".github" / "workflows" / "release-and-deploy-gcp.yml"
    manifest_path = repo_root / "scripts" / "package_release_manifest.py"

    versions_tf = _read_text(iac_root / "versions.tf", report, "infra/opentofu/versions.tf")
    variables_tf = _read_text(iac_root / "variables.tf", report, "infra/opentofu/variables.tf")
    outputs_tf = _read_text(iac_root / "outputs.tf", report, "infra/opentofu/outputs.tf")
    root_main_tf = _read_text(iac_root / "main.tf", report, "infra/opentofu/main.tf")
    gateway_tf = _read_text(
        iac_root / "modules" / "game_server_cloud_run" / "main.tf",
        report,
        "infra/opentofu/modules/game_server_cloud_run/main.tf",
    )
    gpu_tf = _read_text(
        iac_root / "modules" / "ai_inference_gpu" / "main.tf",
        report,
        "infra/opentofu/modules/ai_inference_gpu/main.tf",
    )
    iam_tf = _read_text(
        iac_root / "modules" / "observability_iam" / "main.tf",
        report,
        "infra/opentofu/modules/observability_iam/main.tf",
    )
    workflow_text = _read_text(
        workflow_path, report, ".github/workflows/release-and-deploy-gcp.yml"
    )
    manifest_text = _read_text(
        manifest_path, report, "scripts/package_release_manifest.py"
    )

    # 1. OpenTofu module completeness & required env examples.
    for mod in REQUIRED_MODULES:
        mod_dir = iac_root / "modules" / mod
        for fname in ("main.tf", "variables.tf", "outputs.tf"):
            if not (mod_dir / fname).is_file():
                report.errors.append(f"missing OpenTofu module file: modules/{mod}/{fname}")

    for env_rel in REQUIRED_ENV_EXAMPLES:
        if not (iac_root / env_rel).is_file():
            report.errors.append(f"missing OpenTofu env example: {env_rel}")

    if not (iac_root / "backend.tf.example").is_file():
        report.errors.append("missing infra/opentofu/backend.tf.example")

    # 2. Provider and version constraints.
    if versions_tf:
        if 'hashicorp/google' not in versions_tf:
            report.errors.append("versions.tf missing hashicorp/google provider")
        if 'hashicorp/google-beta' not in versions_tf:
            report.errors.append("versions.tf missing hashicorp/google-beta provider")

    # 3. Safe OpenTofu defaults and security invariants.
    if variables_tf:
        gpu_var_block = re.search(
            r'variable\s+"enable_gpu_llm"\s*\{(.*?)\n\}',
            variables_tf,
            re.DOTALL,
        )
        if not gpu_var_block or not re.search(r"default\s*=\s*false\b", gpu_var_block.group(1)):
            report.errors.append("enable_gpu_llm must default to false in variables.tf")

        starter_var_block = re.search(
            r'variable\s+"starter_tier_mode"\s*\{(.*?)\n\}',
            variables_tf,
            re.DOTALL,
        )
        if not starter_var_block or not re.search(r"default\s*=\s*true\b", starter_var_block.group(1)):
            report.errors.append("starter_tier_mode must default to true in variables.tf")

    if root_main_tf:
        if "var.starter_tier_mode ? 1 : var.max_instance_count" not in root_main_tf:
            report.errors.append("root main.tf missing starter_tier_mode max_instance_count clamp")
        if "count = var.enable_gpu_llm ? 1 : 0" not in root_main_tf:
            report.errors.append("root main.tf missing enable_gpu_llm count gate")

    if gateway_tf:
        if not re.search(r'timeout\s*=\s*"3600s"', gateway_tf):
            report.errors.append("game_server_cloud_run must configure 3600s WebSocket timeout")
        if "secret_key_ref" not in gateway_tf or "GEMINI_API_KEY" not in gateway_tf:
            report.errors.append("game_server_cloud_run missing Secret Manager GEMINI_API_KEY ref")
        if "/healthz" not in gateway_tf:
            report.errors.append("game_server_cloud_run missing /healthz probe")

    if gpu_tf and 'accelerator = "nvidia-l4"' not in gpu_tf:
        report.errors.append("ai_inference_gpu missing nvidia-l4 accelerator selector")

    if iam_tf and "google_iam_workload_identity_pool" not in iam_tf:
        report.errors.append("observability_iam missing GitHub OIDC Workload Identity Pool")

    # 4. Required root outputs.
    if outputs_tf:
        for out_name in (
            "artifact_registry_repository_url",
            "downloads_bucket_name",
            "game_gateway_service_uri",
            "effective_max_instance_count",
            "github_wif_provider_name",
        ):
            if f'output "{out_name}"' not in outputs_tf:
                report.errors.append(f"outputs.tf missing required output: {out_name}")

    # 5. Workflow alignment.
    if workflow_text:
        if f"OPENTOFU_VERSION: '{EXPECTED_OPENTOFU_VERSION}'" not in workflow_text and (
            f'OPENTOFU_VERSION: "{EXPECTED_OPENTOFU_VERSION}"' not in workflow_text
        ):
            report.errors.append(
                f"workflow OPENTOFU_VERSION does not match pinned {EXPECTED_OPENTOFU_VERSION}"
            )
        if "id-token: write" not in workflow_text:
            report.errors.append("workflow missing least-privilege id-token: write permission")
        top_perm_match = re.search(r"^permissions:\n((?:  .*\n)+)", workflow_text, re.MULTILINE)
        if top_perm_match and "id-token: write" in top_perm_match.group(1):
            report.errors.append("workflow must not grant id-token: write in top-level permissions")
        if "assertion.ref" not in iam_tf and iam_tf:
            report.errors.append("observability_iam WIF attribute_condition must restrict assertion.ref")
        if gateway_tf and re.search(r'version\s*=\s*"latest"', gateway_tf):
            report.errors.append("game_server_cloud_run must not pin Secret Manager version to latest")
        if "publish-gcs-and-artifact-registry:" in workflow_text and "gcloud storage rsync" in workflow_text:
            pub_section = workflow_text.split("publish-gcs-and-artifact-registry:", 1)[1].split(
                "opentofu-plan-and-apply:", 1
            )[0]
            if "package_release_manifest.py" not in pub_section or "--verify" not in pub_section:
                report.errors.append(
                    "publish-gcs-and-artifact-registry must re-verify releases.json before gcloud storage rsync"
                )
        if "google-github-actions/auth@v2" not in workflow_text:
            report.errors.append("workflow missing google-github-actions/auth@v2 OIDC step")
        for ref_key in (
            "GCP_WIF_PROVIDER",
            "GCP_DEPLOY_SERVICE_ACCOUNT",
            "GCP_DOWNLOADS_BUCKET",
            "GCP_ARTIFACT_REGISTRY_IMAGE",
            "EF_DOWNLOADS_BASE_URL",
        ):
            if ref_key not in workflow_text:
                report.errors.append(f"workflow missing expected variable reference: {ref_key}")

        if 'envs/${TF_ENV}.tfvars' in workflow_text and not (iac_root / "envs" / "starter-free.tfvars").is_file():
            report.warnings.append(
                "workflow passes envs/${TF_ENV}.tfvars while repo ships .tfvars.example templates (operator copy required)"
            )
        if not (iac_root / "backend.tf").is_file() and (iac_root / "backend.tf.example").is_file():
            report.warnings.append(
                "repo ships backend.tf.example only; copy to backend.tf before CI apply to persist remote state"
            )
        if "scripts/build_android_apk.sh" in workflow_text and not (
            repo_root / "scripts" / "build_android_apk.sh"
        ).is_file():
            report.warnings.append(
                "workflow calls scripts/build_android_apk.sh which is not yet present (job fails closed)"
            )
        if "deploy/Containerfile.game-gateway" in workflow_text and not (
            repo_root / "deploy" / "Containerfile.game-gateway"
        ).is_file():
            report.warnings.append(
                "workflow builds deploy/Containerfile.game-gateway which is not yet merged on this branch"
            )

    # 6. Cross-check exact 6 platform IDs between manifest CLI and workflow.
    expected_set = set(EXPECTED_PLATFORMS)
    if manifest_text:
        manifest_platforms = _extract_manifest_platforms(manifest_text)
        if manifest_platforms != expected_set:
            report.errors.append(
                f"package_release_manifest.py platforms {sorted(manifest_platforms)} != expected {sorted(expected_set)}"
            )
    if workflow_text:
        workflow_platforms = _extract_workflow_platforms(workflow_text)
        if workflow_platforms != expected_set:
            report.errors.append(
                f"workflow platforms {sorted(workflow_platforms)} != expected {sorted(expected_set)}"
            )

    # 7. Static key / secret literal regression scan across all checked files.
    downloads_tf = _read_text(
        iac_root / "modules" / "downloads_cdn" / "main.tf",
        report,
        "infra/opentofu/modules/downloads_cdn/main.tf",
    )
    ar_tf = _read_text(
        iac_root / "modules" / "artifact_registry" / "main.tf",
        report,
        "infra/opentofu/modules/artifact_registry/main.tf",
    )
    starter_tfvars = _read_text(
        iac_root / "envs" / "starter-free.tfvars.example",
        report,
        "infra/opentofu/envs/starter-free.tfvars.example",
    )
    prod_tfvars = _read_text(
        iac_root / "envs" / "prod.tfvars.example",
        report,
        "infra/opentofu/envs/prod.tfvars.example",
    )
    apk_script_path = repo_root / "scripts" / "build_android_apk.sh"
    apk_script_text = apk_script_path.read_text(encoding="utf-8") if apk_script_path.is_file() else ""
    scanned_files = [
        ("infra/opentofu/main.tf", root_main_tf),
        ("infra/opentofu/variables.tf", variables_tf),
        ("infra/opentofu/modules/game_server_cloud_run/main.tf", gateway_tf),
        ("infra/opentofu/modules/ai_inference_gpu/main.tf", gpu_tf),
        ("infra/opentofu/modules/observability_iam/main.tf", iam_tf),
        ("infra/opentofu/modules/downloads_cdn/main.tf", downloads_tf),
        ("infra/opentofu/modules/artifact_registry/main.tf", ar_tf),
        ("infra/opentofu/envs/starter-free.tfvars.example", starter_tfvars),
        ("infra/opentofu/envs/prod.tfvars.example", prod_tfvars),
        (".github/workflows/release-and-deploy-gcp.yml", workflow_text),
        ("scripts/package_release_manifest.py", manifest_text),
        ("scripts/build_android_apk.sh", apk_script_text),
    ]
    for label, text in scanned_files:
        for pat_name, pat in STATIC_KEY_PATTERNS:
            if pat.search(text):
                report.errors.append(f"forbidden secret/static-key pattern ({pat_name}) in {label}")

    return report


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify GCP OpenTofu & release workflow alignment.")
    parser.add_argument(
        "--repo-root",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent,
        help="Repository root directory to audit.",
    )
    args = parser.parse_args()

    report = check_repo_readiness(args.repo_root)
    print(
        f"GCP Deploy Readiness: {'PASS' if report.passed else 'FAIL'} "
        f"(errors={len(report.errors)}, warnings={len(report.warnings)})"
    )
    for err in report.errors:
        print(f"  ERROR: {err}")
    for warn in report.warnings:
        print(f"  WARN : {warn}")
    return 0 if report.passed else 1


if __name__ == "__main__":
    sys.exit(main())
