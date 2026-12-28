# G143.47 Live AI Director, Diff GUI, and Lapidary Bevy UI QA

Offline QA verification and hardening for three Wave G143 crates on branch
`feat/g143-ai-diffgui-lapidary-ui-qa` (base `82308191`).
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Production Fixes

1. `crates/ef-live-ai-director/src/llm_persona.rs` (`is_loopback_endpoint`)
   - Hardened loopback URL parsing to reject URL userinfo bypasses (`@`, such as
     `http://127.0.0.1:11434@evil.example/api` and `http://[::1]:11434@evil.example/api`),
     backslashes (`\`), whitespace/control characters, trailing text after `]`, missing or
     non-`u16` ports, and unslashed `?`/`#` authority suffixes.
2. `crates/ef-diff-gui/src/a11y_audit.rs` (`audit_gui_snapshot_a11y`)
   - Extended invisible-character stripping prior to dormant-clinic leak scanning to include
     soft hyphen (`\u{00AD}`), Arabic letter mark (`\u{061C}`), Mongolian vowel separator
     (`\u{180E}`), and word-joiner / invisible format operators (`\u{2060}..=\u{2065}`).

## Added Test Suites

1. `crates/ef-live-ai-director/tests/g143_live_ai_director_qa.rs` (3 tests, `#![forbid(unsafe_code)]`)
   - `loopback_endpoint_rejects_userinfo_query_backslash_and_bad_ports`
   - `deadline_enforcement_and_obfuscated_spoiler_firewall_hold`
   - `ai_profile_rejects_nan_infinity_and_zero_budgets`
2. `crates/ef-diff-gui/tests/g143_diff_gui_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `gizmo_drag_rejects_non_finite_delta_and_pane_bounds_validate_strictly`
   - `a11y_audit_catches_obfuscated_clinic_leak_empty_label_duplicates_and_caps_entries`
3. `crates/ef-lapidary-bevy-ui/tests/g143_lapidary_bevy_ui_qa.rs` (3 tests, `#![forbid(unsafe_code)]`)
   - `kinetic_springs_reduced_motion_and_non_finite_dt_safety`
   - `satchel_hud_betrayal_escalation_and_starter_floor_retention`
   - `ante_modal_enforces_unanimous_consent_decline_and_refund`

## Verification Results

Commands executed offline via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

| Gate | Result |
| --- | --- |
| `cargo fmt -p ef-live-ai-director -p ef-diff-gui -p ef-lapidary-bevy-ui -- --check` | PASS |
| `cargo clippy -j 2 --offline --locked -p ef-live-ai-director -p ef-diff-gui -p ef-lapidary-bevy-ui --all-targets -- -D warnings` | PASS (0 warnings; final `ef-live-ai-director` clippy `15.81s`) |
| `cargo test -j 2 --offline --locked -p ef-diff-gui -p ef-lapidary-bevy-ui -p ef-live-ai-director --lib --tests` | PASS (94/94 across `task-7542` + `task-7549`) |
| `python3 scripts/check_wall.py` | PASS (`3811 file(s) scanned, 0 violations`) |

Per-crate and per-binary test breakdown:

- `ef-diff-gui`: **22/22** (`task-7542`)
  - `src/lib.rs`: 0
  - `tests/diff_gui.rs`: 7
  - `tests/diff_pane_and_region_bounds_tests.rs`: 2
  - `tests/g140_diff_gui_audit_tests.rs`: 4
  - `tests/g140_diff_gui_qa_tests.rs`: 3
  - `tests/g141_diff_gui_qa.rs`: 4
  - `tests/g143_diff_gui_qa.rs`: 2
- `ef-lapidary-bevy-ui`: **23/23** (`task-7542`)
  - `src/lib.rs`: 3
  - `tests/facet_and_ior_bounds_tests.rs`: 2
  - `tests/g140_lapidary_bevy_ui_audit_tests.rs`: 3
  - `tests/g140_lapidary_bevy_ui_qa_tests.rs`: 4
  - `tests/g143_lapidary_bevy_ui_qa.rs`: 3
  - `tests/lapidary_bevy_ui_tests.rs`: 8
- `ef-live-ai-director`: **49/49** (`task-7549`)
  - `src/lib.rs`: 0
  - `tests/g140_live_ai_director_audit_tests.rs`: 4
  - `tests/g140_live_ai_director_qa_tests.rs`: 6
  - `tests/g142_odds_persona_qa.rs`: 3
  - `tests/g143_live_ai_director_qa.rs`: 3
  - `tests/lazy_odds_cache_and_banter_budget_tests.rs`: 2
  - `tests/live_ai_director_tests.rs`: 18
  - `tests/llm_persona_tests.rs`: 8
  - `tests/weather_reactions_and_privacy_tests.rs`: 5
