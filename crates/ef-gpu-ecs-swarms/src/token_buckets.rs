#![allow(clippy::module_name_repetitions)]
//! O(distinct buckets) massive token swarm scaling, split-on-divergence copy-on-write,
//! batched APNAP triggers, compact replication DTOs, and logarithmic 3D stack visual summaries.
//!
//! Instead of spawning 1,048,576 individual ECS entities for a Scute Swarm board state,
//! identical unattached tokens matching [`TokenEquivalenceKey`] coalesce into a single
//! [`TokenSwarmBucket`] with `count: u64`. Whenever a subset diverges (attacks, blocks, taps,
//! receives counters/damage, becomes targeted, or gains an attachment), [`TokenSwarmRegistry::split_bucket`]
//! atomically splits `N` into `(N - k)` and `k`, preserving deterministic `(timestamp, object_identity)`
//! ordering and auto-re-coalescing identical attachment-free siblings once transient state clears.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::SwarmError;

/// Exact byte length of one compact binary [`ReplicatedTokenBucket`] wire payload (`<= 96 B`).
pub const REPLICATED_TOKEN_BUCKET_BYTES: usize = 64;

/// Maximum enforced serialized wire size budget per [`ReplicatedTokenBucket`] DTO.
pub const MAX_REPLICATED_TOKEN_BUCKET_BYTES: usize = 96;

/// Default maximum visible card layers in a logarithmic 3D token stack visual summary.
pub const DEFAULT_MAX_STACK_HEIGHT: u32 = 8;

/// Maximum visible card instances reported by [`SwarmVisualBadge::display_instances`] (`1..=5`).
pub const MAX_SWARM_DISPLAY_INSTANCES: u8 = 5;

/// Default bounded GPU instanced proxy budget synced from logical token buckets to `GpuSubEcs`.
pub const DEFAULT_MAX_GPU_TOKEN_PROXIES: u32 = 256;

/// Bitflag indicating the token bucket is currently tapped.
pub const TOKEN_FLAG_TAPPED: u8 = 1 << 0;

/// Bitflag indicating the token bucket currently has summoning sickness.
pub const TOKEN_FLAG_SUMMONING_SICK: u8 = 1 << 1;

/// Bitflag indicating the token bucket has no Aura/Equipment attachments and may coalesce.
pub const TOKEN_FLAG_ATTACHMENT_FREE: u8 = 1 << 2;

/// Bitflag indicating a subset has been explicitly targeted by a spell or ability on the stack.
pub const TOKEN_FLAG_TARGETED: u8 = 1 << 3;

/// Compact `u8` bitfield encoding boolean status flags on [`TokenEquivalenceKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TokenStatusFlags(pub u8);

impl Default for TokenStatusFlags {
    fn default() -> Self {
        Self::new_unattached_sick()
    }
}

impl TokenStatusFlags {
    /// Freshly created unattached token: summoning sick and attachment-free.
    #[must_use]
    pub const fn new_unattached_sick() -> Self {
        Self(TOKEN_FLAG_SUMMONING_SICK | TOKEN_FLAG_ATTACHMENT_FREE)
    }

    /// Untapped, attachment-free token with no summoning sickness.
    #[must_use]
    pub const fn new_ready() -> Self {
        Self(TOKEN_FLAG_ATTACHMENT_FREE)
    }

    /// Construct from explicit raw bitfield.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    /// Raw packed byte representation.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Whether the token is tapped.
    #[must_use]
    pub const fn is_tapped(self) -> bool {
        (self.0 & TOKEN_FLAG_TAPPED) != 0
    }

    /// Whether the token has summoning sickness.
    #[must_use]
    pub const fn is_summoning_sick(self) -> bool {
        (self.0 & TOKEN_FLAG_SUMMONING_SICK) != 0
    }

    /// Whether the token has zero attachments (Aura/Equipment) and is eligible to coalesce.
    #[must_use]
    pub const fn is_attachment_free(self) -> bool {
        (self.0 & TOKEN_FLAG_ATTACHMENT_FREE) != 0
    }

    /// Whether the token is currently flagged as targeted on the stack.
    #[must_use]
    pub const fn is_targeted(self) -> bool {
        (self.0 & TOKEN_FLAG_TARGETED) != 0
    }

    /// Return a copy with `TOKEN_FLAG_TAPPED` set or cleared.
    #[must_use]
    pub const fn with_tapped(self, tapped: bool) -> Self {
        if tapped {
            Self(self.0 | TOKEN_FLAG_TAPPED)
        } else {
            Self(self.0 & !TOKEN_FLAG_TAPPED)
        }
    }

    /// Return a copy with `TOKEN_FLAG_SUMMONING_SICK` set or cleared.
    #[must_use]
    pub const fn with_summoning_sick(self, sick: bool) -> Self {
        if sick {
            Self(self.0 | TOKEN_FLAG_SUMMONING_SICK)
        } else {
            Self(self.0 & !TOKEN_FLAG_SUMMONING_SICK)
        }
    }

    /// Return a copy with `TOKEN_FLAG_ATTACHMENT_FREE` set or cleared.
    #[must_use]
    pub const fn with_attachment_free(self, attachment_free: bool) -> Self {
        if attachment_free {
            Self(self.0 | TOKEN_FLAG_ATTACHMENT_FREE)
        } else {
            Self(self.0 & !TOKEN_FLAG_ATTACHMENT_FREE)
        }
    }

    /// Return a copy with `TOKEN_FLAG_TARGETED` set or cleared.
    #[must_use]
    pub const fn with_targeted(self, targeted: bool) -> Self {
        if targeted {
            Self(self.0 | TOKEN_FLAG_TARGETED)
        } else {
            Self(self.0 & !TOKEN_FLAG_TARGETED)
        }
    }
}

/// Combat assignment role contributing to token bucket equivalence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum CombatRole {
    /// Not declared as an attacker or blocker.
    Idle = 0,
    /// Declared as an attacking creature.
    Attacking = 1,
    /// Declared as a blocking creature.
    Blocking = 2,
}

impl CombatRole {
    /// Encode as a single byte.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Decode from a single byte, defaulting unknown tags to `None`.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Idle),
            1 => Some(Self::Attacking),
            2 => Some(Self::Blocking),
            _ => None,
        }
    }
}

