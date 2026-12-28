# G140.320 Audit and Hardening: `ef-live-ai-director`

Pure-ASCII audit and hardening of `crates/ef-live-ai-director/src/` covering hypergeometric precision, Commercial narrator fallback gating, Book 1-4B Spoiler Firewall and ASCII normalization, non-finite search math guards, and persona deadline enforcement.

## Findings & Fixes

1. **`u128` saturation distortion in `hypergeom_hit_bps_pure` (`src/lazy_odds_cache_and_banter_budget.rs`, FIXED)**:
   - Previously `num = num.saturating_mul(f)` and `den = den.saturating_mul(p)` could both saturate to `u128::MAX` (for example `(250, 50, 100)` yielded `9_999` instead of `10_000` bps).
   - Replaced saturating multiplies with scale-preserving right-shifts whenever multiplying by `f`, `p`, or `MAX_ODDS_BPS` would exceed `u128::MAX` (returning `MAX_ODDS_BPS` immediately if `num` shifts to `0`). Verified `0` mismatches across the full `1..=250` test grid.
2. **Commercial voice fail-closed tightening (`src/lazy_odds_cache_and_banter_budget.rs`, FIXED)**:
   - In `BanterBudgetGuard::try_emit`, `DirectorDistributionMode::Commercial` now also falls back to `DIRECTOR_COMMERCIAL_FALLBACK_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`) when `voice_uuid` is empty, whitespace-only, or carries a `local-clone-` prefix even if `voice_non_commercial_only == false`.
   - Valid explicit commercial voice UUIDs remain preserved.
3. **ASCII leak on redacted spoiler lines (`src/weather_reactions_and_privacy.rs`, FIXED)**:
   - `scrub_director_line_ascii` previously returned early when `redacted == true`, skipping the printable-ASCII normalization pass if the input contained both a gated spoiler and non-ASCII/control characters. It now normalizes to printable ASCII unconditionally and returns `(clean, redacted)`.
4. **Non-ASCII markdown separators (`src/explain.rs`, FIXED)**:
   - Replaced `U+00B7` middle dot and `U+2014` em dashes in `format_trace_markdown` with ASCII `|` and `-`, making all `src/*.rs` files in `ef-live-ai-director` 100% pure ASCII.
5. **Non-finite `ucb1_score` fallback (`src/search.rs`, FIXED)**:
   - When `score.is_finite()` is `false` (for example `mean_value` is `NaN`/`Inf`), `ucb1_score` now returns `0.0` instead of leaking non-finite `mean_value`. Unvisited children (`child_visits == 0`) continue to return `f64::INFINITY`.
6. **Deadline & spoiler hygiene verified (PASS)**:
   - `effective_persona_timeout_ms` clamps into `0..=MAX_TIMEOUT_MS`, `request_persona_directive_with_deadline` fails closed to `DeterministicPersonaFallback` when `elapsed_ms` exceeds the deadline, and `build_director_reaction_cue` enforces `343 m/s` propagation delay, public-only threat scoring when decklists are closed, and unconditional Commercial fallback.

## Files Changed

- `crates/ef-live-ai-director/src/lazy_odds_cache_and_banter_budget.rs`: scale-preserving `hypergeom_hit_bps_pure` + fail-closed Commercial fallback for blank/`local-clone-*` voice IDs.
- `crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs`: unconditional printable-ASCII normalization in `scrub_director_line_ascii`.
- `crates/ef-live-ai-director/src/explain.rs`: ASCII separators in `format_trace_markdown`.
- `crates/ef-live-ai-director/src/search.rs`: finite fallback in `ucb1_score`.
- `crates/ef-live-ai-director/tests/g140_live_ai_director_audit_tests.rs`: 4 regression tests covering all fixes and persona deadline behavior.
- `docs/game/G140_LIVE_AI_DIRECTOR_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-live-ai-director -- --check`: PASS
- `cargo clippy -j 2 -p ef-live-ai-director --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.44s)
- `cargo test -j 2 -p ef-live-ai-director --lib --test g140_live_ai_director_audit_tests --test lazy_odds_cache_and_banter_budget_tests --test weather_reactions_and_privacy_tests --offline --locked`: PASS (11/11: lib 0/0, `g140_live_ai_director_audit_tests` 4/4, `lazy_odds_cache_and_banter_budget_tests` 2/2, `weather_reactions_and_privacy_tests` 5/5; build 39.50s)
- `python3 scripts/check_wall.py`: PASS (`3265 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=186`)
