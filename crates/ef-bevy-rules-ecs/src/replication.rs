#![forbid(unsafe_code)]
//! `bevy_replicon 0.45.11` 3-tier security projection and visibility enforcement.
//!
//! - **Tier 1 (Public, `Replicated`)**: battlefield, stack, graveyard, exile, life totals, turn state.
//! - **Tier 2 (Private, `Replicated` + `#[require(SeatVisibilityFilter)]` default deny-all mask `0`)**:
//!   hand cards, face-down identities, scry buffers. Registered strictly via
//!   `replicate_filtered::<T, With<SeatVisibilityFilter>>()`.
//! - **Tier 3 (Server-Only Secrets)**: library decks and hidden RNG seeds. Never registered
//!   for replication and actively audited before `ServerSystems::Send`.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_replicon_commander_sync::SeatVisibilityFilter;
use serde::{Deserialize, Serialize};

use crate::components::{
    CommanderTax, Controller, DamageMarked, EffectiveCharacteristics, ExternalObjectId, FaceDown,
    InZone, LifeTotal, MtgObjectEntity, ObjectIdentity, Owner, PlayerSeat, PoisonCounters,
    PrintedCharacteristics, StackEntryData, Tapped, ZoneEntity, ZoneOrder,
};
use crate::error::RulesEcsError;
use crate::swarm::{
    REPLICATED_TOKEN_BUCKET_BYTES, ReplicatedTokenBucket, SwarmRulesStats, TokenSwarmRegistry,
};
use crate::turn::{PriorityState, TurnOrderResource, TurnStep};

// ============================================================================
// Tier 1 - Public (`Replicated`, visible to all seats + spectators)
// ============================================================================

/// Tier-1 replicated battlefield permanent visible to every client and spectator.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicBattlefieldComponent {
    /// Current CR 400.7 object identity.
    pub identity: u64,
    /// Stable external object ID.
    pub external_id: ObjectId,
    /// Public card name (redacted to `"Face-Down Permanent"` when face-down).
    pub display_name: String,
    /// Controller player ID.
    pub controller: PlayerId,
    /// Whether tapped.
    pub tapped: bool,
    /// Effective power/toughness if creature.
    pub power_toughness: Option<(i32, i32)>,
    /// Marked damage this turn.
    pub damage_marked: u32,
}

/// Tier-1 replicated stack entry.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicStackComponent {
    /// Stack object identity.
    pub identity: u64,
    /// Controller player ID.
    pub controller: PlayerId,
    /// Public spell/ability label.
    pub label: String,
    /// Stack depth index (`0` = bottom).
    pub stack_index: u32,
}

/// Tier-1 replicated graveyard card.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicGraveyardComponent {
    /// Object identity.
    pub identity: u64,
    /// Owner player ID.
    pub owner: PlayerId,
    /// Card name.
    pub card_name: String,
    /// Order index.
    pub order: u32,
}

/// Tier-1 replicated face-up exile card.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicExileComponent {
    /// Object identity.
    pub identity: u64,
    /// Owner player ID.
    pub owner: PlayerId,
    /// Public card name.
    pub card_name: String,
}

/// Tier-1 replicated player life/poison/tax summary.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicLifeComponent {
    /// Player ID.
    pub player_id: PlayerId,
    /// Zero-based seat index.
    pub seat: u8,
    /// Public life total.
    pub life: i32,
    /// Public poison counter count.
    pub poison: u32,
    /// Primary commander tax count.
    pub commander_tax: u32,
}

/// Tier-1 replicated token swarm bucket encoding an exact fixed 64-byte little-endian payload.
///
/// Under `bevy_replicon`'s postcard serializer, two `[u8; 32]` halves encode as literally
/// 64 contiguous raw bytes with zero length prefix regardless of whether `count` is `1`
/// or `1,000,000,000`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTokenSwarmBucketComponent {
    /// First 32 bytes (`0..32`) of the fixed 64-byte [`ReplicatedTokenBucket`] LE payload.
    pub wire_lo: [u8; 32],
    /// Second 32 bytes (`32..64`) of the fixed 64-byte [`ReplicatedTokenBucket`] LE payload.
    pub wire_hi: [u8; 32],
}

