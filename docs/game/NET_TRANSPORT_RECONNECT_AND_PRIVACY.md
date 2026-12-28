# 4-Player Commander Reconnect Sync, Privacy Redaction & Sequence Guard

## Overview

`crates/ef-net-transport/src/commander_reconnect_privacy.rs` adds pure-integer,
`#![forbid(unsafe_code)]`, `wasm32`-clean 4-seat Commander reconnect catch-up
snapshots, strict per-seat packet privacy redaction, and an anti-tamper 64-bit
sliding replay-window validator reusing `ef_mtg_politics::compute_ledger_digest_64`
(`ef_core::digest::fnv1a_64`).

## Subsystems

1. **Monotonic Sequence & Replay-Window Validator (`SeqReplayValidator`)**
   - Rejects reserved sequence `0` (`ZeroSequence`).
   - Tracks a 64-packet sliding bitmap behind `highest_seq`, rejecting stale
     packets (`TooOldStale`) and duplicates (`AlreadySeenReplay`).
2. **Per-Seat Packet Privacy Redaction (`redact_seat_for_reconnect`)**
   - Non-owners and spectators receive strictly empty `visible_hand_cards`,
     `visible_library_order`, `visible_face_down`, and `visible_decklist`
     whenever `decklists_visible == false` (retaining opaque counts and public
     commanders/battlefield/graveyard).
   - Owners receive own hand, face-down identities, and decklist, never raw
     library order.
3. **4-Seat Reconnect Bundle (`build_4seat_reconnect_bundle`)**
   - Validates sequence freshness before emitting all four redacted seat
     snapshots plus a deterministic 16-hex FNV-1a digest.

## Formal Kani Harnesses (`NET_RECONNECT_PRIVACY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_stale_or_replayed_seq_always_rejected`
   - Verifies that `validate_replay_window_seq` rejects zero, stale, and
     already-seen sequence numbers across all `u64` inputs.
2. `proof_hidden_zones_empty_when_non_owner_and_decklists_hidden`
   - Verifies that `compute_reconnect_hidden_counts` returns strictly `0` for
     all four hidden zones whenever `recipient != Some(owner)` and
     `decklists_visible == false`.

## Verification

Offline verification covers:

- `cargo fmt -p ef-net-transport -- --check`
- `cargo clippy --offline -j 2 -p ef-net-transport --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-net-transport`
- `cargo test --offline -j 2 -p ef-net-transport -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
