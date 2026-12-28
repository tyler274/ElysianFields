# G140 Commander Politics HUD Audit

## Scope

Audited all 8 source files under `crates/ef-commander-politics-hud/src/`:

- `lib.rs`, `error.rs`, `deals.rs`, `commander_damage.rs`, `trackers.rs`, `threat.rs`, `deal_escrow_and_monarch_bounds.rs`, `bevy_plugin.rs`
- Checked deal/truce/crown atomicity, deserialization tampering defenses, integer overflow/saturation, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani harness integrity.

## Findings and Fixes

1. **Pure-ASCII cleanup across `src/*.rs`** (`commander_damage.rs`, `lib.rs`):
   - Replaced `U+00D7` (`x`) and `U+2013` (`-`) in doc comments so all 8 `src/*.rs` files are 100% pure ASCII.
2. **Checked `next_deal_id` exhaustion and duplicate deal-ID validation** (`deals.rs`):
   - Replaced `self.next_deal_id += 1` with `checked_add(1)` returning `PoliticsHudError::InvalidDealState` at `u64::MAX`, preventing duplicate deal IDs.
   - Added a `BTreeSet` duplicate-ID check inside `DealLedger::validate_layout` so tampered JSON payloads cannot inject colliding deal IDs.
   - Switched `active_deals_count`, `honored_deals_count`, and `broken_deals_count` increments to `saturating_add(1)`.
3. **Saturating rank and alert counts** (`threat.rs`, `bevy_plugin.rs`):
   - Converted `summary.rank` assignment in `compute_threat_radar` to `u8::try_from(idx.saturating_add(1)).unwrap_or(u8::MAX)`.
   - Switched alert count sum in `CommanderPoliticsHudState::header_label` to `saturating_add`.
4. **Verified clean**:
   - `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe` in `src/`, atomic pre-validation in `PoliticsHudController::record_combat_damage`, and both zero-escape `#[cfg(kani)]` harnesses in `deal_escrow_and_monarch_bounds.rs` remain intact.

## Verification

Added `crates/ef-commander-politics-hud/tests/g140_commander_politics_hud_audit_tests.rs` (3 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-commander-politics-hud -- --check`
- `cargo clippy -j 2 -p ef-commander-politics-hud --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-commander-politics-hud --lib --test g140_commander_politics_hud_audit_tests --test g140_commander_politics_hud_qa_tests --test deal_escrow_and_monarch_bounds_tests --test politics_edge_qa --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
