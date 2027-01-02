//! Unified deterministic multiplayer Commander rules engine bridge (`CommanderRulesBridge`).
//!
//! Integrates:
//! - CR 601 spell casting with atomic mana payment solver and rollback
//! - CR 603.3b APNAP LIFO stack with triggered/activated abilities, counterspells, fizzles, and board wipes
//! - CR 903.9a interactive command-zone replacement choices (`MoveToCommandZone` vs `StayInZone`)
//! - CR 508-510 multi-blocker combat with keywords, equipment/aura bonuses, and CR 903.10a 21-damage tracking
//! - CR 306 planeswalker loyalty activation (once per turn, sorcery speed)
//! - CR 704 fixed-point state-based action loop (life, poison >= 10, empty library, 21 commander dmg, toughness/lethal, PW zero loyalty, aura/equipment CR 704.5m/n)
//! - CR 800.4a player-leave-game cleanup
//! - CR 724 Monarch, CR 725 Initiative, and table politics deals + threat-table chat log

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_mechanics::{
    AttachmentKind, AttachmentSbaAction, AttachmentState, HostKind, HostSnapshot,
    PlaneswalkerState, SorceryTimingContext, activate_loyalty_ability, check_attachment_sba,
    check_planeswalker_sba, detach_on_host_departure, reset_loyalty_activation,
    validate_equip_activation,
};
use ef_mtg_politics::{DealId, DealTerms, InitiativeState, MonarchState, PoliticsBoard};
use ef_mtg_rules::{
    CardDefId, CommanderTracker, LETHAL_POISON_COUNTERS, LossReason, ManaPool, ObjectId, Phase,
    PlayerId, PlayerStatus, TapState, TurnOrder, ZoneKind,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::combat::{
    AttackerDecl, BlockerOrder, CombatKeyword, CombatRuleError, CreatureCombatSnapshot,
    MultiBlockerCombatResult, resolve_multi_blocker_combat, validate_attackers,
    validate_blocker_orders,
};
use crate::mana::{
    CastCostRequest, CostModifier, ManaCost, ManaSolverError, PaymentPlan, pay_spell_cost,
};
use crate::stack::{
    QueuedTrigger, StackEffect, StackEngine, StackEntry, StackEntryKind, StackPopOutcome, TargetRef,
};

/// Maximum number of retained entries in the table politics chat log.
pub const MAX_CHAT_LOG_ENTRIES: usize = 1_024;

/// Owner choice for a CR 903.9a command-zone replacement event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandZoneDecision {
    /// Redirect the commander into the command zone.
    MoveToCommandZone,
    /// Leave the commander in its destination zone (e.g. graveyard recursion decks).
    StayInZone,
}

/// Structured prompt emitted whenever a player's commander changes zones to graveyard, exile,
/// library, or hand (CR 903.9a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingCommandZoneChoice {
    /// Unique identifier for this pending choice.
    pub choice_id: u64,
    /// Commander object ID.
    pub commander_id: ObjectId,
    /// Owner who must make the decision.
    pub owner: PlayerId,
    /// Origin zone.
    pub from: ZoneKind,
    /// Intended destination zone if owner chooses [`CommandZoneDecision::StayInZone`].
    pub destination: ZoneKind,
}

/// Stat bonus granted by an attached Equipment or Aura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AttachmentBonus {
    /// Power bonus.
    pub power: i32,
    /// Toughness bonus.
    pub toughness: i32,
    /// Granted combat keywords.
    pub keywords: BTreeSet<CombatKeyword>,
}

/// Runtime state of a battlefield permanent tracked by [`CommanderRulesBridge`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanentRecord {
    /// Object ID.
    pub object_id: ObjectId,
    /// Display name.
    pub name: String,
    /// Original owner.
    pub owner: PlayerId,
    /// Current controller.
    pub controller: PlayerId,
    /// Permanent type kind for attachment checks.
    pub kind: HostKind,
    /// Base power (creatures).
    pub base_power: i32,
    /// Base toughness (creatures).
    pub base_toughness: i32,
    /// Damage marked this turn.
    pub marked_damage: u32,
    /// Tap orientation.
    pub tapped: TapState,
    /// Whether summoning sickness currently restricts attacking/tap abilities.
    pub summoning_sick: bool,
    /// Whether this permanent is a designated commander.
    pub is_commander: bool,
    /// Base combat & targeting keywords.
    pub keywords: BTreeSet<CombatKeyword>,
}

/// Per-player state tracked by [`CommanderRulesBridge`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgePlayer {
    /// Player ID.
    pub id: PlayerId,
    /// Display name.
    pub name: String,
    /// Current life total (40 in Commander).
    pub life: i32,
    /// Poison counter total (`>= 10` causes SBA loss, CR 704.5c).
    pub poison: u32,
    /// Active or lost status.
    pub status: PlayerStatus,
    /// Current mana pool.
    pub mana_pool: ManaPool,
    /// Number of cards drawn via effects.
    pub cards_drawn: u32,
    /// Set to `true` when player attempts to draw from an empty library (CR 704.5b).
    pub drew_from_empty_library: bool,
    /// Cards currently in this player's graveyard.
    pub graveyard: Vec<ObjectId>,
    /// Cards currently in this player's exile pile (owned).
    pub exile: Vec<ObjectId>,
    /// Cards currently in this player's command zone.
    pub command_zone: Vec<ObjectId>,
    /// Cards currently in this player's library.
    pub library: Vec<ObjectId>,
    /// Cards currently in this player's hand.
    pub hand: Vec<ObjectId>,
}

impl BridgePlayer {
    /// Creates a new active Commander player starting at 40 life.
    #[must_use]
    pub fn new(id: PlayerId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            life: 40,
            poison: 0,
            status: PlayerStatus::Active,
            mana_pool: ManaPool::new(),
            cards_drawn: 0,
            drew_from_empty_library: false,
            graveyard: Vec::new(),
            exile: Vec::new(),
            command_zone: Vec::new(),
            library: Vec::new(),
            hand: Vec::new(),
        }
    }
}

/// Table politics chat message entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoliticsChatEntry {
    /// Turn number when sent.
    pub turn: u32,
    /// Speaking player.
    pub sender: PlayerId,
    /// Message text.
    pub text: String,
    /// Optional threat-tag player called out by the speaker.
    pub threat_target: Option<PlayerId>,
}

/// Distinguishes binding (engine-tracked) vs non-binding table politics deals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealEnforcement {
    /// Non-binding table handshake; breach updates reputation without blocking legality.
    NonBinding,
    /// Binding truce tracked by the bridge (e.g. prevents breaking `NoAttackUntilTurn` while active).
    Binding,
}

