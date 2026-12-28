# G143.19 QA Report: PvPvE Raccoon Mode, Deck Share/Diff UX, and Deck Upgrade Advisor

## Scope

Verified three pure-Rust crates on branch `feat/g143-pvpve-deck-diff-advisor-qa`:

1. `crates/ef-pvpve-raccoon-mode`
2. `crates/ef-deck-share-diff-ux`
3. `crates/ef-deck-upgrade-advisor`

No production code defects required modification in these three crates; all audited invariants passed as implemented. Three targeted G143 integration test suites (`#![forbid(unsafe_code)]`) were added to exercise boundary, redaction, conservation, and determinism guarantees.

## Added Test Suites

- `crates/ef-pvpve-raccoon-mode/tests/g143_pvpve_raccoon_qa.rs` (5 tests)
  - `g143_extraction_pool_conservation_and_error_guards`: exact `extracted + forfeited + remaining == total` conservation, unconditional `StarterDeckProtected` rejection, `InsufficientRemaining`, and `PoolConservationMismatch` on tampered input.
  - `g143_betrayal_pure_bounds_and_cooldown_monotonicity`: cooldown clamping, monotonic tick-to-zero, stack cap clamping, and `can_trigger_betrayal_pure` turn/vault/cooldown/stack gates.
  - `g143_agenda_redaction_and_post_betrayal_reveal`: per-seat `player_view` and `spectator_view` redaction prior to betrayal, post-betrayal reveal for the traitor only, and loot conservation.
  - `g143_narrator_callouts_ascii_and_commercial_uuid`: all 10 `EscalationStage` variants verified pure ASCII, control-character/non-ASCII scrubbed, empty-subject fallback (`Trailblazer`), `commercial_safe == true`, and pinned to `AHA_COMMERCIAL_NARRATOR_UUID`.
  - `g143_showcase_deterministic_and_conserved`: deterministic replay digest parity, Turn-1 betrayal block, and conservation report.
- `crates/ef-deck-share-diff-ux/tests/g143_deck_share_diff_qa.rs` (6 tests)
  - `g143_share_code_round_trip_and_tamper_rejection`: round-trip decode, canonical ordering invariance, and CRC-32 tamper rejection.
  - `g143_symmetric_deck_diff_conservation_and_validation`: `before_total + added_total == after_total + removed_total`, reverse symmetry, Maybeboard exclusion, case-insensitive coalescing, invalid quantity bounds, and empty-after-sanitization rejection.
  - `g143_export_sanitization_and_line_caps`: control/markup/non-ASCII stripping across `Arena`, `Moxfield`, and `Archidekt` targets plus `ExportLineCapExceeded` fail-closed enforcement.
  - `g143_privacy_projection_and_wire_round_trip`: `HostValidationOnly`, `RevealCommandersOnly`, and `FullOpenDecklists` visibility contracts, canary leak checks, and privacy share-code round-trip.
  - `g143_lapidary_upgrade_bps_and_strict_mode_zero_delta`: zero power delta under `CompetitiveStrict` (visual changes tagged `CosmeticOnly`) vs bounded `<= MAX_ROGUELIKE_UPGRADE_BPS` deltas under `RoguelikeExtraction`.
  - `g143_showcase_deterministic_and_ascii`: deterministic showcase struct and JSON output.
- `crates/ef-deck-upgrade-advisor/tests/g143_deck_upgrade_advisor_qa.rs` (4 tests)
  - `g143_curve_buckets_and_pip_to_source_ratio_bounds`: zero-pip/zero-source floors, curve bucket clamping, gap deficits, health score bounds, and deterministic FNV-1a digest.
  - `g143_rank_gem_upgrade_priorities_deterministic_ordering`: input-order invariance, omission of maxed slots (`PeakOptical` + `EssexCrystal`), commander prioritization, and ascending `slot_id` tie-breaking.
  - `g143_unloseable_starter_and_learned_design_zero_risk`: strict zero loss risk and `retained_on_loss == true` for `StarterBackup` and `LearnedGemDesign` at `u16::MAX` heat with `RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED`, vs positive exposure for `ConsumableRawMaterial` and `TradableCardCopy`.
  - `g143_advisor_diff_and_showcase_determinism`: `DeckUpgradeAdvisor::default_commander().diff_raw_decklists` and deterministic showcase struct/JSON output.

## Verified Offline Gate Results

All checks executed offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-pvpve-raccoon-mode -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-pvpve-raccoon-mode -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-pvpve-raccoon-mode -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor --lib --tests`: **173 passed, 0 failed**
  - `ef-pvpve-raccoon-mode`: **56 passed, 0 failed** (lib 0, `betrayal_and_extraction_pool_bounds_tests` 2, `betrayal_playthrough_qa` 4, `g140_ante_extraction_starter_qa_tests` 3, `g140_pvpve_raccoon_mode_audit_tests` 3, `g141_ante_betrayal_e2e_qa` 5, `g142_pvpve_extraction_betrayal_qa` 3, `g143_pvpve_raccoon_qa` 5, `raccoon_mode_tests` 31)
  - `ef-deck-share-diff-ux`: **65 passed, 0 failed** (lib 0, `deck_diff_conservation_and_export_bounds_tests` 2, `g140_deck_share_diff_ux_audit_tests` 5, `g140_deck_share_diff_ux_qa_tests` 4, `g141_deck_share_qa` 4, `g141_deck_share_qty_qa` 2, `g142_share_diff_privacy_qa` 3, `g143_deck_share_diff_qa` 6, `privacy_and_lapidary_export_tests` 9, `share_diff_tests` 30)
  - `ef-deck-upgrade-advisor`: **52 passed, 0 failed** (lib 0, `advisor_tests` 26, `efx_precon_advisor_qa` 5, `g140_deck_upgrade_advisor_audit_tests` 3, `g140_deck_upgrade_advisor_qa_tests` 3, `g141_upgrade_advisor_qa` 4, `g143_deck_upgrade_advisor_qa` 4, `lapidary_and_ante_advisor_tests` 4, `mana_curve_and_gem_upgrade_bounds_tests` 3)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3740 file(s) scanned, 0 violations.`

## Audit Notes

- No production defects found in `ef-pvpve-raccoon-mode`, `ef-deck-share-diff-ux`, or `ef-deck-upgrade-advisor`.
- `ef-deck-share-diff-ux::format_bounded_deck_export` enforces `non_maybe_entries > cap` early before grouping, which is fail-closed because each non-empty section adds a header line before its card lines.
- All three crates preserve `#![forbid(unsafe_code)]`, deterministic outputs, and strict ASCII exports/callouts.
