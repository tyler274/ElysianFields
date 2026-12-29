//! Tactical 4-player Commander AI bot operating strictly on redacted [`PlayerTableView`].
//!
//! Includes:
//! - Smart London Mulligan evaluator (land ratio, early curve, ramp, bottom selection).
//! - Main-phase mana-curve sequencer (land drop -> ramp -> commander/threat -> hold interaction).
//! - Smart combat attacker & multi-blocker planner (lethal swings, evasion, menace, no suicidal blocks).
//! - Deterministic seeded SplitMix64 tie-breaking and in-character table-talk barks.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{CardView, ClientCommand, PublicSeatView, SessionPhase};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, BlockerDeclaration, CardKind, Color,
    CombatStep, CommanderStatus, KeywordAbility, ManaCost, ManaSymbol, ManaUnit, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};
use serde::{Deserialize, Serialize};

use crate::personality::{BarkSituation, BotPersonality};
use crate::threat::{
    PlayerTableView, TableThreatReport, ThreatContext, URGENT_COMMANDER_DAMAGE_THRESHOLD,
    estimate_open_mana, evaluate_table_threats, is_untapped_mana_source,
};

/// Decision emitted by [`SmartCommanderBot::choose_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotDecision {
    /// Concrete legal command ready for submission to `CommanderLiveSession`.
    pub command: ClientCommand,
    /// Concise tactical rationale explaining why this command was chosen.
    pub rationale: String,
    /// Highest-priority threat target considered during this decision, if any.
    pub threat_target: Option<PlayerId>,
    /// In-character table-talk bark accompanying the decision.
    pub bark: String,
}

/// Deterministic HSR-personality tactical Commander bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartCommanderBot {
    /// Seat ID controlled by this bot.
    pub seat: PlayerId,
    /// Character personality governing threat weights, curve sequencing, and barks.
    pub personality: BotPersonality,
    /// Public table-politics context (monarch, archenemy, truce deals).
    pub context: ThreatContext,
    rng_state: u64,
    decision_counter: u64,
}

impl SmartCommanderBot {
    /// Constructs a new bot seated at `seat` with `personality` and deterministic `seed`.
    #[must_use]
    pub const fn new(seat: PlayerId, personality: BotPersonality, seed: u64) -> Self {
        let salted = seed
            ^ ((seat.0 as u64).wrapping_mul(ef_core::prng::SPLITMIX_INCREMENT))
            ^ (personality as u64).wrapping_mul(ef_core::prng::SPLITMIX_MIX_1);
        Self {
            seat,
            personality,
            context: ThreatContext {
                monarch: None,
                archenemy: None,
                truce_partners: BTreeSet::new(),
            },
            rng_state: salted.wrapping_add(ef_core::prng::SPLITMIX_MIX_2),
            decision_counter: 0,
        }
    }

    /// Replaces the public political context (monarch, archenemy, truce deals).
    pub fn set_context(&mut self, context: ThreatContext) {
        self.context = context;
    }

    /// Picks the next tactical action strictly from the redacted `view`.
    ///
    /// Guarantees zero hidden-information peeking: opponent hands and library orders
    /// are neither passed in nor accessible.
    #[must_use]
    pub fn choose_action(&mut self, view: &PlayerTableView) -> BotDecision {
        self.decision_counter = self.decision_counter.saturating_add(1);

        match view.session_phase {
            SessionPhase::GameOver { .. } => self.make_decision(
                ClientCommand::PassPriority,
                "Match already ended".to_owned(),
                None,
                BarkSituation::Pass,
            ),
            SessionPhase::Mulligan => self.choose_mulligan(view),
            SessionPhase::ActiveGame => self.choose_active_game(view),
        }
    }

    fn choose_mulligan(&mut self, view: &PlayerTableView) -> BotDecision {
        let Some(me) = self.seat_view(view, self.seat) else {
            return self.make_decision(
                ClientCommand::PassPriority,
                "Seat missing from redacted view".to_owned(),
                None,
                BarkSituation::Pass,
            );
        };

        if me.has_kept_hand {
            return self.make_decision(
                ClientCommand::PassPriority,
                "Opening hand already kept; awaiting remaining seats".to_owned(),
                None,
                BarkSituation::Pass,
            );
        }

        let hand = &view.viewer_hand;
        let land_count = hand.iter().filter(|c| c.kind == CardKind::Land).count();
        let ramp_count = hand
            .iter()
            .filter(|c| c.kind != CardKind::Land && !c.mana_production.is_empty())
            .count();
        let early_plays = hand
            .iter()
            .filter(|c| c.kind != CardKind::Land && c.mana_cost.mana_value() <= 2)
            .count();
        let has_draw_or_interaction = hand.iter().any(|c| {
            c.timing == SpellTiming::Instant
                || matches!(c.spell_effect, Some(AbilityEffectKind::DrawCards(_)))
        });

        let profile = self.personality.profile();
        let land_ok = (profile.min_keep_lands..=profile.max_keep_lands).contains(&land_count)
            || (land_count == 2
                && profile.allow_two_land_with_early_play
                && (early_plays >= 1 || ramp_count >= 1));

        let curve_ok = match self.personality {
            BotPersonality::HertaComboControl => {
                (land_count >= 3
                    && (early_plays >= 1 || ramp_count >= 1 || has_draw_or_interaction))
                    || (land_count == 2 && (ramp_count >= 1 || has_draw_or_interaction))
            }
            BotPersonality::JingYuanTokenAggro => land_count >= 2 && early_plays >= 1,
            BotPersonality::BronyaTempoMidrange => {
                land_count >= 3 || (land_count == 2 && (early_plays >= 1 || ramp_count >= 1))
            }
            BotPersonality::AventurineHighRollPolitics => {
                (2..=5).contains(&land_count)
                    && (ramp_count >= 1 || early_plays >= 1 || land_count >= 3)
            }
            BotPersonality::StelleTrashPandaOpportunist => {
                (2..=5).contains(&land_count)
                    && (early_plays >= 1 || ramp_count >= 1 || land_count >= 3)
            }
        };

        // Always take the free first Commander mulligan on poor hands; force-keep at 3+ mulls.
        let should_keep = me.mulligans_taken >= 3
            || (me.mulligans_taken == 2 && (2..=5).contains(&land_count))
            || (land_ok && curve_ok);

        if should_keep {
            let bottom_card_ids =
                self.choose_london_bottoms(hand, me.awaiting_bottom_count, land_count);
            let bottom_n = bottom_card_ids.len();
            self.make_decision(
                ClientCommand::KeepHand { bottom_card_ids },
                format!(
                    "Keep {}-card hand ({land_count} lands, {ramp_count} ramp, {early_plays} early plays; bottom {bottom_n})",
                    hand.len()
                ),
                None,
                BarkSituation::MulliganKeep,
            )
        } else {
            self.make_decision(
                ClientCommand::Mulligan,
                format!(
                    "Mulligan #{}: {land_count} lands, {ramp_count} ramp, {early_plays} early plays below {} threshold",
                    me.mulligans_taken + 1,
                    self.personality.slug()
                ),
                None,
                BarkSituation::MulliganShip,
            )
        }
    }

