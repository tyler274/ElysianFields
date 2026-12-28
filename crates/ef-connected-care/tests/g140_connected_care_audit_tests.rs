#![forbid(unsafe_code)]
//! Regression tests for the ef-connected-care security, authorization, and determinism audit.

use ef_connected_care::{
    AccountIncarnation, BridgeError, ConfidentialityTag, ConnectedCareBridge, ConnectedCareState,
    CreateInvitationRequest, DateOfBirth, DisconnectActor, DobVerificationOutcome, EnvelopeItem,
    InviteCredential, MobileAccountId, PairKey, TransferSubmission,
};
use ef_core::{IdempotencyKey, PatientId, PhysicianId, PracticeId};

fn make_pair(practice: &str, patient: &str) -> PairKey {
    PairKey::new(
        PracticeId::new(practice).expect("practice id"),
        PatientId::new(patient).expect("patient id"),
    )
}

fn connect_account(
    bridge: &mut ConnectedCareBridge,
    pair: &PairKey,
    account: &MobileAccountId,
    dob: DateOfBirth,
) -> ef_connected_care::ConnectionId {
    let issued = bridge
        .create_invitation(CreateInvitationRequest {
            pair: pair.clone(),
            issued_by: PhysicianId::new("phys-1").expect("phys id"),
            practice_name: "Practice".to_owned(),
            physician_name: "Dr. Example".to_owned(),
            expected_dob: dob,
            created_at: "2026-04-01T10:00:00Z".to_owned(),
        })
        .expect("create invite");
    let cred = InviteCredential::LinkToken(issued.link_token);
    let outcome = bridge
        .verify_dob(&cred, account, dob, "2026-04-01T10:01:00Z")
        .expect("verify dob");
    assert!(matches!(outcome, DobVerificationOutcome::Verified { .. }));
    let standing = bridge
        .confirm_share(&cred, account, "2026-04-01T10:02:00Z")
        .expect("confirm share");
    standing.active_connection_id.expect("connection id")
}

#[test]
fn account_deletion_replay_rejects_mismatched_account_id() {
    let mut bridge = ConnectedCareBridge::new();
    let pair = make_pair("prac-a", "pat-1");
    let owner = MobileAccountId::new("acct-owner").expect("owner id");
    let attacker = MobileAccountId::new("acct-other").expect("attacker id");
    let conn_id = connect_account(
        &mut bridge,
        &pair,
        &owner,
        DateOfBirth::new(1990, 5, 15).expect("dob"),
    );

    let err = bridge
        .end_connection(
            &conn_id,
            DisconnectActor::AccountDeletionReplay {
                account_id: attacker.clone(),
                account_incarnation: AccountIncarnation::new(1).expect("incarnation"),
            },
            "2026-04-01T10:05:00Z",
        )
        .expect_err("mismatched account deletion replay must be rejected");
    assert_eq!(
        err,
        BridgeError::UnauthorizedSender {
            connection_id: conn_id.clone(),
            sender: attacker,
        }
    );
    assert_eq!(
        bridge.clinic_standing(&pair).state,
        ConnectedCareState::Connected
    );
    assert!(bridge.audit_all_invariants().is_ok());
}

#[test]
fn active_connections_and_delivered_transfers_return_deterministic_order() {
    let mut bridge = ConnectedCareBridge::new();
    let account = MobileAccountId::new("acct-multi").expect("account id");
    let dob = DateOfBirth::new(1985, 8, 20).expect("dob");

    let p1 = make_pair("prac-1", "pat-1");
    let p2 = make_pair("prac-2", "pat-2");
    let p3 = make_pair("prac-3", "pat-3");
    let c1 = connect_account(&mut bridge, &p1, &account, dob);
    let c2 = connect_account(&mut bridge, &p2, &account, dob);
    let c3 = connect_account(&mut bridge, &p3, &account, dob);

    let active_ids: Vec<_> = bridge
        .active_connections_for_account(&account)
        .into_iter()
        .map(|s| s.active_connection_id.expect("id").as_str().to_owned())
        .collect();
    assert_eq!(
        active_ids,
        vec![
            c1.as_str().to_owned(),
            c2.as_str().to_owned(),
            c3.as_str().to_owned()
        ]
    );

    let mut xfer_ids = Vec::new();
    for idx in 0..3 {
        let env = bridge
            .submit_transfer(TransferSubmission {
                idempotency_key: IdempotencyKey::new(format!("idem-{idx}")).expect("key"),
                connection_id: c1.clone(),
                sender_account: account.clone(),
                sent_at: "2026-04-01T10:10:00Z".to_owned(),
                items: vec![EnvelopeItem {
                    item_id: format!("item-{idx}"),
                    source_version: 1,
                    confidentiality: ConfidentialityTag::Standard,
                    payload_sha256: "0".repeat(64),
                    verbatim_payload: "Synthetic note".to_owned(),
                    part2_notice: None,
                }],
                part2_consent: None,
            })
            .expect("submit transfer");
        let _ = bridge
            .confirm_practice_receipt(&env.transfer_id, "2026-04-01T10:11:00Z")
            .expect("deliver");
        xfer_ids.push(env.transfer_id.as_str().to_owned());
    }
    xfer_ids.sort();

    let delivered_ids: Vec<_> = bridge
        .delivered_transfers_for_pair(&p1)
        .into_iter()
        .map(|x| x.transfer_id.as_str().to_owned())
        .collect();
    assert_eq!(delivered_ids, xfer_ids);
    assert!(bridge.audit_all_invariants().is_ok());
}
