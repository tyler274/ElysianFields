#![forbid(unsafe_code)]
//! Authoritative ECS entities, components, and identity allocators for MTG & Commander rules.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_layer_dependency_solver::{
    ColorSet, ContinuousEffect as SolverContinuousEffect, CounterKind as SolverCounterKind,
    EffectGroupId, EffectId, EffectOperation, Layer as SolverLayer, ObjectFilter,
    Zone as SolverZone,
};
use ef_mtg_rules::{
    Color, DfcFaceSpec, DfcState, LossReason, ManaCost, ManaPool, ObjectId, PlaneswalkerState,
    PlayerId, SagaState, ZoneKind,
};
use serde::{Deserialize, Serialize};

/// Monotonic CR 400.7 object-identity allocator resource.
///
/// Every time an object moves between zones, it receives a strictly fresh [`ObjectIdentity`]
/// so references to the old object become invalid per CR 400.7.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityAllocator {
    next_object_identity: u64,
    next_timestamp: u64,
    next_effect_id: u64,
}

impl Default for IdentityAllocator {
    fn default() -> Self {
        Self {
            next_object_identity: 1,
            next_timestamp: 1,
            next_effect_id: 1,
        }
    }
}

impl IdentityAllocator {
    /// Creates an allocator starting at explicit monotonic counters.
    #[must_use]
    pub const fn starting_at(next_object_identity: u64, next_timestamp: u64) -> Self {
        Self {
            next_object_identity,
            next_timestamp,
            next_effect_id: 1,
        }
    }

    /// Allocates a strictly fresh [`ObjectIdentity`].
    pub fn alloc_identity(&mut self) -> ObjectIdentity {
        let id = self.next_object_identity;
        self.next_object_identity = self.next_object_identity.saturating_add(1);
        ObjectIdentity(id)
    }

    /// Ensures future allocated identities exceed `min_id`.
    pub fn reserve_at_least(&mut self, min_id: u64) {
        if self.next_object_identity <= min_id {
            self.next_object_identity = min_id.saturating_add(1);
        }
    }

    /// Allocates a strictly monotonic CR 613.7 [`Timestamp`].
    pub fn alloc_timestamp(&mut self) -> Timestamp {
        let ts = self.next_timestamp;
        self.next_timestamp = self.next_timestamp.saturating_add(1);
        Timestamp(ts)
    }

    /// Allocates a unique continuous effect ID.
    pub fn alloc_effect_id(&mut self) -> EffectId {
        let id = self.next_effect_id;
        self.next_effect_id = self.next_effect_id.saturating_add(1);
        id
    }
}

// ============================================================================
// Entity Archetype Markers
// ============================================================================

/// Marker and seat metadata for a player entity.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSeat {
    /// Zero-based seat index (`0..4` for standard Commander).
    pub seat: u8,
    /// Stable rules-engine player identifier.
    pub player_id: PlayerId,
    /// Optional human-readable player label.
    pub display_name: String,
    /// Number of land drops already used this turn (CR 305.2).
    pub land_drops_used: u32,
    /// Maximum land drops allowed this turn.
    pub land_drops_per_turn: u32,
    /// Library draw failure flag awaiting CR 704.5b SBA check.
    pub empty_library_draw_failed: bool,
}

impl PlayerSeat {
    /// Creates a new player seat with default 1 land drop per turn.
    #[must_use]
    pub fn new(seat: u8, player_id: PlayerId, display_name: impl Into<String>) -> Self {
        Self {
            seat,
            player_id,
            display_name: display_name.into(),
            land_drops_used: 0,
            land_drops_per_turn: 1,
            empty_library_draw_failed: false,
        }
    }
}

/// Marker identifying a game zone entity (CR 400.1).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZoneEntity {
    /// Which MTG zone this entity represents.
    pub kind: ZoneKind,
    /// Owning [`PlayerSeat`] entity, or `None` for shared zones (`Battlefield`, `Stack`).
    pub owner: Option<Entity>,
}

/// Number of identical unattached tokens represented by this object entity (defaults to `1`).
///
/// Enables O(distinct buckets) massive token swarm scaling (`ef-gpu-ecs-swarms` `[G81.6]`).
#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TokenStackCount(pub u64);

