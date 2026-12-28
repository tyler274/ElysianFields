//! 4-player + Spectator E2E tests for `ef-net-commander` mechanics sync:
//! replicated state sync, reconnect digest parity, CR 800.4a concession +
//! CR 724.4 Monarch/Initiative transfer, and zero hidden-zone leakage.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameEngine, ManaCost,
    ObjectId, ObjectMetadata, PlayerId, PlayerStatus, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, MechanicsSyncController, verify_reconnect_mechanics_parity,
    verify_spectator_zero_leak,
};

fn make_meta(
    object_id: ObjectId,
    def_id: String,
    name: String,
    kind: CardKind,
    seat: PlayerId,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(def_id),
        name,
        owner: seat,
        controller: seat,
        kind,
        timing: SpellTiming::Instant,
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

fn build_four_player_server() -> AuthoritativeServerState {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, players.clone()).expect("4p engine");
    for (idx, &seat) in players.iter().enumerate() {
        let hand_card = make_meta(
            ObjectId((idx as u64) + 100),
            format!("secret_hand_card_p{}", seat.0),
            format!("Secret Hand Card P{}", seat.0),
            CardKind::Instant,
            seat,
        );
        let lib_card = make_meta(
            ObjectId((idx as u64) + 200),
            format!("secret_library_card_p{}", seat.0),
            format!("Secret Library Card P{}", seat.0),
            CardKind::Sorcery,
            seat,
        );
        engine.register_card_in_zone(hand_card, ZoneKind::Hand, Some(seat));
        engine.register_card_in_zone(lib_card, ZoneKind::Library, Some(seat));
    }
    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, &seat) in players.iter().enumerate() {
        server.register_client((idx as u64) + 1, seat);
    }
    server
}

#[test]
fn four_player_sync_reconnect_parity_concede_monarch_and_spectator_isolation() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut server = build_four_player_server();
    let mut mech = MechanicsSyncController::new();
    let goaded_creature = ObjectId(301);
    let saga_id = ObjectId(501);

    mech.become_monarch(p1);
    assert_eq!(
        mech.take_initiative(p1),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    mech.goad_creature(goaded_creature, p1);
    let entry = mech
        .register_saga_read_ahead(saga_id, p1, 3, 2)
        .expect("read ahead ok");
    assert_eq!(entry.skipped_chapters, vec![1]);

    // Combat steal transfers Monarch + Initiative to P2.
    let (moved, room) = mech.on_combat_damage(p2, p1, 5);
    assert!(moved);
    assert_eq!(room, Some(RulesUndercityRoom::SecretEntrance));
    assert_eq!(mech.monarch.current(), Some(p2));
    assert_eq!(mech.initiative.holder(), Some(p2));

    // Reconnect parity via serde JSON roundtrip matches bit-for-bit + digest.
    let live = mech.build_replicated_mechanics(&[p1, p2, p3, p4], &[goaded_creature]);
    let json = serde_json::to_string(&live).expect("serialize");
    let reconnected = serde_json::from_str(&json).expect("deserialize");
    assert!(verify_reconnect_mechanics_parity(&live, &reconnected));

    // Spectator projection contains public mechanics and ZERO secret hand/library names.
    let spectator = mech.build_spectator_projection(
        &server,
        "spectator_booth_1",
        &[p1, p2, p3, p4],
        &[goaded_creature],
    );
    assert_eq!(spectator.mechanics.monarch, Some(p2));
    assert_eq!(spectator.mechanics.initiative_holder, Some(p2));
    assert_eq!(spectator.mechanics.goaded_creatures_count, 1);
    assert_eq!(
        spectator.mechanics.saga_lore_counters.get(&saga_id),
        Some(&2)
    );
    assert!(verify_spectator_zero_leak(
        &spectator,
        &[
            "Secret Hand Card P1",
            "Secret Hand Card P2",
            "Secret Library Card P3",
            "Secret Library Card P4",
            "secret_hand_card_p1",
            "secret_library_card_p2",
        ],
    ));

    // CR 800.4a concession by P2 (Monarch & Initiative holder) hands both to P3.
    mech.handle_seat_concede_cr800_4a(&mut server, p2, Some(p3))
        .expect("concede ok");
    assert_eq!(
        server
            .engine
            .state
            .game
            .players
            .get(&p2)
            .expect("p2")
            .status,
        PlayerStatus::Lost(ef_mtg_rules::LossReason::Conceded)
    );
    assert_eq!(mech.monarch.current(), Some(p3));
    assert_eq!(mech.initiative.holder(), Some(p3));

    // After P2 concedes, P1's goad still applies until P1's next turn starts.
    assert!(mech.goad.is_goaded(goaded_creature));
    let _ = mech.on_new_turn(p1);
    assert!(!mech.goad.is_goaded(goaded_creature));

    // Tampered reconnect digest fails closed.
    let mut tampered = reconnected;
    tampered.monarch = Some(p4);
    assert!(!verify_reconnect_mechanics_parity(&live, &tampered));
}
