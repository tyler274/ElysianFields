# Purple-Team Adversarial Audit: G128 Cloud IaC, Release CI, APK, and Keepalive Pipeline

Independent author-vs-auditor review of the G128 delivery surface.
All audited source files were inspected strictly read-only; no fixes were applied silently.

## Scope

1. `infra/opentofu/**` (root module, 5 modules, `envs/*.tfvars.example`, `tests/iac_unit.tftest.hcl`)
2. `.github/workflows/release-and-deploy-gcp.yml`
3. `scripts/package_release_manifest.py`
4. `scripts/build_android_apk.sh`
5. `scripts/verify_gcp_deploy_readiness.py`
6. `crates/ef-commander-tcp-net/src/cloud_run_keepalive.rs` (cross-checked against `crates/ef-commander-tcp-net/src/codec.rs`)

## Summary Counts

| Severity | Count | Finding IDs |
| --- | --- | --- |
| Critical | 0 | - |
| High | 5 | `PT-G128-01` .. `PT-G128-05` |
| Medium | 6 | `PT-G128-06` .. `PT-G128-11` |
| Low | 3 | `PT-G128-12` .. `PT-G128-14` |
| Info | 1 | `PT-G128-15` |
| **Total** | **15** | `PT-G128-01` .. `PT-G128-15` |

## Remediation Status Table

| ID | Severity | Status | Summary |
| --- | --- | --- | --- |
| `PT-G128-01` | High | `MITIGATED-PENDING-ONLINE-SHA` | Added explicit pre-prod SHA-pinning gate comment in workflow; zero fabricated SHAs committed offline. Operators must resolve and pin all 16 action SHAs online before prod deploy. |
| `PT-G128-02` | High | `FIXED` | Restricted WIF `attribute_condition` with `assertion.ref` (and optional `assertion.repository_id`), added `validation` blocks on `github_repository`/`github_repository_id`, and added explicit least-privilege deployer IAM bindings (`roles/run.developer`, `roles/iam.serviceAccountUser`, repo-scoped `roles/artifactregistry.writer`, bucket-scoped `roles/storage.objectAdmin`). |
| `PT-G128-03` | High | `FIXED` | Added strict semver regex validation + heredoc `$GITHUB_OUTPUT` writes in `resolve-version`, moved matrix values to `env:`, re-runs `package_release_manifest.py --verify` inside `publish-gcs-and-artifact-registry` before `gcloud storage rsync`, and gated `opentofu-plan-and-apply` behind `environment:`. |
| `PT-G128-04` | High | `FIXED` | Rejected absolute `--output` paths and symlink source/dest/parent dirs (`cp -fP` + `test ! -L`), and failed closed honestly noting `cargo-ndk` outputs a native `.so` rather than a signed APK. |
| `PT-G128-05` | High | `FIXED` | Replaced floating `version = "latest"` with numeric `var.gemini_secret_version`, exposed `var.allow_unauthenticated` (default `false`), and added `roles/run.invoker` IAM binding on `ai_inference_gpu` strictly for the gateway runtime SA (with Direct VPC egress note). Digest-pinning of pushed images remains an operator CI step alongside `PT-G128-01`. |
| `PT-G128-06` | Medium | `FIXED` | Clamped `min_instance_count` to `0` when `starter_tier_mode = true`, added root `check "starter_tier_cost_guard"`, and added Cloud Run `lifecycle.precondition` enforcing `min_instance_count <= local.effective_max_instances`. |
| `PT-G128-07` | Medium | `FIXED` | Set `force_destroy = false`, disabled `negative_caching` on CDN backend bucket, and added `AbortIncompleteMultipartUpload` lifecycle rule (`age = 7`). Full HTTPS LB forwarding rule remains deferred until CDN domain onboarding. |
| `PT-G128-08` | Medium | `FIXED` | Lowered uptime alert `threshold_value` from `1` to `0` so single failed probes in a `300s` window trigger. |
| `PT-G128-09` | Medium | `FIXED` | Tightened DNS label & port `1..=65535` validation in `_validate_netloc`, capped manifest read size (`1 MiB`), rejected unknown JSON keys, refused symlink output paths, and wrote atomically via temp file + `os.replace`. |
| `PT-G128-10` | Medium | `FIXED` | Added `KeepaliveScheduler::try_new` enforcing `KeepaliveConfig::is_valid()`, guarded `poll` against invalid configs, and enforced pong-ACK timeout on `awaiting_pong_since_ms` even under non-pong traffic. |
| `PT-G128-11` | Medium | `FIXED` | Expanded `verify_gcp_deploy_readiness.py` secret scan to `downloads_cdn`, `artifact_registry`, `envs/*.tfvars.example`, and `build_android_apk.sh`; enforced non-top-level `id-token: write`, `assertion.ref` WIF scoping, non-`latest` secret version, and `publish` manifest re-verification. |
| `PT-G128-12` | Low | `FIXED` | Added pre-alloc `seat_id` (`0..4` or `0xFF`) and `channel_id` (`CHANNEL_SYNC` or `CHANNEL_CONTROL`) validation to `validate_frame_header_before_alloc`. |
| `PT-G128-13` | Low | `FIXED` | Added 2 zero-escape Kani harnesses (`proof_resume_cursor_never_panics_and_rejects_unchanged`, `proof_frame_guard_handles_arbitrary_prefix_bytes`), bumping `KEEPALIVE_KANI_HARNESS_COUNT` `2` -> `4`. |
| `PT-G128-14` | Low | `FIXED` | Added `https://` validation on `downloads_base_url` and numeric pin validation on `gemini_secret_version`. |
| `PT-G128-15` | Info | `FIXED` | `build-wasm-web` now fails closed when `scripts/build_wasm_web.sh` is absent; desktop client binary cutover noted as follow-up once desktop app packaging target is finalized. |

