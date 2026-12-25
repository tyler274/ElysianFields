use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    Board3dBudget, CameraFocusTarget, ClusterSplitRequest, CombatRole, FullControlMode, LoopAction,
    ModelLodTier, SfxCue, TableViewportMode, TacticalClarityMode,
};
use ef_match_controller::{
    MatchCommand, MatchController, MatchError, MatchFormatConfig, MatchPhase, ParityAxisKind,
    evaluate_arena_parity_matrix, fnv1a_64, parse_step_key, replay_transcript,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind,
    MulliganPhase, Rarity, SideboardSwap,
};
use ef_mtg_rules::{
    AbilityEffectKind, CardDefId, CardKind, Color, ColorIdentity, CommanderLegality,
    CommanderStatus, GameAction, ManaCost, ObjectId, ObjectMetadata, Phase, PlayerId, PlayerStatus,
    SpellStackPayload, SpellTiming, StackItem, StackItemKind, SummoningSickness, TargetRequirement,
};

fn sample_catalog() -> CardCatalogSnapshot {
    let basic = |id: &str, name: &str, oracle: &str| CatalogCardEntry {
        id: CardDefId::new(id),
        name: name.to_owned(),
        set_code: "CORE".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: ColorIdentity::EMPTY,
        colors: ColorIdentity::EMPTY,
        mana_value: 0,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Common,
        type_line: format!("Basic Land — {name}"),
        oracle_text: oracle.to_owned(),
        path_tag: None,
        land_kind: LandKind::BasicLand,
        is_legendary: false,
        commander_legality: CommanderLegality::NotEligible,
    };

    CardCatalogSnapshot::new(vec![
        basic("plains", "Plains", "Add W."),
        basic("mountain", "Mountain", "Add R."),
        basic("forest", "Forest", "Add G."),
        CatalogCardEntry {
            id: CardDefId::new("bolt"),
            name: "Arc Spark".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("10".to_owned()),
            color_identity: ColorIdentity::from_color(Color::Red),
            colors: ColorIdentity::from_color(Color::Red),
            mana_value: 1,
            color_pips: BTreeMap::from([(Color::Red, 1)]),
            rarity: Rarity::Uncommon,
            type_line: "Instant".to_owned(),
            oracle_text: "Deal 3 damage to target.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("guard"),
            name: "Starlight Sentinel".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("11".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White),
            colors: ColorIdentity::from_color(Color::White),
            mana_value: 2,
            color_pips: BTreeMap::from([(Color::White, 1)]),
            rarity: Rarity::Rare,
            type_line: "Creature — Soldier".to_owned(),
            oracle_text: "Steady defender.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("cmd-sol"),
            name: "Astra, Star Conductor".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White)
                .union(ColorIdentity::from_color(Color::Red)),
            colors: ColorIdentity::from_color(Color::White)
                .union(ColorIdentity::from_color(Color::Red)),
            mana_value: 4,
            color_pips: BTreeMap::from([(Color::White, 1), (Color::Red, 1)]),
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature — Conductor".to_owned(),
            oracle_text: "Lead the fleet.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
    ])
}

fn standard_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(4, "Arc Spark"));
    deck.deck.push(DeckEntry::new(56, "Mountain"));
    deck.sideboard.push(DeckEntry::new(4, "Starlight Sentinel"));
    deck.sideboard.push(DeckEntry::new(11, "Plains"));
    deck
}

fn commander_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Astra, Star Conductor"));
    deck.deck.push(DeckEntry::new(1, "Arc Spark"));
    deck.deck.push(DeckEntry::new(48, "Plains"));
    deck.deck.push(DeckEntry::new(50, "Mountain"));
    deck
}

fn make_1v1_controller(seed: u64) -> MatchController {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut decks = BTreeMap::new();
    let _ = decks.insert(p1, standard_deck());
    let _ = decks.insert(p2, standard_deck());
    let cfg = MatchFormatConfig {
        format: DeckFormat::Standard60,
        best_of: 3,
        free_first_mulligan: false,
        seat_order: vec![p1, p2],
        human_seats: vec![p1],
        budget_3d: Board3dBudget::default(),
    };
    MatchController::new(seed, cfg, decks, sample_catalog()).expect("build 1v1 controller")
}

