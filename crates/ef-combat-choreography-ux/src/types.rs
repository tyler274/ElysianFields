//! Core domain types for MTG Arena-grade combat choreography and previews.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Player seat identifier.
pub type SeatId = u8;

/// Stable creature instance identifier.
pub type CreatureId = String;

/// Stable planeswalker instance identifier.
pub type PlaneswalkerId = String;

/// Minimum normalized viewport coordinate in basis points.
pub const VIEWPORT_MIN_BPS: u16 = 0;

/// Maximum normalized viewport coordinate in basis points.
pub const VIEWPORT_MAX_BPS: u16 = 10_000;

/// Commander combat damage threshold (CR 903.10a).
pub const COMMANDER_LETHAL_DAMAGE: u32 = 21;

/// Normalized 2D viewport point in integer basis points (`0..=10000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ViewportPoint {
    pub x_bps: u16,
    pub y_bps: u16,
}

impl ViewportPoint {
    /// Creates a new viewport point clamped to `0..=10000`.
    #[must_use]
    pub const fn new(x_bps: u16, y_bps: u16) -> Self {
        Self {
            x_bps: if x_bps > VIEWPORT_MAX_BPS {
                VIEWPORT_MAX_BPS
            } else {
                x_bps
            },
            y_bps: if y_bps > VIEWPORT_MAX_BPS {
                VIEWPORT_MAX_BPS
            } else {
                y_bps
            },
        }
    }

    /// Creates a point from signed basis points, clamping to `0..=10000`.
    #[must_use]
    pub const fn from_clamped_i64(x: i64, y: i64) -> Self {
        let cx = if x < VIEWPORT_MIN_BPS as i64 {
            VIEWPORT_MIN_BPS
        } else if x > VIEWPORT_MAX_BPS as i64 {
            VIEWPORT_MAX_BPS
        } else {
            x as u16
        };
        let cy = if y < VIEWPORT_MIN_BPS as i64 {
            VIEWPORT_MIN_BPS
        } else if y > VIEWPORT_MAX_BPS as i64 {
            VIEWPORT_MAX_BPS
        } else {
            y as u16
        };
        Self {
            x_bps: cx,
            y_bps: cy,
        }
    }
}

/// Combat-relevant evergreen keywords supported by the outcome predictor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Keyword {
    FirstStrike,
    DoubleStrike,
    Deathtouch,
    Trample,
    Lifelink,
    Indestructible,
    Flying,
    Reach,
    Menace,
    Vigilance,
    Defender,
    Haste,
}

/// Reason why a blocker assignment is illegal under combat rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IllegalBlockReason {
    AttackerFlyingUnblockable,
    MenaceRequiresTwoBlockers,
    BlockerIsTapped,
    BlockerIsAttacking,
    BlockerControlledByAttacker,
    BlockerWrongSeat,
    UnknownAttacker,
    UnknownBlocker,
    DuplicateBlocker,
}

/// Target of an attacking creature.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AttackTarget {
    Player {
        seat: SeatId,
    },
    Planeswalker {
        planeswalker_id: PlaneswalkerId,
        controller: SeatId,
    },
}

impl AttackTarget {
    /// Returns the defending player seat (owner of the attacked player or planeswalker).
    #[must_use]
    pub const fn defending_seat(&self) -> SeatId {
        match self {
            Self::Player { seat } => *seat,
            Self::Planeswalker { controller, .. } => *controller,
        }
    }

    /// Returns the target identifier string for arrow descriptors.
    #[must_use]
    pub fn target_id(&self) -> String {
        match self {
            Self::Player { seat } => format!("seat-{seat}"),
            Self::Planeswalker {
                planeswalker_id, ..
            } => planeswalker_id.clone(),
        }
    }
}

/// Snapshot of a creature participating in or eligible for combat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatCreature {
    pub id: CreatureId,
    pub name: String,
    pub controller: SeatId,
    pub power: i32,
    pub toughness: i32,
    pub marked_damage: u32,
    pub keywords: BTreeSet<Keyword>,
    pub tapped: bool,
    pub summoning_sick: bool,
    pub is_commander: bool,
    pub mana_value: u32,
    pub anchor_bps: ViewportPoint,
}

