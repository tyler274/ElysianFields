//! Commander format deck validation, tax tracking, and combat damage (CR 903).
//!
//! Covers deck size and singleton/color-identity legality (CR 903.3-903.5),
//! commander tax escalation (CR 903.8), and lethal combat damage tracking
//! (CR 903.10a).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::mana::ColorIdentity;

/// Required total card count for a Commander deck including commanders (CR 903.5a).
pub const COMMANDER_DECK_SIZE: usize = 100;

/// Additional generic mana added per previous cast from the command zone (CR 903.8).
pub const COMMANDER_TAX_PER_CAST: u32 = 2;

/// Combat damage threshold from a single commander causing a player loss (CR 903.10a).
pub const LETHAL_COMMANDER_DAMAGE: u32 = 21;

/// Eligibility of a card definition to occupy a commander slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CommanderLegality {
    /// Cannot serve as a commander.
    #[default]
    NotEligible,
    /// Eligible as a solo commander.
    Single,
    /// Eligible to pair with another partner commander.
    Partner,
    /// Eligible for an explicit multi-commander pairing slot.
    MultiSlot,
}

/// Minimal card definition metadata needed for Commander deck validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDef {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Display card name.
    pub name: String,
    /// Card's color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Whether the card is legendary.
    pub is_legendary: bool,
    /// Whether the card is a basic land (exempt from singleton rule, CR 903.5b).
    pub is_basic_land: bool,
    /// Whether rules text explicitly allows the card to be a commander.
    pub can_be_commander: bool,
    /// Typed commander pairing legality.
    #[serde(default)]
    pub commander_legality: CommanderLegality,
    /// Optional printed `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
}

/// Deck specification submitted for Commander validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckSpec {
    /// One or two designated commanders.
    pub commanders: Vec<CardDef>,
    /// Remaining cards in the deck library.
    pub main_deck: Vec<CardDef>,
}

/// Typed validation errors returned by [`validate_commander_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeckValidationError {
    /// Deck specifies zero commanders.
    #[error("commander deck must specify at least 1 commander")]
    NoCommander,
    /// Deck specifies more than two commanders.
    #[error("commander deck supports at most 2 commanders, got {count}")]
    TooManyCommanders {
        /// Number of commanders provided.
        count: usize,
    },
    /// Designated commander is not legally eligible.
    #[error("card `{name}` ({card_id}) cannot be a commander")]
    IneligibleCommander {
        /// Offending card ID.
        card_id: CardDefId,
        /// Offending card name.
        name: String,
    },
    /// Two commanders do not share a valid pairing legality.
    #[error("provided commanders are not legally compatible as a pair")]
    IncompatibleCommanders,
    /// Total card count (commanders + main deck) is not 100.
    #[error("commander deck must contain exactly {expected} cards, got {actual}")]
    InvalidDeckSize {
        /// Expected total count.
        expected: usize,
        /// Actual total count.
        actual: usize,
    },
    /// More than one copy of a non-basic-land card appears in the deck.
    #[error("singleton violation for `{name}` ({card_id}): found {count} copies")]
    DuplicateCard {
        /// Duplicated card ID.
        card_id: CardDefId,
        /// Duplicated card name.
        name: String,
        /// Number of copies detected.
        count: usize,
    },
    /// Card's color identity extends outside the combined commander identity.
    #[error(
        "color identity violation for `{name}` ({card_id}): card is {card_identity}, commanders allow {commander_identity}"
    )]
    ColorIdentityViolation {
        /// Offending card ID.
        card_id: CardDefId,
        /// Offending card name.
        name: String,
        /// Card's color identity.
        card_identity: ColorIdentity,
        /// Combined color identity of the deck's commanders.
        commander_identity: ColorIdentity,
    },
}

