# G142.27 Politics, Ante Deals & Whisper Isolation QA

Crates:
- `crates/ef-mtg-politics` (`tests/g142_politics_ante_deals_qa.rs`)
- `crates/ef-table-chat-whispers` (`tests/g142_whisper_isolation_qa.rs`)

## Verified Invariants

### `ef-mtg-politics`
1. **NPC/Environment/Direct escrow modes & unanimous Ante consent (`npc_escrow_and_consent_ledger.rs`)**:
   - `can_enter_escrow` and `propose_deal` reject `StarterDeckProtected` and `LearnedGemDesignPermanent` unconditionally (`ProtectedAssetRejected`).
   - Empty party masks fail closed (`EmptyPartySet`); outsider and out-of-range seats fail closed (`SeatNotInParty`, `SeatOutOfRange`).
   - `lock_deal` requires unanimous consent across all party seats (`MissingUnanimousConsent`) and forbids double-locking or post-lock consent (`InvalidDealState`).
   - Broker fees match contract (`DirectPlayer = 0`, `NpcEnforced = 500`, `EnvironmentEnforced = 250` bps).
2. **Breach reputation penalties, settlement & expiry (`npc_escrow_and_consent_ledger.rs`, `deals.rs`)**:
   - `record_breach` adds mode-specific penalty bonuses (`NpcEnforced +250`, `EnvironmentEnforced +500` bps) clamped within `[MIN_REPUTATION_BPS, MAX_REPUTATION_BPS]`.
   - `settle_honored` credits all participating seats; `compute_ledger_digest_64` is deterministic across repeated runs.
   - `PoliticsBoard::fulfill_deal` transitions active deals and rejects post-fulfillment breach reports.

### `ef-table-chat-whispers`
1. **Anti-spoof sender binding, payload bounds & rate limiting (`whisper_guard.rs`)**:
   - `WhisperIsolationGuard::validate_and_accept` rejects unauthenticated callers, spoofed sender seats, self-whispers, control characters, blank payloads, oversized payloads, and blocked Book 1-4B spoilers without consuming the victim's rate-limit quota.
   - Fixed-window quota enforces `max_messages_per_window` and reports exact `retry_at_tick`; `eval_window_step` fails closed on zero window or zero cap and resets cleanly on window rollover.
2. **Third-party redaction, Book 1-4B spoiler scrubbing & deterministic digests (`whisper_guard.rs`)**:
   - `project_whisper_for_viewer` hides payload, sender, recipient, and `spoiler_scrubbed` from bystanders (`SEAT_2`, `SEAT_3`) and spectators (`None`), while exposing them to `SEAT_0` and `SEAT_1`.
   - Scrub mode strips the gated v4.x token without rejecting; replay `digest_hex` is strictly deterministic.

## Notes (Zero Fabricated Claims)

- Zero blocking bugs uncovered in either crate.
- Observation: `PoliticsBoard` (`deals.rs`) uses explicit `fulfill_deal` transitions rather than an automatic turn-based `expire_deals(turn)` method.

## Verification Results

- `cargo fmt -p ef-mtg-politics -p ef-table-chat-whispers -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-politics -p ef-table-chat-whispers --all-targets -- -D warnings`: PASS (0 warnings, 0.50s)
- `cargo test -j 2 --offline --locked -p ef-mtg-politics -p ef-table-chat-whispers --lib --tests`: PASS (91/91: `ef-mtg-politics` 39/39, `ef-table-chat-whispers` 52/52)
- `python3 scripts/check_wall.py`: PASS (3658 file(s) scanned, 0 violations)
