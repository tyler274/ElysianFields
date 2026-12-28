# G141.61 Deck Share Diff and Upgrade Advisor QA Report

## Scope

Offline adversarial QA suites added without runtime, `Cargo.toml`, or `Cargo.lock` modifications:

- `crates/ef-deck-share-diff-ux/tests/g141_deck_share_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests)
- `crates/ef-deck-upgrade-advisor/tests/g141_upgrade_advisor_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests)

## Verified Invariants

### `ef-deck-share-diff-ux` (54/54 tests passing)

- **`EFDECK1:` codec roundtrip and fail-closed guards**: deterministic re-encode parity; rejection of invalid prefixes, missing checksum framing, oversized share codes (`> MAX_SHARE_CODE_LEN`), single-character checksum tampering, brackets outside `1..=5`, reserved card flag bits, duplicate quantities summing above `MAX_CARD_QUANTITY` (`250`), and decks exceeding `MAX_ENTRIES` (`512`).
- **Symmetric diff conservation and bounded sanitized exports**: `diff_qty_conservation_pure` satisfies `before + added == after + removed` and swap symmetry; `is_sanitized_export_safe_pure` blocks all control bytes (`< 0x20`), DEL/non-ASCII (`>= 0x7f`), and markup delimiters (`<`, `>`, `"`, `\`); `compute_symmetric_deck_diff` ignores `DeckSection::Maybeboard` and rejects pure-markup names and quantities above `MAX_EXPORT_CARD_QTY` (`99`); `format_bounded_deck_export` enforces `MAX_EXPORT_LINES` (`300`), `MAX_EXPORT_LINE_BYTES` (`128`), and caller-supplied line caps across `Arena`, `Moxfield`, and `Archidekt`.
- **Structured diff classification and warnings**: `diff_decks` emits `Added`, `Removed`, `QuantityChanged`, and `MovedSection` rows, raises `DuplicateSingletonViolation`, `ColorIdentityViolation`, `BannedCardPresent`, `GameChangersChanged`, and `CopyLimitExceeded` warnings, produces deterministic pure-ASCII text via `render_diff_text`, and validates/rejects tampered reports via `verify_diff_digest`.
- **`EFPRIV1:` dual-checksum privacy and lapidary legality gates**: `HostValidationOnly` redacts deck name to `REDACTED` and emits zero cards while preserving opaque original section counts; `RevealCommandersOnly` emits only `Commander` cards; single-character tampering on trailing FNV-1a and CRC-32 segments fails closed with `Fnv1aMismatch` / `Crc32Mismatch`; privacy-safe deck and delta text exports omit hidden names across `Arena`, `Moxfield`, and `Archidekt`; `ExportLegalityMode::CompetitiveStrict` forces `0` bps across every `GemCutTier x IntaglioGrade` pair (`COSMETIC ONLY` badges), while `RoguelikeExtraction` caps at `MAX_ROGUELIKE_UPGRADE_BPS` (`1_500`).

### `ef-deck-upgrade-advisor` (48/48 tests passing)

- **Color-identity-legal upgrades and mana-base audit**: `DeckUpgradeAdvisor::default_commander()` returns only cards inside the commander color identity (`WU` for Yorion, Sky Nomad, allowing only `W`, `U`, or `C` recommendations); skewed 4-color `Atraxa, Praetors' Voice` list with `Command Tower` surfaces `missing_color_source` / `mana_skew_*` findings without leaking out-of-CI red sources.
- **Mana-curve, pip-ratio, and gem-upgrade priority bounds**: `pip_to_source_ratio_bps_pure` handles zero pips (`10_000`), zero sources (`0`), and `u32::MAX` without overflow; `curve_bucket_index_pure` clamps `>= 7` and `u32::MAX` to bucket `7`; `score_curve_health_bps_pure` handles zero targets and `u16::MAX` saturation; `evaluate_mana_curve_gaps` flags `within_deck_cap == false` above `MAX_CURVE_CARD_COUNT` (`100`) and produces deterministic digests; exhaustive `GemCutTier x IntaglioVariant x is_commander x role_weight` sweep verifies `<= 10_000` bps and `0` for maxed slots; `rank_gem_upgrade_priorities` omits maxed slots and ranks commander priority first.
- **Unloseable protection guarantees and mana-base fixing**: `ProtectionClass::StarterBackup` and `ProtectionClass::LearnedGemDesign` return `loss_risk_bps == 0`, `at_risk == false`, and `retained_on_loss == true` across `0..=u16::MAX` extraction heat and all combinations of `RISK_FLAG_ANTE_ENABLED` / `RISK_FLAG_WAGERED`; `TradableCardCopy` is safe when Ante is disabled and exposed when enabled; `evaluate_mana_base_fixing` classifies `UnderSupported`, `OverWeighted`, and `Balanced` states; `advise_lapidary_and_ante` is deterministic.
- **Diff, showcase, and malformed raw import guards**: `diff_decklists`, `compare_and_advise`, `showcase_deck_upgrade_advisor`, and `showcase_deck_upgrade_advisor_json` produce deterministic outputs; whitespace-only raw decklists fail closed via `AdvisorError::Import`.

## Non-Blocking Cross-Module Observations

1. **Quantity ceiling difference (`ef-deck-share-diff-ux`)**: `codec::MAX_CARD_QUANTITY` is `250`, whereas `deck_diff_conservation_and_export_bounds::MAX_EXPORT_CARD_QTY` is `99`. Valid `EFDECK1:` snapshots holding 100..=250 copies of a basic or relentless card cannot be exported via `format_bounded_deck_export`.
2. **Duplicate `GemCutTier` enums across crates**: `ef-deck-share-diff-ux::privacy_and_lapidary_export::GemCutTier` defines 6 variants (`Raw` through `Flawless`), while `ef-deck-upgrade-advisor::lapidary_and_ante_advisor::GemCutTier` defines 5 variants (`Unsocketed` through `PeakOptical`).
3. **Display-only float formatting (`ef-deck-upgrade-advisor`)**: `lapidary_and_ante_advisor.rs` uses `f64` strictly for percentage display text in risk/fixing badges; risk and share calculations remain pure integer arithmetic.
4. **Unknown commander fallback**: Commanders absent from the default offline catalog resolve to colorless (`"C"`) in `effective_color_identity` (observed during test authoring when replacing an uncataloged commander with `Yorion, Sky Nomad`).

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-deck-share-diff-ux -p ef-deck-upgrade-advisor --lib --tests`: PASS (`102/102`)
  - `ef-deck-share-diff-ux` (`54/54`): lib `0`, `deck_diff_conservation_and_export_bounds_tests` `2`, `g140_deck_share_diff_ux_audit_tests` `5`, `g140_deck_share_diff_ux_qa_tests` `4`, `g141_deck_share_qa` `4`, `privacy_and_lapidary_export_tests` `9`, `share_diff_tests` `30`
  - `ef-deck-upgrade-advisor` (`48/48`): lib `0`, `advisor_tests` `26`, `efx_precon_advisor_qa` `5`, `g140_deck_upgrade_advisor_audit_tests` `3`, `g140_deck_upgrade_advisor_qa_tests` `3`, `g141_upgrade_advisor_qa` `4`, `lapidary_and_ante_advisor_tests` `4`, `mana_curve_and_gem_upgrade_bounds_tests` `3`
- `python3 scripts/check_wall.py`: PASS (`3583 file(s) scanned, 0 violations`)
