# G140 Combat Choreography UX Audit

## Scope

Audited all 11 source files under `crates/ef-combat-choreography-ux/src/`:

- `lib.rs`, `error.rs`, `digest.rs`, `showcase.rs`, `types.rs`, `arrows.rs`, `controller.rs`, `predictor.rs`, `kinetic_combat_juice.rs`, `combat_damage_and_trample_bounds.rs`, `bevy_plugin.rs`
- Checked integer overflow/sign-flip hazards, queue/curve caps, non-finite float guards, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani harness integrity.

## Findings and Fixes

1. **Huge-damage sign-flip and overflow in combat prediction** (`predictor.rs`):
   - `projected_life` and `SeatLifeDelta::net_delta` previously cast `u32` damage/lifelink totals directly via `as i32`, flipping totals above `i32::MAX` negative (causing lethal damage to appear to heal and inverting `lethal_by_life`). Both now widen to `i64` with clamping to `[i32::MIN, i32::MAX]`.
   - Switched step damage, split, lifelink, player, commander, and planeswalker damage accumulators to `saturating_add`.
2. **Overflow and sign-flip hazards in `auto_block_optimal`** (`controller.rs`):
   - Replaced unchecked `prior_commander_damage + potential_damage` with `saturating_add`.
   - Widened `unblocked_player_damage` and `dmg_prevented` to `i64` with saturating accumulation/subtraction so Double Strike `i32::MAX` attackers cannot wrap negative and skip lethal blocking.
   - Widened menace pair combined power check to `i64` and switched `mana_value` / `absorbed` sums to `saturating_add`.
3. **Slash-curve target count cap** (`kinetic_combat_juice.rs`, `lib.rs`):
   - Added and re-exported `MAX_JUICE_TARGETS` (`64`), capping `build_combat_juice_plan`'s emitted `slash_curves`.
4. **Saturating arrow lane counters and `envelope()` NaN guard** (`arrows.rs`, `bevy_plugin.rs`):
   - Switched `lane` increments in `build_combat_arrows` to `saturating_add`.
   - Guarded `CombatLungeRig::envelope` against non-finite `progress` before clamping.
5. **Verified clean**:
   - `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe` in `src/`, reuses `ef_core::digest::fnv1a_64`, and both zero-escape `#[cfg(kani)]` harnesses in `combat_damage_and_trample_bounds.rs` and both in `kinetic_combat_juice.rs` remain intact.

## Verification

Added `crates/ef-combat-choreography-ux/tests/g140_combat_choreography_ux_audit_tests.rs` (3 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-combat-choreography-ux -- --check`
- `cargo clippy -j 2 -p ef-combat-choreography-ux --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-combat-choreography-ux --lib --test g140_combat_choreography_ux_audit_tests --test g140_combat_choreography_ux_qa_tests --test combat_damage_and_trample_bounds_tests --test kinetic_combat_juice_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
