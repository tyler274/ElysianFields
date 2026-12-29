//! Live Bevy `World` parity E2E tests for CR 301.5 / CR 303.4 attachments,
//! checked permanent counters + CR 704.5q annihilation, and `AbilitySnapshot` assertions.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_bevy_rules_ecs::{
    AttachedTo, Counters, EffectiveCharacteristics, ExternalObjectId,
    apply_ecs_counter_annihilation, assert_ecs_entity_ability, diff_cr301_attachment_parity,
    sync_attachments_to_registry, sync_ecs_stat_counters_to_rules,
};
use ef_layer_dependency_solver::CounterKind as SolverCounterKind;
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::state::{CounterKind, PermanentState, TapState};
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry, AttachmentUnattachReason};

#[test]
fn ecs_attachment_registry_counters_and_abilities_match_rules_kernel() {
    let mut world = World::new();
    let (host_oid, equip_oid, aura_oid) = (ObjectId(10), ObjectId(20), ObjectId(30));

    let mut eff = EffectiveCharacteristics {
        name: "Vanguard".to_owned(),
        controller: PlayerId(1),
        abilities: ["Flying", "Vigilance", "Hexproof"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        cant_have_abilities: ["Hexproof"].into_iter().map(str::to_owned).collect(),
        power: 3,
        toughness: 3,
        ..EffectiveCharacteristics::default()
    };
    let _ = eff.abilities.insert("First Strike".to_owned());

    let mut counters = Counters::default();
    counters.add(SolverCounterKind::PlusOnePlusOne, 4);
    counters.add(SolverCounterKind::MinusOneMinusOne, 2);

    let host_ent = world
        .spawn((ExternalObjectId(host_oid), eff, counters))
        .id();
    let _equip_ent = world
        .spawn((ExternalObjectId(equip_oid), AttachedTo(host_ent)))
        .id();
    let _aura_ent = world
        .spawn((ExternalObjectId(aura_oid), AttachedTo(host_ent)))
        .id();

    // 1. Attachment parity against ef-mtg-rules AttachmentRegistry.
    let mut kinds = BTreeMap::new();
    let _ = kinds.insert(equip_oid, AttachmentKind::Equipment);
    let _ = kinds.insert(aura_oid, AttachmentKind::Aura);

    let mut ecs_reg = sync_attachments_to_registry(&mut world, &kinds).expect("ecs sync");
    let mut rules_reg = AttachmentRegistry::new();
    rules_reg
        .attach(equip_oid, host_oid, AttachmentKind::Equipment)
        .expect("rules equip");
    rules_reg
        .attach(aura_oid, host_oid, AttachmentKind::Aura)
        .expect("rules aura");

    assert!(diff_cr301_attachment_parity(&ecs_reg, &rules_reg, &[equip_oid, aura_oid]).is_empty());

    // Host disappears -> Aura moves to graveyard while Equipment stays unattached.
    let present: BTreeSet<ObjectId> = [equip_oid, aura_oid].into_iter().collect();
    let empty: BTreeSet<ObjectId> = BTreeSet::new();
    let sbas = ecs_reg.check_illegal_attachments(&present, &empty, &empty, &empty, &empty);
    assert_eq!(sbas.len(), 2);
    assert!(
        sbas.iter()
            .all(|s| s.reason == AttachmentUnattachReason::MissingHost)
    );
    assert_eq!(ecs_reg.apply_unattach_sbas(&sbas), vec![aura_oid]);
    assert!(!diff_cr301_attachment_parity(&ecs_reg, &rules_reg, &[equip_oid, aura_oid]).is_empty());

    // 2. Checked counter sync + CR 704.5q annihilation parity.
    let mut rules_perm = PermanentState {
        object_id: host_oid,
        card_def_id: CardDefId("vanguard".to_owned()),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 3,
        toughness: 3,
        marked_damage: 0,
        is_creature: true,
    };
    let ecs_counters = world.get::<Counters>(host_ent).expect("counters").clone();
    let rules_ann =
        sync_ecs_stat_counters_to_rules(&mut rules_perm, &ecs_counters).expect("rules sync");
    let ecs_ann = apply_ecs_counter_annihilation(&mut world, host_ent).expect("ecs ann");
    assert_eq!(rules_ann, ecs_ann);
    assert_eq!(ecs_ann.annihilated_pairs, 2);
    assert_eq!(
        rules_perm.counter_count_of_kind(CounterKind::PlusOnePlusOne),
        2
    );
    assert_eq!(
        rules_perm.counter_count_of_kind(CounterKind::MinusOneMinusOne),
        0
    );
    let post = world.get::<Counters>(host_ent).expect("post counters");
    assert_eq!(
        post.counts.get(&SolverCounterKind::PlusOnePlusOne),
        Some(&2)
    );
    assert!(
        !post
            .counts
            .contains_key(&SolverCounterKind::MinusOneMinusOne)
    );

    // 3. Ability assertion respects cant_have_abilities (CR 613.1f) and reports mismatch detail.
    let fly = assert_ecs_entity_ability(&world, host_ent, "flying", true).expect("flying");
    assert!(fly.matched);
    let hex = assert_ecs_entity_ability(&world, host_ent, "hexproof", true).expect("hexproof");
    assert!(!hex.matched);
    assert!(hex.detail.contains("mismatch"));
    assert!(hex.detail.contains("hexproof"));
}