/// Structured state-based action event emitted by the fixed-point CR 704 loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeSbaEvent {
    /// Player eliminated via life, poison, empty library, or 21 commander damage.
    PlayerEliminated {
        /// Eliminated player.
        player: PlayerId,
        /// Elimination reason.
        reason: LossReason,
    },
    /// Creature destroyed via zero toughness or lethal damage.
    CreatureDestroyed {
        /// Creature object ID.
        object_id: ObjectId,
    },
    /// Planeswalker put into graveyard at zero loyalty (CR 704.5i).
    PlaneswalkerZeroLoyalty {
        /// Planeswalker object ID.
        object_id: ObjectId,
    },
    /// Aura put into graveyard because unattached or illegally attached (CR 704.5m).
    AuraPutInGraveyard {
        /// Aura object ID.
        object_id: ObjectId,
    },
    /// Equipment unattached after host left or became illegal (CR 704.5n).
    EquipmentUnattached {
        /// Equipment object ID.
        object_id: ObjectId,
        /// Departed host object ID.
        previous_host: ObjectId,
    },
    /// CR 800.4a cleanup executed for an eliminated player.
    PlayerLeftGameCleanup {
        /// Eliminated player.
        player: PlayerId,
        /// Owned permanents removed from the battlefield.
        removed_owned_permanents: Vec<ObjectId>,
        /// Controlled-but-not-owned permanents returned to their owners.
        returned_permanents: Vec<ObjectId>,
        /// Stack entries removed.
        removed_stack_items: usize,
    },
}

/// Typed errors returned by [`CommanderRulesBridge`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BridgeError {
    /// Player does not exist or is already eliminated.
    #[error("player {0} is not active")]
    InactivePlayer(PlayerId),
    /// Unknown permanent object ID.
    #[error("unknown permanent {0}")]
    UnknownPermanent(ObjectId),
    /// Unknown pending CR 903.9a command-zone choice.
    #[error("unknown command-zone choice id {0}")]
    UnknownCommandZoneChoice(u64),
    /// Target has hexproof against an opponent's spell or ability.
    #[error("target {0} has hexproof and cannot be targeted by opponents")]
    HexproofBlocked(ObjectId),
    /// Spell casting or mana payment failed (state rolled back cleanly).
    #[error(transparent)]
    Mana(#[from] ManaSolverError),
    /// Combat validation failed.
    #[error(transparent)]
    Combat(#[from] CombatRuleError),
    /// Attack violates an active binding `NoAttackUntilTurn` politics deal.
    #[error("attack against {defender} violates active binding deal {deal_id}")]
    BindingDealViolation {
        /// Violated deal ID.
        deal_id: DealId,
        /// Protected defending player.
        defender: PlayerId,
    },
    /// Equipment or planeswalker rules violation.
    #[error("mechanic rule violation: {0}")]
    Mechanic(String),
    /// Invalid politics operation.
    #[error("politics error: {0}")]
    Politics(String),
    /// Activated ability failed (wrong controller, tapped, summoning sick, etc.).
    #[error("cannot activate ability: {0}")]
    IllegalActivation(String),
}

/// Specification for casting a spell onto the bridge stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastSpellSpec {
    /// Casting player.
    pub caster: PlayerId,
    /// Card definition ID.
    pub card_def_id: CardDefId,
    /// Optional explicit object ID (e.g. commander object ID).
    pub object_id: Option<ObjectId>,
    /// Whether this cast is a commander being cast from the command zone.
    pub from_command_zone: bool,
    /// Base mana cost.
    pub mana_cost: ManaCost,
    /// Chosen value for `X`.
    pub x_value: u32,
    /// Cost increases/reductions/affinity/convoke modifiers.
    pub modifiers: Vec<CostModifier>,
    /// Chosen targets (validated for hexproof at cast time).
    pub targets: Vec<TargetRef>,
    /// Resolution effect.
    pub effect: StackEffect,
}

/// Specification for activating a non-loyalty permanent ability (CR 602).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivateAbilitySpec {
    /// Controlling player.
    pub controller: PlayerId,
    /// Source permanent object ID.
    pub source: ObjectId,
    /// Mana cost component.
    pub mana_cost: ManaCost,
    /// Whether the permanent must tap as part of the cost.
    pub requires_tap: bool,
    /// Whether the source permanent is sacrificed as part of the cost.
    pub sacrifice_source: bool,
    /// Chosen targets.
    pub targets: Vec<TargetRef>,
    /// Resolution effect.
    pub effect: StackEffect,
    /// Human-readable ability label.
    pub label: String,
}

/// Result of resolving the top entry on the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackResolutionReport {
    /// Pop outcome (empty, fizzled, or resolved).
    pub outcome: StackPopOutcome,
    /// Pending CR 903.9a choices generated during resolution.
    pub command_zone_choices: Vec<PendingCommandZoneChoice>,
    /// SBA events emitted by the fixed-point CR 704 check after resolution.
    pub sba_events: Vec<BridgeSbaEvent>,
}

/// Authoritative multiplayer Commander rules engine bridge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommanderRulesBridge {
    /// Turn order and active seat tracking.
    pub turn_order: TurnOrder,
    /// Current turn phase.
    pub phase: Phase,
    /// Players indexed deterministically by [`PlayerId`].
    pub players: BTreeMap<PlayerId, BridgePlayer>,
    /// Battlefield permanents indexed deterministically by [`ObjectId`].
    pub permanents: BTreeMap<ObjectId, PermanentRecord>,
    /// Planeswalker loyalty states keyed by object ID.
    pub planeswalkers: BTreeMap<ObjectId, PlaneswalkerState>,
    /// Equipment/Aura attachment states keyed by object ID.
    pub attachments: BTreeMap<ObjectId, AttachmentState>,
    /// Stat/keyword bonuses granted by attachments.
    pub attachment_bonuses: BTreeMap<ObjectId, AttachmentBonus>,
    /// Shared LIFO APNAP stack.
    pub stack: StackEngine,
    /// Commander tax and 21-damage tracker.
    pub commander_tracker: CommanderTracker,
    /// Pending CR 903.9a command-zone replacement choices.
    pub pending_command_choices: Vec<PendingCommandZoneChoice>,
    /// Monarch designation tracker (CR 724).
    pub monarch: MonarchState,
    /// Initiative & Undercity tracker (CR 725).
    pub initiative: InitiativeState,
    /// Table politics deal board.
    pub politics: PoliticsBoard,
    /// Enforcement mode per politics deal.
    pub deal_enforcement: BTreeMap<DealId, DealEnforcement>,
    /// Table politics chat & threat log.
    pub chat_log: Vec<PoliticsChatEntry>,
    next_object_id: u64,
    next_choice_id: u64,
}

impl CommanderRulesBridge {
    /// Initializes a new 2-4+ player Commander game at 40 starting life each.
    pub fn new(player_specs: Vec<(PlayerId, String)>) -> Result<Self, BridgeError> {
        let ids: Vec<PlayerId> = player_specs.iter().map(|(id, _)| *id).collect();
        let turn_order =
            TurnOrder::new(ids).map_err(|err| BridgeError::IllegalActivation(err.to_string()))?;
        let mut players = BTreeMap::new();
        for (id, name) in player_specs {
            let _ = players.insert(id, BridgePlayer::new(id, name));
        }
        Ok(Self {
            turn_order,
            phase: Phase::PrecombatMain,
            players,
            permanents: BTreeMap::new(),
            planeswalkers: BTreeMap::new(),
            attachments: BTreeMap::new(),
            attachment_bonuses: BTreeMap::new(),
            stack: StackEngine::new(),
            commander_tracker: CommanderTracker::new(),
            pending_command_choices: Vec::new(),
            monarch: MonarchState::new(),
            initiative: InitiativeState::new(),
            politics: PoliticsBoard::new(),
            deal_enforcement: BTreeMap::new(),
            chat_log: Vec::new(),
            next_object_id: 1000,
            next_choice_id: 1,
        })
    }