/// Compute a deterministic FNV-1a 64-bit hash representing a token's counter multiset.
/// Returns `0` when all counter counts and `other_hash` are zero.
#[must_use]
pub fn compute_counters_hash(plus_one: i32, minus_one: i32, other_hash: u64) -> u64 {
    if plus_one == 0 && minus_one == 0 && other_hash == 0 {
        return 0;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in plus_one.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    for byte in minus_one.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    for byte in other_hash.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    hash
}

/// Canonical equivalence key determining when unattached tokens coalesce into one bucket.
///
/// Covers `(template_id, controller, owner, tapped, summoning_sick, counters_hash,
/// damage_marked, combat_role, attachment_free)` (with the boolean status bits packed
/// into [`TokenStatusFlags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TokenEquivalenceKey {
    /// Rules/card template identifier (e.g. Scute Swarm Insect or Krenko Goblin token template).
    pub template_id: u64,
    /// Current controlling player seat.
    pub controller: u32,
    /// Original owning player seat.
    pub owner: u32,
    /// Packed `tapped`, `summoning_sick`, `attachment_free`, and `targeted` status bits.
    pub flags: TokenStatusFlags,
    /// Deterministic hash of all counters on this token group (`0` when counter-free).
    pub counters_hash: u64,
    /// Marked combat/noncombat damage since cleanup.
    pub damage_marked: u32,
    /// Current combat role (`Idle`, `Attacking`, or `Blocking`).
    pub combat_role: CombatRole,
}

impl TokenEquivalenceKey {
    /// Construct a fresh unattached, untapped, counter-free, idle token equivalence key.
    #[must_use]
    pub const fn new_token(template_id: u64, controller: u32, owner: u32) -> Self {
        Self {
            template_id,
            controller,
            owner,
            flags: TokenStatusFlags::new_ready(),
            counters_hash: 0,
            damage_marked: 0,
            combat_role: CombatRole::Idle,
        }
    }

    /// Whether tokens with this key are unattached and untargeted so siblings may coalesce.
    #[must_use]
    pub const fn can_coalesce(self) -> bool {
        self.flags.is_attachment_free() && !self.flags.is_targeted()
    }
}

/// Logical bucket representing `count` identical tokens as a single ECS entity/record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::component::Component))]
pub struct TokenSwarmBucket {
    /// Stable monotonic identifier for this logical bucket.
    pub bucket_id: u64,
    /// Equivalence key shared by all `count` tokens inside this bucket.
    pub key: TokenEquivalenceKey,
    /// Logical population represented by this bucket (`>= 1` for live buckets).
    pub count: u64,
    /// Deterministic CR 613.7 creation timestamp of the representative token group.
    pub timestamp: u64,
    /// Deterministic tie-breaker `ObjectIdentity` of the representative token group.
    pub object_identity: u64,
    /// Base printed power of the token template.
    pub base_power: i32,
    /// Base printed toughness of the token template.
    pub base_toughness: i32,
    /// Net non-counter power delta (e.g. anthem or `-1/-1` sweep).
    pub power_delta: i32,
    /// Net non-counter toughness delta (e.g. anthem or `-1/-1` sweep).
    pub toughness_delta: i32,
    /// Count of `+1/+1` counters per token in this bucket.
    pub plus_one_counters: i32,
    /// Count of `-1/-1` counters per token in this bucket.
    pub minus_one_counters: i32,
    /// Optional opaque hash for non-P/T counters (shield, stun, lore, etc.).
    pub other_counters_hash: u64,
}

impl TokenSwarmBucket {
    /// Effective power after applying deltas and `+1/+1` / `-1/-1` counters.
    #[must_use]
    pub const fn effective_power(&self) -> i32 {
        self.base_power
            .saturating_add(self.power_delta)
            .saturating_add(self.plus_one_counters)
            .saturating_sub(self.minus_one_counters)
    }

    /// Effective toughness after applying deltas and `+1/+1` / `-1/-1` counters.
    #[must_use]
    pub const fn effective_toughness(&self) -> i32 {
        self.base_toughness
            .saturating_add(self.toughness_delta)
            .saturating_add(self.plus_one_counters)
            .saturating_sub(self.minus_one_counters)
    }

    /// Returns `true` if CR 704.5f (zero or less toughness) or CR 704.5g (lethal damage) destroys
    /// all tokens in this bucket.
    #[must_use]
    pub const fn fails_sba_toughness_or_damage(&self) -> bool {
        let toughness = self.effective_toughness();
        if toughness <= 0 {
            return true;
        }
        self.key.damage_marked > 0 && self.key.damage_marked >= (toughness as u32)
    }

    /// Recompute `key.counters_hash` from the bucket's stored counter fields.
    pub fn refresh_counters_hash(&mut self) {
        self.key.counters_hash = compute_counters_hash(
            self.plus_one_counters,
            self.minus_one_counters,
            self.other_counters_hash,
        );
    }

    /// Build a compact [`ReplicatedTokenBucket`] wire DTO for this bucket.
    #[must_use]
    pub const fn to_replicated_dto(&self) -> ReplicatedTokenBucket {
        ReplicatedTokenBucket {
            bucket_id: self.bucket_id,
            template_id: self.key.template_id,
            controller: self.key.controller,
            owner: self.key.owner,
            count: self.count,
            counters_hash: self.key.counters_hash,
            damage_marked: self.key.damage_marked,
            power_effective: self.effective_power(),
            toughness_effective: self.effective_toughness(),
            flags: self.key.flags.bits(),
            combat_role: self.key.combat_role.as_u8(),
            reserved: 0,
            timestamp: self.timestamp,
        }
    }

    /// Build a compact [`SwarmVisualBadge`] reflecting this bucket's count and effective CR 613 P/T.
    #[must_use]
    pub fn to_visual_badge(&self) -> SwarmVisualBadge {
        SwarmVisualBadge::from_bucket(self)
    }

    /// Build a single CR 613 layer representative descriptor for this bucket.
    #[must_use]
    pub const fn to_layer_descriptor(&self) -> LayerBucketDescriptor {
        LayerBucketDescriptor {
            bucket_id: self.bucket_id,
            template_id: self.key.template_id,
            controller: self.key.controller,
            timestamp: self.timestamp,
            object_identity: self.object_identity,
            count: self.count,
            effective_power: self.effective_power(),
            effective_toughness: self.effective_toughness(),
            counters_hash: self.key.counters_hash,
            damage_marked: self.key.damage_marked,
            combat_role: self.key.combat_role,
            flags: self.key.flags,
        }
    }
}

