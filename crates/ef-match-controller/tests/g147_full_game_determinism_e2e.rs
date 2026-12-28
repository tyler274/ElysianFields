#![forbid(unsafe_code)]
//! Multi-seed 4-player Commander determinism, transcript replay parity,
//! 100-card conservation, hidden-zone isolation, concession elimination,
//! and clean rematch reset E2E suite for `ef-match-controller`.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::Board3dBudget;
use ef_match_controller::{
    MatchCommand, MatchController, MatchFormatConfig, MatchPhase, replay_transcript,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{
    CardDefId, Color, ColorIdentity, CommanderLegality, GameAction, PlayerId, ZoneKind,
};

fn commander_catalog() -> CardCatalogSnapshot {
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
        type_line: format!("Basic Land - {name}"),
        oracle_text: oracle.to_owned(),
        path_tag: None,
        land_kind: LandKind::BasicLand,
        is_legendary: false,
        commander_legality: CommanderLegality::NotEligible,
    };

    CardCatalogSnapshot::new(vec![
        basic("plains", "Plains", "Add W."),
        basic("mountain", "Mountain", "Add R."),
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
            type_line: "Legendary Creature - Conductor".to_owned(),
            oracle_text: "Lead the fleet.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
    ])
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

fn make_4p_all_bot_controller(seed: u64) -> MatchController {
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
        human_seats: Vec::new(),
        budget_3d: Board3dBudget::default(),
    };
    MatchController::new(seed, cfg, decks, commander_catalog()).expect("build 4p controller")
}

