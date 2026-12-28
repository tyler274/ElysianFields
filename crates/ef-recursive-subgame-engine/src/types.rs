//! Strongly typed domain primitives for CR 727 recursive subgames and per-depth 4p Commander scopes.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::hash::Fnv1a64;

/// Additional generic mana added per previous cast from the command zone (CR 903.8).
pub const COMMANDER_TAX_PER_CAST: u32 = 2;

/// Combat damage threshold from a single commander causing a player loss (CR 903.10a).
pub const LETHAL_COMMANDER_DAMAGE: u32 = 21;

/// Standard Commander starting life total.
pub const COMMANDER_STARTING_LIFE: i32 = 40;

/// Hard nesting depth limit enforced by the recursive subgame stack (`0..=4`).
pub const MAX_SUBGAME_DEPTH: usize = 4;

/// Unique identifier for a player seated in a pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u32);

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "p{}", self.0)
    }
}

/// Unique identifier for a card instance, token, or stack object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ObjectId(pub u64);

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "obj#{}", self.0)
    }
}

/// Stable identifier for a card definition across games and subgames.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CardDefId(pub String);

impl CardDefId {
    /// Creates a new card definition identifier.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the raw identifier string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CardDefId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Unique identifier for a single game or nested subgame instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SubgameId(pub u64);

impl fmt::Display for SubgameId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sg#{}", self.0)
    }
}

/// Kind of effect that spawned a nested subgame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubgameOriginKind {
    /// Classic *Shahrazad*-style recursive subgame halving losers' life rounded up.
    Shahrazad,
    /// *Enter the Dungeon*-style subgame resolving beneath the table.
    EnterTheDungeon,
    /// Tournament / chaos nested mini-game variant.
    ChaosMirror,
    /// Nested wish/tutor subgame stress fixture.
    NestedWish,
}

impl SubgameOriginKind {
    /// Stable integer discriminant for deterministic hashing.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Shahrazad => 1,
            Self::EnterTheDungeon => 2,
            Self::ChaosMirror => 3,
            Self::NestedWish => 4,
        }
    }
}

/// Life-loss penalty applied to non-winning players when a subgame unwinds (CR 727.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LossPenalty {
    /// Player loses half their current life total, rounded up (`(life + 1) / 2` for `life > 0`).
    HalveLifeRoundedUp,
    /// Player loses a fixed non-negative amount of life.
    FixedLifeLoss(i32),
    /// No life penalty is applied on return.
    None,
}

impl LossPenalty {
    /// Feeds this penalty configuration into a deterministic FNV-1a hasher.
    pub fn hash_into(self, hasher: &mut Fnv1a64) {
        match self {
            Self::HalveLifeRoundedUp => hasher.write_u8(1),
            Self::FixedLifeLoss(amount) => {
                hasher.write_u8(2);
                hasher.write_i32(amount);
            }
            Self::None => hasher.write_u8(3),
        }
    }
}

/// Computes non-negative life lost under the configured CR 727.4 penalty.
///
/// For `HalveLifeRoundedUp`:
/// - `life = 40` -> loss `20`, remaining `20`
/// - `life = 21` -> loss `11`, remaining `10`
/// - `life = 1`  -> loss `1`,  remaining `0`
/// - `life <= 0` -> loss `0`,  remaining `life`
#[must_use]
pub const fn compute_life_loss(current_life: i32, penalty: LossPenalty) -> i32 {
    match penalty {
        LossPenalty::HalveLifeRoundedUp => {
            if current_life > 0 {
                let wide = (current_life as i64).saturating_add(1) / 2;
                wide as i32
            } else {
                0
            }
        }
        LossPenalty::FixedLifeLoss(amount) => {
            if amount > 0 {
                amount
            } else {
                0
            }
        }
        LossPenalty::None => 0,
    }
}

/// Computes the post-penalty life total for a single losing player.
#[must_use]
pub const fn apply_life_penalty(current_life: i32, penalty: LossPenalty) -> i32 {
    let loss = compute_life_loss(current_life, penalty);
    current_life.saturating_sub(loss)
}