/// Atomic state mutation applied during split-on-divergence (`split_bucket`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenMutation {
    /// Declare subset as attacking (and optionally tap it).
    DeclareAttack {
        /// Whether attacking taps the subset (false for vigilance).
        tap: bool,
    },
    /// Declare subset as blocking.
    DeclareBlock,
    /// Set or clear the tapped bit on the subset.
    SetTapped(bool),
    /// Set or clear summoning sickness on the subset.
    SetSummoningSick(bool),
    /// Flag or clear the targeted bit (e.g. a removal spell targets one token).
    SetTargeted(bool),
    /// Mark additional damage onto the subset (saturating).
    AddDamage(u32),
    /// Reset marked damage to zero.
    ClearDamage,
    /// Add `+1/+1` counters (canceling existing `-1/-1` counters under CR 704.5q).
    AddPlusOneCounters(i32),
    /// Add `-1/-1` counters (canceling existing `+1/+1` counters under CR 704.5q).
    AddMinusOneCounters(i32),
    /// Attach an Aura or Equipment, clearing `attachment_free` so the subset stays distinct.
    Attach,
    /// Detach all Auras/Equipment, restoring `attachment_free` so siblings may re-coalesce.
    DetachAll,
    /// Apply a power/toughness modifier delta (e.g. `-1/-1` until end of turn).
    AddPtDelta {
        /// Power delta.
        power: i32,
        /// Toughness delta.
        toughness: i32,
    },
    /// Apply multiple mutations sequentially to the split subset.
    Batch(Vec<Self>),
}

impl TokenMutation {
    /// Apply this mutation directly to a [`TokenSwarmBucket`] in place.
    pub fn apply_to(&self, bucket: &mut TokenSwarmBucket) {
        match self {
            Self::DeclareAttack { tap } => {
                bucket.key.combat_role = CombatRole::Attacking;
                if *tap {
                    bucket.key.flags = bucket.key.flags.with_tapped(true);
                }
            }
            Self::DeclareBlock => {
                bucket.key.combat_role = CombatRole::Blocking;
            }
            Self::SetTapped(tapped) => {
                bucket.key.flags = bucket.key.flags.with_tapped(*tapped);
            }
            Self::SetSummoningSick(sick) => {
                bucket.key.flags = bucket.key.flags.with_summoning_sick(*sick);
            }
            Self::SetTargeted(targeted) => {
                bucket.key.flags = bucket.key.flags.with_targeted(*targeted);
            }
            Self::AddDamage(amount) => {
                bucket.key.damage_marked = bucket.key.damage_marked.saturating_add(*amount);
            }
            Self::ClearDamage => {
                bucket.key.damage_marked = 0;
            }
            Self::AddPlusOneCounters(n) => {
                let raw = bucket.plus_one_counters.saturating_add(*n).max(0);
                let cancel = raw.min(bucket.minus_one_counters);
                bucket.plus_one_counters = raw - cancel;
                bucket.minus_one_counters -= cancel;
                bucket.refresh_counters_hash();
            }
            Self::AddMinusOneCounters(n) => {
                let raw = bucket.minus_one_counters.saturating_add(*n).max(0);
                let cancel = raw.min(bucket.plus_one_counters);
                bucket.minus_one_counters = raw - cancel;
                bucket.plus_one_counters -= cancel;
                bucket.refresh_counters_hash();
            }
            Self::Attach => {
                bucket.key.flags = bucket.key.flags.with_attachment_free(false);
            }
            Self::DetachAll => {
                bucket.key.flags = bucket.key.flags.with_attachment_free(true);
            }
            Self::AddPtDelta { power, toughness } => {
                bucket.power_delta = bucket.power_delta.saturating_add(*power);
                bucket.toughness_delta = bucket.toughness_delta.saturating_add(*toughness);
            }
            Self::Batch(steps) => {
                for step in steps {
                    step.apply_to(bucket);
                }
            }
        }
    }
}

/// Result returned by [`TokenSwarmRegistry::split_bucket`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitBucketResult {
    /// Bucket holding the unmutated `(N - k)` remainder, or `None` when `k == N`.
    pub remainder_bucket_id: Option<u64>,
    /// Bucket holding the mutated `k` tokens (may be an existing sibling if auto-re-coalesced).
    pub target_bucket_id: u64,
    /// `true` when the mutated subset merged into an already-existing identical sibling bucket.
    pub coalesced_into_existing: bool,
    /// Number of logical tokens split and mutated.
    pub split_count: u64,
}

/// Representative descriptor emitted per distinct bucket for O(buckets) CR 613 layer evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerBucketDescriptor {
    /// Source bucket identifier.
    pub bucket_id: u64,
    /// Token template identifier.
    pub template_id: u64,
    /// Controlling player seat.
    pub controller: u32,
    /// Deterministic CR 613.7 creation timestamp.
    pub timestamp: u64,
    /// Deterministic tie-breaker object identity.
    pub object_identity: u64,
    /// Number of identical tokens covered by this layer evaluation.
    pub count: u64,
    /// Current effective power.
    pub effective_power: i32,
    /// Current effective toughness.
    pub effective_toughness: i32,
    /// Hash of counters applied to this group.
    pub counters_hash: u64,
    /// Marked damage per token in this group.
    pub damage_marked: u32,
    /// Combat assignment role.
    pub combat_role: CombatRole,
    /// Packed status bitflags.
    pub flags: TokenStatusFlags,
}

/// Summary returned by an O(distinct buckets) state-based action sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SbaSweepSummary {
    /// Number of distinct buckets destroyed in this SBA pass.
    pub buckets_destroyed: usize,
    /// Total logical tokens destroyed across those buckets.
    pub tokens_destroyed: u64,
    /// Remaining live distinct buckets after cleanup.
    pub surviving_buckets: usize,
    /// Remaining live logical tokens after cleanup.
    pub surviving_tokens: u64,
}

/// Authoritative registry managing coalesced [`TokenSwarmBucket`] entries in O(distinct buckets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::resource::Resource))]
pub struct TokenSwarmRegistry {
    max_tokens_per_bucket: Option<u64>,
    next_bucket_id: u64,
    next_timestamp: u64,
    next_object_identity: u64,
    buckets: BTreeMap<u64, TokenSwarmBucket>,
}

