//! Exact hypergeometric outs summaries, keyword-complete multi-ply combat lookahead,
//! and instant-speed stack response heuristics.
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII, and
//! strictly zero-peeking (never inspects hidden library ordering).

use serde::{Deserialize, Serialize};

use crate::draw_odds::{hypergeom_expected_value, hypergeom_survival};
use crate::mulligan_mana_and_combat_eval_bounds::LETHAL_COMMANDER_THRESHOLD;

/// Hard upper bound on multi-ply combat search depth.
pub const MAX_LOOKAHEAD_PLY: u8 = 3;

/// Basis-point scale for combat and stack EV scoring.
const EV_BPS_SCALE: i64 = 10_000;

/// Large EV bonus for achieving lethal damage (life or 21 commander damage).
const LETHAL_BONUS_BPS: i64 = 1_000_000;

/// Zero-peeking remaining library counts for exact hypergeometric draw-outs analysis.
///
/// Only aggregate counts are stored; card order is never represented or inspected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryOutsSummary {
    /// Total cards remaining in the hidden library.
    pub remaining_library: u32,
    /// Remaining land outs.
    pub land_outs: u32,
    /// Remaining single-target removal outs.
    pub removal_outs: u32,
    /// Remaining mass board-wipe outs.
    pub board_wipe_outs: u32,
    /// Remaining counterspell / stack-interaction outs.
    pub counterspell_outs: u32,
    /// Remaining finisher / primary threat outs.
    pub threat_outs: u32,
}

/// Exact hypergeometric hit probabilities over a fixed draw horizon.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrawOutsOdds {
    /// Number of cards drawn without replacement.
    pub draw_count: u32,
    /// `P(X >= 1)` for lands in `[0.0, 1.0]`.
    pub land_hit_prob: f64,
    /// `P(X >= 1)` for single-target removal in `[0.0, 1.0]`.
    pub removal_hit_prob: f64,
    /// `P(X >= 1)` for mass board wipes in `[0.0, 1.0]`.
    pub wipe_hit_prob: f64,
    /// `P(X >= 1)` for counterspells in `[0.0, 1.0]`.
    pub counter_hit_prob: f64,
    /// `P(X >= 1)` for primary threats in `[0.0, 1.0]`.
    pub threat_hit_prob: f64,
    /// Expected number of removal spells drawn.
    pub expected_removal: f64,
    /// Expected number of primary threats drawn.
    pub expected_threats: f64,
}

/// Computes `P(X >= 1)` for drawing at least one out without replacement, clamped to `[0.0, 1.0]`.
///
/// Overflow-safe via log-binomial evaluation in [`crate::draw_odds::hypergeom_survival`].
/// Clamps `outs` and `draws` to `remaining_library` and never returns `NaN` or `Inf`.
#[must_use]
pub fn hypergeom_at_least_one_clamped(remaining_library: u32, outs: u32, draws: u32) -> f64 {
    if remaining_library == 0 || outs == 0 || draws == 0 {
        return 0.0;
    }
    let eff_k = outs.min(remaining_library);
    let eff_n = draws.min(remaining_library);
    let p = hypergeom_survival(remaining_library, eff_k, eff_n, 1);
    clamp_unit_finite(p)
}

/// Computes exact finite hypergeometric outs probabilities from aggregate remaining counts.
#[must_use]
pub fn compute_library_outs_odds(summary: &LibraryOutsSummary, draws: u32) -> DrawOutsOdds {
    let pop_n = summary.remaining_library;
    let eff_draws = draws.min(pop_n);
    let exp_rem = if pop_n == 0 || eff_draws == 0 {
        0.0
    } else {
        sanitize_non_negative(hypergeom_expected_value(
            pop_n,
            summary.removal_outs.min(pop_n),
            eff_draws,
        ))
    };
    let exp_thr = if pop_n == 0 || eff_draws == 0 {
        0.0
    } else {
        sanitize_non_negative(hypergeom_expected_value(
            pop_n,
            summary.threat_outs.min(pop_n),
            eff_draws,
        ))
    };

    DrawOutsOdds {
        draw_count: draws,
        land_hit_prob: hypergeom_at_least_one_clamped(pop_n, summary.land_outs, draws),
        removal_hit_prob: hypergeom_at_least_one_clamped(pop_n, summary.removal_outs, draws),
        wipe_hit_prob: hypergeom_at_least_one_clamped(pop_n, summary.board_wipe_outs, draws),
        counter_hit_prob: hypergeom_at_least_one_clamped(pop_n, summary.counterspell_outs, draws),
        threat_hit_prob: hypergeom_at_least_one_clamped(pop_n, summary.threat_outs, draws),
        expected_removal: exp_rem,
        expected_threats: exp_thr,
    }
}

