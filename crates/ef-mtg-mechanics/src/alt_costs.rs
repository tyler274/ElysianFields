//! Alternate casting costs and special casting zones:
//! Kicker (CR 702.33), Flashback (CR 702.34), Escape (CR 702.138),
//! Foretell (CR 702.143), and Adventure (CR 715).

use std::collections::BTreeSet;

use ef_mtg_rules::{ManaCost, ManaPool, ObjectId, PlayerId, ZoneKind};
use serde::{Deserialize, Serialize};

use crate::error::MechanicError;

/// Comprehensive Rules citation for Kicker.
pub const RULE_KICKER: &str = "CR 702.33";
/// Comprehensive Rules citation for Flashback.
pub const RULE_FLASHBACK: &str = "CR 702.34";
/// Comprehensive Rules citation for Escape.
pub const RULE_ESCAPE: &str = "CR 702.138";
/// Comprehensive Rules citation for Foretell.
pub const RULE_FORETELL: &str = "CR 702.143";
/// Comprehensive Rules citation for Adventure.
pub const RULE_ADVENTURE: &str = "CR 715";

/// Supported alternate and additional casting cost definitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AltCostKind {
    /// Additional kicker cost (CR 702.33).
    Kicker(ManaCost),
    /// Alternate cost to cast a spell from the graveyard, exiling it on leaving the stack (CR 702.34).
    Flashback(ManaCost),
    /// Alternate cost to cast from the graveyard while exiling `exile_count` other cards (CR 702.138).
    Escape {
        /// Mana cost paid to escape.
        cost: ManaCost,
        /// Number of other graveyard cards that must be exiled.
        exile_count: usize,
    },
    /// Special action to exile face-down and cast on a later turn for `cast_cost` (CR 702.143).
    Foretell {
        /// Cost to exile face-down from hand (typically `{2}`).
        foretell_cost: ManaCost,
        /// Alternate cost to cast from exile on a later turn.
        cast_cost: ManaCost,
    },
    /// Adventure spell half exiled on resolution so the creature half may be cast from exile (CR 715).
    Adventure {
        /// Cost of the instant/sorcery Adventure half.
        adventure_cost: ManaCost,
        /// Cost of the creature/permanent half cast from exile.
        creature_cost: ManaCost,
    },
}

/// Destination zone when a spell cast via an alternate mechanic finishes resolving or leaves the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastDestination {
    /// Normal graveyard placement.
    Graveyard,
    /// Exiled instead of going to the graveyard (Flashback, Adventure spell half).
    Exile,
    /// Resolves onto the battlefield (Escape permanent, Adventure creature half).
    Battlefield,
}

/// State snapshot for a card exiled face-down via Foretell (CR 702.143).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForetoldCardState {
    /// Card object identifier.
    pub object_id: ObjectId,
    /// Owner/controller who foretold the card.
    pub controller: PlayerId,
    /// Turn number on which the card was foretold.
    pub foretold_turn: u32,
    /// Foretell cast cost payable on a later turn.
    pub cast_cost: ManaCost,
    /// Whether the card is currently face-down in exile.
    pub face_down: bool,
}

/// State snapshot for an Adventure card moving between hand, exile-on-adventure, and battlefield (CR 715).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdventureCardState {
    /// Card object identifier.
    pub object_id: ObjectId,
    /// Controller of the card.
    pub controller: PlayerId,
    /// Whether the card is currently exiled on an adventure and eligible to cast its creature half.
    pub on_adventure: bool,
    /// Mana cost of the Adventure half.
    pub adventure_cost: ManaCost,
    /// Mana cost of the creature half.
    pub creature_cost: ManaCost,
}

/// Outcome of validating and paying an alternate/special-zone cast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AltCastOutcome {
    /// Object identifier of the cast spell.
    pub object_id: ObjectId,
    /// Zone from which the spell was cast.
    pub source_zone: ZoneKind,
    /// Expected destination zone on resolution or leaving the stack.
    pub destination: CastDestination,
    /// Remaining mana pool after payment.
    pub remaining_mana: ManaPool,
    /// Other graveyard cards exiled as part of an Escape cost.
    pub exiled_graveyard_cards: Vec<ObjectId>,
    /// Comprehensive Rules citation.
    pub rule: String,
}

