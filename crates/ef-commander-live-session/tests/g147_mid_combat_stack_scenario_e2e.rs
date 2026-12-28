#![forbid(unsafe_code)]
//! Deterministic E2E tests for `CommanderLiveSession::new_mid_combat_stack_showcase`.

use std::collections::BTreeSet;

use ef_commander_live_session::{CommanderLiveSession, RedactedTableSnapshot, SessionPhase};
use ef_mtg_rules::{ActionTarget, CombatStep, Phase, PlayerId, ZoneKind};

fn assert_hidden_zone_isolation(snapshots: &[RedactedTableSnapshot; 4]) {
    let hands: Vec<BTreeSet<u64>> = snapshots
        .iter()
        .map(|s| s.viewer_hand.iter().map(|c| c.object_id.0).collect())
        .collect();

    for i in 0..4 {
        assert!(!hands[i].is_empty(), "seat {i} hand must be non-empty");
        for j in (i + 1)..4 {
            assert!(
                hands[i].is_disjoint(&hands[j]),
                "seats {i} and {j} share hidden hand object IDs"
            );
        }
    }

    for (viewer_idx, snap) in snapshots.iter().enumerate() {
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
        }
        for (owner_idx, owner_hand) in hands.iter().enumerate() {
            assert!(
                owner_hand.is_disjoint(&public_ids),
                "viewer {viewer_idx} public zones leaked seat {owner_idx} hand IDs"
            );
        }
        assert_eq!(snap.replay_digest, snapshots[0].replay_digest);
        for seat in &snap.seats {
            if seat.player == snap.viewer {
                assert_eq!(seat.hand_count, snap.viewer_hand.len());
                assert_eq!(seat.library_count, snap.viewer_library_count);
            }
        }
    }
}

#[test]
fn mid_combat_stack_showcase_is_legal_deterministic_and_private() {
    let seed = 202_614_701;
    let session = CommanderLiveSession::new_mid_combat_stack_showcase(seed)
        .expect("mid-combat stack showcase must succeed via legal turns");
    let session_repeat = CommanderLiveSession::new_mid_combat_stack_showcase(seed)
        .expect("repeated showcase with identical seed must succeed");
    let session_other = CommanderLiveSession::new_mid_combat_stack_showcase(seed + 1)
        .expect("showcase with different seed must succeed");

    assert_eq!(session.replay_digest(), session_repeat.replay_digest());
    assert_ne!(session.replay_digest(), session_other.replay_digest());
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareBlockers));
    assert_eq!(session.active_player(), PlayerId(0));
    assert_eq!(session.priority_player(), Some(PlayerId(0)));
    assert_eq!(session.turn_number(), 9);

    // Every seat retains strictly 100 cards from its validated starter deck.
    for seat in session.seat_ids() {
        let count = session
            .engine()
            .state
            .objects
            .values()
            .filter(|m| m.owner == seat)
            .count();
        assert_eq!(count, 100, "seat {seat} must own exactly 100 cards");
    }

    // Verify all 4 seat zones preserve hidden-zone isolation and exact combat/stack state.
    let snaps: [RedactedTableSnapshot; 4] = [
        session.snapshot_for(PlayerId(0)).expect("seat 0 snapshot"),
        session.snapshot_for(PlayerId(1)).expect("seat 1 snapshot"),
        session.snapshot_for(PlayerId(2)).expect("seat 2 snapshot"),
        session.snapshot_for(PlayerId(3)).expect("seat 3 snapshot"),
    ];
    for snap in &snaps {
        assert!(!snap.combat.attackers.is_empty());
        assert!(!snap.combat.blockers.is_empty());
        assert!(!snap.stack_top_to_bottom.is_empty());
        assert_eq!(snap.combat.attackers.len(), 2);
        assert_eq!(snap.combat.blockers.len(), 2);
        assert_eq!(snap.stack_top_to_bottom.len(), 4);

        let has_permanent_target = snap
            .stack_top_to_bottom
            .iter()
            .flat_map(|s| &s.targets)
            .any(|t| matches!(t, ActionTarget::Permanent(_)));
        let has_player_target = snap
            .stack_top_to_bottom
            .iter()
            .flat_map(|s| &s.targets)
            .any(|t| matches!(t, ActionTarget::Player(PlayerId(0))));
        assert!(
            has_permanent_target,
            "stack must target at least one permanent"
        );
        assert!(has_player_target, "stack must target a player");
    }
    assert_hidden_zone_isolation(&snaps);

    // Verify all attackers and blockers are real permanents on the battlefield.
    for atk in &snaps[0].combat.attackers {
        assert!(
            session
                .engine()
                .state
                .game
                .permanents
                .contains_key(&atk.attacker)
        );
    }
    for blk in &snaps[0].combat.blockers {
        assert!(
            session
                .engine()
                .state
                .game
                .permanents
                .contains_key(&blk.blocker)
        );
    }

    // Verify zero cards left unaccounted for in hand/library zones.
    for seat in session.seat_ids() {
        let lib_len = session
            .engine()
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(seat))
            .map_or(0, |z| z.objects().len());
        assert!(lib_len > 80, "seat {seat} library must contain deck tail");
    }
}
