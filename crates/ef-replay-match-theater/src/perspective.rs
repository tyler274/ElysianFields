//! Fog-of-War perspective switching and strict hidden-information redaction for replay frames.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, CombatView, CommanderDamageEntry, CommanderLiveSession, DeckId, LegalActionSummary,
    SeatRole, SessionPhase, StackItemView,
};
use ef_mtg_rules::{
    CounterKind, ManaPool, ObjectId, Phase, PlayerId, PlayerStatus, TapState, ZoneKind,
};
use serde::{Deserialize, Serialize};

use crate::schema::ReplayTheaterError;

/// Viewing perspective controlling hidden-information visibility during replay playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "mode", content = "seat", rename_all = "snake_case")]
pub enum PerspectiveMode {
    /// Shows ONLY the specified seat's hand plus public zones (libraries strictly redacted).
    Seat(u8),
    /// Hides ALL hands and libraries from every seat (broadcast/spectator safe).
    SpectatorPublic,
    /// Reveals ALL hands and libraries for post-game study and commentary.
    Omniscient,
}

/// Public or perspective-authorized card representation inside a replay frame view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterCardView {
    /// Unique card instance ID.
    pub object_id: ObjectId,
    /// Human-readable card name.
    pub name: String,
    /// Owner player ID.
    pub owner: PlayerId,
    /// Current controller player ID.
    pub controller: PlayerId,
    /// Whether this card is designated as a commander.
    pub is_commander: bool,
    /// Whether this permanent is currently tapped.
    pub tapped: bool,
    /// Effective or base `(power, toughness)` for creatures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_toughness: Option<(i32, i32)>,
    /// Marked damage currently on this permanent.
    pub marked_damage: u32,
    /// `+1/+1` counters currently on this permanent.
    pub plus_one_counters: u32,
}

impl From<CardView> for TheaterCardView {
    fn from(card: CardView) -> Self {
        Self {
            object_id: card.object_id,
            name: card.name,
            owner: card.owner,
            controller: card.controller,
            is_commander: card.commander_status == ef_mtg_rules::CommanderStatus::Commander,
            tapped: card.tapped,
            power_toughness: card.power_toughness,
            marked_damage: card.marked_damage,
            plus_one_counters: card.plus_one_counters,
        }
    }
}

/// Per-seat view inside a [`TheaterFrameView`] with perspective-gated hidden zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterSeatView {
    /// Numeric seat index (`player.0`).
    pub seat: u8,
    /// Player identifier.
    pub player: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Human or AI seat role.
    pub role: SeatRole,
    /// Selected 100-card Commander deck.
    pub deck_id: DeckId,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison_counters: u32,
    /// Active or eliminated status.
    pub status: PlayerStatus,
    /// Number of cards in hand (always public).
    pub hand_count: usize,
    /// Hand card identities - `Some` ONLY for `Seat(this_seat)` or `Omniscient`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_cards: Option<Vec<TheaterCardView>>,
    /// Number of cards in library (always public).
    pub library_count: usize,
    /// Library card identities - `Some` ONLY in `Omniscient` mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_cards: Option<Vec<TheaterCardView>>,
    /// Number of cards in graveyard.
    pub graveyard_count: usize,
    /// Public graveyard card views.
    pub graveyard: Vec<TheaterCardView>,
    /// Public battlefield permanents controlled by this seat.
    pub battlefield: Vec<TheaterCardView>,
    /// Public commander(s) currently in the command zone.
    pub command_zone: Vec<TheaterCardView>,
    /// Additional generic mana tax keyed by commander object ID string.
    pub commander_tax: BTreeMap<String, u32>,
    /// Current unspent mana pool.
    pub mana_pool: ManaPool,
    /// Land drops used this turn.
    pub land_drops_used: u32,
    /// Maximum land drops allowed this turn.
    pub max_land_drops: u32,
    /// Total mulligans taken.
    pub mulligans_taken: usize,
    /// Whether this seat has kept its opening hand.
    pub has_kept_hand: bool,
}

