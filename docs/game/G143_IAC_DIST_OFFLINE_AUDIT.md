# G143.5 Offline IaC and Distribution Manifest Audit

Scope: strictly offline audit of `infra/opentofu/**` cross-checked against `crates/ef-release-packager` and `crates/ef-live-release-gate` (zero live cloud deploys, zero `Cargo.toml` / `Cargo.lock` edits).

Note: neither `tofu` nor `terraform` is installed in this offline workspace; validation was performed statically and via offline Rust regression tests (`crates/ef-release-packager/tests/g143_iac_dist_manifest_qa.rs`).

## IaC Audit Summary

1. **Starter-Tier & Cost Controls (`infra/opentofu/main.tf`, `envs/starter-free.tfvars.example`, `modules/game_server_cloud_run/main.tf`)**:
   - `starter_tier_mode = true` clamps `effective_max_instances` to `1` in both root `main.tf` and `game_server_cloud_run/main.tf`.
   - `check "starter_tier_cost_guard"` enforces `min_instance_count == 0`, `enable_gpu_llm == false`, and `ai_backend == "offline_fallback"`.
   - `starter-free.tfvars.example` keeps `downloads_public_read = false`, `enable_cloud_cdn = false`, `min_instance_count = 0`, `max_instance_count = 1`, `enable_gpu_llm = false`, and `ai_backend = "offline_fallback"`.
   - `prod.tfvars.example` leaves `enable_gpu_llm = false` (explicit opt-in); `modules/ai_inference_gpu/main.tf` uses `INGRESS_TRAFFIC_INTERNAL_ONLY`, `min_instance_count = 0`, and gateway-SA-only invocation.
   - Cloud Run gateway sets `timeout = "3600s"` for stateful WebSocket Commander matches and asserts `min_instance_count <= local.effective_max_instances`.
   - `infra/opentofu/tests/iac_unit.tftest.hcl` covers both starter-tier clamping and prod GPU opt-in.

2. **Secret Hygiene & IAM (`modules/observability_iam/main.tf`, `variables.tf`)**:
   - Zero hardcoded secrets, private keys, or static `google_service_account_key` resources across all audited `infra/opentofu/**` files.
   - Keyless GitHub Actions OIDC Workload Identity Federation (`https://token.actions.githubusercontent.com`) with repository-scoped attribute condition; no `roles/owner` or `roles/editor` grants.
   - `GEMINI_API_KEY` uses `secret_key_ref` with a positive numeric pin validation (`^[1-9][0-9]*$`, no floating `latest`).
   - `allow_unauthenticated` defaults to `false`.

3. **Distribution Routes & Bucket Safety (`modules/downloads_cdn/main.tf`, `ef-release-packager`, `ef-live-release-gate`)**:
   - `downloads_cdn` enables `uniform_bucket_level_access = true`, `force_destroy = false`, versioning with archived-version retention, incomplete multipart abort rule, conditional `public_access_prevention`, and CORS including `Cross-Origin-Resource-Policy`.
   - `CloudDistributionManifest` (`ef-release-packager`) covers all 5 platforms named in `downloads_cdn/main.tf` (`windows-x86_64`, `macos-arm64`, `linux-x86_64`, `wasm-web`, `android-apk`).
   - `ef-live-release-gate::packaging_gate` validates the 4 core desktop/web platforms (`Linux`, `MacOs`, `Windows`, `Wasm` mounted strictly at `/elysianfields`) with FIPS 180-4 SHA-256 and CycloneDX 1.5 SPDX SBOM verification.

## Non-Blocking Operational Notes

- `modules/game_server_cloud_run/main.tf` attaches `GEMINI_API_KEY` via `secret_key_ref` unconditionally even when `ai_backend == "offline_fallback"`, so the referenced Secret Manager secret version must exist (placeholder value is sufficient) before deploying starter tier live.
- `modules/downloads_cdn/main.tf` provisions `google_compute_backend_bucket.cdn` when `enable_cloud_cdn = true`, without an attached URL map / HTTPS load balancer / managed SSL cert (documented as a stub in `variables.tf`).
- `envs/prod.tfvars.example` intentionally uses `.invalid` placeholder domains (`https://downloads.example.invalid`, `https://play.example.invalid`).

## Verification Results

- `cargo fmt -p ef-release-packager -p ef-live-release-gate -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --lib --tests`:
  - `ef-release-packager`: **69 passed, 0 failed, 0 ignored** (`lib`: 0, `cloud_distribution_manifest_tests`: 4, `g140_release_packager_audit_tests`: 3, `g140_release_packager_qa_tests`: 3, `g141_release_packager_qa`: 5, `g142_digest_delegation_qa`: 1, `g143_iac_dist_manifest_qa`: 4, `g74_release_packager_tests`: 29, `release_packager_tests`: 20)
  - `ef-live-release-gate`: **45 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_live_release_gate_audit_tests`: 3, `g140_live_release_gate_qa_tests`: 3, `g141_live_release_gate_qa`: 5, `g141_release_target_parity_qa`: 3, `live_release_gate_tests`: 29, `release_gate_quorum_and_verdict_bounds_tests`: 2)
  - Combined total: **114 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3700 file(s) scanned, 0 violations.`
