//! Deterministic headless showcase runner and JSON report for `ef-arena-gui-state`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ArenaGuiError;
use crate::state::{
    ArenaGuiState, ArenaUiInput, MAX_ACTION_LOG_ENTRIES, TargetOrigin, ToastSeverity,
};
use crate::view::{
    ArenaScreen, CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, MatchSummaryView, MulliganView, OpponentPanelView, PhaseStop,
    SeatTurnState, StackItemView, StandingEntry, TokenClusterView,
};

/// Token stack size verified by the showcase expansion check.
pub const SHOWCASE_TOKEN_STACK_COUNT: u32 = 1_024;

/// Serializable showcase summary emitted by [`run_arena_gui_state_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaGuiShowcaseReport {
    /// Ordered screen transitions exercised end-to-end.
    pub screens_visited: Vec<ArenaScreen>,
    /// Number of built-in Commander decks exposed by the picker.
    pub deck_catalog_count: usize,
    /// Verified free-first Commander mulligan followed by bottom-1 validation.
    pub london_mulligan_verified: bool,
    /// Verified target mode open + `Esc` cancel leaving no dangling selection.
    pub target_cancel_verified: bool,
    /// Number of combat attacker assignments confirmed in the showcase.
    pub attackers_confirmed: usize,
    /// Number of enabled phase stops after toggling.
    pub enabled_phase_stops: usize,
    /// Number of individual token badges produced when expanding the 1,024-token cluster.
    pub expanded_token_badges: usize,
    /// Number of lands previewed by the auto-tapper toggle.
    pub auto_tap_preview_lands: usize,
    /// Remaining toast count after advancing deterministic ticks past expiry.
    pub toasts_after_expiry: usize,
    /// Final action log length after pushing past the cap.
    pub action_log_count: usize,
    /// Deterministic FNV-1a 64-bit digest of the final showcase state.
    pub final_state_digest: u64,
    /// True when every showcase invariant passed.
    pub all_checks_passed: bool,
}

fn sample_card(
    id: u64,
    name: &str,
    kind_flag: CardKindFlag,
    zone: CardZone,
    legality: LegalityStatus,
) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_string(),
        mana_cost: if matches!(kind_flag, CardKindFlag::Land) {
            String::new()
        } else {
            "{2}{W}".to_string()
        },
        mana_value: if matches!(kind_flag, CardKindFlag::Land) {
            0
        } else {
            3
        },
        type_line: match kind_flag {
            CardKindFlag::Land => "Basic Land — Plains".to_string(),
            CardKindFlag::Commander => "Legendary Creature — Commander".to_string(),
            CardKindFlag::Token => "Token Creature — Soldier".to_string(),
            CardKindFlag::Standard => "Creature — Soldier".to_string(),
        },
        oracle_text: "Showcase oracle text.".to_string(),
        power: if matches!(kind_flag, CardKindFlag::Land) {
            None
        } else {
            Some(3)
        },
        toughness: if matches!(kind_flag, CardKindFlag::Land) {
            None
        } else {
            Some(3)
        },
        controller_seat: 0,
        owner_seat: 0,
        zone,
        legality,
        tapped: false,
        kind_flag,
        token_count: 1,
        commander_tax: if matches!(kind_flag, CardKindFlag::Commander) {
            2
        } else {
            0
        },
        counters: BTreeMap::new(),
        badges: if matches!(kind_flag, CardKindFlag::Commander) {
            vec![CardBadgeKind::Commander]
        } else {
            Vec::new()
        },
        art_key: format!("art/{id}"),
        color_identity: "W".to_string(),
    }
}