impl Default for TokenStackCount {
    fn default() -> Self {
        Self(1)
    }
}

/// Marker identifying an MTG card, token, or spell object entity.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[require(TokenStackCount)]
pub struct MtgObjectEntity;

/// Marker identifying a token object (CR 111.1, CR 704.5d).
///
/// Tokens outside the battlefield cease to exist during `StateBasedActionsLoop`
/// via [`ef_mtg_rules::GameState::check_token_cease_to_exist_sbas`] and
/// [`ef_mtg_rules::GameState::apply_token_cease_to_exist_sbas`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TokenEntity;

/// Marker identifying a standalone continuous-effect entity evaluated in Layer 1a-7e/10/11.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContinuousEffectEntity;

/// Marker identifying a pending triggered ability entity awaiting APNAP flush (CR 603.3).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingTriggerEntity;

// ============================================================================
// Core Identity & Temporal Components
// ============================================================================

/// Unique CR 400.7 object identity. Reassigned fresh on every zone transition.
#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ObjectIdentity(pub u64);

/// Monotonic CR 613.7 timestamp used for deterministic layer ordering and tie-breaking.
#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Timestamp(pub u64);

/// Stable card-definition/external object key preserved for parity lookups and art lookup.
#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ExternalObjectId(pub ObjectId);

// ============================================================================
// Printed & Effective Characteristics (CR 200-213, CR 613)
// ============================================================================

/// Immutable printed characteristics of an object prior to CR 613 continuous effects.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PrintedCharacteristics {
    /// Card display name.
    pub name: String,
    /// Printed mana value (converted mana cost).
    pub mana_value: i32,
    /// Optional structured mana cost for casting validation (CR 601.2f).
    pub mana_cost: Option<ManaCost>,
    /// Supertypes (`"Basic"`, `"Legendary"`, `"Snow"`, etc.).
    pub supertypes: BTreeSet<String>,
    /// Card types (`"Land"`, `"Creature"`, `"Artifact"`, `"Enchantment"`, `"Instant"`, `"Sorcery"`).
    pub card_types: BTreeSet<String>,
    /// Subtypes (`"Mountain"`, `"Swamp"`, `"Aura"`, `"Equipment"`, `"Human"`, etc.).
    pub subtypes: BTreeSet<String>,
    /// Colors of this object.
    pub colors: ColorSet,
    /// Printed keywords and static ability tags (e.g., `"flying"`, `"haste"`, `"static:urborg"`).
    pub abilities: BTreeSet<String>,
    /// Replaceable text slots (Layer 3 / CR 612).
    pub text_words: BTreeMap<String, String>,
    /// Printed base power (for creatures / vehicles).
    pub power: i32,
    /// Printed base toughness (for creatures / vehicles).
    pub toughness: i32,
    /// Mana colors producible if tapped as a mana source.
    pub mana_production: Vec<Color>,
    /// Optional status tags (e.g., `"face_down"`).
    pub status_tags: BTreeSet<String>,
}