/// Validates a Commander deck against CR 903.3-903.5 rules.
pub fn validate_commander_deck(spec: &CommanderDeckSpec) -> Result<(), DeckValidationError> {
    match spec.commanders.len() {
        0 => return Err(DeckValidationError::NoCommander),
        1 | 2 => {}
        count => return Err(DeckValidationError::TooManyCommanders { count }),
    }

    for commander in &spec.commanders {
        let eligible_flag = commander.is_legendary || commander.can_be_commander;
        if !eligible_flag || commander.commander_legality == CommanderLegality::NotEligible {
            return Err(DeckValidationError::IneligibleCommander {
                card_id: commander.id.clone(),
                name: commander.name.clone(),
            });
        }
    }

    if spec.commanders.len() == 2 {
        let first = spec.commanders[0].commander_legality;
        let second = spec.commanders[1].commander_legality;
        let compatible = matches!(
            (first, second),
            (CommanderLegality::Partner, CommanderLegality::Partner)
                | (CommanderLegality::MultiSlot, CommanderLegality::MultiSlot)
        );
        if !compatible {
            return Err(DeckValidationError::IncompatibleCommanders);
        }
    }

    let total_cards = spec.commanders.len().saturating_add(spec.main_deck.len());
    if total_cards != COMMANDER_DECK_SIZE {
        return Err(DeckValidationError::InvalidDeckSize {
            expected: COMMANDER_DECK_SIZE,
            actual: total_cards,
        });
    }

    let commander_identity = spec
        .commanders
        .iter()
        .fold(ColorIdentity::EMPTY, |acc, c| acc.union(c.color_identity));

    for card in &spec.main_deck {
        if !card.color_identity.is_subset_of(commander_identity) {
            return Err(DeckValidationError::ColorIdentityViolation {
                card_id: card.id.clone(),
                name: card.name.clone(),
                card_identity: card.color_identity,
                commander_identity,
            });
        }
    }

    let mut counts: BTreeMap<&CardDefId, (&str, bool, usize)> = BTreeMap::new();
    for card in spec.commanders.iter().chain(spec.main_deck.iter()) {
        let entry = counts
            .entry(&card.id)
            .or_insert((card.name.as_str(), card.is_basic_land, 0));
        entry.2 = entry.2.saturating_add(1);
        if !entry.1 && entry.2 > 1 {
            return Err(DeckValidationError::DuplicateCard {
                card_id: card.id.clone(),
                name: entry.0.to_owned(),
                count: entry.2,
            });
        }
    }

    Ok(())
}

/// Tracks per-commander tax casts (CR 903.8) and combat damage dealt (CR 903.10a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommanderTracker {
    /// Number of times each commander object has been cast from the command zone.
    pub command_zone_casts: BTreeMap<ObjectId, u32>,
    /// Total combat damage dealt to each player by each commander object.
    #[serde(with = "combat_damage_serde")]
    pub combat_damage: BTreeMap<(PlayerId, ObjectId), u32>,
}