    /// Allocates a unique permanent/object ID.
    pub fn alloc_object_id(&mut self) -> ObjectId {
        let id = ObjectId(self.next_object_id);
        self.next_object_id = self.next_object_id.saturating_add(1);
        id
    }

    /// Places a permanent directly onto the battlefield (setup or token creation).
    pub fn add_permanent(&mut self, record: PermanentRecord) -> ObjectId {
        let id = record.object_id;
        let _ = self.permanents.insert(id, record);
        id
    }

    /// Places a commander in its owner's command zone.
    pub fn register_commander_in_command_zone(&mut self, owner: PlayerId, commander_id: ObjectId) {
        if let Some(p) = self.players.get_mut(&owner)
            && !p.command_zone.contains(&commander_id)
        {
            p.command_zone.push(commander_id);
        }
    }

    fn ensure_active_player(&self, player: PlayerId) -> Result<(), BridgeError> {
        let Some(p) = self.players.get(&player) else {
            return Err(BridgeError::InactivePlayer(player));
        };
        if p.status != PlayerStatus::Active {
            return Err(BridgeError::InactivePlayer(player));
        }
        Ok(())
    }

    fn validate_targets_hexproof(
        &self,
        controller: PlayerId,
        targets: &[TargetRef],
    ) -> Result<(), BridgeError> {
        for &target in targets {
            if let TargetRef::Permanent(obj_id) = target
                && let Some(perm) = self.permanents.get(&obj_id)
                && perm.controller != controller
                && self
                    .effective_keywords(obj_id)
                    .contains(&CombatKeyword::Hexproof)
            {
                return Err(BridgeError::HexproofBlocked(obj_id));
            }
        }
        Ok(())
    }

    /// Casts a spell with CR 601 mana solving (including commander tax, X, hybrid, twobrid,
    /// Phyrexian, affinity, convoke), hexproof checking, and atomic rollback on any failure.
    pub fn cast_spell(
        &mut self,
        spec: CastSpellSpec,
    ) -> Result<(ObjectId, PaymentPlan), BridgeError> {
        self.ensure_active_player(spec.caster)?;

        // Validate hexproof on opponent-controlled targets before taking any mana or life.
        self.validate_targets_hexproof(spec.caster, &spec.targets)?;

        let commander_id = spec.object_id.unwrap_or_else(|| {
            let id = ObjectId(self.next_object_id);
            self.next_object_id = self.next_object_id.saturating_add(1);
            id
        });

        let commander_tax = if spec.from_command_zone {
            self.commander_tracker.commander_tax(commander_id)
        } else {
            0
        };

        let request = CastCostRequest {
            base_cost: spec.mana_cost,
            x_value: spec.x_value,
            commander_tax,
            modifiers: spec.modifiers,
            phyrexian_policy: crate::mana::PhyrexianPolicy::PreferMana,
        };

        let player_mut = self
            .players
            .get_mut(&spec.caster)
            .ok_or(BridgeError::InactivePlayer(spec.caster))?;
        let plan = pay_spell_cost(&request, &mut player_mut.mana_pool, &mut player_mut.life)?;

        if spec.from_command_zone {
            let _ = self
                .commander_tracker
                .record_cast_from_command_zone(commander_id);
            player_mut.command_zone.retain(|&id| id != commander_id);
        } else {
            player_mut.hand.retain(|&id| id != commander_id);
        }

        let stack_id = self.stack.alloc_id();
        let entry = StackEntry {
            id: stack_id,
            controller: spec.caster,
            kind: StackEntryKind::Spell {
                card_def_id: spec.card_def_id,
                is_commander: spec.from_command_zone,
                owner: spec.caster,
            },
            targets: spec.targets,
            effect: spec.effect,
        };
        let _ = self.stack.push(entry);
        Ok((stack_id, plan))
    }

    /// Pushes simultaneous triggered abilities onto the stack in CR 603.3b APNAP order.
    pub fn push_triggers_apnap(&mut self, triggers: Vec<QueuedTrigger>) -> Vec<StackEntry> {
        self.stack.push_triggers_apnap(&self.turn_order, triggers)
    }

    /// Activates a tap + optional mana + optional sacrifice ability and places it on the stack.
    pub fn activate_ability(&mut self, spec: ActivateAbilitySpec) -> Result<ObjectId, BridgeError> {
        self.ensure_active_player(spec.controller)?;
        let perm = self
            .permanents
            .get(&spec.source)
            .ok_or(BridgeError::UnknownPermanent(spec.source))?;
        if perm.controller != spec.controller {
            return Err(BridgeError::IllegalActivation("not controller".to_owned()));
        }
        if spec.requires_tap {
            if perm.tapped == TapState::Tapped {
                return Err(BridgeError::IllegalActivation(
                    "permanent is tapped".to_owned(),
                ));
            }
            if perm.kind == HostKind::Creature
                && perm.summoning_sick
                && !self
                    .effective_keywords(spec.source)
                    .contains(&CombatKeyword::Haste)
            {
                return Err(BridgeError::IllegalActivation(
                    "summoning sickness".to_owned(),
                ));
            }
        }
        self.validate_targets_hexproof(spec.controller, &spec.targets)?;

        // Pay mana atomically before mutating tap/sacrifice state.
        let player = self
            .players
            .get_mut(&spec.controller)
            .ok_or(BridgeError::InactivePlayer(spec.controller))?;
        let req = CastCostRequest::simple(spec.mana_cost);
        let _ = pay_spell_cost(&req, &mut player.mana_pool, &mut player.life)?;

        if spec.sacrifice_source {
            let _ = self.move_permanent_to_zone(spec.source, ZoneKind::Graveyard);
        } else if spec.requires_tap
            && let Some(p) = self.permanents.get_mut(&spec.source)
        {
            p.tapped = TapState::Tapped;
        }

        let stack_id = self.stack.alloc_id();
        let _ = self.stack.push(StackEntry {
            id: stack_id,
            controller: spec.controller,
            kind: StackEntryKind::ActivatedAbility {
                source: spec.source,
                ability_id: ef_mtg_rules::AbilityId(stack_id.0),
                label: spec.label,
            },
            targets: spec.targets,
            effect: spec.effect,
        });
        Ok(stack_id)
    }

