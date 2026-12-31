//! Wave G178.2 (`Wave W`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Incubate, Offspring & Mutate Exile/Library LTB (CR 701.53, 702.175, 727.3c)
//! 2. Clash, Top-Card Reveal, Exiled Subtype & Hand Ordering (CR 701.23, 401.4, 406)
//! 3. Bello Animation, Control Change, Supertypes & Multi-Instance (CR 613, 205.4, 113.2c)
//! 4. Duel Commander, Random Mode, Rainbow Mana & Hints (CR 903, 700.2, 106.5)

#![forbid(unsafe_code)]

use ef_mtg_rules::g177_ring_counterspell_mutate_freeze::MutateComponentRecord;
use ef_mtg_rules::g178_incubate_offspring_clash_duel::{
    BelloPermanentSpec, ClashChoice, ClashPlayerInput, ControlRecord, IncubateError,
    IncubatorTokenState, OffspringError, RainbowLandState, TopCardVisibility,
    check_exiled_card_subtype, check_top_card_revealed, compute_life_loss_hint,
    count_ability_instances_triggered, duel_commander_config, evaluate_bello_effect, has_supertype,
    is_under_control, resolve_clash_cr701_23, resolve_mutate_god_eternal_tuck,
    resolve_mutate_nightmare_shepherd, resolve_offspring_cast, select_one_random_mode,
    sort_hand_deterministic, suggest_land_count, transfer_control,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::Color;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn stack_pair() -> [MutateComponentRecord; 2] {
    [
        MutateComponentRecord {
            object_id: ObjectId(10),
            is_token: false,
        },
        MutateComponentRecord {
            object_id: ObjectId(11),
            is_token: false,
        },
    ]
}

// ---------------------------------------------------------------------------
// Pillar 1: Incubate, Offspring & Mutate Exile/Library LTB
// ---------------------------------------------------------------------------

fn w01_incubate_starts_untransformed() -> String {
    let inc = IncubatorTokenState::incubate(ObjectId(1), 3);
    assert_eq!(inc.plus_one_counters, 3);
    assert!(!inc.transformed);
    assert!(!inc.is_creature);
    "inc:init_3".to_owned()
}

fn w02_incubate_transform_pays_2_becomes_creature() -> String {
    let mut inc = IncubatorTokenState::incubate(ObjectId(2), 4);
    let pt = inc.transform(2).unwrap();
    assert_eq!(pt, (4, 4));
    assert!(inc.transformed && inc.is_creature);
    "inc:4_4".to_owned()
}

fn w03_incubate_transform_insufficient_mana() -> String {
    let mut inc = IncubatorTokenState::incubate(ObjectId(3), 2);
    assert_eq!(
        inc.transform(1).unwrap_err(),
        IncubateError::InsufficientMana { available: 1 }
    );
    assert!(!inc.transformed);
    "inc:low_mana".to_owned()
}

fn w04_incubate_double_transform_rejected() -> String {
    let mut inc = IncubatorTokenState::incubate(ObjectId(4), 2);
    inc.transform(2).unwrap();
    assert_eq!(
        inc.transform(2).unwrap_err(),
        IncubateError::AlreadyTransformed {
            object_id: ObjectId(4)
        }
    );
    "inc:double_err".to_owned()
}

fn w05_incubate_zero_counters_transforms_0_0() -> String {
    let mut inc = IncubatorTokenState::incubate(ObjectId(5), 0);
    assert_eq!(inc.transform(2).unwrap(), (0, 0));
    "inc:0_0".to_owned()
}

fn w06_offspring_paid_creates_1_1_token() -> String {
    let out = resolve_offspring_cast(2, 2, true, 4).unwrap();
    assert!(out.paid_offspring && out.token_created);
    assert_eq!(out.total_generic_cost, 4);
    assert_eq!(out.token_pt, Some((1, 1)));
    "off:paid".to_owned()
}

fn w07_offspring_unpaid_creates_no_token() -> String {
    let out = resolve_offspring_cast(2, 2, false, 2).unwrap();
    assert!(!out.paid_offspring && !out.token_created);
    assert_eq!(out.total_generic_cost, 2);
    assert!(out.token_pt.is_none());
    "off:unpaid".to_owned()
}

fn w08_offspring_insufficient_mana_rejected() -> String {
    assert_eq!(
        resolve_offspring_cast(2, 2, true, 3).unwrap_err(),
        OffspringError::InsufficientMana {
            required: 4,
            available: 3
        }
    );
    "off:low_mana".to_owned()
}

fn w09_offspring_unpaid_still_checks_base_cost() -> String {
    assert_eq!(
        resolve_offspring_cast(3, 1, false, 2).unwrap_err(),
        OffspringError::InsufficientMana {
            required: 3,
            available: 2
        }
    );
    "off:base_err".to_owned()
}

fn w10_nightmare_shepherd_exiles_and_copies_mutated() -> String {
    let out = resolve_mutate_nightmare_shepherd(&stack_pair(), ObjectId(99));
    assert_eq!(out.exiled_cards, vec![ObjectId(10), ObjectId(11)]);
    assert_eq!(out.token_copies_created, vec![ObjectId(99)]);
    assert_eq!(out.token_pt, (1, 1));
    "shepherd:ok".to_owned()
}

fn w11_nightmare_shepherd_skips_tokens() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(20),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(21),
            is_token: false,
        },
    ];
    let out = resolve_mutate_nightmare_shepherd(&comps, ObjectId(98));
    assert_eq!(out.exiled_cards, vec![ObjectId(21)]);
    assert_eq!(out.token_copies_created, vec![ObjectId(98)]);
    "shepherd:filter_tok".to_owned()
}