impl PrintedCharacteristics {
    /// Convenience constructor for a creature permanent.
    #[must_use]
    pub fn creature(name: impl Into<String>, mv: i32, power: i32, toughness: i32) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Creature".to_owned());
        Self {
            name: name.into(),
            mana_value: mv,
            card_types,
            power,
            toughness,
            ..Default::default()
        }
    }

    /// Convenience constructor for a land permanent.
    #[must_use]
    pub fn land(
        name: impl Into<String>,
        basic: bool,
        subtype: Option<&str>,
        produces: Vec<Color>,
    ) -> Self {
        let mut supertypes = BTreeSet::new();
        if basic {
            let _ = supertypes.insert("Basic".to_owned());
        }
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Land".to_owned());
        let mut subtypes = BTreeSet::new();
        let mut abilities = BTreeSet::new();
        if let Some(sub) = subtype {
            let _ = subtypes.insert(sub.to_owned());
            match sub {
                "Plains" => {
                    let _ = abilities.insert("tap_add_w".to_owned());
                }
                "Island" => {
                    let _ = abilities.insert("tap_add_u".to_owned());
                }
                "Swamp" => {
                    let _ = abilities.insert("tap_add_b".to_owned());
                }
                "Mountain" => {
                    let _ = abilities.insert("tap_add_r".to_owned());
                }
                "Forest" => {
                    let _ = abilities.insert("tap_add_g".to_owned());
                }
                _ => {}
            }
        }
        Self {
            name: name.into(),
            mana_value: 0,
            supertypes,
            card_types,
            subtypes,
            abilities,
            mana_production: produces,
            ..Default::default()
        }
    }

    /// Convenience constructor for an enchantment permanent.
    #[must_use]
    pub fn enchantment(name: impl Into<String>, mv: i32, abilities: &[&str]) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Enchantment".to_owned());
        Self {
            name: name.into(),
            mana_value: mv,
            card_types,
            abilities: abilities.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }
    }

    /// Convenience constructor for an artifact permanent.
    #[must_use]
    pub fn artifact(name: impl Into<String>, mv: i32) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Artifact".to_owned());
        Self {
            name: name.into(),
            mana_value: mv,
            card_types,
            ..Default::default()
        }
    }

    /// Convenience constructor for an instant spell.
    #[must_use]
    pub fn instant(name: impl Into<String>, mana_cost: ManaCost) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Instant".to_owned());
        Self {
            name: name.into(),
            mana_value: i32::try_from(mana_cost.mana_value()).unwrap_or(i32::MAX),
            mana_cost: Some(mana_cost),
            card_types,
            ..Default::default()
        }
    }

    /// Convenience constructor for a sorcery spell.
    #[must_use]
    pub fn sorcery(name: impl Into<String>, mana_cost: ManaCost) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Sorcery".to_owned());
        Self {
            name: name.into(),
            mana_value: i32::try_from(mana_cost.mana_value()).unwrap_or(i32::MAX),
            mana_cost: Some(mana_cost),
            card_types,
            ..Default::default()
        }
    }

    /// Convenience constructor for a legendary planeswalker permanent (CR 306).
    #[must_use]
    pub fn planeswalker(name: impl Into<String>, mv: i32) -> Self {
        let mut supertypes = BTreeSet::new();
        let _ = supertypes.insert("Legendary".to_owned());
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Planeswalker".to_owned());
        Self {
            name: name.into(),
            mana_value: mv,
            supertypes,
            card_types,
            ..Default::default()
        }
    }

    /// Convenience constructor for a Saga enchantment permanent (CR 714).
    #[must_use]
    pub fn saga(name: impl Into<String>, mv: i32) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Enchantment".to_owned());
        let mut subtypes = BTreeSet::new();
        let _ = subtypes.insert("Saga".to_owned());
        Self {
            name: name.into(),
            mana_value: mv,
            card_types,
            subtypes,
            ..Default::default()
        }
    }

    /// Marks this object as `Legendary`.
    #[must_use]
    pub fn legendary(mut self) -> Self {
        let _ = self.supertypes.insert("Legendary".to_owned());
        self
    }

    /// Adds a subtype (e.g., `"Aura"`, `"Equipment"`, `"Wizard"`).
    #[must_use]
    pub fn with_subtype(mut self, subtype: impl Into<String>) -> Self {
        let _ = self.subtypes.insert(subtype.into());
        self
    }

    /// Adds an ability or keyword tag.
    #[must_use]
    pub fn with_ability(mut self, ability: impl Into<String>) -> Self {
        let _ = self.abilities.insert(ability.into());
        self
    }

    /// Attaches a structured casting [`ManaCost`] and updates `mana_value`.
    #[must_use]
    pub fn with_mana_cost(mut self, cost: ManaCost) -> Self {
        self.mana_value = i32::try_from(cost.mana_value()).unwrap_or(i32::MAX);
        self.mana_cost = Some(cost);
        self
    }

    /// Sets the object's color set.
    #[must_use]
    pub fn with_colors(mut self, colors: ColorSet) -> Self {
        self.colors = colors;
        self
    }

    /// Returns `true` if this object has instant speed (`Instant` or `flash`).
    #[must_use]
    pub fn is_instant_speed(&self) -> bool {
        self.card_types.contains("Instant") || self.abilities.contains("flash")
    }

    /// Returns `true` if printed card types include `"Land"`.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.card_types.contains("Land")
    }

    /// Formats printed colors as a canonical WUBRG ASCII code (`"C"` when colorless).
    #[must_use]
    pub fn color_identity_code(&self) -> String {
        use ef_layer_dependency_solver::Color as SolverColor;

        let mut code = String::with_capacity(5);
        for (color, ch) in [
            (SolverColor::White, 'W'),
            (SolverColor::Blue, 'U'),
            (SolverColor::Black, 'B'),
            (SolverColor::Red, 'R'),
            (SolverColor::Green, 'G'),
        ] {
            if self.colors.contains(color) {
                code.push(ch);
            }
        }
        if code.is_empty() {
            code.push('C');
        }
        code
    }

    /// Formats supertypes, card types, and subtypes into a pure-ASCII typeline string.
    #[must_use]
    pub fn formatted_typeline(&self) -> String {
        let mut left = Vec::with_capacity(self.supertypes.len() + self.card_types.len());
        for s in &self.supertypes {
            left.push(s.as_str());
        }
        for t in &self.card_types {
            left.push(t.as_str());
        }
        let mut out = left.join(" ");
        if !self.subtypes.is_empty() {
            if !out.is_empty() {
                out.push_str(" - ");
            }
            let right: Vec<&str> = self.subtypes.iter().map(String::as_str).collect();
            out.push_str(&right.join(" "));
        }
        out
    }

    /// Initializes matching [`EffectiveCharacteristics`] prior to layer evaluation.
    #[must_use]
    pub fn to_effective_baseline(&self, controller: PlayerId) -> EffectiveCharacteristics {
        EffectiveCharacteristics {
            name: self.name.clone(),
            controller,
            mana_value: self.mana_value,
            supertypes: self.supertypes.clone(),
            card_types: self.card_types.clone(),
            subtypes: self.subtypes.clone(),
            colors: self.colors.clone(),
            abilities: self.abilities.clone(),
            cant_have_abilities: BTreeSet::new(),
            power: self.power,
            toughness: self.toughness,
            status_tags: self.status_tags.clone(),
        }
    }
}

