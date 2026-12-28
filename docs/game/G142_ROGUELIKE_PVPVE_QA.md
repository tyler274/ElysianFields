# G142.20 Divergent Roguelike & PvPvE Raccoon Mode QA

Crates:
- `crates/ef-divergent-roguelike-session` (`tests/g142_roguelike_dag_qa.rs`)
- `crates/ef-pvpve-raccoon-mode` (`tests/g142_pvpve_extraction_betrayal_qa.rs`)

## Verified Invariants

### `ef-divergent-roguelike-session`
1. **3-Act Star-Map DAG layering, reachability & tamper rejection (`star_map.rs`)**:
   - Deterministic generation with seed sensitivity across all `ACT_COUNT` (`3`) acts.
   - Every directed edge advances strictly `+1` floor within the same act; every node is reachable from `Start` and can reach `ActBoss`.
   - Injecting a self-loop back-edge or cross-act edge fails `verify_invariants()`.
2. **Floor/HP bounds, invalid session guards & JSON rejection (`roguelike_floor_hp_and_curio_bounds.rs`, `session.rs`)**:
   - `validate_floor_step_pure` blocks floor `0`, regressions, and skips `> 1`; `advance_run_floor_pure` saturates cleanly at `HARD_MAX_RUN_FLOOR`.
   - `validate_player_hp_state_pure` rejects `max_hp <= 0` and `> MAX_ALLOWED_PLAYER_HP`, clamps `hp` into `[0, max_hp]`, and `apply_hp_delta_pure` clamps `i32::MIN` safely to `0`.
   - Rejects invalid player counts (`0`, `5`), non-adjacent/invalid `NodeId` traversal, and malformed JSON (`StarMap`, `RunConfig`, `CurrencyLedger`, `NodeId`).
   - Showcase JSON contains no local filesystem paths or gated v4.x token.

### `ef-pvpve-raccoon-mode`
1. **Extraction conservation, starter-deck protection & betrayal bounds (`betrayal_and_extraction_pool_bounds.rs`)**:
   - `can_forfeit_starter_deck() == false`; `forfeit_checked(_, true)` always returns `StarterDeckProtected`.
   - `extract_checked` / `forfeit_checked` preserve `extracted + forfeited + remaining == total` and reject over-extraction or tampered unconserved pools (`PoolConservationMismatch`).
   - `clamp_betrayal_cooldown_pure`, `tick_betrayal_cooldown_pure`, `clamp_betrayal_stacks_pure`, and `can_trigger_betrayal_pure` enforce Turn-1, cooldown, empty-vault, and stack-cap guards.
2. **Commercial frame narrator callouts & replay parity (`narrator.rs`, `lib.rs`)**:
   - All 10 `EscalationStage` variants emit pure-ASCII lines pinned to `AHA_COMMERCIAL_NARRATOR_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`) and `FRAME_NARRATOR_SPEAKER` (`"narrator"`), strip control/bidi characters, substitute `"Trailblazer"` for blank subjects, and leak zero gated v4.x tokens.
   - Malformed JSON inputs (`RaccoonRaidSession`, `BetrayalGuard`, `RaccoonModeShowcase`) fail closed; `showcase_pvpve_raccoon_mode()` produces identical replay digests and exact conservation proofs across runs.

## Notes (Zero Fabricated Claims)

- Zero blocking bugs uncovered in either crate.

## Verification Results

- `cargo fmt -p ef-divergent-roguelike-session -p ef-pvpve-raccoon-mode -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-divergent-roguelike-session -p ef-pvpve-raccoon-mode --all-targets -- -D warnings`: PASS (0 warnings, 0.33s)
- `cargo test -j 2 --offline --locked -p ef-divergent-roguelike-session -p ef-pvpve-raccoon-mode --lib --tests`: PASS (105/105: `ef-divergent-roguelike-session` 54/54, `ef-pvpve-raccoon-mode` 51/51)
- `python3 scripts/check_wall.py`: PASS (3650 file(s) scanned, 0 violations)
