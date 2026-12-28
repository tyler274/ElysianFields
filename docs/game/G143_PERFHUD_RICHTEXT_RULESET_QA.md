# G143.60 Perf HUD, Rich Card Text, and Format Ruleset Engine QA

## Scope
Wave `G143.60` audits 7-tier VRAM estimation/budget clamping, rich card text
pure-ASCII fallback & mana-symbol parsing, and format ruleset banlist/Rule-0
override validation determinism across `ef-crossplatform-perf-hud`,
`ef-rich-card-text`, and `ef-format-ruleset-engine` with zero `Cargo.toml` /
`Cargo.lock` edits.

## Added Tests
- `crates/ef-crossplatform-perf-hud/tests/g143_perf_hud_vram_qa.rs` (2 tests)
  - Verifies 7-tier canonical VRAM capacities, zero-budget fail-closed
    classification, `u32::MAX` saturation, p95 frametime target ordering, and
    monotonic zero-restart preset VRAM deltas.
- `crates/ef-rich-card-text/tests/g143_rich_card_text_qa.rs` (2 tests)
  - Verifies pure-ASCII fallback rendering & symbol accessible labels, inline
    symbol run width math, UTF-8-safe reminder folding/truncation caps, and
    bounded line-wrap validation errors.
- `crates/ef-format-ruleset-engine/tests/g143_format_ruleset_qa.rs` (2 tests)
  - Verifies exhaustive 8-state Rule-0 banlist override precedence with
    fail-closed conflict handling, WUBRG color-identity subset checks,
    Commander 100-card validation, and deterministic pure-ASCII showcase output.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
Offline verification (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`, `nix develop --offline . --no-write-lock-file`):
- `cargo fmt -p ef-crossplatform-perf-hud -p ef-rich-card-text -p ef-format-ruleset-engine -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-crossplatform-perf-hud -p ef-rich-card-text -p ef-format-ruleset-engine --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-crossplatform-perf-hud -p ef-rich-card-text -p ef-format-ruleset-engine --lib --tests`: PASS (`189/189`)
  - `ef-crossplatform-perf-hud`: `54/54` (`lib`: 0, `bevy_plugin_tests`: 0, `g140_crossplatform_perf_hud_audit_tests`: 4, `g140_crossplatform_perf_hud_qa_tests`: 4, `g141_perf_hud_qa`: 4, `g141_vram_parity_qa`: 2, `g142_vram_band_parity_qa`: 2, `g143_perf_hud_vram_qa`: 2, `perf_hud_tests`: 34, `vram_estimator_and_frametime_budget_bounds_tests`: 2)
  - `ef-format-ruleset-engine`: `60/60` (`lib`: 0, `custom_banlist_and_color_identity_bounds_tests`: 2, `g140_format_ruleset_engine_audit_tests`: 4, `g140_format_ruleset_engine_qa_tests`: 3, `g141_custom_lobby_ruleset_qa`: 6, `g142_rule0_diff_preview_qa`: 3, `g143_format_ruleset_qa`: 2, `purple_team_security_tests`: 6, `rule0_conflict_and_parity_gate_tests`: 2, `rule0_presets_and_diff_tests`: 3, `ruleset_engine_tests`: 29)
  - `ef-rich-card-text`: `75/75` (`lib`: 0, `ascii_fallback_tests`: 5, `colorblind_and_keyword_spans_tests`: 3, `g140_rich_card_text_audit_tests`: 3, `g140_rich_card_text_qa_tests`: 4, `g141_mana_font_colorblind_qa`: 5, `g142_sec6_rich_text_qa`: 3, `g143_rich_card_text_qa`: 2, `mana_font_tests`: 15, `mana_symbol_and_reminder_wrap_bounds_tests`: 3, `rich_card_text_tests`: 32)
- `python3 scripts/check_wall.py`: PASS (`3844 file(s) scanned, 0 violations`)
- Clean-room scan across the 4 new files: `CLEAN-ROOM OK: 4 files` (pure ASCII, zero forbidden paths/tokens/test prefixes).