impl Default for TokenSwarmRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenSwarmRegistry {
    /// Create an empty registry with no Rule-0 per-bucket token cap (bounded by checked `u64`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            max_tokens_per_bucket: None,
            next_bucket_id: 1,
            next_timestamp: 1,
            next_object_identity: 1,
            buckets: BTreeMap::new(),
        }
    }

    /// Create an empty registry enforcing an optional Rule-0 maximum tokens per bucket.
    #[must_use]
    pub const fn with_max_tokens_per_bucket(max_tokens_per_bucket: u64) -> Self {
        Self {
            max_tokens_per_bucket: Some(max_tokens_per_bucket),
            next_bucket_id: 1,
            next_timestamp: 1,
            next_object_identity: 1,
            buckets: BTreeMap::new(),
        }
    }

    /// Configured Rule-0 cap per bucket, if any.
    #[must_use]
    pub const fn max_tokens_per_bucket(&self) -> Option<u64> {
        self.max_tokens_per_bucket
    }

    /// Number of distinct live buckets.
    #[must_use]
    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }

    /// Total logical token population across all live buckets (saturating sum).
    #[must_use]
    pub fn total_token_count(&self) -> u64 {
        self.buckets
            .values()
            .fold(0_u64, |acc, b| acc.saturating_add(b.count))
    }

    /// Immutable access to a bucket by ID.
    #[must_use]
    pub fn get(&self, bucket_id: u64) -> Option<&TokenSwarmBucket> {
        self.buckets.get(&bucket_id)
    }

    /// Iterate over all live buckets in deterministic `bucket_id` order.
    pub fn iter(&self) -> impl Iterator<Item = &TokenSwarmBucket> {
        self.buckets.values()
    }

    /// Returns all live buckets sorted deterministically by `(timestamp, object_identity)`.
    #[must_use]
    pub fn buckets_in_timestamp_order(&self) -> Vec<&TokenSwarmBucket> {
        let mut ordered: Vec<&TokenSwarmBucket> = self.buckets.values().collect();
        ordered.sort_by_key(|b| (b.timestamp, b.object_identity, b.bucket_id));
        ordered
    }

    /// Spawn `count` tokens matching `key` with `(base_power, base_toughness)`.
    /// If an eligible unattached sibling with identical key and stats exists, coalesces into it.
    pub fn spawn_or_coalesce(
        &mut self,
        key: TokenEquivalenceKey,
        count: u64,
        base_power: i32,
        base_toughness: i32,
    ) -> Result<u64, SwarmError> {
        if count == 0 {
            return Err(SwarmError::InvalidSplitCount {
                detail: "spawn count must be greater than zero",
            });
        }
        if let Some(cap) = self.max_tokens_per_bucket
            && count > cap
        {
            return Err(SwarmError::BucketCapExceeded {
                bucket_id: 0,
                attempted: count,
                cap,
            });
        }

        if key.can_coalesce()
            && let Some((&existing_id, existing)) = self.buckets.iter_mut().find(|(_, b)| {
                b.key == key
                    && b.key.can_coalesce()
                    && b.base_power == base_power
                    && b.base_toughness == base_toughness
                    && b.power_delta == 0
                    && b.toughness_delta == 0
            })
        {
            let next_count =
                existing
                    .count
                    .checked_add(count)
                    .ok_or(SwarmError::ArithmeticOverflow {
                        context: "token bucket count coalescing add",
                    })?;
            if let Some(cap) = self.max_tokens_per_bucket
                && next_count > cap
            {
                return Err(SwarmError::BucketCapExceeded {
                    bucket_id: existing_id,
                    attempted: next_count,
                    cap,
                });
            }
            existing.count = next_count;
            return Ok(existing_id);
        }

        let bucket_id = self.alloc_bucket_id()?;
        let timestamp = self.alloc_timestamp()?;
        let object_identity = self.alloc_object_identity()?;
        self.buckets.insert(
            bucket_id,
            TokenSwarmBucket {
                bucket_id,
                key,
                count,
                timestamp,
                object_identity,
                base_power,
                base_toughness,
                power_delta: 0,
                toughness_delta: 0,
                plus_one_counters: 0,
                minus_one_counters: 0,
                other_counters_hash: 0,
            },
        );
        Ok(bucket_id)
    }

    /// Double every live bucket matching `(template_id, controller)` (e.g. Scute Swarm landfall)
    /// in O(distinct buckets), returning the total newly created token count.
    pub fn double_matching_buckets(
        &mut self,
        template_id: u64,
        controller: u32,
    ) -> Result<u64, SwarmError> {
        let mut added_total = 0_u64;
        for bucket in self.buckets.values_mut() {
            if bucket.key.template_id == template_id && bucket.key.controller == controller {
                let delta = bucket.count;
                let doubled =
                    bucket
                        .count
                        .checked_add(delta)
                        .ok_or(SwarmError::ArithmeticOverflow {
                            context: "Scute Swarm bucket doubling",
                        })?;
                if let Some(cap) = self.max_tokens_per_bucket
                    && doubled > cap
                {
                    return Err(SwarmError::BucketCapExceeded {
                        bucket_id: bucket.bucket_id,
                        attempted: doubled,
                        cap,
                    });
                }
                bucket.count = doubled;
                added_total =
                    added_total
                        .checked_add(delta)
                        .ok_or(SwarmError::ArithmeticOverflow {
                            context: "doubled token aggregate count",
                        })?;
            }
        }
        Ok(added_total)
    }

    /// Atomically split `split_count` tokens out of `bucket_id`, apply `mutation`, and
    /// auto-re-coalesce if the resulting subset now matches an eligible sibling bucket.
    ///
    /// Preserves deterministic `(timestamp, object_identity)` ordering: the unmutated remainder
    /// keeps the original `(timestamp, object_identity)`, while the newly diverged subset gets
    /// the next monotonic identifiers.
    pub fn split_bucket(
        &mut self,
        bucket_id: u64,
        split_count: u64,
        mutation: TokenMutation,
    ) -> Result<SplitBucketResult, SwarmError> {
        let existing_count = self
            .buckets
            .get(&bucket_id)
            .ok_or(SwarmError::BucketNotFound { bucket_id })?
            .count;

        if split_count == 0 || split_count > existing_count {
            return Err(SwarmError::InvalidSplitCount {
                detail: "split_count must be in 1..=bucket.count",
            });
        }

        let (target_id, remainder_id) = if split_count == existing_count {
            if let Some(bucket) = self.buckets.get_mut(&bucket_id) {
                mutation.apply_to(bucket);
            }
            (bucket_id, None)
        } else {
            let mut diverged = self
                .buckets
                .get(&bucket_id)
                .ok_or(SwarmError::BucketNotFound { bucket_id })?
                .clone();
            if let Some(rem) = self.buckets.get_mut(&bucket_id) {
                rem.count = existing_count - split_count;
            }
            let new_id = self.alloc_bucket_id()?;
            diverged.bucket_id = new_id;
            diverged.count = split_count;
            diverged.timestamp = self.alloc_timestamp()?;
            diverged.object_identity = self.alloc_object_identity()?;
            mutation.apply_to(&mut diverged);
            self.buckets.insert(new_id, diverged);
            (new_id, Some(bucket_id))
        };

        let merged_into = self.try_coalesce_bucket(target_id)?;
        let final_target = merged_into.unwrap_or(target_id);
        Ok(SplitBucketResult {
            remainder_bucket_id: remainder_id,
            target_bucket_id: final_target,
            coalesced_into_existing: merged_into.is_some(),
            split_count,
        })
    }

    /// Apply a uniform power/toughness modifier sweep (e.g. `-1/-1`) across all buckets
    /// (optionally filtered to `Some(controller)`) in O(distinct buckets).
    pub fn apply_global_pt_sweep(
        &mut self,
        controller_filter: Option<u32>,
        d_power: i32,
        d_toughness: i32,
    ) -> usize {
        let mut touched = 0_usize;
        for bucket in self.buckets.values_mut() {
            if controller_filter.is_some_and(|c| bucket.key.controller != c) {
                continue;
            }
            bucket.power_delta = bucket.power_delta.saturating_add(d_power);
            bucket.toughness_delta = bucket.toughness_delta.saturating_add(d_toughness);
            touched += 1;
        }
        touched
    }

    /// Remove a bucket directly by ID (e.g. when its linked ECS entity leaves the battlefield).
    pub fn remove_bucket(&mut self, bucket_id: u64) -> Option<TokenSwarmBucket> {
        self.buckets.remove(&bucket_id)
    }

    /// Update a bucket's non-counter P/T deltas so its effective P/T matches a CR 613 solve.
    pub fn apply_layer_projection(
        &mut self,
        bucket_id: u64,
        effective_power: i32,
        effective_toughness: i32,
    ) -> Result<(), SwarmError> {
        let bucket = self
            .buckets
            .get_mut(&bucket_id)
            .ok_or(SwarmError::BucketNotFound { bucket_id })?;
        let base_plus_counters_p = bucket
            .base_power
            .saturating_add(bucket.plus_one_counters)
            .saturating_sub(bucket.minus_one_counters);
        let base_plus_counters_t = bucket
            .base_toughness
            .saturating_add(bucket.plus_one_counters)
            .saturating_sub(bucket.minus_one_counters);
        bucket.power_delta = effective_power.saturating_sub(base_plus_counters_p);
        bucket.toughness_delta = effective_toughness.saturating_sub(base_plus_counters_t);
        Ok(())
    }

    /// Execute O(distinct buckets) state-based actions destroying any bucket with
    /// `effective_toughness <= 0` or lethal marked damage.
    pub fn run_state_based_actions(&mut self) -> SbaSweepSummary {
        self.run_state_based_actions_with_details().0
    }

    /// Execute O(distinct buckets) state-based actions and return both the aggregate
    /// [`SbaSweepSummary`] and the exact destroyed [`TokenSwarmBucket`] snapshots.
    pub fn run_state_based_actions_with_details(
        &mut self,
    ) -> (SbaSweepSummary, Vec<TokenSwarmBucket>) {
        let mut dead_ids = Vec::new();
        let mut tokens_destroyed = 0_u64;
        for (&id, bucket) in &self.buckets {
            if bucket.fails_sba_toughness_or_damage() {
                dead_ids.push(id);
                tokens_destroyed = tokens_destroyed.saturating_add(bucket.count);
            }
        }
        let mut destroyed = Vec::with_capacity(dead_ids.len());
        for id in &dead_ids {
            if let Some(bucket) = self.buckets.remove(id) {
                destroyed.push(bucket);
            }
        }
        let summary = SbaSweepSummary {
            buckets_destroyed: destroyed.len(),
            tokens_destroyed,
            surviving_buckets: self.buckets.len(),
            surviving_tokens: self.total_token_count(),
        };
        (summary, destroyed)
    }

    /// Clear transient combat roles and marked damage on all buckets, then auto-re-coalesce
    /// identical attachment-free sibling buckets. Returns the number of bucket merges performed.
    pub fn clear_combat_and_damage(&mut self) -> Result<usize, SwarmError> {
        for bucket in self.buckets.values_mut() {
            bucket.key.combat_role = CombatRole::Idle;
            bucket.key.damage_marked = 0;
            bucket.key.flags = bucket.key.flags.with_targeted(false);
        }
        self.coalesce_siblings()
    }

    /// Merge all identical attachment-free, untargeted sibling buckets sharing the same key
    /// and stat modifiers. Preserves the earliest `(timestamp, object_identity)` pair.
    /// Returns the number of absorbed buckets.
    pub fn coalesce_siblings(&mut self) -> Result<usize, SwarmError> {
        let mut ordered_ids: Vec<(u64, u64, u64)> = self
            .buckets
            .values()
            .map(|b| (b.timestamp, b.object_identity, b.bucket_id))
            .collect();
        ordered_ids.sort();

        type MergeKey = (TokenEquivalenceKey, i32, i32, i32, i32, i32, i32, u64);
        let mut canonical: BTreeMap<MergeKey, u64> = BTreeMap::new();
        let mut merges = 0_usize;

        for (_, _, id) in ordered_ids {
            let Some(bucket) = self.buckets.get(&id).cloned() else {
                continue;
            };
            if !bucket.key.can_coalesce() {
                continue;
            }
            let merge_key: MergeKey = (
                bucket.key,
                bucket.base_power,
                bucket.base_toughness,
                bucket.power_delta,
                bucket.toughness_delta,
                bucket.plus_one_counters,
                bucket.minus_one_counters,
                bucket.other_counters_hash,
            );
            if let Some(&keeper_id) = canonical.get(&merge_key) {
                if keeper_id == id {
                    continue;
                }
                let combined = self
                    .buckets
                    .get(&keeper_id)
                    .map_or(0, |k| k.count)
                    .checked_add(bucket.count)
                    .ok_or(SwarmError::ArithmeticOverflow {
                        context: "sibling bucket coalesce overflow",
                    })?;
                if let Some(cap) = self.max_tokens_per_bucket
                    && combined > cap
                {
                    continue;
                }
                if let Some(keeper) = self.buckets.get_mut(&keeper_id) {
                    keeper.count = combined;
                }
                let _ = self.buckets.remove(&id);
                merges += 1;
            } else {
                canonical.insert(merge_key, id);
            }
        }
        Ok(merges)
    }

    /// Return exactly **1 representative descriptor per distinct bucket** sorted
    /// deterministically by `(timestamp, object_identity)` for O(buckets) CR 613 layer evaluation.
    #[must_use]
    pub fn project_buckets_for_layers(&self) -> Vec<LayerBucketDescriptor> {
        self.buckets_in_timestamp_order()
            .into_iter()
            .map(TokenSwarmBucket::to_layer_descriptor)
            .collect()
    }

    /// Emit compact [`ReplicatedTokenBucket`] wire DTOs ordered deterministically by `bucket_id`.
    #[must_use]
    pub fn to_replicated_dtos(&self) -> Vec<ReplicatedTokenBucket> {
        self.buckets
            .values()
            .map(TokenSwarmBucket::to_replicated_dto)
            .collect()
    }

    /// Build Arena-style logarithmic 3D stack visual summaries bounded by `max_gpu_proxies`.
    #[must_use]
    pub fn visual_summary(
        &self,
        max_stack_height: u32,
        max_gpu_proxies: u32,
    ) -> TokenSwarmVisualSummary {
        TokenSwarmVisualSummary::from_buckets(
            self.buckets_in_timestamp_order(),
            max_stack_height,
            max_gpu_proxies,
        )
    }

    fn try_coalesce_bucket(&mut self, target_id: u64) -> Result<Option<u64>, SwarmError> {
        let Some(target) = self.buckets.get(&target_id).cloned() else {
            return Ok(None);
        };
        if !target.key.can_coalesce() {
            return Ok(None);
        }

        let sibling_id = self
            .buckets
            .values()
            .filter(|b| b.bucket_id != target_id && b.key.can_coalesce())
            .filter(|b| {
                b.key == target.key
                    && b.base_power == target.base_power
                    && b.base_toughness == target.base_toughness
                    && b.power_delta == target.power_delta
                    && b.toughness_delta == target.toughness_delta
                    && b.plus_one_counters == target.plus_one_counters
                    && b.minus_one_counters == target.minus_one_counters
                    && b.other_counters_hash == target.other_counters_hash
            })
            .min_by_key(|b| (b.timestamp, b.object_identity, b.bucket_id))
            .map(|b| b.bucket_id);

        let Some(sibling_id) = sibling_id else {
            return Ok(None);
        };
        let sibling_count = self.buckets.get(&sibling_id).map_or(0, |s| s.count);
        let combined =
            sibling_count
                .checked_add(target.count)
                .ok_or(SwarmError::ArithmeticOverflow {
                    context: "split target re-coalesce count",
                })?;
        if let Some(cap) = self.max_tokens_per_bucket
            && combined > cap
        {
            return Ok(None);
        }
        if let Some(sibling) = self.buckets.get_mut(&sibling_id) {
            sibling.count = combined;
        }
        let _ = self.buckets.remove(&target_id);
        Ok(Some(sibling_id))
    }

    fn alloc_bucket_id(&mut self) -> Result<u64, SwarmError> {
        let id = self.next_bucket_id;
        self.next_bucket_id = id.checked_add(1).ok_or(SwarmError::ArithmeticOverflow {
            context: "token bucket ID exhausted",
        })?;
        Ok(id)
    }

    fn alloc_timestamp(&mut self) -> Result<u64, SwarmError> {
        let ts = self.next_timestamp;
        self.next_timestamp = ts.checked_add(1).ok_or(SwarmError::ArithmeticOverflow {
            context: "token bucket timestamp exhausted",
        })?;
        Ok(ts)
    }

    fn alloc_object_identity(&mut self) -> Result<u64, SwarmError> {
        let oid = self.next_object_identity;
        self.next_object_identity = oid.checked_add(1).ok_or(SwarmError::ArithmeticOverflow {
            context: "token bucket object identity exhausted",
        })?;
        Ok(oid)
    }
}

