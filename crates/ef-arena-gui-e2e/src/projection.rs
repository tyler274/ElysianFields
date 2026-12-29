//! Projection between wire [`RedactedTableSnapshot`] / [`LobbySnapshot`] and [`ArenaGuiState`].

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_gui_state::{
    ArenaGuiState, ArenaUiAction, ArenaUiInput, CardBadgeKind, CardKindFlag, CardZone,
    CombatStepMode, GuiActionIntent, GuiCardView, GuiTableView, LegalityStatus, LobbySeatStatus,
    LobbySeatView, LobbyView, LocalPlayerView, MatchSummaryView, MulliganView, OpponentPanelView,
    PhaseStop, SeatKind, SeatTurnState, StackItemView as GuiStackItemView, StandingEntry,
};
use ef_commander_live_session::{
    CardView, ClientCommand, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionPhase,
};
use ef_commander_tcp_net::LobbySnapshot;
use ef_mtg_rules::{
    ActionTarget, AttackerDeclaration, BeginningStep, BlockerDeclaration, CardKind, CombatStep,
    CommanderStatus, EndingStep, KeywordAbility, ManaCost, ManaPool, ManaSymbol, ObjectId, Phase,
    PlayerId, PlayerStatus, SummoningSickness,
};

use crate::adapter::{deck_wire_id, player_to_wire_seat, wire_seat_to_player};

/// Converts a transport [`LobbySnapshot`] into an Arena GUI [`LobbyView`].
#[must_use]
pub fn project_lobby(local_seat: u8, lobby: &LobbySnapshot) -> LobbyView {
    let host_seat = lobby.host_seat.unwrap_or(0);
    let mut seats = Vec::with_capacity(4);
    for idx in 0..4u8 {
        if let Some(seat) = lobby.seats.iter().find(|s| s.seat == idx) {
            let status = if !seat.connected {
                LobbySeatStatus::Disconnected
            } else if seat.ready || seat.is_bot {
                LobbySeatStatus::Ready
            } else {
                LobbySeatStatus::NotReady
            };
            seats.push(LobbySeatView {
                seat: seat.seat,
                kind: if seat.is_bot {
                    SeatKind::Bot
                } else {
                    SeatKind::Human
                },
                player_name: seat.name.clone(),
                deck_id: normalize_gui_deck_id(&seat.deck_id),
                status,
                is_host: seat.seat == host_seat,
            });
        } else {
            seats.push(LobbySeatView::empty(idx));
        }
    }

    LobbyView {
        room_address: "127.0.0.1".to_owned(),
        pod_code: lobby.pod_id.clone(),
        local_seat,
        host_seat,
        rule_zero_bracket: "Core".to_owned(),
        seats,
    }
}

/// Applies a [`LobbySnapshot`] into `gui` and returns emitted UI actions.
pub fn apply_lobby_to_gui_state(
    gui: &mut ArenaGuiState,
    local_seat: u8,
    lobby: &LobbySnapshot,
) -> Vec<ArenaUiAction> {
    gui.apply(ArenaUiInput::SyncLobby(project_lobby(local_seat, lobby)))
}

/// Projects a [`RedactedTableSnapshot`] into the headless [`ArenaGuiState`] according to phase.
pub fn apply_snapshot_to_gui_state(
    gui: &mut ArenaGuiState,
    snapshot: &RedactedTableSnapshot,
) -> Vec<ArenaUiAction> {
    match snapshot.session_phase {
        SessionPhase::Mulligan => {
            let mulligan = project_mulligan(snapshot);
            gui.apply(ArenaUiInput::SyncMulligan(mulligan))
        }
        SessionPhase::ActiveGame => {
            let table = project_table_view(snapshot);
            gui.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table)))
        }
        SessionPhase::GameOver { winner } => {
            let mut actions = gui.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(
                project_table_view(snapshot),
            )));
            let summary = project_match_summary(snapshot, winner);
            actions.extend(gui.apply(ArenaUiInput::ShowMatchSummary(summary)));
            actions
        }
    }
}

