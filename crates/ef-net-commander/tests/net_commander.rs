//! Integration tests for authoritative hidden-information multiplayer Commander & PvPvE server.

use std::collections::BTreeSet;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use bevy_replicon::test_app::ServerTestAppExt;
use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameAction, GameEngine,
    ManaCost, ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, BetrayalModeFlag, CommanderNetCommand, NetCommandError,
    PublicTableEntity, PublicTableState, SeatPrivateSnapshot, build_headless_net_app,
    register_shared_protocol,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, DEFAULT_EXTRACTION_STASH_TARGET, PvPvERaidState,
    RaccoonAction, RedactedAllegianceView,
};

fn four_seats() -> [PlayerId; 4] {
    [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
}

fn make_card_meta(object_id: u64, owner: PlayerId, name: &str, kind: CardKind) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("card-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: Vec::new(),
        color_identity: ColorIdentity::default(),
    }
}

fn setup_four_player_server(with_pvpve: bool) -> AuthoritativeServerState {
    let seats = four_seats();
    let mut engine =
        GameEngine::new(FormatRules::Commander, seats.to_vec()).expect("four-player commander");

    // Seed each seat with 2 distinct hand cards and 3 distinct library cards.
    for (idx, seat) in seats.iter().enumerate() {
        let base = (idx as u64 + 1) * 100;
        engine.register_card_in_zone(
            make_card_meta(base + 1, *seat, "Trailblazer Card A", CardKind::Instant),
            ZoneKind::Hand,
            Some(*seat),
        );
        engine.register_card_in_zone(
            make_card_meta(base + 2, *seat, "Trailblazer Card B", CardKind::Land),
            ZoneKind::Hand,
            Some(*seat),
        );
        for lib_offset in 10..13 {
            engine.register_card_in_zone(
                make_card_meta(base + lib_offset, *seat, "Library Card", CardKind::Creature),
                ZoneKind::Library,
                Some(*seat),
            );
        }
    }

    let pvpve = if with_pvpve {
        Some(PvPvERaidState::new(
            BetrayalLobbyRule::PvPvEBetrayalEnabled {
                extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
                max_syndicate_size: 2,
            },
            seats,
            100,
            40,
        ))
    } else {
        None
    };

    let mut server = AuthoritativeServerState::new(engine, pvpve);
    for (idx, seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, *seat);
    }
    server
}

fn build_headless_client_app() -> App {
    let mut client = App::new();
    client.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
    ));
    register_shared_protocol(&mut client);
    client.finish();
    client
}

#[test]
fn headless_replicon_app_replicates_and_updates_public_table_state() {
    let mut server_app = build_headless_net_app(setup_four_player_server(true));
    let mut client_app = build_headless_client_app();

    server_app.connect_client(&mut client_app);
    server_app.update();
    server_app.exchange_with_client(&mut client_app);
    client_app.update();

    let mut server_query = server_app
        .world_mut()
        .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
    let server_table = server_query
        .single(server_app.world())
        .expect("server public table entity")
        .clone();
    assert_eq!(server_table.active_player, PlayerId(1));
    assert_eq!(server_table.priority_player, PlayerId(1));
    assert_eq!(server_table.turn_number, 1);
    assert_eq!(server_table.stack_len, 0);
    assert_eq!(server_table.active_player_count, 4);
    assert_eq!(
        server_table.betrayal_enabled,
        BetrayalModeFlag::PvPvEEnabled
    );

    let mut client_query = client_app.world_mut().query::<&PublicTableState>();
    let client_table = client_query
        .single(client_app.world())
        .expect("client replicated public table");
    assert_eq!(client_table, &server_table);

    // Advance priority on server and confirm replicated client state updates.
    server_app
        .world_mut()
        .resource_mut::<AuthoritativeServerState>()
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
        )
        .expect("seat 1 pass priority");

    server_app.update();
    server_app.exchange_with_client(&mut client_app);
    client_app.update();

    let mut client_query_after = client_app.world_mut().query::<&PublicTableState>();
    let updated_client_table = client_query_after
        .single(client_app.world())
        .expect("client replicated public table after update");
    assert_eq!(updated_client_table.priority_player, PlayerId(2));
    assert_eq!(updated_client_table.active_player, PlayerId(1));
}