    fn choose_london_bottoms(
        &self,
        hand: &[CardView],
        bottom_needed: usize,
        land_count: usize,
    ) -> Vec<ObjectId> {
        if bottom_needed == 0 {
            return Vec::new();
        }

        let mut remaining_lands = land_count;
        let mut ranked: Vec<(i32, ObjectId, bool)> = hand
            .iter()
            .map(|card| {
                let is_land = card.kind == CardKind::Land;
                let mv = i32::try_from(card.mana_cost.mana_value()).unwrap_or(i32::MAX);
                let is_ramp = card.kind != CardKind::Land && !card.mana_production.is_empty();
                let is_keep_instant = self.personality == BotPersonality::HertaComboControl
                    && card.timing == SpellTiming::Instant;
                // Higher score = bottom first.
                let ship_score = if is_land {
                    if remaining_lands > 4 { 400 } else { -500 }
                } else if is_ramp {
                    -300
                } else if is_keep_instant {
                    -150
                } else {
                    mv * 50
                };
                if is_land && remaining_lands > 4 {
                    remaining_lands = remaining_lands.saturating_sub(1);
                }
                (ship_score, card.object_id, is_land)
            })
            .collect();

        // Ensure we don't accidentally bottom all lands if bottom_needed is large.
        ranked.sort_by_key(|&(score, id, _)| (std::cmp::Reverse(score), id.0));
        ranked
            .into_iter()
            .take(bottom_needed)
            .map(|(_, id, _)| id)
            .collect()
    }

    fn choose_active_game(&mut self, view: &PlayerTableView) -> BotDecision {
        let threat_report =
            evaluate_table_threats(self.seat, self.personality, view, &self.context);
        let threat_target = threat_report.highest_threat;

        // 1. Defending blocker declaration takes precedence during DeclareBlockers.
        if view.phase == Phase::Combat(CombatStep::DeclareBlockers)
            && view.combat.awaiting_blockers_from.contains(&self.seat)
        {
            let declarations = self.plan_blockers(view);
            let count = declarations.len();
            return self.make_decision(
                ClientCommand::DeclareBlockers { declarations },
                format!("Declared {count} tactical blocker(s) against incoming combat"),
                threat_target,
                BarkSituation::Block,
            );
        }

        // 2. If we don't hold priority, pass safely.
        if view.priority_player != Some(self.seat) {
            return self.make_decision(
                ClientCommand::PassPriority,
                "Not priority holder".to_owned(),
                threat_target,
                BarkSituation::Pass,
            );
        }

        let Some(me) = self.seat_view(view, self.seat) else {
            return self.make_decision(
                ClientCommand::PassPriority,
                "Seat missing from redacted view".to_owned(),
                threat_target,
                BarkSituation::Pass,
            );
        };

        let stack_empty = view.stack_top_to_bottom.is_empty();
        let is_my_main = view.active_player == self.seat
            && stack_empty
            && matches!(view.phase, Phase::PrecombatMain | Phase::PostcombatMain);

        // 3. Main-phase mana-curve sequencer: Land -> Ramp -> Commander/Threat -> Hold Interaction.
        if is_my_main {
            if let Some(land_decision) = self.choose_land_drop(view, me, threat_target) {
                return land_decision;
            }

            if let Some(spell_decision) = self.choose_main_phase_spell(view, me, &threat_report) {
                return spell_decision;
            }
        }

        // 4. Combat: smart attacker planner (executes lethal swings, avoids suicidal attacks).
        let can_declare_attackers = view
            .legal_actions
            .iter()
            .any(|a| a.action_kind == "declare_attackers");
        if view.active_player == self.seat
            && view.phase == Phase::Combat(CombatStep::DeclareAttackers)
            && can_declare_attackers
        {
            let (declarations, is_lethal, attack_rationale) =
                self.plan_attackers(view, me, &threat_report);
            if !declarations.is_empty() {
                let bark_kind = if is_lethal {
                    BarkSituation::Lethal
                } else {
                    BarkSituation::Attack
                };
                return self.make_decision(
                    ClientCommand::DeclareAttackers { declarations },
                    attack_rationale,
                    threat_target,
                    bark_kind,
                );
            }
        }

        // 5. Instant-speed interaction or end-step value.
        if let Some(instant_decision) = self.choose_instant_action(view, me, &threat_report) {
            return instant_decision;
        }

        let holding_instant = view.viewer_hand.iter().any(|c| {
            c.kind != CardKind::Land
                && c.timing == SpellTiming::Instant
                && can_afford_cost(me, &c.mana_cost)
        });
        let bark_kind = if holding_instant {
            BarkSituation::HoldMana
        } else {
            BarkSituation::Pass
        };
        let rationale = if holding_instant {
            "Holding open mana for instant-speed interaction".to_owned()
        } else {
            "No favorable proactive play; passing priority".to_owned()
        };
        self.make_decision(
            ClientCommand::PassPriority,
            rationale,
            threat_target,
            bark_kind,
        )
    }

    fn choose_land_drop(
        &mut self,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threat_target: Option<PlayerId>,
    ) -> Option<BotDecision> {
        if me.land_drops_used >= me.max_land_drops {
            return None;
        }

        // Tally colors needed by spells currently in hand.
        let mut needed_colors: BTreeMap<Color, i32> = BTreeMap::new();
        for card in &view.viewer_hand {
            if card.kind == CardKind::Land {
                continue;
            }
            for sym in &card.mana_cost.symbols {
                match *sym {
                    ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                        *needed_colors.entry(c).or_insert(0) += 2;
                    }
                    ManaSymbol::Hybrid(a, b) => {
                        *needed_colors.entry(a).or_insert(0) += 1;
                        *needed_colors.entry(b).or_insert(0) += 1;
                    }
                    ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => {}
                }
            }
        }