/// Core per-player zones tracked independently at every recursion depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    /// Player library (top of library is the last element in the `Vec`).
    Library,
    /// Player hand.
    Hand,
    /// Player graveyard.
    Graveyard,
    /// Player-owned exile zone.
    Exile,
    /// Permanents on the battlefield controlled by this player.
    Battlefield,
    /// Player command zone (commanders reside here when not cast).
    Command,
}

impl ZoneKind {
    /// Stable discriminant for hashing.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Library => 1,
            Self::Hand => 2,
            Self::Graveyard => 3,
            Self::Exile => 4,
            Self::Battlefield => 5,
            Self::Command => 6,
        }
    }
}

/// Isolated zone containers owned by one player inside a single game depth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayerZones {
    /// Library cards in bottom-to-top order (last element is the top card).
    pub library: Vec<ObjectId>,
    /// Cards currently in hand.
    pub hand: Vec<ObjectId>,
    /// Cards in the graveyard in chronological order.
    pub graveyard: Vec<ObjectId>,
    /// Cards owned by this player in exile.
    pub exile: Vec<ObjectId>,
    /// Permanents on the battlefield under this player's control.
    pub battlefield: Vec<ObjectId>,
    /// Commanders currently resting in the command zone.
    pub command: Vec<ObjectId>,
}

impl PlayerZones {
    /// Returns a shared slice for the requested zone.
    #[must_use]
    pub fn zone(&self, kind: ZoneKind) -> &[ObjectId] {
        match kind {
            ZoneKind::Library => &self.library,
            ZoneKind::Hand => &self.hand,
            ZoneKind::Graveyard => &self.graveyard,
            ZoneKind::Exile => &self.exile,
            ZoneKind::Battlefield => &self.battlefield,
            ZoneKind::Command => &self.command,
        }
    }

    /// Returns a mutable vector for the requested zone.
    pub fn zone_mut(&mut self, kind: ZoneKind) -> &mut Vec<ObjectId> {
        match kind {
            ZoneKind::Library => &mut self.library,
            ZoneKind::Hand => &mut self.hand,
            ZoneKind::Graveyard => &mut self.graveyard,
            ZoneKind::Exile => &mut self.exile,
            ZoneKind::Battlefield => &mut self.battlefield,
            ZoneKind::Command => &mut self.command,
        }
    }

    /// Returns `true` if `card` exists in any zone of this player at this depth.
    #[must_use]
    pub fn contains_anywhere(&self, card: ObjectId) -> bool {
        self.library.contains(&card)
            || self.hand.contains(&card)
            || self.graveyard.contains(&card)
            || self.exile.contains(&card)
            || self.battlefield.contains(&card)
            || self.command.contains(&card)
    }

    /// Returns the total number of objects across all zones of this player.
    #[must_use]
    pub fn total_objects(&self) -> usize {
        self.library
            .len()
            .saturating_add(self.hand.len())
            .saturating_add(self.graveyard.len())
            .saturating_add(self.exile.len())
            .saturating_add(self.battlefield.len())
            .saturating_add(self.command.len())
    }

    /// Feeds all zone contents into a deterministic FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        for (kind, list) in [
            (ZoneKind::Library, &self.library),
            (ZoneKind::Hand, &self.hand),
            (ZoneKind::Graveyard, &self.graveyard),
            (ZoneKind::Exile, &self.exile),
            (ZoneKind::Battlefield, &self.battlefield),
            (ZoneKind::Command, &self.command),
        ] {
            hasher.write_u8(kind.tag());
            hasher.write_len(list.len());
            for &id in list {
                hasher.write_u64(id.0);
            }
        }
    }
}

/// Per-player state inside a single depth scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerScopeState {
    /// Player identifier.
    pub player: PlayerId,
    /// Current life total at this depth.
    pub life: i32,
    /// Whether this player has lost or conceded at this depth.
    pub eliminated: bool,
    /// Poison counter total at this depth.
    pub poison_counters: u32,
    /// Designated commander object IDs for this player (1 or 2 for partners).
    pub commanders: Vec<ObjectId>,
    /// Zones owned by this player at this depth.
    pub zones: PlayerZones,
}

