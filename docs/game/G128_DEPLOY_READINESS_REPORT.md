# G128 GCP Deploy Readiness Report

Cross-artifact contract verification across `infra/opentofu/`,
`.github/workflows/release-and-deploy-gcp.yml`, and
`scripts/package_release_manifest.py` executed via
`scripts/verify_gcp_deploy_readiness.py`.

## Contract Alignment Summary

- **OpenTofu Root & Modules**: All 5 modules present (`artifact_registry`,
  `downloads_cdn`, `game_server_cloud_run`, `ai_inference_gpu`,
  `observability_iam`), `envs/starter-free.tfvars.example`,
  `envs/prod.tfvars.example`, and `backend.tf.example` verified.
- **Provider & Version Alignment**: `hashicorp/google ~> 6.0`,
  `hashicorp/google-beta ~> 6.0`, and pinned workflow
  `OPENTOFU_VERSION: '1.13.9'` match local OpenTofu `v1.13.9`.
- **Fail-Closed Security Defaults**:
  - `starter_tier_mode` defaults to `true` and clamps `max_instance_count` to `1`.
  - `enable_gpu_llm` defaults to `false` (`count = var.enable_gpu_llm ? 1 : 0`).
  - `GEMINI_API_KEY` uses Secret Manager `secret_key_ref` (zero secret literals).
  - Workflow uses least-privilege `id-token: write` scoped to deploy jobs with
    `google-github-actions/auth@v2` OIDC WIF (zero static JSON keys).
- **Platform Key Parity**: Exact 6-platform match across both workflow and
  `scripts/package_release_manifest.py`:
  `wasm-web`, `linux-x86_64`, `windows-x86_64`, `macos-arm64`, `macos-x86_64`,
  `android-apk`.

## Honest Warnings & Operator Prerequisites

1. **Operator `.tfvars` Copy Required**: Workflow invokes
   `-var-file="envs/${TF_ENV}.tfvars"`, while the repository intentionally
   ships placeholder templates (`envs/starter-free.tfvars.example`,
   `envs/prod.tfvars.example`). Copy and populate real values before CI apply.
2. **Remote State Backend Template**: Repository ships `backend.tf.example`;
   copy to `backend.tf` with a versioned GCS bucket before running CI apply so
   state persists across ephemeral runners.
3. **Android Packaging Script Missing**: `scripts/build_android_apk.sh` is not
   yet present on this commit; the `build-android-apk` job fails closed until
   it is added.
4. **Gateway Containerfile Pending Merge**: Workflow builds
   `deploy/Containerfile.game-gateway`, which is not yet present on commit
   `1099e11` (tracked in parallel gateway containerization work).

## Verification

- `python3 -m unittest -v scripts/test_verify_gcp_deploy_readiness.py`: live repo
  check + 4 negative tamper tests (`mismatched platform key`, `missing secret
  ref`, `static JSON key regression`, `enable_gpu_llm default true`).
- `python3 scripts/verify_gcp_deploy_readiness.py`: reports `PASS` with the 4
  honest warnings documented above.
- `python3 scripts/check_wall.py`: clean-room scan verified.