/// Projects a mulligan-phase [`RedactedTableSnapshot`] into [`MulliganView`].
#[must_use]
pub fn project_mulligan(snapshot: &RedactedTableSnapshot) -> MulliganView {
    let viewer_seat = snapshot.seats.iter().find(|s| s.player == snapshot.viewer);
    let mulligan_count = viewer_seat.map_or(0, |s| s.mulligans_taken as u32);
    let bottom_required = viewer_seat.map_or(0, |s| s.awaiting_bottom_count as u32);
    let hand = snapshot
        .viewer_hand
        .iter()
        .map(|card| project_card_view(card, CardZone::Hand, 0, LegalityStatus::NotPlayable))
        .collect();

    MulliganView {
        hand,
        mulligan_count,
        free_first_mulligan_available: mulligan_count == 0,
        bottom_required,
        selected_bottom_ids: Vec::new(),
    }
}

/// Projects an active or terminal [`RedactedTableSnapshot`] into [`GuiTableView`].
#[must_use]
pub fn project_table_view(snapshot: &RedactedTableSnapshot) -> GuiTableView {
    let playable_hand_ids: BTreeSet<u64> = snapshot
        .legal_actions
        .iter()
        .filter_map(|act| match &act.command {
            ClientCommand::PlayLand { object_id }
            | ClientCommand::CastSpell { object_id, .. }
            | ClientCommand::AutoTapAndCast {
                object_id,
                from_command_zone: false,
                ..
            } => Some(object_id.0),
            _ => None,
        })
        .collect();
    let castable_cmd_ids: BTreeSet<u64> = snapshot
        .legal_actions
        .iter()
        .filter_map(|act| match &act.command {
            ClientCommand::CastCommander { object_id, .. }
            | ClientCommand::AutoTapAndCast {
                object_id,
                from_command_zone: true,
                ..
            } => Some(object_id.0),
            _ => None,
        })
        .collect();

    let Some(local_seat_view) = snapshot
        .seats
        .iter()
        .find(|s| s.player == snapshot.viewer)
        .or_else(|| snapshot.seats.first())
    else {
        return empty_table_view(snapshot);
    };

    let local_player = project_local_player(
        local_seat_view,
        snapshot,
        &playable_hand_ids,
        &castable_cmd_ids,
    );

    let opponents = snapshot
        .seats
        .iter()
        .filter(|s| s.player != snapshot.viewer)
        .map(|s| project_opponent(s, snapshot))
        .collect();

    let stack = snapshot
        .stack_top_to_bottom
        .iter()
        .map(|item| GuiStackItemView {
            stack_id: item.stack_item_id.0,
            source_object_id: item.source_object_id.0,
            label: item.name.clone(),
            controller_seat: player_to_wire_seat(item.controller),
            kind_label: if item.is_spell {
                "Spell".to_owned()
            } else {
                "Ability".to_owned()
            },
            target_labels: item.targets.iter().map(format_target).collect(),
            mana_cost: String::new(),
            oracle_preview: item.effect_label.clone(),
            is_ability: !item.is_spell,
        })
        .collect();

    let combat_mode = match snapshot.phase {
        Phase::Combat(CombatStep::DeclareAttackers) => CombatStepMode::DeclareAttackers,
        Phase::Combat(CombatStep::DeclareBlockers) => CombatStepMode::DeclareBlockers,
        Phase::Combat(CombatStep::CombatDamage) => CombatStepMode::CombatDamage,
        _ => CombatStepMode::None,
    };

    let legal_attacker_ids = if combat_mode == CombatStepMode::DeclareAttackers
        && snapshot.priority_player == Some(snapshot.viewer)
    {
        local_seat_view
            .battlefield
            .iter()
            .filter(|c| {
                c.kind == CardKind::Creature
                    && !c.tapped
                    && !c.keywords.contains(&KeywordAbility::Defender)
                    && (c.summoning_sickness == SummoningSickness::Ready
                        || c.keywords.contains(&KeywordAbility::Haste))
            })
            .map(|c| c.object_id.0)
            .collect()
    } else {
        Vec::new()
    };

    let legal_blocker_ids = if combat_mode == CombatStepMode::DeclareBlockers
        && snapshot
            .combat
            .awaiting_blockers_from
            .contains(&snapshot.viewer)
    {
        local_seat_view
            .battlefield
            .iter()
            .filter(|c| c.kind == CardKind::Creature && !c.tapped)
            .map(|c| c.object_id.0)
            .collect()
    } else {
        Vec::new()
    };

    let auto_tap_preview_ids = local_seat_view
        .battlefield
        .iter()
        .filter(|c| c.kind == CardKind::Land && !c.tapped)
        .map(|c| c.object_id.0)
        .collect();

    let action_log_entries = snapshot
        .recent_log
        .iter()
        .map(|entry| {
            format!(
                "T{} [{}] {}",
                entry.turn_number, entry.actor.0, entry.summary
            )
        })
        .collect();

    GuiTableView {
        turn_number: snapshot.turn_number,
        active_seat: player_to_wire_seat(snapshot.active_player),
        priority_seat: snapshot.priority_player.map_or(
            player_to_wire_seat(snapshot.active_player),
            player_to_wire_seat,
        ),
        current_phase: map_phase(snapshot.phase),
        combat_mode,
        local_player,
        opponents,
        stack,
        token_clusters: Vec::new(),
        legal_attacker_ids,
        legal_blocker_ids,
        legal_target_ids: snapshot
            .seats
            .iter()
            .filter(|s| s.status == PlayerStatus::Active)
            .map(|s| u64::from(s.player.0))
            .collect(),
        auto_tap_preview_ids,
        action_log_entries,
        winner_seat: snapshot.winner.map(player_to_wire_seat),
    }
}

