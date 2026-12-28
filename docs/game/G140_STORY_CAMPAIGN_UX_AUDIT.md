# G140 Audit: `ef-story-campaign-ux`

## Scope

Audited all 6 source files under `crates/ef-story-campaign-ux/src/` (2,273 lines) on branch
`feat/g140-story-campaign-ux-audit` (off `b95ab2a4`):

- `lib.rs` (111 lines)
- `encounters.rs` (496 lines)
- `guidance.rs` (352 lines)
- `runner.rs` (417 lines)
- `spoiler_firewall_and_branch_bounds.rs` (421 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)
- `bevy_plugin.rs` (476 lines; optional `bevy-plugin` feature)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Additional RTL BiDi controls in spoiler-firewall reversal check (`src/spoiler_firewall_and_branch_bounds.rs`)**
   - Extended `text_contains_gated_name`'s reversed-scan trigger from `U+202E` (RLO) and `U+2067` (RLI) to also include `U+061C` (ALM), `U+200F` (RLM), and `U+202B` (RLE).
2. **Signed subtraction overflow in `play_deterministic_showcase` (`src/runner.rs`)**
   - Replaced `(self.boss_life - threshold).max(1)` with `self.boss_life.saturating_sub(threshold).max(1)` so custom encounters with extreme `i32` HP/threshold pairs cannot panic in debug or wrap in release.
3. **Verified invariants**
   - Crate-root `#![forbid(unsafe_code)]`, strict pure ASCII across all 6 `src/*.rs` files, zero forbidden paths/tokens, zero literal gated tokens, and both `#[cfg(kani)]` harnesses intact.
   - Left the two documented `.expect(...)` calls in `run_story_campaign_showcase` (`src/lib.rs`) untouched.

## Regression Tests Added

- `crates/ef-story-campaign-ux/tests/g140_story_campaign_ux_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `rtl_bidi_variants_cannot_bypass_spoiler_firewall`
  - `showcase_handles_extreme_boss_hp_threshold_without_overflow`
  - `story_branch_state_rejects_regression_and_duplicate_choices`

## Offline Verification

- `cargo fmt -p ef-story-campaign-ux -- --check`: PASS
- `cargo clippy -j 2 -p ef-story-campaign-ux --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 5.95s)
- `cargo test -j 2 -p ef-story-campaign-ux --lib --tests --offline --locked`: PASS (19/19: lib 0, `bevy_plugin_tests` 0, `g140_story_campaign_ux_audit_tests` 3, `g140_story_campaign_ux_qa_tests` 4, `spoiler_firewall_and_branch_bounds_tests` 2, `story_campaign_ux` 10)
- `python3 scripts/check_wall.py`: PASS (3466 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 7 files pure ASCII, zero forbidden tokens`.
