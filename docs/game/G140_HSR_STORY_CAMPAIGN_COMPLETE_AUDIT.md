# G140 HSR Story Campaign Complete Audit (`ef-hsr-story-campaign-complete`)

## Scope

Audited all 5 source files under `crates/ef-hsr-story-campaign-complete/src/` on branch `feat/g140-hsr-story-campaign-complete-audit` (base `22ce82e9`).

Modified files:
- `crates/ef-hsr-story-campaign-complete/src/progression_and_spoiler.rs`
- `crates/ef-hsr-story-campaign-complete/src/theater_audio_bridge.rs`
- `crates/ef-hsr-story-campaign-complete/src/campaign_catalog.rs`
- `crates/ef-hsr-story-campaign-complete/src/lib.rs`

Added files:
- `crates/ef-hsr-story-campaign-complete/tests/g140_hsr_story_campaign_audit_round2_tests.rs`
- `docs/game/G140_HSR_STORY_CAMPAIGN_COMPLETE_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-hsr-story-campaign-complete/src/stage_atmosphere_director.rs` (already `#![forbid(unsafe_code)]`, pure ASCII, and both zero-escape `#[cfg(kani)]` harnesses intact).
- Public APIs and deterministic `campaign_digest` format preserved.

## Findings and Fixes

1. **Expanded Spoiler Firewall field coverage (`progression_and_spoiler.rs`)**:
   - Extended `check_volume_metadata_spoiler_safe` to also scan `volume.volume_id`, `act.act_id`, and every entry in `act.speaker_cast` for early volumes (`spoiler_tier <= 4`).
   - Extended `audit_full_campaign_firewall` to also scan `card.card_id` and `card.set_code` for early cards (`spoiler_book_gate <= 4`).
   - Switched `early_volumes_checked`, `early_cards_checked`, and `Vec::with_capacity` to saturating arithmetic.
2. **Non-finite audio ducking guard (`theater_audio_bridge.rs`)**:
   - Added `!ducked_music_gain_db.is_finite() || ...` to the ducking verification check in `compile_boss_bridge_binding` so `NaN` cannot silently pass `(NaN - target).abs() > 0.05`.
   - Switched `commercial_fallback_count` and `seed_object` increments to `saturating_add(1)`.
3. **Saturating catalog and showcase counts (`campaign_catalog.rs`, `lib.rs`)**:
   - Replaced unchecked `+` / `.sum()` totals (`base_records.len() + expansion_records.len()`, `total_act_count`, `commercial_fallback_substitutions`, `main_act_count`, `novella_act_count`) with `saturating_add` / saturating `fold`.

## Verification

- `cargo fmt -p ef-hsr-story-campaign-complete -- --check`: PASS
- `cargo clippy -j 2 -p ef-hsr-story-campaign-complete --lib --tests --offline --locked -- -D warnings`: PASS (8.56s)
- `cargo test -j 2 -p ef-hsr-story-campaign-complete --lib --tests --offline --locked`: PASS (`20` lib + `2` audit_round2 + `4` audit + `3` qa + `5` stage_atmosphere_director = `34 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3397 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