fn make_4p_commander_controller(seed: u64) -> MatchController {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut decks = BTreeMap::new();
    for &seat in &seats {
        let _ = decks.insert(seat, commander_deck());
    }
    let cfg = MatchFormatConfig {
        format: DeckFormat::Commander100,
        best_of: 1,
        free_first_mulligan: true,
        seat_order: seats,
        human_seats: vec![PlayerId(1)],
        budget_3d: Board3dBudget::default(),
    };
    MatchController::new(seed, cfg, decks, sample_catalog()).expect("build 4p controller")
}

fn advance_to_active_game(ctrl: &mut MatchController) {
    let seats = ctrl.config().seat_order.clone();
    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate decks");
    let winner = ctrl.coin_flip_winner().expect("coin flip winner");
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: winner,
        go_first: true,
    })
    .expect("choose play");
    for &seat in &seats {
        ctrl.submit_player_command(MatchCommand::MulliganDraw { player: seat })
            .expect("draw opening hand");
        ctrl.submit_player_command(MatchCommand::KeepHand {
            player: seat,
            bottom_indices: Vec::new(),
        })
        .expect("keep hand");
    }
    assert_eq!(ctrl.phase(), MatchPhase::ActiveGame);
}

fn make_token_meta(object_id: ObjectId, owner: PlayerId) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new("token-vanguard"),
        name: "Vanguard Token".to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some((2, 2)),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::from_color(Color::White),
    }
}

#[test]
fn bo3_full_lifecycle_with_sideboard_swap_reaches_match_complete() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut ctrl = make_1v1_controller(13_370);
    assert_eq!(ctrl.phase(), MatchPhase::Lobby);

    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate");
    assert_eq!(ctrl.phase(), MatchPhase::CoinFlipPlayDraw);
    assert!(ctrl.phase_history().contains(&MatchPhase::DeckValidation));

    let flip_winner = ctrl.coin_flip_winner().expect("flip winner");
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: flip_winner,
        go_first: true,
    })
    .expect("choose play");
    assert_eq!(ctrl.phase(), MatchPhase::LondonMulligan);

    // P1 takes 1 mulligan and bottoms index 2; P2 keeps 7.
    ctrl.submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .expect("p1 draw");
    ctrl.submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .expect("p1 mull 1");
    let p1_mull_frame = ctrl.snapshot_frame(p1);
    assert_eq!(p1_mull_frame.mulligan_hand.len(), 7);
    assert_eq!(p1_mull_frame.mulligan_required_bottoms, 1);

    ctrl.submit_player_command(MatchCommand::KeepHand {
        player: p1,
        bottom_indices: vec![2],
    })
    .expect("p1 keep 6");
    assert_eq!(
        ctrl.mulligan_state(p1).expect("p1 mull").phase,
        MulliganPhase::Kept
    );

    ctrl.submit_player_command(MatchCommand::MulliganDraw { player: p2 })
        .expect("p2 draw");
    ctrl.submit_player_command(MatchCommand::KeepHand {
        player: p2,
        bottom_indices: vec![],
    })
    .expect("p2 keep 7");
    assert_eq!(ctrl.phase(), MatchPhase::ActiveGame);

    // Game 1 ends when P2 concedes -> enters BetweenGamesSideboard.
    let g1_end = ctrl
        .submit_player_command(MatchCommand::SubmitGameAction {
            player: p2,
            action: GameAction::Concede,
        })
        .expect("p2 concede game 1");
    assert_eq!(g1_end.phase, MatchPhase::BetweenGamesSideboard);
    assert_eq!(g1_end.game_winner, Some(p1));
    assert_eq!(g1_end.match_winner, None);

    // Real Bo3 SideboardSwap conserving 60 main / 15 side.
    ctrl.submit_player_command(MatchCommand::SubmitSideboardSwap {
        player: p1,
        swap: SideboardSwap {
            out_main: vec!["Arc Spark".to_owned(), "Mountain".to_owned()],
            in_sideboard: vec!["Starlight Sentinel".to_owned(), "Plains".to_owned()],
        },
    })
    .expect("sideboard swap");
    let p1_deck = ctrl.deck_for(p1).expect("p1 deck");
    assert_eq!(p1_deck.mainboard_count(), 60);
    assert_eq!(p1_deck.sideboard_count(), 15);

    // Start Game 2 -> London Mulligan -> ActiveGame -> P2 concedes -> MatchComplete.
    ctrl.submit_player_command(MatchCommand::StartNextGame)
        .expect("start game 2");
    assert_eq!(ctrl.game_number(), 2);
    assert_eq!(ctrl.phase(), MatchPhase::LondonMulligan);
    // Loser of Game 1 (p2) chooses/is placed on the play.
    assert_eq!(ctrl.active_first_player(), Some(p2));

    for seat in [p1, p2] {
        ctrl.submit_player_command(MatchCommand::MulliganDraw { player: seat })
            .expect("g2 draw");
        ctrl.submit_player_command(MatchCommand::KeepHand {
            player: seat,
            bottom_indices: vec![],
        })
        .expect("g2 keep");
    }
    assert_eq!(ctrl.phase(), MatchPhase::ActiveGame);

    let g2_end = ctrl
        .submit_player_command(MatchCommand::SubmitGameAction {
            player: p2,
            action: GameAction::Concede,
        })
        .expect("p2 concede game 2");
    assert_eq!(g2_end.phase, MatchPhase::MatchComplete);
    assert_eq!(g2_end.match_winner, Some(p1));
    assert_eq!(ctrl.wins()[&p1], 2);
    assert_eq!(ctrl.wins()[&p2], 0);
}