impl CommanderTracker {
    /// Creates a fresh tracker with zero recorded casts or combat damage.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            command_zone_casts: BTreeMap::new(),
            combat_damage: BTreeMap::new(),
        }
    }

    /// Returns the current commander tax (additional generic mana) for `id` (CR 903.8).
    #[must_use]
    pub fn commander_tax(&self, id: ObjectId) -> u32 {
        self.casts_from_command_zone(id)
            .saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Returns how many times `id` has been cast from the command zone.
    #[must_use]
    pub fn casts_from_command_zone(&self, id: ObjectId) -> u32 {
        self.command_zone_casts.get(&id).copied().unwrap_or(0)
    }

    /// Records a cast of `id` from the command zone and returns its updated tax.
    pub fn record_cast_from_command_zone(&mut self, id: ObjectId) -> u32 {
        let entry = self.command_zone_casts.entry(id).or_insert(0);
        *entry = entry.saturating_add(1);
        entry.saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Returns cumulative combat damage dealt to `player` by `commander`.
    #[must_use]
    pub fn combat_damage_dealt(&self, player: PlayerId, commander: ObjectId) -> u32 {
        self.combat_damage
            .get(&(player, commander))
            .copied()
            .unwrap_or(0)
    }

    /// Adds combat damage dealt to `player` by `commander` and returns the new total.
    pub fn record_commander_combat_damage(
        &mut self,
        player: PlayerId,
        commander: ObjectId,
        amount: u32,
    ) -> u32 {
        let entry = self.combat_damage.entry((player, commander)).or_insert(0);
        *entry = entry.saturating_add(amount);
        *entry
    }

    /// Checks whether any single commander has dealt 21+ combat damage to `player` (CR 903.10a).
    #[must_use]
    pub fn lethal_commander_damage(&self, player: PlayerId) -> Option<(ObjectId, u32)> {
        self.combat_damage
            .iter()
            .filter(|((target, _), damage)| {
                *target == player && **damage >= LETHAL_COMMANDER_DAMAGE
            })
            .map(|((_, commander), damage)| (*commander, *damage))
            .next()
    }
}

/// Deterministic JSON-safe serialization for `(PlayerId, ObjectId)` composite map keys.
mod combat_damage_serde {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::ids::{ObjectId, PlayerId};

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

/// Specific CR 702.124 / CR 903.4 pairing taxonomy for two-commander decks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderPairingKind {
    /// Standard solo commander (cannot pair).
    Solo,
    /// Generic `Partner` (pairs with any other `PartnerAny`).
    PartnerAny,
    /// `Partner with <name>` (pairs strictly with the named counterpart).
    PartnerWith(String),
    /// `Choose a Background` (pairs strictly with a `Background`).
    ChooseABackground,
    /// Legendary Background enchantment (pairs with `ChooseABackground`).
    Background,
    /// `Doctor` creature (pairs strictly with `DoctorsCompanion`).
    Doctor,
    /// `Doctor's companion` (pairs strictly with `Doctor`).
    DoctorsCompanion,
}

/// Returns the combined CR 903.4 color identity of one or two commanders.
#[must_use]
pub fn combined_commander_identity(commanders: &[CardDef]) -> ColorIdentity {
    commanders
        .iter()
        .fold(ColorIdentity::EMPTY, |acc, c| acc.union(c.color_identity))
}

/// Validates a two-commander pairing against `Partner`, `Partner with`,
/// `Choose a Background`, and `Doctor's companion` rules.
pub fn validate_commander_pair_rule(
    first_name: &str,
    first_kind: &CommanderPairingKind,
    second_name: &str,
    second_kind: &CommanderPairingKind,
) -> Result<(), DeckValidationError> {
    let first_trim = first_name.trim();
    let second_trim = second_name.trim();
    if first_trim.is_empty()
        || second_trim.is_empty()
        || first_trim.eq_ignore_ascii_case(second_trim)
    {
        // CR 903.5b / CR 702.124: commanders cannot be unnamed or self-paired.
        return Err(DeckValidationError::IncompatibleCommanders);
    }
    let ok = match (first_kind, second_kind) {
        (CommanderPairingKind::PartnerAny, CommanderPairingKind::PartnerAny) => true,
        (CommanderPairingKind::PartnerWith(a), CommanderPairingKind::PartnerWith(b)) => {
            a.trim().eq_ignore_ascii_case(second_trim) && b.trim().eq_ignore_ascii_case(first_trim)
        }
        (CommanderPairingKind::ChooseABackground, CommanderPairingKind::Background)
        | (CommanderPairingKind::Background, CommanderPairingKind::ChooseABackground) => true,
        (CommanderPairingKind::Doctor, CommanderPairingKind::DoctorsCompanion)
        | (CommanderPairingKind::DoctorsCompanion, CommanderPairingKind::Doctor) => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(DeckValidationError::IncompatibleCommanders)
    }
}

/// Validates a Companion card against the deck's combined commander color identity
/// and 100-card Commander deck size invariant (CR 702.139, CR 903.5a).
pub fn validate_companion_deck(
    companion: &CardDef,
    commander_identity: ColorIdentity,
    total_main_plus_commanders: usize,
) -> Result<(), DeckValidationError> {
    if total_main_plus_commanders != COMMANDER_DECK_SIZE {
        return Err(DeckValidationError::InvalidDeckSize {
            expected: COMMANDER_DECK_SIZE,
            actual: total_main_plus_commanders,
        });
    }
    if !companion.color_identity.is_subset_of(commander_identity) {
        return Err(DeckValidationError::ColorIdentityViolation {
            card_id: companion.id.clone(),
            name: companion.name.clone(),
            card_identity: companion.color_identity,
            commander_identity,
        });
    }
    Ok(())
}

/// CR 724 Monarch designation tracker inside `ef-mtg-rules`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RulesMonarchState {
    monarch: Option<PlayerId>,
}

