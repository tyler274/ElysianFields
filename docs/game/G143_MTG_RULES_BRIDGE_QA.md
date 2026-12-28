# G143.6: Core MTG Rules & Commander Rules Bridge QA

## Scope

Zero `Cargo.toml` or `Cargo.lock` edits; targeted QA regression coverage across:

1. **`crates/ef-mtg-rules`** (`tests/g143_mtg_rules_edge_qa.rs`):
   - CR 903.8 Commander tax accumulation and `u32::MAX` saturation guards.
   - CR 903.10a per-`(PlayerId, ObjectId)` 21-damage lethality checks, overflow saturation, and deterministic JSON round-trip.
   - Partner and `MultiSlot` (Choose a Background style) color-identity union validation, off-color rejection, and incompatible pairing rejection.
   - Hybrid/Phyrexian/`X` mana value (`X = 0` off-stack), `ManaPool` saturation, atomic shortfall rollback, and `TokenStackLedger` overflow guarding.

2. **`crates/ef-commander-rules-bridge`** (`tests/g143_commander_bridge_qa.rs`):
   - Combined `{X}`, hybrid, twobrid (`{2/R}`), Phyrexian (`{B/P}`), commander tax, and generic reduction solver under `PreferMana` vs `PreferLife`.
   - Exact 2-life Phyrexian payment legality (CR 119.4 / 119.8) and atomic rollback on 1-life shortfall.
   - `u32::MAX` overflow guards (`ManaSolverError::Overflow`), convoke colored/generic ordering, twobrid colored-mana savings, priority pass bounds, and deterministic `showcase_rules_bridge()` parity.

## Bugs Uncovered

- None. Minor doc-comment note: `PhyrexianPolicy::PreferLife` doc comment in `crates/ef-commander-rules-bridge/src/mana.rs` states `life > 2`, while the implementation allows `life_available >= 2` (consistent with CR 119.4 / 119.8).

## Verification Summary

- `cargo fmt -p ef-mtg-rules -p ef-commander-rules-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-rules -p ef-commander-rules-bridge --all-targets -- -D warnings`: PASS (0 warnings, 0.81s)
- `cargo test -j 2 --offline --locked -p ef-mtg-rules -p ef-commander-rules-bridge --lib --tests`: PASS (`94/94`: `ef-commander-rules-bridge` `49/49`, `ef-mtg-rules` `45/45`)
- `python3 scripts/check_wall.py`: PASS (`3712 file(s) scanned, 0 violations`)