/// Projects a terminal [`RedactedTableSnapshot`] into [`MatchSummaryView`].
#[must_use]
pub fn project_match_summary(
    snapshot: &RedactedTableSnapshot,
    winner: Option<PlayerId>,
) -> MatchSummaryView {
    let winner_pid = winner.unwrap_or(snapshot.active_player);
    let winner_seat_view = snapshot.seats.iter().find(|s| s.player == winner_pid);
    let winner_name =
        winner_seat_view.map_or_else(|| "Unknown".to_owned(), |s| s.display_name.clone());

    let mut ordered: Vec<&PublicSeatView> = snapshot.seats.iter().collect();
    ordered.sort_by(|a, b| {
        let a_win = a.player == winner_pid;
        let b_win = b.player == winner_pid;
        b_win
            .cmp(&a_win)
            .then_with(|| {
                (b.status == PlayerStatus::Active).cmp(&(a.status == PlayerStatus::Active))
            })
            .then_with(|| b.life.cmp(&a.life))
            .then_with(|| a.player.cmp(&b.player))
    });

    let standings = ordered
        .into_iter()
        .enumerate()
        .map(|(idx, s)| {
            let cmd_dealt: u16 = snapshot
                .commander_damage_entries
                .iter()
                .filter(|entry| {
                    s.commander_tax
                        .contains_key(&entry.commander_object_id.0.to_string())
                })
                .map(|entry| entry.damage.min(u32::from(u16::MAX)) as u16)
                .fold(0u16, u16::saturating_add);
            StandingEntry {
                rank: u8::try_from(idx.saturating_add(1)).unwrap_or(u8::MAX),
                seat: player_to_wire_seat(s.player),
                player_name: s.display_name.clone(),
                deck_name: s.deck_id.display_name().to_owned(),
                final_life: s.life,
                commander_damage_dealt: cmd_dealt,
                eliminated_on_turn: (s.status != PlayerStatus::Active)
                    .then_some(snapshot.turn_number),
            }
        })
        .collect();

    let reason = if snapshot
        .commander_damage_entries
        .iter()
        .any(|entry| entry.damage >= 21)
    {
        "21 Commander Damage".to_owned()
    } else if snapshot
        .seats
        .iter()
        .any(|s| s.status != PlayerStatus::Active && s.poison_counters >= 10)
    {
        "Poison Counters".to_owned()
    } else {
        "Last Player Standing".to_owned()
    };

    MatchSummaryView {
        winner_seat: player_to_wire_seat(winner_pid),
        winner_name,
        reason,
        total_turns: snapshot.turn_number,
        standings,
    }
}