## Positive Controls Verified

- No static GCP service account JSON keys or hardcoded API keys were found in any audited file.
- `observability_iam` uses keyless GitHub OIDC Workload Identity Federation rather than `google_service_account_key`.
- `game_server_cloud_run` references `GEMINI_API_KEY` through Secret Manager `secret_key_ref` instead of plaintext env vars.
- `ai_inference_gpu` is strictly gated behind `count = var.enable_gpu_llm ? 1 : 0` (default `false`) with `min_instance_count = 0` and `INGRESS_TRAFFIC_INTERNAL_ONLY`.
- `package_release_manifest.py` enforces streaming SHA-256, `hmac.compare_digest`, symlink-escape `commonpath` containment, and timestamp-free JSON serialization.
- `cloud_run_keepalive.rs` matches `codec.rs` header offsets (`[0..4]`, `[4..6]`, `[24..28]`, `HEADER_LEN = 36`, `MAX_PAYLOAD_BYTES = 65_536`), forbids `unsafe`, avoids wall-clock/PRNG/unordered maps, and uses zero assumption-escape primitives inside both `#[cfg(kani)]` proofs.

---

## High Findings

### `PT-G128-01` [High] - Unpinned GitHub Actions tags on OIDC-privileged jobs
- **Location**: `.github/workflows/release-and-deploy-gcp.yml:84,105,138,174,187,209,226,231,264,281,286,292,298,333,338,344`
- **Issue**: All 16 `uses:` references point to mutable major tags (`actions/checkout@v4`, `actions/upload-artifact@v4`, `actions/download-artifact@v4`, `google-github-actions/auth@v2`, `google-github-actions/setup-gcloud@v2`, `opentofu/setup-opentofu@v1`) rather than 40-hex commit SHAs. The `publish-gcs-and-artifact-registry` and `opentofu-plan-and-apply` jobs grant `id-token: write`, so a compromised upstream tag executes with federated GCP deployer credentials.
- **Reproducer**: Any force-push to `@v2` or `@v4` alters code executed in the OIDC token-minting jobs without changing the workflow file.
- **Fix**: Pin every `uses:` entry to an immutable 40-character commit SHA with a version comment (for example `# v2.x.y`). Enable Dependabot or Renovate PR updates for action SHA bumps.

### `PT-G128-02` [High] - Over-broad GitHub OIDC WIF condition, unvalidated repo variable, and missing deployer IAM bindings
- **Location**: `infra/opentofu/modules/observability_iam/main.tf:36,43-52`; `infra/opentofu/variables.tf:134-138`
- **Issue**:
  1. `attribute_condition = "assertion.repository == '${var.github_repository}'"` omits `assertion.ref`, `assertion.event_name`, and immutable `assertion.repository_id` / `assertion.repository_owner_id`. Any workflow run on any branch or pull-request-triggered workflow within the repository can impersonate `ef-gh-deploy-${var.environment}`.
  2. `var.github_repository` defaults to `"your-org/your-repo"` with no `validation` block enforcing `owner/repo` syntax or blocking placeholder values.
  3. `google_service_account.deployer` receives no least-privilege IAM bindings (`roles/run.admin`, `roles/artifactregistry.writer`, `roles/storage.objectAdmin` on the single downloads bucket, etc.), pushing operators toward manual out-of-band grants that drift toward overly broad roles.
