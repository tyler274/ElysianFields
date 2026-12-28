# G140 WASM Web Client QA Report

## Scope

- Crate: `ef-wasm-web-client`
- Owned test file: `crates/ef-wasm-web-client/tests/g140_wasm_web_client_qa_tests.rs`
- Owned doc file: `docs/game/G140_WASM_WEB_CLIENT_QA.md`
- Source edits: none

## Verified Invariants

1. **WebSocket Route Validation and Subpath Handling**
   - Verified `ConnectWebSocket` rejects empty, whitespace, scheme-less, non-`ws://`/`wss://`, and truncated (`<= 6` char) URLs without mutating `MultiplayerStatus::Disconnected`.
   - Verified `wss://` URLs carrying `/elysianfields/ws?room=alpha` trim leading/trailing whitespace, preserve subpath and query string, set `MultiplayerStatus::Ready`, and navigate to `WasmScreen::Lobby`.
   - Verified `DisconnectWebSocket` clears URL and status, and `Navigate` covers all five `WasmScreen` slugs.
2. **Live Settings Clamping, VRAM Tiers, and HUD Digest Parity**
   - Verified `apply_live_settings_pure` clamps `requested_transition_ms` to `1_000` when `reduced_motion == false`, forces `0` ms when `reduced_motion == true`, guarantees `restarts_required == 0`, and saturates `hot_swap_count` at `u64::MAX`.
   - Verified exact `classify_browser_vram_tier` boundaries (`750/1000` Safe, `751/1000` Amber, `900/1000` Amber, `901/1000` Critical, and `u32::MAX/1` Critical without overflow).
   - Verified `BrowserLiveHudSnapshot::build` emits deterministic `digest_fnv1a` and changes when `DecklistVisibility` flips.
3. **Malformed Command Resilience and Toast Bounding**
   - Verified fresh `WasmArenaController::new()` instances emit byte-identical initial `snapshot_json()`.
   - Exercised 19 malformed/invalid JSON commands plus a 32 KiB unknown payload and `record_external_error`: zero panics, valid JSON snapshot always returned with `error:` status, non-decreasing `revision`, and toast queue strictly capped at 8 entries.
   - Verified out-of-range `SetChatViewer { seat: 99 }` fails closed to `chat_viewer:spectator`.
   - Verified `WasmCommand::ConnectWebSocket` JSON round-trip equality.

## Notes

- **`/elysianfields` Base Path Ownership**: `ef-wasm-web-client` contains no hardcoded `/elysianfields` path logic; HTTP route mapping for `/elysianfields` is handled server-side in `ef-ws-multiplayer-gateway`. Browser-side WebSocket subpath preservation (`/elysianfields/ws?...`) is verified above.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-wasm-web-client -- --check`
- `cargo clippy -j 2 -p ef-wasm-web-client --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-wasm-web-client --offline --locked`
- `cargo test -j 2 -p ef-wasm-web-client --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