#[test]
fn commander_4p_free_first_mulligan_bots_priority_stop_and_cr_800_4a_concede() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut ctrl = make_4p_commander_controller(99_001);
    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate 4p");
    let winner = ctrl.coin_flip_winner().expect("flip winner");
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: winner,
        go_first: true,
    })
    .expect("choose play");

    // Verify free 1st mulligan in 4p Commander.
    ctrl.submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .expect("p1 draw");
    ctrl.submit_player_command(MatchCommand::MulliganDraw { player: p1 })
        .expect("p1 free first mull");
    assert_eq!(
        ctrl.mulligan_state(p1)
            .expect("mull state")
            .required_bottom_count(),
        0
    );
    ctrl.submit_player_command(MatchCommand::KeepHand {
        player: p1,
        bottom_indices: vec![],
    })
    .expect("p1 keep 7 free");

    for seat in [p2, p3, PlayerId(4)] {
        ctrl.submit_player_command(MatchCommand::MulliganDraw { player: seat })
            .expect("bot draw");
        ctrl.submit_player_command(MatchCommand::KeepHand {
            player: seat,
            bottom_indices: vec![],
        })
        .expect("bot keep");
    }

    let snap = ctrl.snapshot_frame(p1);
    assert_eq!(
        snap.table_layout.battlefield.viewport_mode,
        TableViewportMode::CommanderAdaptiveSeats
    );
    assert_eq!(snap.table_layout.battlefield.opponent_ribbons.len(), 3);
    assert!(matches!(
        snap.table_layout.battlefield.camera_focus,
        CameraFocusTarget::ActiveSeat(_)
    ));

    // Place a permanent owned by P2 and stolen/controlled by P3, plus one owned by P2.
    let p2_perm = make_token_meta(ObjectId(8001), p2);
    ctrl.register_battlefield_permanent(p2_perm, false, false)
        .expect("register p2 perm");
    let mut stolen_from_p1 = make_token_meta(ObjectId(8002), p1);
    stolen_from_p1.controller = p2;
    ctrl.register_battlefield_permanent(stolen_from_p1, false, false)
        .expect("register stolen perm");

    // Enable FullControl for P1 and step bots -> must stop immediately whenever P1 holds priority.
    ctrl.submit_player_command(MatchCommand::SetFullControl {
        player: p1,
        mode: FullControlMode::PermanentCtrlShift,
    })
    .expect("full control");
    let _ = ctrl.step_bots(16).expect("step bots");
    assert_eq!(
        ctrl.engine().expect("engine").state.game.priority.holder(),
        Some(p1)
    );

    // P2 concedes in 4p Commander -> real CR 800.4a cleanup!
    let outcome = ctrl
        .submit_player_command(MatchCommand::SubmitGameAction {
            player: p2,
            action: GameAction::Concede,
        })
        .expect("p2 concede");
    assert_eq!(outcome.phase, MatchPhase::ActiveGame);
    assert_eq!(outcome.game_winner, None);

    let eng = ctrl.engine().expect("engine");
    assert_eq!(
        eng.state.game.players[&p2].status,
        PlayerStatus::Lost(ef_mtg_rules::LossReason::Conceded)
    );
    assert!(
        !eng.state.game.permanents.contains_key(&ObjectId(8001)),
        "P2-owned permanent must leave the game under CR 800.4a"
    );
    assert_eq!(
        eng.state.game.permanents[&ObjectId(8002)].controller,
        p1,
        "P1-owned permanent controlled by P2 must return to P1 under CR 800.4a"
    );
}