impl PlayerScopeState {
    /// Creates a fresh player state with empty zones.
    #[must_use]
    pub fn new(player: PlayerId, life: i32, commanders: Vec<ObjectId>) -> Self {
        let zones = PlayerZones {
            command: commanders.clone(),
            ..Default::default()
        };
        Self {
            player,
            life,
            eliminated: false,
            poison_counters: 0,
            commanders,
            zones,
        }
    }

    /// Feeds this player's complete state into a deterministic FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u32(self.player.0);
        hasher.write_i32(self.life);
        hasher.write_bool(self.eliminated);
        hasher.write_u32(self.poison_counters);
        hasher.write_len(self.commanders.len());
        for &cmd in &self.commanders {
            hasher.write_u64(cmd.0);
        }
        self.zones.hash_into(hasher);
    }
}

/// Per-depth isolated Commander tax (CR 903.8) and combat damage ledger (CR 903.10a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommanderScope {
    /// Number of times each commander object was cast from the command zone at this depth.
    pub command_zone_casts: BTreeMap<ObjectId, u32>,
    /// Cumulative commander combat damage keyed by `(target_player, commander_object)`.
    #[serde(with = "combat_damage_serde")]
    pub combat_damage: BTreeMap<(PlayerId, ObjectId), u32>,
}

impl CommanderScope {
    /// Creates an empty Commander tracking scope.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            command_zone_casts: BTreeMap::new(),
            combat_damage: BTreeMap::new(),
        }
    }

    /// Returns the number of casts recorded from the command zone for `commander`.
    #[must_use]
    pub fn casts_from_command_zone(&self, commander: ObjectId) -> u32 {
        self.command_zone_casts
            .get(&commander)
            .copied()
            .unwrap_or(0)
    }

    /// Returns the current additional generic mana tax for `commander` (`casts * 2`).
    #[must_use]
    pub fn commander_tax(&self, commander: ObjectId) -> u32 {
        self.casts_from_command_zone(commander)
            .saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Records one cast from the command zone and returns the updated generic mana tax.
    pub fn record_cast(&mut self, commander: ObjectId) -> u32 {
        let entry = self.command_zone_casts.entry(commander).or_insert(0);
        *entry = entry.saturating_add(1);
        entry.saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Returns cumulative combat damage dealt to `target` by `commander` at this depth.
    #[must_use]
    pub fn combat_damage_dealt(&self, target: PlayerId, commander: ObjectId) -> u32 {
        self.combat_damage
            .get(&(target, commander))
            .copied()
            .unwrap_or(0)
    }

    /// Adds combat damage dealt to `target` by `commander` and returns `(new_total, is_lethal)`.
    pub fn record_combat_damage(
        &mut self,
        target: PlayerId,
        commander: ObjectId,
        amount: u32,
    ) -> (u32, bool) {
        let entry = self.combat_damage.entry((target, commander)).or_insert(0);
        *entry = entry.saturating_add(amount);
        let total = *entry;
        (total, total >= LETHAL_COMMANDER_DAMAGE)
    }

    /// Returns the first single commander that has dealt lethal (`>= 21`) damage to `target`.
    #[must_use]
    pub fn lethal_commander_damage(&self, target: PlayerId) -> Option<(ObjectId, u32)> {
        self.combat_damage
            .iter()
            .filter(|((player, _), dmg)| *player == target && **dmg >= LETHAL_COMMANDER_DAMAGE)
            .map(|((_, cmd), dmg)| (*cmd, *dmg))
            .next()
    }

    /// Sum of all cast counts recorded at this depth (useful for isolation audits).
    #[must_use]
    pub fn total_casts(&self) -> u32 {
        self.command_zone_casts
            .values()
            .copied()
            .fold(0u32, u32::saturating_add)
    }

    /// Sum of all combat damage recorded at this depth (useful for isolation audits).
    #[must_use]
    pub fn total_damage(&self) -> u32 {
        self.combat_damage
            .values()
            .copied()
            .fold(0u32, u32::saturating_add)
    }

    /// Deterministic FNV-1a digest of the tax map alone.
    #[must_use]
    pub fn tax_digest(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_len(self.command_zone_casts.len());
        for (&cmd, &casts) in &self.command_zone_casts {
            h.write_u64(cmd.0);
            h.write_u32(casts);
        }
        h.finish()
    }

    /// Deterministic FNV-1a digest of the combat damage ledger alone.
    #[must_use]
    pub fn damage_digest(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_len(self.combat_damage.len());
        for (&(player, cmd), &dmg) in &self.combat_damage {
            h.write_u32(player.0);
            h.write_u64(cmd.0);
            h.write_u32(dmg);
        }
        h.finish()
    }

    /// Feeds both tax and combat damage maps into a deterministic FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u64(self.tax_digest());
        hasher.write_u64(self.damage_digest());
    }
}

