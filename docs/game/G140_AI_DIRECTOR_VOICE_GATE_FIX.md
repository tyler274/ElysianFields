# G140.217: `ef-live-ai-director` Voice Gate Contract Clarification

## Summary
Audited `build_director_reaction_cue` in `crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs` and confirmed that `let _ = is_non_commercial_clone;` is intentional fail-closed security behavior introduced in commit `6fa99439` (`PT-G126`).

## Rationale
- `build_director_reaction_cue` has no commercial per-persona `voice_uuid` parameter; its non-fallback branch always emits `format!("local-clone-{}", persona.slug())`.
- Under `DirectorDistributionMode::Commercial`, returning `local-clone-*` when `is_non_commercial_clone == false` would violate the Commercial voice-licensing gate.
- Returning `DIRECTOR_COMMERCIAL_FALLBACK_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`) while reporting `commercial_fallback_used = true` keeps the output both fail-closed and truthful.
- Callers that supply an explicit commercial-cleared per-persona `voice_uuid` should continue using `BanterBudgetGuard::try_emit`, which gates fallback strictly on `Commercial && voice_non_commercial_only`.

## Changes
- Documented the fail-closed `Commercial` fallback contract directly on `build_director_reaction_cue` and inline above `let _ = is_non_commercial_clone;`.
- Added `non_commercial_and_commercial_clone_flag_matrix_matches_fail_closed_contract` in `crates/ef-live-ai-director/tests/weather_reactions_and_privacy_tests.rs` covering all four `(mode, is_non_commercial_clone)` combinations.
- Preserved `commercial_mode_reports_fallback_used_even_when_clone_flag_is_false` and `g140_live_ai_director_qa_tests` unchanged.