    /// Activates a planeswalker loyalty ability (CR 306.5d: sorcery speed, once per turn) and
    /// pushes the resulting ability onto the stack.
    pub fn activate_planeswalker_loyalty(
        &mut self,
        controller: PlayerId,
        planeswalker_id: ObjectId,
        ability_index: usize,
    ) -> Result<ObjectId, BridgeError> {
        self.ensure_active_player(controller)?;
        let timing = SorceryTimingContext::new(
            self.turn_order.active_player(),
            self.phase,
            self.stack.is_empty(),
        );
        let pw = self
            .planeswalkers
            .get_mut(&planeswalker_id)
            .ok_or_else(|| {
                BridgeError::Mechanic(format!("unknown planeswalker {planeswalker_id}"))
            })?;
        let outcome = activate_loyalty_ability(pw, controller, ability_index, timing)
            .map_err(|e| BridgeError::Mechanic(e.to_string()))?;

        let stack_id = self.stack.alloc_id();
        let _ = self.stack.push(StackEntry {
            id: stack_id,
            controller,
            kind: StackEntryKind::ActivatedAbility {
                source: planeswalker_id,
                ability_id: ef_mtg_rules::AbilityId(ability_index as u64),
                label: outcome.effect_label.clone(),
            },
            targets: Vec::new(),
            effect: StackEffect::LoyaltyEffect {
                planeswalker: planeswalker_id,
                effect_label: outcome.effect_label,
            },
        });
        Ok(stack_id)
    }

    /// Attaches an Equipment to a controlled creature after CR 702.6a sorcery-speed & mana checks.
    pub fn equip(
        &mut self,
        controller: PlayerId,
        equipment_id: ObjectId,
        target_creature_id: ObjectId,
    ) -> Result<(), BridgeError> {
        self.ensure_active_player(controller)?;
        let timing = SorceryTimingContext::new(
            self.turn_order.active_player(),
            self.phase,
            self.stack.is_empty(),
        );
        let target_perm = self
            .permanents
            .get(&target_creature_id)
            .ok_or(BridgeError::UnknownPermanent(target_creature_id))?;
        let host = HostSnapshot {
            object_id: target_perm.object_id,
            controller: target_perm.controller,
            kind: target_perm.kind,
            legal_for_aura: true,
        };
        let attachment = self
            .attachments
            .get(&equipment_id)
            .ok_or_else(|| BridgeError::Mechanic(format!("unknown equipment {equipment_id}")))?;
        let pool = self
            .players
            .get(&controller)
            .ok_or(BridgeError::InactivePlayer(controller))?
            .mana_pool;
        let updated_pool = validate_equip_activation(attachment, controller, &host, timing, &pool)
            .map_err(|e| BridgeError::Mechanic(e.to_string()))?;

        if let Some(p) = self.players.get_mut(&controller) {
            p.mana_pool = updated_pool;
        }
        if let Some(att) = self.attachments.get_mut(&equipment_id) {
            att.attached_to = Some(target_creature_id);
        }
        Ok(())
    }

    /// Resolves the top entry on the stack, checking CR 608.2b fizzle, counterspells,
    /// board wipes, CR 903.9a command-zone choices, and running the CR 704 SBA fixed-point loop.
    pub fn resolve_top_of_stack(&mut self) -> StackResolutionReport {
        let permanents_snapshot = self.permanents.clone();
        let players_snapshot = self.players.clone();
        let stack_ids: BTreeSet<ObjectId> = self.stack.iter_top_down().map(|e| e.id).collect();
        let bonuses = self.attachment_bonuses.clone();
        let attachments = self.attachments.clone();

        let outcome = self.stack.pop_checked(|entry, target| match target {
            TargetRef::Permanent(obj_id) => {
                let Some(perm) = permanents_snapshot.get(&obj_id) else {
                    return false;
                };
                if perm.controller != entry.controller {
                    let mut kw = perm.keywords.clone();
                    for att in attachments.values() {
                        if att.attached_to == Some(obj_id)
                            && let Some(b) = bonuses.get(&att.object_id)
                        {
                            kw.extend(b.keywords.iter().copied());
                        }
                    }
                    if kw.contains(&CombatKeyword::Hexproof) {
                        return false;
                    }
                }
                true
            }
            TargetRef::Player(pid) => players_snapshot
                .get(&pid)
                .is_some_and(|p| p.status == PlayerStatus::Active),
            TargetRef::StackItem(sid) => stack_ids.contains(&sid) && sid != entry.id,
        });

        let mut command_zone_choices = Vec::new();
        match &outcome {
            StackPopOutcome::Empty => {}
            StackPopOutcome::Fizzled { entry } => {
                if let Some(choice) = self.route_stack_entry_to_graveyard(entry) {
                    command_zone_choices.push(choice);
                }
            }
            StackPopOutcome::Resolved {
                entry,
                legal_targets,
            } => {
                self.execute_stack_effect(entry, legal_targets, &mut command_zone_choices);
            }
        }

        let sba_events = self.run_state_based_actions_loop(&mut command_zone_choices);
        StackResolutionReport {
            outcome,
            command_zone_choices,
            sba_events,
        }
    }

    fn execute_stack_effect(
        &mut self,
        entry: &StackEntry,
        legal_targets: &[TargetRef],
        choices: &mut Vec<PendingCommandZoneChoice>,
    ) {
        match &entry.effect {
            StackEffect::EnterBattlefieldPermanent {
                name,
                is_creature,
                power_toughness,
                is_commander,
            } => {
                let (power, toughness) = power_toughness.unwrap_or((0, 0));
                let perm_id = self.alloc_object_id();
                let _ = self.add_permanent(PermanentRecord {
                    object_id: perm_id,
                    name: name.clone(),
                    owner: entry.controller,
                    controller: entry.controller,
                    kind: if *is_creature {
                        HostKind::Creature
                    } else {
                        HostKind::Other
                    },
                    base_power: power,
                    base_toughness: toughness,
                    marked_damage: 0,
                    tapped: TapState::Untapped,
                    summoning_sick: *is_creature,
                    is_commander: *is_commander,
                    keywords: BTreeSet::new(),
                });
            }
            StackEffect::CounterSpell => {
                for &t in legal_targets {
                    if let TargetRef::StackItem(target_id) = t
                        && let Some(countered) = self.stack.remove_by_id(target_id)
                        && let Some(choice) = self.route_stack_entry_to_graveyard(&countered)
                    {
                        choices.push(choice);
                    }
                }
            }
            StackEffect::DestroyTarget => {
                for &t in legal_targets {
                    if let TargetRef::Permanent(obj_id) = t
                        && !self
                            .effective_keywords(obj_id)
                            .contains(&CombatKeyword::Indestructible)
                        && let Some(choice) =
                            self.move_permanent_to_zone(obj_id, ZoneKind::Graveyard)
                    {
                        choices.push(choice);
                    }
                }
            }
            StackEffect::ExileTarget => {
                for &t in legal_targets {
                    if let TargetRef::Permanent(obj_id) = t
                        && let Some(choice) = self.move_permanent_to_zone(obj_id, ZoneKind::Exile)
                    {
                        choices.push(choice);
                    }
                }
            }
            StackEffect::DealDamage { amount } => {
                for &t in legal_targets {
                    match t {
                        TargetRef::Player(pid) => {
                            if let Some(p) = self.players.get_mut(&pid) {
                                p.life = p
                                    .life
                                    .saturating_sub(i32::try_from(*amount).unwrap_or(i32::MAX));
                            }
                        }
                        TargetRef::Permanent(obj_id) => {
                            if let Some(perm) = self.permanents.get_mut(&obj_id) {
                                perm.marked_damage = perm.marked_damage.saturating_add(*amount);
                            }
                            if let Some(pw) = self.planeswalkers.get_mut(&obj_id) {
                                let _ = ef_mtg_mechanics::apply_damage_to_planeswalker(pw, *amount);
                            }
                        }
                        TargetRef::StackItem(_) => {}
                    }
                }
            }
            StackEffect::GivePoison { amount } => {
                for &t in legal_targets {
                    if let TargetRef::Player(pid) = t
                        && let Some(p) = self.players.get_mut(&pid)
                    {
                        p.poison = p.poison.saturating_add(*amount);
                    }
                }
            }
            StackEffect::BoardWipeCreatures => {
                let victims: Vec<ObjectId> = self
                    .permanents
                    .values()
                    .filter(|p| p.kind == HostKind::Creature)
                    .map(|p| p.object_id)
                    .collect();
                for obj_id in victims {
                    if !self
                        .effective_keywords(obj_id)
                        .contains(&CombatKeyword::Indestructible)
                        && let Some(choice) =
                            self.move_permanent_to_zone(obj_id, ZoneKind::Graveyard)
                    {
                        choices.push(choice);
                    }
                }
            }
            StackEffect::ExileAllCreatures => {
                let victims: Vec<ObjectId> = self
                    .permanents
                    .values()
                    .filter(|p| p.kind == HostKind::Creature)
                    .map(|p| p.object_id)
                    .collect();
                for obj_id in victims {
                    if let Some(choice) = self.move_permanent_to_zone(obj_id, ZoneKind::Exile) {
                        choices.push(choice);
                    }
                }
            }
            StackEffect::DrawCards { count } => {
                if let Some(p) = self.players.get_mut(&entry.controller) {
                    p.cards_drawn = p.cards_drawn.saturating_add(*count);
                }
            }
            StackEffect::BecomeMonarch => {
                self.monarch.claim(entry.controller);
            }
            StackEffect::TakeInitiative => {
                let _ = self.initiative.take_initiative(entry.controller);
            }
            StackEffect::GainLife { amount } => {
                if let Some(p) = self.players.get_mut(&entry.controller) {
                    p.life = p
                        .life
                        .saturating_add(i32::try_from(*amount).unwrap_or(i32::MAX));
                }
            }
            StackEffect::LoyaltyEffect { .. } | StackEffect::Custom { .. } => {}
        }
    }