/// Kind of item on the LIFO stack inside a single depth scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackItemKind {
    /// A spell cast onto the stack.
    Spell,
    /// An activated ability.
    ActivatedAbility,
    /// A triggered ability.
    TriggeredAbility,
    /// A subgame-spawning spell waiting on the parent stack while the child runs.
    SubgameSpell,
}

impl StackItemKind {
    /// Stable integer discriminant for deterministic hashing.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Spell => 1,
            Self::ActivatedAbility => 2,
            Self::TriggeredAbility => 3,
            Self::SubgameSpell => 4,
        }
    }
}

/// A single entry on a depth's isolated LIFO stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackFrameEntry {
    /// Unique object ID for this stack item.
    pub object_id: ObjectId,
    /// Controller of the spell or ability.
    pub controller: PlayerId,
    /// Stack item classification.
    pub kind: StackItemKind,
    /// Human-readable label (spell/ability name).
    pub label: String,
    /// Optional targets associated with this entry.
    pub targets: Vec<PlayerId>,
}

impl StackFrameEntry {
    /// Feeds this stack entry into a deterministic FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u64(self.object_id.0);
        hasher.write_u32(self.controller.0);
        hasher.write_u8(self.kind.tag());
        hasher.write_str(&self.label);
        hasher.write_len(self.targets.len());
        for &t in &self.targets {
            hasher.write_u32(t.0);
        }
    }
}

/// A card registered in a player's true outside-the-game sideboard pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideboardCard {
    /// Card object identifier.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def: CardDefId,
    /// Display name.
    pub name: String,
    /// Owning player.
    pub owner: PlayerId,
}

/// Reason a wish / outside-the-game request was rejected at the subgame boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WishRejectionReason {
    /// Card is currently inside a suspended parent game's zone (NOT outside the game).
    InSuspendedParentGame,
    /// Card is already inside the active subgame's zones or stack.
    AlreadyInActiveSubgame,
    /// Card belongs to a different player's sideboard or pool.
    NotOwnedByRequester,
    /// Card was already wished into an ancestor or current subgame.
    AlreadyClaimed,
    /// Card does not exist in the requester's registered sideboard pool.
    NotInSideboardPool,
}

/// Audit record of a wish card pulled from a true sideboard into a specific subgame depth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WishClaim {
    /// Depth that fetched the card.
    pub depth: usize,
    /// Subgame ID that fetched the card.
    pub subgame_id: SubgameId,
    /// Owning player who cast the wish.
    pub player: PlayerId,
    /// Card object pulled from sideboard.
    pub card: ObjectId,
}

