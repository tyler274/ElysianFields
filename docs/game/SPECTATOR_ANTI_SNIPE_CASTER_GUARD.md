# Spectator Anti-Snipe Delay & Caster Redaction Guard

Pure-integer, zero-Bevy default, offline-only broadcast guard added to
`crates/ef-spectator-broadcast-ui/src/anti_snipe_and_caster_guard.rs`.

## Guarantees

1. **Anti-snipe delay ring buffer (`AntiSnipeDelayRing`)**:
   - Enforces `capacity` in `1..=4_096` and `required_delay_ticks <= 1_000_000`.
   - Requires strictly monotonic `frame.tick` values on push.
   - Evicts oldest frames deterministically at capacity and never stores library
     order or face-down exile card names.
   - `is_frame_delay_cleared`, `peek_latest_cleared`, and `pop_oldest_cleared`
     strictly withhold any frame with age `< required_delay_ticks` or from the
     future (`current_tick < frame_tick`).
2. **Closed-decklist & private-hand caster redaction (`project_caster_frame_redacted`)**:
   - Reuses `ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask}`
     with `is_owner = false` (zero duplicate visibility enums).
   - Reuses `SpectatorOverlayMode` to restrict hand reveals exclusively to
     delay-cleared `CasterHandRevealDelayed` frames.
3. **Pure-integer BPS bounds (`compute_top_deck_odds_bps`, `clamp_bps`, `validate_win_prob_bps_distribution`)**:
   - Zero floats, zero panics on empty libraries, clamped strictly to `0..=10_000`.
4. **Formal Kani harnesses (`#[cfg(kani)]`, zero assumption-escape primitives)**:
   - `prove_anti_snipe_blocks_immature_frames`
   - `prove_top_deck_odds_and_bps_bounded`