    fn route_stack_entry_to_graveyard(
        &mut self,
        entry: &StackEntry,
    ) -> Option<PendingCommandZoneChoice> {
        if let StackEntryKind::Spell {
            is_commander,
            owner,
            ..
        } = entry.kind
        {
            if let Some(p) = self.players.get_mut(&owner) {
                p.graveyard.push(entry.id);
            }
            if is_commander {
                return Some(self.emit_command_zone_choice(
                    entry.id,
                    owner,
                    ZoneKind::Stack,
                    ZoneKind::Graveyard,
                ));
            }
        }
        None
    }

    /// Moves a permanent from the battlefield to `destination` (graveyard/exile/hand/library),
    /// detaching attachments and emitting a CR 903.9a prompt if it is a commander.
    pub fn move_permanent_to_zone(
        &mut self,
        object_id: ObjectId,
        destination: ZoneKind,
    ) -> Option<PendingCommandZoneChoice> {
        let perm = self.permanents.remove(&object_id)?;
        let _ = self.planeswalkers.remove(&object_id);
        let _ = self.attachments.remove(&object_id);
        let _ = self.attachment_bonuses.remove(&object_id);

        let mut all_attachments: Vec<AttachmentState> =
            self.attachments.values().cloned().collect();
        let detached = detach_on_host_departure(&mut all_attachments, object_id);
        for att in all_attachments {
            let _ = self.attachments.insert(att.object_id, att);
        }
        // Leave detached equipment unattached; Auras will be cleaned by CR 704.5m SBA loop.
        let _ = detached;

        if let Some(owner_player) = self.players.get_mut(&perm.owner) {
            match destination {
                ZoneKind::Graveyard => owner_player.graveyard.push(object_id),
                ZoneKind::Exile => owner_player.exile.push(object_id),
                ZoneKind::Hand => owner_player.hand.push(object_id),
                ZoneKind::Library => owner_player.library.push(object_id),
                ZoneKind::Command => owner_player.command_zone.push(object_id),
                ZoneKind::Battlefield | ZoneKind::Stack => {}
            }
        }

        if perm.is_commander
            && let Some(dest) = zone_to_replacement_destination(destination)
            && ef_mtg_rules::layers::commander_zone_change_replacement(perm.owner, dest, true)
                .redirected_to_command_zone
        {
            return Some(self.emit_command_zone_choice(
                object_id,
                perm.owner,
                ZoneKind::Battlefield,
                destination,
            ));
        }
        None
    }

    fn emit_command_zone_choice(
        &mut self,
        commander_id: ObjectId,
        owner: PlayerId,
        from: ZoneKind,
        destination: ZoneKind,
    ) -> PendingCommandZoneChoice {
        let choice_id = self.next_choice_id;
        self.next_choice_id = self.next_choice_id.saturating_add(1);
        let choice = PendingCommandZoneChoice {
            choice_id,
            commander_id,
            owner,
            from,
            destination,
        };
        self.pending_command_choices.push(choice.clone());
        choice
    }

    /// Resolves a pending CR 903.9a/b owner decision (`MoveToCommandZone` vs `StayInZone`)
    /// via `ef_mtg_rules::layers::commander_zone_change_replacement`.
    pub fn resolve_command_zone_choice(
        &mut self,
        choice_id: u64,
        decision: CommandZoneDecision,
    ) -> Result<ZoneKind, BridgeError> {
        let Some(pos) = self
            .pending_command_choices
            .iter()
            .position(|c| c.choice_id == choice_id)
        else {
            return Err(BridgeError::UnknownCommandZoneChoice(choice_id));
        };
        let choice = self.pending_command_choices.remove(pos);

        let redirected = zone_to_replacement_destination(choice.destination).is_some_and(|dest| {
            ef_mtg_rules::layers::commander_zone_change_replacement(
                choice.owner,
                dest,
                decision == CommandZoneDecision::MoveToCommandZone,
            )
            .redirected_to_command_zone
        });

        if redirected {
            if let Some(p) = self.players.get_mut(&choice.owner) {
                match choice.destination {
                    ZoneKind::Graveyard => p.graveyard.retain(|&id| id != choice.commander_id),
                    ZoneKind::Exile => p.exile.retain(|&id| id != choice.commander_id),
                    ZoneKind::Hand => p.hand.retain(|&id| id != choice.commander_id),
                    ZoneKind::Library => p.library.retain(|&id| id != choice.commander_id),
                    _ => {}
                }
                if !p.command_zone.contains(&choice.commander_id) {
                    p.command_zone.push(choice.commander_id);
                }
            }
            Ok(ZoneKind::Command)
        } else {
            Ok(choice.destination)
        }
    }