/// Complete isolated state of one game level (`depth = 0` root, `1..=4` nested subgames).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepthScope {
    /// Unique game/subgame identifier.
    pub subgame_id: SubgameId,
    /// Recursion depth (`0` for main game, `1..=4` for nested subgames).
    pub depth: usize,
    /// Origin kind (`None` at root depth `0`).
    pub origin_kind: Option<SubgameOriginKind>,
    /// Label describing this game or the spell that created it.
    pub label: String,
    /// Fixed seat order.
    pub seat_order: Vec<PlayerId>,
    /// Per-player isolated state keyed by [`PlayerId`].
    pub players: BTreeMap<PlayerId, PlayerScopeState>,
    /// Per-depth isolated Commander tax & damage scope.
    pub commander_scope: CommanderScope,
    /// Per-depth isolated LIFO stack.
    pub stack_frames: Vec<StackFrameEntry>,
    /// Whether this depth is currently suspended beneath a deeper child subgame.
    pub suspended: bool,
    /// Turn counter local to this depth.
    pub turn_number: u32,
}

impl DepthScope {
    /// Deterministic FNV-1a digest of the isolated LIFO stack at this depth.
    #[must_use]
    pub fn stack_digest(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_len(self.stack_frames.len());
        for frame in &self.stack_frames {
            frame.hash_into(&mut h);
        }
        h.finish()
    }

    /// Computes a bit-exact, platform-independent FNV-1a 64-bit digest of this entire depth.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_u64(self.subgame_id.0);
        h.write_len(self.depth);
        match self.origin_kind {
            Some(kind) => {
                h.write_u8(1);
                h.write_u8(kind.tag());
            }
            None => h.write_u8(0),
        }
        h.write_str(&self.label);
        h.write_len(self.seat_order.len());
        for &seat in &self.seat_order {
            h.write_u32(seat.0);
        }
        h.write_len(self.players.len());
        for state in self.players.values() {
            state.hash_into(&mut h);
        }
        self.commander_scope.hash_into(&mut h);
        h.write_u64(self.stack_digest());
        h.write_bool(self.suspended);
        h.write_u32(self.turn_number);
        h.finish()
    }

    /// Returns `true` if `card` resides in any zone or stack frame at this depth.
    #[must_use]
    pub fn contains_object(&self, card: ObjectId) -> bool {
        if self
            .players
            .values()
            .any(|p| p.zones.contains_anywhere(card))
        {
            return true;
        }
        self.stack_frames.iter().any(|item| item.object_id == card)
    }

    /// Returns IDs of all non-eliminated players in seat order.
    #[must_use]
    pub fn active_players(&self) -> Vec<PlayerId> {
        self.seat_order
            .iter()
            .copied()
            .filter(|pid| self.players.get(pid).is_some_and(|p| !p.eliminated))
            .collect()
    }
}

/// Configuration for pushing a new nested subgame frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameConfig {
    /// Maximum allowed nesting depth (must be `<= MAX_SUBGAME_DEPTH`).
    pub max_depth: usize,
    /// Starting life total for every player in the child subgame.
    pub starting_life: i32,
    /// CR 727.4 life-loss penalty applied on unwind.
    pub penalty: LossPenalty,
    /// Subgame origin archetype.
    pub origin_kind: SubgameOriginKind,
    /// Display name of the spell or effect creating this subgame.
    pub source_spell_name: String,
    /// Whether a subgame draw penalizes all participants (official Shahrazad ruling: `true`).
    pub draw_penalizes_all: bool,
    /// Optional deterministic shuffle seed for returned parent library cards (`None` preserves exact order).
    pub return_shuffle_seed: Option<u64>,
}

impl SubgameConfig {
    /// Builds a standard *Shahrazad*-style config with `HalveLifeRoundedUp` and cap `MAX_SUBGAME_DEPTH`.
    #[must_use]
    pub fn shahrazad(starting_life: i32, source_spell_name: impl Into<String>) -> Self {
        Self {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::Shahrazad,
            source_spell_name: source_spell_name.into(),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        }
    }
}

