#![forbid(unsafe_code)]
//! Integration tests for 4-seat Commander lobby Ante consensus handshake,
//! Rule-0 banlist hash gating, locked `DecklistVisibility`, and starter-deck
//! protection confirmation.

use ef_commander_lobby::{
    ANTE_HANDSHAKE_KANI_HARNESS_COUNT, HandshakeBlockReason, LobbyHandshakePolicy,
    SeatHandshakeAttestation, can_inspect_lobby_decklist, evaluate_handshake_readiness,
};
use ef_mtg_deckbuilder::DecklistVisibility;

fn all_ready(
    hash: u64,
    vis: DecklistVisibility,
    ante_opt_in: bool,
) -> [SeatHandshakeAttestation; 4] {
    std::array::from_fn(|i| SeatHandshakeAttestation {
        seat_index: u8::try_from(i).unwrap(),
        ante_opt_in,
        banlist_hash: hash,
        decklist_visibility: vis,
        starter_protection_confirmed: true,
    })
}

#[test]
fn handshake_requires_unanimous_ante_exact_banlist_visibility_and_starter_confirm() {
    assert_eq!(ANTE_HANDSHAKE_KANI_HARNESS_COUNT, 2);
    let h = 0x1234_5678_9abc_def0;
    let policy = LobbyHandshakePolicy {
        ante_enabled: true,
        expected_banlist_hash: h,
        decklist_visibility: DecklistVisibility::Closed,
    };

    let ok_rep =
        evaluate_handshake_readiness(policy, all_ready(h, DecklistVisibility::Closed, true));
    assert!(ok_rep.ready_to_launch);
    assert_eq!(ok_rep.block_reason, None);
    assert_eq!(ok_rep.ante_opt_in_count, 4);
    assert_eq!(ok_rep.matching_banlist_count, 4);
    assert_eq!(ok_rep.handshake_digest_hex.len(), 16);

    // Deterministic digest check.
    let ok_dup =
        evaluate_handshake_readiness(policy, all_ready(h, DecklistVisibility::Closed, true));
    assert_eq!(ok_rep.handshake_digest_hex, ok_dup.handshake_digest_hex);

    // Missing Ante opt-in on seat 2 blocks match launch.
    let mut no_ante = all_ready(h, DecklistVisibility::Closed, true);
    no_ante[2].ante_opt_in = false;
    let r_ante = evaluate_handshake_readiness(policy, no_ante);
    assert!(!r_ante.ready_to_launch);
    assert_eq!(
        r_ante.block_reason,
        Some(HandshakeBlockReason::MissingAnteConsent { seat_index: 2 })
    );

    // Banlist hash mismatch on seat 3 blocks launch.
    let mut bad_ban = all_ready(h, DecklistVisibility::Closed, true);
    bad_ban[3].banlist_hash = h ^ 1;
    let r_ban = evaluate_handshake_readiness(policy, bad_ban);
    assert_eq!(
        r_ban.block_reason,
        Some(HandshakeBlockReason::BanlistHashMismatch { seat_index: 3 })
    );

    // Visibility policy mismatch blocks launch.
    let mut bad_vis = all_ready(h, DecklistVisibility::Closed, true);
    bad_vis[1].decklist_visibility = DecklistVisibility::Open;
    let r_vis = evaluate_handshake_readiness(policy, bad_vis);
    assert_eq!(
        r_vis.block_reason,
        Some(HandshakeBlockReason::VisibilityPolicyMismatch { seat_index: 1 })
    );

    // Unconfirmed starter-deck protection blocks launch.
    let mut bad_starter = all_ready(h, DecklistVisibility::Closed, true);
    bad_starter[0].starter_protection_confirmed = false;
    let r_st = evaluate_handshake_readiness(policy, bad_starter);
    assert_eq!(
        r_st.block_reason,
        Some(HandshakeBlockReason::StarterProtectionUnconfirmed { seat_index: 0 })
    );
}

#[test]
fn closed_decklist_visibility_restricts_inspection_to_host_and_owner_only() {
    assert!(can_inspect_lobby_decklist(
        DecklistVisibility::Closed,
        true,
        false
    ));
    assert!(can_inspect_lobby_decklist(
        DecklistVisibility::Closed,
        false,
        true
    ));
    assert!(!can_inspect_lobby_decklist(
        DecklistVisibility::Closed,
        false,
        false
    ));
    assert!(can_inspect_lobby_decklist(
        DecklistVisibility::Open,
        false,
        false
    ));
}
