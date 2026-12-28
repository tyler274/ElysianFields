# Commander Spectator Fog-of-War, Delay Buffer & Win-Prob Ticker

Module: `crates/ef-live-match-spectator-hud/src/commander_fow_and_ticker.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. 4-Seat Privacy-Safe Delay Buffer

`CommanderSpectatorDelayBuffer` enforces anti-snipe tick withholding (`0..=MAX_DELAY_TICKS = 600`) and strict fog-of-war redaction via `should_expose_zone(zone, frame_age_ticks, delay_ticks, decklists_visible, replay_unlocked)`:

- While `replay_unlocked == false` and `frame_age_ticks < delay_ticks`, **no** zone or frame is exposed early.
- While `replay_unlocked == false` and `decklists_visible == false`, all hidden zones (`Hand`, `LibraryOrder`, `FaceDownPermanent`, `PrivateDecklist`) are strictly cleared in projected frames (only opaque counts remain).
- Public zones (`Battlefield`, `Graveyard`, `Exile`, `CommandZone`, `Stack`) project once the delay threshold clears.
- Post-match replay (`replay_unlocked == true`) unlocks all buffered frames and zones.

## 2. Win-Probability Sparkline & Key-Play Bookmarks

- `normalize_4seat_win_prob_bps` uses pure-integer Hamilton largest-remainder apportionment guaranteeing sum `<= 10_000` BPS always (and exactly `10_000` whenever any weight is non-zero).
- `visible_sparkline` and `visible_bookmarks` withhold all points/events newer than `public_cutoff_tick()`.
- `biggest_visible_swing` reports the largest delayed absolute single-seat win-probability swing.

## 3. Spoiler-Safe Narrator Ticker Hook

- `scrub_spoiler_text` strips non-ASCII / control characters, caps lines at `MAX_TICKER_LEN` (`160` bytes), and blocks gated future-arc aliases (including separator-stripped obfuscations) before Book 5A (`spoiler_book_index < 6`).
- `build_spoiler_safe_ticker_line` formats pure-ASCII commentary lines (`[T<turn>] <actor>: <headline> (<delta> bps)`).

## 4. Deterministic Digest

`CommanderSpectatorDelayBuffer::digest_fnv1a64` and `ProjectedCommanderFrame::digest_fnv1a64` reuse `crate::fnv1a_64` (`ef_core::digest::fnv1a_64`).

## 5. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `commander_fow_and_ticker.rs` (no assumption escapes):

1. `kani_hidden_zone_redaction_never_leaks_below_delay`: proves `should_expose_zone` never exposes any zone when `frame_age_ticks < delay_ticks`, and never exposes hidden zones when `decklists_visible == false` (with `replay_unlocked == false`).
2. `kani_four_seat_win_prob_sum_bounded`: proves `normalize_4seat_win_prob_bps` always sums to `<= 10_000` BPS and equals `10_000` whenever any seat weight is non-zero.
