# G140 MTG Mechanics Escape Dedup Fix

## Root Cause
In `crates/ef-mtg-mechanics/src/alt_costs.rs`, `cast_with_escape` previously
filtered out the escaping spell's own `object_id` from `graveyard_cards` without
deduplicating other repeated `ObjectId` entries. A caller passing duplicate IDs
(for example `[ObjectId(10), ObjectId(10)]` with `exile_count: 2`) could
satisfy an Escape exile cost (CR 702.138) using the same card object twice.

## Fix
- Added deterministic first-seen deduplication in `cast_with_escape` using
  `std::collections::BTreeSet<ObjectId>`:
  `id != object_id && seen.insert(id)`.
- Unique non-self graveyard card ordering and valid Escape semantics are
  preserved identically.
- When fewer than `exile_count` unique non-self cards remain,
  `cast_with_escape` fails closed with
  `MechanicError::InsufficientGraveyardCards { required, available }` without
  mutating the caller's `ManaPool`.

## Verification
- Extended `crates/ef-mtg-mechanics/tests/g140_mtg_mechanics_qa_tests.rs` to
  verify:
  1. `[ObjectId(10), ObjectId(10), ObjectId(5)]` with `exile_count: 2` fails
     with `InsufficientGraveyardCards { required: 2, available: 1 }` and
     leaves `ManaPool` untouched.
  2. `[ObjectId(10), ObjectId(10), ObjectId(5), ObjectId(11)]` with
     `exile_count: 2` succeeds and exiles `[ObjectId(10), ObjectId(11)]` in
     first-seen order.
- Updated `docs/game/G140_MTG_MECHANICS_QA.md` to mark the finding resolved.
