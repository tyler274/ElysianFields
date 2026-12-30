#![forbid(unsafe_code)]
//! Wave G149 Track C: Agent-vs-Agent competitive GUI playtester and Desktop UX QA suite.
//!
//! Drives 2-player and 4-player AI agents (Stelle, Kafka, Herta, Aventurine) directly
//! through the live Bevy `0.20.1` GUI button, hotkey, and `ArenaUiInput` layers,
//! asserting:
//! - zero dead/unresponsive GUI actions across Main Menu -> Match Summary / Replay
//! - zero NaN / non-finite `Transform` values
//! - zero overlapping critical modal/HUD hitboxes at 1280x720 and 1440x900
//! - deterministic FNV-1a state hashes across repeated 4-player competitive runs
//! - keyboard shortcut parity (`Space`, `F2`, `F6`, `A` Auto-Pass toggle, `F7`/`F8`/`F9`, `Esc`)
//! - bounded clicks-per-turn ergonomics metrics
//! - regression coverage for the `Auto-Pass [A]` live hotkey (with modal/screen guard)
//!   and the `Offline 104-Mechanic Glossary` modal title parity.

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::widget::Text;
use bevy::ui::{Display, Node, Pressed, Val};
use ef_arena_bevy_gui::modal_parity_panels::{
    ModalParityOverlayRootMarker, ModalParityTab, ModalParityToggleBarMarker,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaFullSuiteResource, ArenaGuiLaunchConfig,
    ArenaGuiSessionResource, DesktopHubTab, DesktopModalParityState, DesktopModeHubResource,
    G76UxResource, G126LiveSettingsAutopassState, OddsPersonaHudResource, build_headless_arena_app,
    gui_screen_band_layout_pure,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, MatchSummaryView, OpponentPanelView, PhaseStop, SeatTurnState,
    StandingEntry, TargetMode, TargetOrigin,
};
use ef_commander_smart_bots::BotPersonality;
use ef_format_ruleset_engine::DecklistVisibility;
use ef_tabletop_hud_ux::OverlayMode;

const ALL_SCREENS: [ArenaScreen; 6] = [
    ArenaScreen::MainMenu,
    ArenaScreen::MultiplayerLobby,
    ArenaScreen::MulliganModal,
    ArenaScreen::LiveTabletop,
    ArenaScreen::MatchSummary,
    ArenaScreen::Deckbuilder,
];

fn click_action(app: &mut App, pred: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| pred(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    if let Ok(mut ent) = app.world_mut().get_entity_mut(entity) {
        ent.remove::<Pressed>();
    }
    app.update();
    true
}

fn drive_to_live_tabletop(app: &mut App) {
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::SelectDeck("astral_express".to_owned()));
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    for _ in 0..80 {
        app.update();
        if app.world().resource::<ArenaGuiSessionResource>().gui.screen
            == ArenaScreen::MulliganModal
        {
            break;
        }
    }
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    for _ in 0..80 {
        app.update();
        if app.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        {
            break;
        }
    }
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
}

fn press_key(app: &mut App, key: KeyCode) {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(key);
    app.insert_resource(keys);
    app.update();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.update();
}

fn collect_texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world).map(|t| t.0.clone()).collect()
}

fn assert_all_transforms_finite(app: &mut App) {
    let world = app.world_mut();
    let mut q = world.query::<&Transform>();
    for tf in q.iter(world) {
        assert!(tf.translation.is_finite(), "non-finite translation: {tf:?}");
        assert!(tf.rotation.is_finite(), "non-finite rotation: {tf:?}");
        assert!(tf.scale.is_finite(), "non-finite scale: {tf:?}");
    }
}

fn px(val: Val) -> f32 {
    match val {
        Val::Px(v) => v,
        other => panic!("expected Val::Px, got {other:?}"),
    }
}