        let mut lands: Vec<(i32, ObjectId, String)> = view
            .viewer_hand
            .iter()
            .filter(|c| c.kind == CardKind::Land)
            .map(|land| {
                let fixing_bonus = i32::try_from(land.mana_production.len())
                    .unwrap_or(i32::MAX)
                    .saturating_mul(20);
                let color_match: i32 = land
                    .mana_production
                    .iter()
                    .map(|c| needed_colors.get(c).copied().unwrap_or(0))
                    .fold(0i32, i32::saturating_add);
                let jitter = self.jitter_bps(10) as i32;
                (
                    fixing_bonus
                        .saturating_add(color_match)
                        .saturating_add(jitter),
                    land.object_id,
                    land.name.clone(),
                )
            })
            .collect();

        lands.sort_by_key(|&(score, id, _)| (std::cmp::Reverse(score), id.0));
        let (_, land_id, land_name) = lands.into_iter().next()?;
        Some(self.make_decision(
            ClientCommand::PlayLand { object_id: land_id },
            format!("Played land drop {land_name} to advance mana curve"),
            threat_target,
            BarkSituation::CastSpell,
        ))
    }

    fn choose_main_phase_spell(
        &mut self,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threats: &TableThreatReport,
    ) -> Option<BotDecision> {
        let profile = self.personality.profile();
        let open_mana = estimate_open_mana(me);
        let threat_target = threats.highest_threat;

        // Determine if this personality wants to hold up instant-speed interaction right now.
        let best_instant_reserve = self.desired_interaction_reserve(view, me, threats);

        struct Candidate {
            score: i64,
            object_id: ObjectId,
            targets: Vec<ActionTarget>,
            from_command_zone: bool,
            label: String,
            bark: BarkSituation,
        }

        let mut candidates: Vec<Candidate> = Vec::new();

        // Candidate A: Commander(s) in command zone.
        for cmd in &me.command_zone {
            if cmd.owner != self.seat || cmd.commander_status != CommanderStatus::Commander {
                continue;
            }
            let tax = me
                .commander_tax
                .get(&cmd.object_id.0.to_string())
                .copied()
                .unwrap_or(0);
            let total_cost = cmd.mana_cost.with_additional_generic(tax);
            if !can_afford_cost(me, &total_cost) {
                continue;
            }
            let mv = total_cost.mana_value();
            let leftover = open_mana.saturating_sub(mv);
            let mut score = profile.commander_priority_bps + i64::from(mv) * 45;
            if let Some((p, t)) = cmd.power_toughness {
                score += i64::from(p) * 35 + i64::from(t) * 15;
            }
            if best_instant_reserve > 0 && leftover < best_instant_reserve {
                score -= profile.instant_hold_reserve_bps;
            }
            score += self.jitter_bps(profile.chaos_jitter_bps);
            candidates.push(Candidate {
                score,
                object_id: cmd.object_id,
                targets: Vec::new(),
                from_command_zone: true,
                label: format!("Cast commander {} (tax +{tax})", cmd.name),
                bark: BarkSituation::CastCommander,
            });
        }

        // Candidate B: Non-land spells in hand.
        for card in &view.viewer_hand {
            if card.kind == CardKind::Land {
                continue;
            }
            if !can_afford_cost(me, &card.mana_cost) {
                continue;
            }

            // Control personalities avoid wasting instant-speed removal/draw on their own main phase
            // unless there is an urgent threat or they are overflowing mana.
            if card.timing == SpellTiming::Instant
                && self.personality == BotPersonality::HertaComboControl
                && !matches!(card.spell_effect, Some(AbilityEffectKind::DrawCards(_)))
            {
                let urgent_opp = !threats.urgent_commander_threats.is_empty();
                if !urgent_opp {
                    continue;
                }
            }

            let Some(targets) = self.choose_spell_targets(card, view, me, threats) else {
                continue;
            };

            let mv = card.mana_cost.mana_value();
            let leftover = open_mana.saturating_sub(mv);

            let mut score = match card.kind {
                CardKind::Artifact if !card.mana_production.is_empty() => {
                    profile.ramp_priority_bps + 220
                }
                CardKind::Artifact => profile.ramp_priority_bps,
                CardKind::Creature => {
                    let (p, t) = card.power_toughness.unwrap_or((1, 1));
                    let haste_bonus = if card.keywords.contains(&KeywordAbility::Haste)
                        && view.phase == Phase::PrecombatMain
                    {
                        260
                    } else {
                        0
                    };
                    profile.creature_priority_bps
                        + i64::from(p) * 55
                        + i64::from(t) * 20
                        + haste_bonus
                }
                CardKind::Instant | CardKind::Sorcery => match card.spell_effect {
                    Some(AbilityEffectKind::DrawCards(n)) => {
                        profile.draw_priority_bps + i64::from(n) * 140
                    }
                    Some(AbilityEffectKind::DestroyTarget) => profile.removal_priority_bps + 120,
                    Some(AbilityEffectKind::DealDamage(n)) => {
                        let lethal_bonus = if self.is_lethal_burn(view, n, &targets) {
                            3_000
                        } else {
                            0
                        };
                        profile.removal_priority_bps + i64::from(n) * 40 + lethal_bonus
                    }
                    Some(AbilityEffectKind::GainLife(n)) => {
                        if me.life <= 20 {
                            950 + i64::from(n) * 50
                        } else {
                            450 + i64::from(n) * 15
                        }
                    }
                    Some(AbilityEffectKind::AddPlusOneCounter) => 850,
                    _ => 650,
                },
                _ => 600,
            };

            // Curve efficiency: reward spending available mana cleanly.
            if leftover == 0 {
                score += 180;
            }
            if best_instant_reserve > 0 && leftover < best_instant_reserve {
                score -= profile.instant_hold_reserve_bps;
            }
            // Opportunistic bonus: Stelle jumps on tapped-out opponents with burn/threats.
            if self.personality == BotPersonality::StelleTrashPandaOpportunist
                && let Some(t_pid) = threat_target
                && threats
                    .scores
                    .iter()
                    .find(|s| s.player == t_pid)
                    .is_some_and(|s| s.open_mana == 0)
            {
                score += 250;
            }

            score += self.jitter_bps(profile.chaos_jitter_bps);
            let bark = if matches!(card.spell_effect, Some(AbilityEffectKind::DealDamage(n)) if self.is_lethal_burn(view, n, &targets))
            {
                BarkSituation::Lethal
            } else {
                BarkSituation::CastSpell
            };
            candidates.push(Candidate {
                score,
                object_id: card.object_id,
                targets,
                from_command_zone: false,
                label: format!("Cast {} (MV {mv})", card.name),
                bark,
            });
        }

        candidates.sort_by_key(|c| (std::cmp::Reverse(c.score), c.object_id.0));
        let best = candidates.into_iter().next()?;
        if best.score < 200 && best_instant_reserve > 0 {
            return None;
        }

        Some(self.make_decision(
            ClientCommand::AutoTapAndCast {
                object_id: best.object_id,
                targets: best.targets,
                from_command_zone: best.from_command_zone,
            },
            best.label,
            threat_target,
            best.bark,
        ))
    }

    fn choose_instant_action(
        &mut self,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threats: &TableThreatReport,
    ) -> Option<BotDecision> {
        let threat_target = threats.highest_threat;
        let opp_spell_on_stack = view
            .stack_top_to_bottom
            .first()
            .is_some_and(|item| item.controller != self.seat && item.is_spell);
        let is_end_step_of_other = view.active_player != self.seat
            && matches!(view.phase, Phase::Ending(ef_mtg_rules::EndingStep::End));
        let urgency_now = opp_spell_on_stack
            || is_end_step_of_other
            || view.phase == Phase::Combat(CombatStep::DeclareBlockers)
            || !threats.urgent_commander_threats.is_empty();

        if !urgency_now {
            return None;
        }

        let mut candidates: Vec<(i64, ObjectId, Vec<ActionTarget>, String, BarkSituation)> =
            Vec::new();

        for card in &view.viewer_hand {
            if card.kind == CardKind::Land || card.timing != SpellTiming::Instant {
                continue;
            }
            if !can_afford_cost(me, &card.mana_cost) {
                continue;
            }
            let Some(targets) = self.choose_spell_targets(card, view, me, threats) else {
                continue;
            };
            let score = match card.target_requirement {
                TargetRequirement::StackItem if opp_spell_on_stack => 1_800,
                TargetRequirement::StackItem => continue,
                _ => match card.spell_effect {
                    Some(AbilityEffectKind::DestroyTarget) => 1_300,
                    Some(AbilityEffectKind::DrawCards(n)) => 1_050 + i64::from(n) * 120,
                    Some(AbilityEffectKind::DealDamage(n)) => {
                        if self.is_lethal_burn(view, n, &targets) {
                            2_500
                        } else if is_end_step_of_other {
                            950
                        } else {
                            600
                        }
                    }
                    Some(AbilityEffectKind::GainLife(_)) if me.life <= 20 => 1_000,
                    Some(AbilityEffectKind::AddPlusOneCounter) if is_end_step_of_other => 800,
                    _ if is_end_step_of_other => 700,
                    _ => continue,
                },
            };
            let bark = if matches!(card.spell_effect, Some(AbilityEffectKind::DealDamage(n)) if self.is_lethal_burn(view, n, &targets))
            {
                BarkSituation::Lethal
            } else {
                BarkSituation::CastSpell
            };
            candidates.push((
                score,
                card.object_id,
                targets,
                format!("Instant-speed cast {}", card.name),
                bark,
            ));
        }

        candidates.sort_by_key(|&(score, id, _, _, _)| (std::cmp::Reverse(score), id.0));
        let (_, object_id, targets, label, bark) = candidates.into_iter().next()?;
        Some(self.make_decision(
            ClientCommand::AutoTapAndCast {
                object_id,
                targets,
                from_command_zone: false,
            },
            label,
            threat_target,
            bark,
        ))
    }

    fn desired_interaction_reserve(
        &self,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threats: &TableThreatReport,
    ) -> u32 {
        let profile = self.personality.profile();
        if profile.hold_mana_for_interaction_pct == 0 {
            return 0;
        }
        // Only hold mana if we actually have an affordable instant and an opponent has meaningful board/threat.
        let cheapest_instant = view
            .viewer_hand
            .iter()
            .filter(|c| {
                c.kind != CardKind::Land
                    && c.timing == SpellTiming::Instant
                    && can_afford_cost(me, &c.mana_cost)
                    && !matches!(c.spell_effect, Some(AbilityEffectKind::DrawCards(_)))
            })
            .map(|c| c.mana_cost.mana_value())
            .min();
        let Some(mv) = cheapest_instant else {
            return 0;
        };
        let opponent_threat_exists = threats
            .scores
            .iter()
            .any(|s| s.board_power >= 3 || s.commander_on_battlefield || s.urgent_commander_damage);
        if opponent_threat_exists || self.personality == BotPersonality::HertaComboControl {
            mv
        } else {
            0
        }
    }

    fn choose_spell_targets(
        &self,
        card: &CardView,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threats: &TableThreatReport,
    ) -> Option<Vec<ActionTarget>> {
        match card.target_requirement {
            TargetRequirement::None => Some(Vec::new()),
            TargetRequirement::Opponent => threats
                .highest_threat
                .map(|pid| vec![ActionTarget::Player(pid)]),
            TargetRequirement::AnyPlayer => {
                if matches!(card.spell_effect, Some(AbilityEffectKind::GainLife(_))) {
                    return Some(vec![ActionTarget::Player(self.seat)]);
                }
                if let Some(AbilityEffectKind::DealDamage(dmg)) = card.spell_effect {
                    // Lethal burn beats raw threat ranking.
                    if let Some(lethal_pid) = view
                        .seats
                        .iter()
                        .filter(|s| s.player != self.seat && s.status == PlayerStatus::Active)
                        .find(|s| i64::from(s.life) <= i64::from(dmg))
                        .map(|s| s.player)
                    {
                        return Some(vec![ActionTarget::Player(lethal_pid)]);
                    }
                }
                threats
                    .highest_threat
                    .map(|pid| vec![ActionTarget::Player(pid)])
            }
            TargetRequirement::Creature | TargetRequirement::AnyPermanent => {
                if matches!(
                    card.spell_effect,
                    Some(AbilityEffectKind::AddPlusOneCounter)
                ) {
                    // Buff our OWN best creature (commander or evasive threat).
                    let best_own = me
                        .battlefield
                        .iter()
                        .filter(|c| c.kind == CardKind::Creature)
                        .max_by_key(|c| (creature_value(c), std::cmp::Reverse(c.object_id.0)))?;
                    Some(vec![ActionTarget::Permanent(best_own.object_id)])
                } else {
                    // Remove strongest creature belonging to highest-threat opponent first.
                    let target = best_removal_target(view, self.seat, threats)?;
                    Some(vec![ActionTarget::Permanent(target)])
                }
            }
            TargetRequirement::StackItem => {
                if view
                    .stack_top_to_bottom
                    .first()
                    .is_some_and(|item| item.controller != self.seat)
                {
                    Some(vec![ActionTarget::StackItem(
                        view.stack_top_to_bottom.len() - 1,
                    )])
                } else {
                    None
                }
            }
        }
    }

    fn plan_attackers(
        &self,
        view: &PlayerTableView,
        me: &PublicSeatView,
        threats: &TableThreatReport,
    ) -> (Vec<AttackerDeclaration>, bool, String) {
        let eligible_attackers: Vec<&CardView> = me
            .battlefield
            .iter()
            .filter(|c| is_eligible_attacker(c))
            .collect();
        if eligible_attackers.is_empty() || threats.scores.is_empty() {
            return (Vec::new(), false, "No eligible attackers".to_owned());
        }

        // 1. Check for a guaranteed or high-probability lethal swing on ANY active opponent.
        if let Some((lethal_target, lethal_attackers, reason)) =
            self.find_lethal_swing(view, &eligible_attackers, threats)
        {
            let decls = lethal_attackers
                .into_iter()
                .map(|attacker| AttackerDeclaration {
                    attacker,
                    defender: lethal_target,
                })
                .collect();
            return (decls, true, reason);
        }

        // 2. Otherwise pick safe/favorable attacks weighted by personality & threat score.
        let profile = self.personality.profile();
        let my_life = me.life;
        let max_opp_crackback: i32 = threats
            .scores
            .iter()
            .map(|s| s.board_power)
            .max()
            .unwrap_or(0);

        let mut declarations = Vec::new();
        let mut kept_for_defense = 0usize;
        let defense_needed = if my_life <= max_opp_crackback && max_opp_crackback >= 4 {
            match self.personality {
                BotPersonality::HertaComboControl => 2,
                BotPersonality::BronyaTempoMidrange => 1,
                _ => 0,
            }
        } else {
            0
        };

        for attacker in &eligible_attackers {
            let has_vigilance = attacker.keywords.contains(&KeywordAbility::Vigilance);
            let is_commander = attacker.commander_status == CommanderStatus::Commander;
            let (ap, at) = attacker.power_toughness.unwrap_or((0, 0));

            // Keep non-vigilance blockers back when crackback threatens lethal life loss.
            if !has_vigilance && kept_for_defense < defense_needed && !is_commander {
                kept_for_defense += 1;
                continue;
            }

            // Rank candidate defenders for THIS specific attacker (favor open/favorable lanes + high threat).
            let mut defender_choices: Vec<(i64, PlayerId, bool)> = threats
                .scores
                .iter()
                .filter_map(|score| {
                    let opp = self.seat_view(view, score.player)?;
                    let blockers: Vec<&CardView> = opp
                        .battlefield
                        .iter()
                        .filter(|c| is_eligible_blocker_for(c, attacker))
                        .collect();

                    let is_suicidal = is_suicidal_attack(attacker, &blockers);
                    if is_suicidal {
                        // Never throw high-value creatures or commanders into guaranteed unfavorable deaths.
                        let cheap_token = ap <= 2
                            && at <= 2
                            && !is_commander
                            && !attacker.keywords.contains(&KeywordAbility::Flying);
                        let allow_trade = cheap_token && profile.aggression_bps >= 8_000;
                        if !allow_trade {
                            return None;
                        }
                    }

                    let mut lane_score = score.total_bps;
                    if blockers.is_empty() {
                        lane_score += 2_000;
                    }
                    if has_vigilance {
                        lane_score += 900;
                    }
                    if self.personality == BotPersonality::StelleTrashPandaOpportunist
                        && score.open_mana == 0
                    {
                        lane_score += 2_500;
                    }
                    if self.personality == BotPersonality::AventurineHighRollPolitics
                        && self.context.monarch == Some(opp.player)
                    {
                        lane_score += 3_000;
                    }
                    if is_commander {
                        let cmd_dmg_already = view
                            .commander_damage_entries
                            .iter()
                            .find(|e| {
                                e.defender == opp.player
                                    && e.commander_object_id == attacker.object_id
                            })
                            .map_or(0, |e| e.damage);
                        lane_score += i64::from(cmd_dmg_already) * 180;
                    }
                    if is_suicidal {
                        lane_score -= 4_000;
                    }

                    Some((lane_score, opp.player, blockers.is_empty()))
                })
                .collect();

            defender_choices.sort_by_key(|&(s, pid, _)| (std::cmp::Reverse(s), pid.0));
            let Some(&(best_lane_score, defender, is_open)) = defender_choices.first() else {
                continue;
            };

            // Conservative personalities pass up low-value tapped attacks into blocked boards.
            let should_swing = is_open
                || has_vigilance
                || is_commander
                || attacker.keywords.contains(&KeywordAbility::Flying)
                || attacker.keywords.contains(&KeywordAbility::Deathtouch)
                || profile.aggression_bps >= 6_500
                || best_lane_score >= 3_000;

            if should_swing {
                declarations.push(AttackerDeclaration {
                    attacker: attacker.object_id,
                    defender,
                });
            }
        }

        let count = declarations.len();
        let rationale = format!(
            "Declared {count} tactical non-suicidal attacker(s) under {} policy",
            self.personality.slug()
        );
        (declarations, false, rationale)
    }

    fn find_lethal_swing(
        &self,
        view: &PlayerTableView,
        attackers: &[&CardView],
        threats: &TableThreatReport,
    ) -> Option<(PlayerId, Vec<ObjectId>, String)> {
        // Check each opponent in descending threat order for either lethal life damage
        // OR lethal 21-point commander damage.
        for score in &threats.scores {
            let Some(opp) = self.seat_view(view, score.player) else {
                continue;
            };
            let opp_blockers: Vec<&CardView> = opp
                .battlefield
                .iter()
                .filter(|c| c.kind == CardKind::Creature && !c.tapped)
                .collect();

            // Check single-commander lethal (21 commander damage).
            for att in attackers {
                if att.commander_status != CommanderStatus::Commander {
                    continue;
                }
                let legal_blockers = opp_blockers
                    .iter()
                    .filter(|b| is_eligible_blocker_for(b, att))
                    .count();
                let unblockable_cmd = legal_blockers == 0
                    || (att.keywords.contains(&KeywordAbility::Menace) && legal_blockers < 2);
                if unblockable_cmd {
                    let prior = view
                        .commander_damage_entries
                        .iter()
                        .find(|e| {
                            e.defender == opp.player && e.commander_object_id == att.object_id
                        })
                        .map_or(0, |e| e.damage);
                    let dmg = att.power_toughness.map_or(0, |(p, _)| p.max(0) as u32);
                    let hit = dmg;
                    if prior.saturating_add(hit) >= 21 {
                        return Some((
                            opp.player,
                            vec![att.object_id],
                            format!(
                                "Lethal commander damage swing on {} ({prior}+{hit} >= 21)",
                                opp.player
                            ),
                        ));
                    }
                }
            }

            // Compute guaranteed unblocked damage by greedily assigning defender's best blockers
            // against our highest-power eligible attackers.
            let mut sorted_atts = attackers.to_vec();
            sorted_atts.sort_by_key(|a| {
                let p = combat_damage_potential(a);
                (std::cmp::Reverse(p), a.object_id.0)
            });

            let mut available_blockers: Vec<bool> = vec![true; opp_blockers.len()];
            let mut unblocked_damage = 0i32;
            let mut swing_ids = Vec::new();
            for att in sorted_atts {
                let p = combat_damage_potential(att);
                if p <= 0 {
                    continue;
                }
                swing_ids.push(att.object_id);
                let eligible_idxs: Vec<usize> = opp_blockers
                    .iter()
                    .enumerate()
                    .filter(|(i, b)| available_blockers[*i] && is_eligible_blocker_for(b, att))
                    .map(|(i, _)| i)
                    .collect();

                let needed = if att.keywords.contains(&KeywordAbility::Menace) {
                    2
                } else {
                    1
                };
                if eligible_idxs.len() >= needed {
                    for idx in eligible_idxs.into_iter().take(needed) {
                        available_blockers[idx] = false;
                    }
                    // Trample excess is ignored conservatively to guarantee true lethal.
                } else {
                    unblocked_damage = unblocked_damage.saturating_add(p);
                }
            }

            if opp.life > 0 && unblocked_damage >= opp.life {
                return Some((
                    opp.player,
                    swing_ids,
                    format!(
                        "Lethal swing recognized on {} ({unblocked_damage} unblocked >= {} life)",
                        opp.player, opp.life
                    ),
                ));
            }
        }
        None
    }

    fn plan_blockers(&self, view: &PlayerTableView) -> Vec<BlockerDeclaration> {
        let Some(me) = self.seat_view(view, self.seat) else {
            return Vec::new();
        };

        let incoming_ids: Vec<ObjectId> = view
            .combat
            .attackers
            .iter()
            .filter(|d| d.defender == self.seat)
            .map(|d| d.attacker)
            .collect();
        if incoming_ids.is_empty() {
            return Vec::new();
        }

        let mut incoming_cards: Vec<&CardView> = incoming_ids
            .iter()
            .filter_map(|id| find_public_card(view, *id))
            .collect();

        // Sort incoming attackers by threat: lethal commander damage first, then combat damage potential.
        incoming_cards.sort_by_key(|att| {
            let cmd_lethal = is_incoming_commander_lethal(view, self.seat, att);
            let dmg = combat_damage_potential(att);
            let is_cmd = att.commander_status == CommanderStatus::Commander;
            (
                std::cmp::Reverse(cmd_lethal),
                std::cmp::Reverse(is_cmd),
                std::cmp::Reverse(dmg),
                att.object_id.0,
            )
        });

        let total_incoming: i32 = incoming_cards
            .iter()
            .map(|c| combat_damage_potential(c))
            .sum();
        let incoming_is_lethal = total_incoming >= me.life;

        let mut blockers: Vec<&CardView> = me
            .battlefield
            .iter()
            .filter(|c| c.kind == CardKind::Creature && !c.tapped)
            .collect();
        // Weakest/lowest-value blockers first so we trade up and preserve high-value pieces.
        blockers.sort_by_key(|c| (creature_value(c), c.object_id.0));

        let mut used = vec![false; blockers.len()];
        let mut declarations = Vec::new();
        let mut unblocked_damage_remaining = total_incoming;

        for att in incoming_cards {
            let (ap, at) = att.power_toughness.unwrap_or((0, 0));
            let att_dmg = combat_damage_potential(att);
            let att_value = creature_value(att);
            let att_menace = att.keywords.contains(&KeywordAbility::Menace);
            let att_deathtouch = att.keywords.contains(&KeywordAbility::Deathtouch);
            let att_first = att.keywords.contains(&KeywordAbility::FirstStrike);
            let cmd_dmg_urgent = is_incoming_commander_lethal(view, self.seat, att)
                || prior_commander_damage(view, self.seat, att.object_id)
                    .saturating_add(att_dmg.max(0) as u32)
                    >= URGENT_COMMANDER_DAMAGE_THRESHOLD;
            let must_stop = incoming_is_lethal && unblocked_damage_remaining >= me.life;

            let eligible: Vec<(usize, &CardView)> = blockers
                .iter()
                .enumerate()
                .filter(|(i, b)| !used[*i] && is_eligible_blocker_for(b, att))
                .map(|(i, &b)| (i, b))
                .collect();

            if att_menace {
                if eligible.len() < 2 {
                    continue;
                }
                // Try finding a favorable double-block (kills attacker, <= 1 blocker dies) or emergency stop.
                let mut best_pair: Option<(i32, usize, usize)> = None;
                for i in 0..eligible.len() {
                    for j in (i + 1)..eligible.len() {
                        let (i1, b1) = eligible[i];
                        let (i2, b2) = eligible[j];
                        let (p1, t1) = b1.power_toughness.unwrap_or((0, 0));
                        let (p2, t2) = b2.power_toughness.unwrap_or((0, 0));
                        let kills_att = p1.saturating_add(p2) >= at
                            || b1.keywords.contains(&KeywordAbility::Deathtouch)
                            || b2.keywords.contains(&KeywordAbility::Deathtouch);
                        let both_die = p1.saturating_add(p2) > 0
                            && (ap >= t1.saturating_add(t2) || att_deathtouch)
                            && !b1.keywords.contains(&KeywordAbility::FirstStrike)
                            && !b2.keywords.contains(&KeywordAbility::FirstStrike);
                        let pair_val = creature_value(b1).saturating_add(creature_value(b2));
                        let score = if kills_att && !both_die {
                            300i32.saturating_sub(pair_val / 20)
                        } else if must_stop || cmd_dmg_urgent {
                            150i32.saturating_sub(pair_val / 20)
                        } else if kills_att && att_value >= pair_val {
                            200i32.saturating_sub(pair_val / 20)
                        } else {
                            continue;
                        };
                        if best_pair.is_none_or(|(best_s, _, _)| score > best_s) {
                            best_pair = Some((score, i1, i2));
                        }
                    }
                }
                if let Some((_, i1, i2)) = best_pair {
                    used[i1] = true;
                    used[i2] = true;
                    declarations.push(BlockerDeclaration {
                        blocker: blockers[i1].object_id,
                        attacker: att.object_id,
                    });
                    declarations.push(BlockerDeclaration {
                        blocker: blockers[i2].object_id,
                        attacker: att.object_id,
                    });
                    unblocked_damage_remaining = unblocked_damage_remaining.saturating_sub(att_dmg);
                }
                continue;
            }

            // Single-blocker tiers (strictly avoids suicidal blocks unless preventing lethal/urgent loss).
            // Tier 1: Clean eat (blocker survives, attacker dies).
            let clean_eat = eligible.iter().copied().find(|&(_, b)| {
                let (bp, bt) = b.power_toughness.unwrap_or((0, 0));
                let b_first = b.keywords.contains(&KeywordAbility::FirstStrike);
                let b_dt = b.keywords.contains(&KeywordAbility::Deathtouch);
                let kills_att = bp >= at || b_dt;
                let survives = (b_first && !att_first && kills_att) || (!att_deathtouch && bt > ap);
                kills_att && survives
            });
            // Tier 2: Safe wall / fog (blocker survives, attacker bounces).
            let safe_wall = if att_dmg >= 2 && !att_deathtouch {
                eligible.iter().copied().find(|&(_, b)| {
                    let (_, bt) = b.power_toughness.unwrap_or((0, 0));
                    bt > ap
                })
            } else {
                None
            };
            // Tier 3: Favorable trade (both die, attacker >= blocker value or deathtouch trade up).
            let favorable_trade = eligible.iter().copied().find(|&(_, b)| {
                let (bp, _) = b.power_toughness.unwrap_or((0, 0));
                let kills_att = bp >= at || b.keywords.contains(&KeywordAbility::Deathtouch);
                kills_att
                    && (att_value >= creature_value(b)
                        || att.commander_status == CommanderStatus::Commander
                        || b.keywords.contains(&KeywordAbility::Deathtouch))
            });
            // Tier 4: Emergency chump block ONLY when facing lethal, urgent commander damage, or critical life.
            let emergency_chump = if must_stop || cmd_dmg_urgent || (me.life <= 10 && att_dmg >= 4)
            {
                eligible.first().copied()
            } else {
                None
            };

            if let Some((idx, blocker)) = clean_eat
                .or(safe_wall)
                .or(favorable_trade)
                .or(emergency_chump)
            {
                used[idx] = true;
                declarations.push(BlockerDeclaration {
                    blocker: blocker.object_id,
                    attacker: att.object_id,
                });
                unblocked_damage_remaining = unblocked_damage_remaining.saturating_sub(att_dmg);
            }
        }

        declarations
    }

    fn is_lethal_burn(&self, view: &PlayerTableView, dmg: u32, targets: &[ActionTarget]) -> bool {
        matches!(
            targets.first(),
            Some(ActionTarget::Player(pid))
                if *pid != self.seat
                    && self
                        .seat_view(view, *pid)
                        .is_some_and(|s| {
                            s.status == PlayerStatus::Active
                                && i64::from(s.life) <= i64::from(dmg)
                        })
        )
    }

    fn seat_view<'a>(
        &self,
        view: &'a PlayerTableView,
        pid: PlayerId,
    ) -> Option<&'a PublicSeatView> {
        view.seats.iter().find(|s| s.player == pid)
    }

    fn next_u64(&mut self) -> u64 {
        let mut rng = ef_core::prng::SplitMix64::new(self.rng_state);
        let value = rng.next_u64();
        self.rng_state = rng.state();
        value
    }

    fn jitter_bps(&mut self, amplitude: i64) -> i64 {
        if amplitude <= 0 {
            return 0;
        }
        let span = (amplitude as u64).saturating_mul(2).saturating_add(1);
        let raw = self.next_u64() % span;
        (raw as i64).saturating_sub(amplitude)
    }

    fn pick_bark(&mut self, situation: BarkSituation) -> String {
        let pool = self.personality.barks_for(situation);
        if pool.is_empty() {
            return String::new();
        }
        let idx = (self.next_u64() as usize) % pool.len();
        pool[idx].to_owned()
    }

    fn make_decision(
        &mut self,
        command: ClientCommand,
        rationale: String,
        threat_target: Option<PlayerId>,
        situation: BarkSituation,
    ) -> BotDecision {
        let bark = self.pick_bark(situation);
        BotDecision {
            command,
            rationale,
            threat_target,
            bark,
        }
    }
}