/// Layer-evaluated effective characteristics written by `EvaluateLayers`.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveCharacteristics {
    /// Effective name after Layer 1.
    pub name: String,
    /// Effective controller player ID after Layer 2.
    pub controller: PlayerId,
    /// Effective mana value.
    pub mana_value: i32,
    /// Effective supertypes after Layer 4.
    pub supertypes: BTreeSet<String>,
    /// Effective card types after Layer 4.
    pub card_types: BTreeSet<String>,
    /// Effective subtypes after Layer 4.
    pub subtypes: BTreeSet<String>,
    /// Effective colors after Layer 5.
    pub colors: ColorSet,
    /// Effective abilities after Layer 6.
    pub abilities: BTreeSet<String>,
    /// Abilities explicitly forbidden by "can't have" effects (CR 613.1f).
    pub cant_have_abilities: BTreeSet<String>,
    /// Effective power after Layers 7a-7e.
    pub power: i32,
    /// Effective toughness after Layers 7a-7e.
    pub toughness: i32,
    /// Status tags (e.g., `"face_down"`, `"has_lost_printed_abilities"`).
    pub status_tags: BTreeSet<String>,
}

impl Default for EffectiveCharacteristics {
    fn default() -> Self {
        Self {
            name: String::new(),
            controller: PlayerId(0),
            mana_value: 0,
            supertypes: BTreeSet::new(),
            card_types: BTreeSet::new(),
            subtypes: BTreeSet::new(),
            colors: ColorSet::colorless(),
            abilities: BTreeSet::new(),
            cant_have_abilities: BTreeSet::new(),
            power: 0,
            toughness: 0,
            status_tags: BTreeSet::new(),
        }
    }
}

impl EffectiveCharacteristics {
    /// Returns `true` if effective card types contain `"Creature"`.
    #[must_use]
    pub fn is_creature(&self) -> bool {
        self.card_types.contains("Creature")
    }

