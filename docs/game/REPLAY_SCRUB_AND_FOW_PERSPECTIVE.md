# Replay Scrubbing, Fog-of-War Perspective, and Auto-Bookmarks

Pure-integer, zero-Bevy default module in
`crates/ef-replay-match-theater/src/replay_scrub_and_fow_perspective.rs`.

## Guarantees

1. **Bounded frame scrubbing (`BoundedScrubCursor`)**:
   - Reuses `clamp_scrub_index` and `resolve_seek_index` for `0..frame_count`
     seeking, stepping, and overflow-safe clamping.
2. **Strict Fog-of-War perspective switching (`project_frame_fow`)**:
   - Reuses `PerspectiveMode` (`Seat(u8)`, `SpectatorPublic`, `Omniscient`).
   - `Seat(viewer)` reveals ONLY `viewer`'s hand and public zones.
   - `SpectatorPublic` hides all hands.
   - `Omniscient` fails closed (`OmniscientDisallowedWhileLive`) unless
     `match_finalized == true`.
   - Reuses `ef_commander_live_session::fnv1a_64` for deterministic digests.
3. **Automatic highlight bookmarks (`collect_auto_bookmarks`)**:
   - `TokenWipe >= 10`
   - `DeepStack >= 6`
   - `LethalCommanderDamage >= 21`
   - `GameWin` (`game_won_by_seat.is_some()`)
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_scrub_bounds_and_omniscient_live_blocked`
   - `prove_auto_bookmark_thresholds_exact`
