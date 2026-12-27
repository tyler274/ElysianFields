# 4-Seat Commander Broadcast Overlay, FoW Delay & Ante Escrow Badge

## Overview

`crates/ef-spectator-broadcast-ui/src/commander_broadcast_overlay.rs` adds a
pure-integer, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean
4-seat Commander broadcast overlay supporting fog-of-war delay redaction,
bounded win-probability BPS charts, Ante escrow protection badges, and
pure-ASCII spoiler-safe ticker lines.

## Core Guarantees

1. **Fog-of-War Delay Redaction (`build_commander_broadcast_overlay`)**
   - Suppresses delayed caster hands until `frame_age_ticks >= delay_ticks`.
   - Strictly zeroes `visible_decklist_cards` whenever
     `decklists_visible == false` (retaining opaque counts only).
2. **4-Seat Win-Probability Chart (`normalize_four_seat_chart_bps`)**
   - Pure-integer Hamilton apportionment guaranteeing
     `sum(chart_bps) <= 10_000` (and exactly `10_000` whenever any weight > 0).
3. **Ante Escrow Protection Badge (`build_ante_escrow_badge`)**
   - Unconditionally enforces `starter_decks_protected = true`,
     `learned_designs_protected = true`, `starters_at_risk = 0`, and
     `designs_at_risk = 0`.
4. **Pure-ASCII Spoiler-Safe Ticker (`scrub_overlay_ticker_ascii`)**
   - Confusable-folds fullwidth, Cyrillic/Greek, zero-width, combining, and
     bidi controls (`U+202E`/`U+2067`) prior to Book 5A (`book_index < 5`),
     emitting capped pure ASCII (`<= 160` bytes).
5. **Deterministic Digest**
   - Computes a 16-hex deterministic checksum (`overlay_digest_hex`) without
     adding any `fn fnv1a_*` duplicate helper.

## Formal Kani Harnesses (`BROADCAST_OVERLAY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_private_decklist_never_exposed_when_hidden`
   - Verifies `overlay_exposed_decklist_len(false, ...)` always returns `0`.
2. `proof_four_seat_win_prob_chart_sum_bounded`
   - Verifies `sum(normalize_four_seat_chart_bps([w0, w1, w2, w3])) <= 10_000`
     across all `u32` weight tuples.

## Verification

Offline verification covers:

- `cargo fmt -p ef-spectator-broadcast-ui -- --check`
- `cargo clippy --offline -j 2 -p ef-spectator-broadcast-ui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-spectator-broadcast-ui`
- `cargo test --offline -j 2 -p ef-spectator-broadcast-ui -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