/// Checks conservatively whether `seat`'s visible untapped mana sources and floating pool
/// can pay `cost`, matching `CommanderLiveSession`'s single-color-first auto-tap planner.
#[must_use]
pub fn can_afford_cost(seat: &PublicSeatView, cost: &ManaCost) -> bool {
    let pool = seat.mana_pool;
    let mut avail_total = pool.total();
    let mut color_counts: BTreeMap<Color, u32> = BTreeMap::new();
    for color in Color::ALL {
        let _ = color_counts.insert(color, pool.amount(ManaUnit::Colored(color)));
    }

    let mut untapped_sources: Vec<Vec<Color>> = seat
        .battlefield
        .iter()
        .filter(|card| is_untapped_mana_source(card))
        .map(|card| card.mana_production.clone())
        .collect();
    untapped_sources.sort_by_key(Vec::len);

    avail_total =
        avail_total.saturating_add(u32::try_from(untapped_sources.len()).unwrap_or(u32::MAX));
    if avail_total < cost.mana_value() {
        return false;
    }

    let mut used = vec![false; untapped_sources.len()];
    for &sym in &cost.symbols {
        let color = match sym {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => c,
            ManaSymbol::Hybrid(a, b) => {
                if color_counts.get(&a).copied().unwrap_or(0) > 0 {
                    a
                } else {
                    b
                }
            }
            ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => continue,
        };
        let entry = color_counts.entry(color).or_insert(0);
        if *entry > 0 {
            *entry -= 1;
            continue;
        }
        if let Some((idx, _)) = untapped_sources
            .iter()
            .enumerate()
            .find(|(idx, cols)| !used[*idx] && cols.contains(&color))
        {
            used[idx] = true;
        } else {
            return false;
        }
    }
    true
}