/// Combat-relevant keyword set covering all core MTG combat interaction axes.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatKeywordSet {
    /// Evasion: only blockable by Flying or Reach.
    pub flying: bool,
    /// Can block creatures with Flying.
    pub reach: bool,
    /// Deals combat damage in the first-strike sub-step.
    pub first_strike: bool,
    /// Deals combat damage in both the first-strike and regular sub-steps.
    pub double_strike: bool,
    /// Any nonzero damage dealt to a creature is lethal.
    pub deathtouch: bool,
    /// Excess lethal damage to blockers spills over to the defending player.
    pub trample: bool,
    /// Damage dealt causes its controller to gain that much life.
    pub lifelink: bool,
    /// Attacking does not cause this creature to tap.
    pub vigilance: bool,
    /// Cannot be blocked except by two or more creatures.
    pub menace: bool,
}

impl CombatKeywordSet {
    /// Returns `true` if this creature deals damage in the first-strike sub-step.
    #[must_use]
    pub const fn strikes_first(self) -> bool {
        self.first_strike || self.double_strike
    }

    /// Returns `true` if this creature deals damage in the regular combat damage sub-step.
    #[must_use]
    pub const fn strikes_regular(self) -> bool {
        !self.first_strike || self.double_strike
    }

    /// Static heuristic weight for creature keyword value in basis points.
    #[must_use]
    pub const fn value_bonus_bps(self) -> i64 {
        let mut bonus = 0i64;
        if self.flying {
            bonus += 900;
        }
        if self.reach {
            bonus += 350;
        }
        if self.double_strike {
            bonus += 1_500;
        } else if self.first_strike {
            bonus += 700;
        }
        if self.deathtouch {
            bonus += 850;
        }
        if self.trample {
            bonus += 550;
        }
        if self.lifelink {
            bonus += 650;
        }
        if self.vigilance {
            bonus += 500;
        }
        if self.menace {
            bonus += 650;
        }
        bonus
    }
}

/// Pure combat creature snapshot used by the deterministic lookahead simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatCreatureProfile {
    /// Stable object identifier for deterministic tie-breaking.
    pub id: u64,
    /// Effective power (clamped to `>= 0` when dealing damage).
    pub power: i32,
    /// Effective toughness.
    pub toughness: i32,
    /// Damage already marked on this creature prior to combat.
    pub damage_marked: i32,
    /// Mana value used to price permanent trades accurately.
    pub mana_value: u32,
    /// Whether this creature is a designated commander (deals commander damage).
    pub is_commander: bool,
    /// Whether this creature is currently tapped.
    pub tapped: bool,
    /// Whether this creature can legally attack right now (not summoning-sick, not Defender).
    pub can_attack: bool,
    /// Active combat keywords.
    pub keywords: CombatKeywordSet,
}

impl CombatCreatureProfile {
    /// Returns `true` if `self` is legally eligible to block `attacker` individually.
    #[must_use]
    pub const fn can_block(&self, attacker: &Self) -> bool {
        if self.tapped || self.toughness <= self.damage_marked {
            return false;
        }
        if attacker.keywords.flying && !(self.keywords.flying || self.keywords.reach) {
            return false;
        }
        true
    }

    /// Remaining toughness before lethal damage is marked.
    #[must_use]
    pub const fn remaining_toughness(&self) -> i32 {
        let rem = self.toughness.saturating_sub(self.damage_marked);
        if rem > 0 { rem } else { 0 }
    }

    /// Deterministic permanent value in basis points for trade EV comparisons.
    #[must_use]
    pub fn permanent_value_bps(&self) -> i64 {
        let p = i64::from(self.power.max(0));
        let t = i64::from(self.toughness.max(0));
        let mv = i64::from(self.mana_value.min(12));
        let commander_bonus = if self.is_commander { 2_500 } else { 0 };
        p * 600 + t * 400 + mv * 350 + self.keywords.value_bonus_bps() + commander_bonus
    }
}

/// Validates whether `blockers` form a legal block assignment against `attacker`.
///
/// Enforces Flying/Reach evasion, untapped eligibility, unique blocker IDs, and Menace (`>= 2`
/// blockers when blocked at all).
#[must_use]
pub fn validate_block_assignment(
    attacker: &CombatCreatureProfile,
    blockers: &[&CombatCreatureProfile],
) -> bool {
    if blockers.is_empty() {
        return true;
    }
    if attacker.keywords.menace && blockers.len() < 2 {
        return false;
    }
    for (i, b) in blockers.iter().enumerate() {
        if !b.can_block(attacker) {
            return false;
        }
        if blockers[..i].iter().any(|prev| prev.id == b.id) {
            return false;
        }
    }
    true
}

/// Exact outcome of resolving one attacker against zero or more ordered blockers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatExchangeOutcome {
    /// Whether the attacking creature dies to combat damage.
    pub attacker_died: bool,
    /// Identifiers of blockers that die to combat damage.
    pub dead_blocker_ids: Vec<u64>,
    /// Combat damage dealt to the defending player.
    pub damage_to_defender: i32,
    /// Commander combat damage dealt to the defending player (0 unless `is_commander`).
    pub commander_damage_to_defender: i32,
    /// Life gained by the attacking player via Lifelink.
    pub attacker_life_gained: i32,
    /// Life gained by the defending player via Lifelink blockers.
    pub defender_life_gained: i32,
    /// Whether the attacker remains untapped after combat (Vigilance).
    pub attacker_remains_untapped: bool,
    /// Net expected value for the attacker in basis points.
    pub net_attacker_ev_bps: i64,
}

