//! Strict spectator hidden-information redaction.
//!
//! Converts an authoritative [`CommanderLiveSession`] into a [`SpectatorTableSnapshot`]
//! that structurally omits every player's hand identities, library contents/order, and
//! private `legal_actions`.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{CommanderDeckBlueprint, CommanderLiveSession};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_mtg_deckbuilder::{DeckEntry, DeckList, DeckSection};
use ef_mtg_rules::PlayerId;

use crate::protocol::{
    AutoYieldMode, SeatDecklistView, SpectatorCardView, SpectatorSeatView, SpectatorTableSnapshot,
};
use crate::room::RoomSeat;

/// Returns the total active card count of a [`DeckList`] (`commander + companion + deck`).
#[must_use]
pub fn deck_list_total_cards(deck: &DeckList) -> usize {
    deck.commander_count()
        .saturating_add(deck.total_in_section(DeckSection::Companion))
        .saturating_add(deck.mainboard_count())
}

/// Converts a starter [`CommanderDeckBlueprint`] into a canonical deterministic [`DeckList`].
#[must_use]
pub fn blueprint_to_deck_list(blueprint: &CommanderDeckBlueprint) -> DeckList {
    let mut grouped_main: BTreeMap<String, u32> = BTreeMap::new();
    for card in &blueprint.main_deck {
        grouped_main
            .entry(card.name.clone())
            .and_modify(|qty| *qty = qty.saturating_add(1))
            .or_insert(1);
    }

    let deck = grouped_main
        .into_iter()
        .map(|(name, qty)| DeckEntry::new(qty, name))
        .collect();

    DeckList {
        name: Some(blueprint.name.clone()),
        commander: vec![DeckEntry::new(1, blueprint.commander.name.clone())],
        companion: Vec::new(),
        deck,
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    }
}

/// Extracts a trimmed, non-empty custom deck name from an optional submitted decklist.
#[must_use]
pub fn custom_deck_name_trimmed(submitted_deck: Option<&DeckList>) -> Option<String> {
    submitted_deck
        .and_then(|d| d.name.as_deref())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
}

/// Projects a single seat's decklist according to `visibility` and `viewer_seat`.
///
/// - **Owner (`viewer_seat == Some(seat)`)**: always sees `custom_deck_name` and `visible_decklist`.
/// - **Non-owning players & spectators**:
///   - `Closed`: `custom_deck_name: None`, `visible_decklist: None`, `decklist_redacted: true`.
///   - `Open`: full validated `DeckList` exposed with `decklist_redacted: false`.
#[must_use]
pub fn project_seat_decklist_view(
    seat: &RoomSeat,
    visibility: DecklistVisibility,
    viewer_seat: Option<u8>,
) -> SeatDecklistView {
    let is_owner = viewer_seat == Some(seat.seat);
    let allow_inspect = is_owner || visibility == DecklistVisibility::Open;
    if allow_inspect {
        SeatDecklistView {
            seat: seat.seat,
            player_name: seat.player_name.clone(),
            deck_validated: seat.deck_validated,
            deck_card_count: seat.deck_card_count,
            custom_deck_name: custom_deck_name_trimmed(seat.submitted_deck.as_ref()),
            decklist_redacted: false,
            visible_decklist: Some(seat.active_deck_list()),
        }
    } else {
        SeatDecklistView {
            seat: seat.seat,
            player_name: seat.player_name.clone(),
            deck_validated: seat.deck_validated,
            deck_card_count: seat.deck_card_count,
            custom_deck_name: None,
            decklist_redacted: true,
            visible_decklist: None,
        }
    }
}

