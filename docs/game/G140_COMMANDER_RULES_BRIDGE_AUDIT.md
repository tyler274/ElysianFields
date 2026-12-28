# G140 Audit Report: `ef-commander-rules-bridge`

## Scope
- Crate: `crates/ef-commander-rules-bridge`
- Base commit: `7d43aa93`
- Files modified:
  - `crates/ef-commander-rules-bridge/src/mana.rs`
  - `crates/ef-commander-rules-bridge/src/combat.rs`
  - `crates/ef-commander-rules-bridge/src/bridge.rs`
  - `crates/ef-commander-rules-bridge/src/lib.rs`
  - `crates/ef-commander-rules-bridge/tests/g140_commander_rules_bridge_audit_tests.rs`
  - `docs/game/G140_COMMANDER_RULES_BRIDGE_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/rules_action_and_priority_bounds.rs`, `src/stack.rs`.

## Findings & Fixes

### 1. Backtracking solver branch budget passed by value (`src/mana.rs`)
- **Severity**: High (DoS / exponential hang)
- `solve_flexible` passed `branch_count: u32` by value, capping only recursion depth instead of total explored states. A spell with many hybrid/Phyrexian/twobrid symbols could trigger exponential search.
- **Fix**: Exported `MAX_FLEX_SOLVER_BRANCHES = 10_000` (re-exported at crate root), passed `branch_count: &mut u32`, and switched convoke/life counters to `saturating_add` and `u32::try_from(...).unwrap_or(u32::MAX)`.

### 2. `ward_cost()` returned minimum tax instead of maximum (`src/combat.rs`)
- **Severity**: Medium (logic bug)
- `CreatureCombatSnapshot::ward_cost` used `BTreeSet::iter().find_map(...)`, which yields the lowest `Ward(n)` because `BTreeSet` iterates ascending.
- **Fix**: Replaced with `.filter_map(...).max()` so the highest Ward tax is returned as documented.

### 3. Duplicate `BlockerOrder.attacker` bypassed Menace/blocker validation (`src/combat.rs`)
- **Severity**: High (rules integrity)
- `validate_blocker_orders` did not reject duplicate `order.attacker` entries, allowing later entries to overwrite earlier ones in `resolve_multi_blocker_combat`'s `BTreeMap`.
- **Fix**: Added `seen_attackers` check returning `CombatRuleError::DuplicateAttacker`.

### 4. Unchecked `u32` damage/life accumulation in combat resolution (`src/combat.rs`)
- **Severity**: Medium (overflow panic)
- `creature_damage_totals`, `player_life_lost`, and `player_life_gained` used unchecked `+=`.
- **Fix**: Switched all three to `saturating_add`.

### 5. Missing active-player & activation-time hexproof guards (`src/bridge.rs`)
- **Severity**: Medium (authorization / rules integrity)
- `activate_ability`, `activate_planeswalker_loyalty`, `equip`, and `execute_combat` did not verify `PlayerStatus::Active`, and `activate_ability` did not reject opponent-controlled hexproof targets before paying costs or tapping.
- **Fix**: Extracted `ensure_active_player` and `validate_targets_hexproof` helpers and enforced them consistently before state mutation.

### 6. Attachment bonus leak & unbounded politics chat log (`src/bridge.rs`)
- **Severity**: Low-Medium (resource bounds)
- `move_permanent_to_zone` removed departed attachments from `self.attachments` but left stale entries in `self.attachment_bonuses`.
- `post_chat` appended without bound.
- **Fix**: Removed `self.attachment_bonuses` entry on zone departure; exported `MAX_CHAT_LOG_ENTRIES = 1_024` (re-exported at crate root) and evicted oldest entries when full.

### 7. Non-ASCII en-dashes in `crates/` comments (`src/combat.rs`, `src/bridge.rs`)
- **Severity**: Clean-room hygiene
- Replaced 4 literal `U+2013` en-dashes with ASCII `-`.

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- `src/rules_action_and_priority_bounds.rs`: pure-integer, `wasm32`-clean, 2 intact zero-escape `#[cfg(kani)]` harnesses (`RULES_BRIDGE_BOUNDS_KANI_HARNESS_COUNT = 2`), zero Kani assumption calls.
- `src/stack.rs`: clean LIFO APNAP ordering, `saturating_add` ID allocation, and player-scoped CR 800.4a removal; no panics or hidden-info leaks.
- Hidden-info boundary: `ef-commander-rules-bridge` is the authoritative server-side rules engine and does not emit redacted client projections (handled by `ef-commander-lobby`).
- Zero floats (`f32`/`f64`), zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-commander-rules-bridge -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-commander-rules-bridge --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-commander-rules-bridge --lib --test g140_commander_rules_bridge_audit_tests --test g140_commander_rules_bridge_qa_tests --test rules_action_and_priority_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
