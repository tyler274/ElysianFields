# G142.17 Gemcut Bounds & Campaign Ante/Starter Floor QA

Crates:
- `crates/bevy-gemcut-core` (`tests/g142_gemcut_bounds_qa.rs`)
- `crates/ef-gemology-catalog` (cross-module contrast audited; existing APIs preserved)
- `crates/ef-campaign-meta` (`tests/g142_ante_starter_floor_qa.rs`)

## Cross-Module Gemology Bound Contrasts (From G142.13)

| Contract | `bevy-gemcut-core` | `ef-gemology-catalog` | Notes |
| --- | --- | --- | --- |
| Relief grid dimension ceiling | `intaglio::MAX_RELIEF_DIM = 256` | `permanence_and_bounds::MAX_RELIEF_DIM_PX = 1_024` | `intaglio_proj` imports `bevy_gemcut_core::intaglio::MAX_RELIEF_DIM` (`256`) for heightfield synthesis; catalog metadata accepts up to `1_024` px (`4x` per axis). |
| Relief depth ceiling | `MAX_RELIEF_DEPTH_UM = 2_500` | `MAX_REVERSE_INTAGLIO_RELIEF_UM = 2_500` | Exact parity (`2.500 mm`). |
| Minimum structural wall | `MIN_STRUCTURAL_WALL_UM = 200` | `MIN_REMAINING_WALL_UM = 200` | Exact parity (`0.200 mm`). |
| Refractive index range | `1_000..=3_500` milli-RI | `1_000..=3_500` milli-RI | Exact parity. |
| Optical score ceiling | `OPTICS_SCORE_MAX_BPS = 10_000` | `OPTICAL_SCORE_MAX_BPS = 10_000` | Exact parity. |
| Card power bonus ceiling | N/A | `bounded_upgrade_power_bonus_pure(combined_score_bps, tier)` max `12` (`0..=8` score + `0..=4` tier) vs `card_power_bonus_from_optical_score(tier, optical_score_bps)` max `8` (`0..=4` score + `0..=4` tier) | Intentional distinct scopes (combined GemCAD + relief vs optical-score-only vault entry) and inverted parameter order; both preserved untouched. |

## Verified `ef-campaign-meta` Invariants

1. **Unloseable starter-deck floor & append-only design registry (`milestone_spoiler_and_starter_guard.rs`)**:
   - `CampaignMilestoneState::new(0, 0)` floors `min_starter_floor` and `starter_deck_count` at `1`.
   - `enforce_starter_and_design_update` rejects starter-deck drops (`StarterFloorViolation`) and cleared design bits (`DesignShrinkViolation`) atomically without mutating state.
2. **Crash recovery, schema migrations & envelope verification (`lapidary_save_migration.rs`)**:
   - `recover_from_abrupt_exit` preserves all `starter_deck_ids`, `banked_gem_shards`, and permanent learned designs while dropping only unbanked `pending_raid_satchel_shards`.
   - `migrate_v1_to_v3` and `migrate_v2_to_v3` retain all prior starters/shards/designs and initialize `pending_raid_satchel_shards = 0` and `decklists_visible_default = false`.
   - `verify_monotonic_retention` rejects both starter-deck shrinkage and learned-design mask/ID shrinkage.
   - `load_and_verify_lapidary_envelope_json` fails closed on tampered checksums and unsupported schema versions.
3. **Book 1-4B Spoiler Firewall**:
   - Blocks plain, repeated-character, and bidi-reversed gated v4.x tokens across `book_index` `0..=4`, scrubs with `CAMPAIGN_SPOILER_MARKER`, and unlocks at `CAMPAIGN_BOOK_5A_UNLOCK_INDEX` (`5`).

## Verification Results

- `cargo fmt -p bevy-gemcut-core -p ef-gemology-catalog -p ef-campaign-meta -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p bevy-gemcut-core -p ef-gemology-catalog -p ef-campaign-meta --all-targets -- -D warnings`: PASS (0 warnings, 7.39s)
- `cargo test -j 2 --offline --locked -p bevy-gemcut-core -p ef-gemology-catalog -p ef-campaign-meta --lib --tests`: PASS (90/90: `bevy-gemcut-core` 37/37, `ef-campaign-meta` 23/23, `ef-gemology-catalog` 30/30)
- `python3 scripts/check_wall.py`: PASS (3646 file(s) scanned, 0 violations)