/// Resolves a single attacker against an ordered blocker list using exact two-step MTG
/// combat damage rules (first-strike sub-step followed by regular sub-step).
///
/// Handles Flying/Reach, First Strike, Double Strike, Deathtouch (1-damage lethal assignment),
/// Trample (excess spillover), Lifelink, Vigilance, and Menace legality.
#[must_use]
pub fn resolve_combat_exchange(
    attacker: &CombatCreatureProfile,
    blockers_in_order: &[&CombatCreatureProfile],
) -> CombatExchangeOutcome {
    let mut attacker_damage = attacker.damage_marked.max(0);
    let mut attacker_poisoned = false;
    let mut blocker_damage: Vec<i32> = blockers_in_order
        .iter()
        .map(|b| b.damage_marked.max(0))
        .collect();
    let mut blocker_poisoned: Vec<bool> = vec![false; blockers_in_order.len()];

    let mut damage_to_defender = 0i32;
    let mut attacker_life_gained = 0i32;
    let mut defender_life_gained = 0i32;

    let mut attacker_dead = attacker_damage >= attacker.toughness && attacker.toughness > 0;
    let mut blocker_dead: Vec<bool> = blockers_in_order
        .iter()
        .zip(blocker_damage.iter())
        .map(|(b, &d)| b.toughness <= 0 || d >= b.toughness)
        .collect();

    let is_blocked = !blockers_in_order.is_empty();

    for first_strike_step in [true, false] {
        // Determine which creatures deal damage in this sub-step.
        let att_deals = !attacker_dead
            && if first_strike_step {
                attacker.keywords.strikes_first()
            } else {
                attacker.keywords.strikes_regular()
            };

        if att_deals {
            let mut pool = attacker.power.max(0);
            if pool > 0 {
                if !is_blocked {
                    damage_to_defender = damage_to_defender.saturating_add(pool);
                    if attacker.keywords.lifelink {
                        attacker_life_gained = attacker_life_gained.saturating_add(pool);
                    }
                } else {
                    let mut dealt_this_step = 0i32;
                    for (idx, b) in blockers_in_order.iter().enumerate() {
                        if pool <= 0 {
                            break;
                        }
                        if blocker_dead[idx] {
                            continue;
                        }
                        let lethal_needed = if attacker.keywords.deathtouch {
                            1
                        } else {
                            b.toughness.saturating_sub(blocker_damage[idx]).max(0)
                        };
                        let assign =
                            if idx + 1 == blockers_in_order.len() && !attacker.keywords.trample {
                                pool
                            } else {
                                lethal_needed.min(pool)
                            };
                        if assign > 0 {
                            blocker_damage[idx] = blocker_damage[idx].saturating_add(assign);
                            if attacker.keywords.deathtouch {
                                blocker_poisoned[idx] = true;
                            }
                            pool = pool.saturating_sub(assign);
                            dealt_this_step = dealt_this_step.saturating_add(assign);
                        }
                    }
                    // Remaining damage tramples over only if every blocker assigned lethal (or died).
                    if pool > 0 && attacker.keywords.trample {
                        let all_lethal = blockers_in_order.iter().enumerate().all(|(idx, b)| {
                            blocker_dead[idx]
                                || blocker_poisoned[idx]
                                || blocker_damage[idx] >= b.toughness
                        });
                        if all_lethal {
                            damage_to_defender = damage_to_defender.saturating_add(pool);
                            dealt_this_step = dealt_this_step.saturating_add(pool);
                        }
                    }
                    if attacker.keywords.lifelink {
                        attacker_life_gained = attacker_life_gained.saturating_add(dealt_this_step);
                    }
                }
            }
        }

        // Active blockers strike back in this sub-step.
        for (idx, b) in blockers_in_order.iter().enumerate() {
            if blocker_dead[idx] {
                continue;
            }
            let b_deals = if first_strike_step {
                b.keywords.strikes_first()
            } else {
                b.keywords.strikes_regular()
            };
            if b_deals {
                let p = b.power.max(0);
                if p > 0 {
                    attacker_damage = attacker_damage.saturating_add(p);
                    if b.keywords.deathtouch {
                        attacker_poisoned = true;
                    }
                    if b.keywords.lifelink {
                        defender_life_gained = defender_life_gained.saturating_add(p);
                    }
                }
            }
        }

        // Check SBAs at the end of this sub-step before proceeding.
        if !attacker_dead
            && (attacker.toughness <= 0
                || attacker_poisoned
                || attacker_damage >= attacker.toughness)
        {
            attacker_dead = true;
        }
        for (idx, b) in blockers_in_order.iter().enumerate() {
            if !blocker_dead[idx]
                && (b.toughness <= 0 || blocker_poisoned[idx] || blocker_damage[idx] >= b.toughness)
            {
                blocker_dead[idx] = true;
            }
        }
    }

    let mut dead_blocker_ids = Vec::new();
    let mut gained_trade_value = 0i64;
    for (idx, b) in blockers_in_order.iter().enumerate() {
        if blocker_dead[idx] {
            dead_blocker_ids.push(b.id);
            gained_trade_value = gained_trade_value.saturating_add(b.permanent_value_bps());
        }
    }
    let lost_value = if attacker_dead {
        attacker.permanent_value_bps()
    } else {
        0
    };
    let commander_damage_to_defender = if attacker.is_commander {
        damage_to_defender
    } else {
        0
    };

    let life_swing = i64::from(damage_to_defender)
        .saturating_add(i64::from(attacker_life_gained))
        .saturating_sub(i64::from(defender_life_gained));
    let vigilance_bonus = if attacker.keywords.vigilance && !attacker_dead {
        350
    } else {
        0
    };
    let cmd_dmg_bonus = i64::from(commander_damage_to_defender) * 200;
    let net_attacker_ev_bps = gained_trade_value
        .saturating_sub(lost_value)
        .saturating_add(life_swing * 450)
        .saturating_add(cmd_dmg_bonus)
        .saturating_add(vigilance_bonus);

    CombatExchangeOutcome {
        attacker_died: attacker_dead,
        dead_blocker_ids,
        damage_to_defender,
        commander_damage_to_defender,
        attacker_life_gained,
        defender_life_gained,
        attacker_remains_untapped: attacker.keywords.vigilance && !attacker_dead,
        net_attacker_ev_bps,
    }
}

