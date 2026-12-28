# G140.165 Quests & Mastery Pass QA (`ef-quests-mastery-pass`)

Status: PASS
Crate: `crates/ef-quests-mastery-pass`
Test File: `crates/ef-quests-mastery-pass/tests/g140_quests_mastery_pass_qa_tests.rs`

## Scope Verified

- **Daily/weekly rollover and reroll bounds**: Verifies identical `(seed, day)` initialization, `DAILY_QUEST_SLOTS`/`WEEKLY_QUEST_SLOTS` counts, no-op on same or backward day indices (`rotate_to_day`), daily-only rotation on day `6` vs dual daily+weekly rotation and reroll reset on day `7`, and reroll guards (`CannotRerollWeekly`, `NoRerollsRemaining`, `QuestNotRerollable`).
- **Quest claim conservation and duplicate-claim rejection**: Verifies `QuestNotFound`, `QuestIncomplete`, `ZeroAmount`, overflow-clamped progress (`applied == target`), exact wallet and `mastery.lifetime_xp` crediting on claim, and fail-closed `QuestAlreadyClaimed` without double-crediting.
- **Mastery track reward conservation and idempotency**: Verifies 50 contiguous tiers in `default_mastery_track()`, `ZeroAmount`, `InvalidMasteryLevel` (`0`, `51`), `AstralPassRequired`, exact `Free` lane sum via `claim_all_mastery_rewards()`, empty repeat claim-all, isolated `Astral` lane payout after unlock, and `validate_invariants()`.
- **Tamper-evident envelopes and deterministic showcase**: Rejects whitespace `player_id`, round-trips `SaveEnvelope` via `decode_and_verify_envelope`, rejects `UnsupportedSchemaVersion` and `DigestMismatch` on tampered digest or payload, and verifies byte-identical pure-ASCII `showcase_quests_mastery_pass()` / `showcase_quests_mastery_pass_json()`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-quests-mastery-pass -- --check`
- `cargo clippy -j 2 -p ef-quests-mastery-pass --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-quests-mastery-pass --offline --locked`
- `cargo test -j 2 -p ef-quests-mastery-pass --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