/// Trigger category collapsed inside [`BatchedTriggerQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TriggerKind {
    /// Enters-the-battlefield trigger.
    Etb,
    /// Leaves/dies trigger.
    Dies,
    /// Landfall trigger (e.g. Scute Swarm doubling).
    Landfall,
    /// Declared-attacker trigger.
    Attack,
    /// Upkeep step trigger.
    Upkeep,
    /// Extension trigger identified by rules template code.
    Custom(u32),
}

/// Single batched APNAP stack entry collapsing `trigger_count` identical triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchedTriggerEntry {
    /// Unique batch entry identifier.
    pub trigger_id: u64,
    /// Trigger event category.
    pub kind: TriggerKind,
    /// Source permanent template identifier.
    pub source_template_id: u64,
    /// Controlling player seat.
    pub controller: u32,
    /// APNAP turn order rank (`0` = active player, placed first / resolves last;
    /// higher ranks are non-active players in turn order, resolving earlier LIFO).
    pub apnap_rank: u8,
    /// Deterministic creation timestamp of the batch.
    pub timestamp: u64,
    /// Number of identical trigger instances collapsed into this single entry.
    pub trigger_count: u64,
    /// Optional target/mode discriminator hash.
    pub payload_hash: u64,
}

/// Single peeled trigger instance produced by [`BatchedTriggerQueue::peel_one`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingleTriggerInstance {
    /// Originating batch identifier.
    pub parent_batch_id: u64,
    /// Trigger event category.
    pub kind: TriggerKind,
    /// Source permanent template identifier.
    pub source_template_id: u64,
    /// Controlling player seat.
    pub controller: u32,
    /// APNAP rank of the originating batch.
    pub apnap_rank: u8,
    /// Optional target/mode discriminator hash.
    pub payload_hash: u64,
    /// Remaining identical triggers still inside the originating batch after peeling.
    pub remaining_in_batch: u64,
}

