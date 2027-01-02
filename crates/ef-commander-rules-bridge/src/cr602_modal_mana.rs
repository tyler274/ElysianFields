//! Wires CR 602.2/601.3 playable-ability queries, CR 700.2 modal spell selection,
//! and bounded CR 601.2f mana-option enumeration directly into [`CommanderRulesBridge`].

use ef_mtg_rules::actions::{
    AbilityTimingKind, ActivatedAbilityRequirements, ModalChoiceError, ModalChoiceSelection,
    ModalSpellSpec, PlayableAbilityContext, PlayableAbilityReport, SourceControlStatus,
    SpellTiming, TapCostKind, TargetRequirement, ValidatedModalExecution,
    evaluate_playable_ability, validate_and_execute_modal_choice,
};
use ef_mtg_rules::combat::SummoningSickness;
use ef_mtg_rules::mana::{
    ManaCost, ManaOptionsReport, ManaPool, ManaSourceSpec, ManaSpendFilter, enumerate_mana_options,
    enumerate_maximal_mana_options,
};
use ef_mtg_rules::{ObjectId, Phase, PlayerId, PlayerStatus, TapState};
use serde::{Deserialize, Serialize};

use crate::bridge::CommanderRulesBridge;
use crate::combat::CombatKeyword;

/// Parameters describing an activated ability query against live [`CommanderRulesBridge`] state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeAbilityQuery {
    /// Player attempting to activate the ability.
    pub player: PlayerId,
    /// Source permanent object ID.
    pub source: ObjectId,
    /// Activation speed or CR 605.1a mana-ability exemption.
    pub timing: AbilityTimingKind,
    /// Optional `{T}` or `{Q}` symbol cost.
    pub tap_cost: TapCostKind,
    /// Mana cost required to activate.
    pub mana_cost: ManaCost,
    /// Whether the supplied targets are valid.
    pub targets_valid: bool,
    /// Activations already used during the current turn.
    pub activations_used_this_turn: u32,
    /// Optional per-turn activation limit.
    pub activation_limit_per_turn: Option<u32>,
    /// Spend filter applied to `mana_cost`.
    pub spend_filter: ManaSpendFilter,
}

impl CommanderRulesBridge {
    /// Returns `true` when `player` holds a CR 307.1 sorcery-speed window on the bridge.
    #[must_use]
    pub fn is_sorcery_speed_window_for(&self, player: PlayerId) -> bool {
        self.turn_order.active_player() == player
            && matches!(self.phase, Phase::PrecombatMain | Phase::PostcombatMain)
            && self.stack.is_empty()
    }

    /// Evaluates whether `query` is legally playable against current bridge state
    /// (CR 602.2 / CR 601.3), collecting every blocker deterministically.
    #[must_use]
    pub fn evaluate_bridge_playable_ability(
        &self,
        query: &BridgeAbilityQuery,
    ) -> PlayableAbilityReport {
        let player_state = self.players.get(&query.player);
        let perm = self.permanents.get(&query.source);
        let source_status = match perm {
            None => SourceControlStatus::NotOnBattlefield,
            Some(p) if p.controller == query.player => SourceControlStatus::ControlledOnBattlefield,
            Some(_) => SourceControlStatus::OpponentControlled,
        };
        let is_creature = perm.is_some_and(|p| p.kind == ef_mtg_mechanics::HostKind::Creature);
        let tap_state = perm.map_or(TapState::Untapped, |p| p.tapped);
        let summoning_sickness = perm.map_or(SummoningSickness::Ready, |p| {
            if p.summoning_sick {
                SummoningSickness::Sick
            } else {
                SummoningSickness::Ready
            }
        });
        let has_haste = perm.is_some()
            && self
                .effective_keywords(query.source)
                .contains(&CombatKeyword::Haste);

        let ctx = PlayableAbilityContext {
            game_over: player_state.is_none_or(|p| p.status != PlayerStatus::Active),
            source_status,
            ability_exists: perm.is_some(),
            timing_window: if self.is_sorcery_speed_window_for(query.player) {
                SpellTiming::Sorcery
            } else {
                SpellTiming::Instant
            },
            targets_valid: query.targets_valid,
            mana_pool: player_state.map_or_else(ManaPool::new, |p| p.mana_pool),
            spend_filter: query.spend_filter,
        };
        let req = ActivatedAbilityRequirements {
            timing: query.timing,
            tap_cost: query.tap_cost,
            mana_cost: query.mana_cost.clone(),
            target_requirement: TargetRequirement::None,
            activations_used_this_turn: query.activations_used_this_turn,
            activation_limit_per_turn: query.activation_limit_per_turn,
            is_creature,
            tap_state,
            summoning_sickness,
            has_haste,
        };
        evaluate_playable_ability(&ctx, &req)
    }

    /// Validates a CR 700.2 modal spell selection (Choose one/two, Entwine, Escalate)
    /// against `caster`'s live bridge mana pool and deducts any extra mode cost atomically.
    pub fn validate_modal_spell_for_player(
        &mut self,
        caster: PlayerId,
        spec: &ModalSpellSpec,
        chosen_indices: Vec<usize>,
        entwine_paid: bool,
        escalate_count: u32,
        spend_filter: ManaSpendFilter,
    ) -> Result<ValidatedModalExecution, ModalChoiceError> {
        let available_mana = self
            .players
            .get(&caster)
            .map_or_else(ManaPool::new, |p| p.mana_pool);
        let selection = ModalChoiceSelection {
            chosen_indices,
            entwine_paid,
            escalate_count,
            available_mana,
            spend_filter,
        };
        let exec = validate_and_execute_modal_choice(spec, &selection)?;
        if let Some(player) = self.players.get_mut(&caster) {
            player.mana_pool = exec.remaining_mana;
        }
        Ok(exec)
    }

    /// Enumerates sorted, bounded producible mana pools starting from `player`'s live pool.
    #[must_use]
    pub fn enumerate_player_mana_options(
        &self,
        player: PlayerId,
        sources: &[ManaSourceSpec],
    ) -> ManaOptionsReport {
        let base_pool = self
            .players
            .get(&player)
            .map_or_else(ManaPool::new, |p| p.mana_pool);
        enumerate_mana_options(base_pool, sources)
    }

    /// Enumerates Pareto-maximal producible mana pools starting from `player`'s live pool.
    #[must_use]
    pub fn enumerate_player_maximal_mana_options(
        &self,
        player: PlayerId,
        sources: &[ManaSourceSpec],
    ) -> ManaOptionsReport {
        let base_pool = self
            .players
            .get(&player)
            .map_or_else(ManaPool::new, |p| p.mana_pool);
        enumerate_maximal_mana_options(base_pool, sources)
    }
}
