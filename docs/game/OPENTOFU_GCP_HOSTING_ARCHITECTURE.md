# OpenTofu GCP Hosting Architecture

This document describes the clean-room, modular OpenTofu (`>= 1.9.0`, tested for formatting with OpenTofu `v1.13.9`) infrastructure stack under `infra/opentofu/` for hosting Elysian Fields multiplayer WebSocket gateways, WASM/multi-platform client downloads, and optional GPU-backed AI inference.

No live GCP deployment has been executed from this repository state; all resource values, project IDs, bucket names, and GitHub repository identifiers are placeholders.

## Module Topology

| Module | Purpose | Key Defaults & Invariants |
| --- | --- | --- |
| `modules/artifact_registry` | Docker image repository for `ef-ws-multiplayer-gateway` and optional inference containers | Keeps 10 most recent tagged images; deletes untagged images older than 7 days |
| `modules/downloads_cdn` | GCS bucket for Windows (`x86_64`), macOS (`arm64`/`x86_64`), Linux (`x86_64`), Android (`.apk`), and WASM bundles | `uniform_bucket_level_access = true`, versioning enabled, CORS configured, opt-in `public_read`, optional Cloud CDN backend bucket |
| `modules/game_server_cloud_run` | Cloud Run v2 WebSocket game gateway (`ef-ws-multiplayer-gateway`) | `timeout = "3600s"`, `min_instance_count = 0`, `starter_tier_mode` clamps `max_instance_count = 1`, Secret Manager `GEMINI_API_KEY` ref, `/healthz` startup and liveness probes |
| `modules/ai_inference_gpu` | Optional scale-to-zero Cloud Run v2 NVIDIA L4 (`24 GiB VRAM`) local LLM service | Strictly gated by `count = var.enable_gpu_llm ? 1 : 0` (default `false`), internal-only ingress |
| `modules/observability_iam` | Runtime service account, Secret Manager accessor binding, keyless GitHub OIDC Workload Identity Federation | Zero static service-account JSON keys (`google_service_account_key` is intentionally absent) |
| Root `main.tf` | Acyclic orchestration + Cloud Monitoring uptime check and alert policy skeletons | `/healthz` HTTPS check every `300s`; alert policy uses optional notification channels |

## Hosting Tier Comparison

| Capability | Starter / Free-Friendly (`starter-free.tfvars.example`) | Paid Production (`prod.tfvars.example`) |
| --- | --- | --- |
| `starter_tier_mode` | `true` | `false` |
| `min_instance_count` | `0` (scale-to-zero) | `0` (configurable higher for zero cold starts) |
| `max_instance_count` | Clamped to `1` regardless of requested value | Scalable (`1..=100`; example uses `10`) |
| Multi-region | Single region (`us-central1`) | Configurable region |
| `enable_cloud_cdn` | `false` (direct GCS URL) | `true` (Cloud CDN backend bucket) |
| `downloads_public_read` | `false` (opt-in when ready) | `true` |
| `ai_backend` | `offline_fallback` (no billing surprise) | `gemini_api` (via Secret Manager) or `local_llm_gpu` |
| `enable_gpu_llm` | `false` (no free L4 GPUs exist on Starter/Free tier) | `false` by default; toggle to `true` after billing & L4 quota approval |

## Security Invariants

1. **Zero Secret Literals**: `GEMINI_API_KEY` is wired strictly through `value_source.secret_key_ref`.
2. **Keyless CI/CD**: Deployments authenticate via GitHub Actions OIDC (`https://token.actions.githubusercontent.com`) bound to `attribute.repository == var.github_repository`.
3. **Fail-Closed Defaults**: `downloads_public_read = false`, `enable_gpu_llm = false`, `ai_backend = "offline_fallback"`, and `starter_tier_mode = true`.
4. **Remote State**: Copy `infra/opentofu/backend.tf.example` to `backend.tf` and configure a versioned GCS bucket with uniform bucket-level access before running `tofu init`.

## Offline Validation

- Formatting: `tofu fmt -check -recursive infra/opentofu`
- Static & policy validation: `python3 -m unittest scripts/test_opentofu_iac.py`
- Mock-provider tests: `infra/opentofu/tests/iac_unit.tftest.hcl` (requires provider plugins cached when run via `tofu test` in an initialized environment)
- Clean-room wall check: `python3 scripts/check_wall.py`