/// Pays a spell's base cost together with its Kicker additional cost (CR 702.33).
pub fn pay_kicker_cost(
    object_id: ObjectId,
    base_cost: &ManaCost,
    alt: &AltCostKind,
    pool: &ManaPool,
) -> Result<ManaPool, MechanicError> {
    let AltCostKind::Kicker(kicker_cost) = alt else {
        return Err(MechanicError::InvalidAltCostKind {
            object_id,
            reason: "expected Kicker cost".to_owned(),
        });
    };

    let mut combined_symbols = base_cost.symbols.clone();
    combined_symbols.extend_from_slice(&kicker_cost.symbols);
    let combined = ManaCost::new(combined_symbols);

    let mut remaining = *pool;
    remaining
        .spend_cost(&combined)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("kicker {object_id}"),
            reason: err.to_string(),
        })?;
    Ok(remaining)
}

/// Returns the mandatory exile destination when a Flashback spell leaves the stack (CR 702.34a).
#[must_use]
pub const fn flashback_leave_stack_destination() -> CastDestination {
    CastDestination::Exile
}

/// Casts a spell from the graveyard using Flashback (CR 702.34).
pub fn cast_with_flashback(
    object_id: ObjectId,
    current_zone: ZoneKind,
    alt: &AltCostKind,
    pool: &ManaPool,
) -> Result<AltCastOutcome, MechanicError> {
    let AltCostKind::Flashback(cost) = alt else {
        return Err(MechanicError::InvalidAltCostKind {
            object_id,
            reason: "expected Flashback cost".to_owned(),
        });
    };
    if current_zone != ZoneKind::Graveyard {
        return Err(MechanicError::InvalidZoneForAltCast {
            object_id,
            expected: ZoneKind::Graveyard,
            actual: current_zone,
        });
    }

    let mut remaining = *pool;
    remaining
        .spend_cost(cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("flashback {object_id}"),
            reason: err.to_string(),
        })?;

    Ok(AltCastOutcome {
        object_id,
        source_zone: ZoneKind::Graveyard,
        destination: flashback_leave_stack_destination(),
        remaining_mana: remaining,
        exiled_graveyard_cards: Vec::new(),
        rule: RULE_FLASHBACK.to_owned(),
    })
}

/// Casts a card from the graveyard using Escape by paying mana and exiling `exile_count` other cards (CR 702.138).
pub fn cast_with_escape(
    object_id: ObjectId,
    current_zone: ZoneKind,
    alt: &AltCostKind,
    graveyard_cards: &[ObjectId],
    destination: CastDestination,
    pool: &ManaPool,
) -> Result<AltCastOutcome, MechanicError> {
    let AltCostKind::Escape { cost, exile_count } = alt else {
        return Err(MechanicError::InvalidAltCostKind {
            object_id,
            reason: "expected Escape cost".to_owned(),
        });
    };
    if current_zone != ZoneKind::Graveyard {
        return Err(MechanicError::InvalidZoneForAltCast {
            object_id,
            expected: ZoneKind::Graveyard,
            actual: current_zone,
        });
    }

    // Deduplicate graveyard cards in first-seen order so the same ObjectId can never
    // be counted or exiled twice to satisfy Escape (CR 702.138).
    let mut seen = BTreeSet::new();
    let candidates: Vec<ObjectId> = graveyard_cards
        .iter()
        .copied()
        .filter(|&id| id != object_id && seen.insert(id))
        .collect();
    if candidates.len() < *exile_count {
        return Err(MechanicError::InsufficientGraveyardCards {
            required: *exile_count,
            available: candidates.len(),
        });
    }

    let mut remaining = *pool;
    remaining
        .spend_cost(cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("escape {object_id}"),
            reason: err.to_string(),
        })?;

    let exiled_graveyard_cards = candidates.into_iter().take(*exile_count).collect();

    Ok(AltCastOutcome {
        object_id,
        source_zone: ZoneKind::Graveyard,
        destination,
        remaining_mana: remaining,
        exiled_graveyard_cards,
        rule: RULE_ESCAPE.to_owned(),
    })
}

