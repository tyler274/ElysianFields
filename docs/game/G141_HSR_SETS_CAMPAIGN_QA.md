# Wave G141 HSR Sets & Complete Campaign QA

Targets: `crates/ef-hsr-story-campaign-complete` and `crates/ef-hsr-sets` (branch `feat/g141-hsr-sets-campaign-qa` off `5a16d2d2`).
Scope: test-only and documentation additions (`#![forbid(unsafe_code)]`, zero `Cargo.toml`/`Cargo.lock` edits, zero runtime code changes).

## Added Test Suites

- `crates/ef-hsr-story-campaign-complete/tests/g141_hsr_campaign_complete_qa.rs` (4 tests)
  - `chapter_indexed_firewall_blocks_books_1_to_4b_and_unlocks_book_5a`: runs `audit_full_campaign_firewall` across all early volumes and cards (`violations == 0`), checks `contains_forbidden_token_hash`, `text_passes_stage_spoiler_firewall`, and `sanitize_stage_caption_for_book` across books `0..=5` using `concat!`-synthesized plain, leetspeak, zero-width, and fullwidth probes, and verifies `check_volume_metadata_spoiler_safe` rejects leaks across every early volume while allowing Book 5A/5B.
  - `commercial_narrator_fallback_uuid_and_boss_bridge_licensing`: verifies `CANONICAL_NARRATOR_FALLBACK_ID == "00613a3b-6460-4b4c-81df-13b06418310e"`, tests `resolve_stage_narrator_voice_id` across `Commercial` cloned/empty/licensed paths and `NonCommercial` pass-through, confirms all 23 boss bindings pass `compile_all_boss_bindings` with `0 ms` skip blocking and resolve strictly to the canonical UUID, and verifies `probe_unbacked_commercial_block` fails closed.
  - `stage_atmosphere_weather_acoustics_and_thunder_bounds`: verifies all 8 `StageWeatherPreset` profiles (`0..=10_000` bps, `lightning_rate_mhz <= 5_000`), all 6 `StoryWorldStage` acoustic profiles (`rt60_ms` in `[50, 12_000]`, bps `<= 10_000`), `check_stage_firewall_and_acoustics` (`0..=6`), `check_stage_thunder_bounds`, reduced-motion caps (`flash_peak_bps <= 3_500`, `min_cooldown_ms >= 600`) across all 51 resolved `StageAtmosphereBundle` entries, thunder-cue presence matching `lightning_rate_mhz > 0`, and pure-ASCII `serde_json` round-trip.
  - `complete_campaign_digest_and_json_bytes_are_deterministic`: confirms `run_story_campaign_complete_showcase()` returns identical `campaign_digest`, counts (`7` main books, `16` novellas, `51` acts, `416` cards), `commercial_gate_passed == true`, `all_boss_skip_modes_zero_ms == true`, and byte-identical pure-ASCII spoiler-free JSON.

- `crates/ef-hsr-sets/tests/g141_hsr_sets_qa.rs` (4 tests)
  - `spoiler_firewall_blocks_obfuscated_pre_5a_across_all_sets`: verifies `HSR_SETS_SPOILER_BOOK_5A_INDEX == 5` and `contains_gated_spoiler` across books `0..5` (blocked) vs `5` (unlocked) using `concat!`-synthesized plain, leetspeak, zero-width, repeated, and fullwidth probes, and audits every record in `all_hsr_card_records()` (`name`, `rules_summary`, `ultimate.signature_name`, `boss_saga.phases[].title`, `assets.back_face_name`, `assets.voice_actor_cue_id`) at Book 4B.
  - `commercial_narrator_fallback_uuid_holds_across_all_voiced_records`: verifies `HSR_SETS_COMMERCIAL_NARRATOR_UUID == "00613a3b-6460-4b4c-81df-13b06418310e"`, `resolve_card_narrator_fallback` for all `(is_cloned, empty)` combinations, `validate_card_voice_fallback` across every voiced record (matching `report.voiced_records_checked`), and `preserves_canonical_fallback == false` on a non-cloned mismatched override.
  - `catalog_card_stats_and_color_identity_bounds_hold`: verifies `is_valid_wubrg_mask`, `is_pt_within_bounds`, `is_mv_within_bounds` boundary cases, ASCII-safe display normalization via `ascii_safe_display_text`, and `to_card_def()` commander legality consistency across `full_catalog()`.
  - `audit_digest_and_penacony_draft_determinism`: confirms `audit_all_hsr_sets()` returns identical `digest_u64` and 16-char `digest_hex`, `all_clean == true`, `spoiler_hits == 0`, `duplicate_ids == 0`, pure-ASCII spoiler-free JSON round-trip, and byte-identical `simulate_penacony_draft` outputs.

## Real Non-Blocking Observations

1. **`resolve_stage_narrator_voice_id` passes through non-empty non-cloned Commercial voice IDs**:
   - Under `DistributionProfile::Commercial`, `is_non_commercial_clone == false` with a non-empty `requested_voice_id` returns that ID directly rather than validating it against an allowlist (whereas `compile_boss_bridge_binding` rejects non-canonical fallbacks on cloned voices).

## Verification Results

Commands executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-hsr-story-campaign-complete -p ef-hsr-sets -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hsr-story-campaign-complete -p ef-hsr-sets --all-targets -- -D warnings`: PASS (0 warnings, `10.48s`)
- `cargo test -j 2 --offline --locked -p ef-hsr-story-campaign-complete -p ef-hsr-sets --lib --tests`: PASS (`70/70`)
  - `ef-hsr-story-campaign-complete`: `38/38` (`lib`: 20, `g140_hsr_story_campaign_audit_round2_tests`: 2, `g140_hsr_story_campaign_audit_tests`: 4, `g140_hsr_story_campaign_complete_qa_tests`: 3, `g141_hsr_campaign_complete_qa`: 4, `stage_atmosphere_director_tests`: 5)
  - `ef-hsr-sets`: `32/32` (`lib`: 0, `catalog_integrity_and_spoiler_audit_tests`: 2, `g140_hsr_sets_audit_tests`: 2, `g140_hsr_sets_qa_tests`: 4, `g141_hsr_sets_qa`: 4, `hsr_sets`: 8, `penacony_full_set`: 5, `planar_expansion`: 7)
