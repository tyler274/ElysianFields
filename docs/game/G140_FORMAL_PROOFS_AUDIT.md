# G140 ef-formal-proofs Deep Audit

## Scope

Deep code, logic, security, and clean-room audit of all 8 source files under
`crates/ef-formal-proofs/src/` (5,135 lines total):
- `src/lib.rs` (521 lines)
- `src/dag_save_proofs.rs` (501 lines)
- `src/draft_rating_cloth_proofs.rs` (431 lines)
- `src/engine_proofs.rs` (792 lines)
- `src/net_ui_proofs.rs` (753 lines)
- `src/pod_replay_compiler_proofs.rs` (535 lines)
- `src/render_stream_proofs.rs` (886 lines)
- `src/subgame_betrayal_proofs.rs` (716 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present at crate root.
- Zero formal verification escapes (`0` `kani::assume`, `0` `sorry`, `0` `axiom`, `0` `admit`).
- 31 actual `#[kani::proof]` harnesses across the crate: 19 base (`KANI_HARNESS_COUNT = 19`: 5 in `engine_proofs`, 5 in `net_ui_proofs`, 4 in `dag_save_proofs`, 5 in `render_stream_proofs`) plus 4 each in `draft_rating_cloth_proofs` (`KANI_FV4_HARNESS_COUNT`), `pod_replay_compiler_proofs` (`KANI_FV5_HARNESS_COUNT`), and `subgame_betrayal_proofs` (`KANI_FV6_HARNESS_COUNT`). All constants are preserved for downstream `ef-game-app` and `ef-engine-mcp` compatibility.
- Existing `#[cfg(kani)]` harness bodies were left completely untouched.

## Findings and Fixes

1. **Spectator tag aliasing in `RedactionViewModel::project_bytes_for_viewer` (`src/net_ui_proofs.rs`)**:
   - Previously computed `(s + 1) as u8` with `#[allow(clippy::cast_possible_truncation)]`. For `SEATS > 255` and `viewer_seat == Some(255)`, the seat tag wrapped to `0u8`, aliasing the spectator tag `0`.
   - Fix: compute `u8::try_from(s.saturating_add(1)).unwrap_or(u8::MAX)` and remove the truncation lint suppression. Behavior for all `s < 255` is unchanged.

2. **Non-ASCII en-dash characters in doc comments (`src/render_stream_proofs.rs`)**:
   - Lines 1 and 19 contained `U+2013` en-dashes (`G31-G33`).
   - Fix: replaced both with ASCII `-` so all 8 source files under `crates/ef-formal-proofs/src/` are pure ASCII.

## Non-Blocking Notes

- `verify_currency_wars_ledger_conservation` in `src/subgame_betrayal_proofs.rs` contains a redundant `if !merged { assert_eq!(after_merge, before_merge); }` immediately after an unconditional `assert_eq!(after_merge, before_merge);`. Left untouched to avoid modifying existing proof harnesses unnecessarily.
- `MeshletPagePool::total_capacity_bytes` computes `(PAGES as u64) * CLUSTER_PAGE_BYTES`; safe for any physically instantiable `[u64; PAGES]` array.

## Tests Added

- `crates/ef-formal-proofs/tests/g140_formal_proofs_audit_tests.rs` (3 tests covering `seat_255` spectator non-aliasing, `u32::MAX` VRPT proportional allocation and `i32::MAX`/`i32::MIN` subgame life halving, and `19 + 4 + 4 + 4 == 31` Kani harness count alignment with `run_formal_proofs_showcase`).