impl RulesMonarchState {
    /// Creates an empty state with no current Monarch.
    #[must_use]
    pub const fn new() -> Self {
        Self { monarch: None }
    }

    /// Current Monarch, if any.
    #[must_use]
    pub const fn current(&self) -> Option<PlayerId> {
        self.monarch
    }

    /// Grants the Monarch designation to `player`.
    pub const fn become_monarch(&mut self, player: PlayerId) {
        self.monarch = Some(player);
    }

    /// Transfers the Monarch designation when `attacker` deals combat damage to `damaged`.
    /// Returns `true` if ownership transferred.
    pub fn transfer_on_combat_damage(&mut self, attacker: PlayerId, damaged: PlayerId) -> bool {
        if self.monarch == Some(damaged) && attacker != damaged {
            self.monarch = Some(attacker);
            true
        } else {
            false
        }
    }

    /// Returns `true` when `player` should draw a card at the beginning of their end step.
    #[must_use]
    pub fn should_draw_at_end_step(&self, player: PlayerId) -> bool {
        self.monarch == Some(player)
    }

    /// CR 724.4 cleanup when the Monarch leaves the game (transfers to active player or clears).
    pub fn on_player_left_game(&mut self, departed: PlayerId, next_active: Option<PlayerId>) {
        if self.monarch == Some(departed) {
            self.monarch = next_active.filter(|&p| p != departed);
        }
    }
}

/// Canonical rooms inside the Undercity dungeon (CR 725).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesUndercityRoom {
    SecretEntrance,
    Forge,
    LostWell,
    Trap,
    Arena,
    Stash,
    Archives,
    Catacombs,
    ThroneOfTheDeadThree,
}

impl RulesUndercityRoom {
    /// Default forward progression step through the Undercity.
    #[must_use]
    pub const fn next_default(self) -> Option<Self> {
        match self {
            Self::SecretEntrance => Some(Self::Forge),
            Self::Forge | Self::LostWell => Some(Self::Arena),
            Self::Trap | Self::Arena => Some(Self::Archives),
            Self::Stash => Some(Self::Catacombs),
            Self::Archives | Self::Catacombs => Some(Self::ThroneOfTheDeadThree),
            Self::ThroneOfTheDeadThree => None,
        }
    }
}

/// CR 725 Initiative and Undercity dungeon progression tracker.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RulesInitiativeState {
    holder: Option<PlayerId>,
    rooms: BTreeMap<PlayerId, RulesUndercityRoom>,
    completed_runs: BTreeMap<PlayerId, u32>,
}