/// APNAP batched trigger queue collapsing `N` identical triggers into 1 entry with O(1) peel-off.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::resource::Resource))]
pub struct BatchedTriggerQueue {
    next_trigger_id: u64,
    next_timestamp: u64,
    entries: Vec<BatchedTriggerEntry>,
}

impl BatchedTriggerQueue {
    /// Construct an empty batched trigger queue.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_trigger_id: 1,
            next_timestamp: 1,
            entries: Vec::new(),
        }
    }

    /// Number of distinct batched entries on the queue/stack.
    #[must_use]
    pub fn batch_count(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when zero pending triggers exist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sum of `trigger_count` across all batched entries.
    #[must_use]
    pub fn total_pending_triggers(&self) -> u64 {
        self.entries
            .iter()
            .fold(0_u64, |acc, e| acc.saturating_add(e.trigger_count))
    }

    /// Immutable slice ordered from bottom of stack (active player, resolves last)
    /// to top of stack (last non-active player in APNAP order, resolves first).
    #[must_use]
    pub fn entries(&self) -> &[BatchedTriggerEntry] {
        &self.entries
    }

    /// Enqueue `trigger_count` identical triggers, collapsing into an existing matching APNAP
    /// batch if present. Maintains canonical APNAP LIFO ordering.
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_batched(
        &mut self,
        kind: TriggerKind,
        source_template_id: u64,
        controller: u32,
        apnap_rank: u8,
        trigger_count: u64,
        payload_hash: u64,
    ) -> Result<u64, SwarmError> {
        if trigger_count == 0 {
            return Err(SwarmError::InvalidSplitCount {
                detail: "batched trigger count must be greater than zero",
            });
        }

        if let Some(existing) = self.entries.iter_mut().find(|e| {
            e.kind == kind
                && e.source_template_id == source_template_id
                && e.controller == controller
                && e.apnap_rank == apnap_rank
                && e.payload_hash == payload_hash
        }) {
            existing.trigger_count = existing.trigger_count.checked_add(trigger_count).ok_or(
                SwarmError::ArithmeticOverflow {
                    context: "batched trigger queue count overflow",
                },
            )?;
            return Ok(existing.trigger_id);
        }

        let trigger_id = self.next_trigger_id;
        self.next_trigger_id = trigger_id
            .checked_add(1)
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "trigger batch ID exhausted",
            })?;
        let timestamp = self.next_timestamp;
        self.next_timestamp = timestamp
            .checked_add(1)
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "trigger batch timestamp exhausted",
            })?;

        self.entries.push(BatchedTriggerEntry {
            trigger_id,
            kind,
            source_template_id,
            controller,
            apnap_rank,
            timestamp,
            trigger_count,
            payload_hash,
        });
        self.sort_apnap();
        Ok(trigger_id)
    }

    /// Sort entries so index `0` is bottom of stack (`apnap_rank = 0`, active player) and the
    /// last index is top of stack (highest `apnap_rank`, resolves first LIFO).
    pub fn sort_apnap(&mut self) {
        self.entries
            .sort_by_key(|e| (e.apnap_rank, e.timestamp, e.trigger_id));
    }

    /// Peel exactly **1** trigger instance off the top of the APNAP stack (used when a player
    /// responds or interrupts mid-batch). Drops the batch when `trigger_count` reaches `0`.
    pub fn peel_one(&mut self) -> Option<SingleTriggerInstance> {
        while let Some(last) = self.entries.last_mut() {
            if last.trigger_count == 0 {
                let _ = self.entries.pop();
                continue;
            }
            last.trigger_count -= 1;
            let instance = SingleTriggerInstance {
                parent_batch_id: last.trigger_id,
                kind: last.kind,
                source_template_id: last.source_template_id,
                controller: last.controller,
                apnap_rank: last.apnap_rank,
                payload_hash: last.payload_hash,
                remaining_in_batch: last.trigger_count,
            };
            if last.trigger_count == 0 {
                let _ = self.entries.pop();
            }
            return Some(instance);
        }
        None
    }

    /// Pop an entire uncontested top-of-stack batch in O(1).
    pub fn resolve_top_batch(&mut self) -> Option<BatchedTriggerEntry> {
        self.entries.pop()
    }
}