/// Optimal block assignment chosen for a defending player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockPlan {
    /// `(attacker_id, blocker_id)` declarations sorted deterministically.
    pub assignments: Vec<(u64, u64)>,
    /// Total combat damage taken by the defending player.
    pub damage_taken: i32,
    /// Total commander combat damage taken by the defending player.
    pub commander_damage_taken: i32,
    /// Life gained by the defending player from Lifelink blockers.
    pub defender_life_gained: i32,
    /// Whether this block plan avoids lethal life/commander damage.
    pub prevents_lethal: bool,
    /// Net defender EV in basis points.
    pub net_defender_ev_bps: i64,
}

/// Selects a deterministic, high-EV legal block assignment honoring Flying/Reach, Menace,
/// First/Double Strike, Deathtouch, Trample, and Lifelink.
///
/// Prioritizes surviving lethal life or 21 commander damage, then maximizes blocker trade EV.
#[must_use]
pub fn select_best_block_assignment(
    attackers: &[CombatCreatureProfile],
    defenders: &[CombatCreatureProfile],
    defender_life: i32,
    prior_commander_damage: u32,
) -> BlockPlan {
    if attackers.is_empty() {
        return BlockPlan {
            assignments: Vec::new(),
            damage_taken: 0,
            commander_damage_taken: 0,
            defender_life_gained: 0,
            prevents_lethal: defender_life > 0
                && prior_commander_damage < LETHAL_COMMANDER_THRESHOLD,
            net_defender_ev_bps: 0,
        };
    }

    // Order attackers most-dangerous first (commander, lethal power, trample/evasion, id).
    let mut ordered_att: Vec<&CombatCreatureProfile> = attackers.iter().collect();
    ordered_att.sort_by_key(|a| {
        (
            std::cmp::Reverse(a.is_commander),
            std::cmp::Reverse(a.power.max(0)),
            std::cmp::Reverse(a.keywords.double_strike),
            std::cmp::Reverse(a.keywords.flying),
            a.id,
        )
    });

    let mut available_def: Vec<bool> = defenders
        .iter()
        .map(|d| !d.tapped && d.toughness > d.damage_marked)
        .collect();
    let mut assignments: Vec<(u64, u64)> = Vec::new();
    let mut total_dmg = 0i32;
    let mut total_cmd_dmg = 0i32;
    let mut total_def_life = 0i32;
    let mut total_def_ev = 0i64;

    // Pass 1: greedily assign optimal 0-, 1-, or 2-blocker packages against each attacker.
    // If unblocked incoming damage is lethal, widen willingness to chump-block.
    let unblocked_total: i32 = ordered_att
        .iter()
        .map(|a| {
            let mult = if a.keywords.double_strike { 2 } else { 1 };
            a.power.max(0).saturating_mul(mult)
        })
        .fold(0i32, i32::saturating_add);
    let under_lethal_threat = unblocked_total >= defender_life.max(1);

    for attacker in ordered_att {
        let mut eligible: Vec<usize> = defenders
            .iter()
            .enumerate()
            .filter(|(idx, d)| available_def[*idx] && d.can_block(attacker))
            .map(|(idx, _)| idx)
            .collect();
        eligible.sort_by_key(|&idx| (defenders[idx].permanent_value_bps(), defenders[idx].id));

        let unblocked = resolve_combat_exchange(attacker, &[]);
        let mut best_choice: (Vec<usize>, CombatExchangeOutcome, i64) = (
            Vec::new(),
            unblocked.clone(),
            score_defender_outcome(
                &unblocked,
                defender_life - total_dmg,
                prior_commander_damage + total_cmd_dmg.max(0) as u32,
                under_lethal_threat,
            ),
        );

        // Candidate 1-blocker assignments (illegal for Menace).
        if !attacker.keywords.menace {
            for &b_idx in &eligible {
                let blk = [&defenders[b_idx]];
                let out = resolve_combat_exchange(attacker, &blk);
                let score = score_defender_outcome(
                    &out,
                    defender_life - total_dmg,
                    prior_commander_damage + total_cmd_dmg.max(0) as u32,
                    under_lethal_threat,
                );
                if score > best_choice.2 {
                    best_choice = (vec![b_idx], out, score);
                }
            }
        }

        // Candidate 2-blocker gang-blocks (required for Menace; useful to kill big threats).
        let cap = eligible.len().min(6);
        for i in 0..cap {
            for j in (i + 1)..cap {
                let b1 = eligible[i];
                let b2 = eligible[j];
                // Order blockers so the lower-value / deathtouch blocker takes damage first.
                let blk =
                    if defenders[b1].permanent_value_bps() <= defenders[b2].permanent_value_bps() {
                        [&defenders[b1], &defenders[b2]]
                    } else {
                        [&defenders[b2], &defenders[b1]]
                    };
                if !validate_block_assignment(attacker, &blk) {
                    continue;
                }
                let out = resolve_combat_exchange(attacker, &blk);
                let score = score_defender_outcome(
                    &out,
                    defender_life - total_dmg,
                    prior_commander_damage + total_cmd_dmg.max(0) as u32,
                    under_lethal_threat,
                );
                if score > best_choice.2 {
                    best_choice = (vec![b1, b2], out, score);
                }
            }
        }

        for b_idx in best_choice.0 {
            available_def[b_idx] = false;
            assignments.push((attacker.id, defenders[b_idx].id));
        }
        total_dmg = total_dmg.saturating_add(best_choice.1.damage_to_defender);
        total_cmd_dmg = total_cmd_dmg.saturating_add(best_choice.1.commander_damage_to_defender);
        total_def_life = total_def_life.saturating_add(best_choice.1.defender_life_gained);
        total_def_ev = total_def_ev.saturating_add(best_choice.2);
    }

    assignments.sort_unstable();
    let net_life_after = defender_life
        .saturating_add(total_def_life)
        .saturating_sub(total_dmg);
    let cmd_after = prior_commander_damage.saturating_add(total_cmd_dmg.max(0) as u32);
    let prevents_lethal = net_life_after > 0 && cmd_after < LETHAL_COMMANDER_THRESHOLD;

    BlockPlan {
        assignments,
        damage_taken: total_dmg,
        commander_damage_taken: total_cmd_dmg,
        defender_life_gained: total_def_life,
        prevents_lethal,
        net_defender_ev_bps: total_def_ev,
    }
}

