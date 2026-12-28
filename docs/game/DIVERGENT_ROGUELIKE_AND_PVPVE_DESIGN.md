# Divergent Universe Roguelike Equations & Trash-Raccoon PvPvE Design

Concise game design specification for `ef-divergent-roguelike-session` and
`ef-pvpve-raccoon-mode`. All mechanics are pure ASCII, `#![forbid(unsafe_code)]`,
integer-only (zero floating-point drift), `serde`-serializable, and
`wasm32-unknown-unknown`-clean.

---

## 1. Twelve Signature Divergent Universe Equations

Each Divergent Equation requires a **Primary Path (3 blessings)** and a
**Secondary Path (2 blessings)** inside a player's draft pool (9 supported Paths:
Preservation, Destruction, Hunt, Erudition, Harmony, Nihility, Abundance, Elation,
and Remembrance). Once both thresholds are met, the Equation activates
automatically alongside Path Resonances (Tier 1 at 3 blessings, Tier 2 at 6).

In the equation taxonomy below, **Elation/Prophecy** pairs chaotic follow-up
bounties with probabilistic burst triggers (`eq_prophecy_of_ashes`,
`eq_jesters_blitz`, `eq_harmonious_dreamscape`).

| # | Equation ID | Display Name | Cost (Primary + Secondary) | Trigger | Scaling (`DuelModifier`: DMG / SHD / DRW / HEL / FRG% / EHP%) | Counterplay |
| - | --- | --- | --- | --- | --- | --- |
| 1 | `eq_molten_knights_bastion` | Molten Knight's Bastion | 3 Destruction + 2 Preservation | Start of encounter or whenever player holds active shield | `+12 / +10 / +1 / +3 / +10% / -8%` (shield converts to blast damage) | Boss shield-strip or high single-hit bleed drains armor buffer before HP |
| 2 | `eq_starlight_executioner` | Starlight Executioner | 3 Hunt + 2 Erudition | First targeted strike each turn against a single foe | `+14 / +2 / +5 / +0 / +10% / -10%` (precision burst + velocity draw) | Multi-target pressure, taunt redirect, or low-HP threshold shields |
| 3 | `eq_harmonious_dreamscape` | Harmonious Dreamscape | 3 Harmony + 2 Elation | Whenever a follow-up or encore action resolves | `+8 / +6 / +4 / +4 / +25% / -4%` (encore turns + fragment windfall) | Action-tax/silence effects break encore chains and punish greed lines |
| 4 | `eq_blighted_oasis` | Blighted Oasis | 3 Nihility + 2 Abundance | End of each combat round with active enemy debuff | `+6 / +6 / +2 / +10 / +5% / -14%` (attrition decay + steady sustain) | Cleanse phases or aggressive DPS races that end fights before decay ramps |
| 5 | `eq_sovereign_aegis` | Sovereign Aegis | 3 Preservation + 2 Abundance | On taking boss AoE or completing a turn undamaged | `+4 / +14 / +0 / +12 / +0% / -4%` (fortress sustain for long bosses) | Enrage timers, percent-HP attrition, or low damage ceiling on speed clears |
| 6 | `eq_voidburn_maestro` | Voidburn Maestro | 3 Destruction + 2 Nihility | Striking an enemy below 65% effective HP | `+15 / +0 / +2 / +0 / +8% / -12%` (glass-cannon entropy shred) | Zero shield/heal floor leaves player exposed to spike counterattacks |
| 7 | `eq_silverlane_tactician` | Silverlane Tactician | 3 Erudition + 2 Harmony | Drawing 2+ cards in a single turn cycle | `+9 / +5 / +7 / +2 / +12% / -5%` (card-velocity tempo engine) | Hand-limit pressure, discard effects, and draw-punish encounters |
| 8 | `eq_jesters_blitz` | Jester's Blitz | 3 Elation + 2 Hunt | Triggering a critical/bonus follow-up payout | `+13 / +0 / +3 / +0 / +30% / -6%` (volatile crit chain + gold surge) | Zero mitigation means missed chain procs stall momentum |
| 9 | `eq_frostglass_archivist` | Frostglass Archivist | 3 Remembrance + 2 Erudition | Applying Dissociation/Freeze or extra card draw | `+7 / +8 / +6 / +2 / +8% / -10%` (frozen shards scale control + shatter) | Freeze-immune boss phases reduce shatter uptime and reward raw damage |
| 10 | `eq_amber_chronicler` | Amber Chronicler | 3 Remembrance + 2 Preservation | Absorbing damage with shields across consecutive turns | `+6 / +13 / +3 / +8 / +6% / -6%` (crystallized memory fortress) | Burst shield-breakers prevent carry-over crystal stacks |
| 11 | `eq_prophecy_of_ashes` | Prophecy of Ashes | 3 Elation + 2 Nihility | High-risk Elation/Prophecy proc on debuffed targets | `+11 / +0 / +4 / +0 / +28% / -16%` (doom prophecy + chaotic bounty) | Zero sustain + reward-tax curios make misplayed greed runs fatal |
| 12 | `eq_dawn_vanguard` | Dawn Vanguard | 3 Hunt + 2 Harmony | Opening turn strike and ally buff coordination | `+12 / +4 / +5 / +4 / +14% / -7%` (synchronized advance vanguard) | Prolonged attrition fights dull front-loaded vanguard tempo |

