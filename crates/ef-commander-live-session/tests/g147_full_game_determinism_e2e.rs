#![forbid(unsafe_code)]
//! Multi-seed full-game 4-player Commander determinism, 100-card conservation,
//! hidden-zone redaction, elimination/concession, and clean rematch reset E2E suite.

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_mtg_rules::{PlayerId, ZoneKind};

fn four_bot_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Astral Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Belobog Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Xianzhou Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Penacony Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn assert_hundred_card_conservation(session: &CommanderLiveSession) {
    let mut seen_in_zones = BTreeSet::new();
    for zone in session.engine().state.game.zones.values() {
        for &oid in zone.objects() {
            assert!(
                seen_in_zones.insert(oid),
                "duplicate object id {oid} present across zones"
            );
        }
    }

    for seat in session.seat_ids() {
        let owned: BTreeSet<_> = session
            .engine()
            .state
            .objects
            .values()
            .filter(|m| m.owner == seat)
            .map(|m| m.object_id)
            .collect();
        assert_eq!(owned.len(), 100, "seat {seat} must own exactly 100 cards");

        let zone_owned = session
            .engine()
            .state
            .game
            .zones
            .values()
            .flat_map(|z| z.objects().iter().copied())
            .filter(|oid| {
                session
                    .engine()
                    .state
                    .objects
                    .get(oid)
                    .is_some_and(|m| m.owner == seat)
            })
            .count();
        assert_eq!(
            zone_owned, 100,
            "seat {seat} must conserve all 100 cards across zones"
        );
    }
}

fn assert_hidden_zone_isolation(session: &CommanderLiveSession) {
    let seats = session.seat_ids();
    let snaps: Vec<RedactedTableSnapshot> = seats
        .iter()
        .map(|&s| session.snapshot_for(s).expect("snapshot succeeds"))
        .collect();

    let hands: Vec<BTreeSet<u64>> = snaps
        .iter()
        .map(|s| s.viewer_hand.iter().map(|c| c.object_id.0).collect())
        .collect();
    let libraries: Vec<BTreeSet<u64>> = seats
        .iter()
        .map(|&seat| {
            session
                .engine()
                .state
                .game
                .zones
                .values()
                .filter(|z| z.kind() == ZoneKind::Library && z.owner() == Some(seat))
                .flat_map(|z| z.objects().iter().map(|o| o.0))
                .collect()
        })
        .collect();

    for i in 0..hands.len() {
        for j in (i + 1)..hands.len() {
            assert!(hands[i].is_disjoint(&hands[j]));
        }
    }

    let expected_digest = snaps[0].replay_digest;
    for (viewer_idx, snap) in snaps.iter().enumerate() {
        assert_eq!(snap.replay_digest, expected_digest);
        let mut public_ids = BTreeSet::new();
        for card in &snap.exile_zone {
            public_ids.insert(card.object_id.0);
        }
        for seat in &snap.seats {
            for card in seat
                .battlefield
                .iter()
                .chain(seat.graveyard.iter())
                .chain(seat.command_zone.iter())
            {
                public_ids.insert(card.object_id.0);
            }
            if seat.player == snap.viewer {
                assert_eq!(seat.hand_count, snap.viewer_hand.len());
                assert_eq!(seat.library_count, snap.viewer_library_count);
            }
        }
        for owner_idx in 0..seats.len() {
            assert!(
                hands[owner_idx].is_disjoint(&public_ids),
                "viewer {viewer_idx} public zones leaked seat {owner_idx} hand"
            );
            assert!(
                libraries[owner_idx].is_disjoint(&public_ids),
                "viewer {viewer_idx} public zones leaked seat {owner_idx} library"
            );
            if owner_idx != viewer_idx {
                assert!(
                    hands[owner_idx].is_disjoint(&hands[viewer_idx]),
                    "viewer {viewer_idx} hand leaked seat {owner_idx} hand"
                );
            }
            assert!(
                libraries[owner_idx].is_disjoint(&hands[viewer_idx]),
                "viewer {viewer_idx} hand leaked seat {owner_idx} library"
            );
        }
    }
}