/// Compact O(1) `bevy_replicon` wire DTO representing a single [`TokenSwarmBucket`].
///
/// Exact fixed binary wire size is [`REPLICATED_TOKEN_BUCKET_BYTES`] (`64` bytes, strictly
/// `<= 96` bytes regardless of whether `count` is `10` or `1,000,000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::component::Component))]
pub struct ReplicatedTokenBucket {
    /// Stable logical bucket ID.
    pub bucket_id: u64,
    /// Token card template ID.
    pub template_id: u64,
    /// Controlling player seat.
    pub controller: u32,
    /// Owning player seat.
    pub owner: u32,
    /// Logical token count (`u64` - constant wire size for any population).
    pub count: u64,
    /// Deterministic counter bag hash.
    pub counters_hash: u64,
    /// Marked damage per token in the bucket.
    pub damage_marked: u32,
    /// Effective power per token.
    pub power_effective: i32,
    /// Effective toughness per token.
    pub toughness_effective: i32,
    /// Packed [`TokenStatusFlags`] byte.
    pub flags: u8,
    /// Encoded [`CombatRole`] byte.
    pub combat_role: u8,
    /// Explicit alignment padding (`0`).
    pub reserved: u16,
    /// Deterministic CR 613.7 creation timestamp.
    pub timestamp: u64,
}

