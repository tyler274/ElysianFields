//! E2E tests for CR 301.5 / CR 303.4 attachments, checked permanent counter
//! mutations (with CR 704.5q annihilation), and keyword/granted-ability assertions.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::state::{
    AbilitySnapshot, CounterKind, CounterMutationError, PermanentState, TapState,
};
use ef_mtg_rules::zones::{
    AttachmentError, AttachmentKind, AttachmentRegistry, AttachmentUnattachReason,
};

fn make_perm(object_id: ObjectId) -> PermanentState {
    PermanentState {
        object_id,
        card_def_id: CardDefId("test_perm".to_owned()),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 2,
        toughness: 2,
        marked_damage: 0,
        is_creature: true,
    }
}

#[test]
fn cr301_cr303_attachment_lifecycle_and_sba_cleanup() {
    let mut reg = AttachmentRegistry::new();
    let (aura, equip, creature, non_creature) =
        (ObjectId(1), ObjectId(2), ObjectId(10), ObjectId(11));

    assert_eq!(
        reg.attach(equip, equip, AttachmentKind::Equipment),
        Err(AttachmentError::SelfAttachment { object_id: equip })
    );

    reg.attach(aura, creature, AttachmentKind::Aura)
        .expect("attach aura");
    reg.attach(equip, creature, AttachmentKind::Equipment)
        .expect("attach equip");
    assert!(reg.is_attached_to(aura, creature));
    assert!(reg.is_attached_to(equip, creature));
    assert_eq!(reg.attachments_on(creature), vec![aura, equip]);

    // Move Equipment onto a non-creature: triggers HostNotCreature without graveyard move.
    reg.attach(equip, non_creature, AttachmentKind::Equipment)
        .expect("reattach equip");
    let present: BTreeSet<ObjectId> = [aura, equip].into_iter().collect();
    let valid_hosts: BTreeSet<ObjectId> = [creature, non_creature].into_iter().collect();
    let creature_hosts: BTreeSet<ObjectId> = [creature].into_iter().collect();
    let empty: BTreeSet<ObjectId> = BTreeSet::new();

    let sbas =
        reg.check_illegal_attachments(&present, &valid_hosts, &creature_hosts, &empty, &empty);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].attachment_id, equip);
    assert_eq!(sbas[0].reason, AttachmentUnattachReason::HostNotCreature);
    assert!(!sbas[0].move_aura_to_graveyard);
    assert!(reg.apply_unattach_sbas(&sbas).is_empty());
    assert_eq!(reg.host_of(equip), None);

    // Host leaves battlefield: Aura must be unattached AND sent to graveyard.
    let no_creature: BTreeSet<ObjectId> = [non_creature].into_iter().collect();
    let gone_sbas = reg.check_illegal_attachments(&present, &no_creature, &empty, &empty, &empty);
    assert_eq!(gone_sbas.len(), 1);
    assert_eq!(gone_sbas[0].reason, AttachmentUnattachReason::MissingHost);
    assert!(gone_sbas[0].move_aura_to_graveyard);
    assert_eq!(reg.apply_unattach_sbas(&gone_sbas), vec![aura]);
    assert!(reg.is_empty());

    // Protection from Aura sends Aura to graveyard; phased-out host only detaches.
    reg.attach(aura, creature, AttachmentKind::Aura)
        .expect("reattach aura");
    let prot: BTreeSet<ObjectId> = [aura].into_iter().collect();
    let prot_sbas =
        reg.check_illegal_attachments(&present, &valid_hosts, &creature_hosts, &empty, &prot);
    assert_eq!(
        prot_sbas[0].reason,
        AttachmentUnattachReason::HostHasProtection
    );
    assert!(prot_sbas[0].move_aura_to_graveyard);

    let phased: BTreeSet<ObjectId> = [creature].into_iter().collect();
    let phased_sbas =
        reg.check_illegal_attachments(&present, &valid_hosts, &creature_hosts, &phased, &empty);
    assert_eq!(
        phased_sbas[0].reason,
        AttachmentUnattachReason::HostPhasedOut
    );
    assert!(!phased_sbas[0].move_aura_to_graveyard);
}

#[test]
fn permanent_counters_checked_mutation_and_cr704_5q_annihilation() {
    let mut perm = make_perm(ObjectId(50));
    assert_eq!(perm.counter_count_of_kind(CounterKind::PlusOnePlusOne), 0);

    assert_eq!(
        perm.add_counters_checked(CounterKind::PlusOnePlusOne, 3),
        Ok(3)
    );
    assert_eq!(perm.effective_power(), 5);
    assert_eq!(
        perm.add_counters_checked(CounterKind::PlusOnePlusOne, u32::MAX),
        Err(CounterMutationError::Overflow {
            kind: CounterKind::PlusOnePlusOne,
            current: 3,
            delta: u32::MAX,
        })
    );
    assert_eq!(perm.counter_count_of_kind(CounterKind::PlusOnePlusOne), 3);

    assert_eq!(
        perm.remove_counters_checked(CounterKind::PlusOnePlusOne, 4),
        Err(CounterMutationError::Underflow {
            kind: CounterKind::PlusOnePlusOne,
            current: 3,
            delta: 4,
        })
    );
    assert_eq!(perm.counter_count_of_kind(CounterKind::PlusOnePlusOne), 3);

    assert_eq!(
        perm.add_counters_checked(CounterKind::MinusOneMinusOne, 2),
        Ok(2)
    );
    let ann = perm.annihilate_plus_minus_sba();
    assert_eq!(ann.annihilated_pairs, 2);
    assert_eq!(perm.counter_count_of_kind(CounterKind::PlusOnePlusOne), 1);
    assert_eq!(perm.counter_count_of_kind(CounterKind::MinusOneMinusOne), 0);
    assert!(!perm.counters.contains_key(&CounterKind::MinusOneMinusOne));

    assert_eq!(
        perm.remove_counters_checked(CounterKind::PlusOnePlusOne, 1),
        Ok(0)
    );
    assert!(!perm.counters.contains_key(&CounterKind::PlusOnePlusOne));
}

#[test]
fn ability_snapshot_handles_base_granted_layer6_strip_and_mismatch_detail() {
    let oid = ObjectId(77);
    let mut abilities = AbilitySnapshot::new(["Flying", "  Vigilance "]);
    assert!(abilities.assert_ability(oid, "flying", true).matched);
    assert!(abilities.assert_ability(oid, "VIGILANCE", true).matched);
    assert!(abilities.assert_ability(oid, "trample", false).matched);

    abilities.grant("Trample");
    assert!(abilities.has_ability("trample"));
    assert_eq!(
        abilities.effective_abilities(),
        vec!["flying", "trample", "vigilance"]
    );

    // Layer-6 strip clears base and prior granted abilities; subsequent grant still applies.
    abilities.remove_all_abilities();
    let miss = abilities.assert_ability(oid, "flying", true);
    assert!(!miss.matched);
    assert!(miss.detail.contains("mismatch"));
    assert!(miss.detail.contains("flying"));

    abilities.grant("Hexproof");
    assert!(abilities.assert_ability(oid, "hexproof", true).matched);
    assert!(abilities.assert_ability(oid, "trample", false).matched);
}
