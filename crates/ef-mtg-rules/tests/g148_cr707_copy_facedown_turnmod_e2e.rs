#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::dfc::{
    CardSideSelection, CopiableValues, CopyEffectKind, FaceDownKind, FaceDownState,
    MAX_MUTATE_STACK_DEPTH, MultiFaceState, MutateStack, apply_copy_effect,
    copy_spell_preserving_targets,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::planeswalker::{
    BattleError, BattleState, EmblemDescriptor, EmblemRegistry, MAX_EMBLEMS_PER_REGISTRY,
};
use ef_mtg_rules::turn::{ExtraTurnQueue, MAX_EXTRA_TURNS, MAX_TURN_CONTROLLERS, TurnControlStack};

fn sample_values(id: &str, name: &str, p: i32, t: i32, kw: &[&str], ab: &[&str]) -> CopiableValues {
    CopiableValues {
        card_def_id: CardDefId::new(id),
        name: name.to_owned(),
        mana_value: 3,
        types: vec!["Creature".to_owned()],
        power: p,
        toughness: t,
        keywords: kw.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>(),
        abilities: ab.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[test]
fn cr707_clone_mutate_spell_copy_and_facedown_rules_hold() {
    let base = sample_values("base", "Host Beast", 2, 3, &["trample"], &["draw_on_hit"]);
    let top = sample_values("top", "Apex Flyer", 4, 5, &["flying"], &["ping_on_mutate"]);

    let cloned = apply_copy_effect(&base, &top, &CopyEffectKind::Clone);
    assert_eq!(cloned.name, "Apex Flyer");
    assert_eq!(cloned.power, 4);

    let mut stack = MutateStack::new(base.clone());
    assert!(stack.push_mutate(top.clone(), true));
    assert_eq!(stack.depth(), 2);
    let merged = stack.effective_copiable_values().expect("merged values");
    assert_eq!(merged.name, "Apex Flyer");
    assert_eq!((merged.power, merged.toughness), (4, 5));
    assert!(merged.keywords.contains("flying"));
    assert!(merged.keywords.contains("trample"));
    assert!(merged.abilities.contains(&"draw_on_hit".to_owned()));
    assert!(merged.abilities.contains(&"ping_on_mutate".to_owned()));

    for i in 0..MAX_MUTATE_STACK_DEPTH + 5 {
        let _ = stack.push_mutate(
            sample_values(&format!("m{i}"), "Mut", 1, 1, &[], &[]),
            false,
        );
    }
    assert_eq!(stack.depth(), MAX_MUTATE_STACK_DEPTH);

    let copied = copy_spell_preserving_targets(&[ObjectId(11), ObjectId(22)], ObjectId(99));
    assert!(matches!(
        copied,
        CopyEffectKind::SpellCopy {
            copy_id: ObjectId(99),
            keep_targets: true,
            ref chosen_targets,
        } if chosen_targets == &[ObjectId(11), ObjectId(22)]
    ));

    // Disguise and Cloak grant Ward {2}; Morph and Manifest do not.
    assert!(!FaceDownKind::Morph.grants_ward_two());
    assert!(!FaceDownKind::Manifest.grants_ward_two());
    assert!(FaceDownKind::Disguise.grants_ward_two());
    assert!(FaceDownKind::Cloak.grants_ward_two());

    let mut disguised = FaceDownState::new(FaceDownKind::Disguise, top, Some("{2}{U}".to_owned()));
    assert!(disguised.has_ward_two());
    assert_eq!(disguised.effective_power_toughness(), (2, 2));
    assert!(disguised.turn_face_up());
    assert!(!disguised.turn_face_up());
    assert!(!disguised.has_ward_two());
    assert_eq!(disguised.effective_power_toughness(), (4, 5));
}

#[test]
fn multiface_split_adventure_room_and_battle_emblem_rules_hold() {
    let mut split = MultiFaceState::new_split("Fire", "Ice");
    assert!(split.select_side(CardSideSelection::Fused));
    assert!(!split.select_side(CardSideSelection::AdventureSpell));

    let mut adv = MultiFaceState::new_adventure("Bonecrusher", "Stomp");
    assert!(adv.select_side(CardSideSelection::AdventureSpell));
    assert!(adv.on_adventure_exile);

    let mut room = MultiFaceState::new_room("Hall", "Study");
    assert!(room.unlock_room(true));
    assert_eq!(room.selected, CardSideSelection::Left);
    assert!(room.unlock_room(false));
    assert_eq!(room.selected, CardSideSelection::BothRoomsUnlocked);

    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    assert_eq!(
        BattleState::new_siege(ObjectId(5), p0, p0, 4),
        Err(BattleError::ProtectorMatchesController {
            controller: p0,
            protector: p0,
        })
    );
    let mut siege = BattleState::new_siege(ObjectId(5), p0, p1, 4).expect("valid siege");
    assert!(siege.change_protector(p2).is_ok());
    assert!(siege.change_protector(p0).is_err());
    let hit1 = siege.apply_damage(2);
    assert!(!hit1.triggered_flip_cast);
    let hit2 = siege.apply_damage(99);
    assert!(hit2.triggered_flip_cast);
    assert!(siege.defeated());
    assert!(siege.back_face_ready_to_cast);

    let mut reg = EmblemRegistry::new();
    let e = EmblemDescriptor::new_command_zone(
        ObjectId(700),
        p0,
        "Star Sovereign",
        "Whenever you draw, deal 1 damage.",
    );
    assert!(e.in_command_zone);
    assert!(reg.push(e));
    assert_eq!(reg.for_controller(p0).len(), 1);
    for i in 1..(MAX_EMBLEMS_PER_REGISTRY + 5) {
        let _ = reg.push(EmblemDescriptor::new_command_zone(
            ObjectId(700 + i as u64),
            p1,
            "S",
            "E",
        ));
    }
    assert_eq!(reg.len(), MAX_EMBLEMS_PER_REGISTRY);
}

#[test]
fn lifo_extra_turn_queue_and_cr718_turn_control_cleanup_hold() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    let mut q = ExtraTurnQueue::new();
    assert!(q.schedule_extra_turn(p0));
    assert!(q.schedule_extra_turn(p2));
    // Strict LIFO order: p2 goes before p0, then normal next p1.
    assert_eq!(q.next_turn_player(p1), p2);
    assert_eq!(q.next_turn_player(p1), p0);
    assert_eq!(q.next_turn_player(p1), p1);

    for _ in 0..(MAX_EXTRA_TURNS + 5) {
        let _ = q.schedule_extra_turn(p0);
    }
    assert_eq!(q.pending_count(), MAX_EXTRA_TURNS);
    q.remove_player(p0);
    assert_eq!(q.pending_count(), 0);

    let mut ctrl = TurnControlStack::new();
    assert_eq!(ctrl.effective_controller(p1), p1);
    assert!(ctrl.push_turn_controller(p1, p0));
    assert!(ctrl.push_turn_controller(p1, p2));
    assert_eq!(ctrl.effective_controller(p1), p2);
    ctrl.end_turn_cleanup(p1);
    assert_eq!(ctrl.effective_controller(p1), p1);

    for _ in 0..(MAX_TURN_CONTROLLERS + 5) {
        let _ = ctrl.push_turn_controller(p1, p0);
    }
    assert_eq!(ctrl.len(), MAX_TURN_CONTROLLERS);
    ctrl.remove_player(p0);
    assert!(ctrl.is_empty());
}
