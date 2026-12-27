# Lobby Ante Consensus Handshake, Banlist Hash Gate & Visibility Lock

## Overview

`crates/ef-commander-lobby/src/ante_consensus_handshake.rs` implements a
pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean 4-seat
Commander pre-game readiness gate reusing `ef_mtg_deckbuilder::DecklistVisibility`
and `ef_match_controller::fnv1a_64` (`ef_core::digest`).

## Core Invariants

1. **Unanimous Ante Opt-In (`MissingAnteConsent`)**
   - Whenever `policy.ante_enabled == true`, every one of the 4 seats must
     attest `ante_opt_in == true` before launch is cleared.
2. **Exact Rule-0 Banlist Hash Gate (`BanlistHashMismatch`)**
   - Every seat must present `banlist_hash == policy.expected_banlist_hash`.
3. **Locked `DecklistVisibility` Policy (`VisibilityPolicyMismatch`)**
   - All four seats must agree on the locked `DecklistVisibility`.
   - `can_inspect_lobby_decklist(Closed, is_host_validator, is_owner)` permits
     ONLY the host server validator and owning seat to inspect unrevealed lists.
4. **Starter-Deck Protection Confirmation (`StarterProtectionUnconfirmed`)**
   - Every seat must confirm starter decks and permanent learned designs remain
     protected prior to launch.
5. **Deterministic Digest**
   - Emits a 16-hex FNV-1a `handshake_digest_hex` reusing
     `ef_match_controller::fnv1a_64` (zero new `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`ANTE_HANDSHAKE_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_ante_match_requires_unanimous_opt_in`
   - Verifies match launch with `ante_enabled == true` succeeds only when all
     four seats opted in.
2. `proof_banlist_hash_mismatch_blocks_match_start`
   - Verifies match launch succeeds only when all four seats match
     `expected_banlist_hash`.

## Verification

Offline verification covers:

- `cargo fmt -p ef-commander-lobby -- --check`
- `cargo clippy --offline -j 2 -p ef-commander-lobby --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-commander-lobby`
- `cargo test --offline -j 2 -p ef-commander-lobby -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