#[test]
fn multi_seed_full_bot_games_are_deterministic_conserved_and_private() {
    const SEEDS: [u64; 4] = [0x1470_0001, 0x1470_0002, 0x1470_0003, 0x1470_0004];
    const STEP_CAP: usize = 1_500;
    let mut digests = BTreeSet::new();

    for seed in SEEDS {
        let mut run_a =
            CommanderLiveSession::new(SessionConfig::new(seed, four_bot_seats())).expect("run a");
        let steps_a = run_a
            .run_bots_until_human_or_end(STEP_CAP)
            .expect("run a steps");

        let mut run_b =
            CommanderLiveSession::new(SessionConfig::new(seed, four_bot_seats())).expect("run b");
        let steps_b = run_b
            .run_bots_until_human_or_end(STEP_CAP)
            .expect("run b steps");

        assert_eq!(steps_a, steps_b, "seed {seed:#x} bot step count drift");
        assert_eq!(run_a.replay_digest(), run_b.replay_digest());
        assert_eq!(run_a.turn_number(), run_b.turn_number());
        assert_eq!(run_a.session_phase(), run_b.session_phase());
        assert_eq!(run_a.winner(), run_b.winner());
        assert!(steps_a > 50, "seed {seed:#x} must execute substantial play");
        assert!(
            run_a.turn_number() >= 4,
            "seed {seed:#x} must progress turns"
        );

        assert_hundred_card_conservation(&run_a);
        assert_hidden_zone_isolation(&run_a);
        let _ = digests.insert(run_a.replay_digest());
    }

    assert_eq!(
        digests.len(),
        SEEDS.len(),
        "distinct seeds must produce distinct replay digests"
    );
}

#[test]
fn concession_elimination_and_rematch_reset_clear_all_stale_state() {
    let seed = 0x1470_00FF;
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(seed, four_bot_seats())).expect("session");
    let steps = session
        .run_bots_until_human_or_end(350)
        .expect("advance game");
    assert!(steps > 20);
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_hundred_card_conservation(&session);

    for seat in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        session
            .submit_command(seat, ClientCommand::Concede)
            .expect("concede succeeds");
    }
    assert_eq!(
        session.session_phase(),
        SessionPhase::GameOver {
            winner: Some(PlayerId(1))
        }
    );
    assert_eq!(session.winner(), Some(PlayerId(1)));
    // CR 800.4a: departed seats leave zero owned permanents on the battlefield;
    // the surviving winner still conserves all 100 cards across zones.
    for departed in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        let remaining_perms = session
            .engine()
            .state
            .game
            .permanents
            .values()
            .filter(|p| p.owner == departed || p.controller == departed)
            .count();
        assert_eq!(remaining_perms, 0, "departed {departed} left permanents");
    }
    let winner_zone_cards = session
        .engine()
        .state
        .game
        .zones
        .values()
        .flat_map(|z| z.objects().iter().copied())
        .filter(|oid| {
            session
                .engine()
                .state
                .objects
                .get(oid)
                .is_some_and(|m| m.owner == PlayerId(1))
        })
        .count();
    assert_eq!(winner_zone_cards, 100, "winner must conserve 100 cards");

    // Fresh rematch session must reset life, turn, combat, stack, and exile cleanly.
    let rematch =
        CommanderLiveSession::new(SessionConfig::new(seed, four_bot_seats())).expect("rematch");
    assert_eq!(rematch.session_phase(), SessionPhase::Mulligan);
    assert_eq!(rematch.winner(), None);
    assert_eq!(rematch.turn_number(), 1);
    let snap = rematch.snapshot_for(PlayerId(1)).expect("rematch snapshot");
    assert!(snap.stack_top_to_bottom.is_empty());
    assert!(snap.combat.attackers.is_empty());
    assert!(snap.combat.blockers.is_empty());
    assert!(snap.exile_zone.is_empty());
    for seat in &snap.seats {
        assert_eq!(seat.life, 40);
        assert!(seat.battlefield.is_empty());
        assert!(seat.graveyard.is_empty());
    }
    assert_hundred_card_conservation(&rematch);
    assert_hidden_zone_isolation(&rematch);
}
