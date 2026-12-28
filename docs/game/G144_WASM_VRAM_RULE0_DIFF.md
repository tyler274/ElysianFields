# G144.2 WASM 7-Tier VRAM Parity and Live Rule-0 Instant Diff

## Scope
Wave `G144.2` upgrades the browser client (`crates/ef-wasm-web-client/web/`)
with zero `Cargo.toml` / `Cargo.lock` edits:
1. **7-tier VRAM parity (`2g`, `4g`, `6g`, `8g`, `12g`, `16g`, `24g`)**:
   - Upgrades `VRAM_TIER_BUDGET_MB`, `VRAM_TIER_ORDER`, `VRAM_TIER_BASE_TEX_MB`,
     and `computeVramBudgetMb()` in `app.js` using 10% OS-reserve usable
     budgets (`1844`, `3687`, `5530`, `7373`, `11060`, `14746`, `22119` MiB)
     matching `ef_live_settings::GpuVramTier::ALL` and
     `ef_playable_shell::CANONICAL_VRAM_TIER_SPECS`.
   - Aligns watermark thresholds to `85%` (`warn`) and `95%` (`over`), adds
     `data-vram-tiers="2g,4g,6g,8g,12g,16g,24g"` on `#settings-modal`, and
     styles compact tier buttons via `.vram-tier-btn` with live zero-restart
     progress bar and headroom updates.
2. **Live Rule-0 Instant Diff & `[STARTERS SAFE]` status pill**:
   - Adds `computeRule0InstantDiff()` and `refreshRule0InstantDiffPreview()`
     in `app.js`.
   - Renders `#r0-instant-diff-pill` and `#r0-pending-diff-preview` inside the
     Deckbuilder Rule-0 panel, updating live on checkbox changes BEFORE
     clicking Apply (`[STARTERS SAFE]` emerald or `[CHECK STARTERS]` amber when
     house-banning `Sol Ring`).
   - Renders `#lobby-rule0-status-pill` and `#lobby-rule0-diff-count` inside
     the Lobby `Active Rule-0 Diffs` panel.

## Added Tests
- `crates/ef-wasm-web-client/tests/g144_wasm_vram_rule0_diff_qa.rs` (3 tests)

## Notes
- Replaced 3 pre-existing `U+2014` em-dashes in `crates/ef-wasm-web-client/web/app.js`
  with ASCII ` - ` so all web assets are 100% pure ASCII.

## Verification
Offline verification (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`, `nix develop --offline . --no-write-lock-file`):
- `cargo fmt -p ef-wasm-web-client -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-wasm-web-client --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-wasm-web-client --lib --tests`: PASS (`97/97`: `lib` 0, `browser_live_hud_adapters_tests` 3, `g133_odds_settings_hud_tests` 3, `g134_lapidary_forge_ui_tests` 3, `g135_draft_story_weather_ui_tests` 3, `g136_politics_monarch_ui_tests` 3, `g136_replay_theater_ui_tests` 3, `g140_keyword_inspector_parity_tests` 3, `g140_wasm_web_client_audit_tests` 3, `g140_wasm_web_client_qa_tests` 3, `g142_wasm_client_polish_qa` 4, `g143_wasm_nav_a11y_qa` 3, `g143_wasm_ux_pass11_qa` 3, `g144_wasm_vram_rule0_diff_qa` 3, `g73_arena_features_tests` 9, `g76_mount_tests` 3, `g77_g78_mount_tests` 3, `play_land_autopass_regression_tests` 2, `qa_w10_web_fixes_tests` 3, `qa_w11_web_fixes_tests` 4, `wasm_controller_tests` 33)
- `python3 scripts/check_wall.py`: PASS (`3857 file(s) scanned, 0 violations`)
- Clean-room scan across the 5 touched files: `CLEAN-ROOM OK: 5 files` (pure ASCII, zero forbidden paths/tokens/test prefixes/console warnings or errors).