#[test]
fn rejects_unauthorized_cross_seat_command() {
    let mut server = setup_four_player_server(true);
    let err = server
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(2),
                action: GameAction::PassPriority,
            },
        )
        .expect_err("client 1 impersonating seat 2 must fail");

    assert_eq!(
        err,
        NetCommandError::UnauthorizedSeat {
            expected: PlayerId(1),
            got: PlayerId(2),
        }
    );
    assert_eq!(server.command_log.len(), 0);
    assert_eq!(server.last_errors.len(), 1);
    assert_eq!(
        server.build_public_table_state().priority_player,
        PlayerId(1)
    );
}

#[test]
fn rejects_unregistered_client_with_unknown_seat() {
    let mut server = setup_four_player_server(false);
    let err = server
        .execute_client_command(
            99,
            CommanderNetCommand::RequestRedactedSync { seat: PlayerId(1) },
        )
        .expect_err("unregistered client must fail");

    assert_eq!(err, NetCommandError::UnknownSeat(PlayerId(1)));
    assert_eq!(server.last_errors.len(), 1);
}

#[test]
fn authorized_pass_priority_advances_public_table_priority_and_logs_command() {
    let mut server = setup_four_player_server(false);
    assert_eq!(
        server.build_public_table_state().priority_player,
        PlayerId(1)
    );
    assert_eq!(
        server.build_public_table_state().betrayal_enabled,
        BetrayalModeFlag::PureCoOp
    );

    let snap = server
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
        )
        .expect("authorized pass priority");

    assert_eq!(snap.viewer, PlayerId(1));
    assert_eq!(snap.mtg_view.priority_player, Some(PlayerId(2)));
    assert!(snap.pvpve_view.is_none());
    assert_eq!(
        server.build_public_table_state().priority_player,
        PlayerId(2)
    );
    assert_eq!(server.command_log.len(), 1);

    // Seat 1 no longer holds priority, so a second pass is rejected by rules.
    let err = server
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
        )
        .expect_err("second pass without priority must fail");
    assert!(matches!(err, NetCommandError::RulesRejected(_)));
}

#[test]
fn four_seat_fog_of_war_redacts_opponents_hands_and_all_libraries() {
    let mut server = setup_four_player_server(false);

    for seat_num in 1u32..=4 {
        let viewer = PlayerId(seat_num);
        let snap = server
            .execute_client_command(
                u64::from(seat_num),
                CommanderNetCommand::RequestRedactedSync { seat: viewer },
            )
            .expect("sync succeeds");

        assert_eq!(snap.mtg_view.viewer, viewer);
        assert_eq!(snap.mtg_view.players.len(), 4);

        for player_view in &snap.mtg_view.players {
            let expected_base = u64::from(player_view.player.0) * 100;
            if player_view.player == viewer {
                assert_eq!(
                    player_view.hand,
                    RedactedZoneView::Public(vec![
                        ObjectId(expected_base + 1),
                        ObjectId(expected_base + 2),
                    ])
                );
            } else {
                assert_eq!(player_view.hand, RedactedZoneView::HiddenCount(2));
            }
            // Libraries are always hidden counts for every seat (including self).
            assert_eq!(player_view.library, RedactedZoneView::HiddenCount(3));
        }
    }
}

