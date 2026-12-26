//! Deterministic showcase snapshot helper for MCP / CLI integration.

use serde::{Deserialize, Serialize};

use crate::emote::EmoteKind;
use crate::flight::FlightKind;
use crate::phase_rail::{AutoPassMode, PhaseRailStep, StopPinScope};
use crate::state::TurnPhaseCinemaState;

/// Compact summary returned by `showcase_turn_phase_cinema_ux`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnPhaseCinemaShowcase {
    pub phase_step_count: usize,
    pub active_step: PhaseRailStep,
    pub next_meaningful_stop: Option<PhaseRailStep>,
    pub active_banner_headline: Option<String>,
    pub active_flight_count: usize,
    pub active_popout_count: usize,
    pub emote_catalog_count: usize,
    pub visible_emote_count: usize,
    pub rate_limited_count: u64,
    pub digest_hex: String,
}

/// Builds a deterministic end-to-end showcase snapshot exercising all four UX subsystems.
#[must_use]
pub fn showcase_turn_phase_cinema_ux() -> TurnPhaseCinemaShowcase {
    let mut state = TurnPhaseCinemaState::new(3, 0, 0, PhaseRailStep::Main1, false);
    state
        .phase_rail
        .set_stop_pin(0, PhaseRailStep::EndStep, StopPinScope::OwnTurn, true);
    state.phase_rail.set_stop_pin(
        1,
        PhaseRailStep::BeginCombat,
        StopPinScope::OpponentTurn,
        true,
    );
    state
        .phase_rail
        .set_auto_pass(0, AutoPassMode::PassUntilResponse);

    let _ = state.trigger_turn_banner(0, 0, "Stelle", 3);
    let _ = state.trigger_commander_cast("Kafka, Stellaron Orchestrator", 2);
    let _ = state.motion.spawn_flight(
        "cmd-kafka-001",
        "Kafka, Stellaron Orchestrator",
        0,
        FlightKind::CommandZoneToStack,
    );
    let _ = state.motion.spawn_trigger_popout(
        "perm-herta-007",
        "Herta, Space Station Prodigy",
        1,
        "Time to twirl! Deal 1 damage to each creature.",
        0,
        1_800,
    );

    let _ = state.emotes.send_emote(0, EmoteKind::Hello, 100);
    let _ = state
        .emotes
        .send_emote(1, EmoteKind::WatchTheTrashPanda, 200);
    let _ = state.advance_clock_ms(250);

    TurnPhaseCinemaShowcase {
        phase_step_count: PhaseRailStep::ALL.len(),
        active_step: state.phase_rail.active_step,
        next_meaningful_stop: state
            .phase_rail
            .next_meaningful_stop(0)
            .map(|stop| stop.step),
        active_banner_headline: state
            .banners
            .active_banner()
            .map(|banner| banner.headline.clone()),
        active_flight_count: state.motion.flights.len(),
        active_popout_count: state.motion.popouts.len(),
        emote_catalog_count: EmoteKind::ALL.len(),
        visible_emote_count: state.emotes.visible_emotes(state.clock_ms).len(),
        rate_limited_count: state.emotes.rate_limited_count,
        digest_hex: state.digest_hex(),
    }
}

/// Serializes `showcase_turn_phase_cinema_ux()` as deterministic pretty JSON.
#[must_use]
pub fn showcase_turn_phase_cinema_ux_json() -> String {
    serde_json::to_string_pretty(&showcase_turn_phase_cinema_ux()).unwrap_or_default()
}