fn w12_nightmare_shepherd_all_tokens_no_copy() -> String {
    let comps = [MutateComponentRecord {
        object_id: ObjectId(22),
        is_token: true,
    }];
    let out = resolve_mutate_nightmare_shepherd(&comps, ObjectId(97));
    assert!(out.exiled_cards.is_empty());
    assert!(out.token_copies_created.is_empty());
    "shepherd:none".to_owned()
}

fn w13_god_eternal_tucks_third_from_top() -> String {
    let lib = [ObjectId(1), ObjectId(2), ObjectId(3), ObjectId(4)];
    let after = resolve_mutate_god_eternal_tuck(&stack_pair(), &lib);
    assert_eq!(
        after,
        vec![
            ObjectId(1),
            ObjectId(2),
            ObjectId(10),
            ObjectId(11),
            ObjectId(3),
            ObjectId(4),
        ]
    );
    "god_eternal:3rd".to_owned()
}

fn w14_god_eternal_short_library_tucks_at_bottom() -> String {
    let lib = [ObjectId(1)];
    let after = resolve_mutate_god_eternal_tuck(&stack_pair(), &lib);
    assert_eq!(after, vec![ObjectId(1), ObjectId(10), ObjectId(11)]);
    "god_eternal:bottom".to_owned()
}

fn w15_god_eternal_empty_library_places_cards() -> String {
    let after = resolve_mutate_god_eternal_tuck(&stack_pair(), &[]);
    assert_eq!(after, vec![ObjectId(10), ObjectId(11)]);
    "god_eternal:empty_lib".to_owned()
}

fn w16_god_eternal_filters_out_tokens() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(30),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(31),
            is_token: false,
        },
    ];
    let lib = [ObjectId(1), ObjectId(2), ObjectId(3)];
    let after = resolve_mutate_god_eternal_tuck(&comps, &lib);
    assert_eq!(
        after,
        vec![ObjectId(1), ObjectId(2), ObjectId(31), ObjectId(3)]
    );
    "god_eternal:no_tok".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Clash, Top-Card Reveal, Exiled Subtype & Hand Ordering
// ---------------------------------------------------------------------------

