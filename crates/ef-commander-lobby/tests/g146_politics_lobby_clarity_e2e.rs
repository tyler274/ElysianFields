#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-commander-lobby`:
//! custom emote control/C1/invisible/BiDi rejection, decklist privacy mask
//! isolation, and pod launch seat bounds.

use ef_commander_lobby::{
    DecklistPrivacyMode, EmoteError, EmoteId, EmoteWheel, MAX_POD_SEATS, MIN_POD_SEATS,
    decklist_projection_mask, validate_pod_seat_count_pure,
};
use ef_mtg_rules::PlayerId;

#[test]
fn custom_emote_rejects_control_c1_and_bidi_chars() {
    let seats = [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut wheel = EmoteWheel::new(seats, 0);

    let ok = wheel.send_emote(PlayerId(0), EmoteId::Custom("Nice topdeck!".to_owned()), 1);
    assert_eq!(ok.expect("clean emote delivered").len(), 3);

    for bad in [
        "",
        "   ",
        "gg\x00wp",
        "gg\nwp",
        "gg\u{0085}wp",
        "gg\u{00AD}wp",
        "gg\u{200B}wp",
        "gg\u{202E}wp",
        "gg\u{2066}wp",
        "gg\u{FEFF}wp",
    ] {
        let err = wheel
            .send_emote(PlayerId(1), EmoteId::Custom(bad.to_owned()), 10)
            .expect_err("control/bidi emote must fail closed");
        assert_eq!(err, EmoteError::EmptyCustomEmote);
    }
}

#[test]
fn lobby_privacy_masks_and_seat_bounds_fail_closed() {
    assert!(validate_pod_seat_count_pure(MIN_POD_SEATS - 1).is_err());
    assert!(validate_pod_seat_count_pure(MIN_POD_SEATS).is_ok());
    assert!(validate_pod_seat_count_pure(MAX_POD_SEATS).is_ok());
    assert!(validate_pod_seat_count_pure(MAX_POD_SEATS + 1).is_err());

    let owner_closed = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, true);
    let opp_closed = decklist_projection_mask(DecklistPrivacyMode::HostValidationOnly, false);
    assert!(owner_closed.exposes_decklist_cards());
    assert!(!opp_closed.exposes_decklist_cards());
    assert!(!opp_closed.exposes_commanders());

    let opp_open = decklist_projection_mask(DecklistPrivacyMode::FullOpenDecklists, false);
    assert!(opp_open.exposes_decklist_cards());
    assert!(opp_open.exposes_commanders());
}
