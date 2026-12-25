//! Astral Express Parlor Car diegetic hub station descriptors and gating rules.

use ef_roguelike_core::MAX_THRESHOLD_PROTOCOL;
use ef_roguelike_pvpve::BetrayalLobbyRule;
use ef_story_duel::find_encounter;
use serde::{Deserialize, Serialize};

use crate::progression::{CANONICAL_ACT_SLOT_COUNT, CampaignState, WorldArc};

/// Physical stations arranged around the Astral Express Parlor Car hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParlorCarStation {
    /// Inlaid brass duel table launching story duels and Commander pods.
    DuelTable,
    /// Panoramic observation window raising the 3D Stage3D theater proscenium.
    Stage3dProjector,
    /// Divergent / Simulated Universe terminal for solo and co-op expeditions.
    DivergentUniverseTerminal,
    /// Curio workbench applying campaign-scoped deck-modification anomalies.
    DeckWorkbench,
    /// Spoiler-firewalled Express Data Bank and *Ars Arcanum* primer console.
    DataBankArsArcanum,
    /// Dormant sealed cartridge slot permanently decoupled from external apps.
    DormantClinicCartridgeSlot,
}

/// Access policy governing whether a Parlor Car station can be opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationAccess {
    /// Station is open and interactive.
    Available,
    /// Station is temporarily gated by campaign progress.
    Locked {
        /// Human-readable unlock condition shown in the hub UI.
        reason: String,
    },
    /// Station is intentionally inert with zero runtime or persistence links.
    DormantDecoupled,
}

/// Descriptor for one physical Parlor Car station.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationDescriptor {
    /// Station identifier.
    pub station: ParlorCarStation,
    /// Diegetic display label.
    pub label: String,
    /// Current availability state.
    pub access: StationAccess,
    /// Context note explaining the target mode and active rules constraints.
    pub target_mode_note: String,
}

/// Snapshot of the Parlor Car hub derived from the current [`CampaignState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParlorCarHubState {
    /// Ordered descriptors for all six Parlor Car stations.
    pub stations: Vec<StationDescriptor>,
    /// Currently focused station.
    pub active_station: ParlorCarStation,
}

/// Builds the Parlor Car hub state for the given campaign progress.
///
/// [`ParlorCarStation::DormantClinicCartridgeSlot`] is unconditionally emitted
/// with [`StationAccess::DormantDecoupled`] regardless of campaign completion.
#[must_use]
pub fn build_parlor_car_hub(state: &CampaignState) -> ParlorCarHubState {
    let duel_note = match state
        .current_world
        .default_encounter_id()
        .and_then(find_encounter)
    {
        Some(encounter) => format!(
            "Story duel ready: `{}` (aspect: {}).",
            encounter.encounter_id, state.active_aspect
        ),
        None => format!(
            "World arc `{}` active (set `{}`, aspect: {}).",
            state.current_world,
            state.current_world.set_code(),
            state.active_aspect
        ),
    };

    let du_access = if state
        .completed_worlds
        .contains(&WorldArc::HertaSpaceStation)
    {
        StationAccess::Available
    } else {
        StationAccess::Locked {
            reason: "Complete Herta Space Station to power the Divergent Universe terminal."
                .to_owned(),
        }
    };

    let firewall_status = if state.completed_worlds.contains(&WorldArc::Planarcadia) {
        "Unlocked (Director's Marginalia toggle available)."
    } else {
        "Strict (Books 1-4B late-arc identity firewall active)."
    };

    let stations = vec![
        StationDescriptor {
            station: ParlorCarStation::DuelTable,
            label: "Lounge Duel Table".to_owned(),
            access: StationAccess::Available,
            target_mode_note: duel_note,
        },
        StationDescriptor {
            station: ParlorCarStation::Stage3dProjector,
            label: "Observation Window Theater".to_owned(),
            access: StationAccess::Available,
            target_mode_note: format!(
                "{}/{} Stage3D act slots unlocked.",
                state.total_stage3d_acts_unlocked, CANONICAL_ACT_SLOT_COUNT
            ),
        },
        StationDescriptor {
            station: ParlorCarStation::DivergentUniverseTerminal,
            label: "Divergent Universe Terminal".to_owned(),
            access: du_access,
            target_mode_note: format!(
                "Threshold Protocol 0..={MAX_THRESHOLD_PROTOCOL}; default lobby rule: {:?}.",
                BetrayalLobbyRule::PureCoOpOnly
            ),
        },
        StationDescriptor {
            station: ParlorCarStation::DeckWorkbench,
            label: "Curio Workbench".to_owned(),
            access: StationAccess::Available,
            target_mode_note: format!(
                "Campaign-scoped anomalies for set `{}` (stripped from standard Commander pods).",
                state.current_world.set_code()
            ),
        },
        StationDescriptor {
            station: ParlorCarStation::DataBankArsArcanum,
            label: "Data Bank & Ars Arcanum".to_owned(),
            access: StationAccess::Available,
            target_mode_note: format!("Spoiler Firewall: {firewall_status}"),
        },
        StationDescriptor {
            station: ParlorCarStation::DormantClinicCartridgeSlot,
            label: "Sealed Archive Terminal".to_owned(),
            access: StationAccess::DormantDecoupled,
            target_mode_note:
                "No cartridge mounted; permanently decoupled with zero external runtime or persistence links."
                    .to_owned(),
        },
    ];

    ParlorCarHubState {
        stations,
        active_station: ParlorCarStation::DuelTable,
    }
}

/// Looks up a station descriptor by [`ParlorCarStation`] identifier.
#[must_use]
pub fn find_station(
    hub: &ParlorCarHubState,
    station: ParlorCarStation,
) -> Option<&StationDescriptor> {
    hub.stations.iter().find(|entry| entry.station == station)
}