fn w17_clash_higher_mv_wins() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: Some(5),
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[ObjectId(1), ObjectId(2)],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: Some(3),
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[ObjectId(3), ObjectId(4)],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert_eq!(out.winner, Some(PlayerId(1)));
    assert_eq!(out.library_after_a, vec![ObjectId(1), ObjectId(2)]);
    "clash:a_wins".to_owned()
}

fn w18_clash_player_b_wins() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: Some(1),
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[ObjectId(1), ObjectId(2)],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: Some(6),
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[ObjectId(3), ObjectId(4)],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert_eq!(out.winner, Some(PlayerId(2)));
    assert_eq!(out.library_after_a, vec![ObjectId(2), ObjectId(1)]);
    "clash:b_wins".to_owned()
}

fn w19_clash_tie_has_no_winner() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: Some(3),
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[ObjectId(1), ObjectId(2)],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: Some(3),
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[ObjectId(3), ObjectId(4)],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert!(out.winner.is_none());
    assert_eq!(out.library_after_b, vec![ObjectId(4), ObjectId(3)]);
    "clash:tie".to_owned()
}

fn w20_clash_both_empty_libraries_no_winner() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: None,
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: None,
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert!(out.winner.is_none());
    assert!(out.library_after_a.is_empty());
    "clash:both_empty".to_owned()
}

fn w21_clash_one_empty_loses_to_nonzero() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: None,
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: Some(2),
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[ObjectId(9)],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert_eq!(out.winner, Some(PlayerId(2)));
    "clash:one_empty".to_owned()
}

fn w22_clash_single_card_bottom_unchanged() -> String {
    let a = ClashPlayerInput {
        player: PlayerId(1),
        revealed_mv: Some(4),
        choice: ClashChoice::PutOnBottom,
        library_top_first: &[ObjectId(7)],
    };
    let b = ClashPlayerInput {
        player: PlayerId(2),
        revealed_mv: Some(1),
        choice: ClashChoice::KeepOnTop,
        library_top_first: &[ObjectId(8)],
    };
    let out = resolve_clash_cr701_23(&a, &b);
    assert_eq!(out.library_after_a, vec![ObjectId(7)]);
    "clash:single".to_owned()
}

fn w23_top_card_revealed_to_all() -> String {
    assert_eq!(
        check_top_card_revealed(TopCardVisibility::RevealedToAll, 5),
        Some(TopCardVisibility::RevealedToAll)
    );
    "top:revealed".to_owned()
}

fn w24_top_card_hidden() -> String {
    assert_eq!(
        check_top_card_revealed(TopCardVisibility::Hidden, 5),
        Some(TopCardVisibility::Hidden)
    );
    "top:hidden".to_owned()
}

fn w25_top_card_looked_by_controller() -> String {
    assert_eq!(
        check_top_card_revealed(TopCardVisibility::LookedByController, 1),
        Some(TopCardVisibility::LookedByController)
    );
    "top:looked".to_owned()
}

fn w26_top_card_empty_library_none() -> String {
    assert!(check_top_card_revealed(TopCardVisibility::RevealedToAll, 0).is_none());
    "top:empty".to_owned()
}

fn w27_exiled_subtype_matches_case_insensitive() -> String {
    assert!(check_exiled_card_subtype(&["Arcane", "Lesson"], "arcane"));
    assert!(check_exiled_card_subtype(&["Elf", "Warrior"], "WARRIOR"));
    "exile_sub:match".to_owned()
}

fn w28_exiled_subtype_mismatch_false() -> String {
    assert!(!check_exiled_card_subtype(&["Goblin"], "Elf"));
    "exile_sub:miss".to_owned()
}

fn w29_exiled_subtype_empty_false() -> String {
    assert!(!check_exiled_card_subtype(&[], "Dragon"));
    "exile_sub:empty".to_owned()
}

fn w30_sort_hand_deterministic_order() -> String {
    let sorted = sort_hand_deterministic(&["Sol Ring", "Arcane Signet", "Island"]);
    assert_eq!(sorted, vec!["Arcane Signet", "Island", "Sol Ring"]);
    "hand:sorted".to_owned()
}

