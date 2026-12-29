//! Integration tests for G73 mounted MTG Arena features in `ef-wasm-web-client`.

#![forbid(unsafe_code)]

use ef_arena_board_presets::{BrowsableZone, ExileSubFilter};
use ef_commander_live_session::{
    CardView, PublicSeatView, RedactedTableSnapshot, SessionPhase, StackItemView,
};
use ef_mtg_rules::{
    CardDefId, CardKind, ManaCost, ManaPool, ObjectId, Phase, PlayerId, PlayerStatus, SpellTiming,
};
use ef_stack_trigger_ux::{
    LegalMovesSummary, PriorityHoldMode, PriorityPreferences, SeatId, should_auto_pass_priority,
};
use ef_turn_phase_cinema_ux::{PhaseRailState, PhaseRailStep, StopPinScope};
use ef_wasm_web_client::arena_features::{
    build_stack_tower_view, build_zone_browser_modal_view, is_current_step_pinned,
};
use ef_wasm_web_client::{WasmArenaController, WasmCommand};

#[test]
fn smart_auto_pass_defaults_on_and_toggles_off() {
    let mut ctrl = WasmArenaController::new();
    let initial = ctrl.snapshot();
    assert!(
        initial.priority_controls.auto_pass_no_moves,
        "Smart Auto-Pass must default to ON"
    );
    assert!(!initial.priority_controls.full_control);

    let toggled_off = ctrl.handle_command(WasmCommand::ToggleAutoPassNoMoves);
    assert!(!toggled_off.priority_controls.auto_pass_no_moves);
    assert!(toggled_off.last_status.ends_with(":off"));

    let toggled_on = ctrl.handle_command(WasmCommand::ToggleAutoPassNoMoves);
    assert!(toggled_on.priority_controls.auto_pass_no_moves);
    assert!(toggled_on.last_status.ends_with(":on"));
}

#[test]
fn smart_auto_pass_full_control_and_pinned_stop_override() {
    let mut prefs = PriorityPreferences::default();
    let no_moves = LegalMovesSummary::default();

    // Default ON + Normal + unpinned + no moves -> auto-passes.
    assert!(should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &no_moves
    ));

    // Pinned stop overrides auto-pass.
    let mut rail = PhaseRailState::new(1, 0, 0, PhaseRailStep::Main1);
    let _ = rail.toggle_stop_pin(0, PhaseRailStep::Main1, StopPinScope::OwnTurn);
    assert!(is_current_step_pinned(&rail, 0, 0, Phase::PrecombatMain));
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        true,
        &no_moves
    ));

    // HoldFullControl overrides auto-pass even when unpinned.
    prefs.set_mode(PriorityHoldMode::HoldFullControl);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &no_moves
    ));

    // Controller command toggles Full Control cleanly.
    let mut ctrl = WasmArenaController::new();
    let fc_on = ctrl.handle_command(WasmCommand::ToggleFullControl);
    assert!(fc_on.priority_controls.full_control);
    let fc_off = ctrl.handle_command(WasmCommand::ToggleFullControl);
    assert!(!fc_off.priority_controls.full_control);
}

#[test]
fn smart_auto_pass_respects_opponent_with_moves_and_pending_choices() {
    let prefs = PriorityPreferences::default();
    let opp_with_spell = LegalMovesSummary {
        castable_spells: 1,
        ..LegalMovesSummary::default()
    };
    let pending = LegalMovesSummary {
        pending_choice: true,
        ..LegalMovesSummary::default()
    };
    let empty = LegalMovesSummary::default();

    // Seat 0 with no moves auto-passes, while Seat 1 with a castable spell still gets priority.
    assert!(should_auto_pass_priority(SeatId(0), &prefs, false, &empty));
    assert!(!should_auto_pass_priority(
        SeatId(1),
        &prefs,
        false,
        &opp_with_spell
    ));
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &pending
    ));
}

#[test]
fn stack_tower_orders_bottom_to_top_with_resolves_next_and_cr_603_3b() {
    let mut snap = empty_table_snapshot();
    // RedactedTableSnapshot stores stack top-to-bottom (index 0 resolves next).
    snap.stack_top_to_bottom = vec![
        StackItemView {
            stack_item_id: ObjectId(3),
            source_object_id: ObjectId(30),
            name: "Trigger B".to_owned(),
            controller: PlayerId(0),
            is_spell: false,
            targets: Vec::new(),
            effect_label: "Draw a card".to_owned(),
        },
        StackItemView {
            stack_item_id: ObjectId(2),
            source_object_id: ObjectId(20),
            name: "Trigger A".to_owned(),
            controller: PlayerId(0),
            is_spell: false,
            targets: Vec::new(),
            effect_label: "Gain 1 life".to_owned(),
        },
        StackItemView {
            stack_item_id: ObjectId(1),
            source_object_id: ObjectId(10),
            name: "Base Spell".to_owned(),
            controller: PlayerId(1),
            is_spell: true,
            targets: Vec::new(),
            effect_label: "Deal 2 damage".to_owned(),
        },
    ];

    let tower = build_stack_tower_view(Some(&snap));
    assert_eq!(tower.total_items, 3);
    assert_eq!(tower.items_bottom_to_top[0].name, "Base Spell");
    assert!(!tower.items_bottom_to_top[0].resolves_next);
    assert_eq!(tower.items_bottom_to_top[2].name, "Trigger B");
    assert!(tower.items_bottom_to_top[2].resolves_next);
    assert!(tower.cr_603_3b_active);
    assert!(
        tower
            .cr_603_3b_note
            .as_deref()
            .is_some_and(|n| n.contains("CR 603.3b"))
    );
}