fn score_defender_outcome(
    out: &CombatExchangeOutcome,
    remaining_life: i32,
    prior_cmd: u32,
    under_lethal_threat: bool,
) -> i64 {
    let mut score = -out.net_attacker_ev_bps;
    let lethal_life = out
        .damage_to_defender
        .saturating_sub(out.defender_life_gained)
        >= remaining_life;
    let lethal_cmd = prior_cmd.saturating_add(out.commander_damage_to_defender.max(0) as u32)
        >= LETHAL_COMMANDER_THRESHOLD;
    if lethal_life || lethal_cmd {
        score = score.saturating_sub(LETHAL_BONUS_BPS);
    } else if under_lethal_threat {
        // Value every point of prevented damage strongly while stabilizing.
        let prevented_bonus = i64::from(
            out.defender_life_gained
                .saturating_sub(out.damage_to_defender),
        ) * 1_800;
        score = score.saturating_add(prevented_bonus);
    }
    score
}

/// Optimal attack plan returned by [`evaluate_multi_ply_combat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackPlan {
    /// Selected attacker object IDs sorted ascending for determinism.
    pub attacker_ids: Vec<u64>,
    /// Projected combat damage dealt against opponent's optimal blocks.
    pub projected_damage_to_defender: i32,
    /// Projected commander combat damage dealt against opponent's optimal blocks.
    pub projected_commander_damage: i32,
    /// Projected opponent counter-swing damage on Ply 2.
    pub counter_swing_damage_taken: i32,
    /// Whether this attack is lethal even after optimal opponent blocking.
    pub is_lethal: bool,
    /// Combined multi-ply expected value in basis points.
    pub net_ev_bps: i64,
}

