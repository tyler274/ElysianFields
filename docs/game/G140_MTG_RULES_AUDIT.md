# G140 Audit: `ef-mtg-rules`

## Scope

Audited all 16 source files under `crates/ef-mtg-rules/src/` (6,846 lines) on branch
`feat/g140-mtg-rules-audit` (off `f5289827`):

- `actions.rs` (2,290 lines)
- `autopass_and_token_scale_guards.rs` (368 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)
- `combat.rs` (717 lines)
- `commander.rs` (320 lines)
- `dfc.rs` (220 lines)
- `ids.rs` (69 lines)
- `layers.rs` (321 lines)
- `lib.rs` (77 lines)
- `mana.rs` (474 lines)
- `planeswalker.rs` (257 lines)
- `saga.rs` (216 lines)
- `stack.rs` (126 lines)
- `state.rs` (625 lines)
- `triggers.rs` (330 lines)
- `turn.rs` (302 lines)
- `zones.rs` (134 lines)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified. All public APIs were preserved.

## Findings and Fixes

1. **Exponential backtracking in hybrid mana payment (`src/mana.rs`)**
   - Added a total-mana feasibility pre-check (`(working.total() as usize) < hybrids.len()`) before calling `resolve_hybrids`, skipped duplicate branching when `second == first` (e.g. `Hybrid(W, W)`), and bounded recursion with `MAX_HYBRID_BACKTRACK_NODES = 4_096` so adversarial or oversized hybrid costs cannot hang the engine.
2. **Unbounded empty-library draw loop and stale `DestroyTarget` guard (`src/actions.rs`)**
   - Added `break` inside `AbilityEffectKind::DrawCards(count)` once the library is empty so `DrawCards(u32::MAX)` terminates immediately after setting `LibraryDrawState::DrewFromEmpty`.
   - Guarded `AbilityEffectKind::DestroyTarget` with `self.state.game.permanents.contains_key(&obj_id)` so targets that already left the battlefield before resolution do not trigger bogus replacement outcomes or zone moves.
   - Replaced direct `self.state.game.players[&player]` indexing in `check_cast_spell` and `check_activate_ability` with fail-closed `.get(&player)`.
3. **Empty-seat-order divide-by-zero guards (`src/turn.rs`, `src/triggers.rs`)**
   - Guarded `TurnOrder::apnap_order`, `TurnOrder::advance_turn`, and `queue_triggers_apnap` against empty `players`/`seat_order` slices on tampered deserialized states.
   - Switched `idx as u64 + 1` in `queue_triggers_apnap` to `saturating_add(1)`.
4. **Pure-ASCII source cleanup (`src/{actions,combat,commander,layers,lib,state,turn}.rs`)**
   - Replaced doc-comment `U+2013` en-dashes with ASCII `-` and escaped the runtime `U+2014` em-dash in `IllegalityReason::MenaceRequiresTwoBlockers::plain_language_hint` as `\u{2014}` (bit-identical runtime hint).
   - Verified zero production `.unwrap()`/`.expect()`/`panic!`/`unsafe` across all 16 `src/*.rs` files and both `#[cfg(kani)]` harnesses untouched.

## Regression Tests Added

- `crates/ef-mtg-rules/tests/g140_mtg_rules_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `hybrid_mana_solver_short_circuits_impossible_and_duplicate_costs`
  - `draw_cards_breaks_immediately_on_empty_library_and_marks_loss`
  - `destroy_target_skips_off_battlefield_stale_permanent`

## Offline Verification

- `cargo fmt -p ef-mtg-rules -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-rules --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 2.26s)
- `cargo test -j 2 -p ef-mtg-rules --lib --tests --offline --locked`: PASS (38/38: lib 0, `autopass_and_token_scale_guards_tests` 2, `commander_kernel` 10, `cr_704_903_gaps` 4, `g140_combat_stack_replacement_qa_tests` 3, `g140_mtg_rules_audit_tests` 3, `g95_dfc_saga_pw_tests` 3, `simulation_engine` 13)
- `python3 scripts/check_wall.py`: PASS (3436 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 17 files pure ASCII, zero forbidden tokens`.
