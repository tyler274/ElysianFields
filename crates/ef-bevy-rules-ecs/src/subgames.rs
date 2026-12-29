#![forbid(unsafe_code)]
//! CR 727 recursive subgame stack (`depth 0..=4`) spawning isolated child Bevy [`World`]s
//! and unwinding CR 727.4 life-halving outcomes using [`ef_recursive_subgame_engine`] invariants.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_recursive_subgame_engine::{
    LossPenalty, MAX_SUBGAME_DEPTH, SubgameOriginKind, SubgameOutcome, WishRejectionReason,
    apply_life_penalty, compute_life_loss,
};
use serde::{Deserialize, Serialize};

use crate::components::{
    CommanderDamageLedger, CommanderOf, CommanderTax, Controller, ExternalObjectId,
    IdentityAllocator, InZone, LifeTotal, ManaPoolComponent, MtgObjectEntity, Owner, PlayerSeat,
    PoisonCounters, PrintedCharacteristics, TokenStackCount, ZoneEntity, ZoneOrder,
};
use crate::error::RulesEcsError;
use crate::turn::{PriorityState, TurnOrderResource, TurnStep};

/// Configuration for spawning a nested CR 727 child Bevy `World`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsSubgameConfig {
    /// Hard maximum allowed nesting depth (`<= MAX_SUBGAME_DEPTH`, which is `4`).
    pub max_depth: usize,
    /// Starting life total inside the child subgame.
    pub starting_life: i32,
    /// Life-loss penalty applied to losing parent players on unwind (CR 727.4).
    pub penalty: LossPenalty,
    /// Subgame archetype.
    pub origin_kind: SubgameOriginKind,
    /// Display name of the spell creating this subgame.
    pub source_spell_name: String,
    /// Whether a subgame draw penalizes all participants (*Shahrazad* ruling: `true`).
    pub draw_penalizes_all: bool,
}

impl EcsSubgameConfig {
    /// Standard *Shahrazad*-style config with `HalveLifeRoundedUp` and hard cap `4`.
    #[must_use]
    pub fn shahrazad(starting_life: i32, source_spell_name: impl Into<String>) -> Self {
        Self {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::Shahrazad,
            source_spell_name: source_spell_name.into(),
            draw_penalizes_all: true,
        }
    }
}

/// Per-player CR 727.4 life adjustment emitted when a child subgame unwinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsLifeDelta {
    /// Parent life total before penalty.
    pub before: i32,
    /// Life lost from penalty.
    pub loss: i32,
    /// Parent life total after penalty.
    pub after: i32,
    /// Whether the player dropped to `<= 0` life on unwind.
    pub became_non_positive: bool,
}

/// Metadata stored alongside each isolated Bevy `World` on [`SubgameWorldStack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameFrameMeta {
    /// Recursion depth of this world (`0` = root, `1..=4` = nested subgame).
    pub depth: usize,
    /// Subgame origin archetype (`None` at root).
    pub origin_kind: Option<SubgameOriginKind>,
    /// Label of the game or spell that created this frame.
    pub label: String,
    /// Active penalty configuration for unwinding this frame back to its parent.
    pub penalty: LossPenalty,
    /// Whether draw penalizes all participants.
    pub draw_penalizes_all: bool,
    /// Participants in this subgame.
    pub participants: Vec<PlayerId>,
    /// Object IDs that existed in the suspended parent game (blocked from wish effects).
    pub suspended_parent_objects: BTreeSet<ObjectId>,
}

/// Audit report returned when unwinding a CR 727 child subgame back into its parent world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsSubgameUnwindReport {
    /// Depth that was unwound (`1..=4`).
    pub resolved_depth: usize,
    /// New active depth after unwind (`resolved_depth - 1`).
    pub new_depth: usize,
    /// Spell label of the resolved subgame.
    pub source_spell_name: String,
    /// Penalty applied to non-winners.
    pub penalty: LossPenalty,
    /// Per-player life adjustments applied to the restored parent world.
    pub life_deltas: BTreeMap<PlayerId, EcsLifeDelta>,
    /// Number of child entities discarded with the popped subgame world.
    pub discarded_child_entities: usize,
}