/// Evaluates candidate attack plans across `1..=MAX_LOOKAHEAD_PLY` plies:
/// - Ply 1: Attacking player selects subset; opponent answers with optimal [`BlockPlan`].
/// - Ply 2 (when `max_ply >= 2`): Surviving untapped opponent creatures crack back against
///   our unattacked + surviving Vigilance blockers.
/// - Ply 3 (when `max_ply >= 3`): Adds tempo discount for lost blockers/life during stabilization.
///
/// Always deterministic and strictly dominates naive attack-all when blockers are unfavorable
/// or a crackback would be lethal.
#[must_use]
pub fn evaluate_multi_ply_combat(
    my_creatures: &[CombatCreatureProfile],
    opp_creatures: &[CombatCreatureProfile],
    opp_life: i32,
    my_life: i32,
    prior_commander_damage_to_opp: u32,
    max_ply: u8,
) -> AttackPlan {
    let ply = max_ply.clamp(1, MAX_LOOKAHEAD_PLY);
    let eligible: Vec<CombatCreatureProfile> = my_creatures
        .iter()
        .copied()
        .filter(|c| c.can_attack && !c.tapped && c.toughness > c.damage_marked)
        .collect();

    if eligible.is_empty() {
        return AttackPlan {
            attacker_ids: Vec::new(),
            projected_damage_to_defender: 0,
            projected_commander_damage: 0,
            counter_swing_damage_taken: 0,
            is_lethal: false,
            net_ev_bps: 0,
        };
    }

    // Build deterministic bounded candidate attack subsets.
    let mut candidate_subsets: Vec<Vec<usize>> = Vec::new();
    // 1. Empty attack (hold everything back).
    candidate_subsets.push(Vec::new());
    // 2. Full attack-all.
    candidate_subsets.push((0..eligible.len()).collect());

    if eligible.len() <= 6 {
        // Exact enumeration for small boards (<= 64 subsets).
        let total_masks = 1usize << eligible.len();
        for mask in 1..(total_masks - 1) {
            let mut subset = Vec::new();
            for i in 0..eligible.len() {
                if (mask & (1usize << i)) != 0 {
                    subset.push(i);
                }
            }
            candidate_subsets.push(subset);
        }
    } else {
        // Structured subsets for large boards: singletons, evasive-only, vigilance-only,
        // and power-descending prefixes.
        let mut evasive = Vec::new();
        let mut vigilant = Vec::new();
        for (idx, c) in eligible.iter().enumerate() {
            candidate_subsets.push(vec![idx]);
            if c.keywords.flying || c.keywords.menace || c.keywords.trample {
                evasive.push(idx);
            }
            if c.keywords.vigilance {
                vigilant.push(idx);
            }
        }
        if !evasive.is_empty() {
            candidate_subsets.push(evasive);
        }
        if !vigilant.is_empty() {
            candidate_subsets.push(vigilant);
        }
        let mut by_ev: Vec<usize> = (0..eligible.len()).collect();
        by_ev.sort_by_key(|&i| (std::cmp::Reverse(eligible[i].power), eligible[i].id));
        for k in 1..eligible.len() {
            candidate_subsets.push(by_ev[..k].to_vec());
        }
    }

    let mut best: Option<AttackPlan> = None;
    for subset in candidate_subsets {
        let plan = evaluate_single_attack_subset(
            &subset,
            &eligible,
            my_creatures,
            opp_creatures,
            opp_life,
            my_life,
            prior_commander_damage_to_opp,
            ply,
        );
        let better = match &best {
            None => true,
            Some(prev) => {
                plan.net_ev_bps > prev.net_ev_bps
                    || (plan.net_ev_bps == prev.net_ev_bps && plan.attacker_ids < prev.attacker_ids)
            }
        };
        if better {
            best = Some(plan);
        }
    }

    best.unwrap_or(AttackPlan {
        attacker_ids: Vec::new(),
        projected_damage_to_defender: 0,
        projected_commander_damage: 0,
        counter_swing_damage_taken: 0,
        is_lethal: false,
        net_ev_bps: 0,
    })
}

