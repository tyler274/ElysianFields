//! G145 dedicated-server 4-player Commander E2E soak covering spectator
//! redaction, closed decklists, auto-pass determinism, `.efreplay` verification,
//! and ante wager enforcement with starter-deck immunity.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::time::Instant;

use ef_commander_dedicated_server::room::RoomState;
use ef_commander_dedicated_server::{
    AnteCardProvenance, AnteEnforcementKind, AnteEscrowState, AnteStakeItem, CreateRoomRequest,
    DecklistVisibility, RoomAnteState, RoomId, verify_efreplay_jsonl,
};
use ef_commander_live_session::DeckId;
use ef_format_ruleset_engine::{AnteRulesetMode, ForgedVariantPolicy, FormatId};
use ef_mtg_rules::ObjectId;

fn create_soak_room(seed: u64, seat0_auto_pass: bool) -> RoomState {
    let req = CreateRoomRequest {
        name: "G145 E2E Soak".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "HostSeat".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(seed),
    };
    let (mut room, _tok) =
        RoomState::new(RoomId("g145-soak".to_owned()), req, 1, seed).expect("create 4p room");
    room.set_auto_pass_no_moves(0, seat0_auto_pass)
        .expect("set seat 0 auto-pass");
    for seat_idx in 1u8..4 {
        room.set_bot_seat(
            0,
            seat_idx,
            true,
            Some(format!("Bot{seat_idx}")),
            Some(DeckId::ALL[usize::from(seat_idx)]),
        )
        .expect("assign bot");
    }
    room
}

#[test]
fn four_player_room_soak_verifies_redaction_closed_decklists_and_replay_parity() {
    let mut room = create_soak_room(145_100_007, true);

    // Closed-decklist enforcement in lobby before match start: non-owners cannot read peer decks.
    let guest_view = room.lobby_snapshot_for_viewer(Some(1));
    let _spectator_lobby = room.lobby_snapshot_for_viewer(None);
    assert_eq!(
        guest_view.effective_ruleset.decklist_visibility,
        DecklistVisibility::Closed
    );
    let (vis, peer_decklists) = room.seat_decklists_for_viewer(Some(1));
    assert_eq!(vis, DecklistVisibility::Closed);
    for dl in peer_decklists {
        if dl.seat != 1 {
            assert!(dl.decklist_redacted);
            assert!(
                dl.visible_decklist.is_none(),
                "closed decklist leaked cards for seat {}",
                dl.seat
            );
        }
    }

    room.start_match(0).expect("start 4p match");

    let start = Instant::now();
    for _ in 0..80 {
        let _events = room.tick(start, true, 8);

        // Verify strict spectator isolation: zero private hand ObjectIds appear anywhere.
        let mut hidden_hand_ids = BTreeSet::new();
        for seat in 0u8..4 {
            if let Some(snap) = room.snapshot_for_seat_and_mark_seen(seat) {
                for c in &snap.viewer_hand {
                    let _ = hidden_hand_ids.insert(c.object_id);
                }
            }
        }
        let spec = room.spectator_snapshot().expect("spectator snapshot");
        let mut spec_public: BTreeSet<ObjectId> = BTreeSet::new();
        for seat in &spec.seats {
            for c in &seat.battlefield {
                let _ = spec_public.insert(c.card.object_id);
            }
            for c in &seat.graveyard {
                let _ = spec_public.insert(c.card.object_id);
            }
            for c in &seat.command_zone {
                let _ = spec_public.insert(c.card.object_id);
            }
        }
        for c in &spec.exile_zone {
            let _ = spec_public.insert(c.card.object_id);
        }
        for oid in &hidden_hand_ids {
            assert!(
                !spec_public.contains(oid),
                "spectator snapshot leaked private hand object {oid:?}"
            );
        }
    }

    let (jsonl, count, expected_digest) = room.export_replay_jsonl().expect("export replay");
    assert!(count > 0);
    let verified = verify_efreplay_jsonl(&jsonl).expect("verify efreplay");
    assert_eq!(verified.actual_final_digest, expected_digest);
}

