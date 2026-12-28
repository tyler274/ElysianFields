# G142 Mulligan Keep Coach and Mana Auto-Tapper QA

## Scope
Wave `G142.41` audits and adds targeted pure-Rust regression tests across
`ef-mulligan-keep-coach` and `ef-mana-autotapper-ux` without editing
`Cargo.toml`, `Cargo.lock`, or runtime behavior.

## Added Tests
- `crates/ef-mulligan-keep-coach/tests/g142_mulligan_coach_qa.rs`
  - Rejects short (`< MIN_HAND_SIZE`), oversized (`> MAX_HAND_SIZE`), duplicate
    card ID, and over-limit bottom-count requests with typed `CoachError`s.
  - Verifies zero-land (`ZERO_LAND_SCORE_CAP_BPS`), all-land
    (`ALL_LAND_SCORE_CAP_BPS`), and uncastable color-lock
    (`UNCASTABLE_COLOR_SCORE_CAP_BPS`) sanity caps.
  - Verifies free first Commander mulligan (`expected_bottom_count == 0`), paid
    Commander mulligan bottoming, JSON snapshot round-trips, deterministic
    `snapshot_digest`, non-finite `prob_to_bps` sanitization, and bounded
    pure-integer `london_mulligan_ev_delta_bps_pure` / `opening_hand_score_digest`.
- `crates/ef-mana-autotapper-ux/tests/g142_mana_autotapper_qa.rs`
  - Verifies strictly increasing penalty order across basic, single-color
    non-basic, dual/multi, activated-ability, utility, creature, painland, and
    sacrifice sources, plus `excluded_sources` protection.
  - Verifies hybrid branch choice preserving demanded hand colors, Phyrexian
    life fallback with `PhyrexianLifePaid` and `LowLifeWarning`, and `X` costs.
  - Verifies `UndoSnapshot::restore` and deterministic `TapPreview` JSON
    round-trips and `digest_fnv1a64`.
  - Verifies `solve_commander_autotap` `ManualLockConflict` and
    `TwobridGenericOverpay` warnings and digest determinism.

## Notes
- No blocking defects uncovered in audited paths.
- `ef-mana-autotapper-ux::planner` intentionally permits painland tapping with
  `PainLifeCost` and `LowLifeWarning { remaining_life: 0 }` (consistent with
  pain damage in MTG), whereas `commander_autotap_solver` blocks lethal
  painlands inside hold-up reservations.
- Filterlands are modeled through the existing dual/multi + activated-ability
  source flags rather than a separate enum variant.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-mulligan-keep-coach -p ef-mana-autotapper-ux -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-mulligan-keep-coach -p ef-mana-autotapper-ux --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-mulligan-keep-coach -p ef-mana-autotapper-ux --lib --tests`: PASS (102/102)
    - `ef-mana-autotapper-ux`: 53/53 (lib 0, `autotapper_cost_conservation_bounds_tests` 2, `autotapper_tests` 28, `commander_autotap_solver_tests` 6, `g140_mana_autotapper_ux_audit_tests` 7, `g140_mana_autotapper_ux_qa_tests` 3, `g141_autotapper_combat_qa` 3, `g142_mana_autotapper_qa` 4)
    - `ef-mulligan-keep-coach`: 49/49 (lib 0, `commander_mulligan_odds_tests` 4, `g140_mulligan_keep_coach_audit_tests` 3, `g140_mulligan_keep_coach_qa_tests` 3, `g141_mulligan_qa` 2, `g142_mulligan_coach_qa` 3, `mulligan_coach_tests` 32, `opening_hand_keep_score_bounds_tests` 2)
  - `python3 scripts/check_wall.py`: PASS (3697 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 3 added files)