#[test]
fn covert_trashy_raccoon_allegiance_stays_hidden_until_overt_betrayal() {
    let mut server = setup_four_player_server(true);

    // Seat 3 quietly enters covert raccoon mode and skims shared loot.
    let self_snap = server
        .execute_client_command(
            3,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(3),
                action: RaccoonAction::EnterCovertRaccoon,
            },
        )
        .expect("enter covert raccoon");
    assert!(matches!(
        self_snap
            .pvpve_view
            .as_ref()
            .and_then(|view| view.seats.get(&PlayerId(3))),
        Some(RedactedAllegianceView::SelfCovertRaccoon { .. })
    ));

    let self_after_skim = server
        .execute_client_command(
            3,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(3),
                action: RaccoonAction::SkimSharedLoot { amount: 20 },
            },
        )
        .expect("skim shared loot");
    assert!(matches!(
        self_after_skim
            .pvpve_view
            .as_ref()
            .and_then(|view| view.seats.get(&PlayerId(3))),
        Some(RedactedAllegianceView::SelfCovertRaccoon {
            stolen_gold: 20,
            ..
        })
    ));

    // Loyalists (seats 1, 2, 4) must NOT observe seat 3's covert raccoon status.
    for loyalist_id in [1u64, 2, 4] {
        let loyalist_snap = server.build_seat_snapshot(PlayerId(loyalist_id as u32));
        let seat3_view = loyalist_snap
            .pvpve_view
            .as_ref()
            .and_then(|view| view.seats.get(&PlayerId(3)))
            .expect("seat 3 entry present");
        assert!(matches!(
            seat3_view,
            RedactedAllegianceView::LoyalistOrUnproven { .. }
        ));
    }

    // Once seat 3 triggers overt betrayal, Loyalists see PublicOvertRaccoon.
    let _ = server
        .execute_client_command(
            3,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(3),
                action: RaccoonAction::TriggerOvertBetrayal {
                    mode: BetrayalMode::SoloHeist,
                },
            },
        )
        .expect("overt betrayal");

    let loyalist_after = server.build_seat_snapshot(PlayerId(1));
    assert!(matches!(
        loyalist_after
            .pvpve_view
            .as_ref()
            .and_then(|view| view.seats.get(&PlayerId(3))),
        Some(RedactedAllegianceView::PublicOvertRaccoon {
            mode: BetrayalMode::SoloHeist,
            ..
        })
    ));
}

#[test]
fn pvpve_command_rejected_when_raid_not_active_and_votes_recorded() {
    let mut server = setup_four_player_server(false);
    let err = server
        .execute_client_command(
            2,
            CommanderNetCommand::SubmitPvPvEAction {
                seat: PlayerId(2),
                action: RaccoonAction::EnterCovertRaccoon,
            },
        )
        .expect_err("pvpve command must fail on non-pvpve table");
    assert_eq!(err, NetCommandError::PvPvENotActive);

    let _ = server
        .execute_client_command(
            2,
            CommanderNetCommand::CastPoliticsVote {
                seat: PlayerId(2),
                option_index: 1,
            },
        )
        .expect("politics vote succeeds");
    assert_eq!(server.politics_votes.get(&PlayerId(2)), Some(&1));
}

#[test]
fn wire_types_round_trip_through_serde_json() {
    let server = setup_four_player_server(true);
    let commands = [
        CommanderNetCommand::SubmitGameAction {
            seat: PlayerId(1),
            action: GameAction::PassPriority,
        },
        CommanderNetCommand::CastPoliticsVote {
            seat: PlayerId(2),
            option_index: 0,
        },
        CommanderNetCommand::SubmitPvPvEAction {
            seat: PlayerId(3),
            action: RaccoonAction::SkimSharedLoot { amount: 15 },
        },
        CommanderNetCommand::RequestRedactedSync { seat: PlayerId(4) },
    ];

    for cmd in &commands {
        let encoded = serde_json::to_string(cmd).expect("encode command");
        let decoded: CommanderNetCommand = serde_json::from_str(&encoded).expect("decode command");
        assert_eq!(&decoded, cmd);
    }

    let public_state = server.build_public_table_state();
    let encoded_public = serde_json::to_string(&public_state).expect("encode public state");
    let decoded_public: PublicTableState =
        serde_json::from_str(&encoded_public).expect("decode public state");
    assert_eq!(decoded_public, public_state);

    let snapshot = server.build_seat_snapshot(PlayerId(1));
    let encoded_snapshot = serde_json::to_string(&snapshot).expect("encode snapshot");
    let decoded_snapshot: SeatPrivateSnapshot =
        serde_json::from_str(&encoded_snapshot).expect("decode snapshot");
    assert_eq!(decoded_snapshot, snapshot);
}