#[test]
fn scryfall_card_search_filters_and_reports_graceful_syntax_errors() {
    let mut ctrl = WasmArenaController::new();
    let all = ctrl.handle_command(WasmCommand::SearchCards {
        query: String::new(),
    });
    assert!(all.card_search.total_scanned > 0);
    assert_eq!(all.card_search.match_count, all.card_search.total_scanned);
    assert!(all.card_search.error.is_none());
    assert!(!all.card_search.facet_pills.is_empty());

    let filtered = ctrl.handle_command(WasmCommand::SearchCards {
        query: "mv<=3 is:commander".to_owned(),
    });
    assert!(filtered.card_search.error.is_none());
    assert!(filtered.card_search.match_count <= all.card_search.match_count);
    assert!(
        filtered
            .card_search
            .matches
            .iter()
            .all(|c| c.is_commander && c.mana_value <= 3)
    );

    let bad = ctrl.handle_command(WasmCommand::SearchCards {
        query: "mv>=(((".to_owned(),
    });
    assert!(bad.card_search.error.is_some());
    assert_eq!(bad.card_search.match_count, 0);
}

#[test]
fn deck_vault_bracket_badge_and_london_mulligan_goldfish() {
    let mut ctrl = WasmArenaController::new();
    let selected = ctrl.handle_command(WasmCommand::SelectVaultDeck {
        deck_id: "penacony_reverie".to_owned(),
    });
    assert_eq!(selected.deck_vault.selected_deck_id, "penacony_reverie");
    assert!((1..=5).contains(&selected.deck_vault.bracket));
    assert!(
        selected.deck_vault.bracket >= 3,
        "optimized dimir list should rate >= Bracket 3"
    );

    let drawn = ctrl.handle_command(WasmCommand::GoldfishDrawHand { seed: Some(1337) });
    let hand = drawn.deck_vault.goldfish_hand.as_ref().expect("hand drawn");
    assert_eq!(hand.kept_hand.len(), 7);
    assert_eq!(hand.mulligans_taken, 0);
    let coach = hand
        .coach
        .as_ref()
        .expect("mulligan coach evaluation present");
    assert!(
        ["Strong Keep", "Keep", "Borderline", "Mulligan"].contains(&coach.verdict_badge.as_str()),
        "unexpected coach verdict badge: {}",
        coach.verdict_badge
    );
    assert!(coach.score_bps <= 10_000);
    assert!(!coach.coaching_tip.is_empty());
    assert!(coach.bottom_choices.is_empty());
    let stats = drawn
        .deck_vault
        .goldfish_stats
        .as_ref()
        .expect("stats computed");
    assert!(stats.t4_play_bps <= 10_000);

    let mull = ctrl.handle_command(WasmCommand::GoldfishMulligan);
    assert_eq!(mull.deck_vault.goldfish_mulligans, 1);

    let kept = ctrl.handle_command(WasmCommand::GoldfishKeep);
    assert!(kept.deck_vault.goldfish_kept);

    // Second Commander mulligan requires putting 1 card on the bottom -> coach recommends bottom card.
    let mull2 = ctrl.handle_command(WasmCommand::GoldfishMulligan);
    assert_eq!(mull2.deck_vault.goldfish_mulligans, 2);
    let coach2 = mull2
        .deck_vault
        .goldfish_hand
        .as_ref()
        .and_then(|h| h.coach.as_ref())
        .expect("coach evaluation present on paid mulligan");
    assert_eq!(coach2.expected_bottom_count, 1);
    assert_eq!(coach2.bottom_choices.len(), 1);
    assert!(coach2.bottom_summary.is_some());
    assert!(!coach2.bottom_choices[0].rationale.is_empty());
}

#[test]
fn cosmetics_exposes_12_svg_sleeves_and_7_planetary_playmats_without_external_urls() {
    let mut ctrl = WasmArenaController::new();
    let snap = ctrl.snapshot();
    assert_eq!(snap.cosmetics.sleeves.len(), 12);
    assert_eq!(snap.cosmetics.playmats.len(), 7);
    assert!(snap.cosmetics.selected_sleeve_svg.contains("<svg"));

    let alt_sleeve_id = snap.cosmetics.sleeves[1].id.clone();
    let alt_playmat_id = snap.cosmetics.playmats[1].id.clone();

    let updated = ctrl.handle_command(WasmCommand::SelectSleeve {
        sleeve_id: alt_sleeve_id.clone(),
    });
    assert_eq!(updated.cosmetics.selected_sleeve_id, alt_sleeve_id);
    assert!(!updated.cosmetics.selected_sleeve_svg.contains("https://"));

    let mat = ctrl.handle_command(WasmCommand::SelectPlaymat {
        playmat_id: alt_playmat_id.clone(),
    });
    assert_eq!(mat.cosmetics.selected_playmat_id, alt_playmat_id);
    assert!(mat.cosmetics.active_palette.surface_hex.starts_with('#'));
}

