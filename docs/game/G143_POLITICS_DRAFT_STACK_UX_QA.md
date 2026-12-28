# G143.28 QA Report: Commander Politics HUD, Draft/Sealed GUI UX, and Stack/Trigger UX

## Scope

Verified three pure-Rust crates on branch `feat/g143-politics-draft-stack-ux-qa` (off `488199ed`):

1. `crates/ef-commander-politics-hud`
2. `crates/ef-draft-sealed-gui-ux`
3. `crates/ef-stack-trigger-ux`

Zero production defects required modification across these three crates. Three targeted G143 integration test suites (`#![forbid(unsafe_code)]`) were added to exercise deal/goad/crown bounds, Partner commander damage isolation, draft timer/pack conservation, autopick bounds, LIFO stack/split-second locks, APNAP ordering, and deterministic ASCII showcases.

## Added Test Suites

- `crates/ef-commander-politics-hud/tests/g143_politics_hud_qa.rs` (3 tests)
  - `g143_deal_duration_expiry_and_goad_validation_bounds`: duration bounds (`1..=12`), overflow-safe expiry at `u32::MAX`, self-deal/self-goad/out-of-bounds seat rejection, goaded defender legality, deterministic digest, and expiry cleanup.
  - `g143_crown_single_holder_conservation_and_fail_closed_mask`: exclusive crown assignment bounds, zero-damage and non-holder non-transfer, single-holder transfer on positive damage, fail-closed reset on corrupted multi-holder bitmask, and `verify_trackers_crown_conservation`.
  - `g143_partner_commander_damage_isolation_and_pod_bounds`: invalid seat count rejection (`1`, `9`), CR 903.10a separate Partner slots (`0` and `1` never pool damage), direct jump past lethal emitting single `LethalCommanderDamage` alert, and invalid commander slot rejection.
- `crates/ef-draft-sealed-gui-ux/tests/g143_draft_sealed_gui_qa.rs` (3 tests)
  - `g143_pick_timer_clamping_and_monotonic_countdown`: pick window clamping, remaining-time clamping, and monotonic saturating countdown to timeout.
  - `g143_pack_conservation_autopick_and_pass_seat_bounds`: pack-size clamping, `picked + remaining == pack_size` across all 15 picks, `PackEmpty`/`InvalidPackBalance` rejection, deterministic `resolve_autopick_index_pure` fallback wrapping, and bounded `next_pass_seat_bounded_pure` (`seat_count == 0` safe).
  - `g143_showcase_deterministic_redacted_and_ascii`: deterministic showcase report hash, 8 seats / 45 human picks / 360 pod cards, redaction & timeout autopick verified, legal Sealed deck, and pure-ASCII JSON.
- `crates/ef-stack-trigger-ux/tests/g143_stack_trigger_qa.rs` (3 tests)
  - `g143_lifo_depth_cap_and_split_second_lock`: split-second permission kernel, empty-stack/out-of-range seat rejection, split-second blocking of non-mana/non-special pushes, mana ability bypass without consuming stack slots, unlock on pop, and `MAX_STACK_DEPTH` enforcement.
  - `g143_apnap_ordering_duplicates_and_lifo_resolution`: 4-seat APNAP distance wrap-around, duplicate trigger ID and invalid seat rejection, push order `[active, ..., furthest]` vs LIFO top-first resolution order, and 16-hex-char digest.
  - `g143_stack_showcase_determinism_and_ascii`: deterministic `state_digest` and pure-ASCII JSON payload.

## Verified Offline Gate Results

All checks executed offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-politics-hud -p ef-draft-sealed-gui-ux -p ef-stack-trigger-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-politics-hud -p ef-draft-sealed-gui-ux -p ef-stack-trigger-ux --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-commander-politics-hud -p ef-draft-sealed-gui-ux -p ef-stack-trigger-ux --lib --tests`: **159 passed, 0 failed**
  - `ef-commander-politics-hud`: **53 passed, 0 failed** (lib 0, `bevy_plugin_tests` 0, `deal_escrow_and_monarch_bounds_tests` 3, `g140_commander_politics_hud_audit_tests` 3, `g140_commander_politics_hud_qa_tests` 4, `g143_politics_hud_qa` 3, `politics_edge_qa` 11, `politics_hud_tests` 29)
  - `ef-draft-sealed-gui-ux`: **45 passed, 0 failed** (lib 0, `bevy_plugin_tests` 0, `draft_pick_timer_and_pack_bounds_tests` 2, `draft_sealed_gui_tests` 27, `g140_draft_sealed_gui_ux_audit_tests` 2, `g140_draft_sealed_gui_ux_qa_tests` 4, `g141_draft_gui_qa` 2, `g143_draft_sealed_gui_qa` 3, `limited_edge_qa` 5)
  - `ef-stack-trigger-ux`: **61 passed, 0 failed** (lib 0, `bevy_plugin_tests` 0, `g140_stack_trigger_ux_audit_tests` 3, `g140_stack_trigger_ux_qa_tests` 3, `g141_arena_tabletop_ux_qa` 3, `g143_stack_trigger_qa` 3, `lifo_chain_and_apnap_reorder_tests` 4, `lifo_order_and_apnap_trigger_bounds_tests` 2, `stack_trigger_ux` 43)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3765 file(s) scanned, 0 violations.`

## Audit Notes

- All three crates preserve `#![forbid(unsafe_code)]`, deterministic outputs, and pure-ASCII diagnostics/JSON showcases.
- `ef-commander-politics-hud::hash_digest` still contains an inline FNV-1a loop (left untouched as outside scope; tracked separately under DRY ratchet slices).