impl PublicTokenSwarmBucketComponent {
    /// Construct from a [`ReplicatedTokenBucket`] DTO.
    #[must_use]
    pub fn from_dto(dto: ReplicatedTokenBucket) -> Self {
        let bytes = dto.to_le_bytes();
        let mut wire_lo = [0_u8; 32];
        let mut wire_hi = [0_u8; 32];
        wire_lo.copy_from_slice(&bytes[0..32]);
        wire_hi.copy_from_slice(&bytes[32..64]);
        Self { wire_lo, wire_hi }
    }

    /// Return the combined 64-byte little-endian payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; REPLICATED_TOKEN_BUCKET_BYTES] {
        let mut out = [0_u8; REPLICATED_TOKEN_BUCKET_BYTES];
        out[0..32].copy_from_slice(&self.wire_lo);
        out[32..64].copy_from_slice(&self.wire_hi);
        out
    }

    /// Decode back into a [`ReplicatedTokenBucket`] DTO.
    #[must_use]
    pub fn to_dto(self) -> ReplicatedTokenBucket {
        ReplicatedTokenBucket::from_le_bytes(self.to_le_bytes())
    }

    /// Exact fixed wire size in bytes (`64`, strictly O(1) independent of token count).
    #[must_use]
    pub const fn wire_byte_len(&self) -> usize {
        REPLICATED_TOKEN_BUCKET_BYTES
    }
}

/// Tier-1 replicated turn step and priority summary.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTurnStateComponent {
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Current step.
    pub step: TurnStep,
    /// Active player ID.
    pub active_player: PlayerId,
    /// Current priority holder, if any.
    pub priority_holder: Option<PlayerId>,
}

// ============================================================================
// Tier 2 - Private (`Replicated` + `SeatVisibilityFilter`, default deny-all)
// ============================================================================

/// Tier-2 private hand card gated strictly by [`SeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateHandComponent {
    /// Object identity.
    pub identity: u64,
    /// Owning player ID.
    pub owner: PlayerId,
    /// Secret card name (must never leak to opponents or spectators).
    pub card_name: String,
}

/// Tier-2 private face-down permanent/exile secret identity gated by [`SeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateFaceDownComponent {
    /// Matching public object identity.
    pub identity: u64,
    /// Owner/controller player ID.
    pub owner: PlayerId,
    /// True hidden card name.
    pub true_card_name: String,
}

/// Tier-2 private scry peek buffer gated strictly by [`SeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateScryComponent {
    /// Scrying player ID.
    pub owner: PlayerId,
    /// Ordered secret card names being inspected.
    pub peeked_cards: Vec<String>,
}

// ============================================================================
// Tier 3 - Server-Only Secrets (NEVER registered with `bevy_replicon`)
// ============================================================================

/// Tier-3 server-only ordered library deck secret. Never replicated.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerLibraryDeckComponent {
    /// Owning player ID.
    pub owner: PlayerId,
    /// Secret bottom-to-top library card names.
    pub card_names: Vec<String>,
}

/// Tier-3 server-only deterministic RNG seed secret. Never replicated.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerRngSeedComponent(pub u64);

/// Marker tagging replication projection entities so they can be refreshed atomically.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RulesReplicationProxy;

/// Shared `bevy_replicon` protocol plugin registering ONLY Tier-1 and filtered Tier-2 components.
///
/// Tier-3 components ([`ServerLibraryDeckComponent`], [`ServerRngSeedComponent`]) are
/// intentionally NEVER registered here.
pub struct RulesReplicationProtocolPlugin;

impl Plugin for RulesReplicationProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Tier 1 - Public (`Replicated`).
        app.replicate::<PublicBattlefieldComponent>()
            .replicate::<PublicStackComponent>()
            .replicate::<PublicGraveyardComponent>()
            .replicate::<PublicExileComponent>()
            .replicate::<PublicLifeComponent>()
            .replicate::<PublicTurnStateComponent>()
            .replicate::<PublicTokenSwarmBucketComponent>();

        // Tier 2 - Private (`Replicated` + required `SeatVisibilityFilter`).
        app.replicate_filtered::<PrivateHandComponent, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateFaceDownComponent, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateScryComponent, With<SeatVisibilityFilter>>();
    }
}