/// Converts a [`GuiActionIntent`] emitted by [`ArenaGuiState`] into a wire [`ClientCommand`].
#[must_use]
pub fn intent_to_client_command(
    intent: &GuiActionIntent,
    snapshot: Option<&RedactedTableSnapshot>,
) -> Option<ClientCommand> {
    match intent {
        GuiActionIntent::KeepHand { bottom_ids } => Some(ClientCommand::KeepHand {
            bottom_card_ids: bottom_ids.iter().copied().map(ObjectId).collect(),
        }),
        GuiActionIntent::RequestMulligan => Some(ClientCommand::Mulligan),
        GuiActionIntent::PlayLand { card_id } => Some(ClientCommand::PlayLand {
            object_id: ObjectId(*card_id),
        }),
        GuiActionIntent::CastSpell {
            card_id,
            target_ids,
            auto_tap,
        } => {
            let targets = resolve_targets(target_ids, snapshot);
            if *auto_tap {
                Some(ClientCommand::AutoTapAndCast {
                    object_id: ObjectId(*card_id),
                    targets,
                    from_command_zone: false,
                })
            } else {
                Some(ClientCommand::CastSpell {
                    object_id: ObjectId(*card_id),
                    targets,
                })
            }
        }
        GuiActionIntent::CastCommander {
            card_id,
            target_ids,
            auto_tap,
        } => {
            let targets = resolve_targets(target_ids, snapshot);
            if *auto_tap {
                Some(ClientCommand::AutoTapAndCast {
                    object_id: ObjectId(*card_id),
                    targets,
                    from_command_zone: true,
                })
            } else {
                Some(ClientCommand::CastCommander {
                    object_id: ObjectId(*card_id),
                    targets,
                })
            }
        }
        GuiActionIntent::PassPriority => Some(ClientCommand::PassPriority),
        GuiActionIntent::ConfirmAttackers { assignments } => {
            let declarations = assignments
                .iter()
                .map(|(&attacker_id, &defender_seat)| AttackerDeclaration {
                    attacker: ObjectId(attacker_id),
                    defender: wire_seat_to_player(defender_seat),
                })
                .collect();
            Some(ClientCommand::DeclareAttackers { declarations })
        }
        GuiActionIntent::ConfirmBlockers { assignments } => {
            let declarations = assignments
                .iter()
                .map(|(&blocker_id, &attacker_id)| BlockerDeclaration {
                    blocker: ObjectId(blocker_id),
                    attacker: ObjectId(attacker_id),
                })
                .collect();
            Some(ClientCommand::DeclareBlockers { declarations })
        }
        GuiActionIntent::Concede => Some(ClientCommand::Concede),
        GuiActionIntent::StartSoloMatch { .. }
        | GuiActionIntent::HostPod { .. }
        | GuiActionIntent::JoinPod { .. }
        | GuiActionIntent::SetReady { .. }
        | GuiActionIntent::SelectDeck { .. }
        | GuiActionIntent::AddBot
        | GuiActionIntent::RemoveBot { .. }
        | GuiActionIntent::StartMatch
        | GuiActionIntent::ActivateAbility { .. }
        | GuiActionIntent::RequestRematch
        | GuiActionIntent::ReturnToMenu
        | GuiActionIntent::ApplyLobbyRuleset { .. }
        | GuiActionIntent::SubmitCustomDeck { .. } => None,
    }
}

fn resolve_targets(
    target_ids: &[u64],
    snapshot: Option<&RedactedTableSnapshot>,
) -> Vec<ActionTarget> {
    target_ids
        .iter()
        .map(|&id| {
            let is_seat =
                snapshot.is_some_and(|s| s.seats.iter().any(|p| u64::from(p.player.0) == id));
            if is_seat {
                ActionTarget::Player(PlayerId(id as u32))
            } else {
                ActionTarget::Permanent(ObjectId(id))
            }
        })
        .collect()
}