#[allow(clippy::too_many_arguments)]
fn evaluate_single_attack_subset(
    subset: &[usize],
    eligible: &[CombatCreatureProfile],
    my_creatures: &[CombatCreatureProfile],
    opp_creatures: &[CombatCreatureProfile],
    opp_life: i32,
    my_life: i32,
    prior_cmd_to_opp: u32,
    ply: u8,
) -> AttackPlan {
    let attacking: Vec<CombatCreatureProfile> = subset.iter().map(|&i| eligible[i]).collect();
    let mut attacker_ids: Vec<u64> = attacking.iter().map(|c| c.id).collect();
    attacker_ids.sort_unstable();

    let opp_blocks =
        select_best_block_assignment(&attacking, opp_creatures, opp_life, prior_cmd_to_opp);

    // Recompute per-attacker outcomes to know exact survivors & life gained.
    let mut dmg_to_opp = 0i32;
    let mut cmd_dmg_to_opp = 0i32;
    let mut my_life_gained = 0i32;
    let mut opp_life_gained = 0i32;
    let mut ply1_ev = 0i64;
    let mut dead_my_ids = Vec::new();
    let mut dead_opp_ids = Vec::new();
    let mut tapped_my_ids = Vec::new();

    for att in &attacking {
        let mut blks: Vec<&CombatCreatureProfile> = opp_blocks
            .assignments
            .iter()
            .filter(|&&(a_id, _)| a_id == att.id)
            .filter_map(|&(_, b_id)| opp_creatures.iter().find(|c| c.id == b_id))
            .collect();
        blks.sort_by_key(|b| (b.permanent_value_bps(), b.id));
        let out = resolve_combat_exchange(att, &blks);
        dmg_to_opp = dmg_to_opp.saturating_add(out.damage_to_defender);
        cmd_dmg_to_opp = cmd_dmg_to_opp.saturating_add(out.commander_damage_to_defender);
        my_life_gained = my_life_gained.saturating_add(out.attacker_life_gained);
        opp_life_gained = opp_life_gained.saturating_add(out.defender_life_gained);
        ply1_ev = ply1_ev.saturating_add(out.net_attacker_ev_bps);
        if out.attacker_died {
            dead_my_ids.push(att.id);
        } else if !out.attacker_remains_untapped {
            tapped_my_ids.push(att.id);
        }
        dead_opp_ids.extend(out.dead_blocker_ids);
    }

    let opp_life_after = opp_life
        .saturating_add(opp_life_gained)
        .saturating_sub(dmg_to_opp);
    let cmd_after = prior_cmd_to_opp.saturating_add(cmd_dmg_to_opp.max(0) as u32);
    let is_lethal = opp_life_after <= 0 || cmd_after >= LETHAL_COMMANDER_THRESHOLD;

    if is_lethal {
        return AttackPlan {
            attacker_ids,
            projected_damage_to_defender: dmg_to_opp,
            projected_commander_damage: cmd_dmg_to_opp,
            counter_swing_damage_taken: 0,
            is_lethal: true,
            net_ev_bps: LETHAL_BONUS_BPS.saturating_add(ply1_ev),
        };
    }

    let mut counter_swing_damage_taken = 0i32;
    let mut net_ev_bps = ply1_ev;

    if ply >= 2 {
        // Ply 2: Opponent counter-swings with surviving ready creatures that can attack.
        let opp_attackers: Vec<CombatCreatureProfile> = opp_creatures
            .iter()
            .copied()
            .filter(|c| {
                c.can_attack && !dead_opp_ids.contains(&c.id) && c.toughness > c.damage_marked
            })
            .collect();
        let my_defenders: Vec<CombatCreatureProfile> = my_creatures
            .iter()
            .copied()
            .filter(|c| {
                !c.tapped
                    && !dead_my_ids.contains(&c.id)
                    && !tapped_my_ids.contains(&c.id)
                    && c.toughness > c.damage_marked
            })
            .collect();

        let my_life_after_ply1 = my_life.saturating_add(my_life_gained);
        let crackback =
            select_best_block_assignment(&opp_attackers, &my_defenders, my_life_after_ply1, 0);
        counter_swing_damage_taken = crackback.damage_taken;

        if !crackback.prevents_lethal {
            net_ev_bps = net_ev_bps.saturating_sub(LETHAL_BONUS_BPS);
        } else {
            // Discount crackback damage and any unfavorable defensive blocks.
            let crackback_penalty = i64::from(crackback.damage_taken) * 500;
            net_ev_bps = net_ev_bps.saturating_sub(crackback_penalty);
            if ply >= 3 {
                // Additional stabilizing penalty when low on life after counter-swing.
                let life_left = my_life_after_ply1
                    .saturating_add(crackback.defender_life_gained)
                    .saturating_sub(crackback.damage_taken);
                if life_left <= 6 {
                    net_ev_bps = net_ev_bps.saturating_sub(i64::from(7 - life_left) * 1_200);
                }
            }
        }
    }

    AttackPlan {
        attacker_ids,
        projected_damage_to_defender: dmg_to_opp,
        projected_commander_damage: cmd_dmg_to_opp,
        counter_swing_damage_taken,
        is_lethal: false,
        net_ev_bps,
    }
}

/// Classification of an opposing threat on the stack or anticipated next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackThreatKind {
    /// Threatens immediate lethal damage or game loss.
    LethalSpellOrBurn,
    /// Completes or enables a game-winning combo.
    ComboWinPiece,
    /// High-impact commander or snowballs card/board advantage.
    CommanderOrEngine,
    /// Standard value permanent or creature.
    ValuePermanent,
    /// Low-impact cantrip or minor utility spell.
    UtilityOrCantrip,
}

impl StackThreatKind {
    /// Base urgency score in basis points.
    #[must_use]
    pub const fn base_urgency_bps(self) -> i64 {
        match self {
            Self::LethalSpellOrBurn => 9_500,
            Self::ComboWinPiece => 9_000,
            Self::CommanderOrEngine => 6_200,
            Self::ValuePermanent => 3_600,
            Self::UtilityOrCantrip => 1_200,
        }
    }
}

/// Input context for [`evaluate_stack_response`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StackResponseContext {
    /// Severity class of the current or anticipated opposing threat.
    pub threat_kind: StackThreatKind,
    /// Probability (0.0..=1.0) that opponent holds a lethal/high-value play next window.
    pub opponent_lethal_threat_prob: f64,
    /// Remaining cards in own hidden library (zero-peeking count).
    pub remaining_library: u32,
    /// Remaining answer outs (removal/counterspells) in own library.
    pub answer_outs_remaining: u32,
    /// Number of draws seen before the next critical threat window.
    pub draws_until_next_window: u32,
    /// Total currently available mana.
    pub available_mana: u32,
    /// Mana required to cast our instant-speed interaction.
    pub interaction_mana_cost: u32,
    /// Expected value (bps) of tapping out on a proactive sorcery-speed play.
    pub sorcery_speed_play_ev_bps: i64,
    /// Whether an appropriate instant-speed answer is currently in hand.
    pub has_instant_interaction_in_hand: bool,
    /// `true` when responding to an active spell on the stack; `false` on main phase.
    pub at_stack_decision: bool,
}