impl ReplicatedTokenBucket {
    /// Encode to an exact fixed 64-byte deterministic little-endian wire payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; REPLICATED_TOKEN_BUCKET_BYTES] {
        let mut out = [0_u8; REPLICATED_TOKEN_BUCKET_BYTES];
        out[0..8].copy_from_slice(&self.bucket_id.to_le_bytes());
        out[8..16].copy_from_slice(&self.template_id.to_le_bytes());
        out[16..20].copy_from_slice(&self.controller.to_le_bytes());
        out[20..24].copy_from_slice(&self.owner.to_le_bytes());
        out[24..32].copy_from_slice(&self.count.to_le_bytes());
        out[32..40].copy_from_slice(&self.counters_hash.to_le_bytes());
        out[40..44].copy_from_slice(&self.damage_marked.to_le_bytes());
        out[44..48].copy_from_slice(&self.power_effective.to_le_bytes());
        out[48..52].copy_from_slice(&self.toughness_effective.to_le_bytes());
        out[52] = self.flags;
        out[53] = self.combat_role;
        out[54..56].copy_from_slice(&self.reserved.to_le_bytes());
        out[56..64].copy_from_slice(&self.timestamp.to_le_bytes());
        out
    }

    /// Decode from a fixed 64-byte deterministic little-endian wire payload.
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; REPLICATED_TOKEN_BUCKET_BYTES]) -> Self {
        let read_u64 = |o: usize| -> u64 {
            u64::from_le_bytes([
                bytes[o],
                bytes[o + 1],
                bytes[o + 2],
                bytes[o + 3],
                bytes[o + 4],
                bytes[o + 5],
                bytes[o + 6],
                bytes[o + 7],
            ])
        };
        let read_u32 = |o: usize| -> u32 {
            u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        let read_i32 = |o: usize| -> i32 {
            i32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        Self {
            bucket_id: read_u64(0),
            template_id: read_u64(8),
            controller: read_u32(16),
            owner: read_u32(20),
            count: read_u64(24),
            counters_hash: read_u64(32),
            damage_marked: read_u32(40),
            power_effective: read_i32(44),
            toughness_effective: read_i32(48),
            flags: bytes[52],
            combat_role: bytes[53],
            reserved: u16::from_le_bytes([bytes[54], bytes[55]]),
            timestamp: read_u64(56),
        }
    }

    /// Return the serialized wire size in bytes (`64`, independent of `count`).
    #[must_use]
    pub const fn wire_byte_len(&self) -> usize {
        REPLICATED_TOKEN_BUCKET_BYTES
    }
}

/// Arena-style logarithmic 3D stack thickness: `min(max_height, 1 + floor(log2(count)))`.
/// Returns `0` when `count == 0` or `max_height == 0`.
#[must_use]
pub const fn logarithmic_stack_height(count: u64, max_height: u32) -> u32 {
    if count == 0 || max_height == 0 {
        return 0;
    }
    let floor_log2 = 63 - count.leading_zeros();
    let raw = floor_log2 + 1;
    if raw < max_height { raw } else { max_height }
}

/// Format a human-readable compact badge count using integer-only math (`x12`, `x1.2K`, `x1.0M`).
#[must_use]
pub fn format_token_badge(count: u64) -> String {
    const MUL: char = '\u{00d7}';
    if count < 1_000 {
        format!("{MUL}{count}")
    } else if count < 1_000_000 {
        let whole = count / 1_000;
        let tenths = (count % 1_000) / 100;
        format!("{MUL}{whole}.{tenths}K")
    } else if count < 1_000_000_000 {
        let whole = count / 1_000_000;
        let tenths = (count % 1_000_000) / 100_000;
        format!("{MUL}{whole}.{tenths}M")
    } else {
        let whole = count / 1_000_000_000;
        let tenths = (count % 1_000_000_000) / 100_000_000;
        format!("{MUL}{whole}.{tenths}B")
    }
}

/// Clamped visual tabletop stack instance count in `1..=5` for [`SwarmVisualBadge`].
#[must_use]
pub const fn display_instances_for_count(count: u64) -> u8 {
    let raw = logarithmic_stack_height(count, MAX_SWARM_DISPLAY_INSTANCES as u32);
    if raw < 1 {
        1
    } else if raw > MAX_SWARM_DISPLAY_INSTANCES as u32 {
        MAX_SWARM_DISPLAY_INSTANCES
    } else {
        raw as u8
    }
}

/// Format a pure-ASCII compact badge count using integer-only math
/// (e.g. `"x100"`, `"x1.2K"`, `"x10K"`, `"x1.0M"`, `"x1.0B"`).
#[must_use]
pub fn format_token_badge_ascii(count: u64) -> String {
    if count < 1_000 {
        format!("x{count}")
    } else if count < 1_000_000 {
        let whole = count / 1_000;
        let tenths = (count % 1_000) / 100;
        if whole >= 10 || tenths == 0 {
            format!("x{whole}K")
        } else {
            format!("x{whole}.{tenths}K")
        }
    } else if count < 1_000_000_000 {
        let whole = count / 1_000_000;
        let tenths = (count % 1_000_000) / 100_000;
        format!("x{whole}.{tenths}M")
    } else {
        let whole = count / 1_000_000_000;
        let tenths = (count % 1_000_000_000) / 100_000_000;
        format!("x{whole}.{tenths}B")
    }
}

/// Compact tabletop badge component emitted for each coalesced token swarm bucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::component::Component))]
pub struct SwarmVisualBadge {
    /// Exact logical token population represented by this bucket.
    pub count: u64,
    /// Number of tabletop stack instances to render, strictly clamped to `1..=5`.
    pub display_instances: u8,
    /// Pure-ASCII compact badge label (e.g. `"x100"`, `"x10K"`, `"x1.0M"`).
    pub formatted_badge: String,
    /// Effective `(power, toughness)` after CR 613 layer projection.
    pub cr_613_stats: (i32, i32),
}

impl SwarmVisualBadge {
    /// Construct a [`SwarmVisualBadge`] from an exact logical count and CR 613 `(power, toughness)`.
    #[must_use]
    pub fn new(count: u64, cr_613_stats: (i32, i32)) -> Self {
        Self {
            count,
            display_instances: display_instances_for_count(count),
            formatted_badge: format_token_badge_ascii(count),
            cr_613_stats,
        }
    }

    /// Construct a [`SwarmVisualBadge`] directly from a [`TokenSwarmBucket`].
    #[must_use]
    pub fn from_bucket(bucket: &TokenSwarmBucket) -> Self {
        Self::new(
            bucket.count,
            (bucket.effective_power(), bucket.effective_toughness()),
        )
    }
}

/// Per-bucket visual stack descriptor for Arena-style 3D tabletop rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BucketVisualEntry {
    /// Source bucket ID.
    pub bucket_id: u64,
    /// Token template ID.
    pub template_id: u64,
    /// Controlling player seat.
    pub controller: u32,
    /// Exact logical token count.
    pub count: u64,
    /// Visible stacked card layer count `min(max_height, 1 + floor(log2(count)))`.
    pub stack_height: u32,
    /// Number of bounded GPU instanced proxy rows allocated to this bucket.
    pub gpu_proxy_instances: u32,
    /// Compact badge label (e.g. `x12`, `x1.2K`, `x1.0M`).
    pub badge: String,
}

/// Aggregate visual summary emitted for rendering and synced with `GpuSubEcs`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::resource::Resource))]
pub struct TokenSwarmVisualSummary {
    /// Sum of logical tokens across all buckets.
    pub total_logical_tokens: u64,
    /// Number of distinct live buckets.
    pub distinct_buckets: usize,
    /// Total GPU instanced proxy rows allocated (always `<= max_gpu_proxies`).
    pub total_gpu_proxies: u32,
    /// Hard upper bound on GPU instanced proxy rows.
    pub max_gpu_proxies: u32,
    /// Maximum visible layers per single stack.
    pub max_stack_height: u32,
    /// Ordered per-bucket visual entries.
    pub entries: Vec<BucketVisualEntry>,
}

impl TokenSwarmVisualSummary {
    /// Compute logarithmic 3D stack descriptors across `buckets`, capping total GPU proxies
    /// to `max_gpu_proxies`.
    #[must_use]
    pub fn from_buckets<'a>(
        buckets: impl IntoIterator<Item = &'a TokenSwarmBucket>,
        max_stack_height: u32,
        max_gpu_proxies: u32,
    ) -> Self {
        let mut remaining_proxies = max_gpu_proxies;
        let mut total_logical_tokens = 0_u64;
        let mut total_gpu_proxies = 0_u32;
        let mut entries = Vec::new();

        for bucket in buckets {
            if bucket.count == 0 {
                continue;
            }
            let stack_height = logarithmic_stack_height(bucket.count, max_stack_height);
            let allocated = stack_height.min(remaining_proxies);
            remaining_proxies = remaining_proxies.saturating_sub(allocated);
            total_gpu_proxies = total_gpu_proxies.saturating_add(allocated);
            total_logical_tokens = total_logical_tokens.saturating_add(bucket.count);

            entries.push(BucketVisualEntry {
                bucket_id: bucket.bucket_id,
                template_id: bucket.key.template_id,
                controller: bucket.key.controller,
                count: bucket.count,
                stack_height,
                gpu_proxy_instances: allocated,
                badge: format_token_badge(bucket.count),
            });
        }

        Self {
            total_logical_tokens,
            distinct_buckets: entries.len(),
            total_gpu_proxies,
            max_gpu_proxies,
            max_stack_height,
            entries,
        }
    }
}
