# Game Gateway: Cloud Run Hosting, Downloads Catalog & AI Inference Proxy

## HTTP Endpoints

All HTTP endpoints emit strict cross-origin isolation headers for WASM shared
memory compatibility (`Cross-Origin-Opener-Policy: same-origin` and
`Cross-Origin-Embedder-Policy: require-corp`) without interfering with `/ws`
WebSocket upgrades:

- `GET /healthz`: Cloud Run startup/liveness probe (`200 OK`, `{"status":"ok",...}`).
- `GET /readyz`: Readiness probe (`200 OK`, `{"status":"ready","ready":true,...}`).
- `GET /api/downloads/manifest.json`: Multi-platform release manifest covering
  `wasm-web`, `windows-x86_64`, `macos-arm64`, `macos-x86_64`, `linux-x86_64`,
  and `android-apk`, driven by `EF_DOWNLOADS_BASE_URL` (HTTPS or safe relative
  `/path`; rejects `..`, backslashes, and dangerous URI schemes).
- `GET /downloads`: HTML catalog (or JSON when `Accept: application/json`).
- `GET /elysianfields/` and `/bevy_app.html`: Hardened static WASM bundle routes.

## AI Inference Proxy (`ai_inference_proxy.rs`)

- Dual backend routing (`GeminiApiFreeTier`, `LocalLlmCloudRunGpu`,
  `OfflineDeterministicFallback`) failing closed to offline fallback whenever
  upstream backends are unconfigured.
- Pure-integer per-seat request and token budgets (`SeatAiBudgetState`).
- Book 1-4B Unicode-confusable Spoiler Firewall scrubbing (`\u{...}` escapes).
- Secret-echo blocking (`GEMINI_API_KEY`, `AIza`, `sk-`, `BEGIN PRIVATE KEY`).
- Strict `Commercial` fallback enforcing canonical narrator UUID
  `00613a3b-6460-4b4c-81df-13b06418310e`.
- Formal Coverage (zero assumption escapes):
  - `prove_ai_budget_never_exceeds_cap`
  - `prove_unconfigured_upstream_falls_back_offline`

## Rootless Container

- `deploy/Containerfile.game-gateway`: multi-stage `rust:1.99.1-slim-bookworm`
  -> `debian:bookworm-slim` running as non-root UID/GID `10001`, honoring
  Cloud Run `$PORT` (default `8080`) with zero baked secrets.
- `deploy/docker-compose.game.yml`: local read-only compose definition.
- `scripts/smoke_test_cloud_run_container.sh`: HTTP smoke check script.