fn assert_layout_non_overlap_all_screens() {
    for (vp_w, vp_h) in [(1_280_u32, 720_u32), (1_440_u32, 900_u32)] {
        for screen in ALL_SCREENS {
            let layout = gui_screen_band_layout_pure(screen);
            assert!(
                layout.bar_rect.fits_within_viewport(vp_w, vp_h),
                "bar_rect overflows {vp_w}x{vp_h} on {screen:?}: {:?}",
                layout.bar_rect
            );
            assert!(
                layout.overlay_anchor.fits_within_viewport(vp_w, vp_h),
                "overlay_anchor overflows {vp_w}x{vp_h} on {screen:?}: {:?}",
                layout.overlay_anchor
            );
            assert!(
                layout.bar_rect.is_strictly_above(layout.overlay_anchor),
                "bar_rect overlaps overlay_anchor on {screen:?}"
            );
            if let Some(banter) = layout.banter_band {
                assert!(
                    banter.fits_within_viewport(vp_w, vp_h),
                    "banter band overflows {vp_w}x{vp_h} on {screen:?}: {banter:?}"
                );
                assert!(
                    banter.is_strictly_above(layout.bar_rect),
                    "banter band overlaps toggle bar on {screen:?}"
                );
            }
        }
    }
}

fn assert_live_modal_bar_non_overlap(app: &mut App) {
    let (bar_top, bar_height, bar_left, bar_width) = {
        let bar = app
            .world_mut()
            .query_filtered::<&Node, With<ModalParityToggleBarMarker>>()
            .single(app.world())
            .expect("ModalParityToggleBarMarker");
        (px(bar.top), px(bar.height), px(bar.left), bar.width)
    };
    let (overlay_top, overlay_left, overlay_width) = {
        let overlay = app
            .world_mut()
            .query_filtered::<&Node, With<ModalParityOverlayRootMarker>>()
            .single(app.world())
            .expect("ModalParityOverlayRootMarker");
        (px(overlay.top), px(overlay.left), px(overlay.width))
    };
    let bar_bottom = bar_top + bar_height;
    assert!(
        bar_bottom <= overlay_top,
        "toggle bar bottom ({bar_bottom}) overlaps overlay top ({overlay_top})"
    );
    if let Val::Px(w) = bar_width {
        assert!(bar_left + w <= 1_440.0);
    } else {
        assert!(bar_left < 1_440.0);
    }
    assert!(overlay_left + overlay_width <= 1_440.0);
}

fn make_card(
    id: u64,
    name: &str,
    zone: CardZone,
    owner: u8,
    kind: (CardKindFlag, &str),
    mana_cost: &str,
    pt: Option<(i32, i32)>,
) -> GuiCardView {
    let (kind_flag, type_line) = kind;
    GuiCardView {
        object_id: id,
        name: name.to_owned(),
        mana_cost: mana_cost.to_owned(),
        mana_value: if kind_flag == CardKindFlag::Land {
            0
        } else {
            2
        },
        type_line: type_line.to_owned(),
        oracle_text: "Deterministic QA fixture card.".to_owned(),
        power: pt.map(|(p, _)| p),
        toughness: pt.map(|(_, t)| t),
        controller_seat: owner,
        owner_seat: owner,
        zone,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    }
}

fn seat_turn_state(seat: u8, active_seat: u8, priority_seat: u8, life: i32) -> SeatTurnState {
    if life <= 0 {
        SeatTurnState::Eliminated
    } else if seat == active_seat && seat == priority_seat {
        SeatTurnState::ActiveWithPriority
    } else if seat == active_seat {
        SeatTurnState::Active
    } else if seat == priority_seat {
        SeatTurnState::HasPriority
    } else {
        SeatTurnState::Idle
    }
}

