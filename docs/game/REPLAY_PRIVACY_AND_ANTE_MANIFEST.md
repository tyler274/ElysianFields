# Replay Privacy Scrub, Spoiler Commentary & Ante Audit Manifest

## Overview

`crates/ef-replay-theater-format/src/commander_privacy_and_ante_audit.rs`
adds pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean replay
privacy scrubbing, confusable-safe commentary spoiler scrubbing, and Ante
integrity manifest generation reusing `ef_mtg_corpus::fnv1a_64`
(`ef_core::digest`).

## Subsystems

1. **Spoiler Commentary Scrub (`scrub_commentary_spoiler_text`, `scrub_commentary_markers`)**
   - Uses `REPLAY_SPOILER_BOOK_5A_INDEX = 5` (Books 1..4B = `0..=4` blocked;
     Book 5A+ = `>= 5` unlocked).
   - Pure-ASCII `\u{...}` confusable folding handles fullwidth Latin,
     Cyrillic/Greek homoglyphs, Latin diacritics, zero-width formatters,
     combining marks, separators, and leetspeak.
   - Modular seam aligned with `ef_core::spoiler_norm` so it can delegate
     directly once merged without changing public APIs.
2. **Hidden-Zone & Private-Decklist Scrubbing (`scrub_replay_seat_privacy`)**
   - Whenever `decklists_visible == false`, `visible_decklist_cards`,
     `visible_hand_cards`, and `visible_library_order` are strictly empty,
     leaving only opaque counts plus public commanders and graveyard.
3. **Ante & Permanent Learned-Design Integrity Manifest (`build_ante_integrity_manifest`)**
   - Records optional raid-satchel material losses while strictly guaranteeing
     `starters_lost == 0` and `designs_lost == 0` (counting any illegal
     attempted removals under `blocked_illegal_attempts`).
   - Emits deterministic 16-hex FNV-1a `manifest_digest_hex`.

## Formal Kani Harnesses (`REPLAY_PRIVACY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_private_decklist_never_emitted_when_hidden`
   - Verifies that `compute_scrubbed_exposure_counts(false, ...)` always
     returns `(0, 0, 0)`.
2. `proof_ante_manifest_starters_and_designs_never_lost`
   - Verifies that `enforce_zero_starter_and_design_loss` always yields
     `starters_lost == 0` and `designs_lost == 0`.

## Verification

Offline verification covers:

- `cargo fmt -p ef-replay-theater-format -- --check`
- `cargo clippy --offline -j 2 -p ef-replay-theater-format --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-replay-theater-format`
- `cargo test --offline -j 2 -p ef-replay-theater-format -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
