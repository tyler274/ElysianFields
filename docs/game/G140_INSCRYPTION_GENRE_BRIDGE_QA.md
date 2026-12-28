# G140.140 Inscryption Genre Bridge QA (`ef-inscryption-genre-bridge`)

Status: PASS
Crate: `crates/ef-inscryption-genre-bridge`
Test File: `crates/ef-inscryption-genre-bridge/tests/g140_inscryption_genre_bridge_qa_tests.rs`

## Scope Verified

- **Cross-genre handoff matrix and saturation bounds**: Verifies all 16 `(from, to)` pairs across `HandoffMode::ALL` (`CommanderPod`, `HsrStoryEncounter`, `RoguelikeExtraction`, `LapidaryWorkshop`) under both `extraction_failed = false` and `true`, confirming starter deck preservation, append-only bitwise-OR `learned_design_mask`, pending-vs-banked shard settlement, and saturating `u32::MAX` / `u64::MAX` bounds. Note: card-level sacrifice/ante mechanics live in sibling crates rather than `ef-inscryption-genre-bridge`.
- **Rule-0 privacy preservation and digest sensitivity**: Verifies `HandoffPrivacySetting` `snake_case` serde round-trips and `decklists_visible()` across all 3 variants, confirms `explicit_admin_privacy_change: None` never alters privacy, matches `HandoffInvariantReceipt.digest_hex` against `handoff_state_fnv1a`, and verifies digest sensitivity to every single field mutation.
- **Transition matrix consistency**: Cross-checks all 36 `transition_matrix()` rules against `is_transition_legal`, `legal_targets_from`, `base_transition_latency_ms`, and `dormant_blocked` (`11` dormant-blocked edges with `0 ms` latency and `16` allowed edges with positive latency), plus pure-ASCII `GenreNode::Display`.
- **Serialization and `RunContext` digest contracts**: Verifies unique ASCII `HandoffMode` labels and serde round-trips for `HandoffMode`, `CrossGenreCarryoverState`, and `HandoffInvariantReceipt`, plus `RunContext::digest()` sensitivity to `cleared_volumes`, `completed_lessons`, and `curio_tags`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-inscryption-genre-bridge -- --check`
- `cargo clippy -j 2 -p ef-inscryption-genre-bridge --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-inscryption-genre-bridge --offline --locked`
- `cargo test -j 2 -p ef-inscryption-genre-bridge --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