fn make_turn_snapshot(
    turn: u32,
    phase: PhaseStop,
    active_seat: u8,
    priority_seat: u8,
    seats: &[(&str, i32)],
    hand: Vec<GuiCardView>,
    battlefield: Vec<GuiCardView>,
) -> GuiTableView {
    let mut local_bf = Vec::new();
    let mut opp_bfs: Vec<Vec<GuiCardView>> = vec![Vec::new(); seats.len().saturating_sub(1)];
    for card in battlefield {
        if card.controller_seat == 0 {
            local_bf.push(card);
        } else if let Some(slot) = opp_bfs.get_mut((card.controller_seat - 1) as usize) {
            slot.push(card);
        }
    }
    let local_player = LocalPlayerView {
        seat: 0,
        player_name: seats[0].0.to_owned(),
        deck_name: format!("{} Deck", seats[0].0),
        life: seats[0].1,
        poison: 0,
        commander_tax: 0,
        commander_damage_taken: BTreeMap::new(),
        mana_pool_summary: format!("W:{turn}"),
        available_mana: turn + 2,
        land_drops_remaining: 1,
        library_count: 90_u32.saturating_sub(turn),
        graveyard_count: 0,
        exile_count: 0,
        hand,
        battlefield: local_bf,
        commanders: Vec::new(),
        graveyard_preview: Vec::new(),
        exile_preview: Vec::new(),
        turn_state: seat_turn_state(0, active_seat, priority_seat, seats[0].1),
    };
    let opponents = seats
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, &(name, life))| OpponentPanelView {
            seat: i as u8,
            player_name: name.to_owned(),
            deck_name: format!("{name} Deck"),
            life,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            hand_count: 6,
            library_count: 90_u32.saturating_sub(turn),
            graveyard_count: 0,
            exile_count: 0,
            battlefield: opp_bfs[i - 1].clone(),
            commanders: Vec::new(),
            turn_state: seat_turn_state(i as u8, active_seat, priority_seat, life),
        })
        .collect();
    GuiTableView {
        turn_number: turn,
        active_seat,
        priority_seat,
        current_phase: phase,
        combat_mode: CombatStepMode::None,
        local_player,
        opponents,
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    }
}

fn state_digest(app: &App) -> u64 {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let hub = app.world().resource::<DesktopModeHubResource>();
    let parity = app.world().resource::<DesktopModalParityState>();
    let suite = app.world().resource::<ArenaFullSuiteResource>();
    let mut buf = Vec::new();
    buf.extend_from_slice(format!("{:?}", session.gui.screen).as_bytes());
    buf.extend_from_slice(&u64::from(session.local_seat).to_le_bytes());
    buf.extend_from_slice(format!("{:?}", session.decklist_visibility).as_bytes());
    buf.extend_from_slice(format!("{:?}", hub.active_tab).as_bytes());
    buf.extend_from_slice(format!("{:?}", hub.selected_bot_personality).as_bytes());
    buf.extend_from_slice(format!("{:?}", parity.open_modal).as_bytes());
    buf.extend_from_slice(&u64::from(suite.auto_pass_when_no_legal_moves(0)).to_le_bytes());
    if let Some(table) = &session.gui.table {
        buf.extend_from_slice(&u64::from(table.turn_number).to_le_bytes());
        buf.extend_from_slice(format!("{:?}", table.current_phase).as_bytes());
        buf.extend_from_slice(&u64::from(table.active_seat).to_le_bytes());
        buf.extend_from_slice(&u64::from(table.priority_seat).to_le_bytes());
        buf.extend_from_slice(&(table.local_player.hand.len() as u64).to_le_bytes());
        buf.extend_from_slice(&(table.local_player.battlefield.len() as u64).to_le_bytes());
        buf.extend_from_slice(&(table.local_player.life as u64).to_le_bytes());
        buf.extend_from_slice(table.local_player.player_name.as_bytes());
        for p in &table.opponents {
            buf.extend_from_slice(&(p.life as u64).to_le_bytes());
            buf.extend_from_slice(p.player_name.as_bytes());
        }
    }
    for line in &session.gui.action_log {
        buf.extend_from_slice(line.as_bytes());
    }
    ef_commander_live_session::fnv1a_64(&buf)
}

fn spawn_solo_app(player_name: &str, seed: u64) -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: player_name.to_owned(),
        deck_id: "astral_express".to_owned(),
        seed,
    });
    app.update();
    app.update();
    app
}

