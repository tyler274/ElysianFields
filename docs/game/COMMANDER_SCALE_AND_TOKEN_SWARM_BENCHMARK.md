# Commander Scale, 1,000+ Token-Swarm, Layer/Subgame, and Policy Matrix Benchmark

- Crate: `crates/ef-commander-chaos-simulator`
- Module: `crates/ef-commander-chaos-simulator/src/scale_bench.rs`
- Test Suite: `crates/ef-commander-chaos-simulator/tests/commander_scale_and_swarm_tests.rs`
- Unsafe Code Policy: `#![forbid(unsafe_code)]`
- Determinism: `SplitMix64` + `BTreeMap`/`BTreeSet` + FNV-1a 64-bit replay digests (`wasm32`-clean library module; wall-clock timing isolated in integration tests)
- Encoding: Pure printable ASCII (`0x20..=0x7E`)

## 1. Scope and Workspace Integration

All added dependencies in `crates/ef-commander-chaos-simulator/Cargo.toml` are pre-existing internal workspace crates (zero new external dependencies, zero external `Cargo.lock` churn):

- `ef-format-ruleset-engine`: `AnteRulesetMode`, `DecklistVisibility`, `ForgedVariantPolicy`, `FormatId`, `LobbyRulesetOverride`, `RulesetError`, `apply_ruleset_override`, `builtin_ruleset`
- `ef-mtg-rules`: `BaseCharacteristics`, `CounterKind`, `EffectModification`, `FormatRules`, `GameState`, `KeywordAbility`, `Layer`, `ObjectId`, `PlayerId`, `PtSublayer`, `ZoneContents`, `ZoneId`, `ZoneKind`

Existing direct workspace dependencies reused:

- `ef-mtg-full-rules-audit`: `eval_blood_moon_urborg`, `eval_humility_opalescence`, `eval_full_seven_layers`
- `ef-mtg-subgames`: `DependentEffect`, `OrderReason`, `ReplacementChoiceOrder`, `ReplacementEvent`, `ReplacementEventKind`, `ReplacementKind`, `ReplacementPriority`, `ReplacementRule`, `SubgameConfig`, `SubgameError`, `SubgameLossPenalty`, `SubgameSession`, `evaluate_with_dependencies`, `resolve_replacement_chain`
- `ef-mtg-tournament`: `TournamentFormat`

## 2. Pillar 1: 1,000+ Simultaneous Token-Swarm Benchmark

Simulates a 4-player Commander board with exponential *Scute Swarm* token growth, *Doubling Season* replacements evaluated through `ef_mtg_subgames::resolve_replacement_chain`, *Cathars' Crusade* global `+1/+1` counter sweeps across the active seat's materialized tokens, periodic toughness/damage SBA sweeps, and exact equivalence-bucket conservation (`sum(buckets.values()) == tokens.len()`).

All timings were measured in the `dev` profile (unoptimized debug binary) via `std::time::Instant` against a `< 16.6 ms` (60 Hz frame) per-tick target:

| Benchmark | Peak Live Tokens | Final Live Tokens | Per-Seat Counts (`P1..P4`) | Distinct Buckets | Steady Ticks (`>= 1024`) | Doubling Season Apps | Cathars Counters | SBA Cleared | p50 (ms) | p95 (ms) | max (ms) | Target (`< 16.6 ms`) | Replay Digest |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `TOKEN_SWARM_1024` (all 64 ticks) | 1,536 | 1,536 | `[625, 625, 161, 125]` | 15 | 51 | 30 | 20,588 | 0 | 0.0771 | 0.1536 | 0.5633 | PASS | `0x60f93d6fe5d32eb9` |
| `TOKEN_SWARM_1024` (steady `>= 1,024`) | 1,536 | 1,536 | `[625, 625, 161, 125]` | 15 | 51 | 30 | 20,588 | 0 | 0.0773 | 0.1478 | 0.1690 | PASS | `0x60f93d6fe5d32eb9` |
| `TOKEN_SWARM_4096` (all 48 ticks) | 4,096 | 4,096 | `[1909, 729, 729, 729]` | 13 | -- | 39 | 40,140 | 0 | 0.1786 | 0.4548 | 1.1084 | PASS | `0x3accf00f7a6696b7` |

Notes:

- Steady-state `1,536`-token ticks completed at `p95 = 0.1478 ms` (`~112x` faster than the `16.6 ms` frame budget) and `max = 0.1690 ms`.
- Burst `4,096`-token ticks with 3 active *Doubling Season* replacements completed at `p95 = 0.4548 ms` and `max = 1.1084 ms` with zero panics and zero bucket drift.
- Exact replay determinism verified against `run_token_swarm_scenario`.

## 3. Pillar 2: Complex Layer/Timestamp Chains & Recursive Subgame Stress

Total suite elapsed time (debug profile): **`5.5192 ms`**; combined replay hash: **`0xc34e7d659df6630e`**; status: **PASS** (bit-for-bit identical on rerun).

### 3.1 CR 613 Layer/Timestamp Interaction Matrix

