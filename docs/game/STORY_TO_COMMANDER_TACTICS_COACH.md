# Story-to-Commander Tactics Coach & Gem Advice

Module: `crates/ef-tutorial-campaign-coach/src/story_to_commander_tactics.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and 100% pure ASCII using `\u{...}` escapes. Zero new crate dependencies added.

## 1. Five Coaching Pillars

`generate_commander_tactics_report(ctx)` ranks five prioritized, pure-ASCII coaching tips bridging HSR Story encounters into Commander mastery:

1. `AutoPassTiming`: keep auto-pass armed on empty steps while preserving phase stops.
2. `StackInterruptHold`: reserve interaction pips (`UU`, `BW`, `1R`) when stack depth or open mana rises.
3. `LapidaryGemAndIntaglio`: highlight unslotted sockets and Reverse Pavilion / Essex Crystal upgrade paths while reiterating `CompetitiveStrict` zero power delta.
4. `AnteStarterDeckSafety`: reinforce that Starter Vault decks and permanent learned gem designs are unloseable.
5. `Rule0DecklistPrivacy`: verify decklist visibility and custom banlist hash parity before queueing.

All priority scores are strictly clamped to `0..=MAX_HINT_PRIORITY_BPS` (`10_000`). Reports seal `digest_fnv1a64` using the crate's existing `ef_playable_shell::fnv1a_64_digest`.

## 2. Book 5A Spoiler-Safe Notes

Narrative notes are sanitized to pure printable ASCII and checked against gated future-arc aliases (including Cyrillic `\u{0456}`, fullwidth `\u{FF4E}`, zero-width `\u{200B}`, combining diacritics `\u{0301}`, separators, and leetspeak) strictly before Book 5A (`book_index < STORY_BOOK_5A_INDEX = 5`).

## 3. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `story_to_commander_tactics.rs` (no assumption escapes):

1. `kani_book_index_safety_and_gate`: proves `clamp_story_book_index` keeps values in `0..=MAX_STORY_BOOK_INDEX` and matches `< STORY_BOOK_5A_INDEX`.
2. `kani_hint_priority_bps_always_bounded`: proves `compute_hint_priority_bps` is always `<= MAX_HINT_PRIORITY_BPS` (`10_000`).
