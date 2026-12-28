# G141.33 Cosmetics & Quests QA Report

Ticket: `DAB-2931` (`[G141.33]`)
Branch: `feat/g141-cosmetics-quests-qa` (off `d61ecd79`)

## Scope

Inspected and added integration QA suites for:

- `crates/ef-cosmetics-playmats` (`catalog.rs`, `entitlement_and_foil_budget_bounds.rs`, `lib.rs`, `loadout.rs`, `playmats.rs`, `sleeves.rs`, `styles.rs`)
- `crates/ef-quests-mastery-pass` (`achievements.rs`, `lapidary_and_draft_tracks.rs`, `lib.rs`, `mastery.rs`, `quest_progress_and_reward_claim_bounds.rs`, `quests.rs`, `store.rs`)

Zero edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or runtime source files.

## QA Suites Added

1. `crates/ef-cosmetics-playmats/tests/g141_cosmetics_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `cosmetics_zero_gameplay_stats_and_entitlement_fail_closed`: `has_zero_gameplay_stats_pure`, rejection of any non-zero `power_delta` / `toughness_delta` / `mana_discount` (including `i16::MIN`/`i16::MAX`), empty/whitespace ID rejection, unowned fallback, and `Commercial` vs `NonCommercial` licensing gate.
   - `playmat_sleeve_style_svg_bounds_xss_and_no_external_urls`: SVG clamping for sleeves (`100..=8192` x `140..=8192`) and playmats (`320..=8192` x `180..=8192`), unique `<defs>` prefixes across all `SLEEVE_COUNT` (12) sleeves, playmats, and styles, `reduced_motion` suppressing `<animate` tags, `contains_external_url` scheme rejection (allowing SVG `xmlns`), and `escape_xml` escaping of all 5 XML characters.
   - `foil_vram_budget_caps_and_reduced_motion_fallback`: `DesktopDiscrete` (`512` MB / `10_000` bps) and `MobileWebGpu` (`128` MB / `4_500` bps) caps, `reduced_motion` clamping to `REDUCED_MOTION_FOIL_CAP_BPS` (`2_500` bps / `FoilShaderTier::FlatSafe`), `> 10_000` bps rejection, `u32::MAX` VRAM clamp, and zero-parallax reduced-motion card styles.
   - `loadout_persistence_fidget_cooldown_and_deterministic_digests`: unlock-before-equip enforcement for sleeves and styles in `DeckCosmeticOverride`, commercial fallback resolution, board-pet fidget cooldown / timestamp-regression / reduced-motion tag switching, lossless JSON envelope roundtrip matching `digest_fnv1a()`, tamper and bad-schema rejection, and deterministic `showcase_cosmetics_playmats()`.
2. `crates/ef-quests-mastery-pass/tests/g141_quests_mastery_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `daily_weekly_quest_progression_overflow_reset_and_reroll_guards`: `DAILY_QUEST_SLOTS == 3`, `WEEKLY_QUEST_SLOTS == 3`, `u32::MAX` saturation to `target`, backward/same-day `rotate_to_day` no-op, forward daily vs weekly (`day / 7`) rotation, reroll token guards (weekly, completed, depleted), duplicate claim rejection, and zero-target pure claim guard.
   - `mastery_pass_reward_conservation_lane_isolation_and_overflow`: all 50 levels non-empty across Free and Astral lanes, locked/invalid/unowned-pass fail-closed guards, `u64::MAX` XP saturation at level `50` (`xp_into_level == 0`), exact sum conservation across `claim_all_available()`, Free/Astral lane isolation, zero double-claim, and `MasteryClaimLedger` bitmask parity.
   - `achievements_dedup_provenance_and_lapidary_non_p2w`: 18 unique achievements across 6 categories, blank `match_id` provenance and duplicate unlock rejections, `competitive_power_bonus_bps == 0` and `reward_gates_starter_deck == false` across all `IntaglioRewardKind` variants and 20 mastery tiers, `u64::MAX` level saturation (`MAX_INTAGLIO_MASTERY_LEVEL == 20`), severe-rain `7_500` bps threshold, and deterministic digest.
   - `progression_store_envelope_tamper_guards_and_determinism`: blank `player_id` rejection, `SaveEnvelope` roundtrip equality, tampered digest / unsupported schema / corrupt invariant / oversized (`> 512 KiB`) payload rejections, and deterministic `showcase_quests_mastery_pass()`.

## Observed Gaps & Cross-Module Notes (Non-Blocking)

- Resolved (`G141.39` / `DAB-2937`): `ef_cosmetics_playmats::styles` previously set `EtchedBrass` (`2_600`) and `HologramStellaron` (`2_800`) reduced-motion static sheen opacity above `entitlement_and_foil_budget_bounds::REDUCED_MOTION_FOIL_CAP_BPS` (`2_500`). Aligned `EtchedBrass` to `2_400` and `HologramStellaron` to `2_500`, preserving visual hierarchy while guaranteeing every style obeys `<= REDUCED_MOTION_FOIL_CAP_BPS`.
- `ef_quests_mastery_pass` tracks two distinct mastery curves by design: `MasteryTrackState` (`MAX_MASTERY_LEVEL = 50`, `XP_PER_LEVEL = 1_000`) and `LapidaryDraftProgressionState` (`MAX_INTAGLIO_MASTERY_LEVEL = 20`, `INTAGLIO_XP_PER_LEVEL = 500`).

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-cosmetics-playmats -p ef-quests-mastery-pass -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-cosmetics-playmats -p ef-quests-mastery-pass --all-targets -- -D warnings`: PASS (0 warnings, 0.37s)
- `cargo test -j 2 --offline --locked -p ef-cosmetics-playmats -p ef-quests-mastery-pass --lib --tests`: PASS (`91/91`: `ef-cosmetics-playmats` `46/46` [0, 2, 0, 29, 2, 2, 4, 4, 3]; `ef-quests-mastery-pass` `45/45` [0, 3, 4, 4, 3, 29, 2])
- `python3 scripts/check_wall.py`: PASS (`3536 file(s) scanned, 0 violations`)