/// Security audit resource recording Tier-2/Tier-3 enforcement checks before `ServerSystems::Send`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct RulesSecurityAuditLog {
    /// Violations caught and remediated (e.g., stripped `Replicated` marker).
    pub violations: Vec<RulesEcsError>,
    /// Number of clean audit sweeps completed.
    pub clean_sweeps: u64,
}

/// Strips `Replicated` from any Tier-3 secret entity before `ServerSystems::Send` and records a violation.
pub fn audit_rules_tier3_isolation(
    mut commands: Commands,
    mut audit: ResMut<RulesSecurityAuditLog>,
    leaked_libs: Query<Entity, (With<ServerLibraryDeckComponent>, With<Replicated>)>,
    leaked_rng: Query<Entity, (With<ServerRngSeedComponent>, With<Replicated>)>,
) {
    let mut found = false;
    for entity in &leaked_libs {
        found = true;
        let _ = commands.entity(entity).remove::<Replicated>();
        audit
            .violations
            .push(RulesEcsError::Tier3IsolationViolation {
                entity_bits: entity.to_bits(),
                component: "ServerLibraryDeckComponent",
            });
    }
    for entity in &leaked_rng {
        found = true;
        let _ = commands.entity(entity).remove::<Replicated>();
        audit
            .violations
            .push(RulesEcsError::Tier3IsolationViolation {
                entity_bits: entity.to_bits(),
                component: "ServerRngSeedComponent",
            });
    }
    if !found {
        audit.clean_sweeps = audit.clean_sweeps.saturating_add(1);
    }
}

/// Ensures every Tier-2 private entity carries `SeatVisibilityFilter` (defaults to deny-all mask `0`).
pub fn audit_rules_tier2_filter_guard(
    mut commands: Commands,
    mut audit: ResMut<RulesSecurityAuditLog>,
    hands: Query<Entity, (With<PrivateHandComponent>, Without<SeatVisibilityFilter>)>,
    facedown: Query<
        Entity,
        (
            With<PrivateFaceDownComponent>,
            Without<SeatVisibilityFilter>,
        ),
    >,
    scry: Query<Entity, (With<PrivateScryComponent>, Without<SeatVisibilityFilter>)>,
) {
    for entity in &hands {
        let _ = commands
            .entity(entity)
            .insert(SeatVisibilityFilter::from_raw_mask(0));
        audit.violations.push(RulesEcsError::Tier2MissingFilter {
            entity_bits: entity.to_bits(),
            component: "PrivateHandComponent",
        });
    }
    for entity in &facedown {
        let _ = commands
            .entity(entity)
            .insert(SeatVisibilityFilter::from_raw_mask(0));
        audit.violations.push(RulesEcsError::Tier2MissingFilter {
            entity_bits: entity.to_bits(),
            component: "PrivateFaceDownComponent",
        });
    }
    for entity in &scry {
        let _ = commands
            .entity(entity)
            .insert(SeatVisibilityFilter::from_raw_mask(0));
        audit.violations.push(RulesEcsError::Tier2MissingFilter {
            entity_bits: entity.to_bits(),
            component: "PrivateScryComponent",
        });
    }
}

