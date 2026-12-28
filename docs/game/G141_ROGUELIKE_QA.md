# G141.34 QA Report: Roguelike Core & Divergent Session

## Scope

- Crates inspected and tested:
  - `crates/ef-roguelike-core` (`tests/g141_roguelike_core_qa.rs`)
  - `crates/ef-divergent-roguelike-session` (`tests/g141_divergent_session_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-roguelike-core`

- **Divergent Equations & blessing weighting**: `evaluate_equations` transitions equations monotonically across `Dormant`, `Active`, and `Expanded` using `blessing_path_weight` (`Enhanced` blessings contribute double weight).
- **Relic stacking & synergy caps**: `BoundedRelicInventory::add_relic_stack` rejects stacks above `MAX_RELIC_STACKS_PER_TYPE`, and `compute_synergy_bonus_bps` clamps cleanly at `MAX_RELIC_SYNERGY_BONUS_BPS`.
- **DAG, boss-gate, protocol, and party boundaries**: `validate_roguelike_map_dag` rejects cycles and unreachable bosses; `check_boss_gate` fails closed when keys are short; `ThresholdProtocol::new` rejects values above `MAX_THRESHOLD_PROTOCOL`; `ExpeditionMode::co_op` rejects invalid seat counts and duplicate seats.
- **Deterministic run state**: identical seeds produce identical `RoguelikeRunState` maps and lossless JSON snapshots.

### `ef-divergent-roguelike-session`

- **Equations, resonances, and starter decks**: blessing/equation catalogs are non-empty and pure ASCII; `starter_deck_for_seat` provides at least `MIN_DECK_SIZE` cards with zero empty IDs; `evaluate_path_resonances` and `evaluate_active_equations` are deterministic.
- **Curio caps & loot conservation**: `grant_curios_bounded_pure` preserves `granted + rejected == requested` and `count_after <= cap`; `try_insert_unique_curio` rejects blank, duplicate, and over-capacity IDs; `CurrencyLedger` preserves exact conservation across `mint_with_tax` and `accrue_interest` and detects tampered balances.
- **Map boundaries & deterministic showcase**: `StarMapGenerator::generate` rejects out-of-range regular floor counts and produces invariant-clean maps; `showcase_divergent_roguelike` reproduces identically across repeated runs.

## Gaps Observed

- No blocking bugs were encountered during QA execution.
- `ef-roguelike-core` models `RunHpState::apply_damage`/`apply_heal` with `i32::MAX` per-call delta clamping (documented existing QA contract).

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-roguelike-core -p ef-divergent-roguelike-session -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-roguelike-core -p ef-divergent-roguelike-session --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-roguelike-core -p ef-divergent-roguelike-session --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