/// Resource storing the stack of isolated Bevy [`World`] instances for CR 727 recursive subgames.
///
/// The active game lives in the outermost [`World`]; when entering a subgame (`depth + 1`),
/// the parent state is parked inside an isolated [`World`] pushed onto `self.0` (so `depth == self.0.len()`),
/// and a fresh child subgame world is initialized cleanly with independent life totals, Commander
/// tax, Commander damage ledger, zones, and stack.
#[derive(Resource, Default)]
pub struct SubgameWorldStack(pub Vec<World>);

impl SubgameWorldStack {
    /// Returns the number of suspended parent worlds (`== current nesting depth`).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` when executing at root depth `0`.
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }
}

/// Sidecar metadata resource tracking frame configs and unwind history alongside [`SubgameWorldStack`].
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameMetaStack {
    /// Frame metadata aligned 1:1 with suspended worlds in [`SubgameWorldStack`].
    pub suspended_meta: Vec<SubgameFrameMeta>,
    /// Unwind reports recorded chronologically.
    pub unwind_history: Vec<EcsSubgameUnwindReport>,
    /// Registered true outside-the-game sideboard pools per player.
    pub sideboard_pools: BTreeMap<PlayerId, BTreeSet<ObjectId>>,
}

/// Enters a nested CR 727 subgame by parking the parent state inside an isolated [`World`]
/// on [`SubgameWorldStack`] and initializing a fresh isolated child game inside `world`.
///
/// Fails closed with [`RulesEcsError::SubgameDepthExceeded`] when `depth >= max_depth` (hard limit `4`).
pub fn enter_ecs_subgame(
    world: &mut World,
    config: EcsSubgameConfig,
) -> Result<usize, RulesEcsError> {
    if config.max_depth > MAX_SUBGAME_DEPTH {
        return Err(RulesEcsError::InvalidSubgameConfig(format!(
            "max_depth {} exceeds hard limit {MAX_SUBGAME_DEPTH}",
            config.max_depth
        )));
    }
    if config.starting_life <= 0 {
        return Err(RulesEcsError::InvalidSubgameConfig(format!(
            "starting_life must be positive, got {}",
            config.starting_life
        )));
    }
    if let LossPenalty::FixedLifeLoss(amt) = config.penalty
        && amt < 0
    {
        return Err(RulesEcsError::InvalidSubgameConfig(format!(
            "fixed life loss must be non-negative, got {amt}"
        )));
    }

    let current_depth = world
        .get_resource::<SubgameWorldStack>()
        .map_or(0, SubgameWorldStack::depth);
    if current_depth >= config.max_depth {
        return Err(RulesEcsError::SubgameDepthExceeded {
            current_depth,
            max_depth: config.max_depth,
        });
    }

    // Collect active participants, commanders, libraries, and all existing objects from parent.
    let mut participants = Vec::new();
    let mut player_entity_to_id: BTreeMap<Entity, PlayerId> = BTreeMap::new();
    let mut player_life_snapshot: BTreeMap<
        PlayerId,
        (u8, String, i32, u32, CommanderDamageLedger),
    > = BTreeMap::new();
    {
        let mut q = world.query::<(
            Entity,
            &PlayerSeat,
            &LifeTotal,
            &PoisonCounters,
            &CommanderDamageLedger,
        )>();
        for (entity, seat, life, poison, ledger) in q.iter(world) {
            let _ = player_entity_to_id.insert(entity, seat.player_id);
            participants.push(seat.player_id);
            let _ = player_life_snapshot.insert(
                seat.player_id,
                (
                    seat.seat,
                    seat.display_name.clone(),
                    life.0,
                    poison.0,
                    ledger.clone(),
                ),
            );
        }
    }
    participants.sort();

    if participants.len() < 2 {
        return Err(RulesEcsError::InsufficientPlayers(participants.len()));
    }

    let mut zone_lookup: BTreeMap<Entity, (ZoneKind, Option<PlayerId>)> = BTreeMap::new();
    {
        let mut q = world.query::<(Entity, &ZoneEntity)>();
        for (entity, z) in q.iter(world) {
            let owner_pid = z.owner.and_then(|o| player_entity_to_id.get(&o).copied());
            let _ = zone_lookup.insert(entity, (z.kind, owner_pid));
        }
    }

    let mut parent_objects = BTreeSet::new();
    let mut child_commanders: BTreeMap<PlayerId, Vec<(ObjectId, PrintedCharacteristics)>> =
        BTreeMap::new();
    let mut child_libraries: BTreeMap<PlayerId, Vec<(ObjectId, PrintedCharacteristics, u32)>> =
        BTreeMap::new();
    let mut parent_objects_archive = Vec::new();

    {
        let mut q = world.query_filtered::<(
            Entity,
            Option<&ExternalObjectId>,
            &PrintedCharacteristics,
            &Owner,
            &Controller,
            &InZone,
            Option<&ZoneOrder>,
            Option<&CommanderOf>,
            Option<&CommanderTax>,
            Option<&TokenStackCount>,
        ), With<MtgObjectEntity>>();
        for (
            entity,
            ext_id,
            printed,
            owner,
            controller,
            in_zone,
            order,
            commander_of,
            tax,
            stack_count,
        ) in q.iter(world)
        {
            let owner_pid = player_entity_to_id
                .get(&owner.0)
                .copied()
                .unwrap_or(PlayerId(0));
            let controller_pid = player_entity_to_id
                .get(&controller.0)
                .copied()
                .unwrap_or(owner_pid);
            let (zkind, zowner) = zone_lookup
                .get(&in_zone.0)
                .copied()
                .unwrap_or((ZoneKind::Exile, None));
            let oid = ext_id.map_or(ObjectId(entity.to_bits()), |e| e.0);
            let _ = parent_objects.insert(oid);

            if let Some(cmd_of) = commander_of {
                let cmd_owner = player_entity_to_id
                    .get(&cmd_of.0)
                    .copied()
                    .unwrap_or(owner_pid);
                child_commanders
                    .entry(cmd_owner)
                    .or_default()
                    .push((oid, printed.clone()));
            } else if zkind == ZoneKind::Library {
                child_libraries.entry(owner_pid).or_default().push((
                    oid,
                    printed.clone(),
                    order.map_or(0, |o| o.0),
                ));
            }

            parent_objects_archive.push((
                oid,
                printed.clone(),
                owner_pid,
                controller_pid,
                zkind,
                zowner,
                order.map_or(0, |o| o.0),
                commander_of.is_some(),
                tax.map_or(0, |t| t.0),
                stack_count.map_or(1, |c| c.0),
            ));
        }
    }

    // Build an isolated suspended parent World carrying exact parent state.
    let mut suspended_world = World::new();
    let mut susp_players: BTreeMap<PlayerId, Entity> = BTreeMap::new();
    for (&pid, (seat_idx, name, life, poison, ledger)) in &player_life_snapshot {
        let pe = suspended_world
            .spawn((
                PlayerSeat::new(*seat_idx, pid, name.clone()),
                LifeTotal(*life),
                PoisonCounters(*poison),
                ledger.clone(),
                ManaPoolComponent::default(),
            ))
            .id();
        let _ = susp_players.insert(pid, pe);
    }
    let mut susp_zones: BTreeMap<(ZoneKind, Option<PlayerId>), Entity> = BTreeMap::new();
    for &(zkind, zowner) in zone_lookup.values() {
        let owner_ent = zowner.and_then(|pid| susp_players.get(&pid).copied());
        let ze = suspended_world
            .spawn(ZoneEntity {
                kind: zkind,
                owner: owner_ent,
            })
            .id();
        let _ = susp_zones.insert((zkind, zowner), ze);
    }
    for (oid, printed, owner_pid, controller_pid, zkind, zowner, zord, is_cmd, tax, count) in
        parent_objects_archive
    {
        let owner_ent = susp_players[&owner_pid];
        let ctrl_ent = susp_players[&controller_pid];
        let zone_ent = susp_zones[&(zkind, zowner)];
        let eff = printed.to_effective_baseline(controller_pid);
        let mut e = suspended_world.spawn((
            MtgObjectEntity,
            ExternalObjectId(oid),
            printed,
            eff,
            Owner(owner_ent),
            Controller(ctrl_ent),
            InZone(zone_ent),
            ZoneOrder(zord),
            TokenStackCount(count),
        ));
        if is_cmd {
            let _ = e.insert((CommanderOf(owner_ent), CommanderTax(tax)));
        }
    }
    if let Some(turn) = world.get_resource::<TurnOrderResource>() {
        suspended_world.insert_resource(turn.clone());
    }
    if let Some(prio) = world.get_resource::<PriorityState>() {
        suspended_world.insert_resource(prio.clone());
    }

    // Clear active world's MTG objects, players, and zones to initialize the isolated child subgame.
    let to_despawn: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<MtgObjectEntity>, With<PlayerSeat>, With<ZoneEntity>)>>()
        .iter(world)
        .collect();
    for e in to_despawn {
        let _ = world.despawn(e);
    }

    // Spawn fresh child players (starting life, 0 poison, empty commander damage ledger).
    let mut child_players: BTreeMap<PlayerId, Entity> = BTreeMap::new();
    let mut child_zones: BTreeMap<(ZoneKind, Option<PlayerId>), Entity> = BTreeMap::new();
    let bf = world
        .spawn(ZoneEntity {
            kind: ZoneKind::Battlefield,
            owner: None,
        })
        .id();
    let stack = world
        .spawn(ZoneEntity {
            kind: ZoneKind::Stack,
            owner: None,
        })
        .id();
    let _ = child_zones.insert((ZoneKind::Battlefield, None), bf);
    let _ = child_zones.insert((ZoneKind::Stack, None), stack);

    for &pid in &participants {
        let (seat_idx, name, _, _, _) = &player_life_snapshot[&pid];
        let pe = world
            .spawn((
                PlayerSeat::new(*seat_idx, pid, name.clone()),
                LifeTotal(config.starting_life),
                PoisonCounters(0),
                CommanderDamageLedger::default(),
                ManaPoolComponent::default(),
            ))
            .id();
        let _ = child_players.insert(pid, pe);
        for zk in [
            ZoneKind::Library,
            ZoneKind::Hand,
            ZoneKind::Graveyard,
            ZoneKind::Exile,
            ZoneKind::Command,
        ] {
            let ze = world
                .spawn(ZoneEntity {
                    kind: zk,
                    owner: Some(pe),
                })
                .id();
            let _ = child_zones.insert((zk, Some(pid)), ze);
        }
    }

    // Spawn fresh isolated commander & library copies inside child world (tax reset to 0).
    let mut alloc = world
        .get_resource::<IdentityAllocator>()
        .cloned()
        .unwrap_or_default();
    for (pid, cmds) in child_commanders {
        let pe = child_players[&pid];
        let cmd_zone = child_zones[&(ZoneKind::Command, Some(pid))];
        for (idx, (oid, printed)) in cmds.into_iter().enumerate() {
            let id = alloc.alloc_identity();
            let ts = alloc.alloc_timestamp();
            let eff = printed.to_effective_baseline(pid);
            let _ = world.spawn((
                MtgObjectEntity,
                id,
                ts,
                ExternalObjectId(oid),
                printed,
                eff,
                Owner(pe),
                Controller(pe),
                InZone(cmd_zone),
                ZoneOrder(u32::try_from(idx).unwrap_or(u32::MAX)),
                CommanderOf(pe),
                CommanderTax(0),
            ));
        }
    }
    for (pid, mut libs) in child_libraries {
        libs.sort_by_key(|item| item.2);
        let pe = child_players[&pid];
        let lib_zone = child_zones[&(ZoneKind::Library, Some(pid))];
        for (idx, (oid, printed, _)) in libs.into_iter().enumerate() {
            let id = alloc.alloc_identity();
            let ts = alloc.alloc_timestamp();
            let eff = printed.to_effective_baseline(pid);
            let _ = world.spawn((
                MtgObjectEntity,
                id,
                ts,
                ExternalObjectId(oid),
                printed,
                eff,
                Owner(pe),
                Controller(pe),
                InZone(lib_zone),
                ZoneOrder(u32::try_from(idx).unwrap_or(u32::MAX)),
            ));
        }
    }
    world.insert_resource(alloc);

    if let Ok(turn_order) = ef_mtg_rules::TurnOrder::new(participants.clone()) {
        world.insert_resource(TurnOrderResource::new(turn_order, TurnStep::PrecombatMain));
    }
    let mut prio = PriorityState::new();
    if let Some(&first) = participants.first() {
        prio.grant_to_active(first);
    }
    world.insert_resource(prio);

    // Push isolated suspended parent World + metadata.
    let new_depth = current_depth + 1;
    world
        .resource_mut::<SubgameWorldStack>()
        .0
        .push(suspended_world);
    world
        .resource_mut::<SubgameMetaStack>()
        .suspended_meta
        .push(SubgameFrameMeta {
            depth: new_depth,
            origin_kind: Some(config.origin_kind),
            label: config.source_spell_name,
            penalty: config.penalty,
            draw_penalizes_all: config.draw_penalizes_all,
            participants,
            suspended_parent_objects: parent_objects,
        });

    Ok(new_depth)
}

