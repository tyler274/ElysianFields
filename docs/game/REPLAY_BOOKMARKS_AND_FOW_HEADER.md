# Replay Bookmarks, FoW Decklist Redaction & Ante Integrity Header

Module: `crates/ef-replay-match-theater/src/commander_bookmarks_and_fow.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and 100% pure ASCII using `\u{...}` escapes. Zero new crate dependencies added.

## 1. Fog-of-War Perspective & Decklist Redaction

- `should_expose_replay_hidden_zone(owner, viewer)`: restricts `hand_cards`, `library_order`, and `face_down_cards` strictly to `viewer == Some(owner)`.
- `should_expose_replay_decklist(owner, viewer, decklists_visible)`: strips `private_decklist` whenever `viewer != Some(owner)` and `decklists_visible == false` (retaining opaque counts only).

## 2. Ante Outcome & Permanent Design Integrity Header

`build_replay_ante_integrity_header` guarantees `starters_lost == 0`, `designs_lost == 0`, and `integrity_verified == true`, counting any attempted illegal removals inside `blocked_illegal_attempts`.

## 3. Book 5A Spoiler-Safe Bookmarks & Deterministic Digest

`scrub_replay_bookmark_label` sanitizes labels to pure printable ASCII and blocks gated aliases (including Cyrillic, Greek, fullwidth, math alphanumeric, enclosed, small-caps, zero-width, combining marks, leetspeak, and bidi RLO-reversed text) strictly before Book 5A (`book_index < REPLAY_BOOK_5A_INDEX = 5`). Bundles seal `digest_fnv1a64` using the crate's existing `ef_commander_live_session::fnv1a_64` (zero new `fn fnv1a_*` helpers).

## 4. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `commander_bookmarks_and_fow.rs` (no assumption escapes):

1. `kani_private_decklist_never_exposed_when_hidden`: proves private decklists and hidden zones never leak to non-owners or spectators when `decklists_visible == false`.
2. `kani_ante_header_guarantees_zero_starter_and_design_loss`: proves `starters_lost == 0`, `designs_lost == 0`, and `integrity_verified == true` unconditionally.
