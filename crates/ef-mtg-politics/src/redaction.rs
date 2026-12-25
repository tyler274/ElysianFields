//! Authoritative server hidden-information redaction for multiplayer seats.

use std::collections::BTreeSet;

use ef_mtg_rules::{GameState, ObjectId, PlayerId, PlayerStatus, ZoneKind};
use serde::{Deserialize, Serialize};

/// Either publicly visible object IDs or a redacted card count only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactedZoneView {
    /// Viewer is allowed to see every object ID in this zone.
    Public(Vec<ObjectId>),
    /// Zone contents are hidden; only the card count is revealed.
    HiddenCount(usize),
}

/// Seat-redacted projection of a single player's state and zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedPlayerView {
    /// Player identifier represented by this view.
    pub player: PlayerId,
    /// Player's public life total.
    pub life: i32,
    /// Player's active or eliminated status.
    pub status: PlayerStatus,
    /// Hand: `Public` only for the viewing seat; `HiddenCount` for opponents.
    pub hand: RedactedZoneView,
    /// Library: strictly `HiddenCount` so library order and cards never leak.
    pub library: RedactedZoneView,
    /// Graveyard: always `Public`.
    pub graveyard: RedactedZoneView,
    /// Exile: always `Public`.
    pub exile: RedactedZoneView,
    /// Command zone: always `Public`.
    pub command: RedactedZoneView,
}

/// Complete seat-specific snapshot safe to transmit to `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedGameView {
    /// Seat receiving this redacted view.
    pub viewer: PlayerId,
    /// Current active player.
    pub active_player: PlayerId,
    /// Current priority holder, if any.
    pub priority_player: Option<PlayerId>,
    /// Shared LIFO stack object IDs (top to bottom).
    pub stack: Vec<ObjectId>,
    /// Shared battlefield permanent object IDs in deterministic order.
    pub battlefield: Vec<ObjectId>,
    /// Per-player views in deterministic [`PlayerId`] order.
    pub players: Vec<RedactedPlayerView>,
}

/// Projects an authoritative [`GameState`] into a seat-safe [`RedactedGameView`].
///
/// Visibility invariants:
/// - `viewer`'s own hand is [`RedactedZoneView::Public`].
/// - Every opponent's hand is strictly [`RedactedZoneView::HiddenCount`].
/// - Every library (including `viewer`'s own, per CR 401.2) is strictly [`RedactedZoneView::HiddenCount`].
/// - Battlefield, stack, graveyards, exile, and command zones remain public.
#[must_use]
pub fn redact_for_seat(state: &GameState, viewer: PlayerId) -> RedactedGameView {
    let mut stack = Vec::new();
    let mut seen_stack = BTreeSet::new();
    for item in state.stack.iter_top_down() {
        if seen_stack.insert(item.id) {
            stack.push(item.id);
        }
    }
    for zone in state.zones.values() {
        if zone.kind() == ZoneKind::Stack {
            for &object_id in zone.objects() {
                if seen_stack.insert(object_id) {
                    stack.push(object_id);
                }
            }
        }
    }

    let mut battlefield = Vec::new();
    let mut seen_battlefield = BTreeSet::new();
    for zone in state.zones.values() {
        if zone.kind() == ZoneKind::Battlefield {
            for &object_id in zone.objects() {
                if seen_battlefield.insert(object_id) {
                    battlefield.push(object_id);
                }
            }
        }
    }
    for &object_id in state.permanents.keys() {
        if seen_battlefield.insert(object_id) {
            battlefield.push(object_id);
        }
    }

    let players = state
        .players
        .iter()
        .map(|(&player_id, player_state)| {
            let hand_ids = collect_player_zone(state, player_id, ZoneKind::Hand, false);
            let library_ids = collect_player_zone(state, player_id, ZoneKind::Library, false);
            let graveyard_ids = collect_player_zone(state, player_id, ZoneKind::Graveyard, false);
            let exile_ids = collect_player_zone(state, player_id, ZoneKind::Exile, true);
            let command_ids = collect_player_zone(state, player_id, ZoneKind::Command, true);

            let hand = if player_id == viewer {
                RedactedZoneView::Public(hand_ids)
            } else {
                RedactedZoneView::HiddenCount(hand_ids.len())
            };
            let library = RedactedZoneView::HiddenCount(library_ids.len());

            RedactedPlayerView {
                player: player_id,
                life: player_state.life,
                status: player_state.status,
                hand,
                library,
                graveyard: RedactedZoneView::Public(graveyard_ids),
                exile: RedactedZoneView::Public(exile_ids),
                command: RedactedZoneView::Public(command_ids),
            }
        })
        .collect();

    RedactedGameView {
        viewer,
        active_player: state.turn_order.active_player(),
        priority_player: state.priority.holder(),
        stack,
        battlefield,
        players,
    }
}

fn collect_player_zone(
    state: &GameState,
    player_id: PlayerId,
    kind: ZoneKind,
    include_shared_unowned: bool,
) -> Vec<ObjectId> {
    let mut ids = Vec::new();
    for zone in state.zones.values() {
        if zone.kind() != kind {
            continue;
        }
        let matches_owner = zone.owner() == Some(player_id);
        let matches_shared = include_shared_unowned && zone.owner().is_none();
        if matches_owner || matches_shared {
            ids.extend_from_slice(zone.objects());
        }
    }
    ids
}
