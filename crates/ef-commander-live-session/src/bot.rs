//! Deterministic multiplayer AI bot driver for [`CommanderLiveSession`].
//!
//! Uses [`ef_mtg_bot_ai::evaluate_multiplayer_threats`] to rank opponents by threat,
//! plays lands on curve, prioritizes commander casts (including `+2` tax), casts
//! creatures/removal/value spells via `AutoTapAndCast`, attacks strategically, and
//! declares legal blockers respecting Flying/Reach and Menace.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_bot_ai::{SeatBoardSummary, evaluate_multiplayer_threats};
use ef_mtg_rules::{
    ActionTarget, AttackerDeclaration, BlockerDeclaration, CardKind, CombatStep, CommanderStatus,
    KeywordAbility, ManaCost, ManaSymbol, ObjectId, Phase, PlayerId, PlayerStatus, SpellTiming,
    SummoningSickness, TapState, TargetRequirement, ZoneKind,
};

use crate::protocol::{ClientCommand, CommandOutcome, CommandRejectReason, SeatRole, SessionPhase};
use crate::session::CommanderLiveSession;

impl CommanderLiveSession {
    /// If the seat currently expected to act is a [`SeatRole::Bot`], executes one legal
    /// heuristic action and returns `Ok(Some(outcome))`. Returns `Ok(None)` when waiting
    /// on a human seat or after the game ends.
    pub fn step_bot_if_priority(&mut self) -> Result<Option<CommandOutcome>, CommandRejectReason> {
        match self.session_phase() {
            SessionPhase::GameOver { .. } => Ok(None),
            SessionPhase::Mulligan => self.step_bot_mulligan(),
            SessionPhase::ActiveGame => self.step_bot_active_game(),
        }
    }

    /// Drives consecutive bot actions until either a human seat must act, the match ends,
    /// or `max_steps` is reached. Returns the number of bot commands executed.
    pub fn run_bots_until_human_or_end(
        &mut self,
        max_steps: usize,
    ) -> Result<usize, CommandRejectReason> {
        let mut steps = 0usize;
        while steps < max_steps {
            match self.step_bot_if_priority()? {
                Some(_) => steps = steps.saturating_add(1),
                None => break,
            }
        }
        Ok(steps)
    }

    fn step_bot_mulligan(&mut self) -> Result<Option<CommandOutcome>, CommandRejectReason> {
        let candidate = self.seat_ids().into_iter().find(|&seat| {
            let is_bot = self
                .seat_config(seat)
                .is_some_and(|cfg| cfg.role == SeatRole::Bot);
            let alive = self
                .engine()
                .state
                .game
                .players
                .get(&seat)
                .is_some_and(|p| p.status == PlayerStatus::Active);
            let not_kept = self.mulligan_state(seat).is_some_and(|m| !m.has_kept);
            is_bot && alive && not_kept
        });

        let Some(bot) = candidate else {
            return Ok(None);
        };

        let mull = self.mulligan_state(bot).cloned();
        let hand_ids = self.hand_ids(bot);
        let land_count = hand_ids
            .iter()
            .filter(|id| {
                self.engine()
                    .state
                    .objects
                    .get(id)
                    .is_some_and(|m| m.kind == CardKind::Land)
            })
            .count();

        let mulligans_taken = mull.as_ref().map_or(0, |m| m.mulligans_taken);
        let bottom_needed = mull.map_or(0, |m| m.awaiting_bottom_count());

        let cmd = if (2..=5).contains(&land_count) || mulligans_taken >= 2 {
            // Keep hand, bottoming highest mana-value non-land cards first.
            let mut ranked = hand_ids;
            ranked.sort_by_key(|id| {
                let meta = self.engine().state.objects.get(id);
                let is_land = meta.is_some_and(|m| m.kind == CardKind::Land);
                let mv = meta.map_or(0, |m| m.mana_cost.mana_value());
                (is_land, std::cmp::Reverse(mv), id.0)
            });
            ranked.truncate(bottom_needed);
            ClientCommand::KeepHand {
                bottom_card_ids: ranked,
            }
        } else {
            ClientCommand::Mulligan
        };

        self.submit_command(bot, cmd).map(Some)
    }