### Balance Rails

- Every Equation uses additive saturating `i32` arithmetic via `DuelModifier::combine`.
- `enemy_hp_reduction_pct` is clamped to `0..=60` during duel resolution so bosses never collapse to trivial HP.
- `fragment_bonus_pct` is clamped to `-50..=200` to protect economy pacing.
- Multiple Equations may activate simultaneously as a player drafts deeper across 3 Acts, rewarding intentional 2-Path or 3-Path builds.

---

## 2. Curio Risk/Reward Triggers

Curios come in three polarities (`Positive`, `Negative`, and `Weighted`) and
trigger deterministically on pickup, combat clear, reward payout, shop pricing,
and checkpoint interest. All fragment deltas flow through `CurrencyLedger` with
the exact conservation invariant:

```text
total_wallets + total_spent + total_taxed == total_minted
```

| Curio ID | Name | Polarity | Trigger | Boon (Reward) | Downside (Risk / Cost) |
| --- | --- | --- | --- | --- | --- |
| `curio_laurel_crown` | Laurel Crown of Planar Shifts | Positive | Combat / Clear | `+5` Shield, `+10%` Fragments | Shop cost `120` Fragments |
| `curio_gilded_abacus` | Gilded IPC Abacus | Positive | Pick / Checkpoint / Shop | `+25` Fragments on pick, `+5%` interest, `10%` shop discount, `+15%` Fragments | Shop cost `140` Fragments |
| `curio_doctor_robe` | Doctor of Chaos Robe | Positive | Combat | `+4` DMG, `+3` Draw, `-5%` Enemy HP | Shop cost `130` Fragments |
| `curio_amber_chalice` | Preservation Amber Chalice | Positive | Combat / Clear | `+6` Shield, `+6` Heal | Shop cost `110` Fragments |
| `curio_society_ticket` | Genius Society Ticket | Positive | Shop / Combat | `20%` shop discount, `+2` Draw | Shop cost `150` Fragments |
| `curio_cosmic_prism` | Astral Resonance Prism | Positive | Combat | `+7` DMG, `-6%` Enemy HP | Shop cost `145` Fragments |
| `curio_cuckoo_clock` | Cuckoo Clock | Negative | Reward Payout | Free chaotic event payout access | `10%` reward tax, `-2` DMG, fragile |
| `curio_rotten_cog` | Rotten Mechanical Cog | Negative | Pick / Reward / Combat | None (penalty relic) | `-15` Fragments on pick, `5%` tax, `-1` DMG, `-2` Shield, fragile |
| `curio_insect_web` | Insect Web | Negative | Combat | `+3` desperate DMG | `-4` Heal, fragile |
| `curio_rubert_empire_piston` | Rubert Empire Piston | Weighted | Pick / Combat / Payout | `+40` Fragments, `+5%` interest, `+14` DMG, `-10%` Enemy HP, `+20%` Fragments | `12%` reward tax, fragile |
| `curio_ambergris_cheese` | Ambergris Cheese | Weighted | Pick / Combat / Payout | `+20` Fragments, `+8` Shield, `+8` Heal | `5%` reward tax |
| `curio_iou_dispenser` | Angel-type I.O.U. Dispenser | Weighted | Pick / Payout | `+100` immediate Fragments | `15%` reward tax, fragile |

### Trigger Audit API

`evaluate_curio_trigger(curio, event, gross_fragments)` yields a structured
`CurioTriggerOutcome` (`boon_summary`, `downside_summary`, `net_fragments`,
`tax_fragments`, `interest_bps`, `shop_discount_bps`, `is_fragile`,
`duel_modifier`) covering `CurioTriggerEvent::{OnPickup, OnCombatStart,
OnRewardPayout, OnShopVisit, OnCheckpoint}`.

---

## 3. PvPvE Trash-Raccoon Betrayal Escalation Rules

### 3.1 Escalation State Machine