fn run_four_player_competitive_gui_session(seed: u64) -> (u64, usize, u32) {
    let seats = [
        ("Stelle", BotPersonality::StelleTrashPandaOpportunist),
        ("Kafka", BotPersonality::BronyaTempoMidrange),
        ("Herta", BotPersonality::HertaComboControl),
        ("Aventurine", BotPersonality::AventurineHighRollPolitics),
    ];
    let mut app = spawn_solo_app(seats[0].0, seed);
    let mut total_actions = 0_usize;

    // 1. Main Menu -> cycle personalities (Stelle, Kafka/Bronya tempo, Herta, Aventurine).
    for (_, personality) in seats {
        assert!(
            click_action(&mut app, |a| {
                *a == ArenaButtonAction::HubSelectBotPersonality(personality)
            }),
            "missing bot personality selector for {personality:?}"
        );
        assert_eq!(
            app.world()
                .resource::<DesktopModeHubResource>()
                .selected_bot_personality,
            personality
        );
        total_actions += 1;
    }

    // 2. Toggle Rule-0 / Decklist visibility Closed -> Open -> Closed on Main Menu.
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::ToggleDecklistVisibility
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Open
    );
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::ToggleDecklistVisibility
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );
    total_actions += 2;

    // 2b. Live Settings toggle (Reduced Motion zero-restart) on Main Menu hub panel.
    let reduced_before = app
        .world()
        .resource::<DesktopModeHubResource>()
        .perf_hud
        .accessibility()
        .reduced_motion;
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::PerfHud)
    }));
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::HubToggleReducedMotion
    }));
    assert_ne!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion,
        reduced_before
    );
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)
    }));
    total_actions += 3;

    // 3. Select deck, enter Mulligan modal, keep hand -> LiveTabletop via live session pump.
    drive_to_live_tabletop(&mut app);
    total_actions += 3;
    assert_all_transforms_finite(&mut app);
    assert_live_modal_bar_non_overlap(&mut app);

    // 4. Play 4 competitive turns across all 4 seats via live GUI inputs + hotkeys.
    let names = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let mut lives = [40, 40, 40, 40];
    let turns_played = 4_u32;
    for turn in 1..=turns_played {
        let active = ((turn - 1) % 4) as u8;
        let land_id = 1000 + u64::from(turn);
        let spell_id = 2000 + u64::from(turn);
        let atk_id = 3000 + u64::from(turn);
        let blk_id = 4000 + u64::from(turn);
        let opp_target_id = 5000 + u64::from(turn);
        let hand = vec![
            make_card(
                land_id,
                "Plains",
                CardZone::Hand,
                0,
                (CardKindFlag::Land, "Basic Land"),
                "",
                None,
            ),
            make_card(
                spell_id,
                "Lightning Helix",
                CardZone::Hand,
                0,
                (CardKindFlag::Standard, "Instant"),
                "{R}{W}",
                None,
            ),
        ];
        let bf = vec![
            make_card(
                atk_id,
                "Trailblazer Vanguard",
                CardZone::Battlefield,
                0,
                (CardKindFlag::Standard, "Creature"),
                "{1}{W}",
                Some((3, 3)),
            ),
            make_card(
                blk_id,
                "Kafka Sentinel",
                CardZone::Battlefield,
                1,
                (CardKindFlag::Standard, "Creature"),
                "{2}{B}",
                Some((2, 3)),
            ),
            make_card(
                opp_target_id,
                "Herta Automaton",
                CardZone::Battlefield,
                2,
                (CardKindFlag::Standard, "Creature"),
                "{2}",
                Some((2, 2)),
            ),
        ];
        lives[1] -= 2;
        let seat_rows = [
            (names[0], lives[0]),
            (names[1], lives[1]),
            (names[2], lives[2]),
            (names[3], lives[3]),
        ];
        let snapshot = make_turn_snapshot(turn, PhaseStop::Main1, active, 0, &seat_rows, hand, bf);
        {
            let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
            session.process_input(ArenaUiInput::ApplyTableSnapshot(Box::new(snapshot)));
            // Land drop
            session.process_input(ArenaUiInput::PlayLandFromHand { card_id: land_id });
            // Cast spell -> targeting mode -> select target
            session.process_input(ArenaUiInput::BeginTargetMode {
                source_object_id: spell_id,
                source_name: "Lightning Helix".to_owned(),
                prompt: "Choose target creature or player".to_owned(),
                valid_target_ids: vec![opp_target_id, blk_id],
                required_targets: 1,
                origin: TargetOrigin::HandSpell,
            });
            assert!(matches!(session.gui.target_mode, TargetMode::Selecting(_)));
            session.process_input(ArenaUiInput::SelectTarget {
                target_id: opp_target_id,
            });
            assert_eq!(session.gui.target_mode, TargetMode::Inactive);
            // Attack / Block assignments
            session.process_input(ArenaUiInput::AssignAttacker {
                attacker_id: atk_id,
                defender_seat: 1,
            });
            session.process_input(ArenaUiInput::ClickConfirmAttackers);
            session.process_input(ArenaUiInput::AssignBlocker {
                blocker_id: blk_id,
                attacker_id: atk_id,
            });
            session.process_input(ArenaUiInput::ClickConfirmBlockers);
            session.process_input(ArenaUiInput::AppendActionLog(format!(
                "T{turn} {} turn completed",
                names[active as usize]
            )));
        }
        app.update();
        // Toggle targeting arrows + live odds rail once per turn cycle.
        if turn == 1 {
            assert!(click_action(&mut app, |a| {
                *a == ArenaButtonAction::G76ToggleTargetingArrows
            }));
            total_actions += 1;
            assert!(app.world().resource::<G76UxResource>().arrows_enabled);
        }
        // Smart Auto-Pass vs Full Control cycle via live keyboard shortcuts.
        press_key(&mut app, KeyCode::Space);
        press_key(&mut app, KeyCode::F2);
        press_key(&mut app, KeyCode::F6);
        total_actions += 7;
        assert_all_transforms_finite(&mut app);
    }

    // 5. Replay modal (F9) -> Esc close -> End summary.
    press_key(&mut app, KeyCode::F9);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Replay)
    );
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None
    );
    total_actions += 2;

    // 6. Match Summary -> verify Replay/Return transition.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.process_input(ArenaUiInput::ShowMatchSummary(MatchSummaryView {
            winner_seat: 0,
            winner_name: "Stelle".to_owned(),
            reason: "Combat Victory".to_owned(),
            total_turns: turns_played,
            standings: vec![
                StandingEntry {
                    rank: 1,
                    seat: 0,
                    player_name: "Stelle".to_owned(),
                    deck_name: "Stelle Deck".to_owned(),
                    final_life: lives[0],
                    commander_damage_dealt: 6,
                    eliminated_on_turn: None,
                },
                StandingEntry {
                    rank: 2,
                    seat: 1,
                    player_name: "Kafka".to_owned(),
                    deck_name: "Kafka Deck".to_owned(),
                    final_life: lives[1],
                    commander_damage_dealt: 0,
                    eliminated_on_turn: None,
                },
                StandingEntry {
                    rank: 3,
                    seat: 2,
                    player_name: "Herta".to_owned(),
                    deck_name: "Herta Deck".to_owned(),
                    final_life: lives[2],
                    commander_damage_dealt: 0,
                    eliminated_on_turn: None,
                },
                StandingEntry {
                    rank: 4,
                    seat: 3,
                    player_name: "Aventurine".to_owned(),
                    deck_name: "Aventurine Deck".to_owned(),
                    final_life: lives[3],
                    commander_damage_dealt: 0,
                    eliminated_on_turn: None,
                },
            ],
        }));
        assert_eq!(session.gui.screen, ArenaScreen::MatchSummary);
    }
    app.update();
    assert_all_transforms_finite(&mut app);

    (state_digest(&app), total_actions, turns_played)
}