    /// Returns `true` if effective card types contain `"Land"`.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.card_types.contains("Land")
    }

    /// Returns `true` if effective supertypes contain `"Legendary"`.
    #[must_use]
    pub fn is_legendary(&self) -> bool {
        self.supertypes.contains("Legendary")
    }

    /// Returns `true` if effective subtypes contain `"Aura"`.
    #[must_use]
    pub fn is_aura(&self) -> bool {
        self.subtypes.contains("Aura")
    }

    /// Returns `true` if effective subtypes contain `"Equipment"`.
    #[must_use]
    pub fn is_equipment(&self) -> bool {
        self.subtypes.contains("Equipment")
    }

    /// Returns `true` if effective abilities include `ability`.
    #[must_use]
    pub fn has_ability(&self, ability: &str) -> bool {
        self.abilities.contains(ability)
    }

    /// Returns `true` if effective subtypes include `subtype`.
    #[must_use]
    pub fn has_subtype(&self, subtype: &str) -> bool {
        self.subtypes.contains(subtype)
    }
}

// ============================================================================
// Ownership, Control, Zone, and Permanent Status Components
// ============================================================================

/// Owning [`PlayerSeat`] entity (CR 108.3).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Owner(pub Entity);

/// Controlling [`PlayerSeat`] entity (CR 108.4).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Controller(pub Entity);

/// Current [`ZoneEntity`] containing this object.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InZone(pub Entity);

/// Deterministic position inside the containing zone (`0` = bottom, highest = top).
#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
pub struct ZoneOrder(pub u32);

/// Marker component indicating a permanent is tapped (CR 110.5).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tapped;

/// Marker component indicating a creature has summoning sickness (CR 302.6).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SummoningSick;

/// Marker component indicating a face-down object (CR 708).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FaceDown;

/// Counter map stored on a permanent (CR 122).
#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counters {
    /// Counts keyed by solver [`SolverCounterKind`].
    pub counts: BTreeMap<SolverCounterKind, u32>,
    /// Additional named counters (e.g., `"loyalty"`, `"charge"`, `"lore"`, `"stun"`).
    pub named: BTreeMap<String, u32>,
}

impl Counters {
    /// Adds `amount` of a solver-tracked counter (`+1/+1`, `-1/-1`, or keyword counter).
    pub fn add(&mut self, kind: SolverCounterKind, amount: u32) {
        let entry = self.counts.entry(kind).or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Returns count for `kind`.
    #[must_use]
    pub fn get(&self, kind: &SolverCounterKind) -> u32 {
        self.counts.get(kind).copied().unwrap_or(0)
    }

    /// Adds `amount` of a named counter (e.g., `"loyalty"`).
    pub fn add_named(&mut self, name: impl Into<String>, amount: u32) {
        let entry = self.named.entry(name.into()).or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Annihilates matching `+1/+1` and `-1/-1` counter pairs (CR 704.5q). Returns pairs removed.
    pub fn annihilate_stat_counters(&mut self) -> u32 {
        let plus = self.get(&SolverCounterKind::PlusOnePlusOne);
        let minus = self.get(&SolverCounterKind::MinusOneMinusOne);
        let pairs = plus.min(minus);
        if pairs > 0 {
            let new_plus = plus - pairs;
            let new_minus = minus - pairs;
            if new_plus == 0 {
                let _ = self.counts.remove(&SolverCounterKind::PlusOnePlusOne);
            } else {
                let _ = self
                    .counts
                    .insert(SolverCounterKind::PlusOnePlusOne, new_plus);
            }
            if new_minus == 0 {
                let _ = self.counts.remove(&SolverCounterKind::MinusOneMinusOne);
            } else {
                let _ = self
                    .counts
                    .insert(SolverCounterKind::MinusOneMinusOne, new_minus);
            }
        }
        pairs
    }
}

/// Non-combat and combat damage marked on a creature this turn (CR 120.3e, CR 704.5g).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageMarked(pub u32);

/// Attachment link pointing from an Aura or Equipment to the permanent/player it is attached to.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AttachedTo(pub Entity);

/// Marks a card/permanent as a commander belonging to the referenced [`PlayerSeat`] entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommanderOf(pub Entity);

/// Number of times this commander was cast from the command zone (CR 903.8).
///
/// Additional generic mana tax equals `casts * 2`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTax(pub u32);

impl CommanderTax {
    /// Additional generic mana required for the next cast from the command zone.
    #[must_use]
    pub const fn generic_mana_tax(self) -> u32 {
        self.0.saturating_mul(ef_mtg_rules::COMMANDER_TAX_PER_CAST)
    }
}

/// Per-player ledger tracking cumulative combat damage dealt by each commander (CR 903.10a).
#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageLedger {
    /// Cumulative commander combat damage keyed by commander [`ObjectId`] (stable across zone changes).
    pub by_commander: BTreeMap<ObjectId, u32>,
}

impl CommanderDamageLedger {
    /// Adds `amount` combat damage from `commander_id` and returns `(new_total, is_lethal)`.
    pub fn record(&mut self, commander_id: ObjectId, amount: u32) -> (u32, bool) {
        let entry = self.by_commander.entry(commander_id).or_insert(0);
        *entry = entry.saturating_add(amount);
        let total = *entry;
        (total, total >= ef_mtg_rules::LETHAL_COMMANDER_DAMAGE)
    }