/// Builds a strictly redacted public table snapshot suitable for spectators.
///
/// Even though `CommanderLiveSession::snapshot_for` requires a viewer seat internally,
/// this builder discards `viewer_hand`, `viewer_library_count`, and `legal_actions`
/// completely and copies only public zones and aggregate counts.
#[must_use]
pub fn build_spectator_snapshot(
    session: &CommanderLiveSession,
    effective_ruleset_hash: u64,
    clocks_ms: &[(u8, u64)],
    auto_yields: &[(u8, AutoYieldMode)],
    auto_pass_no_moves: &[(u8, bool)],
) -> Option<SpectatorTableSnapshot> {
    let reference_seat = session.seat_ids().into_iter().next()?;
    let base = session.snapshot_for(reference_seat).ok()?;

    let mut public_object_ids = BTreeSet::new();
    let seats = base
        .seats
        .into_iter()
        .map(|s| {
            let seat_idx = u8::try_from(s.player.0).unwrap_or(u8::MAX);
            let remaining_clock_ms = clocks_ms
                .iter()
                .find(|(idx, _)| *idx == seat_idx)
                .map_or(0, |(_, ms)| *ms);
            let auto_yield = auto_yields
                .iter()
                .find(|(idx, _)| *idx == seat_idx)
                .map_or(AutoYieldMode::None, |(_, mode)| *mode);
            let auto_pass_no_moves = auto_pass_no_moves
                .iter()
                .find(|(idx, _)| *idx == seat_idx)
                .is_none_or(|(_, enabled)| *enabled);

            for card in s
                .battlefield
                .iter()
                .chain(s.graveyard.iter())
                .chain(s.command_zone.iter())
            {
                let _ = public_object_ids.insert(card.object_id.0);
            }

            SpectatorSeatView {
                player: s.player,
                display_name: s.display_name,
                role: s.role,
                deck_id: s.deck_id,
                life: s.life,
                poison_counters: s.poison_counters,
                status: s.status,
                hand_count: s.hand_count,
                library_count: s.library_count,
                graveyard_count: s.graveyard_count,
                graveyard: s
                    .graveyard
                    .into_iter()
                    .map(SpectatorCardView::from)
                    .collect(),
                battlefield: s
                    .battlefield
                    .into_iter()
                    .map(SpectatorCardView::from)
                    .collect(),
                command_zone: s
                    .command_zone
                    .into_iter()
                    .map(SpectatorCardView::from)
                    .collect(),
                commander_tax: s.commander_tax,
                mana_pool: s.mana_pool,
                land_drops_used: s.land_drops_used,
                max_land_drops: s.max_land_drops,
                mulligans_taken: s.mulligans_taken,
                has_kept_hand: s.has_kept_hand,
                remaining_clock_ms,
                auto_yield,
                auto_pass_no_moves,
            }
        })
        .collect();

    for card in &base.exile_zone {
        let _ = public_object_ids.insert(card.object_id.0);
    }
    for item in &base.stack_top_to_bottom {
        let _ = public_object_ids.insert(item.source_object_id.0);
    }

    Some(SpectatorTableSnapshot {
        session_phase: base.session_phase,
        turn_number: base.turn_number,
        phase: base.phase,
        active_player: base.active_player,
        priority_player: base.priority_player,
        winner: base.winner,
        seats,
        stack_top_to_bottom: base.stack_top_to_bottom,
        exile_zone: base
            .exile_zone
            .into_iter()
            .map(SpectatorCardView::from)
            .collect(),
        combat: base.combat,
        commander_damage_matrix: base.commander_damage_matrix,
        commander_damage_entries: base.commander_damage_entries,
        recent_log: base.recent_log,
        recent_emotes: base.recent_emotes,
        replay_digest: base.replay_digest,
        effective_ruleset_hash,
        public_object_ids,
    })
}

/// Applies the Rule-0 effective starting life to every player in a newly created session.
pub fn apply_starting_life(session: &mut CommanderLiveSession, starting_life: i32) {
    let seat_ids: Vec<PlayerId> = session.seat_ids();
    for pid in seat_ids {
        if let Some(pstate) = session.engine_mut().state.game.players.get_mut(&pid) {
            pstate.life = starting_life;
        }
    }
}
