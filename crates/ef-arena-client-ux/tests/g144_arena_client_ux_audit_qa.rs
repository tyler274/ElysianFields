//! G144 audit QA tests for `ef-arena-client-ux` covering Escape handling on
//! `BlockerOrderModal`, saturating `remaining_toughness` bounds, auto-pass
//! safety, and hypergeometric draw-odds domain checks.

#![forbid(unsafe_code)]

use ef_arena_client_ux::{
    ArenaClientUxState, AttackerDamageProfile, AutoPassUxInputs, AutoPassUxStatus,
    BlockerOrderEntry, ClientUxInput, DrawOddsError, MAX_HYPERGEOM_POPULATION,
    evaluate_auto_pass_ux_banner, hypergeometric_at_least_bps, hypergeometric_exact_bps,
};

#[test]
fn escape_closes_blocker_order_modal_and_saturates_remaining_toughness() {
    let entry = BlockerOrderEntry {
        blocker_id: 10,
        name: "Shield Bearer".to_owned(),
        power: 1,
        toughness: 4,
        damage_marked: 0,
        indestructible: false,
    };
    assert_eq!(entry.remaining_toughness(), 4);
    assert_eq!(entry.lethal_required(AttackerDamageProfile::Standard), 4);
    assert_eq!(entry.lethal_required(AttackerDamageProfile::Deathtouch), 1);

    let extreme_neg = BlockerOrderEntry {
        blocker_id: 11,
        name: "Extreme Neg".to_owned(),
        power: 0,
        toughness: 10,
        damage_marked: i32::MIN,
        indestructible: false,
    };
    assert_eq!(extreme_neg.remaining_toughness(), i32::MAX);

    let extreme_pos = BlockerOrderEntry {
        blocker_id: 12,
        name: "Extreme Pos".to_owned(),
        power: 0,
        toughness: 2,
        damage_marked: i32::MAX,
        indestructible: false,
    };
    assert_eq!(extreme_pos.remaining_toughness(), 0);

    let mut ux = ArenaClientUxState::new(0);
    let _ = ux.apply(ClientUxInput::OpenBlockerOrderModal {
        attacker_id: 1,
        attacker_name: "Titan".to_owned(),
        attacker_power: 6,
        defender_seat: 1,
        profile: AttackerDamageProfile::Trample,
        blockers: vec![entry],
    });
    assert!(ux.blocker_order.open);

    let _ = ux.apply(ClientUxInput::PressEscape);
    assert!(!ux.blocker_order.open);
    assert!(ux.blocker_order.manual_overrides.is_empty());
}

#[test]
fn autopass_banner_and_hypergeom_draw_odds_enforce_bounds() {
    let paused_legal = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 1,
        opponent_or_stack_changed: true,
        turn_number: 3,
        priority_seq: 7,
    });
    assert!(!paused_legal.should_auto_pass);
    assert_eq!(
        paused_legal.status,
        AutoPassUxStatus::PausedOpponentStackChange
    );

    let paused_fc = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: true,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 3,
        priority_seq: 8,
    });
    assert!(!paused_fc.should_auto_pass);
    assert_eq!(paused_fc.status, AutoPassUxStatus::PausedFullControl);

    let pass_ok = evaluate_auto_pass_ux_banner(AutoPassUxInputs {
        auto_pass_enabled: true,
        full_control_held: false,
        legal_action_count: 0,
        opponent_or_stack_changed: false,
        turn_number: 3,
        priority_seq: 9,
    });
    assert!(pass_ok.should_auto_pass);
    assert_eq!(pass_ok.status, AutoPassUxStatus::EngagedNoMoves);

    assert_eq!(
        hypergeometric_exact_bps(0, 0, 0, 0),
        Err(DrawOddsError::InvalidPopulation { population: 0 })
    );
    assert_eq!(
        hypergeometric_at_least_bps(MAX_HYPERGEOM_POPULATION + 1, 1, 1, 1),
        Err(DrawOddsError::InvalidPopulation {
            population: MAX_HYPERGEOM_POPULATION + 1
        })
    );
    assert_eq!(hypergeometric_at_least_bps(99, 35, 7, 0), Ok(10_000));
}
