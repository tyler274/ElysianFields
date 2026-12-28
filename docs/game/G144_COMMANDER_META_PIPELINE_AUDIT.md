# G144 Commander Meta Pipeline Audit Report

## Scope

Deep audit, targeted sanitization fix, and regression QA across four crates:

- `crates/ef-commander-deck-compiler`
- `crates/ef-commander-deck-harvester`
- `crates/ef-commander-matchmaker`
- `crates/ef-commander-synergy-graph`

No `Cargo.toml`, `Cargo.lock`, or rules corpus edits were made.

## Findings and Changes

### 1. `ef-commander-deck-compiler` (`src/resolver.rs`)

- **Fix**: `normalize_lookup_name` previously did not strip ASCII/Unicode control characters (`char::is_control()`) or invisible formatting / Unicode bidi override and isolate characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`). Added filtering inside `normalize_lookup_name` so spoofed card names normalize cleanly to canonical lookup keys (e.g., `"sol ring"`, `"fire // ice"`).
- **Added QA**: `crates/ef-commander-deck-compiler/tests/g144_deck_compiler_sanitization_qa.rs` (2 tests).

### 2. `ef-commander-deck-harvester`

- **Audit**: clean. Batch quota clamping (`1..=1_024`), bucket capacity clamping (`1..=1_024`), token-bucket refill conservation, exact `accepted + duplicate + rejected == submitted` accounting with checked-add `CounterOverflow`, and 16 MiB payload cap all hold.
- **Added QA**: `crates/ef-commander-deck-harvester/tests/g144_deck_harvester_bounds_qa.rs` (2 tests).

### 3. `ef-commander-matchmaker`

- **Audit**: clean. Pure-integer `expected_score_bps` preserves exact symmetry (`p(d) + p(-d) == 10_000`) across `i32::MIN..=i32::MAX`, `SeasonLeaderboard::record_pod_winner` conserves `total_elo_pool()` identically, and `showcase_commander_matchmaker` is deterministic.
- **Added QA**: `crates/ef-commander-matchmaker/tests/g144_matchmaker_elo_bounds_qa.rs` (2 tests).

### 4. `ef-commander-synergy-graph`

- **Audit**: clean. `BoundedSynergyGraph` enforces node/edge limits, rejects self-loops, duplicate edges, and weights `> MAX_SYNERGY_BPS` (`10_000`), fails closed on cycles (`CycleDetected`) and traversal budget exhaustion (`StepBudgetExceeded`), and saturates combo scores cleanly at `10_000` bps.
- **Added QA**: `crates/ef-commander-synergy-graph/tests/g144_synergy_graph_bounds_qa.rs` (2 tests).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-commander-matchmaker -p ef-commander-synergy-graph -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-commander-matchmaker -p ef-commander-synergy-graph --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-commander-matchmaker -p ef-commander-synergy-graph --lib --tests`: PASS (`191/191`):
  - `ef-commander-deck-compiler`: `58/58` (lib `0`, `deck_compiler_tests` `32`, `g140_commander_deck_compiler_audit_tests` `3`, `g140_decklist_format_matrix_tests` `6`, `g141_deck_compiler_qa` `2`, `g143_deck_compiler_qa` `2`, `g144_deck_compiler_sanitization_qa` `2`, `partner_ci_and_basic_land_bounds_tests` `1`, `qa_decklist_import_playtest` `10`)
  - `ef-commander-deck-harvester`: `35/35` (lib `0`, `deck_harvester_tests` `18`, `g140_commander_deck_harvester_audit_tests` `4`, `g140_commander_deck_harvester_qa_tests` `4`, `g141_deck_harvester_qa` `2`, `g143_deck_harvester_qa` `2`, `g144_deck_harvester_bounds_qa` `2`, `harvester_quota_and_dedup_bounds_tests` `3`)
  - `ef-commander-matchmaker`: `55/55` (lib `0`, `ante_visibility_and_pod_fairness_tests` `2`, `ascii_hud_snapshot_tests` `2`, `g140_commander_matchmaker_audit_tests` `2`, `g140_commander_matchmaker_qa_tests` `3`, `g141_matchmaker_qa` `4`, `g142_matchmaker_bracket_qa` `4`, `g143_matchmaker_fairness_qa` `3`, `g144_matchmaker_elo_bounds_qa` `2`, `matchmaker_tests` `30`, `rule0_pod_matcher_tests` `3`)
  - `ef-commander-synergy-graph`: `43/43` (lib `0`, `bounds_and_cycle_audit_tests` `3`, `g140_commander_synergy_graph_audit_tests` `2`, `g140_commander_synergy_graph_qa_tests` `4`, `g143_synergy_determinism_qa` `2`, `g143_synergy_graph_qa` `2`, `g144_synergy_graph_bounds_qa` `2`, `synergy_tests` `28`)
- `python3 scripts/check_wall.py`: PASS (`3946 file(s) scanned, 0 violations`)
