#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiInput, BoundedNavHistory, CardKindFlag, CardZone,
    CombatStepMode, GuiCardView, GuiTableView, LegalityStatus, LocalPlayerView,
    MAX_EXPANDED_TOKEN_BADGES, MatchSummaryView, MulliganView, PhaseStop, SeatTurnState,
    TargetMode, TargetOrigin, TokenClusterView,
};

fn sample_card(id: u64) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: format!("Card {id}"),
        mana_cost: "{1}".to_string(),
        mana_value: 1,
        type_line: "Creature - Audit".to_string(),
        oracle_text: String::new(),
        power: Some(1),
        toughness: Some(1),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: format!("art/{id}"),
        color_identity: "W".to_string(),
    }
}

#[test]
fn token_cluster_expansion_caps_huge_counts_without_oom() {
    let mut state = ArenaGuiState::new();
    let table = GuiTableView {
        turn_number: 1,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "P0".to_string(),
            deck_name: "Deck".to_string(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 0,
            land_drops_remaining: 1,
            library_count: 90,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: vec![TokenClusterView {
            cluster_id: "huge".to_string(),
            name: "Token".to_string(),
            controller_seat: 0,
            count: u32::MAX,
            power: 1,
            toughness: 1,
            tapped_count: 0,
            sample_object_ids: vec![1],
            color_identity: "W".to_string(),
        }],
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };
    let _ = state.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
    let collapsed = state.token_cluster_badges("huge");
    assert_eq!(collapsed.len(), 1);
    assert_eq!(collapsed[0].token_count, u32::MAX);

    let _ = state.apply(ArenaUiInput::ToggleTokenCluster {
        cluster_id: "huge".to_string(),
    });
    let expanded = state.token_cluster_badges("huge");
    assert_eq!(expanded.len(), MAX_EXPANDED_TOKEN_BADGES as usize);
}

#[test]
fn target_mode_rejects_duplicate_only_target_lists_and_mulligan_rejects_duplicates() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::BeginTargetMode {
        source_object_id: 10,
        source_name: "Twin Bolt".to_string(),
        prompt: "Pick 2 targets".to_string(),
        valid_target_ids: vec![401, 401],
        required_targets: 2,
        origin: TargetOrigin::HandSpell,
    });
    assert!(matches!(state.target_mode, TargetMode::Inactive));

    let dup_mull = MulliganView {
        hand: vec![sample_card(1), sample_card(2), sample_card(3)],
        mulligan_count: 2,
        free_first_mulligan_available: false,
        bottom_required: 2,
        selected_bottom_ids: vec![1, 1],
    };
    assert!(!dup_mull.can_confirm_keep());
}

#[test]
fn rematch_clears_stale_table_state_and_empty_deck_catalog_never_panics() {
    let mut state = ArenaGuiState::new();
    state.deck_catalog.clear();
    let _ = state.apply(ArenaUiInput::ClickPlaySoloVsBots);
    assert_eq!(state.screen, ArenaScreen::MultiplayerLobby);

    let _ = state.apply(ArenaUiInput::TogglePinCard(99));
    let _ = state.apply(ArenaUiInput::ToggleTokenCluster {
        cluster_id: "c1".to_string(),
    });
    let _ = state.apply(ArenaUiInput::ShowMatchSummary(MatchSummaryView {
        winner_seat: 0,
        winner_name: "P0".to_string(),
        reason: "Win".to_string(),
        total_turns: 3,
        standings: Vec::new(),
    }));
    let _ = state.apply(ArenaUiInput::ClickRematch);
    assert!(state.table.is_none());
    assert!(state.summary.is_none());
    assert!(state.inspector.pinned_card_id.is_none());
    assert!(state.expanded_token_clusters.is_empty());

    let mut nav = BoundedNavHistory {
        current: ArenaScreen::MainMenu,
        back_stack: Vec::new(),
        max_depth: 0,
    };
    nav.navigate_to(ArenaScreen::MultiplayerLobby);
    assert!(nav.is_within_cap());
    assert!(nav.back_stack.is_empty());
}

#[test]
fn arena_gui_state_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