    /// Evaluates CR 903.9a/b commander zone-change replacement routing for a battlefield
    /// permanent without mutating bridge state.
    #[must_use]
    pub fn evaluate_commander_zone_replacement(
        &self,
        commander_id: ObjectId,
        destination: ZoneKind,
        owner_chooses_command_zone: bool,
    ) -> Option<ef_mtg_rules::layers::CommanderReplacementDecision> {
        let perm = self.permanents.get(&commander_id)?;
        if !perm.is_commander {
            return None;
        }
        let dest = zone_to_replacement_destination(destination)?;
        Some(ef_mtg_rules::layers::commander_zone_change_replacement(
            perm.owner,
            dest,
            owner_chooses_command_zone,
        ))
    }

    /// Evaluates CR 613.8 dependency-aware continuous effects against a bridge permanent.
    pub fn evaluate_permanent_layers_cr613(
        &self,
        object_id: ObjectId,
        effects: &[ef_mtg_rules::layers::ContinuousEffect],
        explicit_edges: &[ef_mtg_rules::layers::LayerDependencyEdge],
        skip_if_source_stripped: bool,
    ) -> Result<
        (
            ef_mtg_rules::layers::EffectiveCharacteristics,
            ef_mtg_rules::layers::LayerOrderPlan,
        ),
        BridgeError,
    > {
        let perm = self
            .permanents
            .get(&object_id)
            .ok_or(BridgeError::UnknownPermanent(object_id))?;
        let (power, toughness) = self
            .effective_stats(object_id)
            .unwrap_or((perm.base_power, perm.base_toughness));
        let type_name = match perm.kind {
            HostKind::Creature => "Creature",
            HostKind::Land => "Land",
            HostKind::Other => "Permanent",
        };
        let keywords: BTreeSet<ef_mtg_rules::KeywordAbility> = self
            .effective_keywords(object_id)
            .into_iter()
            .filter_map(map_combat_keyword_to_rules)
            .collect();
        let base = ef_mtg_rules::layers::BaseCharacteristics {
            object_id: perm.object_id,
            name: perm.name.clone(),
            controller: perm.controller,
            types: vec![type_name.to_owned()],
            colors: ef_mtg_rules::ColorIdentity::EMPTY,
            keywords,
            power,
            toughness,
            counters: BTreeMap::new(),
            text_tags: Vec::new(),
        };
        Ok(ef_mtg_rules::layers::evaluate_layers_with_dependencies(
            &base,
            effects,
            explicit_edges,
            skip_if_source_stripped,
        ))
    }

    /// Topologically sorts CR 613 continuous effects using `ef_mtg_rules::layers`.
    #[must_use]
    pub fn sort_layer_effects_cr613(
        effects: &[ef_mtg_rules::layers::ContinuousEffect],
        explicit_edges: &[ef_mtg_rules::layers::LayerDependencyEdge],
    ) -> ef_mtg_rules::layers::LayerOrderPlan {
        ef_mtg_rules::layers::sort_layer_effects_with_dependencies(effects, explicit_edges)
    }

    /// Resolves a CR 614-616 replacement effect chain for a pod event deterministically.
    #[must_use]
    pub fn resolve_replacement_chain_cr614_616(
        &self,
        affected_player: PlayerId,
        initial_destination: ef_mtg_rules::layers::ReplacementDestination,
        candidates: &[ef_mtg_rules::layers::OrderedReplacementEntry],
        player_choice_queue: &[u64],
        already_applied: &BTreeSet<u64>,
    ) -> ef_mtg_rules::layers::ReplacementChainOutcome {
        ef_mtg_rules::layers::resolve_replacement_chain(
            affected_player,
            initial_destination,
            candidates,
            player_choice_queue,
            already_applied,
        )
    }

    /// Returns effective `(power, toughness)` of a permanent including attachment bonuses.
    #[must_use]
    pub fn effective_stats(&self, object_id: ObjectId) -> Option<(i32, i32)> {
        let perm = self.permanents.get(&object_id)?;
        let mut p = perm.base_power;
        let mut t = perm.base_toughness;
        for att in self.attachments.values() {
            if att.attached_to == Some(object_id)
                && let Some(bonus) = self.attachment_bonuses.get(&att.object_id)
            {
                p = p.saturating_add(bonus.power);
                t = t.saturating_add(bonus.toughness);
            }
        }
        Some((p, t))
    }

    /// Returns effective keyword set of a permanent including attachment bonuses.
    #[must_use]
    pub fn effective_keywords(&self, object_id: ObjectId) -> BTreeSet<CombatKeyword> {
        let Some(perm) = self.permanents.get(&object_id) else {
            return BTreeSet::new();
        };
        let mut kw = perm.keywords.clone();
        for att in self.attachments.values() {
            if att.attached_to == Some(object_id)
                && let Some(bonus) = self.attachment_bonuses.get(&att.object_id)
            {
                kw.extend(bonus.keywords.iter().copied());
            }
        }
        kw
    }

    /// Resolves CR 508-510 multi-blocker combat, checks binding politics deals, applies life,
    /// taps non-vigilant attackers, transfers Monarch/Initiative on combat damage, and executes
    /// the CR 704 fixed-point SBA loop.
    pub fn execute_combat(
        &mut self,
        active_player: PlayerId,
        attackers: &[AttackerDecl],
        blocker_orders: &[BlockerOrder],
    ) -> Result<
        (
            MultiBlockerCombatResult,
            Vec<PendingCommandZoneChoice>,
            Vec<BridgeSbaEvent>,
        ),
        BridgeError,
    > {
        self.ensure_active_player(active_player)?;
        // Enforce active binding `NoAttackUntilTurn` deals.
        let current_turn = self.turn_order.turn_number();
        for decl in attackers {
            for deal in self.politics.active_deals() {
                if self.deal_enforcement.get(&deal.id) == Some(&DealEnforcement::Binding)
                    && let DealTerms::NoAttackUntilTurn { until_turn } = deal.terms
                    && current_turn <= until_turn
                    && ((deal.proposer == active_player && deal.counterparty == decl.defender)
                        || (deal.counterparty == active_player && deal.proposer == decl.defender))
                {
                    return Err(BridgeError::BindingDealViolation {
                        deal_id: deal.id,
                        defender: decl.defender,
                    });
                }
            }
        }

        let valid_defenders: BTreeSet<PlayerId> = self
            .players
            .values()
            .filter(|p| p.status == PlayerStatus::Active && p.id != active_player)
            .map(|p| p.id)
            .collect();

        let mut snapshots = self.build_combat_snapshots();
        validate_attackers(active_player, attackers, &snapshots, &valid_defenders)?;
        validate_blocker_orders(attackers, blocker_orders, &snapshots)?;

        let result = resolve_multi_blocker_combat(
            attackers,
            blocker_orders,
            &mut snapshots,
            &mut self.commander_tracker,
        );

        for &atk in &result.attackers_to_tap {
            if let Some(p) = self.permanents.get_mut(&atk) {
                p.tapped = TapState::Tapped;
            }
        }
        for (&obj_id, &dmg) in &result.creature_damage_totals {
            if let Some(p) = self.permanents.get_mut(&obj_id) {
                p.marked_damage = p.marked_damage.saturating_add(dmg);
            }
        }
        for (&pid, &loss) in &result.player_life_lost {
            if let Some(p) = self.players.get_mut(&pid) {
                p.life = p
                    .life
                    .saturating_sub(i32::try_from(loss).unwrap_or(i32::MAX));
            }
        }
        for (&pid, &gain) in &result.player_life_gained {
            if let Some(p) = self.players.get_mut(&pid) {
                p.life = p
                    .life
                    .saturating_add(i32::try_from(gain).unwrap_or(i32::MAX));
            }
        }

        let mut choices = Vec::new();
        for &dead_id in &result.destroyed_creatures {
            if let Some(c) = self.move_permanent_to_zone(dead_id, ZoneKind::Graveyard) {
                choices.push(c);
            }
        }

        // Transfer Monarch (CR 724.2) and Initiative (CR 725.2) on combat damage to players.
        for hit in &result.player_hits {
            if hit.amount > 0 {
                let _ = self
                    .monarch
                    .steal_on_combat_damage(hit.attacker_controller, hit.defender);
                let _ = self
                    .initiative
                    .steal_on_combat_damage(hit.attacker_controller, hit.defender);
            }
        }

        let sba_events = self.run_state_based_actions_loop(&mut choices);
        Ok((result, choices, sba_events))
    }

