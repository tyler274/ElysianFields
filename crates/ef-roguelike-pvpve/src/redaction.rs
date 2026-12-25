//! Fog-of-war seat redaction for PvPvE Trashy Raccoon betrayal raids.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::allegiance::{Allegiance, BetrayalLobbyRule, BetrayalMode, SuspicionTier};
use crate::state::PvPvERaidState;

/// Seat-redacted projection of a single player's allegiance.
///
/// Loyalists never observe another player's `CovertRaccoon` status, exact `suspicion`,
/// `stolen_gold`, or `contraband_curios`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactedAllegianceView {
    /// Shown for any true Loyalist or any covert raccoon viewed by another seat.
    LoyalistOrUnproven {
        /// Coarse suspicion band only (never the exact integer score).
        suspicion_tier: SuspicionTier,
    },
    /// Shown strictly to the covert raccoon viewing its own seat.
    SelfCovertRaccoon {
        /// Exact hidden suspicion score.
        suspicion: u8,
        /// Coarse suspicion band visible to the rest of the table.
        suspicion_tier: SuspicionTier,
        /// Exact stolen gold amassed covertly.
        stolen_gold: u32,
        /// Unplanted contraband curios held privately.
        contraband_curios: Vec<String>,
    },
    /// Public projection for an unmasked or self-declared overt raccoon.
    PublicOvertRaccoon {
        /// Detached personal HP pool.
        personal_hp: u32,
        /// Public bounty offered to Loyalists.
        bounty_gold: u32,
        /// Declared betrayal stance.
        mode: BetrayalMode,
        /// Public heist stash total.
        stash_value: u32,
    },
    /// Public projection for a Trash Syndicate member.
    PublicSyndicate {
        /// Shared syndicate identifier.
        syndicate_id: u8,
        /// Detached personal HP pool.
        personal_hp: u32,
        /// Public bounty offered to Loyalists.
        bounty_gold: u32,
        /// Public contribution to the syndicate stash.
        stash_value: u32,
    },
}

/// Complete fog-of-war snapshot safe to deliver to `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedPvPvEView {
    /// Seat receiving this redacted view.
    pub viewer: PlayerId,
    /// Active lobby betrayal rule.
    pub lobby_rule: BetrayalLobbyRule,
    /// Public shared party gold pool.
    pub shared_loot_gold: u32,
    /// Public shared Loyalist HP pool.
    pub loyalist_squad_hp: u32,
    /// Public table chaos meter.
    pub chaos_meter: u32,
    /// Cumulative compensation paid after false accusations.
    pub table_compensation_paid: u32,
    /// Per-seat redacted allegiance views in deterministic `PlayerId` order.
    pub seats: BTreeMap<PlayerId, RedactedAllegianceView>,
    /// Negative curios planted specifically on `viewer` (never exposing other seats).
    pub own_planted_curios: Vec<String>,
    /// Public presentation cues already fired.
    pub emitted_cues: Vec<String>,
}

/// Projects an authoritative [`PvPvERaidState`] into a seat-safe [`RedactedPvPvEView`].
#[must_use]
pub fn redact_pvpve_for_seat(state: &PvPvERaidState, viewer: PlayerId) -> RedactedPvPvEView {
    let seats = state
        .seats
        .iter()
        .map(|(&player, allegiance)| {
            let projected = match allegiance {
                Allegiance::Loyalist => RedactedAllegianceView::LoyalistOrUnproven {
                    suspicion_tier: SuspicionTier::Calm,
                },
                Allegiance::CovertRaccoon {
                    suspicion,
                    stolen_gold,
                    contraband_curios,
                } => {
                    if player == viewer {
                        RedactedAllegianceView::SelfCovertRaccoon {
                            suspicion: *suspicion,
                            suspicion_tier: SuspicionTier::from_suspicion(*suspicion),
                            stolen_gold: *stolen_gold,
                            contraband_curios: contraband_curios.clone(),
                        }
                    } else {
                        RedactedAllegianceView::LoyalistOrUnproven {
                            suspicion_tier: SuspicionTier::from_suspicion(*suspicion),
                        }
                    }
                }
                Allegiance::OvertRaccoon {
                    personal_hp,
                    bounty_gold,
                    stash_value,
                    mode,
                } => RedactedAllegianceView::PublicOvertRaccoon {
                    personal_hp: *personal_hp,
                    bounty_gold: *bounty_gold,
                    mode: *mode,
                    stash_value: *stash_value,
                },
                Allegiance::RaccoonSyndicate {
                    syndicate_id,
                    personal_hp,
                    bounty_gold,
                    stash_value,
                } => RedactedAllegianceView::PublicSyndicate {
                    syndicate_id: *syndicate_id,
                    personal_hp: *personal_hp,
                    bounty_gold: *bounty_gold,
                    stash_value: *stash_value,
                },
            };
            (player, projected)
        })
        .collect();

    let own_planted_curios = state
        .planted_curios
        .iter()
        .filter_map(|(victim, curio_id)| {
            if *victim == viewer {
                Some(curio_id.clone())
            } else {
                None
            }
        })
        .collect();

    RedactedPvPvEView {
        viewer,
        lobby_rule: state.lobby_rule,
        shared_loot_gold: state.shared_loot_gold,
        loyalist_squad_hp: state.loyalist_squad_hp,
        chaos_meter: state.chaos_meter,
        table_compensation_paid: state.table_compensation_paid,
        seats,
        own_planted_curios,
        emitted_cues: state.emitted_cues.clone(),
    }
}
