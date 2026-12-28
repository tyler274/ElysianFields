# G140 WebSocket Origin Allowlist and Replay Sync Hardening

## Scope

- Crate: `ef-ws-multiplayer-gateway`
- Files changed:
  - `crates/ef-ws-multiplayer-gateway/src/ws.rs`
  - `crates/ef-ws-multiplayer-gateway/src/gateway.rs`
  - `crates/ef-ws-multiplayer-gateway/src/lib.rs`
  - `crates/ef-ws-multiplayer-gateway/src/main.rs`
  - `crates/ef-ws-multiplayer-gateway/tests/desktop_wasm_crossplay_e2e.rs`
  - `crates/ef-ws-multiplayer-gateway/tests/ws_origin_allowlist_tests.rs`
  - `docs/game/G140_WS_ORIGIN_ALLOWLIST.md`

## Origin Allowlist Policy (`WsOriginPolicy`)

1. **Strict Origin Parsing (`normalize_origin`)**:
   - Accepts only `<http|https>://<host>[:<port>]` (ASCII lowercase normalization, default port
     stripping for `:80` and `:443`, bracketed IPv6 support).
   - Rejects empty strings, `null`, wildcards (`*`), paths, queries, fragments, userinfo (`@`),
     non-HTTP(S) schemes, port `0` / out-of-range ports, control bytes, whitespace, and
     comma-merged duplicate `Origin` headers.
2. **Fail-Closed Validation (`validate_ws_upgrade` & `validate_ws_upgrade_with_policy`)**:
   - **Absent `Origin`**: allowed when `allow_missing_origin == true` (default `true` for
     non-browser native desktop/CLI clients and existing tests); fails closed with
     `HTTP 403 Forbidden` when `allow_missing_origin == false`.
   - **Explicit allowlist non-empty** (`WsGatewayConfig::with_allowed_origins` /
     `EF_ALLOWED_ORIGINS`): accepts only matching normalized entries; all other origins fail
     closed with `HTTP 403 Forbidden` (even if same-origin as `Host`).
   - **Default empty allowlist**: requires strict same-origin authority match against the HTTP
     `Host` header; cross-origin upgrades and upgrades missing `Host` fail closed with
     `HTTP 403 Forbidden`.
   - **Configuration validation**: `WsGatewayConfig::validate()` rejects invalid allowlist
     entries (wildcards, `null`, paths, non-HTTP(S) schemes) at startup.
   - **Backwards compatibility**: `validate_ws_upgrade(req)` keeps its signature while enforcing
     the default `WsOriginPolicy`. RFC 6455 errors still map to `HTTP 400 Bad Request`.
3. **Environment Configuration (`main.rs`)**:
   - `EF_ALLOWED_ORIGINS`: optional comma-separated origin allowlist.
   - `EF_ALLOW_MISSING_ORIGIN`: optional boolean (`true`/`false`/`1`/`0`) controlling absent
     `Origin` handling.

## Crossplay E2E Race Hardening

In `crates/ef-ws-multiplayer-gateway/tests/desktop_wasm_crossplay_e2e.rs`, a periodic server
auto-pass tick right after Seat 2 reconnect could advance all sockets past the digest captured
by `RequestReplay` before every socket drained simultaneously. The replay convergence check
now verifies every earlier `.efreplay` export completely and retries capture (up to 3 rounds)
only when all 4 seats and the spectator have moved together onto a newer digest, preserving the
full equality assertion with zero weakening.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-ws-multiplayer-gateway -- --check`
- `cargo clippy -j 2 -p ef-ws-multiplayer-gateway --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown --lib -p ef-ws-multiplayer-gateway --offline --locked`
- `cargo test -j 2 -p ef-ws-multiplayer-gateway --offline --locked`
- `cargo test -j 2 -p ef-ws-multiplayer-gateway --test desktop_wasm_crossplay_e2e --offline --locked` (3x)
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