fn project_local_player(
    seat: &PublicSeatView,
    snapshot: &RedactedTableSnapshot,
    playable_hand_ids: &BTreeSet<u64>,
    castable_cmd_ids: &BTreeSet<u64>,
) -> LocalPlayerView {
    let hand = snapshot
        .viewer_hand
        .iter()
        .map(|c| {
            let legality = if playable_hand_ids.contains(&c.object_id.0) {
                if c.kind == CardKind::Land {
                    LegalityStatus::Playable
                } else {
                    LegalityStatus::PlayableWithMana
                }
            } else {
                LegalityStatus::NotPlayable
            };
            project_card_view(c, CardZone::Hand, 0, legality)
        })
        .collect();

    let battlefield = seat
        .battlefield
        .iter()
        .map(|c| project_card_view(c, CardZone::Battlefield, 0, LegalityStatus::NotPlayable))
        .collect();

    let commanders = seat
        .command_zone
        .iter()
        .map(|c| {
            let tax = seat
                .commander_tax
                .get(&c.object_id.0.to_string())
                .copied()
                .unwrap_or(0);
            let legality = if castable_cmd_ids.contains(&c.object_id.0) {
                LegalityStatus::CommanderCastable
            } else {
                LegalityStatus::NotPlayable
            };
            project_card_view(c, CardZone::CommandZone, tax, legality)
        })
        .collect();

    let graveyard_preview = seat
        .graveyard
        .iter()
        .map(|c| project_card_view(c, CardZone::Graveyard, 0, LegalityStatus::NotPlayable))
        .collect();

    let exile_preview: Vec<GuiCardView> = snapshot
        .exile_zone
        .iter()
        .filter(|c| c.owner == seat.player)
        .map(|c| project_card_view(c, CardZone::Exile, 0, LegalityStatus::NotPlayable))
        .collect();

    let available_mana = seat.mana_pool.total().saturating_add(
        seat.battlefield
            .iter()
            .filter(|c| c.kind == CardKind::Land && !c.tapped)
            .count() as u32,
    );

    LocalPlayerView {
        seat: player_to_wire_seat(seat.player),
        player_name: seat.display_name.clone(),
        deck_name: seat.deck_id.display_name().to_owned(),
        life: seat.life,
        poison: seat.poison_counters.min(u32::from(u8::MAX)) as u8,
        commander_tax: seat.commander_tax.values().copied().max().unwrap_or(0),
        commander_damage_taken: commander_damage_for_defender(seat.player, snapshot),
        mana_pool_summary: format_mana_pool(&seat.mana_pool),
        available_mana,
        land_drops_remaining: seat.max_land_drops.saturating_sub(seat.land_drops_used) as u8,
        library_count: seat.library_count as u32,
        graveyard_count: seat.graveyard_count as u32,
        exile_count: exile_preview.len() as u32,
        hand,
        battlefield,
        commanders,
        graveyard_preview,
        exile_preview,
        turn_state: seat_turn_state(seat, snapshot),
    }
}

fn project_opponent(seat: &PublicSeatView, snapshot: &RedactedTableSnapshot) -> OpponentPanelView {
    let battlefield = seat
        .battlefield
        .iter()
        .map(|c| project_card_view(c, CardZone::Battlefield, 0, LegalityStatus::NotPlayable))
        .collect();

    let commanders = seat
        .command_zone
        .iter()
        .map(|c| {
            let tax = seat
                .commander_tax
                .get(&c.object_id.0.to_string())
                .copied()
                .unwrap_or(0);
            project_card_view(c, CardZone::CommandZone, tax, LegalityStatus::NotPlayable)
        })
        .collect();

    let exile_count = snapshot
        .exile_zone
        .iter()
        .filter(|c| c.owner == seat.player)
        .count() as u32;

    OpponentPanelView {
        seat: player_to_wire_seat(seat.player),
        player_name: seat.display_name.clone(),
        deck_name: seat.deck_id.display_name().to_owned(),
        life: seat.life,
        poison: seat.poison_counters.min(u32::from(u8::MAX)) as u8,
        commander_tax: seat.commander_tax.values().copied().max().unwrap_or(0),
        commander_damage_taken: commander_damage_for_defender(seat.player, snapshot),
        hand_count: seat.hand_count as u32,
        library_count: seat.library_count as u32,
        graveyard_count: seat.graveyard_count as u32,
        exile_count,
        battlefield,
        commanders,
        turn_state: seat_turn_state(seat, snapshot),
    }
}