    fn build_combat_snapshots(&self) -> BTreeMap<ObjectId, CreatureCombatSnapshot> {
        let mut map = BTreeMap::new();
        for perm in self.permanents.values() {
            if perm.kind != HostKind::Creature {
                continue;
            }
            let (power, toughness) = self
                .effective_stats(perm.object_id)
                .unwrap_or((perm.base_power, perm.base_toughness));
            let _ = map.insert(
                perm.object_id,
                CreatureCombatSnapshot {
                    object_id: perm.object_id,
                    controller: perm.controller,
                    power,
                    toughness,
                    marked_damage: perm.marked_damage,
                    tapped: perm.tapped,
                    summoning_sick: perm.summoning_sick,
                    is_commander: perm.is_commander,
                    keywords: self.effective_keywords(perm.object_id),
                },
            );
        }
        map
    }

    /// Runs the CR 704 State-Based Actions fixed-point loop until no further SBAs apply.
    pub fn run_state_based_actions_loop(
        &mut self,
        pending_choices: &mut Vec<PendingCommandZoneChoice>,
    ) -> Vec<BridgeSbaEvent> {
        let mut all_events = Vec::new();
        for _ in 0..32 {
            let mut changed = false;

            // 1. Player loss checks (CR 704.5a/b/c, CR 903.10a).
            let active_ids: Vec<PlayerId> = self
                .players
                .values()
                .filter(|p| p.status == PlayerStatus::Active)
                .map(|p| p.id)
                .collect();

            for pid in active_ids {
                let reason = {
                    let Some(p) = self.players.get(&pid) else {
                        continue;
                    };
                    if p.life <= 0 {
                        Some(LossReason::ZeroOrLessLife)
                    } else if p.drew_from_empty_library {
                        Some(LossReason::EmptyLibraryDraw)
                    } else if p.poison >= LETHAL_POISON_COUNTERS {
                        Some(LossReason::LethalPoison)
                    } else {
                        self.commander_tracker
                            .lethal_commander_damage(pid)
                            .map(|(cmdr, _)| LossReason::LethalCommanderDamage(cmdr))
                    }
                };

                if let Some(loss_reason) = reason {
                    let cleanup = self.eliminate_player(pid, loss_reason);
                    all_events.push(BridgeSbaEvent::PlayerEliminated {
                        player: pid,
                        reason: loss_reason,
                    });
                    all_events.push(cleanup);
                    changed = true;
                }
            }

            // 2. Creature zero toughness & lethal damage (CR 704.5f/g).
            let mut destroy_creatures = Vec::new();
            for perm in self.permanents.values() {
                if perm.kind != HostKind::Creature {
                    continue;
                }
                let (_, eff_t) = self
                    .effective_stats(perm.object_id)
                    .unwrap_or((perm.base_power, perm.base_toughness));
                if eff_t <= 0 {
                    destroy_creatures.push(perm.object_id);
                    continue;
                }
                if !self
                    .effective_keywords(perm.object_id)
                    .contains(&CombatKeyword::Indestructible)
                    && perm.marked_damage >= u32::try_from(eff_t).unwrap_or(u32::MAX)
                {
                    destroy_creatures.push(perm.object_id);
                }
            }
            for obj_id in destroy_creatures {
                if let Some(choice) = self.move_permanent_to_zone(obj_id, ZoneKind::Graveyard) {
                    pending_choices.push(choice);
                }
                all_events.push(BridgeSbaEvent::CreatureDestroyed { object_id: obj_id });
                changed = true;
            }

            // 3. Planeswalker zero loyalty (CR 704.5i).
            let pw_list: Vec<PlaneswalkerState> = self.planeswalkers.values().cloned().collect();
            for action in check_planeswalker_sba(&pw_list) {
                let ef_mtg_mechanics::PlaneswalkerSbaAction::PutIntoGraveyard { object_id, .. } =
                    action;
                if let Some(choice) = self.move_permanent_to_zone(object_id, ZoneKind::Graveyard) {
                    pending_choices.push(choice);
                }
                let _ = self.planeswalkers.remove(&object_id);
                all_events.push(BridgeSbaEvent::PlaneswalkerZeroLoyalty { object_id });
                changed = true;
            }

            // 4. Attachments (CR 704.5m Auras to GY, CR 704.5n Equipment unattach).
            let att_list: Vec<AttachmentState> = self.attachments.values().cloned().collect();
            let host_snaps: Vec<HostSnapshot> = self
                .permanents
                .values()
                .map(|p| HostSnapshot {
                    object_id: p.object_id,
                    controller: p.controller,
                    kind: p.kind,
                    legal_for_aura: true,
                })
                .collect();
            for action in check_attachment_sba(&att_list, &host_snaps) {
                match action {
                    AttachmentSbaAction::PutAuraIntoGraveyard { object_id, .. } => {
                        let _ = self.move_permanent_to_zone(object_id, ZoneKind::Graveyard);
                        let _ = self.attachments.remove(&object_id);
                        let _ = self.attachment_bonuses.remove(&object_id);
                        all_events.push(BridgeSbaEvent::AuraPutInGraveyard { object_id });
                        changed = true;
                    }
                    AttachmentSbaAction::UnattachEquipment {
                        object_id,
                        previous_host,
                        ..
                    } => {
                        if let Some(att) = self.attachments.get_mut(&object_id) {
                            att.attached_to = None;
                        }
                        all_events.push(BridgeSbaEvent::EquipmentUnattached {
                            object_id,
                            previous_host,
                        });
                        changed = true;
                    }
                    AttachmentSbaAction::UnattachFortification { object_id, .. } => {
                        if let Some(att) = self.attachments.get_mut(&object_id) {
                            att.attached_to = None;
                        }
                        changed = true;
                    }
                }
            }

            if !changed {
                break;
            }
        }
        all_events
    }