/// Complete replay frame snapshot rendered under a specific [`PerspectiveMode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterFrameView {
    /// Zero-based timeline frame index (`0` = initial state before command 1).
    pub frame_idx: usize,
    /// Monotonic command sequence number (`0` for initial frame).
    pub seq: u64,
    /// Active perspective under which hidden zones were redacted.
    pub perspective: PerspectiveMode,
    /// Session lifecycle phase.
    pub session_phase: SessionPhase,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Current turn phase or step.
    pub phase: Phase,
    /// Active player.
    pub active_player: PlayerId,
    /// Priority holder, if any.
    pub priority_player: Option<PlayerId>,
    /// Winning player when game is over.
    pub winner: Option<PlayerId>,
    /// Per-seat views in seating order.
    pub seats: Vec<TheaterSeatView>,
    /// Public LIFO stack ordered top-to-bottom.
    pub stack_top_to_bottom: Vec<StackItemView>,
    /// Public exile zone cards.
    pub exile_zone: Vec<TheaterCardView>,
    /// Public combat declarations.
    pub combat: CombatView,
    /// Commander damage matrix keyed by `"<defender_id>:<commander_object_id>"`.
    pub commander_damage_matrix: BTreeMap<String, u32>,
    /// Structured commander damage ledger entries.
    pub commander_damage_entries: Vec<CommanderDamageEntry>,
    /// Legal actions - `Some` ONLY in `PerspectiveMode::Seat(i)` for seat `i`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_actions: Option<Vec<LegalActionSummary>>,
    /// Deterministic replay digest of the underlying authoritative state.
    pub state_digest: u64,
    /// Human-readable summary of the command that produced this frame.
    pub command_summary: String,
    /// All object IDs visible in this rendered view (useful for redaction audits).
    pub visible_object_ids: BTreeSet<u64>,
}

/// Builds a [`TheaterCardView`] directly from the engine's authoritative object table.
fn card_view_from_engine(
    session: &CommanderLiveSession,
    object_id: ObjectId,
) -> Option<TheaterCardView> {
    let state = &session.engine().state;
    let meta = state.objects.get(&object_id)?;
    let (power_toughness, controller, tapped, marked_damage, plus_one_counters) =
        if let Some(perm) = state.game.permanents.get(&object_id) {
            let counters = perm
                .counters
                .get(&CounterKind::PlusOnePlusOne)
                .copied()
                .unwrap_or(0);
            (
                meta.power_toughness,
                perm.controller,
                perm.tapped_state == TapState::Tapped,
                perm.marked_damage,
                counters,
            )
        } else {
            (meta.power_toughness, meta.controller, false, 0, 0)
        };
    Some(TheaterCardView {
        object_id,
        name: meta.name.clone(),
        owner: meta.owner,
        controller,
        is_commander: meta.commander_status == ef_mtg_rules::CommanderStatus::Commander,
        tapped,
        power_toughness,
        marked_damage,
        plus_one_counters,
    })
}