fn is_eligible_attacker(card: &CardView) -> bool {
    if card.kind != CardKind::Creature || card.tapped {
        return false;
    }
    if card.keywords.contains(&KeywordAbility::Defender) {
        return false;
    }
    if card.summoning_sickness == SummoningSickness::Sick
        && !card.keywords.contains(&KeywordAbility::Haste)
    {
        return false;
    }
    card.power_toughness.is_some_and(|(p, _)| p > 0)
}

fn is_eligible_blocker_for(blocker: &CardView, attacker: &CardView) -> bool {
    if blocker.kind != CardKind::Creature || blocker.tapped {
        return false;
    }
    if attacker.keywords.contains(&KeywordAbility::Flying) {
        blocker.keywords.contains(&KeywordAbility::Flying)
            || blocker.keywords.contains(&KeywordAbility::Reach)
    } else {
        true
    }
}

fn is_suicidal_attack(attacker: &CardView, opp_blockers: &[&CardView]) -> bool {
    if opp_blockers.is_empty() {
        return false;
    }
    if attacker.keywords.contains(&KeywordAbility::Menace) && opp_blockers.len() < 2 {
        return false;
    }
    let (ap, at) = attacker.power_toughness.unwrap_or((0, 0));
    let att_dt = attacker.keywords.contains(&KeywordAbility::Deathtouch);
    let att_fs = attacker.keywords.contains(&KeywordAbility::FirstStrike);

    if att_dt
        && !opp_blockers
            .iter()
            .any(|b| b.keywords.contains(&KeywordAbility::FirstStrike))
    {
        // Deathtouch trades cleanly with almost anything.
        return false;
    }

    opp_blockers.iter().any(|b| {
        let (bp, bt) = b.power_toughness.unwrap_or((0, 0));
        let b_fs = b.keywords.contains(&KeywordAbility::FirstStrike);
        let b_kills_att = bp >= at || b.keywords.contains(&KeywordAbility::Deathtouch);
        let att_kills_b = ap >= bt || att_dt;
        b_kills_att && (!att_kills_b || (b_fs && !att_fs))
    })
}

