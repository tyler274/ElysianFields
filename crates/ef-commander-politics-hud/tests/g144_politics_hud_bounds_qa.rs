#![forbid(unsafe_code)]

use ef_commander_politics_hud::{
    BoundedDealRecord, DealBoundsError, MAX_DEAL_DURATION_TURNS, PoliticsHudController,
    is_deal_expired_pure, is_goaded_attack_legal_pure, showcase_commander_politics_hud,
    validate_deal_duration_pure, verify_trackers_crown_conservation,
};

#[test]
fn g144_politics_deal_goad_crown_conservation_and_determinism() {
    assert_eq!(
        validate_deal_duration_pure(0),
        Err(DealBoundsError::InvalidDuration { turns: 0 })
    );
    assert_eq!(
        validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS + 1),
        Err(DealBoundsError::InvalidDuration {
            turns: MAX_DEAL_DURATION_TURNS + 1
        })
    );
    assert_eq!(
        BoundedDealRecord::new(1, 0, 0, 4, 1, 2),
        Err(DealBoundsError::SelfDealDisallowed { seat: 0 })
    );
    assert!(is_deal_expired_pure(u32::MAX, 10, u32::MAX));
    assert!(!is_goaded_attack_legal_pure(0, 1, 1, true));
    assert!(is_goaded_attack_legal_pure(0, 1, 2, true));
    assert!(is_goaded_attack_legal_pure(0, 1, 1, false));

    let hud = PoliticsHudController::new_commander_pod();
    assert!(verify_trackers_crown_conservation(hud.trackers(), 4));

    let s1 = showcase_commander_politics_hud();
    let s2 = showcase_commander_politics_hud();
    assert_eq!(s1.digest, s2.digest);
    assert!(verify_trackers_crown_conservation(&s1.trackers, 4));
}
