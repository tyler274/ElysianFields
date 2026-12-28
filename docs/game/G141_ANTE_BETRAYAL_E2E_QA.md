# G141 Ante & Betrayal E2E QA (`ef-pvpve-raccoon-mode`)

## Scope

End-to-end QA covering roster/guard validation, boss shield absorption,
betrayal warning-window blocking, double-betrayal cooldowns, bounty escrow
conservation, `chaos_flip` FFA escalation, traitor escape thresholds,
secret-agenda redaction, backstab bonus damage, and replay-digest determinism
in `crates/ef-pvpve-raccoon-mode` (zero runtime or `Cargo.toml` / `Cargo.lock`
edits).

## Verified Scenarios (`tests/g141_ante_betrayal_e2e_qa.rs`)

1. **`invalid_roster_and_guard_configs_fail_closed`**:
   - Rejects 1-player and 5-player rosters (`RaidError::InvalidPlayerCount`),
     duplicate seats (`RaidError::DuplicateSeat`), `base_heist_pct` outside
     `1..=90`, and `bounty_escrow_pct > 80` (`RaidError::InvalidGuardConfig`).

2. **`coop_pvp_disabled_self_target_rejected_and_boss_shield_absorbs_first`**:
   - Rejects `attack_player` in co-op (`PvpDisabledInCoop`, checked ahead of
     `SelfTargetNotAllowed`, which is verified after FFA escalation).
   - Confirms `with_boss_shield(50)` absorbs incoming damage before boss HP
     decreases, while preserving loot conservation.

3. **`double_betrayal_cooldown_bounty_escrow_and_chaos_flip_ffa_conserve_loot`**:
   - Confirms pending betrayal warning blocks `advance_turn` / `attack_boss`
     (`BetrayalWindowPending`) and rejects instigator responses
     (`NotInResponseQueue`).
   - Verifies bounty escrow creation (`total_bounty_fragments() > 0`),
     same-turn second betrayal blocking (`DoubleBetrayalCooldown`), non-traitor
     `chaos_flip` rejection (`ChaosFlipNotAllowed`), traitor escalation to
     `AllianceState::AllAgainstAll`, eliminated-seat action blocking
     (`SeatEliminated`), and exact fragment/unique-curio conservation across
     every transition.

4. **`traitor_escape_denied_below_threshold_and_succeeds_at_threshold`**:
   - Denies extraction below `escape_fragment_threshold` (`EscapeNotAllowed`).
   - Grants `ArchTraitorHeistVictory { reason: ExtractedWithLoot }` above
     threshold, verifies `BACKSTAB_BONUS_DAMAGE` on traitor-to-loyalist damage,
     blocks post-finish actions (`SessionFinished`), and preserves conservation.

5. **`secret_agendas_stay_redacted_and_replay_digests_are_deterministic`**:
   - Verifies `player_view` redacts rival agendas and `spectator_view` redacts
     all agendas before betrayal/finish.
   - Confirms two identical runs emit identical `replay_digest()` strings.
   - Verifies `ExtractionPoolState` rejects over-drawing and starter-deck
     forfeiture (`StarterDeckProtected`).

## Observations

- No blocking bugs were discovered during E2E QA expansion.
- Non-blocking note: `src/session.rs` already enforces all tested guards and
  conservation checks cleanly across both 1vN Arch-Traitor and FFA modes.
