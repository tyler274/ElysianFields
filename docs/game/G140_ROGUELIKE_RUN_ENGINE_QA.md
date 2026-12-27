# G140.247 QA Report: `ef-roguelike-run-engine`

- **Ticket**: `DAB-2585` (`[G140.247]`)
- **Branch**: `feat/g140-roguelike-run-engine-qa` (local commit only; not pushed)
- **Base**: `a5df23b4` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-roguelike-run-engine/tests/g140_roguelike_run_engine_qa_tests.rs`
  - `docs/game/G140_ROGUELIKE_RUN_ENGINE_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Run & raid state transitions | `raid_state_machine_and_map_transitions_fail_closed` | Exhaustive `RaidPhase` x `action_code` sweep (`0..=4`, `u8::MAX`) confirms terminal phases reject all transitions, invalid action codes return `None`, and `Extracted` is reachable only from `Loot` on action `2`. Direct elimination from `Infil` and `Battle` transitions cleanly and rejects subsequent moves. `RunMap` enforces `MIN_RUN_LAYERS`, keeps DAG valid, and rejects skipping straight to `FinalAeonBoss` or clearing with no current node. |
| Extraction & satchel bounds | `extraction_satchel_bounds_and_u64_max_settlement_safety` | `can_add_loot_slot_pure` enforces `MAX_RAID_LOOT_SLOTS` (`24`). `settle_raid_pure` saturates cleanly on `u64::MAX` while preserving designs and starter decks across both extraction and elimination. Single-insert overflow above `MAX_STACK_PER_LOOT_SLOT` (`9_999`) fails closed without mutating the satchel; exact cap succeeds. |
| Deterministic hashing & HP floor | `deterministic_run_and_ledger_hashing` | Repeated `simulate_roguelike_run` calls produce equal reports and `replay_digest`, sensitive to both `seed` and `ascension`, with `boss_defeated == true` and `nodes_visited == nodes_cleared`. `ExtractionRaidLedger::digest()` is deterministic, insertion-order-independent across `BTreeSet`/`BTreeMap` inputs, and sensitive to learned designs. `RoguelikeRunReport` round-trips cleanly as pure-ASCII JSON. |

## Offline Gate Results

- `cargo fmt -p ef-roguelike-run-engine -- --check`: PASS
- `cargo clippy -j 2 -p ef-roguelike-run-engine --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-roguelike-run-engine --offline --locked`: PASS
- `cargo test -j 2 -p ef-roguelike-run-engine --offline --locked`: PASS (22/22: `lib` 16, `extraction_raid_and_loot_loop_tests` 3, `g140_roguelike_run_engine_qa_tests` 3, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3207 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
