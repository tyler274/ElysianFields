# Extraction Raid & Loot Loop (`ef-roguelike-run-engine`)

Module: `crates/ef-roguelike-run-engine/src/extraction_raid_and_loot_loop.rs`
Tests: `crates/ef-roguelike-run-engine/tests/extraction_raid_and_loot_loop_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean extraction
raid state machine reusing `ef_match_controller::fnv1a_64` for deterministic
ledger digests (zero new local hash helpers).

## State Machine

- Valid transitions: `Infil -> Battle -> Loot -> Extracted`, multi-encounter
  `Loot -> Battle`, and `Infil | Battle | Loot -> Eliminated`.
- `Extracted` and `Eliminated` are strictly terminal.

## Conservation & Asset Immunity

- **At-risk raid satchel** (`<= MAX_RAID_LOOT_SLOTS = 24` slots,
  `<= MAX_STACK_PER_LOOT_SLOT = 9_999` per slot):
  - `Extracted`: transfers all satchel loot into `banked_stash` (`forfeited == 0`).
  - `Eliminated`: forfeits only satchel loot (`transferred == 0`).
- **100% immune under ALL outcomes**:
  - `learned_gemcad_designs` (append-only `BTreeSet<u32>`)
  - `banked_stash` (`BTreeMap<u32, u64>`)
  - `starter_deck_ids` (`BTreeSet<u32>`)

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`EXTRACTION_RAID_KANI_HARNESS_COUNT == 2`):

1. `verify_raid_conservation_and_immutable_protection`
2. `verify_raid_state_machine_and_slot_cap`
