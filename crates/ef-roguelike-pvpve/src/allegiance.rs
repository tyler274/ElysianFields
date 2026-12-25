//! Allegiance, lobby opt-in, suspicion tiers, and outcome types for the PvPvE betrayal mode.

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Audio/stage cue fired whenever a raccoon overtly betrays the squad or is unmasked.
pub const BETRAYAL_STINGER_CUE: &str = "aha-trashcan-betrayal-stinger";

/// Default stash value required for a Dumpster Escape Pod extraction victory.
pub const DEFAULT_EXTRACTION_STASH_TARGET: u32 = 100;

/// Default personal HP cap assigned to a newly unmasked or overtly betraying raccoon.
pub const DEFAULT_RACCOON_PERSONAL_HP: u32 = 40;

/// Suspicion threshold at which a covert raccoon is automatically unmasked.
pub const UNMASK_SUSPICION_THRESHOLD: u8 = 100;

/// Bounty gold awarded to the Loyalist pool when a covert raccoon is caught by accusation.
pub const TRUE_ACCUSATION_BOUNTY: u32 = 25;

/// Compensation gold paid to the table when an innocent Loyalist is falsely accused.
pub const FALSE_ACCUSATION_COMPENSATION: u32 = 15;

/// Chaos meter increase applied when an innocent Loyalist is falsely accused.
pub const FALSE_ACCUSATION_CHAOS_DELTA: u32 = 10;

/// Lobby-level opt-in rule controlling whether co-op betrayal actions are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetrayalLobbyRule {
    /// Strict cooperative raid; every betrayal action fails closed with `BetrayalDisabled`.
    #[default]
    PureCoOpOnly,
    /// Experimental PvPvE betrayal enabled with extraction threshold and syndicate cap.
    PvPvEBetrayalEnabled {
        /// Stash value required for an overt raccoon or syndicate to extract and win.
        extraction_stash_target: u32,
        /// Maximum number of seats permitted inside a single Trash Syndicate.
        max_syndicate_size: usize,
    },
}

/// Strategy chosen when a player triggers an overt betrayal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetrayalMode {
    /// Lone thief competing against both the Loyalist squad and rival raccoons.
    SoloHeist,
    /// Opportunist siding loosely against the squad during a boss push.
    BossOpportunist,
    /// Open Trash Syndicate founder seeking partner raccoons to pool stash value.
    FormTrashSyndicate,
}

/// Authoritative per-seat faction and covert/overt state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allegiance {
    /// Faithful member of the cooperative raid squad.
    Loyalist,
    /// Secretly skimming, rummaging, or planting curios while still posing as a Loyalist.
    CovertRaccoon {
        /// Hidden suspicion score (`0..=100+`; auto-unmasks at `100`).
        suspicion: u8,
        /// Gold quietly diverted from trash cans or shared loot.
        stolen_gold: u32,
        /// Unplanted contraband curios held secretly by the raccoon.
        contraband_curios: Vec<String>,
    },
    /// Publicly exposed or self-declared defector operating independently.
    OvertRaccoon {
        /// Independent health pool separate from `loyalist_squad_hp`.
        personal_hp: u32,
        /// Gold bounty awaiting Loyalists who neutralize this raccoon.
        bounty_gold: u32,
        /// Accumulated heist stash counted toward Dumpster Extraction.
        stash_value: u32,
        /// Declared overt betrayal stance.
        mode: BetrayalMode,
    },
    /// Publicly exposed raccoon allied inside a numbered Trash Syndicate.
    RaccoonSyndicate {
        /// Identifier shared by allied syndicate members (friendly fire disabled).
        syndicate_id: u8,
        /// Independent health pool separate from `loyalist_squad_hp`.
        personal_hp: u32,
        /// Gold bounty awaiting Loyalists who neutralize this member.
        bounty_gold: u32,
        /// Member's contribution to the syndicate's pooled heist stash.
        stash_value: u32,
    },
}

/// Public coarse-grained suspicion bucket exposed without leaking exact covert values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspicionTier {
    /// Suspicion `0..=24`: indistinguishable from a calm teammate.
    Calm,
    /// Suspicion `25..=59`: occasional shifty glances and missing scraps.
    Shifty,
    /// Suspicion `60..=99`: loudly rattling cans; table suspects foul play.
    RattlingCans,
    /// Suspicion `100+`: caught red-handed and pending/triggering unmask.
    CaughtRedHanded,
}

impl SuspicionTier {
    /// Maps an exact suspicion score to its coarse public tier.
    #[must_use]
    pub const fn from_suspicion(suspicion: u8) -> Self {
        match suspicion {
            0..=24 => Self::Calm,
            25..=59 => Self::Shifty,
            60..=99 => Self::RattlingCans,
            100..=u8::MAX => Self::CaughtRedHanded,
        }
    }
}

/// Status of the planar raid boss evaluated alongside PvPvE victory conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BossStatus {
    /// Raid boss is still active on the field.
    Alive,
    /// Raid boss has been defeated by the squad.
    Defeated,
}

/// Terminal or ongoing outcome of a PvPvE betrayal raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvPvEOutcome {
    /// Neither extraction, boss defeat, nor squad wipe has occurred yet.
    Ongoing,
    /// Loyalists defeated the raid boss before any raccoon extracted.
    LoyalistVictory,
    /// One overt raccoon or Trash Syndicate extracted with the target stash.
    RaccoonHeistVictory {
        /// Sorted list of winning raccoon seat IDs.
        winners: Vec<PlayerId>,
    },
    /// The Loyalist squad HP reached zero before defeating the boss.
    BossWipeDefeat,
}