/// Outcome supplied when resolving and unwinding the innermost subgame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubgameOutcome {
    /// Single player won the subgame; all listed non-winners take the return penalty.
    Winner {
        /// Winning player.
        winner: PlayerId,
        /// Players who lost the subgame.
        losers: Vec<PlayerId>,
    },
    /// Subgame ended in a draw.
    Draw {
        /// Participants in the drawn subgame.
        participants: Vec<PlayerId>,
    },
    /// One or more players conceded out of the subgame.
    Concession {
        /// Conceding players (treated as losers on unwind).
        conceded: Vec<PlayerId>,
        /// Players who did not concede.
        survivors: Vec<PlayerId>,
    },
    /// Multiple winners or alternate-win partition of losers and winners.
    Partition {
        /// Players exempt from the return penalty.
        winners: Vec<PlayerId>,
        /// Players receiving the return penalty.
        losers: Vec<PlayerId>,
    },
}

/// Per-player life adjustment recorded when a subgame unwinds to its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeDeltaRecord {
    /// Parent life total before CR 727.4 return penalty.
    pub before: i32,
    /// Non-negative life lost from the penalty.
    pub loss: i32,
    /// Parent life total after applying the penalty.
    pub after: i32,
    /// `true` iff this player transitioned from alive to eliminated (`after <= 0`) on return.
    pub eliminated_by_penalty: bool,
}

/// Audit report emitted whenever a nested subgame finishes and unwinds to its parent.
#[expect(
    clippy::struct_excessive_bools,
    reason = "unwind audit report exposes independent boolean isolation and parity checks for CLI/MCP gates"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameUnwindReport {
    /// Subgame ID that finished.
    pub subgame_id: SubgameId,
    /// Depth of the subgame frame that unwound (`1..=4`).
    pub resolved_depth: usize,
    /// Origin archetype of the unwound frame.
    pub origin_kind: SubgameOriginKind,
    /// Spell/effect label that spawned the frame.
    pub source_spell_name: String,
    /// Outcome that ended the subgame.
    pub outcome: SubgameOutcome,
    /// Parent digest immediately before the subgame was entered.
    pub parent_digest_before: u64,
    /// Restored parent digest immediately BEFORE applying CR 727.4 return penalties.
    pub parent_digest_restored_pre_penalty: u64,
    /// `true` iff `parent_digest_before == parent_digest_restored_pre_penalty`.
    pub parent_digest_parity_ok: bool,
    /// Parent digest AFTER applying CR 727.4 penalties and library shuffle (if configured).
    pub parent_digest_after_penalty: u64,
    /// Per-player life changes applied to the restored parent game.
    pub life_changes: BTreeMap<PlayerId, LifeDeltaRecord>,
    /// Total count of parent library cards restored across all players.
    pub returned_library_cards: usize,
    /// Total count of wish cards returned/released from this subgame's sideboard claim list.
    pub released_wish_claims: usize,
    /// Commander casts discarded with the unwound subgame scope (proving isolation).
    pub discarded_subgame_commander_casts: u32,
    /// Commander damage discarded with the unwound subgame scope (proving isolation).
    pub discarded_subgame_commander_damage: u32,
    /// Stack frames discarded with the unwound subgame scope (proving isolation).
    pub discarded_subgame_stack_frames: usize,
    /// `true` iff the parent's commander tax digest matched before and after unwind.
    pub parent_tax_isolated: bool,
    /// `true` iff the parent's commander damage digest matched before and after unwind.
    pub parent_damage_isolated: bool,
    /// `true` iff the parent's stack digest matched before and after unwind.
    pub parent_stack_isolated: bool,
}

/// Deterministic JSON-safe serialization for `(PlayerId, ObjectId)` composite keys.
mod combat_damage_serde {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::types::{ObjectId, PlayerId};

    #[derive(Serialize, Deserialize)]
    struct DamageEntry {
        player: PlayerId,
        commander: ObjectId,
        damage: u32,
    }

    pub fn serialize<S>(
        map: &BTreeMap<(PlayerId, ObjectId), u32>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<DamageEntry> = map
            .iter()
            .map(|(&(player, commander), &damage)| DamageEntry {
                player,
                commander,
                damage,
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(PlayerId, ObjectId), u32>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<DamageEntry>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            let _ = map.insert((entry.player, entry.commander), entry.damage);
        }
        Ok(map)
    }
}