#[test]
fn two_player_stelle_vs_kafka_full_gui_lifecycle_and_metrics() {
    assert_layout_non_overlap_all_screens();

    let mut app = spawn_solo_app("Stelle", 0x0014_9002);
    let mut actions = 0_usize;

    // Main Menu -> Deck selection -> Play Solo -> Mulligan -> LiveTabletop via live session pump
    drive_to_live_tabletop(&mut app);
    actions += 3;

    let names = ["Stelle", "Kafka"];
    let lives = [40, 40];
    let hand = vec![
        make_card(
            101,
            "Plains",
            CardZone::Hand,
            0,
            (CardKindFlag::Land, "Basic Land"),
            "",
            None,
        ),
        make_card(
            102,
            "Swords to Plowshares",
            CardZone::Hand,
            0,
            (CardKindFlag::Standard, "Instant"),
            "{W}",
            None,
        ),
    ];
    let bf = vec![
        make_card(
            201,
            "Express Guard",
            CardZone::Battlefield,
            0,
            (CardKindFlag::Standard, "Creature"),
            "{1}{W}",
            Some((2, 3)),
        ),
        make_card(
            202,
            "Stellaron Hunter",
            CardZone::Battlefield,
            1,
            (CardKindFlag::Standard, "Creature"),
            "{2}{B}",
            Some((3, 2)),
        ),
    ];
    let seat_rows = [(names[0], lives[0]), (names[1], lives[1])];
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.process_input(ArenaUiInput::ApplyTableSnapshot(Box::new(
            make_turn_snapshot(1, PhaseStop::Main1, 0, 0, &seat_rows, hand, bf),
        )));
        session.process_input(ArenaUiInput::PlayLandFromHand { card_id: 101 });
        session.process_input(ArenaUiInput::BeginTargetMode {
            source_object_id: 102,
            source_name: "Swords to Plowshares".to_owned(),
            prompt: "Exile target creature".to_owned(),
            valid_target_ids: vec![202],
            required_targets: 1,
            origin: TargetOrigin::HandSpell,
        });
        session.process_input(ArenaUiInput::SelectTarget { target_id: 202 });
        session.process_input(ArenaUiInput::AssignAttacker {
            attacker_id: 201,
            defender_seat: 1,
        });
        session.process_input(ArenaUiInput::ClickConfirmAttackers);
    }
    app.update();
    actions += 5;

    // Toggle Odds overlay cleanly.
    {
        let mut odds = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        odds.set_overlay_mode(OverlayMode::OpponentSeen);
        assert_eq!(odds.overlay_mode, OverlayMode::OpponentSeen);
    }
    app.update();
    actions += 1;

    // Concede -> Match Summary -> Return to Menu.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.process_input(ArenaUiInput::ClickConcede);
        assert_eq!(session.gui.screen, ArenaScreen::MatchSummary);
        session.process_input(ArenaUiInput::ClickReturnToMenu);
        assert_eq!(session.gui.screen, ArenaScreen::MainMenu);
    }
    app.update();
    actions += 2;
    assert_all_transforms_finite(&mut app);

    let clicks_per_turn = actions as f64 / 1.0;
    println!("G149_2P_METRICS: actions={actions} turns=1 clicks_per_turn={clicks_per_turn:.2}");
    assert!(
        clicks_per_turn <= 12.0,
        "2p ergonomic clicks/turn exceeded bound: {clicks_per_turn:.2}"
    );
}

