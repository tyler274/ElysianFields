# G140 Purple Team Audit QA

Clean-room QA verification summary for `crates/ef-purple-team-audit`.

## Scope

New integration suite:
- `crates/ef-purple-team-audit/tests/g140_purple_team_audit_qa_tests.rs`

Zero changes were made to crate source files, `Cargo.toml`, or `Cargo.lock`.

## Verified Invariants

1. **Severity Ordering and Findings Catalog Integrity** (`qa_audit_severity_ordering_and_findings_catalog_integrity`)
   - `AuditSeverity` orders strictly `Info < Low < Medium < High` and round-trips snake-case JSON labels.
   - `weather_audio_findings()` emits 9 deterministic, unique-ID (`PT-W*`), pure-ASCII `AuditFinding` records with non-empty targets and summaries, 7 requiring remediation (`severity >= Low`), and lossless JSON round-trips.

2. **Fail-Closed Model Invariants and Boundary Checks** (`qa_fail_closed_model_invariants_and_boundary_checks`)
   - `rule0_card_is_banned_flags` guarantees house bans override disable, unban, and standard flags.
   - `project_visibility_record` and `closed_visibility_non_leaking` zero out closed decklist projections and isolate hidden fields.
   - `hypergeom_domain_is_valid` and `model_hypergeom_bounds_u8` hold across invalid domains and clamp `pop_n > 12`.
   - `model_pan_gains_are_bounded` holds on non-finite and extreme inputs; `checked_wav_total_len` accepts `u32::MAX - 36` and returns `None` at `u32::MAX - 35` and `u32::MAX`.

3. **Weather and Real Audio Safety Mirror Bounds** (`qa_weather_and_real_audio_safety_mirror_bounds`)
   - `mirror_clamp_finite` maps non-finite values safely to `lo` and clamps finite inputs into `[lo, hi]`.
   - `mirror_effective_rain_intake` and `mirror_conservative_flux_transfer` keep outputs finite in `[0.0, 1.0]` while conserving mass.
   - `MirrorWeatherParameters::sanitized` / `lerp` enforce finite bounded channels; `mirror_evaluate_flash_envelope` clamps `ReducedMotion` peak and delta caps.
   - `check_thunder_delay_monotone`, `check_wetness_ode_step_bounds`, `check_real_doppler_bounds`, `check_real_audio_safety_bounds`, and `check_real_fdn_feedback_gain` all hold on adversarial inputs.

4. **Latency Stats and Deterministic Summary Parity** (`qa_latency_stats_and_deterministic_summary_round_trip`)
   - `compute_latency_stats_us` handles empty and single-sample vectors, computes order-independent percentiles, and round-trips JSON losslessly.
   - Note: `ef-purple-team-audit` does not expose a standalone hash digest function; determinism is verified via exact struct equality and byte-identical JSON serialization of `PurpleTeamAuditSummary` and `weather_audio_findings()`.