    fn step_bot_active_game(&mut self) -> Result<Option<CommandOutcome>, CommandRejectReason> {
        // Handle defending bot blockers first during DeclareBlockers.
        if self.phase() == Phase::Combat(CombatStep::DeclareBlockers) {
            let defending_bot = self.awaiting_blockers_from().into_iter().find(|&pid| {
                self.seat_config(pid)
                    .is_some_and(|cfg| cfg.role == SeatRole::Bot)
            });
            if let Some(defender) = defending_bot {
                let declarations = self.choose_bot_blockers(defender);
                return self
                    .submit_command(defender, ClientCommand::DeclareBlockers { declarations })
                    .map(Some);
            }
            // Pause bots while waiting for a human defender to declare blockers.
            if !self.awaiting_blockers_from().is_empty() {
                return Ok(None);
            }
        }

        let Some(holder) = self.priority_player() else {
            return Ok(None);
        };
        if !self
            .seat_config(holder)
            .is_some_and(|cfg| cfg.role == SeatRole::Bot)
        {
            return Ok(None);
        }

        let cmd = self.choose_bot_priority_command(holder);
        self.submit_command(holder, cmd).map(Some)
    }

    fn choose_bot_priority_command(&self, bot: PlayerId) -> ClientCommand {
        let phase = self.phase();
        let active = self.active_player();
        let stack_empty = self.engine().state.game.stack.is_empty();
        let highest_threat = self.highest_threat_opponent(bot);

        // Main phase sorcery-speed proactive plays.
        if active == bot
            && stack_empty
            && matches!(phase, Phase::PrecombatMain | Phase::PostcombatMain)
        {
            if let Some(land_id) = self.choose_bot_land(bot) {
                return ClientCommand::PlayLand { object_id: land_id };
            }

            if let Some(cmd) = self.choose_bot_commander_cast(bot) {
                return cmd;
            }

            if let Some(cmd) = self.choose_bot_spell_cast(bot, highest_threat, false) {
                return cmd;
            }
        }

        // Combat: declare attackers once per combat step.
        if active == bot
            && phase == Phase::Combat(CombatStep::DeclareAttackers)
            && !self.attackers_declared_this_combat()
        {
            let declarations = self.choose_bot_attackers(bot, highest_threat);
            if !declarations.is_empty() {
                return ClientCommand::DeclareAttackers { declarations };
            }
        }

        // Instant-speed value/interaction when holding priority outside main phase or on stack.
        if let Some(cmd) = self.choose_bot_spell_cast(bot, highest_threat, true) {
            return cmd;
        }

        ClientCommand::PassPriority
    }

    fn choose_bot_land(&self, bot: PlayerId) -> Option<ObjectId> {
        let used = self
            .engine()
            .state
            .land_drops_used
            .get(&bot)
            .copied()
            .unwrap_or(0);
        let max = self
            .engine()
            .state
            .max_land_drops
            .get(&bot)
            .copied()
            .unwrap_or(1);
        if used >= max {
            return None;
        }
        let mut lands: Vec<(usize, ObjectId)> = self
            .hand_ids(bot)
            .into_iter()
            .filter_map(|id| {
                let meta = self.engine().state.objects.get(&id)?;
                if meta.kind == CardKind::Land {
                    // Prefer dual/command fixing lands first.
                    Some((meta.mana_production.len(), id))
                } else {
                    None
                }
            })
            .collect();
        lands.sort_by_key(|&(colors, id)| (std::cmp::Reverse(colors), id.0));
        lands.first().map(|&(_, id)| id)
    }

