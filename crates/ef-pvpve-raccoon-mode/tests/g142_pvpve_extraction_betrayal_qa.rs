#![forbid(unsafe_code)]
//! G142.20 QA integration tests for `ef-pvpve-raccoon-mode`.
//!
//! Covers extraction-pool conservation and starter-deck forfeiture protection,
//! betrayal cooldown/stack clamping bounds, Aeon Aha narrator Commercial voice
//! invariants across all escalation stages, malformed JSON rejection, and
//! deterministic showcase replay digest parity.

use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, BetrayalGuard, EscalationStage, ExtractionPoolState,
    FRAME_NARRATOR_SPEAKER, MAX_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_STACK_CAP,
    RaccoonBoundsError, RaccoonModeShowcase, RaccoonRaidSession, build_narrator_callout,
    can_forfeit_deck_item, can_forfeit_starter_deck, can_trigger_betrayal_pure,
    clamp_betrayal_cooldown_pure, clamp_betrayal_stacks_pure, showcase_pvpve_raccoon_mode,
    tick_betrayal_cooldown_pure,
};

#[test]
fn extraction_pool_conservation_and_starter_deck_protection_hold() {
    assert!(!can_forfeit_starter_deck());
    assert!(!can_forfeit_deck_item(true));
    assert!(can_forfeit_deck_item(false));

    let pool = ExtractionPoolState::new(100);
    assert!(pool.is_conserved());

    // Extract 60, forfeit 40 non-starter -> conserved at zero remaining.
    let after_extract = pool.extract_checked(60).expect("extract 60");
    assert!(after_extract.is_conserved());
    let after_forfeit = after_extract
        .forfeit_checked(40, false)
        .expect("forfeit 40 non-starter");
    assert!(after_forfeit.is_conserved());
    assert_eq!(after_forfeit.extracted, 60);
    assert_eq!(after_forfeit.forfeited, 40);
    assert_eq!(after_forfeit.remaining, 0);

    // Over-extraction and starter-deck forfeiture fail closed.
    assert_eq!(
        after_forfeit.extract_checked(1),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 1,
            remaining: 0,
        })
    );
    assert_eq!(
        pool.forfeit_checked(10, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );

    // Tampered unconserved pool fails closed before mutating.
    let tampered = ExtractionPoolState {
        total: 100,
        extracted: 50,
        forfeited: 50,
        remaining: 1,
    };
    assert!(!tampered.is_conserved());
    assert!(matches!(
        tampered.extract_checked(1),
        Err(RaccoonBoundsError::PoolConservationMismatch {
            accounted: 101,
            total: 100,
        })
    ));

    // Cooldown and stack-cap pure bounds.
    assert_eq!(
        clamp_betrayal_cooldown_pure(u32::MAX),
        MAX_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(clamp_betrayal_stacks_pure(u8::MAX), MAX_BETRAYAL_STACK_CAP);
    assert_eq!(tick_betrayal_cooldown_pure(0, 1), 0);
    assert_eq!(tick_betrayal_cooldown_pure(3, 1), 2);
    assert!(!can_trigger_betrayal_pure(1, 100, 0, 0));
    assert!(!can_trigger_betrayal_pure(2, 100, 1, 0));
    assert!(!can_trigger_betrayal_pure(2, 0, 0, 0));
    assert!(!can_trigger_betrayal_pure(
        2,
        100,
        0,
        MAX_BETRAYAL_STACK_CAP
    ));
    assert!(can_trigger_betrayal_pure(2, 100, 0, 0));
}

#[test]
fn narrator_callouts_pin_commercial_uuid_and_sanitize_inputs() {
    let all_stages = [
        EscalationStage::CoopShielded,
        EscalationStage::CoopRaid,
        EscalationStage::HeelTurnWarning,
        EscalationStage::ArchTraitorActive,
        EscalationStage::BountyShifted,
        EscalationStage::FfaEscalation,
        EscalationStage::CoopVictory,
        EscalationStage::TraitorVictory,
        EscalationStage::FfaVictory,
        EscalationStage::BossWipe,
    ];
    let gated = concat!("nihi", "lux");

    for stage in all_stages {
        let callout = build_narrator_callout(stage, "Stelle\n\u{202E}!", 250);
        assert_eq!(callout.speaker, FRAME_NARRATOR_SPEAKER);
        assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
        assert!(callout.commercial_safe);
        assert!(callout.line.is_ascii());
        assert!(!callout.line.contains('\n'));
        assert!(!callout.line.to_ascii_lowercase().contains(gated));
    }

    let fallback = build_narrator_callout(EscalationStage::CoopRaid, "   \r\t ", 0);
    assert!(fallback.line.contains("Trailblazer"));
}

#[test]
fn malformed_json_rejection_and_showcase_replay_digest_parity() {
    assert!(serde_json::from_str::<RaccoonRaidSession>("{bad").is_err());
    assert!(serde_json::from_str::<BetrayalGuard>("{\"base_heist_pct\":50}").is_err());
    assert!(serde_json::from_str::<RaccoonModeShowcase>("[]").is_err());

    let run_a = showcase_pvpve_raccoon_mode();
    let run_b = showcase_pvpve_raccoon_mode();
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.replay_digest, run_b.replay_digest);
    assert!(run_a.turn_one_betrayal_blocked);
    assert!(run_a.conservation.conserved);
    assert!(run_a.conservation.all_curios_unique);

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    let decoded: RaccoonModeShowcase = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, run_a);
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
    assert!(!json.to_ascii_lowercase().contains(concat!("nihi", "lux")));
}
