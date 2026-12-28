# WebSocket Multiplayer Gateway Privacy and Anti-Replay Guard

Pure-integer, zero-float, `wasm32`-clean hardening module in
`crates/ef-ws-multiplayer-gateway/src/privacy_and_replay_guard.rs`.

## Features

1. **Closed-Decklist Frame Redaction (`redact_gateway_decklist_frame`)**
   - Strips `decklist_cards` for non-owners without host-validator role when
     `GatewayFrameVisibility::Closed` is active.
   - Always strips `hand_cards` and `library_order` for non-owners.
2. **Per-Seat Anti-Replay Sequence Window (`SeatReplayWindow`)**
   - `64`-packet sliding bitmap rejecting zero sequences, duplicates, stale frames,
     and forward jumps exceeding `max_forward_jump`.
3. **Constant-Time Token Comparison (`ct_eq_bytes`)**
   - Length-safe, zero-early-exit byte slice comparison.
4. **Commercial Voice Metadata Gate (`sanitize_relayed_voice_meta`)**
   - Forces `non_commercial_only` dialogue frames under `GatewayVoiceProfile::Commercial`
     to fall back to narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
5. **Deterministic Digest (`gateway_privacy_digest_hex`)**
   - Reuses `ef_commander_tcp_net::fnv1a_64` (`ef_core::digest::fnv1a_64`).

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_replay_window_rejects_zero_stale_and_duplicate`
- `verify_closed_decklist_visibility_access_control`