fn w31_sort_hand_handles_duplicates() -> String {
    let sorted = sort_hand_deterministic(&["Plains", "Forest", "Plains"]);
    assert_eq!(sorted, vec!["Forest", "Plains", "Plains"]);
    "hand:dups".to_owned()
}

fn w32_sort_hand_empty() -> String {
    assert!(sort_hand_deterministic(&[]).is_empty());
    "hand:empty".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Bello Animation, Control Change, Supertypes & Multi-Instance
// ---------------------------------------------------------------------------

fn w33_bello_animates_artifact_mv4_on_own_turn() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(1),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: false,
        mana_value: 4,
        is_controllers_turn: true,
    });
    assert!(out.is_animated && out.has_indestructible_and_haste && out.draws_on_combat_damage);
    assert_eq!((out.power, out.toughness), (4, 4));
    assert_eq!(out.added_subtype, Some("Elemental"));
    "bello:active".to_owned()
}

fn w34_bello_inactive_on_opponent_turn() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(2),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: false,
        mana_value: 5,
        is_controllers_turn: false,
    });
    assert!(!out.is_animated);
    "bello:opp_turn".to_owned()
}

fn w35_bello_ignores_mv3_permanent() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(3),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: false,
        mana_value: 3,
        is_controllers_turn: true,
    });
    assert!(!out.is_animated);
    "bello:mv3".to_owned()
}

fn w36_bello_ignores_equipment_or_aura() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(4),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: true,
        mana_value: 6,
        is_controllers_turn: true,
    });
    assert!(!out.is_animated);
    "bello:equip_aura".to_owned()
}

fn w37_bello_ignores_creature_or_land() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(5),
        is_artifact_or_enchantment: false,
        is_equipment_or_aura: false,
        mana_value: 7,
        is_controllers_turn: true,
    });
    assert!(!out.is_animated);
    "bello:not_ae".to_owned()
}

fn w38_bello_high_mv_enchantment_animates() -> String {
    let out = evaluate_bello_effect(BelloPermanentSpec {
        object_id: ObjectId(6),
        is_artifact_or_enchantment: true,
        is_equipment_or_aura: false,
        mana_value: 8,
        is_controllers_turn: true,
    });
    assert!(out.is_animated);
    "bello:mv8".to_owned()
}

fn w39_control_starts_with_owner() -> String {
    let rec = ControlRecord {
        object_id: ObjectId(10),
        owner: PlayerId(1),
        controller: PlayerId(1),
    };
    assert!(is_under_control(rec, PlayerId(1)));
    assert!(!is_under_control(rec, PlayerId(2)));
    "ctrl:owner".to_owned()
}

fn w40_transfer_control_preserves_owner() -> String {
    let mut rec = ControlRecord {
        object_id: ObjectId(11),
        owner: PlayerId(1),
        controller: PlayerId(1),
    };
    transfer_control(&mut rec, PlayerId(3));
    assert_eq!(rec.owner, PlayerId(1));
    assert!(is_under_control(rec, PlayerId(3)));
    "ctrl:transferred".to_owned()
}

fn w41_supertype_legendary_matches() -> String {
    assert!(has_supertype(&["Legendary", "Snow"], "legendary"));
    "super:legendary".to_owned()
}

fn w42_supertype_basic_matches() -> String {
    assert!(has_supertype(&["Basic", "Snow"], "Basic"));
    "super:basic".to_owned()
}

fn w43_supertype_missing_false() -> String {
    assert!(!has_supertype(&["Snow"], "Legendary"));
    "super:miss".to_owned()
}

fn w44_supertype_empty_false() -> String {
    assert!(!has_supertype(&[], "World"));
    "super:empty".to_owned()
}

fn w45_multi_instance_triggers_cumulatively() -> String {
    assert_eq!(count_ability_instances_triggered(3, 2), 6);
    "multi:3x2".to_owned()
}

fn w46_multi_instance_zero_events() -> String {
    assert_eq!(count_ability_instances_triggered(4, 0), 0);
    "multi:zero_ev".to_owned()
}

