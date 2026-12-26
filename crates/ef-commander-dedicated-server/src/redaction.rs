//! Strict spectator hidden-information redaction.
//!
//! Converts an authoritative [`CommanderLiveSession`] into a [`SpectatorTableSnapshot`]
//! that structurally omits every player's hand identities, library contents/order, and
//! private `legal_actions`.

use std::collections::BTreeSet;

use ef_commander_live_session::CommanderLiveSession;
use ef_mtg_rules::PlayerId;

use crate::protocol::{
    AutoYieldMode, SpectatorCardView, SpectatorSeatView, SpectatorTableSnapshot,
};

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