/// Recommended instant-speed response posture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackResponseAction {
    /// Cast instant interaction immediately against the item on the stack.
    RespondNow,
    /// Keep mana open for instant-speed interaction instead of tapping out.
    HoldInteraction,
    /// Commit mana to a proactive main-phase play.
    TapOutMainPhase,
}

/// Deterministic recommendation emitted by [`evaluate_stack_response`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackResponseDecision {
    /// Chosen action posture.
    pub action: StackResponseAction,
    /// Clamped threat probability in `[0.0, 1.0]`.
    pub threat_probability: f64,
    /// Exact hypergeometric probability of drawing a backup answer soon.
    pub backup_draw_odds: f64,
    /// Computed urgency score in basis points.
    pub urgency_score_bps: i64,
    /// Mana recommended to leave untapped for interaction.
    pub mana_to_hold: u32,
    /// Pure-ASCII rationale summary.
    pub rationale: String,
}

/// Evaluates whether to respond immediately on the stack, hold up instant interaction,
/// or tap out on main phase using exact backup-answer hypergeometric odds.
#[must_use]
pub fn evaluate_stack_response(ctx: &StackResponseContext) -> StackResponseDecision {
    let threat_probability = clamp_unit_finite(ctx.opponent_lethal_threat_prob);
    let backup_draw_odds = hypergeom_at_least_one_clamped(
        ctx.remaining_library,
        ctx.answer_outs_remaining,
        ctx.draws_until_next_window,
    );
    let can_afford =
        ctx.has_instant_interaction_in_hand && ctx.available_mana >= ctx.interaction_mana_cost;

    // Scarcity multiplier: if we are unlikely to draw another answer, value holding/answering higher.
    let scarcity_bonus_bps = ((1.0 - backup_draw_odds) * 2_000.0).round() as i64;
    let prob_bonus_bps = (threat_probability * f64::from(EV_BPS_SCALE as i32)).round() as i64;
    let urgency_score_bps = ctx
        .threat_kind
        .base_urgency_bps()
        .saturating_add(prob_bonus_bps / 2)
        .saturating_add(scarcity_bonus_bps);

    if !can_afford {
        return StackResponseDecision {
            action: StackResponseAction::TapOutMainPhase,
            threat_probability,
            backup_draw_odds,
            urgency_score_bps,
            mana_to_hold: 0,
            rationale: "No affordable instant interaction; proceed proactively".to_owned(),
        };
    }

    if ctx.at_stack_decision {
        let should_respond = matches!(
            ctx.threat_kind,
            StackThreatKind::LethalSpellOrBurn | StackThreatKind::ComboWinPiece
        ) || urgency_score_bps >= 6_500;
        if should_respond {
            return StackResponseDecision {
                action: StackResponseAction::RespondNow,
                threat_probability,
                backup_draw_odds,
                urgency_score_bps,
                mana_to_hold: ctx.interaction_mana_cost,
                rationale: format!(
                    "Respond immediately: urgency={} threat_p={:.3} backup_p={:.3}",
                    urgency_score_bps, threat_probability, backup_draw_odds
                ),
            };
        }
        return StackResponseDecision {
            action: StackResponseAction::HoldInteraction,
            threat_probability,
            backup_draw_odds,
            urgency_score_bps,
            mana_to_hold: ctx.interaction_mana_cost,
            rationale: format!(
                "Hold interaction against higher-priority threat: urgency={} backup_p={:.3}",
                urgency_score_bps, backup_draw_odds
            ),
        };
    }

    // Main-phase decision: hold up mana when lethal/high-value threat probability exceeds threshold.
    let hold_threshold_bps = ctx.sorcery_speed_play_ev_bps.max(4_500);
    let risk_score_bps = (threat_probability * 10_000.0).round() as i64
        + if matches!(
            ctx.threat_kind,
            StackThreatKind::LethalSpellOrBurn | StackThreatKind::ComboWinPiece
        ) {
            2_500
        } else {
            0
        }
        + scarcity_bonus_bps / 2;

    if risk_score_bps >= hold_threshold_bps && threat_probability >= 0.25 {
        StackResponseDecision {
            action: StackResponseAction::HoldInteraction,
            threat_probability,
            backup_draw_odds,
            urgency_score_bps,
            mana_to_hold: ctx.interaction_mana_cost,
            rationale: format!(
                "Hold {} mana: risk={} >= threshold={} (threat_p={:.3}, backup_p={:.3})",
                ctx.interaction_mana_cost,
                risk_score_bps,
                hold_threshold_bps,
                threat_probability,
                backup_draw_odds
            ),
        }
    } else {
        StackResponseDecision {
            action: StackResponseAction::TapOutMainPhase,
            threat_probability,
            backup_draw_odds,
            urgency_score_bps,
            mana_to_hold: 0,
            rationale: format!(
                "Tap out proactively: risk={} < threshold={} (threat_p={:.3})",
                risk_score_bps, hold_threshold_bps, threat_probability
            ),
        }
    }
}

fn clamp_unit_finite(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_non_negative(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}