fn project_card_view(
    card: &CardView,
    zone: CardZone,
    commander_tax: u32,
    legality: LegalityStatus,
) -> GuiCardView {
    let kind_flag = if card.commander_status == CommanderStatus::Commander {
        CardKindFlag::Commander
    } else if card.kind == CardKind::Land {
        CardKindFlag::Land
    } else {
        CardKindFlag::Standard
    };

    let mut badges = Vec::new();
    if card.commander_status == CommanderStatus::Commander {
        badges.push(CardBadgeKind::Commander);
    }
    if card.tapped {
        badges.push(CardBadgeKind::Tapped);
    }
    if card.plus_one_counters > 0 {
        badges.push(CardBadgeKind::Counter);
    }
    if card.kind == CardKind::Creature
        && card.summoning_sickness == SummoningSickness::Sick
        && !card.keywords.contains(&KeywordAbility::Haste)
    {
        badges.push(CardBadgeKind::SummoningSickness);
    }
    for kw in &card.keywords {
        match kw {
            KeywordAbility::Flying => badges.push(CardBadgeKind::Flying),
            KeywordAbility::FirstStrike => {
                badges.push(CardBadgeKind::FirstStrike);
            }
            KeywordAbility::Deathtouch => badges.push(CardBadgeKind::Deathtouch),
            KeywordAbility::Lifelink => badges.push(CardBadgeKind::Lifelink),
            KeywordAbility::Vigilance => badges.push(CardBadgeKind::Vigilance),
            KeywordAbility::Trample => badges.push(CardBadgeKind::Trample),
            KeywordAbility::Haste => badges.push(CardBadgeKind::Haste),
            _ => {}
        }
    }

    let mut counters = BTreeMap::new();
    if card.plus_one_counters > 0 {
        counters.insert(
            "+1/+1".to_owned(),
            i32::try_from(card.plus_one_counters).unwrap_or(i32::MAX),
        );
    }

    GuiCardView {
        object_id: card.object_id.0,
        name: card.name.clone(),
        mana_cost: format_mana_cost(&card.mana_cost),
        mana_value: card.mana_cost.mana_value().min(u32::from(u8::MAX)) as u8,
        type_line: format!("{:?}", card.kind),
        oracle_text: card
            .spell_effect
            .as_ref()
            .map_or_else(String::new, |eff| format!("{eff:?}")),
        power: card.power_toughness.map(|(p, _)| p),
        toughness: card.power_toughness.map(|(_, t)| t),
        controller_seat: player_to_wire_seat(card.controller),
        owner_seat: player_to_wire_seat(card.owner),
        zone,
        legality,
        tapped: card.tapped,
        kind_flag,
        token_count: 1,
        commander_tax,
        counters,
        badges,
        art_key: card.card_def_id.0.clone(),
        color_identity: String::new(),
    }
}

fn commander_damage_for_defender(
    defender: PlayerId,
    snapshot: &RedactedTableSnapshot,
) -> BTreeMap<u8, u16> {
    let mut out = BTreeMap::new();
    for entry in &snapshot.commander_damage_entries {
        if entry.defender != defender {
            continue;
        }
        let owner_seat = snapshot
            .seats
            .iter()
            .find(|s| {
                s.commander_tax
                    .contains_key(&entry.commander_object_id.0.to_string())
            })
            .map_or(0, |s| player_to_wire_seat(s.player));
        let dmg = out.entry(owner_seat).or_insert(0u16);
        *dmg = dmg.saturating_add(entry.damage.min(u32::from(u16::MAX)) as u16);
    }
    out
}

fn seat_turn_state(seat: &PublicSeatView, snapshot: &RedactedTableSnapshot) -> SeatTurnState {
    if seat.status != PlayerStatus::Active {
        return SeatTurnState::Eliminated;
    }
    let is_active = snapshot.active_player == seat.player;
    let has_priority = snapshot.priority_player == Some(seat.player);
    match (is_active, has_priority) {
        (true, true) => SeatTurnState::ActiveWithPriority,
        (true, false) => SeatTurnState::Active,
        (false, true) => SeatTurnState::HasPriority,
        (false, false) => SeatTurnState::Idle,
    }
}

