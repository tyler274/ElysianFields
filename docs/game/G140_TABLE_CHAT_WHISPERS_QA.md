# G140.183: `ef-table-chat-whispers` QA Verification

## Scope
Integration QA suite in `crates/ef-table-chat-whispers/tests/g140_table_chat_whispers_qa_tests.rs` exercising the public API of `ef-table-chat-whispers` with zero source edits and zero new dependencies.

## Verified Invariants
- **Whisper and Alliance Isolation / Non-Participant Redaction**:
  - Public messages reach all 4 seats and spectators, whispers reach only sender and recipient, and alliance messages reach only alliance members; all projections pass `verify_no_leak`.
  - Sender binding, recipient authorization, `SelfWhisper`, `WhisperSenderMismatch`, and invalid solo alliance channels fail closed.
- **Message Length, Control-Char, Spoiler Firewall, and Rate-Limit Bounds**:
  - `SeatId::new(4)` rejects out-of-range seats; `validate_message_text` rejects empty text, oversized messages (`> DEFAULT_MAX_MESSAGE_BYTES`), and control characters.
  - `SpoilerFirewall` blocks a dynamically constructed gated v4.x token without echoing the term in the error message.
  - Token-bucket rate limiting rejects burst overflow and refills deterministically after `window_ticks`.
- **Determinism, Pure ASCII, and JSON Round-Trip**:
  - Identical `TableChatLog` sequences yield identical `digest()`, `digest_hex()`, and pure-ASCII `to_json()`/`from_json()` round-trips.
  - `showcase_table_chat_whispers()` and `showcase_table_chat_whispers_json()` are byte-identical, pure ASCII, and round-trip cleanly.
