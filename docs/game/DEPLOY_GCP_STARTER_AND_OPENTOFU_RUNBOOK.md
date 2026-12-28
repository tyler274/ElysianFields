# Deploying Elysian Fields on GCP: Starter Tier & OpenTofu Runbook

This runbook covers two supported deployment paths for the Elysian Fields
multiplayer gateway (`ef-ws-multiplayer-gateway`), WASM web client, and
multi-platform download catalog (`releases.json`):

1. **Path A -- Antigravity / Cloud Run Starter Tier** (fast, zero-billing-setup
   evaluation on a personal Google account).
2. **Path B -- Standard GCP with OpenTofu (`infra/opentofu/`)** (reproducible
   IaC, GCS downloads CDN, Artifact Registry, Secret Manager, GitHub OIDC WIF,
   and optional scale-to-zero NVIDIA L4 GPU LLM).

No live cloud deployment is claimed by this document; treat all commands below
as executable operator steps once you supply your own GCP project ID and OIDC
identifiers.

---

## Path A: Antigravity / Cloud Run Starter Tier

Use Starter Tier when deploying a quick demo or early playtest from a personal
Google account without configuring full GCP billing or IAM.

### Key Limits (Plan Around These)

- **Account eligibility:** Personal Google account with no prior GCP billing
  account required.
- **Instance cap:** Hard limit of `1` running instance per service
  (`max_instance_count = 1`, scale-to-zero `min_instance_count = 0`).
- **App cap:** Up to `10` Starter Tier apps per account.
- **Topology:** Single-region deployment only; no multi-region failover.
- **IAM / Security:** No custom IAM service accounts, no VPC peering, and no
  standalone Secret Manager administration inside Starter Tier.
- **GPU:** No free GPUs. Run AI dialogue on `GeminiApiFreeTier` or
  `OfflineDeterministicFallback` instead of `LocalLlmCloudRunGpu`.
- **WebSockets & cold starts:** Set HTTP/WebSocket request timeout up to
  `3600s` where supported; expect cold starts when scaling from `0`.

### Starter Tier Steps

1. Build and smoke-test the rootless gateway container locally using
   `deploy/Containerfile.game-gateway` and
   `scripts/smoke_test_cloud_run_container.sh`.
2. Deploy via your Starter Tier Cloud Run launcher with:
   - Container port: `8080` (`$PORT`)
   - Health check path: `/healthz`
   - Environment:
     - `EF_AI_BACKEND=offline_fallback` (or `gemini_free_tier` if configured)
     - `EF_DOWNLOADS_BASE_URL=https://REPLACE_WITH_HTTPS_HOST/releases/latest`
3. Do **not** embed API keys, private tokens, or static service-account JSON
   files in container images or committed `.tfvars` files.

---

## Path B: Standard GCP via OpenTofu (`infra/opentofu/`)

Use this path for repeatable staging/production hosting with Artifact Registry,
GCS downloads bucket, Cloud Run v2, least-privilege IAM, Secret Manager refs,
and GitHub Actions OIDC Workload Identity Federation (zero static JSON keys).

### 1. Prerequisites

- OpenTofu `>= 1.9` (pinned CI version: `1.13.9`).
- A GCP project ID (replace all `REPLACE_WITH_*` placeholders locally).
- A GCS bucket for OpenTofu remote state with object versioning enabled
  (configure `infra/opentofu/backend.tf` from `backend.tf.example`).
- GitHub Actions repository variables (not static keys!):
  - `GCP_WIF_PROVIDER`
  - `GCP_DEPLOY_SERVICE_ACCOUNT`
  - `GCP_DOWNLOADS_BUCKET`
  - `GCP_ARTIFACT_REGISTRY_IMAGE`
  - `EF_DOWNLOADS_BASE_URL`

### 2. Environment Profiles

| Setting | `envs/starter-free.tfvars.example` | `envs/prod.tfvars.example` |
| --- | --- | --- |
| `starter_tier_mode` | `true` | `false` |
| `min_instance_count` | `0` | `0` (or `1` for warm pods) |
| `max_instance_count` | clamped to `1` | configurable multi-instance |
| `enable_gpu_llm` | `false` (no free GPUs) | `false` (toggle `true` for L4 24 GiB) |
| WebSocket timeout | `3600s` | `3600s` |

Copy the matching `.example` file to `envs/<env>.tfvars` (keep real values
outside version control) and fill in your project ID and region.

### 3. Generate and Verify `releases.json`

Before uploading client bundles (`wasm-web`, `linux-x86_64`, `windows-x86_64`,
`macos-arm64`, `macos-x86_64`, `android-apk`), generate and verify the
deterministic SHA-256 manifest:

```bash
python3 scripts/package_release_manifest.py \
  --artifacts-dir dist \
  --version 0.1.0 \
  --base-url "https://storage.googleapis.com/REPLACE_WITH_DOWNLOADS_BUCKET/releases/v0.1.0" \
  --output dist/releases.json

python3 scripts/package_release_manifest.py \
  --artifacts-dir dist \
  --verify dist/releases.json
```

The generator refuses missing platforms (unless `--allow-missing` is passed),
path traversal, symlink escapes, non-HTTPS base URLs, and `javascript:` URIs.
The `--verify` mode fails closed with exit code `1` on any SHA-256, byte-size,
or URL mismatch.

### 4. Local OpenTofu Plan & Apply

```bash
cd infra/opentofu
tofu fmt -check -recursive .
tofu init
tofu plan -var-file="envs/starter-free.tfvars" -out=tfplan
# Review plan carefully, then apply:
tofu apply tfplan
```

To enable the optional scale-to-zero NVIDIA L4 (`24 GiB VRAM`) local LLM
Cloud Run v2 service in `prod`:

```bash
tofu plan -var-file="envs/prod.tfvars" -var="enable_gpu_llm=true" -out=tfplan
```

### 5. Automated CI Release & Deploy

`.github/workflows/release-and-deploy-gcp.yml` runs on `v*` tags or manual
`workflow_dispatch`:

1. Builds WASM, Linux/Windows/macOS desktop, and Android APK artifacts.
2. Runs `scripts/test_package_release_manifest.py` and generates/verifies
   `dist/releases.json`.
3. When `deploy_gcp=true` (or on `v*` tag push), authenticates using
   `google-github-actions/auth@v2` over GitHub OIDC (no static JSON keys),
   syncs `dist/` to GCS, and pushes `deploy/Containerfile.game-gateway` to
   Artifact Registry.
4. Runs `tofu fmt -check -recursive`, `tofu init`, and `tofu plan`. Runs
   `tofu apply` only when `apply_tofu=true` is explicitly selected.

### 6. Verification & Rollback Checklist

- Confirm `GET /healthz` and `GET /readyz` return `200 OK` JSON.
- Confirm WASM routes emit `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`.
- Confirm `GET /api/downloads/manifest.json` serves HTTPS URLs matching
  verified SHA-256 digests in `releases.json`.
- Rollback: redeploy the prior immutable image tag (`:<previous-sha>`) in
  Cloud Run and restore the prior versioned `releases/latest/releases.json`
  object in GCS.
- Teardown: run `tofu destroy -var-file="envs/<env>.tfvars"` inside
  `infra/opentofu/` (verify no unintended state remains before deleting the
  state bucket).
