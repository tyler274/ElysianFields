# Spectator Anti-Ghosting Delay Buffer and FoW Hidden-Info Strip

Pure-integer, zero-Bevy default module in
`crates/ef-live-match-spectator-hud/src/delay_buffer_and_fow_projection.rs`.

## Guarantees

1. **Anti-ghosting delay ring (`AntiGhostDelayRing`)**:
   - Reuses `MAX_DELAY_TICKS`; caps ring capacity at `2_048`.
   - Enforces strictly monotonic frame ticks and bounded deterministic eviction.
   - Strictly blocks public reads of any frame newer than `now_tick - delay_ticks`
     or from the future (`WithheldByDelay`).
2. **Fail-closed FoW hidden-info strip (`project_frame_stripped`)**:
   - Reuses `BroadcastAccessMode`, `DecklistRedactionMode`, and `ef_core::digest::fnv1a_64`.
   - Strips private hands, face-down cards, and library order for public spectators.
   - Honors `decklists_visible == false` fail-closed even for caster mode.
   - Never exposes library order under any mode.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_anti_ghost_blocks_frames_newer_than_cutoff`
   - `prove_spectator_hidden_info_stripped_fail_closed`