fn start_active_game(ctrl: &mut MatchController) {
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

fn assert_hundred_card_conservation(ctrl: &MatchController) {
    let engine = ctrl.engine().expect("engine initialized");
    let mut seen = BTreeSet::new();
    for zone in engine.state.game.zones.values() {
        for &oid in zone.objects() {
            assert!(seen.insert(oid), "duplicate object id {oid} across zones");
        }
    }
    for &seat in &ctrl.config().seat_order {
        let owned = engine
            .state
            .objects
            .values()
            .filter(|m| m.owner == seat)
            .count();
        assert_eq!(owned, 100, "seat {seat} must own exactly 100 cards");
        let in_zones = engine
            .state
            .game
            .zones
            .values()
            .flat_map(|z| z.objects().iter().copied())
            .filter(|oid| {
                engine
                    .state
                    .objects
                    .get(oid)
                    .is_some_and(|m| m.owner == seat)
            })
            .count();
        assert_eq!(in_zones, 100, "seat {seat} must conserve 100 cards");
    }
}

fn assert_hand_and_library_isolation(ctrl: &MatchController) {
    let engine = ctrl.engine().expect("engine initialized");
    let seats = &ctrl.config().seat_order;
    let hand_fans: Vec<BTreeSet<u64>> = seats
        .iter()
        .map(|&s| {
            ctrl.snapshot_frame(s)
                .table_layout
                .hand_fan
                .slots
                .iter()
                .map(|slot| slot.object_id.0)
                .collect()
        })
        .collect();
    let libraries: Vec<BTreeSet<u64>> = seats
        .iter()
        .map(|&s| {
            engine
                .state
                .game
                .zones
                .values()
                .filter(|z| z.kind() == ZoneKind::Library && z.owner() == Some(s))
                .flat_map(|z| z.objects().iter().map(|o| o.0))
                .collect()
        })
        .collect();

    for i in 0..seats.len() {
        for j in (i + 1)..seats.len() {
            assert!(
                hand_fans[i].is_disjoint(&hand_fans[j]),
                "seats {i} and {j} expose overlapping hand cards"
            );
        }
        for (lib_idx, lib_ids) in libraries.iter().enumerate() {
            assert!(
                hand_fans[i].is_disjoint(lib_ids),
                "seat {i} hand fan leaked seat {lib_idx} library cards"
            );
        }
    }
}

#[test]
fn multi_seed_4p_commander_replays_match_bit_for_bit() {
    const SEEDS: [u64; 3] = [0x1471_0001, 0x1471_0002, 0x1471_0003];
    let mut state_digests = BTreeSet::new();

    for seed in SEEDS {
        let mut run_a = make_4p_all_bot_controller(seed);
        start_active_game(&mut run_a);
        let steps_a = run_a.step_bots(300).expect("run a bots");

        let mut run_b = make_4p_all_bot_controller(seed);
        start_active_game(&mut run_b);
        let steps_b = run_b.step_bots(300).expect("run b bots");

        assert_eq!(steps_a, steps_b);
        assert!(steps_a > 20, "bots must execute substantive turns");

        let state_a = run_a.state_digest().expect("state digest a");
        let state_b = run_b.state_digest().expect("state digest b");
        let frame_a = run_a.frame_digest(PlayerId(1)).expect("frame digest a");
        let frame_b = run_b.frame_digest(PlayerId(1)).expect("frame digest b");
        assert_eq!(state_a, state_b);
        assert_eq!(frame_a, frame_b);

        let tx = run_a.transcript();
        let replay = replay_transcript(&tx).expect("replay transcript");
        assert_eq!(replay.coin_flip_winner, run_a.coin_flip_winner());
        assert_eq!(replay.final_game_number, run_a.game_number());
        assert_eq!(replay.wins, *run_a.wins());

        assert_hundred_card_conservation(&run_a);
        assert_hand_and_library_isolation(&run_a);
        let _ = state_digests.insert(state_a);
    }

    assert_eq!(state_digests.len(), SEEDS.len());
}

#[test]
fn concession_elimination_and_rematch_reset_clear_stack_combat_and_arrows() {
    let seed = 0x1471_0099;
    let mut ctrl = make_4p_all_bot_controller(seed);
    start_active_game(&mut ctrl);
    let _ = ctrl.step_bots(150).expect("advance bots");
    assert_hundred_card_conservation(&ctrl);

    for seat in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        if ctrl.phase() == MatchPhase::MatchComplete {
            break;
        }
        let _ = ctrl
            .submit_player_command(MatchCommand::SubmitGameAction {
                player: seat,
                action: GameAction::Concede,
            })
            .expect("concede succeeds");
    }
    assert_eq!(ctrl.phase(), MatchPhase::MatchComplete);
    assert_eq!(ctrl.match_winner(), Some(PlayerId(1)));
    let eng_after = ctrl.engine().expect("engine after concede");
    for departed in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        let remaining_perms = eng_after
            .state
            .game
            .permanents
            .values()
            .filter(|p| p.owner == departed || p.controller == departed)
            .count();
        assert_eq!(remaining_perms, 0, "departed {departed} left permanents");
    }
    let winner_zone_cards = eng_after
        .state
        .game
        .zones
        .values()
        .flat_map(|z| z.objects().iter().copied())
        .filter(|oid| {
            eng_after
                .state
                .objects
                .get(oid)
                .is_some_and(|m| m.owner == PlayerId(1))
        })
        .count();
    assert_eq!(winner_zone_cards, 100, "winner must conserve 100 cards");

    // Clean rematch starts fresh with zero stale stack/combat/arrows/wins.
    let mut rematch = make_4p_all_bot_controller(seed);
    start_active_game(&mut rematch);
    let frame = rematch.snapshot_frame(PlayerId(1));
    assert_eq!(frame.turn_number, 1);
    assert_eq!(frame.scoreboard.match_winner, None);
    assert!(frame.scoreboard.wins.values().all(|&w| w == 0));
    assert!(frame.table_layout.stack_overlay.clusters.is_empty());
    assert_eq!(frame.table_layout.arrows.total_unfiltered_count, 0);
    assert!(frame.table_layout.arrows.visible_arrows.is_empty());
    let eng = rematch.engine().expect("rematch engine");
    assert!(eng.state.current_attackers.is_empty());
    assert!(eng.state.current_blockers.is_empty());
    assert_hundred_card_conservation(&rematch);
    assert_hand_and_library_isolation(&rematch);
}