fn combat_damage_potential(card: &CardView) -> i32 {
    card.power_toughness.map_or(0, |(p, _)| p.max(0))
}

fn creature_value(card: &CardView) -> i32 {
    let (p, t) = card.power_toughness.unwrap_or((0, 0));
    let mv = i32::try_from(card.mana_cost.mana_value()).unwrap_or(i32::MAX);
    let mut val = p
        .saturating_mul(120)
        .saturating_add(t.saturating_mul(70))
        .saturating_add(mv.saturating_mul(35));
    if card.commander_status == CommanderStatus::Commander {
        val = val.saturating_add(900);
    }
    if card.keywords.contains(&KeywordAbility::Flying) {
        val = val.saturating_add(220);
    }
    if card.keywords.contains(&KeywordAbility::FirstStrike) {
        val = val.saturating_add(140);
    }
    if card.keywords.contains(&KeywordAbility::Deathtouch) {
        val = val.saturating_add(190);
    }
    if card.keywords.contains(&KeywordAbility::Lifelink) {
        val = val.saturating_add(170);
    }
    if card.keywords.contains(&KeywordAbility::Vigilance) {
        val = val.saturating_add(140);
    }
    if card.keywords.contains(&KeywordAbility::Menace) {
        val = val.saturating_add(160);
    }
    if card.keywords.contains(&KeywordAbility::Defender) {
        val = val.saturating_sub(160);
    }
    val
}

