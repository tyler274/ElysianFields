use ef_commander_dedicated_server::room::RoomState;
use ef_commander_dedicated_server::{
    AnteCardProvenance, AnteEscrowState, AnteStakeItem, CreateRoomRequest, DedicatedServerMsg,
    RoomId,
};
use ef_commander_live_session::{ClientCommand, DeckId};
use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, ForgedVariantPolicy, FormatId, LobbyRulesetOverride,
};

fn forged_stake(instance_id: u64, base_card_id: &str) -> AnteStakeItem {
    AnteStakeItem {
        instance_id,
        base_card_id: base_card_id.to_owned(),
        provenance: AnteCardProvenance::ForgedVariant,
        forged_power_bonus: 2,
        forged_toughness_bonus: 2,
        forged_ability_slots: 1,
        shimmer_tier: 4,
    }
}

fn soulbound_stake(instance_id: u64) -> AnteStakeItem {
    AnteStakeItem {
        instance_id,
        base_card_id: "starter_land".to_owned(),
        provenance: AnteCardProvenance::SoulboundStarter,
        forged_power_bonus: 0,
        forged_toughness_bonus: 0,
        forged_ability_slots: 0,
        shimmer_tier: 0,
    }
}

fn new_two_seat_room() -> RoomState {
    let req = CreateRoomRequest {
        name: "Ante Purple Room".to_owned(),
        format: FormatId::Commander,
        max_seats: 2,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(0xA17E_0001),
    };
    let (mut room, _tok0) =
        RoomState::new(RoomId::new("ante-room-1"), req, 1, 0xA17E_0001).expect("create room");
    let (_seat1, _tok1) = room
        .join_player(2, "Guest".to_owned(), None, DeckId::ALL[1], None)
        .expect("join seat 1");
    room
}

#[test]
fn purple_team_ante_consent_soulbound_normalization_and_single_shot_settlement() {
    let mut room = new_two_seat_room();

    // Default safe state: Ante disabled, forged TournamentNormalized, decklists Closed.
    assert_eq!(room.effective_ruleset.ante_mode, AnteRulesetMode::Disabled);
    assert_eq!(
        room.effective_ruleset.forged_variant_policy,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert_eq!(
        room.effective_ruleset.decklist_visibility,
        DecklistVisibility::Closed
    );

    // Staking fails closed while Ante is disabled.
    assert!(
        room.submit_ante_stake(0, vec![forged_stake(10, "sol_ring")], 1)
            .is_err()
    );

    // Enable unanimous opt-in Ante while keeping TournamentNormalized + Closed decklists.
    room.update_rule0_override(
        0,
        LobbyRulesetOverride {
            ante_mode: Some(AnteRulesetMode::EnabledUnanimousOnly),
            forged_variant_policy: Some(ForgedVariantPolicy::TournamentNormalized),
            ..LobbyRulesetOverride::default()
        },
    )
    .expect("enable ante rule0");

    // Non-unanimous consent blocks match start.
    room.set_ante_consent(0, true).expect("seat 0 consents");
    let start_err = room
        .start_match(0)
        .expect_err("non-unanimous consent must block start");
    assert!(start_err.contains("unanimous ante consent"));

    // Soulbound starter cards cannot be staked.
    let soulbound_err = room
        .submit_ante_stake(0, vec![soulbound_stake(99)], 1)
        .expect_err("soulbound stake must be rejected");
    assert!(soulbound_err.contains("soulbound"));

    // Starter deck floor violation (< 1 legal starter deck) fails closed.
    let floor_err = room
        .submit_ante_stake(0, vec![forged_stake(11, "arcane_signet")], 0)
        .expect_err("floor violation must be rejected");
    assert!(floor_err.contains("starter deck floor"));

    // Submitting valid forged stakes triggers bait-and-switch consent reset on other seats.
    room.set_ante_consent(1, true).expect("seat 1 consents");
    room.submit_ante_stake(0, vec![forged_stake(11, "arcane_signet")], 1)
        .expect("seat 0 stake ok");
    assert_eq!(room.ante.seat_consent.get(&1).copied(), Some(false));
    room.submit_ante_stake(1, vec![forged_stake(22, "command_tower")], 1)
        .expect("seat 1 stake ok");
    assert_eq!(room.ante.seat_consent.get(&0).copied(), Some(false));

    // Re-affirm unanimous opt-in.
    room.set_ante_consent(0, true).expect("seat 0 re-consents");
    room.set_ante_consent(1, true).expect("seat 1 re-consents");

    // Verify forged variants normalize under TournamentNormalized with zero decklist leakage.
    match room.ante_status_message() {
        DedicatedServerMsg::AnteStatusUpdated {
            ante_mode,
            forged_variant_policy,
            escrow_state,
            seats,
            settlement_ledger,
            ..
        } => {
            assert_eq!(ante_mode, AnteRulesetMode::EnabledUnanimousOnly);
            assert_eq!(
                forged_variant_policy,
                ForgedVariantPolicy::TournamentNormalized
            );
            assert_eq!(escrow_state, AnteEscrowState::Unlocked);
            assert!(settlement_ledger.is_none());
            assert_eq!(seats.len(), 2);
            let norm = &seats[0].normalized_stakes[0];
            assert_eq!(norm.power_bonus, 0);
            assert_eq!(norm.toughness_bonus, 0);
            assert_eq!(norm.ability_slots, 0);
            assert_eq!(norm.shimmer_tier, 4);
            assert!(!norm.forged_active);
            assert!(norm.cosmetic_preserved);
        }
        other => panic!("unexpected message: {other:?}"),
    }

    // Start match succeeds and locks escrow.
    room.start_match(0).expect("unanimous ante start ok");
    assert_eq!(room.ante.escrow_state, AnteEscrowState::Locked);

    // Conceding ends the match and settles escrow atomically exactly once.
    room.submit_command(1, ClientCommand::Concede)
        .expect("seat 1 concedes");
    assert_eq!(room.ante.escrow_state, AnteEscrowState::Settled);
    let ledger = room
        .ante
        .settlement_ledger
        .clone()
        .expect("settlement ledger emitted");
    assert_eq!(ledger.winner_seat, Some(0));
    assert!(!ledger.refunded);
    assert_eq!(ledger.total_cards_transferred, 1);
    assert_eq!(ledger.transfers[0].from_seat, 1);
    assert_eq!(ledger.transfers[0].to_seat, Some(0));
    assert_eq!(ledger.transfers[0].card_instance_ids, vec![22]);

    // Calling settle_once again fails closed; try_settle returns None.
    assert!(room.ante.settle_once(&room.room_id, Some(0)).is_err());
    assert!(room.try_settle_ante_if_game_over().is_none());
}