```text
CoopShielded (boss.shield > 0)
    |  (party breaks boss shield)
    v
CoopRaid (alliance = CoopRaiders, PvP disabled)
    |  (turn >= 2, vault has >= 1 fragment or >= 1 curio, traitor triggers flip)
    v
HeelTurnWarning (phase = BetrayalPending; priority response window)
    |  (loyalists submit Pass / FortifyStash / BraceForCounterattack)
    v
ArchTraitorActive (1vN: heist executed, Bounty escrow carved, BetrayedRally granted)
    |---> Loyalist eliminates traitor -> BountyShifted -> CoopRaid boss finish -> CoopVictory
    |---> Boss kills traitor -> BountyShifted (escrow + stolen loot return to vault)
    |---> Traitor escapes (>= 120 frags) / wipes loyalists / steals boss kill -> TraitorVictory
    |---> Second traitor (after cooldown >= 1 turn) or ChaosFlip
              v
        FfaEscalation (AllAgainstAll; boss remains hostile to everyone)
              |---> Last survivor OR highest-fragment survivor at boss death -> FfaVictory
              |---> Boss kills everyone -> BossWipe (escrow returns to vault)
```

### 3.2 Anti-Griefing & Counterplay Math

1. **Co-op Boss Shield**: Optional raid boss barrier (`with_boss_shield(amount)`) absorbs incoming raid damage before `boss.hp` drops. Breaking the shield shifts escalation from `CoopShielded` to `CoopRaid` and fires a celebratory narrator callout.
2. **Turn & Vault Gate**: Betrayal is blocked on Turn 1 (`DEFAULT_MIN_BETRAYAL_TURN = 2`) and blocked while the shared vault is empty (`min_vault_fragments = 1` and zero curios).
3. **Warning Priority Window**: Raising betrayal locks normal actions (`RaidPhase::BetrayalPending`) until loyalists respond:
   - `FortifyStash`: cuts vault heist percentage by `10%` per fortifying loyalist (floored at `20%`) and grants `+8` Barrier HP.
   - `BraceForCounterattack`: grants `+1` extra rally card draw on fracture.
   - `Pass`: concedes no extra defense.
4. **Heel-Turn Steal & Backstab Bonus**:
   - Base heist steals `50%` of vault fragments (minus `FortifyStash` cuts) plus proportional curios (minimum 1 if vault holds curios).
   - Once fractured, an Arch-Traitor attacking a loyalist deals bonus backstab pressure via `backstab_damage_for(attacker, target, base_damage)` (`+6` flat damage while holding the Raccoon Emblem against non-traitors; standard damage otherwise).
5. **Bounty Shift & Conservation**:
   - `25%` of the remaining vault is locked in `bounty_escrow[traitor]`.
   - When a traitor is eliminated by a loyalist in 1vN, `bounty_escrow + stolen loot` splits evenly across living loyalists (killer receives any integer remainder) and `bounty_shift_count` increments.
   - When a traitor is eliminated in `AllAgainstAll`, the killer takes the bounty + stolen pool.
   - When the boss kills a traitor (or wipes the table), escrow + stolen loot return directly to `vault`.
   - Exact integer conservation holds after every step:
     `vault + sum(bounty_escrow) + sum(player.fragments + player.stolen_fragments) == total_minted_fragments`,
     and every minted `CurioId` appears exactly once.
6. **Double-Betrayal Cooldown**: After a betrayal finalizes, another seat cannot betray until `last_betrayal_turn + double_betrayal_cooldown_turns`.

### 3.3 Aeon Aha Commercial Narrator Callouts & Spoiler Firewall

All dynamic table commentary is emitted by `crates/ef-pvpve-raccoon-mode/src/narrator.rs`
using the canonical **Aeon Aha** Commercial fallback voice UUID:

```text
narrator_uuid:   00613a3b-6460-4b4c-81df-13b06418310e
speaker:         "narrator"
commercial_safe: true
```

**Strict Spoiler Firewall**: All design docs, narrator callouts, equation
labels, curio summaries, HUD banners, and test fixtures in both crates MUST
contain **zero** references to the forbidden v4.x alternate persona name.
Automated unit tests enforce both:
- `value.is_ascii()` across every catalog/view/callout string
- case-insensitive zero-leak scanning for the forbidden token (constructed
  dynamically inside the test so the literal never appears in source files).

---

## 4. Determinism & Replay Verification

- Both crates use fixed-width integer arithmetic and deterministic FNV-1a replay digests.
- `ef-divergent-roguelike-session`: `DivergentRunSession::replay_digest()` hashes seed, act, nodes cleared, duels won, ledger totals, player stats, and action log.
- `ef-pvpve-raccoon-mode`: `RaccoonRaidSession::replay_digest()` hashes session metadata, turn, phase, alliance state, boss HP/shield, vault, bounty escrow, bounty shift count, players, outcome, and action log.
- Both crates compile with `#![forbid(unsafe_code)]`, zero clippy warnings, and pass `cargo check --target wasm32-unknown-unknown`.