fn best_removal_target(
    view: &PlayerTableView,
    viewer: PlayerId,
    threats: &TableThreatReport,
) -> Option<ObjectId> {
    let mut targets: Vec<(bool, i32, ObjectId)> = view
        .seats
        .iter()
        .filter(|s| s.player != viewer && s.status == PlayerStatus::Active)
        .flat_map(|s| {
            let is_top_threat = threats.highest_threat == Some(s.player);
            s.battlefield
                .iter()
                .filter(|c| c.kind == CardKind::Creature)
                .map(move |c| (is_top_threat, creature_value(c), c.object_id))
        })
        .collect();
    targets.sort_by_key(|&(top, val, id)| (std::cmp::Reverse(top), std::cmp::Reverse(val), id.0));
    targets.first().map(|&(_, _, id)| id)
}

fn find_public_card(view: &PlayerTableView, id: ObjectId) -> Option<&CardView> {
    view.seats
        .iter()
        .flat_map(|s| s.battlefield.iter())
        .find(|c| c.object_id == id)
}

fn prior_commander_damage(
    view: &PlayerTableView,
    defender: PlayerId,
    commander_object_id: ObjectId,
) -> u32 {
    view.commander_damage_entries
        .iter()
        .find(|e| e.defender == defender && e.commander_object_id == commander_object_id)
        .map_or(0, |e| e.damage)
}

fn is_incoming_commander_lethal(
    view: &PlayerTableView,
    defender: PlayerId,
    attacker: &CardView,
) -> bool {
    if attacker.commander_status != CommanderStatus::Commander {
        return false;
    }
    let prior = prior_commander_damage(view, defender, attacker.object_id);
    let dmg = combat_damage_potential(attacker).max(0) as u32;
    prior.saturating_add(dmg) >= 21
}
