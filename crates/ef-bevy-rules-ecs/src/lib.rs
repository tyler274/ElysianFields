#![forbid(unsafe_code)]
//! Authoritative ECS-first MTG and 4-player Commander rules engine plugin on Bevy `0.20.1`.
//!
//! Exports [`MtgRulesEcsPlugin`], the dedicated single-threaded [`RulesSchedule`],
//! CR 400.7 identity-tracked components, CR 613.1-613.11 layer evaluation via
//! [`ef_layer_dependency_solver`], CR 704.5 fixed-point SBAs, CR 727 recursive subgames
//! with isolated child Bevy [`bevy::ecs::world::World`]s, and 3-tier `bevy_replicon 0.45.11`
//! visibility enforcement.

pub mod actions;
pub mod components;
pub mod cr301_parity;
pub mod cr706_parity;
pub mod error;
pub mod events;
pub mod layer_order_and_sba_bounds;
pub mod layers;
pub mod parity;
pub mod plugin;
pub mod replication;
pub mod schedule;
pub mod subgames;
pub mod swarm;
pub mod swarm_3d_bridge;
pub mod turn;

pub use actions::{
    ActionAuditEntry, ActionAuditLog, ActionQueue, LegendRuleChoices, ReplacementRegistry,
    ReplacementRule, RulesAction, StagedAction, StagingRollbackSnapshot,
};
pub use components::{
    AttachedTo, CommanderDamageLedger, CommanderOf, CommanderTax, ContinuousEffectData,
    ContinuousEffectEntity, Controller, Counters, DamageMarked, DfcComponent,
    EffectiveCharacteristics, Eliminated, ExternalObjectId, FaceDown, IdentityAllocator, InZone,
    LifeTotal, ManaPoolComponent, MtgObjectEntity, ObjectIdentity, Owner, PendingTriggerData,
    PendingTriggerEntity, PlaneswalkerComponent, PlayerSeat, PoisonCounters,
    PrintedCharacteristics, RulesTarget, SagaComponent, StackEntryData, StackKind, SummoningSick,
    Tapped, Timestamp, TokenEntity, TokenStackCount, ZoneEntity, ZoneOrder,
    apply_dfc_face_to_printed, dfc_face_to_printed,
};
pub use cr301_parity::{
    ability_snapshot_from_ecs, apply_ecs_counter_annihilation, assert_ecs_entity_ability,
    diff_cr301_attachment_parity, sync_attachments_to_registry, sync_ecs_stat_counters_to_rules,
};
pub use cr706_parity::{
    AttackingObjectsResource, ChoiceAmountQueueResource, DayNightStateResource,
    DieRollQueueResource, DungeonRoomsResource, EmblemCountsResource,
    ManaAutoPaymentPolicyResource, WonPlayersResource, diff_cr706_ecs_parity,
    insert_cr706_parity_resources, sync_cr706_state_from_game,
};
pub use error::RulesEcsError;
pub use events::{
    CombatResolved, DamageDealt, LoyaltyActivated, PermanentTransformed, PhaseChanged,
    RulesEventLog, SagaChapterTriggered, SbaApplied, SbaKind, SpellCast, TriggerFlushed,
    ZoneChanged,
};
pub use layer_order_and_sba_bounds::{
    DEFAULT_SBA_ITERATION_CAP, DEFAULT_TRIGGER_QUEUE_CAP, MAX_CR613_SUBLAYER, MAX_SBA_ITERATIONS,
    MAX_TRIGGER_QUEUE_CAP, MIN_CR613_SUBLAYER, MIN_SBA_ITERATIONS, MIN_TRIGGER_QUEUE_CAP,
    RULES_ECS_BOUNDS_KANI_HARNESS_COUNT, RulesEcsBoundsError, TriggerQueueAdmission,
    admit_triggers_bounded_pure, clamp_sba_iteration_cap_pure, clamp_trigger_queue_cap_pure,
    cr613_layer_sort_key_pure, cr613_sort_key_of_solver_layer, cr613_sublayer_rank_pure,
    step_sba_iteration_pure, validate_sba_iteration_cap,
};
pub use layers::{LayerEvaluationSummary, evaluate_ecs_layers, evaluate_layers_system};
pub use parity::{
    RulesParitySnapshot, diff_parity_snapshots, snapshot_from_ecs_world, snapshot_from_mtg_rules,
};
pub use plugin::{
    MtgRulesEcsPlugin, build_headless_rules_app, run_rules_cycle, spawn_card_in_zone,
    spawn_commander, spawn_continuous_effect, spawn_dfc, spawn_match_pod, spawn_planeswalker,
    spawn_saga, spawn_token_in_zone,
};
pub use replication::{
    PrivateFaceDownComponent, PrivateHandComponent, PrivateScryComponent,
    PublicBattlefieldComponent, PublicExileComponent, PublicGraveyardComponent,
    PublicLifeComponent, PublicStackComponent, PublicTokenSwarmBucketComponent,
    PublicTurnStateComponent, RulesReplicationProtocolPlugin, RulesReplicationProxy,
    RulesSecurityAuditLog, ServerLibraryDeckComponent, ServerRngSeedComponent,
    audit_rules_tier2_filter_guard, audit_rules_tier3_isolation, sync_rules_to_replication,
};
pub use schedule::{
    MAX_SBA_FIXED_POINT_ITERATIONS, RulesSchedule, RulesSet, build_rules_schedule,
    count_legal_actions, find_object_entity, find_player_entity, find_zone_entity,
};
pub use subgames::{
    EcsLifeDelta, EcsSubgameConfig, EcsSubgameUnwindReport, SubgameFrameMeta, SubgameMetaStack,
    SubgameWorldStack, check_ecs_wish_boundary, enter_ecs_subgame, unwind_ecs_subgame,
};
pub use swarm::{
    BatchedTriggerEntry, BatchedTriggerQueue, CombatRole, LayerBucketDescriptor,
    MAX_REPLICATED_TOKEN_BUCKET_BYTES, MAX_SWARM_DISPLAY_INSTANCES, REPLICATED_TOKEN_BUCKET_BYTES,
    ReplicatedTokenBucket, SbaSweepSummary, SingleTriggerInstance, SplitBucketResult,
    SwarmPtSweepEffect, SwarmRulesStats, SwarmVisualBadge, TOKEN_FLAG_ATTACHMENT_FREE,
    TOKEN_FLAG_SUMMONING_SICK, TOKEN_FLAG_TAPPED, TOKEN_FLAG_TARGETED, TokenEquivalenceKey,
    TokenMutation, TokenStatusFlags, TokenSwarmBucket, TokenSwarmBucketLink, TokenSwarmRegistry,
    TriggerKind, apnap_rank_for_player, apply_token_swarm_pt_sweep, apply_token_swarm_sba_sweep,
    compute_counters_hash, display_instances_for_count, double_token_swarm_buckets,
    enqueue_batched_trigger_apnap, find_bucket_entity, flush_batched_triggers_as_stack_entries,
    format_token_badge_ascii, move_bucket_entity_to_owners_graveyard, refresh_swarm_rules_stats,
    spawn_token_swarm_bucket, split_token_swarm_bucket, sync_token_swarm_from_world,
};
pub use swarm_3d_bridge::{
    SwarmBadge3dBridgePlugin, swarm_visual_badge_to_adapter, sync_swarm_visual_badges_to_3d,
};
pub use turn::{PriorityState, SmartAutoPassPolicy, TurnOrderResource, TurnPhase, TurnStep};
