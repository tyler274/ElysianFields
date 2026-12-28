# G141 Desktop/Wasm Runner and Mobile Desktop QA

Wave G141.78 adds targeted QA suites in
`crates/ef-desktop-wasm-runner/tests/g141_desktop_wasm_runner_qa.rs` and
`crates/ef-mobile-desktop/tests/g141_mobile_desktop_qa.rs`
(`#![forbid(unsafe_code)]`) covering cross-platform runner bounds,
Wasm/desktop lifecycle guards, path/URL and BiDi sanitization, form/clipboard
parsing, `SignInHoldsNothing` gating, and deterministic smoke/showcase digests.
No `Cargo.toml`, `Cargo.lock`, or runtime files were modified.

## Verified Invariants

### `ef-desktop-wasm-runner` (`4` new tests, `32/32` total)

1. `parse_args_player_id_bidi_controls_missing_values_and_env_limits`:
   - Accepts exact `MAX_PLAYER_ID_LEN` (`64`) bytes and rejects `65` bytes with
     `RunnerError::InvalidPlayerId`.
   - Rejects control, zero-width, and BiDi formatting characters (`\0`, `\n`,
     `U+200B`, `U+202E`, `U+2066`, `U+FEFF`).
   - Trailing value-requiring flags fail closed with
     `RunnerError::MissingFlagValue`; oversized `env` slices (`MAX_ENV_VARS + 1`)
     fail closed with `RunnerError::TooManyArgs`.
2. `resolution_parse_and_subpath_unicode_and_segment_guards`:
   - `WindowResolution::parse` accepts `320x240`, `7680x4320`, and `1280X720`,
     and rejects empty, negative, non-numeric, overflowing, and out-of-bounds
     strings.
   - `validate_elysianfields_subpath` accepts `/elysianfields` and nested
     alphanumeric/`-`/`_`/`.` segments while rejecting trailing `..`, non-ASCII
     bytes, and disallowed punctuation (`:`, `;`).
3. `script_length_bounds_and_env_cli_enum_parsing`:
   - `PlayModeScripted` rejects `0` and `MAX_SCRIPT_ACTIONS + 1` actions with
     `RunnerError::InvalidScriptLength`.
   - CLI `--play-mode` overrides `EF_PLAY_MODE`, while `EF_AUDIO_MODE`,
     `EF_COLOR_VISION`, and `EF_CLARITY` parse valid values and fail closed on
     unknown tokens.
4. `canvas_dpr_overflow_safety_and_showcase_json_determinism`:
   - `compute_canvas_metrics_clamped(u32::MAX, u32::MAX, u32::MAX)` saturates
     cleanly to `8192x8192` (`67108864` pixels) at `MAX_DPR_SCALE_BPS`
     (`40000`), and `scale_canvas_dim_by_dpr_clamped(1, 5000)` clamps to
     `MIN_CANVAS_DIM` (`1`).
   - `run_desktop_wasm_runner_showcase_json` emits deterministic pure-ASCII JSON
     matching `run_desktop_wasm_runner_showcase`.

### `ef-mobile-desktop` (`4` new tests, `26/26` total)

1. `config_conflicts_missing_values_prefs_gating_and_cli_overrides`:
   - Rejects `--demo` + `--server` (`ConflictingLaunchModes`), `--owed-demo` +
     `--signed-in-demo` (`ConflictingDemoPreviews`), missing values, and unknown
     flags.
   - `--help`, `--screenshot`, and `--no-prefs` disable persisted OS
     preferences; `apply_saved_preferences` preserves explicit CLI overrides and
     populates unset fields.
2. `form_parsers_focus_ring_and_clipboard_single_line_behavior`:
   - `MobileInputFocus::ALL` wraps cleanly forward/backward with `4` unique
     AccessKit keys; only `CuratedNote` is multiline.
   - `parse_email`, `parse_invite_credential` (including query-token URLs,
     `invtok-`, short codes, and placeholder rejection), and `parse_dob_iso`
     (format, numeric, and calendar date checks) fail closed on malformed input.
   - `paste_clipboard_into_surface` strips `\r`/`\n` in single-line mode and
     preserves them in multiline mode.
3. `owed_recovery_banner_and_health_panel_enforce_sign_in_holds_nothing`:
   - `OwedRecoveryBannerState::from_runtime` highlights the flush button only on
     `OnlineFlushPending`.
   - `PersonalHealthPanelView::from_client_state` returns `SignedOut` with
     strictly empty `records_body()` when signed out.
4. `headless_smoke_is_deterministic_ascii_and_covers_preview_flags`:
   - Repeated `run_headless_smoke` runs produce identical pure-ASCII JSON
     reports verifying `12` locales, `2` RTL locales, `2` WCAG themes, `1`
     crisis banner, `1` queued offline sign-out flushed to `0`, and `0`
     duplicate AccessKit nodes.
   - `--owed-demo` and `--signed-in-demo` preview runs also pass cleanly with
     `0` remaining owed sign-outs and `0` duplicate AccessKit nodes.

## Noted Non-Blocking Observations

- `ef-desktop-wasm-runner/src/runner.rs` retains a local `fnv1a_update` helper
  using `ef_playable_shell::{FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME}` because
  the crate does not depend directly on `ef-core`.
- `ef-mobile-desktop` carries `#![cfg(not(target_arch = "wasm32"))]` at crate
  root; `crates/ef-mobile-desktop/src/config.rs` (`parse_server_addr`) accepts
  `https://` prefix as syntax stripping only and connects via
  `LiveHttpMobileTransport` over plain TCP `SocketAddr` (loopback/local server
  integration).

## Offline Verification Results

- `cargo fmt -p ef-desktop-wasm-runner -p ef-mobile-desktop -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-desktop-wasm-runner -p ef-mobile-desktop --all-targets -- -D warnings`: PASS (0 warnings, 0.81s on final incremental run)
- `cargo test -j 2 --offline --locked -p ef-desktop-wasm-runner -p ef-mobile-desktop --lib --tests`: PASS (`58/58`: `ef-desktop-wasm-runner` `32/32` [lib 0, `bevy_plugin_tests` 0, `canvas_and_frame_step_bounds_tests` 2, `g140_desktop_wasm_runner_audit_tests` 3, `g140_desktop_wasm_runner_qa_tests` 4, `g141_desktop_wasm_runner_qa` 4, `runner_tests` 19]; `ef-mobile-desktop` `26/26` [lib 0, bin 0, `g140_mobile_desktop_audit_tests` 4, `g141_mobile_desktop_qa` 4, `health_trends_records` 5, `live_mobile_worker_e2e` 4, `mobile_desktop_e2e` 9])
- `python3 scripts/check_wall.py`: PASS (`3613 file(s) scanned, 0 violations`)