fn w47_multi_instance_zero_instances() -> String {
    assert_eq!(count_ability_instances_triggered(0, 5), 0);
    "multi:zero_inst".to_owned()
}

fn w48_multi_instance_saturates_overflow() -> String {
    assert_eq!(count_ability_instances_triggered(u32::MAX, 2), u32::MAX);
    "multi:sat".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Duel Commander, Random Mode, Rainbow Mana & Hints
// ---------------------------------------------------------------------------

fn w49_duel_commander_20_life() -> String {
    let cfg = duel_commander_config();
    assert_eq!(cfg.starting_life, 20);
    assert_eq!(cfg.commander_damage_lethal, 21);
    assert_eq!(cfg.deck_size, 100);
    assert!(cfg.free_first_mulligan);
    "duel:cfg".to_owned()
}

fn w50_random_mode_deterministic_for_seed() -> String {
    let m1 = select_one_random_mode(3, 42).unwrap();
    let m2 = select_one_random_mode(3, 42).unwrap();
    assert_eq!(m1, m2);
    assert!(m1 < 3);
    format!("rmode:{m1}")
}

fn w51_random_mode_empty_returns_none() -> String {
    assert!(select_one_random_mode(0, 99).is_none());
    "rmode:none".to_owned()
}

fn w52_random_mode_single_always_zero() -> String {
    assert_eq!(select_one_random_mode(1, 12345), Some(0));
    "rmode:single".to_owned()
}

fn w53_rainbow_land_with_aura_produces_any_color() -> String {
    let land = RainbowLandState {
        base_colors: vec![Color::Green],
        aura_any_color: true,
    };
    for c in [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ] {
        assert!(land.can_produce_color(c));
    }
    "rainbow:aura".to_owned()
}

fn w54_rainbow_land_without_aura_limited_to_base() -> String {
    let land = RainbowLandState {
        base_colors: vec![Color::Green],
        aura_any_color: false,
    };
    assert!(land.can_produce_color(Color::Green));
    assert!(!land.can_produce_color(Color::Blue));
    "rainbow:base".to_owned()
}

fn w55_rainbow_land_empty_no_aura_produces_nothing() -> String {
    let land = RainbowLandState {
        base_colors: Vec::new(),
        aura_any_color: false,
    };
    assert!(!land.can_produce_color(Color::Red));
    "rainbow:none".to_owned()
}

fn w56_rainbow_land_all_five_base_colors() -> String {
    let land = RainbowLandState {
        base_colors: vec![
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ],
        aura_any_color: false,
    };
    assert!(land.can_produce_color(Color::Black));
    "rainbow:5c".to_owned()
}

fn w57_life_loss_hint_sums_events() -> String {
    let h = compute_life_loss_hint(&[2, 3, 1], 5);
    assert_eq!(h.total_lost_this_turn, 6);
    assert!(h.meets_threshold);
    "loss:6".to_owned()
}

fn w58_life_loss_hint_below_threshold() -> String {
    let h = compute_life_loss_hint(&[1, 2], 4);
    assert_eq!(h.total_lost_this_turn, 3);
    assert!(!h.meets_threshold);
    "loss:3".to_owned()
}

fn w59_life_loss_hint_exact_threshold() -> String {
    let h = compute_life_loss_hint(&[4], 4);
    assert!(h.meets_threshold);
    "loss:exact".to_owned()
}

fn w60_life_loss_hint_empty_zero() -> String {
    let h = compute_life_loss_hint(&[], 1);
    assert_eq!(h.total_lost_this_turn, 0);
    assert!(!h.meets_threshold);
    "loss:zero".to_owned()
}

fn w61_suggest_lands_60_low_curve() -> String {
    let n = suggest_land_count(20, 60);
    assert_eq!(n, 21);
    format!("lands:{n}")
}

fn w62_suggest_lands_100_mid_curve() -> String {
    let n = suggest_land_count(35, 100);
    assert_eq!(n, 38);
    format!("lands:{n}")
}

fn w63_suggest_lands_high_curve_clamped() -> String {
    let n = suggest_land_count(99, 100);
    assert_eq!(n, 45);
    format!("lands:{n}")
}

fn w64_suggest_lands_zero_deck_size() -> String {
    assert_eq!(suggest_land_count(30, 0), 0);
    "lands:0".to_owned()
}

#[test]
fn wave_w_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "w01_incubate_starts_untransformed",
            w01_incubate_starts_untransformed,
        ),
        (
            "w02_incubate_transform_pays_2_becomes_creature",
            w02_incubate_transform_pays_2_becomes_creature,
        ),
        (
            "w03_incubate_transform_insufficient_mana",
            w03_incubate_transform_insufficient_mana,
        ),
        (
            "w04_incubate_double_transform_rejected",
            w04_incubate_double_transform_rejected,
        ),
        (
            "w05_incubate_zero_counters_transforms_0_0",
            w05_incubate_zero_counters_transforms_0_0,
        ),
        (
            "w06_offspring_paid_creates_1_1_token",
            w06_offspring_paid_creates_1_1_token,
        ),
        (
            "w07_offspring_unpaid_creates_no_token",
            w07_offspring_unpaid_creates_no_token,
        ),
        (
            "w08_offspring_insufficient_mana_rejected",
            w08_offspring_insufficient_mana_rejected,
        ),
        (
            "w09_offspring_unpaid_still_checks_base_cost",
            w09_offspring_unpaid_still_checks_base_cost,
        ),
        (
            "w10_nightmare_shepherd_exiles_and_copies_mutated",
            w10_nightmare_shepherd_exiles_and_copies_mutated,
        ),
        (
            "w11_nightmare_shepherd_skips_tokens",
            w11_nightmare_shepherd_skips_tokens,
        ),
        (
            "w12_nightmare_shepherd_all_tokens_no_copy",
            w12_nightmare_shepherd_all_tokens_no_copy,
        ),
        (
            "w13_god_eternal_tucks_third_from_top",
            w13_god_eternal_tucks_third_from_top,
        ),
        (
            "w14_god_eternal_short_library_tucks_at_bottom",
            w14_god_eternal_short_library_tucks_at_bottom,
        ),
        (
            "w15_god_eternal_empty_library_places_cards",
            w15_god_eternal_empty_library_places_cards,
        ),
        (
            "w16_god_eternal_filters_out_tokens",
            w16_god_eternal_filters_out_tokens,
        ),
        ("w17_clash_higher_mv_wins", w17_clash_higher_mv_wins),
        ("w18_clash_player_b_wins", w18_clash_player_b_wins),
        ("w19_clash_tie_has_no_winner", w19_clash_tie_has_no_winner),
        (
            "w20_clash_both_empty_libraries_no_winner",
            w20_clash_both_empty_libraries_no_winner,
        ),
        (
            "w21_clash_one_empty_loses_to_nonzero",
            w21_clash_one_empty_loses_to_nonzero,
        ),
        (
            "w22_clash_single_card_bottom_unchanged",
            w22_clash_single_card_bottom_unchanged,
        ),
        ("w23_top_card_revealed_to_all", w23_top_card_revealed_to_all),
        ("w24_top_card_hidden", w24_top_card_hidden),
        (
            "w25_top_card_looked_by_controller",
            w25_top_card_looked_by_controller,
        ),
        (
            "w26_top_card_empty_library_none",
            w26_top_card_empty_library_none,
        ),
        (
            "w27_exiled_subtype_matches_case_insensitive",
            w27_exiled_subtype_matches_case_insensitive,
        ),
        (
            "w28_exiled_subtype_mismatch_false",
            w28_exiled_subtype_mismatch_false,
        ),
        (
            "w29_exiled_subtype_empty_false",
            w29_exiled_subtype_empty_false,
        ),
        (
            "w30_sort_hand_deterministic_order",
            w30_sort_hand_deterministic_order,
        ),
        (
            "w31_sort_hand_handles_duplicates",
            w31_sort_hand_handles_duplicates,
        ),
        ("w32_sort_hand_empty", w32_sort_hand_empty),
        (
            "w33_bello_animates_artifact_mv4_on_own_turn",
            w33_bello_animates_artifact_mv4_on_own_turn,
        ),
        (
            "w34_bello_inactive_on_opponent_turn",
            w34_bello_inactive_on_opponent_turn,
        ),
        (
            "w35_bello_ignores_mv3_permanent",
            w35_bello_ignores_mv3_permanent,
        ),
        (
            "w36_bello_ignores_equipment_or_aura",
            w36_bello_ignores_equipment_or_aura,
        ),
        (
            "w37_bello_ignores_creature_or_land",
            w37_bello_ignores_creature_or_land,
        ),
        (
            "w38_bello_high_mv_enchantment_animates",
            w38_bello_high_mv_enchantment_animates,
        ),
        (
            "w39_control_starts_with_owner",
            w39_control_starts_with_owner,
        ),
        (
            "w40_transfer_control_preserves_owner",
            w40_transfer_control_preserves_owner,
        ),
        (
            "w41_supertype_legendary_matches",
            w41_supertype_legendary_matches,
        ),
        ("w42_supertype_basic_matches", w42_supertype_basic_matches),
        ("w43_supertype_missing_false", w43_supertype_missing_false),
        ("w44_supertype_empty_false", w44_supertype_empty_false),
        (
            "w45_multi_instance_triggers_cumulatively",
            w45_multi_instance_triggers_cumulatively,
        ),
        (
            "w46_multi_instance_zero_events",
            w46_multi_instance_zero_events,
        ),
        (
            "w47_multi_instance_zero_instances",
            w47_multi_instance_zero_instances,
        ),
        (
            "w48_multi_instance_saturates_overflow",
            w48_multi_instance_saturates_overflow,
        ),
        ("w49_duel_commander_20_life", w49_duel_commander_20_life),
        (
            "w50_random_mode_deterministic_for_seed",
            w50_random_mode_deterministic_for_seed,
        ),
        (
            "w51_random_mode_empty_returns_none",
            w51_random_mode_empty_returns_none,
        ),
        (
            "w52_random_mode_single_always_zero",
            w52_random_mode_single_always_zero,
        ),
        (
            "w53_rainbow_land_with_aura_produces_any_color",
            w53_rainbow_land_with_aura_produces_any_color,
        ),
        (
            "w54_rainbow_land_without_aura_limited_to_base",
            w54_rainbow_land_without_aura_limited_to_base,
        ),
        (
            "w55_rainbow_land_empty_no_aura_produces_nothing",
            w55_rainbow_land_empty_no_aura_produces_nothing,
        ),
        (
            "w56_rainbow_land_all_five_base_colors",
            w56_rainbow_land_all_five_base_colors,
        ),
        (
            "w57_life_loss_hint_sums_events",
            w57_life_loss_hint_sums_events,
        ),
        (
            "w58_life_loss_hint_below_threshold",
            w58_life_loss_hint_below_threshold,
        ),
        (
            "w59_life_loss_hint_exact_threshold",
            w59_life_loss_hint_exact_threshold,
        ),
        (
            "w60_life_loss_hint_empty_zero",
            w60_life_loss_hint_empty_zero,
        ),
        (
            "w61_suggest_lands_60_low_curve",
            w61_suggest_lands_60_low_curve,
        ),
        (
            "w62_suggest_lands_100_mid_curve",
            w62_suggest_lands_100_mid_curve,
        ),
        (
            "w63_suggest_lands_high_curve_clamped",
            w63_suggest_lands_high_curve_clamped,
        ),
        (
            "w64_suggest_lands_zero_deck_size",
            w64_suggest_lands_zero_deck_size,
        ),
    ];

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut passed = 0_usize;
    for (name, func) in scenarios {
        let out = func();
        mix(name.as_bytes());
        mix(b"=");
        mix(out.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!("G178_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}
