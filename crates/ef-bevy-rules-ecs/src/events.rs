#![forbid(unsafe_code)]
//! Bevy `Observer` domain events emitted atomically during `CommitAction`, `StateBasedActionsLoop`,
//! and `FlushApnapTriggers`.

use bevy::prelude::*;
use ef_mtg_rules::{DestroyReason, DfcFace, LossReason, PlayerId, ZoneKind};

use crate::components::{ObjectIdentity, RulesTarget};
use crate::turn::TurnStep;

/// Emitted whenever an MTG object moves between zones (CR 400.7 fresh identity assigned).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct ZoneChanged {
    /// Moving ECS object entity.
    pub object: Entity,
    /// Previous CR 400.7 identity before leaving `from_zone`.
    pub old_identity: ObjectIdentity,
    /// Fresh CR 400.7 identity assigned upon entering `to_zone`.
    pub new_identity: ObjectIdentity,
    /// Origin zone entity.
    pub from_zone: Entity,
    /// Origin zone kind.
    pub from_kind: ZoneKind,
    /// Destination zone entity.
    pub to_zone: Entity,
    /// Destination zone kind.
    pub to_kind: ZoneKind,
}

/// Emitted when a spell is legally cast and placed onto the LIFO stack (CR 601.2).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct SpellCast {
    /// Spell entity now on the stack.
    pub object: Entity,
    /// Fresh stack-object CR 400.7 identity.
    pub identity: ObjectIdentity,
    /// Casting player seat entity.
    pub caster: Entity,
    /// Casting player ID.
    pub caster_id: PlayerId,
    /// Whether cast from the command zone (CR 903.8).
    pub from_command_zone: bool,
    /// Declared targets.
    pub targets: Vec<RulesTarget>,
}

/// Emitted when combat or non-combat damage is dealt (CR 120).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct DamageDealt {
    /// Source permanent or spell entity, if known.
    pub source: Option<Entity>,
    /// Player entity damaged, if targeting a player.
    pub target_player: Option<Entity>,
    /// Permanent entity damaged, if targeting a creature.
    pub target_permanent: Option<Entity>,
    /// Damage amount after CR 614 replacements.
    pub amount: u32,
    /// Whether this was combat damage.
    pub is_combat: bool,
    /// Whether this was commander combat damage (CR 903.10a).
    pub is_commander: bool,
}

/// Emitted when the turn step or active turn advances (CR 500-514).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseChanged {
    /// Current 1-based turn number after the transition.
    pub turn_number: u32,
    /// Step exited.
    pub from_step: TurnStep,
    /// Step entered.
    pub to_step: TurnStep,
    /// Active player ID after the transition.
    pub active_seat: PlayerId,
}

/// Emitted when combat damage resolution finishes during `CombatDamage`.
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct CombatResolved {
    /// Turn number when combat resolved.
    pub turn_number: u32,
    /// Attacking creature entities that participated.
    pub attackers: Vec<Entity>,
    /// Number of discrete damage events emitted.
    pub damage_events: usize,
    /// Total combat damage dealt to players.
    pub total_player_damage: u32,
}

/// Discrete state-based action outcome recorded during `StateBasedActionsLoop` (CR 704.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SbaKind {
    /// Player eliminated (0 life, 10 poison, 21 commander damage, empty library draw).
    PlayerLoses(LossReason),
    /// Creature destroyed (0 toughness or lethal damage).
    DestroyCreature(DestroyReason),
    /// Duplicate legendary permanent moved to graveyard (CR 704.5j).
    LegendRuleSacrifice,
    /// Unattached Aura moved to graveyard (CR 704.5m).
    UnattachedAura,
    /// Equipment detached from invalid permanent (CR 704.5n).
    UnattachedEquipment,
    /// `+1/+1` and `-1/-1` counters annihilated (CR 704.5q).
    CounterAnnihilation(u32),
    /// Token in a non-battlefield zone ceased to exist (CR 704.5d).
    TokenCeasedToExist(ZoneKind),
    /// Planeswalker with 0 loyalty put into owner's graveyard (CR 704.5i).
    PlaneswalkerZeroLoyalty,
    /// Saga sacrificed after final chapter left the stack (CR 704.5s / CR 714.4).
    SagaFinalChapterSacrifice,
}

/// Emitted whenever a state-based action fires.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SbaApplied {
    /// Affected player or permanent entity.
    pub entity: Entity,
    /// Which CR 704.5 action fired.
    pub kind: SbaKind,
}

/// Emitted when a pending trigger is flushed onto the stack in APNAP order (CR 603.3).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct TriggerFlushed {
    /// Spawned stack trigger entity.
    pub stack_entity: Entity,
    /// Trigger controller ID.
    pub controller_id: PlayerId,
    /// Trigger display label.
    pub label: String,
}

/// Emitted when a planeswalker loyalty ability is legally activated (CR 306.5d / CR 606).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoyaltyActivated {
    /// Planeswalker permanent entity.
    pub entity: Entity,
    /// Controller activating the ability.
    pub controller_id: PlayerId,
    /// Applied loyalty counter delta.
    pub delta: i32,
    /// Loyalty counters before activation.
    pub previous_loyalty: u32,
    /// Loyalty counters after activation.
    pub new_loyalty: u32,
}