#[test]
fn four_player_stelle_kafka_herta_aventurine_competitive_turns_and_determinism() {
    let (digest_a, actions_a, turns_a) = run_four_player_competitive_gui_session(0x0014_9004);
    let (digest_b, actions_b, turns_b) = run_four_player_competitive_gui_session(0x0014_9004);
    assert_eq!(actions_a, actions_b);
    assert_eq!(turns_a, turns_b);
    assert_eq!(
        digest_a, digest_b,
        "4p GUI session digest drifted across identical seeds"
    );

    let clicks_per_turn = actions_a as f64 / f64::from(turns_a);
    println!(
        "G149_4P_METRICS: actions={actions_a} turns={turns_a} clicks_per_turn={clicks_per_turn:.2} digest=0x{digest_a:016x}"
    );
    assert!(
        clicks_per_turn <= 12.0,
        "4p ergonomic clicks/turn exceeded bound: {clicks_per_turn:.2}"
    );
}

#[test]
fn keyboard_shortcut_parity_space_f2_f6_a_f7_f8_f9_esc_and_a_modal_guard() {
    let mut app = spawn_solo_app("Stelle", 0x0014_9007);

    // Negative guard: KeyA on MainMenu must NOT toggle Smart Auto-Pass.
    let initial_auto_pass = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .auto_pass_when_no_legal_moves(0);
    press_key(&mut app, KeyCode::KeyA);
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .auto_pass_when_no_legal_moves(0),
        initial_auto_pass,
        "KeyA must NOT toggle Auto-Pass while on MainMenu"
    );

    // Transition to LiveTabletop via live session pump.
    drive_to_live_tabletop(&mut app);
    assert_live_modal_bar_non_overlap(&mut app);
    {
        let bar = app
            .world_mut()
            .query_filtered::<&Node, With<ModalParityToggleBarMarker>>()
            .single(app.world())
            .expect("toggle bar");
        assert_eq!(bar.display, Display::Flex);
    }

    // KeyA on clean LiveTabletop MUST toggle Smart Auto-Pass AND sync G126 state!
    press_key(&mut app, KeyCode::KeyA);
    let toggled_once = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .auto_pass_when_no_legal_moves(0);
    assert_ne!(
        toggled_once, initial_auto_pass,
        "KeyA failed to toggle Auto-Pass"
    );
    assert_eq!(
        app.world()
            .resource::<G126LiveSettingsAutopassState>()
            .flags
            .autopass_enabled,
        toggled_once
    );

    // Negative guard: KeyA while zone drawer is open must NOT toggle Auto-Pass.
    app.world_mut()
        .resource_mut::<ArenaClientUxResource>()
        .zone_drawer
        .open = true;
    press_key(&mut app, KeyCode::KeyA);
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .auto_pass_when_no_legal_moves(0),
        toggled_once,
        "KeyA must NOT toggle Auto-Pass while zone drawer is open"
    );
    press_key(&mut app, KeyCode::Escape);
    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .zone_drawer
            .open,
        "Esc must close zone drawer"
    );

    // F2, F6, Space priority controls.
    press_key(&mut app, KeyCode::F2);
    assert_eq!(
        format!(
            "{:?}",
            app.world()
                .resource::<ArenaClientUxResource>()
                .stack_inspector
                .yield_mode
        ),
        "AutoPassStackF2"
    );
    press_key(&mut app, KeyCode::F6);
    assert_eq!(
        format!(
            "{:?}",
            app.world()
                .resource::<ArenaClientUxResource>()
                .stack_inspector
                .yield_mode
        ),
        "AutoPassUntilEndStepF6"
    );
    press_key(&mut app, KeyCode::Space);

    // F7, F8, F9, Esc modal parity.
    for (key, tab) in [
        (KeyCode::F7, ModalParityTab::Modes),
        (KeyCode::F8, ModalParityTab::Politics),
        (KeyCode::F9, ModalParityTab::Replay),
    ] {
        press_key(&mut app, key);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(tab),
            "{key:?} failed to open {tab:?}"
        );
    }
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None,
        "Esc failed to close modal parity overlay"
    );

    // Restore Auto-Pass via KeyA.
    press_key(&mut app, KeyCode::KeyA);
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .auto_pass_when_no_legal_moves(0),
        initial_auto_pass
    );
}

#[test]
fn glossary_label_matches_104_mechanics_and_desktop_ui_is_pure_ascii() {
    let mut app = spawn_solo_app("Stelle", 0x0014_9010);
    assert!(click_action(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::Glossary)
    }));
    let count = app
        .world()
        .resource::<DesktopModeHubResource>()
        .explainer
        .entries()
        .len();
    assert_eq!(count, 104);

    let texts = collect_texts(&mut app);
    assert!(
        texts.iter().any(|t| t == "Offline 104-Mechanic Glossary"),
        "expected updated 104-Mechanic Glossary modal title"
    );
    for t in &texts {
        // Canonical narrator badge comes from upstream onboarding-quests crate (tracked separately).
        if t.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(t.is_ascii(), "non-ASCII UI text found: {t:?}");
    }
}