impl RulesInitiativeState {
    /// Creates an empty Initiative tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            holder: None,
            rooms: BTreeMap::new(),
            completed_runs: BTreeMap::new(),
        }
    }

    /// Current Initiative holder, if any.
    #[must_use]
    pub const fn holder(&self) -> Option<PlayerId> {
        self.holder
    }

    /// Current Undercity room occupied by `player`, if inside the dungeon.
    #[must_use]
    pub fn current_room(&self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.rooms.get(&player).copied()
    }

    /// Number of Undercity completions recorded for `player`.
    #[must_use]
    pub fn completed_runs(&self, player: PlayerId) -> u32 {
        self.completed_runs.get(&player).copied().unwrap_or(0)
    }

    /// Gives `player` the Initiative and ventures immediately into the Undercity.
    pub fn take_initiative(&mut self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.holder = Some(player);
        self.advance_room(player)
    }

    /// Transfers Initiative on combat damage to the current holder and ventures immediately.
    pub fn steal_on_combat_damage(
        &mut self,
        attacker: PlayerId,
        damaged: PlayerId,
    ) -> Option<RulesUndercityRoom> {
        if self.holder == Some(damaged) && attacker != damaged {
            self.holder = Some(attacker);
            return self.advance_room(attacker);
        }
        None
    }

    /// Triggers the CR 725.2 upkeep venture if `player` currently holds the Initiative.
    pub fn upkeep_venture(&mut self, player: PlayerId) -> Option<RulesUndercityRoom> {
        if self.holder == Some(player) {
            self.advance_room(player)
        } else {
            None
        }
    }

    /// Advances `player` one room forward, resetting cleanly after completing Throne of the Dead Three.
    pub fn advance_room(&mut self, player: PlayerId) -> Option<RulesUndercityRoom> {
        match self.rooms.get(&player).copied() {
            None => {
                let _ = self
                    .rooms
                    .insert(player, RulesUndercityRoom::SecretEntrance);
                Some(RulesUndercityRoom::SecretEntrance)
            }
            Some(room) => match room.next_default() {
                Some(next) => {
                    let _ = self.rooms.insert(player, next);
                    Some(next)
                }
                None => {
                    let _ = self.rooms.remove(&player);
                    let count = self.completed_runs.entry(player).or_insert(0);
                    *count = count.saturating_add(1);
                    None
                }
            },
        }
    }

    /// Cleans up Initiative and dungeon state when `departed` leaves the game.
    pub fn on_player_left_game(&mut self, departed: PlayerId, next_active: Option<PlayerId>) {
        let _ = self.rooms.remove(&departed);
        if self.holder == Some(departed) {
            self.holder = next_active.filter(|&p| p != departed);
        }
    }
}

/// CR 701.15 Goad status tracker inside `ef-mtg-rules`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RulesGoadTracker {
    /// Active goaders per creature object (`creature -> set of goaders`).
    goaders: BTreeMap<ObjectId, Vec<PlayerId>>,
}

impl RulesGoadTracker {
    /// Creates an empty Goad tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            goaders: BTreeMap::new(),
        }
    }

    /// Marks `creature` as goaded by `goader` until `goader`'s next turn.
    pub fn goad_creature(&mut self, creature: ObjectId, goader: PlayerId) {
        let entry = self.goaders.entry(creature).or_default();
        if !entry.contains(&goader) {
            entry.push(goader);
        }
    }

    /// Returns `true` if `creature` is currently goaded by at least one player.
    #[must_use]
    pub fn is_goaded(&self, creature: ObjectId) -> bool {
        self.goaders.get(&creature).is_some_and(|v| !v.is_empty())
    }

    /// Returns `true` if `creature` is currently goaded by `goader`.
    #[must_use]
    pub fn is_goaded_by(&self, creature: ObjectId, goader: PlayerId) -> bool {
        self.goaders
            .get(&creature)
            .is_some_and(|v| v.contains(&goader))
    }

    /// Returns legal attacking opponent targets respecting CR 701.15b
    /// (excludes active goaders whenever at least one non-goader opponent is alive).
    #[must_use]
    pub fn legal_attack_targets(
        &self,
        creature: ObjectId,
        alive_opponents: &[PlayerId],
    ) -> Vec<PlayerId> {
        let Some(active_goaders) = self.goaders.get(&creature) else {
            return alive_opponents.to_vec();
        };
        if active_goaders.is_empty() {
            return alive_opponents.to_vec();
        }
        let non_goaders: Vec<PlayerId> = alive_opponents
            .iter()
            .copied()
            .filter(|opp| !active_goaders.contains(opp))
            .collect();
        if non_goaders.is_empty() {
            alive_opponents.to_vec()
        } else {
            non_goaders
        }
    }

    /// Expires all goad effects created by `goader` when `goader`'s next turn begins.
    pub fn clear_for_goader_turn_start(&mut self, goader: PlayerId) {
        self.goaders.retain(|_, list| {
            list.retain(|&p| p != goader);
            !list.is_empty()
        });
    }

    /// Clears all goad effects created by a player who left the game.
    pub fn on_player_left_game(&mut self, departed: PlayerId) {
        self.clear_for_goader_turn_start(departed);
    }
}