fn zone_cards(
    session: &CommanderLiveSession,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> Vec<TheaterCardView> {
    session
        .engine()
        .state
        .game
        .zones
        .values()
        .find(|z| z.kind() == kind && z.owner() == owner)
        .map(|z| {
            z.objects()
                .iter()
                .filter_map(|&id| card_view_from_engine(session, id))
                .collect()
        })
        .unwrap_or_default()
}

/// Constructs a strictly perspective-filtered [`TheaterFrameView`] from a live session state.
pub fn build_theater_frame_view(
    session: &CommanderLiveSession,
    frame_idx: usize,
    seq: u64,
    command_summary: String,
    perspective: PerspectiveMode,
) -> Result<TheaterFrameView, ReplayTheaterError> {
    let seat_ids = session.seat_ids();
    let reference_pid = match perspective {
        PerspectiveMode::Seat(seat_idx) => {
            let target = PlayerId(u32::from(seat_idx));
            if !seat_ids.contains(&target) {
                return Err(ReplayTheaterError::UnknownSeat { seat: seat_idx });
            }
            target
        }
        PerspectiveMode::SpectatorPublic | PerspectiveMode::Omniscient => seat_ids
            .first()
            .copied()
            .ok_or_else(|| ReplayTheaterError::ViewUnavailable("replay has no seats".to_owned()))?,
    };

    let base = session
        .snapshot_for(reference_pid)
        .map_err(|err| ReplayTheaterError::ViewUnavailable(err.to_string()))?;

    let mut visible_object_ids = BTreeSet::new();
    let mut seats = Vec::with_capacity(base.seats.len());

    for s in base.seats {
        let seat_idx = u8::try_from(s.player.0).unwrap_or(u8::MAX);
        let battlefield: Vec<TheaterCardView> = s
            .battlefield
            .into_iter()
            .map(TheaterCardView::from)
            .collect();
        let graveyard: Vec<TheaterCardView> =
            s.graveyard.into_iter().map(TheaterCardView::from).collect();
        let command_zone: Vec<TheaterCardView> = s
            .command_zone
            .into_iter()
            .map(TheaterCardView::from)
            .collect();

        for card in battlefield
            .iter()
            .chain(graveyard.iter())
            .chain(command_zone.iter())
        {
            let _ = visible_object_ids.insert(card.object_id.0);
        }

        let hand_cards = match perspective {
            PerspectiveMode::Seat(viewer_seat) if viewer_seat == seat_idx => {
                let cards = zone_cards(session, ZoneKind::Hand, Some(s.player));
                for c in &cards {
                    let _ = visible_object_ids.insert(c.object_id.0);
                }
                Some(cards)
            }
            PerspectiveMode::Omniscient => {
                let cards = zone_cards(session, ZoneKind::Hand, Some(s.player));
                for c in &cards {
                    let _ = visible_object_ids.insert(c.object_id.0);
                }
                Some(cards)
            }
            PerspectiveMode::Seat(_) | PerspectiveMode::SpectatorPublic => None,
        };

        let library_cards = match perspective {
            PerspectiveMode::Omniscient => {
                let cards = zone_cards(session, ZoneKind::Library, Some(s.player));
                for c in &cards {
                    let _ = visible_object_ids.insert(c.object_id.0);
                }
                Some(cards)
            }
            PerspectiveMode::Seat(_) | PerspectiveMode::SpectatorPublic => None,
        };

        seats.push(TheaterSeatView {
            seat: seat_idx,
            player: s.player,
            display_name: s.display_name,
            role: s.role,
            deck_id: s.deck_id,
            life: s.life,
            poison_counters: s.poison_counters,
            status: s.status,
            hand_count: s.hand_count,
            hand_cards,
            library_count: s.library_count,
            library_cards,
            graveyard_count: s.graveyard_count,
            graveyard,
            battlefield,
            command_zone,
            commander_tax: s.commander_tax,
            mana_pool: s.mana_pool,
            land_drops_used: s.land_drops_used,
            max_land_drops: s.max_land_drops,
            mulligans_taken: s.mulligans_taken,
            has_kept_hand: s.has_kept_hand,
        });
    }

    let exile_zone: Vec<TheaterCardView> = base
        .exile_zone
        .into_iter()
        .map(TheaterCardView::from)
        .collect();
    for card in &exile_zone {
        let _ = visible_object_ids.insert(card.object_id.0);
    }
    for item in &base.stack_top_to_bottom {
        let _ = visible_object_ids.insert(item.source_object_id.0);
    }

    let legal_actions = match perspective {
        PerspectiveMode::Seat(_) => Some(base.legal_actions),
        PerspectiveMode::SpectatorPublic | PerspectiveMode::Omniscient => None,
    };

    Ok(TheaterFrameView {
        frame_idx,
        seq,
        perspective,
        session_phase: base.session_phase,
        turn_number: base.turn_number,
        phase: base.phase,
        active_player: base.active_player,
        priority_player: base.priority_player,
        winner: base.winner,
        seats,
        stack_top_to_bottom: base.stack_top_to_bottom,
        exile_zone,
        combat: base.combat,
        commander_damage_matrix: base.commander_damage_matrix,
        commander_damage_entries: base.commander_damage_entries,
        legal_actions,
        state_digest: base.replay_digest,
        command_summary,
        visible_object_ids,
    })
}