fn build_showcase_table() -> GuiTableView {
    let mut cmd_dmg = BTreeMap::new();
    cmd_dmg.insert(1_u8, 6_u16);

    let local_player = LocalPlayerView {
        seat: 0,
        player_name: "Trailblazer".to_string(),
        deck_name: "Astral Express Voyagers".to_string(),
        life: 38,
        poison: 0,
        commander_tax: 2,
        commander_damage_taken: cmd_dmg,
        mana_pool_summary: "{W}{U}{2}".to_string(),
        available_mana: 4,
        land_drops_remaining: 1,
        library_count: 85,
        graveyard_count: 2,
        exile_count: 1,
        hand: vec![
            sample_card(
                101,
                "Plains",
                CardKindFlag::Land,
                CardZone::Hand,
                LegalityStatus::Playable,
            ),
            sample_card(
                102,
                "Starlight Bolt",
                CardKindFlag::Standard,
                CardZone::Hand,
                LegalityStatus::PlayableWithMana,
            ),
        ],
        battlefield: vec![
            sample_card(
                201,
                "Hallowed Fountain",
                CardKindFlag::Land,
                CardZone::Battlefield,
                LegalityStatus::NotPlayable,
            ),
            sample_card(
                202,
                "Steam Vents",
                CardKindFlag::Land,
                CardZone::Battlefield,
                LegalityStatus::NotPlayable,
            ),
            sample_card(
                203,
                "Express Vanguard",
                CardKindFlag::Standard,
                CardZone::Battlefield,
                LegalityStatus::LegalAttacker,
            ),
        ],
        commanders: vec![sample_card(
            301,
            "Himeko, Starlight Navigator",
            CardKindFlag::Commander,
            CardZone::CommandZone,
            LegalityStatus::CommanderCastable,
        )],
        graveyard_preview: Vec::new(),
        exile_preview: Vec::new(),
        turn_state: SeatTurnState::ActiveWithPriority,
    };

    let opponents = (1_u8..4)
        .map(|seat| OpponentPanelView {
            seat,
            player_name: format!("Bot {seat}"),
            deck_name: "Pod Rival".to_string(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            hand_count: 6,
            library_count: 87,
            graveyard_count: 1,
            exile_count: 0,
            battlefield: vec![sample_card(
                400 + u64::from(seat),
                "Rival Sentinel",
                CardKindFlag::Standard,
                CardZone::Battlefield,
                LegalityStatus::ValidTarget,
            )],
            commanders: Vec::new(),
            turn_state: SeatTurnState::Idle,
        })
        .collect();

    GuiTableView {
        turn_number: 4,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Attackers,
        combat_mode: CombatStepMode::DeclareAttackers,
        local_player,
        opponents,
        stack: vec![StackItemView {
            stack_id: 1,
            source_object_id: 401,
            label: "Signal Trigger".to_string(),
            controller_seat: 1,
            kind_label: "Triggered".to_string(),
            target_labels: vec!["Express Vanguard".to_string()],
            mana_cost: String::new(),
            oracle_preview: "Tap target creature unless its controller pays {1}.".to_string(),
            is_ability: true,
        }],
        token_clusters: vec![TokenClusterView {
            cluster_id: "soldiers-alpha".to_string(),
            name: "Soldier Token".to_string(),
            controller_seat: 0,
            count: SHOWCASE_TOKEN_STACK_COUNT,
            power: 1,
            toughness: 1,
            tapped_count: 128,
            sample_object_ids: vec![9001, 9002],
            color_identity: "W".to_string(),
        }],
        legal_attacker_ids: vec![203],
        legal_blocker_ids: Vec::new(),
        legal_target_ids: vec![401, 402, 403],
        auto_tap_preview_ids: vec![201, 202],
        action_log_entries: vec!["Turn 4 began — Declare Attackers.".to_string()],
        winner_seat: None,
    }
}

/// Runs a deterministic end-to-end showcase across all 5 Arena GUI screens and core interactions.
#[must_use]
pub fn run_arena_gui_state_showcase() -> ArenaGuiShowcaseReport {
    let mut state = ArenaGuiState::new();
    let mut screens_visited = vec![state.screen];

    let _ = state.apply(ArenaUiInput::ClickPlaySoloVsBots);
    screens_visited.push(state.screen);

    let mulligan_hand = (1_u64..=7)
        .map(|id| {
            sample_card(
                id,
                &format!("Card {id}"),
                CardKindFlag::Standard,
                CardZone::Hand,
                LegalityStatus::NotPlayable,
            )
        })
        .collect();
    let _ = state.apply(ArenaUiInput::SyncMulligan(MulliganView {
        hand: mulligan_hand,
        mulligan_count: 0,
        free_first_mulligan_available: true,
        bottom_required: 0,
        selected_bottom_ids: Vec::new(),
    }));
    screens_visited.push(state.screen);

    // Free first Commander mulligan, then London Mulligan requiring bottom-1.
    let _ = state.apply(ArenaUiInput::ClickMulligan);
    let free_first_ok = state.mulligan.bottom_required == 0;
    let _ = state.apply(ArenaUiInput::ClickMulligan);
    let bottom_one_req = state.mulligan.bottom_required == 1;
    let _ = state.apply(ArenaUiInput::ToggleMulliganBottomCard { card_id: 1 });
    let _ = state.apply(ArenaUiInput::ClickKeepHand);
    let london_mulligan_verified = free_first_ok && bottom_one_req;

    // Live tabletop.
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(
        build_showcase_table(),
    )));
    screens_visited.push(state.screen);

    // Target mode + Esc cancel.
    let _ = state.apply(ArenaUiInput::BeginTargetMode {
        source_object_id: 102,
        source_name: "Starlight Bolt".to_string(),
        prompt: "Choose target creature".to_string(),
        valid_target_ids: vec![401, 402],
        required_targets: 1,
        origin: TargetOrigin::HandSpell,
    });
    let _ = state.apply(ArenaUiInput::PressEscape);
    let target_cancel_verified = matches!(state.target_mode, crate::TargetMode::Inactive);

    // Combat assignment & confirm.
    let _ = state.apply(ArenaUiInput::AssignAttacker {
        attacker_id: 203,
        defender_seat: 1,
    });
    let attackers_confirmed = state.attacker_assignments.len();
    let _ = state.apply(ArenaUiInput::PressSpace);

    // Phase stops & auto-tapper preview.
    let _ = state.apply(ArenaUiInput::TogglePhaseStop(PhaseStop::Upkeep));
    let auto_tap_preview_lands = state.preview_auto_tap_lands(2).len();

    // 1,024-token stack badge expansion.
    let _ = state.apply(ArenaUiInput::ToggleTokenCluster {
        cluster_id: "soldiers-alpha".to_string(),
    });
    let expanded_token_badges = state.token_cluster_badges("soldiers-alpha").len();

    // Toast expiry & action log cap.
    let _ = state.apply(ArenaUiInput::PushToast {
        code: "RULES_CHECK".to_string(),
        message: "Sample rules violation toast.".to_string(),
        severity: ToastSeverity::RulesViolation,
        ttl_ticks: Some(30),
    });
    let _ = state.apply(ArenaUiInput::AdvanceTicks { delta: 45 });
    let toasts_after_expiry = state.toasts.len();

    for idx in 0..(MAX_ACTION_LOG_ENTRIES + 25) {
        let _ = state.apply(ArenaUiInput::AppendActionLog(format!("Event #{idx}")));
    }
    let action_log_count = state.action_log.len();

    // Match summary.
    let _ = state.apply(ArenaUiInput::ShowMatchSummary(MatchSummaryView {
        winner_seat: 0,
        winner_name: "Trailblazer".to_string(),
        reason: "Opponents Conceded".to_string(),
        total_turns: 4,
        standings: vec![StandingEntry {
            rank: 1,
            seat: 0,
            player_name: "Trailblazer".to_string(),
            deck_name: "Astral Express Voyagers".to_string(),
            final_life: 38,
            commander_damage_dealt: 21,
            eliminated_on_turn: None,
        }],
    }));
    screens_visited.push(state.screen);

    let final_state_digest = state.deterministic_digest();
    let deck_catalog_count = state.deck_catalog.len();
    let enabled_phase_stops = state.phase_stops.len();

    let all_checks_passed = screens_visited.len() == 5
        && deck_catalog_count == 4
        && london_mulligan_verified
        && target_cancel_verified
        && attackers_confirmed == 1
        && expanded_token_badges == SHOWCASE_TOKEN_STACK_COUNT as usize
        && auto_tap_preview_lands == 2
        && toasts_after_expiry == 0
        && action_log_count == MAX_ACTION_LOG_ENTRIES;

    ArenaGuiShowcaseReport {
        screens_visited,
        deck_catalog_count,
        london_mulligan_verified,
        target_cancel_verified,
        attackers_confirmed,
        enabled_phase_stops,
        expanded_token_badges,
        auto_tap_preview_lands,
        toasts_after_expiry,
        action_log_count,
        final_state_digest,
        all_checks_passed,
    }
}

/// Runs [`run_arena_gui_state_showcase`] and returns pretty-printed JSON.
pub fn run_arena_gui_state_showcase_json() -> Result<String, ArenaGuiError> {
    Ok(serde_json::to_string_pretty(
        &run_arena_gui_state_showcase(),
    )?)
}