#[test]
fn clarity_mode_toggles_through_all_three_modes_and_emits_whoosh() {
    let p1 = PlayerId(1);
    let mut ctrl = make_1v1_controller(42);
    advance_to_active_game(&mut ctrl);
    ctrl.register_battlefield_permanent(make_token_meta(ObjectId(500), p1), false, true)
        .expect("register mythic creature");

    let snap0 = ctrl.snapshot_frame(p1);
    assert_eq!(
        snap0.table_layout.clarity_mode,
        TacticalClarityMode::Cinematic3d
    );

    let out1 = ctrl
        .submit_player_command(MatchCommand::SetTacticalClarityMode {
            player: p1,
            mode: TacticalClarityMode::CombatFocus3d,
        })
        .expect("to combat focus");
    assert!(out1.emitted_sfx_cues.contains(&SfxCue::ClarityToggleWhoosh));
    assert_eq!(
        ctrl.snapshot_frame(p1).table_layout.clarity_mode,
        TacticalClarityMode::CombatFocus3d
    );

    let out2 = ctrl
        .submit_player_command(MatchCommand::SetTacticalClarityMode {
            player: p1,
            mode: TacticalClarityMode::TacticalFlatOverlay,
        })
        .expect("to flat overlay");
    assert!(out2.emitted_sfx_cues.contains(&SfxCue::ClarityToggleWhoosh));

    let flat_snap = ctrl.snapshot_frame(p1);
    assert_eq!(
        flat_snap.table_layout.clarity_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert!(
        flat_snap
            .table_layout
            .clusters
            .iter()
            .all(|c| c.champion_3d_model.lod_tier == ModelLodTier::GhostSilhouette)
    );
    assert!(
        flat_snap
            .table_layout
            .clusters
            .iter()
            .all(|c| c.champion_3d_model.elevation_scale == 0.0)
    );
}

#[test]
fn split_token_cluster_for_attack_conserves_exact_count_and_emits_click() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut ctrl = make_1v1_controller(77);
    advance_to_active_game(&mut ctrl);

    for i in 0..12u64 {
        ctrl.register_battlefield_permanent(make_token_meta(ObjectId(9_000 + i), p1), true, false)
            .expect("register token");
    }

    let before = ctrl.snapshot_frame(p1);
    let cluster = before
        .table_layout
        .clusters
        .iter()
        .find(|c| c.display_name == "Vanguard Token")
        .expect("token cluster present");
    assert_eq!(cluster.count, 12);

    let outcome = ctrl
        .submit_player_command(MatchCommand::SplitTokenClusterForAttack {
            player: p1,
            request: ClusterSplitRequest {
                cluster_id: cluster.cluster_id,
                split_count: 5,
                new_role: CombatRole::AttackingPlayer(p2),
            },
        })
        .expect("split token cluster");
    assert!(outcome.emitted_sfx_cues.contains(&SfxCue::SwarmSplitClick));

    let after = ctrl.snapshot_frame(p1);
    let token_clusters: Vec<_> = after
        .table_layout
        .clusters
        .iter()
        .filter(|c| c.display_name == "Vanguard Token")
        .collect();
    assert_eq!(token_clusters.len(), 2);
    let total: u64 = token_clusters.iter().map(|c| c.count).sum();
    assert_eq!(total, 12);
    assert!(
        token_clusters
            .iter()
            .any(|c| c.count == 5 && c.signature.combat_role == CombatRole::AttackingPlayer(p2))
    );
    assert!(
        token_clusters
            .iter()
            .any(|c| c.count == 7 && c.signature.combat_role == CombatRole::Idle)
    );
    assert!(!after.table_layout.arrows.visible_arrows.is_empty());
}