/// Emitted when a Saga chapter ability triggers from lore counter advancement (CR 714.2b).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct SagaChapterTriggered {
    /// Saga permanent entity.
    pub entity: Entity,
    /// Controller of the Saga.
    pub controller_id: PlayerId,
    /// 1-based chapter numeral triggered.
    pub chapter: u32,
    /// Human-readable chapter label.
    pub label: String,
}

/// Emitted when a transforming DFC flips between front and back faces (CR 712.18).
#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct PermanentTransformed {
    /// Transforming permanent entity.
    pub entity: Entity,
    /// Preserved CR 400.7 object identity.
    pub identity: ObjectIdentity,
    /// Face before transforming.
    pub from_face: DfcFace,
    /// Face after transforming.
    pub to_face: DfcFace,
    /// Display name of the new active face.
    pub new_name: String,
}

/// Append-only observer log capturing all domain events emitted during headless execution.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct RulesEventLog {
    /// Every [`ZoneChanged`] event observed.
    pub zone_changes: Vec<ZoneChanged>,
    /// Every [`SpellCast`] event observed.
    pub spells_cast: Vec<SpellCast>,
    /// Every [`DamageDealt`] event observed.
    pub damages_dealt: Vec<DamageDealt>,
    /// Every [`PhaseChanged`] event observed.
    pub phase_changes: Vec<PhaseChanged>,
    /// Every [`CombatResolved`] event observed.
    pub combats_resolved: Vec<CombatResolved>,
    /// Every [`SbaApplied`] event observed.
    pub sbas_applied: Vec<SbaApplied>,
    /// Every [`TriggerFlushed`] event observed.
    pub triggers_flushed: Vec<TriggerFlushed>,
    /// Every [`LoyaltyActivated`] event observed.
    pub loyalty_activations: Vec<LoyaltyActivated>,
    /// Every [`SagaChapterTriggered`] event observed.
    pub saga_chapters_triggered: Vec<SagaChapterTriggered>,
    /// Every [`PermanentTransformed`] event observed.
    pub permanents_transformed: Vec<PermanentTransformed>,
}

impl RulesEventLog {
    /// Clears all recorded events.
    pub fn clear(&mut self) {
        self.zone_changes.clear();
        self.spells_cast.clear();
        self.damages_dealt.clear();
        self.phase_changes.clear();
        self.combats_resolved.clear();
        self.sbas_applied.clear();
        self.triggers_flushed.clear();
        self.loyalty_activations.clear();
        self.saga_chapters_triggered.clear();
        self.permanents_transformed.clear();
    }
}

/// Default observer recording [`ZoneChanged`] events into [`RulesEventLog`].
pub fn observe_zone_changed(event: On<ZoneChanged>, mut log: ResMut<RulesEventLog>) {
    log.zone_changes.push(event.event().clone());
}

/// Default observer recording [`SpellCast`] events into [`RulesEventLog`].
pub fn observe_spell_cast(event: On<SpellCast>, mut log: ResMut<RulesEventLog>) {
    log.spells_cast.push(event.event().clone());
}

/// Default observer recording [`DamageDealt`] events into [`RulesEventLog`].
pub fn observe_damage_dealt(event: On<DamageDealt>, mut log: ResMut<RulesEventLog>) {
    log.damages_dealt.push(event.event().clone());
}

/// Default observer recording [`PhaseChanged`] events into [`RulesEventLog`].
pub fn observe_phase_changed(event: On<PhaseChanged>, mut log: ResMut<RulesEventLog>) {
    log.phase_changes.push(*event.event());
}

/// Default observer recording [`CombatResolved`] events into [`RulesEventLog`].
pub fn observe_combat_resolved(event: On<CombatResolved>, mut log: ResMut<RulesEventLog>) {
    log.combats_resolved.push(event.event().clone());
}

/// Default observer recording [`SbaApplied`] events into [`RulesEventLog`].
pub fn observe_sba_applied(event: On<SbaApplied>, mut log: ResMut<RulesEventLog>) {
    log.sbas_applied.push(*event.event());
}

/// Default observer recording [`TriggerFlushed`] events into [`RulesEventLog`].
pub fn observe_trigger_flushed(event: On<TriggerFlushed>, mut log: ResMut<RulesEventLog>) {
    log.triggers_flushed.push(event.event().clone());
}

/// Default observer recording [`LoyaltyActivated`] events into [`RulesEventLog`].
pub fn observe_loyalty_activated(event: On<LoyaltyActivated>, mut log: ResMut<RulesEventLog>) {
    log.loyalty_activations.push(*event.event());
}

/// Default observer recording [`SagaChapterTriggered`] events into [`RulesEventLog`].
pub fn observe_saga_chapter_triggered(
    event: On<SagaChapterTriggered>,
    mut log: ResMut<RulesEventLog>,
) {
    log.saga_chapters_triggered.push(event.event().clone());
}

/// Default observer recording [`PermanentTransformed`] events into [`RulesEventLog`].
pub fn observe_permanent_transformed(
    event: On<PermanentTransformed>,
    mut log: ResMut<RulesEventLog>,
) {
    log.permanents_transformed.push(event.event().clone());
}