    /// Returns the total combat damage taken from `commander_id`.
    #[must_use]
    pub fn damage_from(&self, commander_id: ObjectId) -> u32 {
        self.by_commander.get(&commander_id).copied().unwrap_or(0)
    }

    /// Returns the first commander that has dealt `>= 21` combat damage.
    #[must_use]
    pub fn lethal_source(&self) -> Option<(ObjectId, u32)> {
        self.by_commander
            .iter()
            .find(|&(_, &dmg)| dmg >= ef_mtg_rules::LETHAL_COMMANDER_DAMAGE)
            .map(|(&id, &dmg)| (id, dmg))
    }
}

/// Mana pool component attached to each [`PlayerSeat`] entity (CR 106.4, CR 500.4).
#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaPoolComponent(pub ManaPool);

/// Player life total component (CR 103.3, CR 903.7).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeTotal(pub i32);

/// Player poison counter total (CR 704.5c: 10+ loses the game).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoisonCounters(pub u32);

/// Planeswalker loyalty runtime state component (CR 306, CR 704.5i).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerComponent(pub PlaneswalkerState);

/// Saga chapter progression runtime state component (CR 714, CR 704.5s).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaComponent(pub SagaState);

/// Transforming double-faced card state component (CR 712).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfcComponent(pub DfcState);

/// Converts a [`DfcFaceSpec`] into [`PrintedCharacteristics`] for ECS spawning.
#[must_use]
pub fn dfc_face_to_printed(
    spec: &DfcFaceSpec,
    mana_cost: Option<ManaCost>,
    colors: ColorSet,
) -> PrintedCharacteristics {
    PrintedCharacteristics {
        name: spec.name.clone(),
        mana_value: spec.mana_value,
        mana_cost,
        supertypes: spec.supertypes.clone(),
        card_types: spec.card_types.clone(),
        subtypes: spec.subtypes.clone(),
        colors,
        abilities: spec.abilities.clone(),
        text_words: BTreeMap::new(),
        power: spec.power,
        toughness: spec.toughness,
        mana_production: Vec::new(),
        status_tags: BTreeSet::new(),
    }
}

/// Updates an existing [`PrintedCharacteristics`] to reflect a newly active [`DfcFaceSpec`]
/// while keeping the front face's mana value per CR 712.8e.
pub fn apply_dfc_face_to_printed(
    printed: &mut PrintedCharacteristics,
    new_face: &DfcFaceSpec,
    front_mana_value: i32,
) {
    printed.name.clone_from(&new_face.name);
    printed.mana_value = front_mana_value;
    printed.supertypes.clone_from(&new_face.supertypes);
    printed.card_types.clone_from(&new_face.card_types);
    printed.subtypes.clone_from(&new_face.subtypes);
    printed.abilities.clone_from(&new_face.abilities);
    printed.power = new_face.power;
    printed.toughness = new_face.toughness;
}

/// Marker attached to a [`PlayerSeat`] once eliminated by SBA or concession.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eliminated {
    /// Rules-backed reason this player lost.
    pub reason: LossReason,
}

