# G140 WS Multiplayer Gateway QA Report

## Scope

- Crate: `ef-ws-multiplayer-gateway`
- Owned test file: `crates/ef-ws-multiplayer-gateway/tests/g140_ws_multiplayer_gateway_qa_tests.rs`
- Owned doc file: `docs/game/G140_WS_MULTIPLAYER_GATEWAY_QA.md`
- Source edits: none

## Verified Invariants

1. **WebSocket Frame Size Caps and Error-to-Close-Code Mapping**
   - Verified `try_pop_ws_frame` rejects non-zero `RSV1..RSV3` bits, reserved opcodes (`0x3`, `0x4`, `0x7`, `0xB`, `0xF`), fragmented control frames, control payloads over 125 bytes, masking mismatches, non-minimal 16-bit and 64-bit length encodings, and high-bit-set 64-bit lengths, mapping all of them to `WS_CLOSE_PROTOCOL_ERROR` (1002).
   - Verified caller caps above `MAX_WS_FRAME_BYTES` (1 MiB) still clamp to `MAX_WS_FRAME_BYTES` and map `PayloadTooLarge` to `WS_CLOSE_MESSAGE_TOO_BIG` (1009).
   - Verified 64-bit extended payload encoding/decoding round-trips cleanly at 65,536 bytes and `encode_close_payload` truncates multi-byte UTF-8 reasons on char boundaries within `MAX_CONTROL_PAYLOAD_BYTES` (125).
2. **HTTP Upgrade and Auth Primitive Validation**
   - Verified `validate_ws_upgrade` accepts multi-token `Connection: keep-alive, Upgrade` with exact RFC `Sec-WebSocket-Accept` output and rejects non-GET methods, wrong paths, bad `Upgrade`/`Connection`/`Sec-WebSocket-Version` headers, whitespace-only keys, and keys exceeding 128 bytes.
   - Verified `parse_http_request` rejects oversized headers, invalid UTF-8, non-HTTP/1.x versions, malformed header lines, and empty header names, and merges duplicate headers with `", "`.
   - Verified `ct_eq_bytes` handles empty/length-mismatched/single-bit-mismatched slices and `is_valid_uuid_syntax` rejects bad lengths, separators, and non-hex characters while accepting uppercase hex.
3. **Per-Seat Redaction, Replay Window, Voice Fallback, and AI Proxy Guards**
   - Verified `redact_gateway_decklist_frame` strips `hand_cards` and `library_order` for unauthenticated spectators (`recipient_seat: None`) even under `DecklistVisibility::Open`, and strips commanders and decklists under `Closed`.
   - Verified `sanitize_relayed_voice_meta` enforces `GATEWAY_FALLBACK_NARRATOR_UUID` under `Commercial` for `non_commercial_only` or malformed UUIDs and locks `fallback_voice_uuid` to the canonical narrator UUID.
   - Verified `SeatReplayWindow::new(0)` floors `max_forward_jump` to `1` and rejects jumps/duplicates accurately.
   - Verified `process_ai_proxy_exchange` rejects empty prompts, accepts exact `MAX_AI_PROMPT_BYTES` (1024), guards `u32::MAX` token overflow in `try_consume_ai_budget_pure`, and scrubs bidi-reversed spoiler attempts prior to Book 5A.
4. **Deterministic Privacy Digest Parity**
   - Verified `gateway_privacy_digest_hex` is deterministic, 16 hex chars long, and sensitive to `highest_seq` and voice fallback changes.

## Notes

- **Origin Header Enforcement**: `validate_ws_upgrade` checks HTTP method, `/ws` path, `Upgrade: websocket`, `Connection: Upgrade`, `Sec-WebSocket-Version: 13`, and `Sec-WebSocket-Key`; it does not enforce an `Origin` header allowlist inside the upgrade validator itself.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-ws-multiplayer-gateway -- --check`
- `cargo clippy -j 2 -p ef-ws-multiplayer-gateway --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown --lib -p ef-ws-multiplayer-gateway --offline --locked`
- `cargo test -j 2 -p ef-ws-multiplayer-gateway --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