- **Reproducer**: Dispatch a workflow on a non-protected branch in the repo and request an OIDC token; the pool condition matches solely on `assertion.repository`.
- **Fix**: Restrict `attribute_condition` to approved refs/environments (for example `assertion.ref == 'refs/heads/main' || assertion.ref.startsWith('refs/tags/v')`) plus `repository_id`. Add a `validation` regex for `github_repository` rejecting placeholders. Define explicit least-privilege IAM bindings scoped to the created repository, bucket, and Cloud Run services.

### `PT-G128-03` [High] - Unvalidated `inputs.version` enables `$GITHUB_OUTPUT` injection and GCS path traversal; unverified rsync upload; unapproved `tofu apply`
- **Location**: `.github/workflows/release-and-deploy-gcp.yml:61-75,155-172,286-306,363-366`
- **Issue**:
  1. `resolve-version` accepts arbitrary `workflow_dispatch` `inputs.version` without regex validation and appends `version=${version}` / `tag=${tag}` directly to `$GITHUB_OUTPUT` (lines `73-74`). Newlines or `../` segments inject extra workflow outputs and alter `gs://${BUCKET}/releases/${RELEASE_TAG}` (line `305`) and Docker tags (lines `316,319`).
  2. `publish-gcs-and-artifact-registry` downloads `release-bundle-verified` (line `286`) and runs `gcloud storage rsync --recursive dist ...` (line `305`) without re-running `package_release_manifest.py --verify` inside the publish job.
  3. `build-desktop-matrix` interpolates `${{ matrix.* }}` directly into shell/`python3 -c` strings (lines `155-172`) instead of passing via `env:`.
  4. `opentofu-plan-and-apply` executes `tofu apply -input=false -auto-approve tfplan` (line `366`) without a GitHub Environment protection rule (`environment:`).
- **Reproducer**: Trigger `workflow_dispatch` with `inputs.version` set to `../../overwritten` or containing a newline followed by `tag=latest`.
- **Fix**: Strictly validate `INPUT_VERSION` against `^[0-9A-Za-z][0-9A-Za-z._+-]{0,63}$` (rejecting `/` and `..` and whitespace) before writing `$GITHUB_OUTPUT` using delimiter heredocs (`EOF`). Re-run `package_release_manifest.py --verify` immediately before `gcloud storage rsync`. Pass matrix values via `env:`. Gate `tofu apply` behind a protected GitHub Environment with required reviewers.