#[test]
fn zone_browser_redacts_opponent_face_down_exile_and_filters_by_seat() {
    let mut snap = empty_table_snapshot();
    snap.exile_zone = vec![
        sample_card(101, "Path Target", PlayerId(0), CardKind::Creature),
        sample_card(102, "Face-Down Card", PlayerId(1), CardKind::Instant),
    ];
    snap.seats[0]
        .graveyard
        .push(sample_card(201, "Opt", PlayerId(0), CardKind::Instant));
    snap.seats[1].graveyard.push(sample_card(
        202,
        "Doom Blade",
        PlayerId(1),
        CardKind::Instant,
    ));

    let exile = build_zone_browser_modal_view(
        Some(&snap),
        true,
        BrowsableZone::Exile,
        None,
        ExileSubFilter::All,
        "",
    );
    assert_eq!(exile.counts.exile, 2);
    assert_eq!(exile.counts.exile_face_up, 1);
    assert_eq!(exile.counts.exile_face_down, 1);
    let hidden = exile
        .cards
        .iter()
        .find(|c| c.owner_seat == 1)
        .expect("opponent card");
    assert!(
        hidden.is_redacted,
        "opponent face-down exile card must stay redacted"
    );

    let gy_seat1 = build_zone_browser_modal_view(
        Some(&snap),
        true,
        BrowsableZone::Graveyard,
        Some(1),
        ExileSubFilter::All,
        "",
    );
    assert_eq!(gy_seat1.cards.len(), 1);
    assert_eq!(gy_seat1.cards[0].name, "Doom Blade");
}

#[test]
fn json_command_roundtrip_for_all_g73_commands() {
    let mut ctrl = WasmArenaController::new();
    let cmds = [
        r#"{"cmd":"ToggleAutoPassNoMoves"}"#,
        r#"{"cmd":"ToggleFullControl"}"#,
        r#"{"cmd":"SearchCards","payload":{"query":"c:u"}}"#,
        r#"{"cmd":"SelectVaultDeck","payload":{"deck_id":"belobog_citadel"}}"#,
        r#"{"cmd":"GoldfishDrawHand","payload":{"seed":99}}"#,
        r#"{"cmd":"GoldfishMulligan"}"#,
        r#"{"cmd":"GoldfishKeep"}"#,
        r#"{"cmd":"OpenZoneBrowser","payload":{"zone":"command_zone"}}"#,
        r#"{"cmd":"CloseZoneBrowser"}"#,
    ];
    for raw in cmds {
        let out = ctrl.handle_command_json(raw);
        let parsed: serde_json::Value = serde_json::from_str(&out).expect("valid JSON snapshot");
        assert!(parsed.get("priority_controls").is_some());
        assert!(parsed.get("stack_tower").is_some());
        assert!(parsed.get("card_search").is_some());
        assert!(parsed.get("deck_vault").is_some());
        assert!(parsed.get("cosmetics").is_some());
        assert!(parsed.get("zone_browser").is_some());
    }
}

fn empty_table_snapshot() -> RedactedTableSnapshot {
    let seat0 = PublicSeatView {
        player: PlayerId(0),
        display_name: "Trailblazer".to_owned(),
        role: ef_commander_live_session::SeatRole::Human,
        deck_id: ef_commander_live_session::DeckId::AstralExpress,
        life: 40,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 7,
        library_count: 92,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: Vec::new(),
        command_zone: Vec::new(),
        commander_tax: Default::default(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    };
    let seat1 = PublicSeatView {
        player: PlayerId(1),
        display_name: "Bot".to_owned(),
        role: ef_commander_live_session::SeatRole::Bot,
        deck_id: ef_commander_live_session::DeckId::PenaconyReverie,
        ..seat0.clone()
    };
    RedactedTableSnapshot {
        viewer: PlayerId(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number: 1,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(0),
        priority_player: Some(PlayerId(0)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 92,
        seats: vec![seat0, seat1],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: Default::default(),
        commander_damage_matrix: Default::default(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

fn sample_card(id: u64, name: &str, owner: PlayerId, kind: CardKind) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId(id.to_string()),
        name: name.to_owned(),
        kind,
        timing: SpellTiming::Instant,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: Default::default(),
        target_requirement: Default::default(),
        spell_effect: None,
        owner,
        controller: owner,
        tapped: false,
        summoning_sickness: ef_mtg_rules::SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
        commander_status: ef_mtg_rules::CommanderStatus::default(),
    }
}
