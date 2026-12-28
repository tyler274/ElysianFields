# G143.1 WASM UX Pass 11 Fixes

## Scope
Fixes Browser WASM Visual QA Pass #11 polish items in
`crates/ef-wasm-web-client` with zero `Cargo.toml` / `Cargo.lock` edits and
zero `console.error` / `console.warn` calls.

## Fixes Applied
1. **Top-nav active tab state reset** (`web/app.js`, `web/styles.css`):
   - `renderTopbar()` now toggles `active`, syncs `aria-current="page"` (and
     removes it from inactive tabs), and blurs an inactive tab button that
     still holds focus after navigation.
   - Added explicit `.nav-btn:not(.active):not([aria-current="page"])` reset
     rules (including the `punk-cutout` theme override) clearing background
     fill, border, box-shadow, transform, and sheen animation so inactive tabs
     (for example `DECKBUILDER` after switching to `LOBBY & RULE-0`) never
     retain a lingering red fill.
2. **Compact battlefield tile name truncation and hover metadata** (`web/app.js`, `web/styles.css`):
   - Moved `text-overflow: ellipsis`, `overflow: hidden`, `white-space: nowrap`,
     `min-width: 0`, and `flex: 1 1 auto` onto the inner `.perm-tile-name`
     element (since `text-overflow: ellipsis` does not apply on a flex
     container itself) while keeping `.perm-tile-pt` fixed (`flex: 0 0 auto`).
   - Added full-name `title`, `data-card-name`, `data-rules-text`, and
     `data-keywords` attributes on `.perm-tile` and `.perm-tile-name` so long
     names render cleanly with ellipsis and feed the existing keyword hover
     explainer tooltip instead of falling back to P/T text.
   - Preserved the existing `Active Rule-0 Diffs` panel and `lobby-rule0-hash`
     display in `renderLobby()`.

## Verification
- Targeted regression suite: `crates/ef-wasm-web-client/tests/g143_wasm_ux_pass11_qa.rs` (3 tests)
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-wasm-web-client -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-wasm-web-client --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-wasm-web-client --lib --tests`: PASS (91/91: lib 0, `browser_live_hud_adapters_tests` 3, `g133_odds_settings_hud_tests` 3, `g134_lapidary_forge_ui_tests` 3, `g135_draft_story_weather_ui_tests` 3, `g136_politics_monarch_ui_tests` 3, `g136_replay_theater_ui_tests` 3, `g140_keyword_inspector_parity_tests` 3, `g140_wasm_web_client_audit_tests` 3, `g140_wasm_web_client_qa_tests` 3, `g142_wasm_client_polish_qa` 4, `g143_wasm_ux_pass11_qa` 3, `g73_arena_features_tests` 9, `g76_mount_tests` 3, `g77_g78_mount_tests` 3, `play_land_autopass_regression_tests` 2, `qa_w10_web_fixes_tests` 3, `qa_w11_web_fixes_tests` 4, `wasm_controller_tests` 33)
  - `python3 scripts/check_wall.py`: PASS (3707 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across 2 new files and added lines of 2 edited files)