impl CombatCreature {
    /// Creates an untapped, ready creature with default layout anchor.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        controller: SeatId,
        power: i32,
        toughness: i32,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            controller,
            power,
            toughness,
            marked_damage: 0,
            keywords: BTreeSet::new(),
            tapped: false,
            summoning_sick: false,
            is_commander: false,
            mana_value: 2,
            anchor_bps: ViewportPoint::new(5_000, 5_000),
        }
    }

    /// Adds a keyword ability.
    #[must_use]
    pub fn with_keyword(mut self, keyword: Keyword) -> Self {
        self.keywords.insert(keyword);
        self
    }

    /// Adds multiple keyword abilities.
    #[must_use]
    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = Keyword>) -> Self {
        self.keywords.extend(keywords);
        self
    }

    /// Sets tapped state.
    #[must_use]
    pub const fn with_tapped(mut self, tapped: bool) -> Self {
        self.tapped = tapped;
        self
    }

    /// Sets summoning sickness state.
    #[must_use]
    pub const fn with_summoning_sick(mut self, summoning_sick: bool) -> Self {
        self.summoning_sick = summoning_sick;
        self
    }

    /// Marks whether this creature is a commander (CR 903.10a).
    #[must_use]
    pub const fn with_commander(mut self, is_commander: bool) -> Self {
        self.is_commander = is_commander;
        self
    }

    /// Sets pre-existing damage already marked on this creature this turn.
    #[must_use]
    pub const fn with_marked_damage(mut self, marked_damage: u32) -> Self {
        self.marked_damage = marked_damage;
        self
    }

    /// Sets mana value heuristic for `auto_block_optimal`.
    #[must_use]
    pub const fn with_mana_value(mut self, mana_value: u32) -> Self {
        self.mana_value = mana_value;
        self
    }

    /// Sets normalized viewport anchor coordinates.
    #[must_use]
    pub const fn with_anchor(mut self, anchor_bps: ViewportPoint) -> Self {
        self.anchor_bps = anchor_bps;
        self
    }

    /// Returns true if the creature has the given keyword.
    #[must_use]
    pub fn has(&self, keyword: Keyword) -> bool {
        self.keywords.contains(&keyword)
    }

    /// Returns non-negative combat power.
    #[must_use]
    pub fn effective_power(&self) -> u32 {
        self.power.max(0) as u32
    }

    /// Returns true if this creature deals combat damage in the first strike step.
    #[must_use]
    pub fn strikes_first(&self) -> bool {
        self.has(Keyword::FirstStrike) || self.has(Keyword::DoubleStrike)
    }

    /// Returns true if this creature deals combat damage in the regular step.
    #[must_use]
    pub fn strikes_regular(&self) -> bool {
        !self.has(Keyword::FirstStrike) || self.has(Keyword::DoubleStrike)
    }

    /// Returns true if this creature is legally allowed to be declared as an attacker.
    #[must_use]
    pub fn can_attack(&self) -> bool {
        !self.tapped
            && !self.has(Keyword::Defender)
            && (!self.summoning_sick || self.has(Keyword::Haste))
    }

    /// Returns `None` if this creature can individually legally block `attacker`,
    /// or the first rule violation reason otherwise.
    ///
    /// Note: Menace requires checking the full blocker count against an attacker,
    /// which is performed during combat prediction / legality auditing.
    #[must_use]
    pub fn can_individually_block(
        &self,
        attacker: &CombatCreature,
        defending_seat: SeatId,
    ) -> Option<IllegalBlockReason> {
        if self.controller == attacker.controller {
            return Some(IllegalBlockReason::BlockerControlledByAttacker);
        }
        if self.controller != defending_seat {
            return Some(IllegalBlockReason::BlockerWrongSeat);
        }
        if self.tapped {
            return Some(IllegalBlockReason::BlockerIsTapped);
        }
        if attacker.has(Keyword::Flying) && !(self.has(Keyword::Flying) || self.has(Keyword::Reach))
        {
            return Some(IllegalBlockReason::AttackerFlyingUnblockable);
        }
        None
    }
}

/// Snapshot of a defending player seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefenderState {
    pub seat: SeatId,
    pub life: i32,
    pub commander_damage_received: BTreeMap<CreatureId, u32>,
    pub anchor_bps: ViewportPoint,
}

impl DefenderState {
    /// Creates a defender with zero prior commander damage.
    #[must_use]
    pub fn new(seat: SeatId, life: i32, anchor_bps: ViewportPoint) -> Self {
        Self {
            seat,
            life,
            commander_damage_received: BTreeMap::new(),
            anchor_bps,
        }
    }

    /// Records prior commander combat damage received from a specific commander.
    #[must_use]
    pub fn with_commander_damage(mut self, commander_id: impl Into<String>, damage: u32) -> Self {
        self.commander_damage_received
            .insert(commander_id.into(), damage);
        self
    }

    /// Returns prior commander damage received from `commander_id`.
    #[must_use]
    pub fn prior_commander_damage(&self, commander_id: &str) -> u32 {
        self.commander_damage_received
            .get(commander_id)
            .copied()
            .unwrap_or(0)
    }
}

/// Snapshot of a planeswalker that may be attacked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerState {
    pub id: PlaneswalkerId,
    pub name: String,
    pub controller: SeatId,
    pub loyalty: u32,
    pub anchor_bps: ViewportPoint,
}

impl PlaneswalkerState {
    /// Creates a planeswalker state.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        controller: SeatId,
        loyalty: u32,
        anchor_bps: ViewportPoint,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            controller,
            loyalty,
            anchor_bps,
        }
    }
}
