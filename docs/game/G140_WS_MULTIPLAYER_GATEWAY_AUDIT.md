# G140 WS Multiplayer Gateway Audit

Audit and hardening pass on `crates/ef-ws-multiplayer-gateway/src/`:

- **HTTP request smuggling hardening**: Tightened `http.rs::parse_http_request` to accept only `HTTP/1.1` / `HTTP/1.0` and reject bare `\r` or `\n` inside header names or values.
- **Downloads base URL hardening**: Rejected ASCII control bytes, whitespace, and non-ASCII bytes in `http.rs::validate_download_base_url`.
- **RFC 6455 close code validation**: Validated echoed client WebSocket close status codes in `gateway.rs` (`1000..=1003 | 1007..=1014 | 3000..=4999`), mapping invalid/reserved codes to `WS_CLOSE_PROTOCOL_ERROR` (`1002`).
- **Pure-ASCII source**: Replaced the non-ASCII en-dash (`U+2013`) in `ws.rs:78` doc comment with ASCII `-`.
- **Verified invariants**: Confirmed duplicate comma-joined `Origin` headers fail closed in `WsOriginPolicy`, `ActiveClientGuard` releases slots on drop/error, `SeatReplayWindow` and `can_view_decklist_payload` enforce zero-escape Kani proofs, and `sanitize_relayed_voice_meta` forces `aha_narrator` fallback on commercial profiles.