fn map_phase(phase: Phase) -> PhaseStop {
    match phase {
        Phase::Beginning(BeginningStep::Untap | BeginningStep::Upkeep) => PhaseStop::Upkeep,
        Phase::Beginning(BeginningStep::Draw) => PhaseStop::Draw,
        Phase::PrecombatMain => PhaseStop::Main1,
        Phase::Combat(CombatStep::BeginningOfCombat) => PhaseStop::Combat,
        Phase::Combat(CombatStep::DeclareAttackers) => PhaseStop::Attackers,
        Phase::Combat(CombatStep::DeclareBlockers) => PhaseStop::Blockers,
        Phase::Combat(CombatStep::CombatDamage | CombatStep::EndOfCombat) => PhaseStop::Damage,
        Phase::PostcombatMain => PhaseStop::Main2,
        Phase::Ending(EndingStep::End | EndingStep::Cleanup) => PhaseStop::End,
    }
}

fn empty_table_view(snapshot: &RedactedTableSnapshot) -> GuiTableView {
    let viewer_seat = player_to_wire_seat(snapshot.viewer);
    GuiTableView {
        turn_number: snapshot.turn_number,
        active_seat: player_to_wire_seat(snapshot.active_player),
        priority_seat: snapshot.priority_player.map_or(
            player_to_wire_seat(snapshot.active_player),
            player_to_wire_seat,
        ),
        current_phase: map_phase(snapshot.phase),
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: viewer_seat,
            player_name: String::new(),
            deck_name: String::new(),
            life: 0,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: "{0}".to_owned(),
            available_mana: 0,
            land_drops_remaining: 0,
            library_count: 0,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::Idle,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: snapshot.winner.map(player_to_wire_seat),
    }
}

fn format_mana_cost(cost: &ManaCost) -> String {
    if cost.symbols.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for sym in &cost.symbols {
        match sym {
            ManaSymbol::Generic(n) => out.push_str(&format!("{{{n}}}")),
            ManaSymbol::Colorless => out.push_str("{C}"),
            ManaSymbol::Colored(c) => out.push_str(&format!("{{{}}}", color_code(*c))),
            ManaSymbol::Hybrid(a, b) => {
                out.push_str(&format!("{{{}/{}}}", color_code(*a), color_code(*b)));
            }
            ManaSymbol::Phyrexian(c) => out.push_str(&format!("{{{}/P}}", color_code(*c))),
            ManaSymbol::VariableX => out.push_str("{X}"),
        }
    }
    out
}

fn format_mana_pool(pool: &ManaPool) -> String {
    if pool.total() == 0 {
        return "{0}".to_owned();
    }
    format!("{{{}}}", pool.total())
}

const fn color_code(color: ef_mtg_rules::Color) -> &'static str {
    match color {
        ef_mtg_rules::Color::White => "W",
        ef_mtg_rules::Color::Blue => "U",
        ef_mtg_rules::Color::Black => "B",
        ef_mtg_rules::Color::Red => "R",
        ef_mtg_rules::Color::Green => "G",
    }
}

fn format_target(target: &ActionTarget) -> String {
    match target {
        ActionTarget::Player(p) => format!("Seat {}", p.0),
        ActionTarget::Permanent(o) => format!("Perm #{}", o.0),
        ActionTarget::StackItem(s) => format!("Stack #{s}"),
    }
}

fn normalize_gui_deck_id(raw: &str) -> String {
    match raw {
        "astral_express" => "astral-express".to_owned(),
        "belobog_citadel" => "belobog-bastion".to_owned(),
        "xianzhou_luofu" => "xianzhou-vanguard".to_owned(),
        "penacony_reverie" => "penacony-velvet".to_owned(),
        other => other.to_owned(),
    }
}

/// Returns `true` when `role` is a bot seat (helper for lobby tests).
#[must_use]
pub const fn is_bot_role(role: SeatRole) -> bool {
    matches!(role, SeatRole::Bot)
}

/// Returns the wire deck identifier matching a [`ef_commander_live_session::DeckId`].
#[must_use]
pub const fn wire_deck_for(deck: ef_commander_live_session::DeckId) -> &'static str {
    deck_wire_id(deck)
}