#[test]
fn shortcut_stack_cluster_resolves_consecutive_triggers_and_updates_overlay() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut ctrl = make_1v1_controller(88);
    advance_to_active_game(&mut ctrl);

    if let Some(engine) = ctrl.engine_mut() {
        // Bottom distinct spell.
        let base_id = ObjectId(3000);
        engine.state.game.stack.push(StackItem {
            id: base_id,
            kind: StackItemKind::Spell {
                object_id: base_id,
                controller: p1,
                card_def_id: CardDefId::new("big-spell"),
            },
        });
        let _ = engine.state.stack_payloads.insert(
            base_id,
            SpellStackPayload {
                source: base_id,
                controller: p1,
                owner: p1,
                name: "Astral Decree".to_owned(),
                targets: Vec::new(),
                effect: Some(AbilityEffectKind::GainLife(5)),
                enters_as_permanent: None,
            },
        );
        // 5 identical consecutive triggers on top.
        for i in 0..5u64 {
            let sid = ObjectId(3100 + i);
            engine.state.game.stack.push(StackItem {
                id: sid,
                kind: StackItemKind::Spell {
                    object_id: sid,
                    controller: p1,
                    card_def_id: CardDefId::new("ping-trig"),
                },
            });
            let _ = engine.state.stack_payloads.insert(
                sid,
                SpellStackPayload {
                    source: sid,
                    controller: p1,
                    owner: p1,
                    name: "Spark Trigger".to_owned(),
                    targets: vec![ef_mtg_rules::ActionTarget::Player(p2)],
                    effect: Some(AbilityEffectKind::DealDamage(1)),
                    enters_as_permanent: None,
                },
            );
        }
    }

    let before = ctrl.snapshot_frame(p1);
    assert_eq!(before.table_layout.stack_overlay.total_raw_entries, 6);
    assert_eq!(before.table_layout.stack_overlay.clusters.len(), 2);
    assert_eq!(before.table_layout.stack_overlay.loop_banners.len(), 1);

    // Shortcut only 2 iterations first.
    let partial = ctrl
        .submit_player_command(MatchCommand::ShortcutStackCluster {
            player: p1,
            cluster_index: 0,
            action: LoopAction::ShortcutIterations(2),
        })
        .expect("shortcut 2");
    assert_eq!(partial.stack_items_resolved, 2);
    assert!(partial.emitted_sfx_cues.contains(&SfxCue::TriggerChime));

    let mid = ctrl.snapshot_frame(p1);
    assert_eq!(mid.table_layout.stack_overlay.total_raw_entries, 4);
    assert_eq!(mid.table_layout.stack_overlay.clusters[0].count, 3);

    // Resolve remaining identical cluster stopping at the distinct spell underneath.
    let rest = ctrl
        .submit_player_command(MatchCommand::ShortcutStackCluster {
            player: p1,
            cluster_index: 0,
            action: LoopAction::StopAtNextDistinct,
        })
        .expect("stop at next distinct");
    assert_eq!(rest.stack_items_resolved, 3);

    let after = ctrl.snapshot_frame(p1);
    assert_eq!(after.table_layout.stack_overlay.total_raw_entries, 1);
    assert_eq!(
        after.table_layout.stack_overlay.clusters[0]
            .representative_entry
            .label,
        "Astral Decree"
    );
    assert_eq!(
        ctrl.engine().expect("engine").state.game.players[&p2].life,
        15
    );
}

#[test]
fn replay_transcript_matches_bit_for_bit_and_detects_seed_or_command_mutation() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut ctrl = make_1v1_controller(55_555);
    advance_to_active_game(&mut ctrl);

    ctrl.submit_player_command(MatchCommand::TogglePhaseStop {
        player: p1,
        step_key: "EN".to_owned(),
    })
    .expect("toggle stop");
    ctrl.submit_player_command(MatchCommand::SetTacticalClarityMode {
        player: p1,
        mode: TacticalClarityMode::CombatFocus3d,
    })
    .expect("clarity");
    ctrl.submit_player_command(MatchCommand::ConcedeMatch { player: p2 })
        .expect("concede match");

    let transcript = ctrl.transcript();
    let expected_state = ctrl.state_digest().expect("state digest");
    let expected_frame = ctrl.frame_digest(p1).expect("frame digest");

    let v1 = replay_transcript(&transcript).expect("replay 1");
    let v2 = replay_transcript(&transcript).expect("replay 2");
    assert_eq!(v1, v2);
    assert_eq!(v1.state_digest, expected_state);
    assert_eq!(v1.frame_digest, expected_frame);
    assert_eq!(v1.final_phase, MatchPhase::MatchComplete);
    assert_eq!(v1.match_winner, Some(p1));

    // Mutate seed -> must produce CoinFlipMismatch or divergent state digest.
    let mut bad_seed = transcript.clone();
    bad_seed.seed ^= 0xDEAD_BEEF;
    match replay_transcript(&bad_seed) {
        Err(MatchError::CoinFlipMismatch { .. }) | Err(MatchError::NotCoinFlipWinner { .. }) => {}
        Ok(v) => assert_ne!(v.state_digest, expected_state),
        Err(other) => panic!("unexpected replay error for mutated seed: {other}"),
    }

    // Mutate command log -> must produce different digest.
    let mut bad_cmd = transcript;
    bad_cmd.commands.push(MatchCommand::SetTacticalClarityMode {
        player: p1,
        mode: TacticalClarityMode::TacticalFlatOverlay,
    });
    let v_mut = replay_transcript(&bad_cmd).expect("replay mutated command");
    assert_ne!(v_mut.state_digest, expected_state);
}