| Case ID | Final Types | Keyword Count | Final P/T | Detected Cycles | Status | Digest |
| --- | --- | --- | --- | --- | --- | --- |
| `blood_moon_urborg_urborg_earlier` | `["Land", "Mountain"]` | 0 | `(0, 0)` | `[]` | PASS | `0x2efde7545eb8ee44` |
| `blood_moon_urborg_moon_earlier` | `["Land", "Mountain"]` | 0 | `(0, 0)` | `[]` | PASS | `0x188797b78b0258f6` |
| `humility_opalescence_humility_earlier` | `["Enchantment", "Creature"]` | 0 | `(4, 4)` | `[[302, 303]]` | PASS | `0xcf924beca082f427` |
| `humility_opalescence_opalescence_earlier` | `["Enchantment", "Creature"]` | 0 | `(1, 1)` | `[[302, 303]]` | PASS | `0x18e64ed9ccea99e8` |
| `full_seven_layers` | `["Creature", "Angel", "Wizard"]` | 2 | `(6, 6)` | `[]` | PASS | `0x4246f241ceb822a8` |
| `combined_4card_opalescence_later` | `["Land", "Mountain"]` | 0 | `(6, 6)` | `[[701, 702]]` | PASS | `0x69d4038c8b4c017c` |
| `combined_4card_humility_later` | `["Land", "Mountain"]` | 0 | `(3, 3)` | `[[701, 702]]` | PASS | `0x1aa8f47caebcf2ed` |

The combined 4-card cases evaluate *Blood Moon* + *Urborg* (Layer 4 acyclic dependency -> `["Land", "Mountain"]`, no `Swamp`), *Humility* (Layer 6 removes all keywords), *Humility* + *Opalescence* (Layer 7b CR 613.8b cycle -> timestamp fallback `4/4` vs `1/1`), and `+2/+2` counters from *Cathars' Crusade* (Layer 7c -> `6/6` vs `3/3`).

### 3.2 CR 727 Recursive *Shahrazad* Subgame Nesting

| Metric | Observed Value | Status |
| --- | --- | --- |
| Configured `max_depth` | `3` | PASS |
| Peak nesting depth reached | `3` | PASS |
| Depth-4 overflow rejected (`SubgameError::MaxDepthExceeded`) | `true` | PASS |
| Unwound cleanly to depth `0` | `true` | PASS |
| Total parent library cards restored across frames | `60` | PASS |
| Final life totals (`P1..P4`) after Depth-1 `HalveLifeRoundedUp` on `P2, P4` | `[40, 20, 40, 20]` | PASS |
| Commander tax and combat damage preserved (zero bleed) | `true` | PASS |
| Exact JSON snapshot restoration verified | `true` | PASS |
| Subgame replay digest | `0xd15be13588cc355c` | PASS |

## 4. Pillar 3: 100-Match 4-Player Headless Policy Stress Matrix

Executes 100 deterministic seeded 4-player Commander matches cycling evenly across all 8 combinations of `DecklistVisibility` (`Closed` / `Open`), `AnteRulesetMode` (`Disabled` / `EnabledUnanimousOnly`), and `ForgedVariantPolicy` (`TournamentNormalized` / `ForgedEnabled`).

- Total elapsed time (debug profile): **`20.1872 ms`**
- Distinct `ef-format-ruleset-engine` hashes: **`8`**
- Total invariant violations: **`0`**
- Total hidden-zone leaks in `Closed` mode: **`0`**
- Total private hand/library leaks in `Open` mode: **`0`**
- Combined replay digest: **`0x054feb6d9fa54415`**
- Determinism verified: bit-for-bit identical across repeated runs

| Cell Label | Matches | Effective Ruleset Hash | Invariant Violations | Hidden-Zone Leaks | Unauth Rejections | Ante Checks OK | Forged Checks OK | Status |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `closed/ante_off/norm` | 13 | `0xed750aaaf3fb60e1` | 0 | 0 | 13/13 | 13/13 | 13/13 | PASS |
| `closed/ante_off/forged` | 13 | `0x1c0b7c5241f1bbf6` | 0 | 0 | 13/13 | 13/13 | 13/13 | PASS |
| `closed/ante_unan/norm` | 13 | `0x9a5f5afa5b3458b2` | 0 | 0 | 13/13 | 13/13 | 13/13 | PASS |
| `closed/ante_unan/forged` | 13 | `0xb41998c7a2dc7fd9` | 0 | 0 | 13/13 | 13/13 | 13/13 | PASS |
| `open/ante_off/norm` | 12 | `0x11182f6bdd5d6151` | 0 | 0 | 12/12 | 12/12 | 12/12 | PASS |
| `open/ante_off/forged` | 12 | `0xc9c19303d320cfc2` | 0 | 0 | 12/12 | 12/12 | 12/12 | PASS |
| `open/ante_unan/norm` | 12 | `0xdd535ee7a0e87f12` | 0 | 0 | 12/12 | 12/12 | 12/12 | PASS |
| `open/ante_unan/forged` | 12 | `0xf6b54e72df7bdd1d` | 0 | 0 | 12/12 | 12/12 | 12/12 | PASS |

## 5. Verification Summary

Executed offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-commander-chaos-simulator -- --check`: PASS
- `cargo clippy --offline -j 2 -p ef-commander-chaos-simulator --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test --offline -j 2 -p ef-commander-chaos-simulator -- --nocapture`:
  - `tests/commander_chaos_sim_tests.rs`: 19 passed, 0 failed, 0 ignored (0.14s; 1,000-pod batch in `61.89 ms`, digest `0x9b22c5a28790c52b`)
  - `tests/commander_scale_and_swarm_tests.rs`: 5 passed, 0 failed, 0 ignored (0.04s)
  - Total: 24 passed, 0 failed, 0 ignored
- `python3 scripts/check_wall.py`: verified clean
- Clean-room & pure-ASCII scan: verified clean (zero host paths, zero issue-tracker IDs inside `crates/`, zero restricted spoiler strings, pure printable ASCII)