    fn choose_bot_commander_cast(&self, bot: PlayerId) -> Option<ClientCommand> {
        let cmd_zone = self
            .engine()
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Command && z.owner().is_none())?;
        for &obj_id in cmd_zone.objects() {
            let Some(meta) = self.engine().state.objects.get(&obj_id) else {
                continue;
            };
            if meta.owner != bot || meta.commander_status != CommanderStatus::Commander {
                continue;
            }
            let tax = self
                .engine()
                .state
                .game
                .commander_tracker
                .commander_tax(obj_id);
            let total_cost = meta.mana_cost.with_additional_generic(tax);
            if self.bot_can_afford_with_untapped(bot, &total_cost) {
                return Some(ClientCommand::AutoTapAndCast {
                    object_id: obj_id,
                    targets: Vec::new(),
                    from_command_zone: true,
                });
            }
        }
        None
    }

    fn choose_bot_spell_cast(
        &self,
        bot: PlayerId,
        highest_threat: Option<PlayerId>,
        instant_only: bool,
    ) -> Option<ClientCommand> {
        let mut candidates: Vec<(i32, ObjectId, Vec<ActionTarget>)> = Vec::new();
        for obj_id in self.hand_ids(bot) {
            let Some(meta) = self.engine().state.objects.get(&obj_id) else {
                continue;
            };
            if meta.kind == CardKind::Land {
                continue;
            }
            if instant_only && meta.timing != SpellTiming::Instant {
                continue;
            }
            if !self.bot_can_afford_with_untapped(bot, &meta.mana_cost) {
                continue;
            }

            let targets = match meta.target_requirement {
                TargetRequirement::None => Vec::new(),
                TargetRequirement::Opponent | TargetRequirement::AnyPlayer => {
                    if let Some(target_pid) = highest_threat {
                        vec![ActionTarget::Player(target_pid)]
                    } else {
                        continue;
                    }
                }
                TargetRequirement::Creature => {
                    let Some(target_crea) = self.strongest_opponent_creature(bot, highest_threat)
                    else {
                        continue;
                    };
                    vec![ActionTarget::Permanent(target_crea)]
                }
                TargetRequirement::AnyPermanent => {
                    let Some(target_crea) = self.strongest_opponent_creature(bot, highest_threat)
                    else {
                        continue;
                    };
                    vec![ActionTarget::Permanent(target_crea)]
                }
                TargetRequirement::StackItem => continue,
            };

            let score = match meta.kind {
                CardKind::Artifact => 95,
                CardKind::Creature => {
                    let (p, t) = meta.power_toughness.unwrap_or((1, 1));
                    60 + p * 6 + t * 2
                }
                CardKind::Instant => 55,
                CardKind::Sorcery => 50,
                _ => 40,
            };
            candidates.push((score, obj_id, targets));
        }

        candidates.sort_by_key(|&(score, id, _)| (std::cmp::Reverse(score), id.0));
        candidates
            .into_iter()
            .next()
            .map(|(_, object_id, targets)| ClientCommand::AutoTapAndCast {
                object_id,
                targets,
                from_command_zone: false,
            })
    }

    fn choose_bot_attackers(
        &self,
        bot: PlayerId,
        highest_threat: Option<PlayerId>,
    ) -> Vec<AttackerDeclaration> {
        let Some(defender) = highest_threat else {
            return Vec::new();
        };
        let mut decls = Vec::new();
        for (&obj_id, perm) in &self.engine().state.game.permanents {
            if perm.controller != bot || perm.tapped_state != TapState::Untapped {
                continue;
            }
            let Some(meta) = self.engine().state.objects.get(&obj_id) else {
                continue;
            };
            if meta.kind != CardKind::Creature {
                continue;
            }
            if meta.keywords.contains(&KeywordAbility::Defender) {
                continue;
            }
            if meta.summoning_sickness == SummoningSickness::Sick
                && !meta.keywords.contains(&KeywordAbility::Haste)
            {
                continue;
            }
            if perm.effective_power() <= 0 {
                continue;
            }
            decls.push(AttackerDeclaration {
                attacker: obj_id,
                defender,
            });
        }
        decls
    }

    fn choose_bot_blockers(&self, defender: PlayerId) -> Vec<BlockerDeclaration> {
        let incoming: Vec<ObjectId> = self
            .engine()
            .state
            .current_attackers
            .iter()
            .filter(|d| d.defender == defender)
            .map(|d| d.attacker)
            .collect();
        if incoming.is_empty() {
            return Vec::new();
        }

        let defender_life = self
            .engine()
            .state
            .game
            .players
            .get(&defender)
            .map_or(0, |p| p.life);

        let mut available_blockers: Vec<(ObjectId, i32, i32, BTreeSet<KeywordAbility>)> = self
            .engine()
            .state
            .game
            .permanents
            .iter()
            .filter(|(_, perm)| {
                perm.controller == defender && perm.tapped_state == TapState::Untapped
            })
            .filter_map(|(&obj_id, perm)| {
                let meta = self.engine().state.objects.get(&obj_id)?;
                if meta.kind != CardKind::Creature {
                    return None;
                }
                Some((
                    obj_id,
                    perm.effective_power(),
                    perm.effective_toughness(),
                    meta.keywords.clone(),
                ))
            })
            .collect();

        // Sort weakest blockers first so we trade efficiently.
        available_blockers.sort_by_key(|&(id, p, t, _)| (p, t, id.0));

        let mut used_blockers = BTreeSet::new();
        let mut declarations = Vec::new();

        for attacker_id in incoming {
            let Some(att_meta) = self.engine().state.objects.get(&attacker_id) else {
                continue;
            };
            let Some(att_perm) = self.engine().state.game.permanents.get(&attacker_id) else {
                continue;
            };
            let att_power = att_perm.effective_power();
            let att_tough = att_perm.effective_toughness();
            let att_flying = att_meta.keywords.contains(&KeywordAbility::Flying);
            let att_menace = att_meta.keywords.contains(&KeywordAbility::Menace);
            let is_commander = att_meta.commander_status == CommanderStatus::Commander;

            // Block commanders, large threats, or anything dangerous when low on life.
            let should_block = is_commander || att_power >= 3 || defender_life <= 15;
            if !should_block {
                continue;
            }

            let eligible: Vec<(usize, ObjectId, i32, i32)> = available_blockers
                .iter()
                .enumerate()
                .filter(|(idx, (_, _, _, kws))| {
                    !used_blockers.contains(idx)
                        && (!att_flying
                            || kws.contains(&KeywordAbility::Flying)
                            || kws.contains(&KeywordAbility::Reach))
                })
                .map(|(idx, &(id, p, t, _))| (idx, id, p, t))
                .collect();

            if att_menace {
                if eligible.len() >= 2 {
                    let (i1, b1, _, _) = eligible[0];
                    let (i2, b2, _, _) = eligible[1];
                    let _ = used_blockers.insert(i1);
                    let _ = used_blockers.insert(i2);
                    declarations.push(BlockerDeclaration {
                        blocker: b1,
                        attacker: attacker_id,
                    });
                    declarations.push(BlockerDeclaration {
                        blocker: b2,
                        attacker: attacker_id,
                    });
                }
            } else if let Some((idx, blocker_id, _, _)) = eligible
                .iter()
                .copied()
                .find(|&(_, _, bp, bt)| bt > att_power || bp >= att_tough)
                .or_else(|| {
                    if is_commander || att_power >= defender_life {
                        eligible.first().copied()
                    } else {
                        None
                    }
                })
            {
                let _ = used_blockers.insert(idx);
                declarations.push(BlockerDeclaration {
                    blocker: blocker_id,
                    attacker: attacker_id,
                });
            }
        }

        declarations
    }

    fn highest_threat_opponent(&self, bot: PlayerId) -> Option<PlayerId> {
        let archetype = self
            .seat_config(bot)
            .map_or(ef_mtg_bot_ai::DeckArchetype::CedhMidrangeValue, |cfg| {
                cfg.deck.archetype()
            });

        let summaries: Vec<SeatBoardSummary> = self
            .engine()
            .state
            .game
            .players
            .iter()
            .filter(|(_, p)| p.status == PlayerStatus::Active)
            .map(|(&pid, pstate)| {
                let mut total_power = 0i32;
                let mut creature_count = 0usize;
                let mut open_mana = pstate.mana_pool.total();
                for (&obj_id, perm) in &self.engine().state.game.permanents {
                    if perm.controller != pid {
                        continue;
                    }
                    if let Some(meta) = self.engine().state.objects.get(&obj_id) {
                        if meta.kind == CardKind::Creature {
                            creature_count = creature_count.saturating_add(1);
                            total_power = total_power.saturating_add(perm.effective_power());
                        }
                        if perm.tapped_state == TapState::Untapped
                            && !meta.mana_production.is_empty()
                        {
                            open_mana = open_mana.saturating_add(1);
                        }
                    }
                }
                let commander_damage_dealt_max = self
                    .engine()
                    .state
                    .game
                    .commander_tracker
                    .combat_damage
                    .iter()
                    .filter(|((_, cmd_id), _)| {
                        self.engine()
                            .state
                            .objects
                            .get(cmd_id)
                            .is_some_and(|m| m.owner == pid)
                    })
                    .map(|(_, &dmg)| dmg)
                    .max()
                    .unwrap_or(0);
                SeatBoardSummary {
                    player: pid,
                    life: pstate.life,
                    commander_damage_dealt_max,
                    total_power,
                    creature_count,
                    cards_in_hand: self.hand_ids(pid).len(),
                    open_mana,
                    combo_pieces_in_play: 0,
                    is_monarch: false,
                    has_initiative: false,
                    is_goaded_by: None,
                }
            })
            .collect();

        if summaries.len() < 2 {
            return None;
        }
        let report = evaluate_multiplayer_threats(bot, archetype, &summaries);
        report.highest_threat
    }

    fn strongest_opponent_creature(
        &self,
        bot: PlayerId,
        preferred_owner: Option<PlayerId>,
    ) -> Option<ObjectId> {
        let mut creatures: Vec<(bool, i32, ObjectId)> = self
            .engine()
            .state
            .game
            .permanents
            .iter()
            .filter(|(id, perm)| {
                perm.controller != bot
                    && self
                        .engine()
                        .state
                        .objects
                        .get(id)
                        .is_some_and(|m| m.kind == CardKind::Creature)
            })
            .map(|(&id, perm)| {
                let is_preferred = preferred_owner == Some(perm.controller);
                (is_preferred, perm.effective_power(), id)
            })
            .collect();
        creatures.sort_by_key(|&(pref, pwr, id)| {
            (std::cmp::Reverse(pref), std::cmp::Reverse(pwr), id.0)
        });
        creatures.first().map(|&(_, _, id)| id)
    }

    fn bot_can_afford_with_untapped(&self, bot: PlayerId, cost: &ManaCost) -> bool {
        let pool = self.engine().state.game.players[&bot].mana_pool;
        let mut avail_total = pool.total();
        let mut color_counts: BTreeMap<ef_mtg_rules::Color, u32> = BTreeMap::new();
        for color in ef_mtg_rules::Color::ALL {
            let _ = color_counts.insert(color, pool.amount(ef_mtg_rules::ManaUnit::Colored(color)));
        }

        let mut untapped_sources: Vec<Vec<ef_mtg_rules::Color>> = self
            .engine()
            .state
            .game
            .permanents
            .iter()
            .filter(|(_, perm)| perm.controller == bot && perm.tapped_state == TapState::Untapped)
            .filter_map(|(&id, _)| {
                let meta = self.engine().state.objects.get(&id)?;
                if meta.mana_production.is_empty() {
                    return None;
                }
                if meta.kind == CardKind::Creature
                    && meta.summoning_sickness == SummoningSickness::Sick
                    && !meta.keywords.contains(&KeywordAbility::Haste)
                {
                    return None;
                }
                Some(meta.mana_production.clone())
            })
            .collect();

        untapped_sources.sort_by_key(Vec::len);

        let mut used = vec![false; untapped_sources.len()];
        avail_total = avail_total.saturating_add(untapped_sources.len() as u32);
        if avail_total < cost.mana_value() {
            return false;
        }

        for &sym in &cost.symbols {
            let color = match sym {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => c,
                _ => continue,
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

    fn hand_ids(&self, player: PlayerId) -> Vec<ObjectId> {
        self.engine()
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(player))
            .map(|z| z.objects().to_vec())
            .unwrap_or_default()
    }
}