    /// Eliminates a player and executes full CR 800.4a leave-game cleanup.
    pub fn eliminate_player(&mut self, player: PlayerId, reason: LossReason) -> BridgeSbaEvent {
        if let Some(p) = self.players.get_mut(&player) {
            p.status = PlayerStatus::Lost(reason);
        }
        self.turn_order.mark_eliminated(player);

        let mut removed_owned_permanents = Vec::new();
        let mut returned_permanents = Vec::new();
        for (&obj_id, perm) in &self.permanents {
            if perm.owner == player {
                removed_owned_permanents.push(obj_id);
            } else if perm.controller == player {
                returned_permanents.push((obj_id, perm.owner));
            }
        }

        for &obj_id in &removed_owned_permanents {
            let _ = self.permanents.remove(&obj_id);
            let _ = self.planeswalkers.remove(&obj_id);
            let _ = self.attachments.remove(&obj_id);
            let _ = self.attachment_bonuses.remove(&obj_id);
        }
        let mut returned_ids = Vec::with_capacity(returned_permanents.len());
        for (obj_id, owner) in returned_permanents {
            if let Some(perm) = self.permanents.get_mut(&obj_id) {
                perm.controller = owner;
            }
            if let Some(pw) = self.planeswalkers.get_mut(&obj_id) {
                pw.controller = owner;
            }
            if let Some(att) = self.attachments.get_mut(&obj_id) {
                att.controller = owner;
            }
            returned_ids.push(obj_id);
        }
        self.planeswalkers
            .retain(|id, pw| pw.controller != player || self.permanents.contains_key(id));
        let orphan_atts: Vec<ObjectId> = self
            .attachments
            .iter()
            .filter(|(id, att)| att.controller == player && !self.permanents.contains_key(*id))
            .map(|(&id, _)| id)
            .collect();
        for att_id in orphan_atts {
            let _ = self.attachments.remove(&att_id);
            let _ = self.attachment_bonuses.remove(&att_id);
        }

        let removed_stack_items = self.stack.remove_by_player(player).len();

        // Clear monarch / initiative if held by the leaving player.
        if self.monarch.holder == Some(player) {
            self.monarch.clear();
        }
        if self.initiative.holder == Some(player) {
            self.initiative.holder = None;
        }

        BridgeSbaEvent::PlayerLeftGameCleanup {
            player,
            removed_owned_permanents,
            returned_permanents: returned_ids,
            removed_stack_items,
        }
    }

    /// Advances to the next turn, untapping the active player's permanents, clearing
    /// summoning sickness, clearing marked damage, and resetting planeswalker loyalty flags.
    pub fn advance_turn(&mut self) -> Option<PlayerId> {
        let next = self.turn_order.advance_turn()?;
        self.phase = Phase::PrecombatMain;
        for perm in self.permanents.values_mut() {
            perm.marked_damage = 0;
            if perm.controller == next {
                perm.tapped = TapState::Untapped;
                perm.summoning_sick = false;
            }
        }
        for pw in self.planeswalkers.values_mut() {
            if pw.controller == next {
                reset_loyalty_activation(pw);
            }
        }
        for p in self.players.values_mut() {
            p.mana_pool.empty_on_step_end();
        }
        Some(next)
    }

    /// Proposes a table politics deal (binding or non-binding).
    pub fn propose_deal(
        &mut self,
        proposer: PlayerId,
        counterparty: PlayerId,
        terms: DealTerms,
        enforcement: DealEnforcement,
    ) -> Result<DealId, BridgeError> {
        let id = self
            .politics
            .propose_deal(proposer, counterparty, terms, self.turn_order.turn_number())
            .map_err(|e| BridgeError::Politics(e.to_string()))?;
        let _ = self.deal_enforcement.insert(id, enforcement);
        Ok(id)
    }

    /// Accepts a proposed table politics deal.
    pub fn accept_deal(&mut self, id: DealId, acceptor: PlayerId) -> Result<(), BridgeError> {
        self.politics
            .accept_deal(id, acceptor)
            .map_err(|e| BridgeError::Politics(e.to_string()))
    }

    /// Posts a message to the threat-table politics chat log (bounded to [`MAX_CHAT_LOG_ENTRIES`]).
    pub fn post_chat(
        &mut self,
        sender: PlayerId,
        text: impl Into<String>,
        threat_target: Option<PlayerId>,
    ) {
        if self.chat_log.len() >= MAX_CHAT_LOG_ENTRIES {
            let overflow = self.chat_log.len() - MAX_CHAT_LOG_ENTRIES + 1;
            let _ = self.chat_log.drain(..overflow);
        }
        self.chat_log.push(PoliticsChatEntry {
            turn: self.turn_order.turn_number(),
            sender,
            text: text.into(),
            threat_target,
        });
    }

    /// Registers an Equipment or Aura attachment on the battlefield.
    pub fn add_attachment(&mut self, state: AttachmentState, bonus: AttachmentBonus) {
        let id = state.object_id;
        let _ = self.attachments.insert(id, state);
        let _ = self.attachment_bonuses.insert(id, bonus);
    }

    /// Registers a Planeswalker loyalty tracker on the battlefield.
    pub fn add_planeswalker(&mut self, state: PlaneswalkerState) {
        let _ = self.planeswalkers.insert(state.object_id, state);
    }

    /// Returns the number of Aura attachments currently registered (helper for callers/tests).
    #[must_use]
    pub fn aura_count(&self) -> usize {
        self.attachments
            .values()
            .filter(|a| a.kind == AttachmentKind::Aura)
            .count()
    }
}

const fn zone_to_replacement_destination(
    zone: ZoneKind,
) -> Option<ef_mtg_rules::layers::ReplacementDestination> {
    use ef_mtg_rules::layers::ReplacementDestination;
    match zone {
        ZoneKind::Battlefield => Some(ReplacementDestination::Battlefield),
        ZoneKind::Graveyard => Some(ReplacementDestination::Graveyard),
        ZoneKind::Exile => Some(ReplacementDestination::Exile),
        ZoneKind::Hand => Some(ReplacementDestination::Hand),
        ZoneKind::Library => Some(ReplacementDestination::Library),
        ZoneKind::Command => Some(ReplacementDestination::CommandZone),
        ZoneKind::Stack => None,
    }
}

const fn map_combat_keyword_to_rules(kw: CombatKeyword) -> Option<ef_mtg_rules::KeywordAbility> {
    use ef_mtg_rules::KeywordAbility;
    match kw {
        CombatKeyword::Flying => Some(KeywordAbility::Flying),
        CombatKeyword::Reach => Some(KeywordAbility::Reach),
        CombatKeyword::Menace => Some(KeywordAbility::Menace),
        CombatKeyword::Trample => Some(KeywordAbility::Trample),
        CombatKeyword::Deathtouch => Some(KeywordAbility::Deathtouch),
        CombatKeyword::FirstStrike => Some(KeywordAbility::FirstStrike),
        CombatKeyword::Lifelink => Some(KeywordAbility::Lifelink),
        CombatKeyword::Vigilance => Some(KeywordAbility::Vigilance),
        CombatKeyword::Haste => Some(KeywordAbility::Haste),
        CombatKeyword::Defender => Some(KeywordAbility::Defender),
        CombatKeyword::DoubleStrike
        | CombatKeyword::Indestructible
        | CombatKeyword::Hexproof
        | CombatKeyword::Ward(_) => None,
    }
}
