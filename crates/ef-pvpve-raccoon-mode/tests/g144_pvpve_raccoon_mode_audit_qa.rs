#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-pvpve-raccoon-mode` covering extraction-pool
//! conservation, starter-deck forfeiture immunity, betrayal cooldown/stack caps,
//! hidden-agenda privacy separation, and Commercial narrator callout safety.

use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, BetrayalGuard, EscalationStage, ExtractionPoolState,
    MAX_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_STACK_CAP, RaccoonBoundsError, RaccoonRaidSession,
    SeatId, SeatSetup, TrashPandaAgenda, build_narrator_callout, can_forfeit_deck_item,
    can_forfeit_starter_deck, can_trigger_betrayal_pure, clamp_betrayal_cooldown_pure,
    clamp_betrayal_stacks_pure,
};

#[test]
fn extraction_pool_conserves_exact_and_protects_starter_decks() {
    assert!(!can_forfeit_starter_deck());
    assert!(!can_forfeit_deck_item(true));
    assert!(can_forfeit_deck_item(false));

    let pool = ExtractionPoolState::new(100);
    assert_eq!(
        pool.forfeit_checked(10, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );
    let after_extract = pool.extract_checked(35).expect("extract");
    let after_forfeit = after_extract.forfeit_checked(25, false).expect("forfeit");
    assert!(after_forfeit.is_conserved());
    assert_eq!(after_forfeit.extracted, 35);
    assert_eq!(after_forfeit.forfeited, 25);
    assert_eq!(after_forfeit.remaining, 40);
    assert_eq!(
        after_forfeit.extract_checked(41),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 41,
            remaining: 40,
        })
    );

    assert_eq!(
        clamp_betrayal_cooldown_pure(u32::MAX),
        MAX_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(clamp_betrayal_stacks_pure(u8::MAX), MAX_BETRAYAL_STACK_CAP);
    assert!(!can_trigger_betrayal_pure(10, 1000, 1, 0));
    assert!(!can_trigger_betrayal_pure(
        10,
        1000,
        0,
        MAX_BETRAYAL_STACK_CAP
    ));
}

#[test]
fn hidden_agendas_stay_redacted_and_narrator_callout_is_commercial_ascii() {
    let setups = vec![
        SeatSetup {
            seat: SeatId(1),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 100,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "March".to_owned(),
            max_hp: 40,
            starting_fragments: 100,
            agenda: TrashPandaAgenda::HoardCurios { target: 3 },
        },
    ];
    let session = RaccoonRaidSession::new(
        "g144-raid",
        setups,
        "Trash Titan",
        80,
        500,
        BetrayalGuard::default(),
    )
    .expect("session");

    let p1_view = session.player_view(SeatId(1));
    assert!(
        p1_view
            .players
            .iter()
            .find(|p| p.seat == SeatId(1))
            .expect("seat 1")
            .revealed_agenda
            .is_some()
    );
    assert!(
        p1_view
            .players
            .iter()
            .find(|p| p.seat == SeatId(2))
            .expect("seat 2")
            .revealed_agenda
            .is_none()
    );
    let spec = session.spectator_view();
    assert!(spec.players.iter().all(|p| p.revealed_agenda.is_none()));

    let callout = build_narrator_callout(
        EscalationStage::HeelTurnWarning,
        "Bad\x00\n\u{202e}Name",
        250,
    );
    assert!(callout.commercial_safe);
    assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
    assert_eq!(
        callout.narrator_uuid,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(callout.line.is_ascii());
    assert!(!callout.line.bytes().any(|b| b < 0x20 || b == 0x7f));
}
