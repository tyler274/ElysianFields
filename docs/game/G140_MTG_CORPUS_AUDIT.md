# G140.483 `ef-mtg-corpus` Audit Report

- **Branch**: `feat/g140-mtg-corpus-audit` (base `99f87cb4`)
- **Crate**: `crates/ef-mtg-corpus` (`#![forbid(unsafe_code)]`, 5 source modules)
- **Scope**: `crates/ef-mtg-corpus/src/`, `crates/ef-mtg-corpus/tests/g140_mtg_corpus_audit_tests.rs`, `docs/game/G140_MTG_CORPUS_AUDIT.md`

## Findings & Fixes

1. **Unbounded `CorpusRunConfig` allocation and runtime risk** (`src/corpus.rs`, `src/lib.rs`)
   - `run_corpus_suite` previously passed `config.formats.len().saturating_mul(config.games_per_format)` straight to `Vec::with_capacity` and executed arbitrary `max_turns_per_game`, allowing untrusted deserialized configs to trigger capacity-overflow OOM or unbounded loops.
   - Added `MAX_CORPUS_FORMATS_PER_RUN = 16`, `MAX_CORPUS_GAMES_PER_FORMAT = 1_000`, `MAX_CORPUS_TOTAL_GAMES = 6_000`, and `MAX_CORPUS_TURNS_PER_GAME = 1_000` (re-exported from `lib.rs`). Oversized configs fail closed with `all_passed: false` and explicit `invariant_violations` without allocating or executing simulations.
   - Switched loop counters (`game_index`, `count_for_format`) to `saturating_add(1)` and capped preallocation with `.min(MAX_CORPUS_TOTAL_GAMES)`. Golden seed derivation and corpus digest format remain untouched.
2. **Zero-quantity commander color-identity leak** (`src/commander_corpus_invariants.rs`)
   - `commander_color_identity_mask` previously folded `color_identity_mask` even when `entry.quantity == 0`. Inside `audit_commander_deck_legality`, a zero-quantity bogus commander was skipped from `commander_count` and `by_card` yet still widened `commander_color_mask`, masking `OffColorIdentity` violations for other cards in the deck.
   - Filtered `commander_color_identity_mask` on `e.is_commander && e.quantity > 0`.
3. **Missing unseated and duplicate deck-player validation** (`src/formats.rs`)
   - `FormatHarness::validate_setup` checked `decks.len() == seated.len()` without verifying that every submitted `deck.player` is seated and distinct (allowing duplicate decks from one player to stand in for missing seats or unseated player IDs).
   - Added `FormatViolation::UnseatedPlayerDeck { player }` and tracked `seen_deck_players` to report `FormatViolation::DuplicatePlayer { player }` on duplicate deck submissions.
   - Switched `RangeOfInfluence::players_in_range` circular indexing and `SchemeDeck`/`PlanarDeck`/`OathbreakerDeckSpec` `total_cards` sums to `saturating_add`.
4. **Panicking assertions inside Judge Scenario runner** (`src/judge_scenarios.rs`)
   - Replaced all 10 `.expect(...)` calls (`try_two_player_state`, `js01`, `js08`, `js09`, `js18`, `js19`, `js20`) and unchecked `players[&...]` indexing (`js01`, `js20`) with fail-closed `CheckRecorder` failures so any future rules regression returns `passed: false` instead of aborting `run_all_judge_scenarios()`.
5. **Pure-ASCII cleanup in `src/`** (`src/corpus.rs`, `src/formats.rs`)
   - Replaced `U+2013` en-dashes (`corpus.rs:5`, `formats.rs:1`) with `-` and `U+00D7` (`corpus.rs:24`) with `x`. All files under `crates/ef-mtg-corpus/` are now 100% pure ASCII.
6. **Regression tests added** (`tests/g140_mtg_corpus_audit_tests.rs`)
   - `corpus_suite_rejects_unbounded_config_without_oom_or_hang`: verifies `games_per_format = usize::MAX`, `max_turns_per_game > cap`, `formats.len() > cap`, and `total_games > cap` fail closed with `games_played == 0`.
   - `zero_quantity_commander_does_not_grant_color_identity`: verifies a zero-quantity WUBRG commander does not suppress `OffColorIdentity` for an off-color card.
   - `format_validate_setup_rejects_unseated_and_duplicate_player_decks`: verifies duplicate and unseated deck submissions emit `DuplicatePlayer` and `UnseatedPlayerDeck`.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs` and `src/commander_corpus_invariants.rs`; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero production `.unwrap()`/`.expect()`/`panic!` across `src/`.
- Both zero-escape `#[cfg(kani)]` harnesses intact (`proof_valid_four_seat_permutation_is_bijection`, `proof_off_color_card_mask_never_fits_commander_identity`; `CORPUS_INVARIANTS_KANI_HARNESS_COUNT == 2`; zero proof assumption escapes).
- Reuses `ef_core::digest::fnv1a_64` and `ef_core::prng::SplitMix64`.
- Zero `Cargo.toml`/`Cargo.lock` edits, zero spoiler tokens, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-mtg-corpus -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-corpus --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-mtg-corpus --lib --tests --offline --locked`: PASS (`15/15`: `0` unit, `3` `commander_corpus_invariants_tests`, `6` `corpus_suite`, `3` `g140_mtg_corpus_audit_tests`, `3` `g140_mtg_corpus_qa_tests`)
- `python3 scripts/check_wall.py`: PASS (`3427` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