#[test]
fn arena_parity_matrix_passes_all_six_axes() {
    let matrix = evaluate_arena_parity_matrix();
    assert_eq!(matrix.axes.len(), 6);
    assert!(matrix.passed, "parity matrix failed: {matrix:#?}");
    assert!((matrix.overall_score_pct - 100.0).abs() < f32::EPSILON);

    let expected = [
        ParityAxisKind::RulesEngine,
        ParityAxisKind::MulliganSideboardDeckbuilder,
        ParityAxisKind::ArenaTableUx1v1And4p,
        ParityAxisKind::BeyondArena3dAndSwarmClarity,
        ParityAxisKind::InteractiveMatchLoop,
        ParityAxisKind::ReplayDeterminism,
    ];
    for kind in expected {
        let axis = matrix
            .axes
            .iter()
            .find(|a| a.axis == kind)
            .expect("axis present");
        assert!(axis.passed, "axis {kind:?} failed: {:?}", axis.evidence);
        assert!(!axis.evidence.is_empty());
    }
}

#[test]
fn invalid_deck_keeps_controller_in_deck_validation_phase() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut bad_deck = DeckList::new();
    bad_deck.deck.push(DeckEntry::new(20, "Mountain"));

    let mut decks = BTreeMap::new();
    let _ = decks.insert(p1, bad_deck);
    let _ = decks.insert(p2, standard_deck());
    let cfg = MatchFormatConfig {
        format: DeckFormat::Standard60,
        best_of: 3,
        free_first_mulligan: false,
        seat_order: vec![p1, p2],
        human_seats: vec![p1],
        budget_3d: Board3dBudget::default(),
    };
    let mut ctrl = MatchController::new(12, cfg, decks, sample_catalog()).expect("build");
    let err = ctrl
        .submit_player_command(MatchCommand::ValidateDecks)
        .expect_err("should fail legality");
    assert!(matches!(
        err,
        MatchError::DeckValidationFailed { failed_count: 1 }
    ));
    assert_eq!(ctrl.phase(), MatchPhase::DeckValidation);
    assert!(!ctrl.validation_report(p1).expect("p1 report").is_legal);
    assert!(ctrl.validation_report(p2).expect("p2 report").is_legal);
}

#[test]
fn non_coin_flip_winner_cannot_choose_play_or_draw() {
    let mut ctrl = make_1v1_controller(101);
    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate");
    let winner = ctrl.coin_flip_winner().expect("winner");
    let loser = if winner == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    let err = ctrl
        .submit_player_command(MatchCommand::ChoosePlayOrDraw {
            player: loser,
            go_first: true,
        })
        .expect_err("loser cannot choose");
    assert!(matches!(err, MatchError::NotCoinFlipWinner { player } if player == loser));
}

#[test]
fn choose_draw_gives_first_turn_to_next_seat() {
    let mut ctrl = make_1v1_controller(202);
    ctrl.submit_player_command(MatchCommand::ValidateDecks)
        .expect("validate");
    let winner = ctrl.coin_flip_winner().expect("winner");
    let expected_first = if winner == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: winner,
        go_first: false,
    })
    .expect("choose draw");
    assert_eq!(ctrl.active_first_player(), Some(expected_first));
}