/// Checks whether a sideboard wish request violates CR 727.5 / CR 400.11b boundaries.
pub fn check_ecs_wish_boundary(
    world: &World,
    player: PlayerId,
    card: ObjectId,
) -> Result<(), RulesEcsError> {
    if let Some(meta_stack) = world.get_resource::<SubgameMetaStack>() {
        for frame in &meta_stack.suspended_meta {
            if frame.suspended_parent_objects.contains(&card) {
                return Err(RulesEcsError::WishBoundaryViolation {
                    player,
                    card,
                    reason: WishRejectionReason::InSuspendedParentGame,
                });
            }
        }
        let in_pool = meta_stack
            .sideboard_pools
            .get(&player)
            .is_some_and(|pool| pool.contains(&card));
        if !in_pool {
            return Err(RulesEcsError::WishBoundaryViolation {
                player,
                card,
                reason: WishRejectionReason::NotInSideboardPool,
            });
        }
    }
    Ok(())
}

/// Unwinds the active child subgame, restores the suspended parent [`World`], and applies
/// CR 727.4 return penalties (e.g., *Shahrazad* life-halving rounded up) via
/// [`ef_recursive_subgame_engine::compute_life_loss`] and [`apply_life_penalty`].
pub fn unwind_ecs_subgame(
    world: &mut World,
    outcome: SubgameOutcome,
) -> Result<EcsSubgameUnwindReport, RulesEcsError> {
    let Some(mut parent_world) = world
        .get_resource_mut::<SubgameWorldStack>()
        .and_then(|mut s| s.0.pop())
    else {
        return Err(RulesEcsError::NoActiveSubgame);
    };
    let Some(frame_meta) = world
        .get_resource_mut::<SubgameMetaStack>()
        .and_then(|mut m| m.suspended_meta.pop())
    else {
        return Err(RulesEcsError::NoActiveSubgame);
    };

    // Count discarded child entities.
    let child_entities: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<MtgObjectEntity>, With<PlayerSeat>, With<ZoneEntity>)>>()
        .iter(world)
        .collect();
    let discarded_child_entities = child_entities.len();
    for e in child_entities {
        let _ = world.despawn(e);
    }

    // Determine CR 727.4 penalty targets using identical logic to ef-recursive-subgame-engine.
    let penalty_targets = determine_penalty_targets(
        &outcome,
        frame_meta.draw_penalizes_all,
        &frame_meta.participants,
    );

    // Apply penalties to restored parent players & transfer back into active world.
    let mut life_deltas = BTreeMap::new();
    let mut p_map: BTreeMap<Entity, PlayerId> = BTreeMap::new();
    let mut parent_player_rows = Vec::new();
    {
        let mut q = parent_world.query::<(
            Entity,
            &PlayerSeat,
            &LifeTotal,
            &PoisonCounters,
            &CommanderDamageLedger,
        )>();
        for (entity, seat, life, poison, ledger) in q.iter(&parent_world) {
            let pid = seat.player_id;
            let _ = p_map.insert(entity, pid);
            let mut next_life = life.0;
            if penalty_targets.contains(&pid) {
                let loss = compute_life_loss(life.0, frame_meta.penalty);
                let after = apply_life_penalty(life.0, frame_meta.penalty);
                next_life = after;
                let _ = life_deltas.insert(
                    pid,
                    EcsLifeDelta {
                        before: life.0,
                        loss,
                        after,
                        became_non_positive: life.0 > 0 && after <= 0,
                    },
                );
            }
            parent_player_rows.push((seat.clone(), next_life, poison.0, ledger.clone()));
        }
    }

    let mut parent_zones_info = Vec::new();
    let mut z_map: BTreeMap<Entity, (ZoneKind, Option<PlayerId>)> = BTreeMap::new();
    {
        let mut q = parent_world.query::<(Entity, &ZoneEntity)>();
        for (entity, z) in q.iter(&parent_world) {
            let owner_pid = z.owner.and_then(|o| p_map.get(&o).copied());
            let _ = z_map.insert(entity, (z.kind, owner_pid));
            parent_zones_info.push((z.kind, owner_pid));
        }
    }

    let mut parent_objects = Vec::new();
    {
        let mut q = parent_world.query_filtered::<(
            Entity,
            Option<&ExternalObjectId>,
            &PrintedCharacteristics,
            &Owner,
            &Controller,
            &InZone,
            Option<&ZoneOrder>,
            Option<&CommanderOf>,
            Option<&CommanderTax>,
            Option<&TokenStackCount>,
        ), With<MtgObjectEntity>>();
        for (ent, ext, printed, owner, controller, in_zone, zord, cmd_of, tax, stack_count) in
            q.iter(&parent_world)
        {
            let owner_pid = p_map.get(&owner.0).copied().unwrap_or(PlayerId(0));
            let ctrl_pid = p_map.get(&controller.0).copied().unwrap_or(owner_pid);
            let (zk, zo) = z_map
                .get(&in_zone.0)
                .copied()
                .unwrap_or((ZoneKind::Exile, None));
            let oid = ext.map_or(ObjectId(ent.to_bits()), |e| e.0);
            parent_objects.push((
                oid,
                printed.clone(),
                owner_pid,
                ctrl_pid,
                zk,
                zo,
                zord.map_or(0, |o| o.0),
                cmd_of.is_some(),
                tax.map_or(0, |t| t.0),
                stack_count.map_or(1, |c| c.0),
            ));
        }
    }

    let mut restored_players: BTreeMap<PlayerId, Entity> = BTreeMap::new();
    for (seat, life, poison, ledger) in parent_player_rows {
        let pid = seat.player_id;
        let pe = world
            .spawn((
                seat,
                LifeTotal(life),
                PoisonCounters(poison),
                ledger,
                ManaPoolComponent::default(),
            ))
            .id();
        let _ = restored_players.insert(pid, pe);
    }

    let mut restored_zones: BTreeMap<(ZoneKind, Option<PlayerId>), Entity> = BTreeMap::new();
    for (zk, zo) in parent_zones_info {
        let owner_ent = zo.and_then(|pid| restored_players.get(&pid).copied());
        let ze = world
            .spawn(ZoneEntity {
                kind: zk,
                owner: owner_ent,
            })
            .id();
        let _ = restored_zones.insert((zk, zo), ze);
    }

    let mut alloc = world
        .get_resource::<IdentityAllocator>()
        .cloned()
        .unwrap_or_default();
    for (oid, printed, owner_pid, ctrl_pid, zk, zo, zord, is_cmd, tax, count) in parent_objects {
        let owner_ent = restored_players[&owner_pid];
        let ctrl_ent = restored_players[&ctrl_pid];
        let zone_ent = restored_zones[&(zk, zo)];
        let id = alloc.alloc_identity();
        let ts = alloc.alloc_timestamp();
        let eff = printed.to_effective_baseline(ctrl_pid);
        let mut e = world.spawn((
            MtgObjectEntity,
            id,
            ts,
            ExternalObjectId(oid),
            printed,
            eff,
            Owner(owner_ent),
            Controller(ctrl_ent),
            InZone(zone_ent),
            ZoneOrder(zord),
            TokenStackCount(count),
        ));
        if is_cmd {
            let _ = e.insert((CommanderOf(owner_ent), CommanderTax(tax)));
        }
    }
    world.insert_resource(alloc);

    if let Some(turn) = parent_world.remove_resource::<TurnOrderResource>() {
        world.insert_resource(turn);
    }
    if let Some(prio) = parent_world.remove_resource::<PriorityState>() {
        world.insert_resource(prio);
    }

    let new_depth = world
        .get_resource::<SubgameWorldStack>()
        .map_or(0, SubgameWorldStack::depth);
    let report = EcsSubgameUnwindReport {
        resolved_depth: frame_meta.depth,
        new_depth,
        source_spell_name: frame_meta.label,
        penalty: frame_meta.penalty,
        life_deltas,
        discarded_child_entities,
    };
    world
        .resource_mut::<SubgameMetaStack>()
        .unwind_history
        .push(report.clone());

    Ok(report)
}

