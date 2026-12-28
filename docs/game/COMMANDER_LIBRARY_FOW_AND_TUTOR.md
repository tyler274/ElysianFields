# Commander Library Scry/Surveil/Brainstorm, Tutor Chips & Fog-of-War

Module: `crates/ef-library-scry-tutor-ux/src/commander_library_fow_and_tutor.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer, and strictly ASCII. Zero new crate dependencies added.

## 1. Partition & Reorder Queue

`LibraryPartitionQueue` manages `Scry`, `Surveil`, and `Brainstorm` operations over `(Top, Bottom, Graveyard)` buckets:
- `Scry`: permits `Top` and `Bottom` only.
- `Surveil`: permits `Top` and `Graveyard` only.
- `Brainstorm`: permits `Top` (put-back, enforcing exact `required_top_count`) and `Bottom` (kept in hand).
- `reorder_in_zone` reorders entries deterministically inside a bucket while `conserves_multiset()` checks sorted multiset equality before commit.

## 2. Commander Tutor Quick-Search Chips

`search_commander_tutor(entries, chips)` filters library entries by text query, `CardType`, `min_cmc`/`max_cmc`, strict 5-bit WUBRG color-identity subset mask, and Lapidary gem metadata (`gem_socketed_only`, `intaglio_only`, `min_cut_tier_rank`), returning deterministically sorted IDs and an FNV-1a 64-bit hex digest.

## 3. Hidden-Library Fog-of-War Redaction

`project_library_for_viewer` enforces `can_view_library_order(owner_seat, viewer_seat, decklists_visible)`:
- When `decklists_visible == false`, any opponent or spectator (`viewer_seat != Some(owner_seat)`) receives empty `visible_library_ids` and `visible_decklist_ids` alongside opaque `library_count` and `decklist_count`.
- Only the owning seat (or any viewer when `decklists_visible == true`) receives the full IDs.

## 4. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `commander_library_fow_and_tutor.rs` (no assumption escapes):

1. `kani_partition_card_count_conservation`: proves partitioning arbitrary items across `(Top, Bottom, Graveyard)` strictly conserves total card count.
2. `kani_opponent_fow_never_reveals_library_ids`: proves `can_view_library_order` strictly returns `false` for non-owners and spectators whenever `decklists_visible == false`.
