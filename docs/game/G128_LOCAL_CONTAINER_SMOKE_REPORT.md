# G128 Local Container Smoke Test Report

## Summary

Real end-to-end Docker build and live rootless container smoke test for `deploy/Containerfile.game-gateway` running the new standalone binary `crates/ef-ws-multiplayer-gateway/src/main.rs`.

## Build Metadata (Measured)

- **Builder Image Tag**: `rust:1.99.1-slim-bookworm` (matches `rust-toolchain.toml` channel `1.99.1`, resolved directly from Docker Hub)
- **Runtime Image Tag**: `debian:bookworm-slim`
- **Build Context**: `39.98 MB` (pruned via root `.dockerignore`)
- **Cargo Build Step**: `113.5 s` (`cargo build --release --locked -p ef-ws-multiplayer-gateway --bins`, `CARGO_BUILD_JOBS=2`)
- **Total `docker build` Wall-Clock Duration**: `128 s`
- **Output Image Tag**: `elysian-fields/game-gateway:smoke`
- **Image ID**: `sha256:8b1bf1bdf38a72b3706062ed60bf64933a43bca3aeed85a7fdf9b71605632528`
- **Image Size**: `93,506,650 bytes` (`93.5 MB`, `amd64`)
- **Configured User**: `10001:10001` (`efgateway`)

## Live Container Smoke Test (Measured)

- **Command**: `docker run -d --name ef-gateway-smoke -p 127.0.0.1:18080:8080 elysian-fields/game-gateway:smoke`
- **Runtime Identity (`docker exec id`)**: `uid=10001(efgateway) gid=10001(efgateway) groups=10001(efgateway)`
- **Readiness**: `READY_AFTER_ATTEMPT=1` (healthy on first 1 s poll)
- **Startup Log**:
  `ef-ws-multiplayer-gateway listening on 0.0.0.0:8080 (upstream=127.0.0.1:46291 [embedded-loopback], web_root=enabled, ai_backend=offline, downloads_base=/downloads/files)`
- **Smoke Script (`bash scripts/smoke_test_cloud_run_container.sh http://127.0.0.1:18080`)**: PASS
  - `/healthz`: `{"status":"ok","upstream_tcp":"127.0.0.1:46291","active_ws_clients":0}`
  - `/readyz`: `{"status":"ready","ready":true,"upstream_tcp":"127.0.0.1:46291","active_ws_clients":0}`
  - `/api/downloads/manifest.json`: `200 OK` listing all 6 platforms (`wasm-web`, `windows-x86_64`, `macos-arm64`, `macos-x86_64`, `linux-x86_64`, `android-apk`)
  - `/downloads`: `200 OK` HTML catalog (`Elysian Fields Multi-Platform Downloads`)
- **Static Web Bundle (`http://127.0.0.1:18080/elysianfields/`)**:
  - Status: `HTTP/1.1 200 OK` (`13,401` bytes, `text/html; charset=utf-8`)
  - `Cross-Origin-Opener-Policy: same-origin`
  - `Cross-Origin-Embedder-Policy: require-corp`
  - `X-Content-Type-Options: nosniff`
  - `Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self' ws: wss:; frame-ancestors 'none'`
- **Cleanup**: Container `ef-gateway-smoke` removed via exit trap (`docker rm -f ef-gateway-smoke`).

## Notes

- Zero secrets are baked into either build or runtime layers.
- When `EF_UPSTREAM_TCP_ADDR` is unset, `main.rs` spawns an embedded loopback `DedicatedCommanderServer` on `127.0.0.1:0` so the single Cloud Run container starts self-contained.
- `Cargo.toml` and `Cargo.lock` were untouched; Cargo auto-discovers `crates/ef-ws-multiplayer-gateway/src/main.rs`.
- Offline `cargo fmt`, `cargo clippy --all-targets --offline --locked -- -D warnings`, `cargo test --offline --locked` (`35/35`), `check_wall.py` (`2585/0`), and `DRY Ratchet` (`PASS`, `fnv1a_fn: 93`) all passed.
- Note: `sha256_placeholder` values in `/api/downloads/manifest.json` remain zeroed until release artifacts are packaged and published with `scripts/package_release_manifest.py`.