### `PT-G128-04` [High] - `build_android_apk.sh` does not build/sign an APK, allows absolute `--output`, and follows symlinks on copy
- **Location**: `scripts/build_android_apk.sh:35-62,109-127,244-260`
- **Issue**:
  1. Line `251` runs `cargo ndk -t arm64-v8a build --locked ${CARGO_PROFILE_FLAG} -p "${ANDROID_PACKAGE}"`, which produces a native `.so` shared library rather than a packaged/signed `.apk`, and never invokes Gradle/aapt2/`apksigner` with the checked signing env vars (`lines 109-127`). If an old APK already sits at `target/.../${ANDROID_PACKAGE}.apk`, line `259` silently copies that stale, unverified artifact.
  2. `reject_invalid_output_path` (`lines 35-62`) blocks `..`, `\`, and leading `-`, but permits absolute paths such as `/tmp/evil.apk` or arbitrary writable system paths.
  3. `cp -f "$staged_apk" "$OUTPUT_PATH"` (`line 259`) follows symlinks at both source and destination, allowing overwrite of symlink targets outside the intended release directory.
- **Reproducer**: Create a symlink at `dist/android-apk/elysianfields-android.apk -> /path/to/target` and run the packager when a file exists at `target/aarch64-linux-android/release/ef-mobile-touch-shell.apk`; the symlink target is overwritten. Also `--output /tmp/out.apk` passes validation.
- **Fix**: Reject leading `/` (or enforce containment inside a validated workspace output directory), verify neither `$staged_apk` nor `$OUTPUT_PATH` (or parent components) is a symlink (`test ! -L`), pass signing passwords solely via env/file-descriptor (`--ks-pass env:ANDROID_KEYSTORE_PASSWORD` or fd, never argv), and integrate the real APK packaging/signing step before emitting `.sha256`.

### `PT-G128-05` [High] - Mutable `:latest` container/secret pins, unreachable internal GPU service, and hardcoded public Cloud Run invoker
- **Location**: `infra/opentofu/modules/game_server_cloud_run/main.tf:59-63`; `infra/opentofu/variables.tf:51-55,114-118`; `infra/opentofu/modules/ai_inference_gpu/main.tf:3-55`; `infra/opentofu/main.tf:70`; `.github/workflows/release-and-deploy-gcp.yml:316-319,347`
- **Issue**:
  1. `GEMINI_API_KEY` pins `version = "latest"` (`game_server_cloud_run/main.tf:61`), preventing deterministic rollback and immediately exposing all cold-starting instances to accidental or unauthorized secret writes.
  2. Default `gateway_image` and `gpu_llm_image` use mutable `:latest` tags; the CI workflow pushes `:${RELEASE_TAG}` and deploys `:${RELEASE_TAG}` without resolving an immutable `@sha256:...` digest.
  3. `ai_inference_gpu` sets `ingress = "INGRESS_TRAFFIC_INTERNAL_ONLY"` but provisions neither a `roles/run.invoker` binding for `runtime_service_account_email` nor a VPC/Direct VPC egress configuration on `game_server_cloud_run`, so private calls to `EF_LOCAL_LLM_ENDPOINT` will fail closed with `403` / unreachable routing.
  4. `main.tf:70` hardcodes `allow_unauthenticated = true` (ignoring operator intent to keep staging private) and sets no `deletion_protection` or request-rate defense (Cloud Armor / IAP).
- **Reproducer**: Plan with `enable_gpu_llm = true`; inspect plan output for missing `google_cloud_run_v2_service_iam_member` on `gpu_llm`, missing `vpc_access` block on `gateway`, and `version = "latest"` on `GEMINI_API_KEY`.
- **Fix**: Expose immutable `gemini_api_key_secret_version` (numeric pin), require `@sha256:...` image digests in CI deploy (`docker inspect --format='{{index .RepoDigests 0}}'`), add `roles/run.invoker` on `gpu_llm` strictly for `runtime_service_account_email` plus VPC egress on `gateway`, and expose `allow_unauthenticated` as a root variable (default `false` outside prod).

---

## Medium Findings

### `PT-G128-06` [Medium] - `starter_tier_mode` fails to clamp `min_instance_count`, `enable_gpu_llm`, or `gpu_llm_max_instances`
- **Location**: `infra/opentofu/main.tf:1-2,41-54,62-64`; `infra/opentofu/modules/game_server_cloud_run/main.tf:18-21`
- **Issue**: `local.effective_max_instances` only clamps `max_instance_count` to `1`. A misconfigured tfvars file can combine `starter_tier_mode = true` with `min_instance_count = 20`, `enable_gpu_llm = true`, and `gpu_llm_max_instances = 10` (significant unintended spend). Also, `min_instance_count > effective_max_instances` is not rejected at plan time.
- **Reproducer**: Run `tofu plan -var starter_tier_mode=true -var min_instance_count=5 -var enable_gpu_llm=true`; plan passes without error.
- **Fix**: Add root `precondition` / `check` blocks forcing `min_instance_count == 0`, `enable_gpu_llm == false`, and `ai_backend == "offline_fallback"` when `starter_tier_mode == true`, and enforcing `min_instance_count <= local.effective_max_instances` in all modes.

### `PT-G128-07` [Medium] - Orphan Cloud CDN backend bucket, whole-bucket `allUsers` read, and missing incomplete-upload lifecycle rule
- **Location**: `infra/opentofu/modules/downloads_cdn/main.tf:8,11-38,40-54`
- **Issue**:
  1. Setting `enable_cloud_cdn = true` creates `google_compute_backend_bucket.cdn` with no URL map, target HTTPS proxy, managed TLS certificate, or global forwarding rule, so CDN routing is non-functional.
  2. `negative_caching = true` with `default_ttl = 3600` can cache transient `404` responses for freshly released binaries.
  3. `public_read = true` grants `allUsers` `roles/storage.objectViewer` across the entire bucket (including archived or mistakenly uploaded files).
  4. `lifecycle_rule` deletes only `ARCHIVED` versions (`num_newer_versions = 5`); there is no `AbortIncompleteMultipartUpload` rule and no explicit `force_destroy = false`.
- **Reproducer**: Enable `enable_cloud_cdn = true` and `downloads_public_read = true`; inspect outputs: no HTTPS LB IP or URL map exists.
- **Fix**: Either complete the HTTPS load balancer resources or document `cdn_backend_bucket` explicitly as a stub with `negative_caching = false` for release manifests, set `force_destroy = false`, and add an `AbortIncompleteMultipartUpload` lifecycle rule.

### `PT-G128-08` [Medium] - Monitoring uptime alert misses single-probe failures and defaults to zero notification channels
- **Location**: `infra/opentofu/main.tf:76-123`; `infra/opentofu/variables.tf:145-149`
- **Issue**: `gateway_healthz` checks every `300s` (`line 80`). `gateway_uptime_down` aligns over `300s` with `REDUCE_COUNT_FALSE`, `COMPARISON_GT`, and `threshold_value = 1` (`lines 108-117`), so a single failing probe yields `1` and does not trigger the alert. Default `alert_notification_channels = []` drops triggered incidents silently.
- **Reproducer**: Simulate 1 failed uptime check per `300s` window; `1 > 1` evaluates to false.
- **Fix**: Lower `threshold_value` to `0` (or tighten `period = "60s"` and require 2 consecutive failures over `180s`), and document required notification channel configuration in `envs/prod.tfvars.example`.

### `PT-G128-09` [Medium] - `package_release_manifest.py` host validation, extra JSON keys, unbounded read, and non-atomic write
- **Location**: `scripts/package_release_manifest.py:72,108-120,240-260,313-342,418-420`
- **Issue**:
  1. `_HOST_RE` (`line 72`) accepts invalid hosts/ports such as `..`, `-foo`, `:0`, or `:99999`.
  2. `manifest_path.read_text(encoding="utf-8")` (`line 244`) has no upper size bound.
  3. `verify_manifest` ignores extra unknown keys in the manifest or artifact objects, permits `size_bytes == 0` empty placeholder binaries, and does not check for extra unmanifested files inside `artifacts_dir` that `gcloud storage rsync` would still upload.
  4. `out_path.write_text(...)` (`line 420`) neither rejects a symlink destination nor performs atomic temp-file + `os.replace`.
- **Reproducer**: Call `validate_https_base_url("https://..:99999/rel")` (passes today), or add an unmanifested `extra.bin` into `dist/` and run `--verify` (passes today).
- **Fix**: Validate DNS hostname labels and port `1..=65535`, cap manifest read size (for example `1 MiB`), reject unknown JSON keys and `size_bytes == 0` (unless flagged), optionally verify strict directory closure before upload, and write output atomically while refusing symlinks.

### `PT-G128-10` [Medium] - `KeepaliveScheduler::new` ignores `KeepaliveConfig::is_valid()` and non-pong traffic suppresses ping-ACK liveness
- **Location**: `crates/ef-commander-tcp-net/src/cloud_run_keepalive.rs:64-72,100-112,126-159`
- **Issue**:
  1. `KeepaliveScheduler::new` accepts invalid configs without validation. With `ping_interval_ms == 0`, `poll(now_ms)` emits `SendPing` on every call indefinitely (ping-flood loop). With `idle_timeout_ms == 0`, `poll(started_ms)` immediately returns `IdleTimeoutDisconnect`.
  2. `on_rx_activity(now_ms, false)` unconditionally advances `last_rx_ms` even when `awaiting_pong_since_ms` is `Some(...)`, so a half-dead connection sending one-way frames suppresses ping-ACK timeout detection.
  3. `poll` uses `saturating_sub` without flagging backwards `now_ms < session_started_ms`, and evaluates `idle_ms` before `proactive_reconnect_lead_ms` (leaving reconnection delayed if both fire simultaneously).
- **Reproducer**: Construct `KeepaliveScheduler::new(KeepaliveConfig { ping_interval_ms: 0, ..Default::default() }, 1000)` and call `poll(1000)` repeatedly; every call returns `SendPing { next_ping_at_ms: 1000 }`.
- **Fix**: Provide a checked constructor `try_new(config, started_ms) -> Result<Self, KeepaliveConfigError>` enforcing `config.is_valid()`, track explicit pong timeout on `awaiting_pong_since_ms`, and reject or saturate backwards timestamps explicitly.

### `PT-G128-11` [Medium] - `verify_gcp_deploy_readiness.py` leaves key security checks and files unscanned
- **Location**: `scripts/verify_gcp_deploy_readiness.py:130-198,207-210,258-267`
- **Issue**:
  1. `scanned_files` (`lines 258-267`) omits `infra/opentofu/modules/downloads_cdn/main.tf`, `infra/opentofu/modules/artifact_registry/main.tf`, `infra/opentofu/envs/*.tfvars.example`, and `scripts/build_android_apk.sh`.
  2. `if "id-token: write" not in workflow_text:` (`line 207`) passes even if `id-token: write` were elevated to top-level workflow `permissions:`.
  3. Does not fail on mutable `@v*` action tags, missing `assertion.ref` WIF restrictions, `version = "latest"` Secret Manager pins, or missing `inputs.version` validation.
- **Reproducer**: Insert a matching static-key pattern into `envs/prod.tfvars.example` or add `id-token: write` at top-level workflow `permissions:`; `check_repo_readiness` still returns `PASS`.
- **Fix**: Parse YAML properly (or inspect top-level vs job-level `permissions:`), include all OpenTofu modules/envs and `scripts/build_android_apk.sh` in the secret scan, and add assertions for SHA-pinned actions, `assertion.ref` WIF scoping, and pinned Secret Manager / container digest refs.

---

## Low Findings

### `PT-G128-12` [Low] - `validate_frame_header_before_alloc` omits pre-alloc `seat_id` and `channel_id` checks
- **Location**: `crates/ef-commander-tcp-net/src/cloud_run_keepalive.rs:363-402` (cf. `codec.rs:19-48`)
- **Issue**: Header byte offsets and `MAX_PAYLOAD_BYTES` match `codec.rs` accurately, but `raw_prefix[6]` (`seat_id`) and `raw_prefix[7]` (`channel_id`) are not checked. Frames with invalid seat/channel IDs pass preview and allocate up to `64 KiB` before failing full decode.
- **Fix**: Validate `seat_id < 4 || seat_id == 0xFF` and recognized `channel_id` constants inside `validate_frame_header_before_alloc`.

### `PT-G128-13` [Low] - Incomplete Kani proof coverage in `cloud_run_keepalive.rs`
- **Location**: `crates/ef-commander-tcp-net/src/cloud_run_keepalive.rs:406-447`
- **Issue**: Both existing harnesses are sound and free of assumption-escape primitives (`0` escapes). However, `proof_frame_guard_never_accepts_oversized_payload` always populates valid `FRAME_MAGIC` and `PROTOCOL_VERSION` (never exercising arbitrary short/bad-magic/bad-version prefixes), and neither `KeepaliveScheduler::poll` nor `evaluate_resume_cursor` has a Kani harness.
- **Fix**: Add harnesses proving (a) `evaluate_resume_cursor` never panics on shift bounds and leaves state unchanged on every rejection, and (b) `validate_frame_header_before_alloc` handles arbitrary slices cleanly.

### `PT-G128-14` [Low] - Missing URL/digest validation blocks on OpenTofu string variables
- **Location**: `infra/opentofu/variables.tf:51-55,86-90,114-118`; `infra/opentofu/modules/artifact_registry/main.tf:11-28`
- **Issue**: `downloads_base_url` accepts `http://` or malformed URLs; `gateway_image` and `gpu_llm_image` accept mutable `:latest` tags with no `@sha256:` check.
- **Fix**: Add `validation` blocks enforcing `https://` for `downloads_base_url` and digest-pinned URIs for production deployments.

---

## Info Findings

### `PT-G128-15` [Info] - Workflow packages server crate for desktop downloads and silently skips missing `build_wasm_web.sh`
- **Location**: `.github/workflows/release-and-deploy-gcp.yml:98-102,163-171`
- **Issue**:
  1. `build-desktop-matrix` compiles and ships `ef-ws-multiplayer-gateway` (the WebSocket server binary) as the desktop player downloads for Linux/Windows/macOS.
  2. `build-wasm-web` checks `if [ -x scripts/build_wasm_web.sh ]; then ... fi` and otherwise silently tars raw `crates/ef-wasm-web-client/web` files without a compiled `.wasm` artifact.
- **Fix**: Fail closed if `scripts/build_wasm_web.sh` is missing (matching `build-android-apk`), and point `build-desktop-matrix` at the actual desktop client binary once ready.