fn determine_penalty_targets(
    outcome: &SubgameOutcome,
    draw_penalizes_all: bool,
    participants: &[PlayerId],
) -> BTreeSet<PlayerId> {
    let mut targets = BTreeSet::new();
    match outcome {
        SubgameOutcome::Winner { winner, losers } => {
            for pid in losers {
                if pid != winner {
                    let _ = targets.insert(PlayerId(pid.0));
                }
            }
        }
        SubgameOutcome::Draw {
            participants: drawn,
        } => {
            if draw_penalizes_all {
                for pid in drawn {
                    let _ = targets.insert(PlayerId(pid.0));
                }
                if targets.is_empty() {
                    for &pid in participants {
                        let _ = targets.insert(pid);
                    }
                }
            }
        }
        SubgameOutcome::Concession {
            conceded,
            survivors,
        } => {
            let s: BTreeSet<u32> = survivors.iter().map(|p| p.0).collect();
            for pid in conceded {
                if !s.contains(&pid.0) {
                    let _ = targets.insert(PlayerId(pid.0));
                }
            }
        }
        SubgameOutcome::Partition { winners, losers } => {
            let w: BTreeSet<u32> = winners.iter().map(|p| p.0).collect();
            for pid in losers {
                if !w.contains(&pid.0) {
                    let _ = targets.insert(PlayerId(pid.0));
                }
            }
        }
    }
    targets
}