/// Exiles a card face-down from hand via the Foretell special action (CR 702.143a).
pub fn foretell_from_hand(
    object_id: ObjectId,
    controller: PlayerId,
    current_zone: ZoneKind,
    current_turn: u32,
    alt: &AltCostKind,
    pool: &ManaPool,
) -> Result<(ForetoldCardState, ManaPool), MechanicError> {
    let AltCostKind::Foretell {
        foretell_cost,
        cast_cost,
    } = alt
    else {
        return Err(MechanicError::InvalidAltCostKind {
            object_id,
            reason: "expected Foretell cost".to_owned(),
        });
    };
    if current_zone != ZoneKind::Hand {
        return Err(MechanicError::InvalidZoneForAltCast {
            object_id,
            expected: ZoneKind::Hand,
            actual: current_zone,
        });
    }

    let mut remaining = *pool;
    remaining
        .spend_cost(foretell_cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("foretell {object_id}"),
            reason: err.to_string(),
        })?;

    Ok((
        ForetoldCardState {
            object_id,
            controller,
            foretold_turn: current_turn,
            cast_cost: cast_cost.clone(),
            face_down: true,
        },
        remaining,
    ))
}

/// Casts a previously foretold card from exile on a later turn (CR 702.143a).
///
/// Blocks casting on the same turn the card was foretold (`current_turn <= foretold_turn`).
pub fn cast_foretold(
    state: &ForetoldCardState,
    current_turn: u32,
    destination: CastDestination,
    pool: &ManaPool,
) -> Result<AltCastOutcome, MechanicError> {
    if !state.face_down {
        return Err(MechanicError::InvalidAltCostKind {
            object_id: state.object_id,
            reason: "foretold card must be face-down in exile".to_owned(),
        });
    }
    if current_turn <= state.foretold_turn {
        return Err(MechanicError::ForetellSameTurnBlocked {
            object_id: state.object_id,
            foretold_turn: state.foretold_turn,
            current_turn,
        });
    }

    let mut remaining = *pool;
    remaining
        .spend_cost(&state.cast_cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("cast foretold {}", state.object_id),
            reason: err.to_string(),
        })?;

    Ok(AltCastOutcome {
        object_id: state.object_id,
        source_zone: ZoneKind::Exile,
        destination,
        remaining_mana: remaining,
        exiled_graveyard_cards: Vec::new(),
        rule: RULE_FORETELL.to_owned(),
    })
}

/// Casts the Adventure instant/sorcery half from hand and exiles it on an adventure (CR 715.3d).
pub fn cast_adventure_half(
    state: &mut AdventureCardState,
    current_zone: ZoneKind,
    pool: &ManaPool,
) -> Result<AltCastOutcome, MechanicError> {
    if current_zone != ZoneKind::Hand {
        return Err(MechanicError::InvalidZoneForAltCast {
            object_id: state.object_id,
            expected: ZoneKind::Hand,
            actual: current_zone,
        });
    }
    if state.on_adventure {
        return Err(MechanicError::AlreadyOnAdventure {
            object_id: state.object_id,
        });
    }

    let mut remaining = *pool;
    remaining.spend_cost(&state.adventure_cost).map_err(|err| {
        MechanicError::ManaPaymentFailed {
            context: format!("adventure half {}", state.object_id),
            reason: err.to_string(),
        }
    })?;

    state.on_adventure = true;

    Ok(AltCastOutcome {
        object_id: state.object_id,
        source_zone: ZoneKind::Hand,
        destination: CastDestination::Exile,
        remaining_mana: remaining,
        exiled_graveyard_cards: Vec::new(),
        rule: RULE_ADVENTURE.to_owned(),
    })
}

/// Casts the creature/permanent half of an Adventure card from exile (CR 715.3d).
pub fn cast_creature_from_adventure(
    state: &mut AdventureCardState,
    pool: &ManaPool,
) -> Result<AltCastOutcome, MechanicError> {
    if !state.on_adventure {
        return Err(MechanicError::NotOnAdventure {
            object_id: state.object_id,
        });
    }

    let mut remaining = *pool;
    remaining
        .spend_cost(&state.creature_cost)
        .map_err(|err| MechanicError::ManaPaymentFailed {
            context: format!("adventure creature {}", state.object_id),
            reason: err.to_string(),
        })?;

    state.on_adventure = false;

    Ok(AltCastOutcome {
        object_id: state.object_id,
        source_zone: ZoneKind::Exile,
        destination: CastDestination::Battlefield,
        remaining_mana: remaining,
        exiled_graveyard_cards: Vec::new(),
        rule: RULE_ADVENTURE.to_owned(),
    })
}