#[test]
fn ante_wager_protects_starters_enforces_consent_normalizes_forged_and_settles_once() {
    let room_id = RoomId("g145-ante".to_owned());
    let mut ante = RoomAnteState::new();
    ante.enforcement = AnteEnforcementKind::NpcEnforced;

    let starter = AnteStakeItem {
        instance_id: 1001,
        base_card_id: "starter_land".to_owned(),
        provenance: AnteCardProvenance::SoulboundStarter,
        forged_power_bonus: 0,
        forged_toughness_bonus: 0,
        forged_ability_slots: 0,
        shimmer_tier: 0,
    };
    let earned = AnteStakeItem {
        instance_id: 2001,
        base_card_id: "earned_relic".to_owned(),
        provenance: AnteCardProvenance::EarnedTradable,
        forged_power_bonus: 0,
        forged_toughness_bonus: 0,
        forged_ability_slots: 0,
        shimmer_tier: 1,
    };
    let forged = AnteStakeItem {
        instance_id: 3001,
        base_card_id: "forged_blade".to_owned(),
        provenance: AnteCardProvenance::ForgedVariant,
        forged_power_bonus: 3,
        forged_toughness_bonus: 2,
        forged_ability_slots: 1,
        shimmer_tier: 4,
    };

    // Tournament normalization strips gameplay bonuses while preserving cosmetic shimmer.
    let norm = forged.normalize_for_policy(ForgedVariantPolicy::TournamentNormalized);
    assert_eq!(norm.power_bonus, 0);
    assert_eq!(norm.toughness_bonus, 0);
    assert_eq!(norm.ability_slots, 0);
    assert_eq!(norm.shimmer_tier, 4);
    assert!(!norm.forged_active);
    assert!(norm.cosmetic_preserved);

    // Soulbound starter cards and zero-starter-floor states fail closed.
    assert!(
        ante.submit_stake(0, vec![starter], 1, AnteRulesetMode::EnabledUnanimousOnly)
            .is_err()
    );
    assert!(
        ante.submit_stake(
            0,
            vec![earned.clone()],
            0,
            AnteRulesetMode::EnabledUnanimousOnly
        )
        .is_err()
    );

    // Submit valid stakes for seats 0 and 1, confirm unanimous consent required before lock.
    ante.submit_stake(0, vec![earned], 1, AnteRulesetMode::EnabledUnanimousOnly)
        .expect("seat 0 valid stake");
    ante.set_consent(0, true).expect("seat 0 consent");
    ante.set_consent(1, true).expect("seat 1 consent");
    ante.submit_stake(1, vec![forged], 1, AnteRulesetMode::EnabledUnanimousOnly)
        .expect("seat 1 stake resets peer consent");
    // Anti-bait-and-switch: seat 1 changing stake cleared seat 0 consent, so lock must fail.
    assert!(
        ante.validate_and_lock(AnteRulesetMode::EnabledUnanimousOnly, &[0, 1])
            .is_err()
    );

    // Re-consent all required seats and lock escrow cleanly.
    ante.set_consent(0, true).expect("seat 0 re-consent");
    ante.set_consent(1, true).expect("seat 1 re-consent");
    ante.validate_and_lock(AnteRulesetMode::EnabledUnanimousOnly, &[0, 1])
        .expect("escrow locked");
    assert_eq!(ante.escrow_state, AnteEscrowState::Locked);

    // Atomic single-shot settlement transfers loser stake (3001) to winner seat 0.
    let ledger = ante.settle_once(&room_id, Some(0)).expect("settle once");
    assert_eq!(ledger.winner_seat, Some(0));
    assert_eq!(ledger.total_cards_transferred, 1);
    assert_eq!(ledger.transfers[0].from_seat, 1);
    assert_eq!(ledger.transfers[0].to_seat, Some(0));
    assert_eq!(ledger.transfers[0].card_instance_ids, vec![3001]);

    // Double-settlement fails closed.
    assert!(ante.settle_once(&room_id, Some(0)).is_err());
}