#[test]
fn match_command_and_frame_round_trip_through_serde_json() {
    let cmd = MatchCommand::SplitTokenClusterForAttack {
        player: PlayerId(1),
        request: ClusterSplitRequest {
            cluster_id: 42,
            split_count: 3,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    };
    let json = serde_json::to_string(&cmd).expect("serialize cmd");
    assert!(json.contains("\"command\":\"split_token_cluster_for_attack\""));
    let back: MatchCommand = serde_json::from_str(&json).expect("deserialize cmd");
    assert_eq!(back, cmd);

    let mut ctrl = make_1v1_controller(303);
    advance_to_active_game(&mut ctrl);
    let snap = ctrl.snapshot_frame(PlayerId(1));
    let snap_json = serde_json::to_string(&snap).expect("serialize snapshot");
    let snap_back: ef_match_controller::ArenaFrameSnapshot =
        serde_json::from_str(&snap_json).expect("deserialize snapshot");
    assert_eq!(snap_back, snap);
}

#[test]
fn toggle_phase_stop_and_parse_step_key_handle_short_and_long_names() {
    assert_eq!(parse_step_key("M1"), Some(Phase::PrecombatMain));
    assert_eq!(parse_step_key("precombat_main"), Some(Phase::PrecombatMain));
    assert_eq!(
        parse_step_key("en"),
        Some(Phase::Ending(ef_mtg_rules::EndingStep::End))
    );
    assert_eq!(parse_step_key("unknown_step"), None);

    let p1 = PlayerId(1);
    let mut ctrl = make_1v1_controller(404);
    advance_to_active_game(&mut ctrl);
    let active = ctrl.active_first_player().expect("active");

    ctrl.submit_player_command(MatchCommand::TogglePhaseStop {
        player: p1,
        step_key: "end_step".to_owned(),
    })
    .expect("enable stop");
    assert!(
        ctrl.phase_strip(p1)
            .expect("strip")
            .is_stop_enabled(active, Phase::Ending(ef_mtg_rules::EndingStep::End))
    );

    let err = ctrl
        .submit_player_command(MatchCommand::TogglePhaseStop {
            player: p1,
            step_key: "not-a-step".to_owned(),
        })
        .expect_err("invalid key");
    assert!(matches!(err, MatchError::InvalidPhaseStepKey { .. }));
}

#[test]
fn shortcut_stack_cluster_rejects_non_top_and_out_of_bounds() {
    let p1 = PlayerId(1);
    let mut ctrl = make_1v1_controller(505);
    advance_to_active_game(&mut ctrl);

    if let Some(engine) = ctrl.engine_mut() {
        for (id, def) in [(ObjectId(4001), "first"), (ObjectId(4002), "second")] {
            engine.state.game.stack.push(StackItem {
                id,
                kind: StackItemKind::Spell {
                    object_id: id,
                    controller: p1,
                    card_def_id: CardDefId::new(def),
                },
            });
        }
    }

    let not_top = ctrl
        .submit_player_command(MatchCommand::ShortcutStackCluster {
            player: p1,
            cluster_index: 1,
            action: LoopAction::ResolveAllIdentical,
        })
        .expect_err("non-top cluster rejected");
    assert!(matches!(
        not_top,
        MatchError::StackClusterNotTop { cluster_index: 1 }
    ));

    let oob = ctrl
        .submit_player_command(MatchCommand::ShortcutStackCluster {
            player: p1,
            cluster_index: 9,
            action: LoopAction::ResolveAllIdentical,
        })
        .expect_err("oob cluster rejected");
    assert!(matches!(
        oob,
        MatchError::StackClusterOutOfBounds {
            cluster_index: 9,
            available: 2
        }
    ));
}

#[test]
fn fnv1a_64_matches_standard_test_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn sideboard_swap_is_rejected_outside_between_games_and_in_commander() {
    let p1 = PlayerId(1);
    let mut ctrl = make_1v1_controller(606);
    advance_to_active_game(&mut ctrl);
    let err = ctrl
        .submit_player_command(MatchCommand::SubmitSideboardSwap {
            player: p1,
            swap: SideboardSwap::default(),
        })
        .expect_err("not allowed during ActiveGame");
    assert!(matches!(err, MatchError::InvalidPhase { .. }));

    let mut cmd_ctrl = make_4p_commander_controller(707);
    let cfg = cmd_ctrl.config().clone();
    assert_eq!(cfg.sideboard_limits().1, 0);
    assert_eq!(cfg.best_of, 1);
    advance_to_active_game(&mut cmd_ctrl);
    assert!(
        cmd_ctrl
            .snapshot_frame(p1)
            .table_layout
            .peripheral_dock
            .items
            .iter()
            .any(|item| item.title == "Astra, Star Conductor")
    );
}