/// Projects authoritative rules-engine ECS entities into Tier-1/2/3 replication entities.
pub fn sync_rules_to_replication(world: &mut World) {
    // Remove previous projection proxies so updates remain deterministic and leak-free.
    let old_proxies: Vec<Entity> = world
        .query_filtered::<Entity, With<RulesReplicationProxy>>()
        .iter(world)
        .collect();
    for e in old_proxies {
        let _ = world.despawn(e);
    }

    // Build player entity -> (PlayerId, seat).
    let mut player_lookup = std::collections::BTreeMap::new();
    let mut player_summaries = Vec::new();
    {
        let mut q = world.query::<(Entity, &PlayerSeat, &LifeTotal, &PoisonCounters)>();
        for (ent, seat, life, poison) in q.iter(world) {
            let _ = player_lookup.insert(ent, (seat.player_id, seat.seat));
            player_summaries.push((ent, seat.player_id, seat.seat, life.0, poison.0));
        }
    }

    // Tier 1: Turn state proxy.
    if let (Some(turn), Some(prio)) = (
        world.get_resource::<TurnOrderResource>().cloned(),
        world.get_resource::<PriorityState>().cloned(),
    ) {
        let _ = world.spawn((
            RulesReplicationProxy,
            Replicated,
            PublicTurnStateComponent {
                turn_number: turn.turn_number(),
                step: turn.current_step,
                active_player: turn.active_player(),
                priority_holder: prio.holder,
            },
        ));
    }

    // Tier 1: Player summaries.
    let mut tax_by_owner = std::collections::BTreeMap::new();
    {
        let mut q = world.query::<(&Owner, &CommanderTax)>();
        for (owner, tax) in q.iter(world) {
            let entry = tax_by_owner.entry(owner.0).or_insert(0u32);
            *entry = (*entry).max(tax.0);
        }
    }
    for (ent, player_id, seat, life, poison) in player_summaries {
        let commander_tax = tax_by_owner.get(&ent).copied().unwrap_or(0);
        let _ = world.spawn((
            RulesReplicationProxy,
            Replicated,
            PublicLifeComponent {
                player_id,
                seat,
                life,
                poison,
                commander_tax,
            },
        ));
    }

    // Zone entity -> ZoneKind map.
    let mut zone_kinds = std::collections::BTreeMap::new();
    {
        let mut q = world.query::<(Entity, &ZoneEntity)>();
        for (ent, z) in q.iter(world) {
            let _ = zone_kinds.insert(ent, z.kind);
        }
    }

    // Tier 1 / Tier 2 / Tier 3 projections for objects.
    let mut objects = Vec::new();
    let mut library_cards_by_owner: std::collections::BTreeMap<PlayerId, Vec<(u32, String)>> =
        std::collections::BTreeMap::new();
    {
        let mut q = world.query_filtered::<(
            &ObjectIdentity,
            Option<&ExternalObjectId>,
            &PrintedCharacteristics,
            &EffectiveCharacteristics,
            &Owner,
            &Controller,
            &InZone,
            Option<&ZoneOrder>,
            Option<&Tapped>,
            Option<&DamageMarked>,
            Option<&FaceDown>,
            Option<&StackEntryData>,
        ), With<MtgObjectEntity>>();
        for (
            identity,
            ext,
            printed,
            eff,
            owner,
            controller,
            in_zone,
            zord,
            tapped,
            dmg,
            facedown,
            stack_data,
        ) in q.iter(world)
        {
            let Some(&zkind) = zone_kinds.get(&in_zone.0) else {
                continue;
            };
            let (owner_pid, owner_seat) = player_lookup
                .get(&owner.0)
                .copied()
                .unwrap_or((PlayerId(0), 0));
            let (ctrl_pid, _) = player_lookup
                .get(&controller.0)
                .copied()
                .unwrap_or((owner_pid, owner_seat));
            let ext_id = ext.map_or(ObjectId(identity.0), |e| e.0);
            objects.push((
                zkind,
                identity.0,
                ext_id,
                printed.name.clone(),
                eff.clone(),
                owner_pid,
                owner_seat,
                ctrl_pid,
                zord.map_or(0, |o| o.0),
                tapped.is_some(),
                dmg.map_or(0, |d| d.0),
                facedown.is_some(),
                stack_data.cloned(),
            ));
        }
    }

    for (
        zkind,
        identity,
        external_id,
        printed_name,
        eff,
        owner_pid,
        owner_seat,
        ctrl_pid,
        order,
        tapped,
        damage_marked,
        is_facedown,
        stack_data,
    ) in objects
    {
        match zkind {
            ZoneKind::Battlefield => {
                let display_name = if is_facedown {
                    "Face-Down Permanent".to_owned()
                } else {
                    eff.name.clone()
                };
                let pt = if eff.is_creature() {
                    Some((eff.power, eff.toughness))
                } else {
                    None
                };
                let _ = world.spawn((
                    RulesReplicationProxy,
                    Replicated,
                    PublicBattlefieldComponent {
                        identity,
                        external_id,
                        display_name,
                        controller: ctrl_pid,
                        tapped,
                        power_toughness: pt,
                        damage_marked,
                    },
                ));
                if is_facedown {
                    let seat_id = ef_table_chat_whispers_seat(owner_seat);
                    let _ = world.spawn((
                        RulesReplicationProxy,
                        Replicated,
                        SeatVisibilityFilter::from_raw_mask(1_u8 << seat_id),
                        PrivateFaceDownComponent {
                            identity,
                            owner: owner_pid,
                            true_card_name: printed_name,
                        },
                    ));
                }
            }
            ZoneKind::Stack => {
                let label = stack_data
                    .as_ref()
                    .map_or_else(|| eff.name.clone(), |s| s.label.clone());
                let _ = world.spawn((
                    RulesReplicationProxy,
                    Replicated,
                    PublicStackComponent {
                        identity,
                        controller: ctrl_pid,
                        label,
                        stack_index: order,
                    },
                ));
            }
            ZoneKind::Graveyard => {
                let _ = world.spawn((
                    RulesReplicationProxy,
                    Replicated,
                    PublicGraveyardComponent {
                        identity,
                        owner: owner_pid,
                        card_name: printed_name,
                        order,
                    },
                ));
            }
            ZoneKind::Exile => {
                if is_facedown {
                    let seat_id = ef_table_chat_whispers_seat(owner_seat);
                    let _ = world.spawn((
                        RulesReplicationProxy,
                        Replicated,
                        SeatVisibilityFilter::from_raw_mask(1_u8 << seat_id),
                        PrivateFaceDownComponent {
                            identity,
                            owner: owner_pid,
                            true_card_name: printed_name,
                        },
                    ));
                } else {
                    let _ = world.spawn((
                        RulesReplicationProxy,
                        Replicated,
                        PublicExileComponent {
                            identity,
                            owner: owner_pid,
                            card_name: printed_name,
                        },
                    ));
                }
            }
            ZoneKind::Hand => {
                let seat_id = ef_table_chat_whispers_seat(owner_seat);
                let _ = world.spawn((
                    RulesReplicationProxy,
                    Replicated,
                    SeatVisibilityFilter::from_raw_mask(1_u8 << seat_id),
                    PrivateHandComponent {
                        identity,
                        owner: owner_pid,
                        card_name: printed_name,
                    },
                ));
            }
            ZoneKind::Library => {
                library_cards_by_owner
                    .entry(owner_pid)
                    .or_default()
                    .push((order, printed_name));
            }
            ZoneKind::Command => {}
        }
    }

    // Tier 3: Server-only library secrets (intentionally NO `Replicated`).
    for (owner, mut cards) in library_cards_by_owner {
        cards.sort_by_key(|(ord, _)| *ord);
        let _ = world.spawn((
            RulesReplicationProxy,
            ServerLibraryDeckComponent {
                owner,
                card_names: cards.into_iter().map(|(_, name)| name).collect(),
            },
        ));
    }

    // Tier 1: O(distinct buckets) fixed 64 B token swarm wire DTOs.
    let bucket_dtos: Vec<ReplicatedTokenBucket> = world
        .get_resource::<TokenSwarmRegistry>()
        .map(TokenSwarmRegistry::to_replicated_dtos)
        .unwrap_or_default();
    let total_bucket_wire_bytes = bucket_dtos
        .len()
        .saturating_mul(REPLICATED_TOKEN_BUCKET_BYTES);
    for dto in bucket_dtos {
        let _ = world.spawn((
            RulesReplicationProxy,
            Replicated,
            PublicTokenSwarmBucketComponent::from_dto(dto),
        ));
    }
    if let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>() {
        stats.replicated_wire_bytes = total_bucket_wire_bytes;
    }
}

const fn ef_table_chat_whispers_seat(seat: u8) -> u8 {
    if seat < 4 { seat } else { 0 }
}