// ============================================================================
// Continuous Effect & Trigger Entity Components
// ============================================================================

/// Data component attached to a [`ContinuousEffectEntity`] describing a CR 613 effect.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ContinuousEffectData {
    /// Unique continuous effect ID.
    pub effect_id: EffectId,
    /// Shared CR 613.6 multi-layer group ID.
    pub group_id: EffectGroupId,
    /// Human-readable label.
    pub label: String,
    /// Source permanent entity in this ECS world.
    pub source_entity: Entity,
    /// Optional zone the source must remain in for the effect to exist.
    pub required_source_zone: Option<SolverZone>,
    /// Optional static ability tag the source must retain before group lock-in.
    pub requires_source_ability: Option<String>,
    /// Layer or sublayer in which this effect applies.
    pub layer: SolverLayer,
    /// Whether this effect originates from a CDA (CR 604.3 / CR 613.3).
    pub is_cda: bool,
    /// Object filter evaluated against solver `GameObject`s.
    pub filter: ObjectFilter,
    /// Concrete transformation operation.
    pub operation: EffectOperation,
}

impl ContinuousEffectData {
    /// Converts this ECS continuous effect into an [`ef_layer_dependency_solver::ContinuousEffect`].
    #[must_use]
    pub fn to_solver_effect(&self, source_id: u64, timestamp: u64) -> SolverContinuousEffect {
        SolverContinuousEffect {
            effect_id: self.effect_id,
            group_id: self.group_id,
            label: self.label.clone(),
            source_id,
            required_source_zone: self.required_source_zone,
            requires_source_ability: self.requires_source_ability.clone(),
            layer: self.layer,
            is_cda: self.is_cda,
            timestamp,
            filter: self.filter.clone(),
            operation: self.operation.clone(),
        }
    }
}

/// Data component attached to a [`PendingTriggerEntity`] waiting for APNAP flush (CR 603.3).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct PendingTriggerData {
    /// Source object entity that triggered.
    pub source: Entity,
    /// Controlling player seat entity.
    pub controller: Entity,
    /// Controlling player ID for APNAP sorting.
    pub controller_id: PlayerId,
    /// Trigger label placed onto the stack.
    pub label: String,
    /// Monotonic sequence number for same-controller deterministic ordering.
    pub sequence: u64,
}

/// Data component for items currently residing on the shared LIFO `Stack` zone.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct StackEntryData {
    /// Kind of stack item (`Spell`, `ActivatedAbility`, `TriggeredAbility`).
    pub kind: StackKind,
    /// Source permanent or spell entity.
    pub source: Entity,
    /// Controller player seat ID.
    pub controller_id: PlayerId,
    /// Display label.
    pub label: String,
    /// Target descriptors (players or objects).
    pub targets: Vec<RulesTarget>,
    /// Whether this spell was cast from the command zone (CR 903.8).
    pub from_command_zone: bool,
}

/// Classification of stack items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackKind {
    /// A spell cast onto the stack.
    Spell,
    /// An activated ability.
    ActivatedAbility,
    /// A triggered ability.
    TriggeredAbility,
}

/// Typed target reference used inside `RulesAction` and `StackEntryData`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesTarget {
    /// Targets a player seat by stable [`PlayerId`].
    Player(PlayerId),
    /// Targets a permanent/object by stable [`ObjectId`].
    Object(ObjectId),
}

/// Helper converting [`ZoneKind`] to [`SolverZone`] where applicable.
#[must_use]
pub const fn to_solver_zone(kind: ZoneKind) -> Option<SolverZone> {
    match kind {
        ZoneKind::Battlefield => Some(SolverZone::Battlefield),
        ZoneKind::Graveyard => Some(SolverZone::Graveyard),
        ZoneKind::Exile => Some(SolverZone::Exile),
        ZoneKind::Hand => Some(SolverZone::Hand),
        ZoneKind::Library => Some(SolverZone::Library),
        ZoneKind::Stack => Some(SolverZone::Stack),
        ZoneKind::Command => Some(SolverZone::Command),
    }
}
