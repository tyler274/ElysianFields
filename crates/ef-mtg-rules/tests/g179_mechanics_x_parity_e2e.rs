//! Wave G179.2 (`Wave X`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Target Definition Marks, Illegal Targets & Auto-Selection (CR 115, 601.2c)
//! 2. Choice Lists, Options, Aliases & Visible Name Predicates (CR 115.6, 201.3, 708.2a)
//! 3. Deck Preparation, Card-Count Validation & Unconstrained Bounds (CR 100.2, 107.1)
//! 4. Step Checks, Delayed Dies-Return, Token Batches & Source Identity (CR 500, 603.7, 111.10)

#![forbid(unsafe_code)]

use ef_mtg_rules::g179_aliases_targets_decks_triggers::{
    ChoiceAliasMap, DeckPrepError, DelayedDiesReturn, DelayedDiesReturnQueue,
    SourceIdentityVerdict, StepCheckpoint, TargetDefinitionMark, TargetValidationVerdict,
    TokenBatchError, TokenBatchKind, UnconstrainedBounds, UnconstrainedParseError,
    activate_token_batch, auto_select_targets, filter_remaining_choices, find_card_in_deck,
    parse_unconstrained_value, prepare_and_validate_deck, remove_current_targets,
    validate_target_definition_marks, verify_ability_source_identity, verify_step_checkpoints,
    visible_name_matches_predicate,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn mark(min: usize, max: usize, allow_duplicates: bool) -> TargetDefinitionMark {
    TargetDefinitionMark {
        min_targets: min,
        max_targets: max,
        allow_duplicates,
    }
}

fn bounds() -> UnconstrainedBounds {
    UnconstrainedBounds {
        min: 0,
        max: 100,
        default_value: 7,
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Target Definition Marks, Illegal Targets & Auto-Selection
// ---------------------------------------------------------------------------

fn x01_single_legal_target_valid() -> String {
    let v = validate_target_definition_marks(mark(1, 1, false), &[(ObjectId(1), true)]);
    assert_eq!(v, TargetValidationVerdict::Valid(vec![ObjectId(1)]));
    "tgt:single_ok".to_owned()
}

fn x02_multi_legal_targets_valid() -> String {
    let v = validate_target_definition_marks(
        mark(1, 3, false),
        &[(ObjectId(1), true), (ObjectId(2), true)],
    );
    assert_eq!(
        v,
        TargetValidationVerdict::Valid(vec![ObjectId(1), ObjectId(2)])
    );
    "tgt:multi_ok".to_owned()
}

fn x03_too_few_targets_rejected() -> String {
    let v = validate_target_definition_marks(mark(2, 3, false), &[(ObjectId(1), true)]);
    assert_eq!(
        v,
        TargetValidationVerdict::InvalidCount {
            min: 2,
            max: 3,
            chosen: 1
        }
    );
    "tgt:too_few".to_owned()
}

fn x04_too_many_targets_rejected() -> String {
    let v = validate_target_definition_marks(
        mark(1, 1, false),
        &[(ObjectId(1), true), (ObjectId(2), true)],
    );
    assert_eq!(
        v,
        TargetValidationVerdict::InvalidCount {
            min: 1,
            max: 1,
            chosen: 2
        }
    );
    "tgt:too_many".to_owned()
}

fn x05_illegal_target_rejected() -> String {
    let v = validate_target_definition_marks(mark(1, 2, false), &[(ObjectId(9), false)]);
    assert_eq!(v, TargetValidationVerdict::IllegalTarget(ObjectId(9)));
    "tgt:illegal".to_owned()
}

fn x06_duplicate_target_disallowed() -> String {
    let v = validate_target_definition_marks(
        mark(1, 2, false),
        &[(ObjectId(5), true), (ObjectId(5), true)],
    );
    assert_eq!(v, TargetValidationVerdict::DuplicateDisallowed(ObjectId(5)));
    "tgt:dup_err".to_owned()
}

fn x07_duplicate_target_allowed() -> String {
    let v = validate_target_definition_marks(
        mark(1, 2, true),
        &[(ObjectId(5), true), (ObjectId(5), true)],
    );
    assert_eq!(
        v,
        TargetValidationVerdict::Valid(vec![ObjectId(5), ObjectId(5)])
    );
    "tgt:dup_ok".to_owned()
}

fn x08_zero_targets_allowed_when_min_zero() -> String {
    let v = validate_target_definition_marks(mark(0, 2, false), &[]);
    assert_eq!(v, TargetValidationVerdict::Valid(Vec::new()));
    "tgt:zero_ok".to_owned()
}

fn x09_remove_current_targets_filters_matches() -> String {
    let rem = remove_current_targets(
        &[ObjectId(1), ObjectId(2), ObjectId(3), ObjectId(4)],
        &[ObjectId(2), ObjectId(4)],
    );
    assert_eq!(rem, vec![ObjectId(1), ObjectId(3)]);
    "tgt:rem_current".to_owned()
}

fn x10_remove_current_targets_empty_exclusion() -> String {
    let rem = remove_current_targets(&[ObjectId(1), ObjectId(2)], &[]);
    assert_eq!(rem, vec![ObjectId(1), ObjectId(2)]);
    "tgt:rem_none".to_owned()
}

fn x11_remove_current_targets_removes_all() -> String {
    let rem = remove_current_targets(&[ObjectId(1)], &[ObjectId(1), ObjectId(2)]);
    assert!(rem.is_empty());
    "tgt:rem_all".to_owned()
}

fn x12_auto_select_exact_single() -> String {
    let res = auto_select_targets(mark(1, 1, false), &[ObjectId(7)]);
    assert_eq!(res, Some(vec![ObjectId(7)]));
    "auto:single".to_owned()
}

fn x13_auto_select_exact_two() -> String {
    let res = auto_select_targets(mark(2, 2, false), &[ObjectId(3), ObjectId(4)]);
    assert_eq!(res, Some(vec![ObjectId(3), ObjectId(4)]));
    "auto:two".to_owned()
}

fn x14_auto_select_ambiguous_returns_none() -> String {
    let res = auto_select_targets(mark(1, 1, false), &[ObjectId(3), ObjectId(4)]);
    assert!(res.is_none());
    "auto:ambig".to_owned()
}

fn x15_auto_select_zero_min_empty_pool() -> String {
    let res = auto_select_targets(mark(0, 1, false), &[]);
    assert_eq!(res, Some(Vec::new()));
    "auto:zero_empty".to_owned()
}

fn x16_auto_select_insufficient_pool_returns_none() -> String {
    let res = auto_select_targets(mark(2, 2, false), &[ObjectId(1)]);
    assert!(res.is_none());
    "auto:short".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Choice Lists, Options, Aliases & Visible Name Predicates
// ---------------------------------------------------------------------------

fn x17_alias_bind_and_resolve() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("bear.1", ObjectId(10), ZoneKind::Battlefield);
    assert_eq!(
        m.resolve_alias("bear.1"),
        Some((ObjectId(10), ZoneKind::Battlefield))
    );
    "alias:ok".to_owned()
}

fn x18_alias_unbound_returns_none() -> String {
    let m = ChoiceAliasMap::new();
    assert!(m.resolve_alias("missing.1").is_none());
    "alias:missing".to_owned()
}

fn x19_alias_zone_match_true() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("bolt.1", ObjectId(20), ZoneKind::Graveyard);
    assert!(m.check_alias_zone("bolt.1", ZoneKind::Graveyard));
    "alias:zone_ok".to_owned()
}

fn x20_alias_zone_mismatch_false() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("bolt.1", ObjectId(20), ZoneKind::Graveyard);
    assert!(!m.check_alias_zone("bolt.1", ZoneKind::Hand));
    "alias:zone_miss".to_owned()
}

fn x21_alias_overwrite_updates_zone() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("card.1", ObjectId(30), ZoneKind::Hand);
    m.bind_alias("card.1", ObjectId(31), ZoneKind::Exile);
    assert_eq!(
        m.resolve_alias("card.1"),
        Some((ObjectId(31), ZoneKind::Exile))
    );
    "alias:updated".to_owned()
}

fn x22_alias_list_resolves_all() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("a", ObjectId(1), ZoneKind::Battlefield);
    m.bind_alias("b", ObjectId(2), ZoneKind::Battlefield);
    assert_eq!(
        m.resolve_alias_list(&["a", "b"]),
        Some(vec![ObjectId(1), ObjectId(2)])
    );
    "alias:list_ok".to_owned()
}

fn x23_alias_list_fails_if_any_missing() -> String {
    let mut m = ChoiceAliasMap::new();
    m.bind_alias("a", ObjectId(1), ZoneKind::Battlefield);
    assert!(m.resolve_alias_list(&["a", "missing"]).is_none());
    "alias:list_fail".to_owned()
}

fn x24_alias_list_empty_returns_empty_vec() -> String {
    let m = ChoiceAliasMap::new();
    assert_eq!(m.resolve_alias_list(&[]), Some(Vec::new()));
    "alias:list_empty".to_owned()
}

fn x25_filter_remaining_choices_excludes_chosen() -> String {
    let rem = filter_remaining_choices(&["red", "blue", "green"], &["blue"]);
    assert_eq!(rem, vec!["red", "green"]);
    "choice:filtered".to_owned()
}

fn x26_filter_remaining_choices_all_excluded() -> String {
    let rem = filter_remaining_choices(&["a", "b"], &["a", "b"]);
    assert!(rem.is_empty());
    "choice:empty".to_owned()
}

fn x27_filter_remaining_choices_none_excluded() -> String {
    let rem = filter_remaining_choices(&["a", "b"], &[]);
    assert_eq!(rem, vec!["a", "b"]);
    "choice:all".to_owned()
}

fn x28_visible_name_exact_match() -> String {
    assert!(visible_name_matches_predicate(
        Some("Lightning Bolt"),
        false,
        "Lightning Bolt"
    ));
    "name:exact".to_owned()
}

fn x29_visible_name_case_insensitive() -> String {
    assert!(visible_name_matches_predicate(
        Some("Sol Ring"),
        false,
        "sol ring"
    ));
    "name:icase".to_owned()
}

fn x30_visible_name_mismatch_false() -> String {
    assert!(!visible_name_matches_predicate(
        Some("Island"),
        false,
        "Mountain"
    ));
    "name:miss".to_owned()
}

fn x31_visible_name_face_down_always_false() -> String {
    assert!(!visible_name_matches_predicate(
        Some("Lightning Bolt"),
        true,
        "Lightning Bolt"
    ));
    "name:facedown".to_owned()
}

fn x32_visible_name_none_always_false() -> String {
    assert!(!visible_name_matches_predicate(None, false, "Island"));
    "name:none".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Deck Preparation, Card Counts & Unconstrained Bounds
// ---------------------------------------------------------------------------

fn x33_deck_valid_with_basics_exempt() -> String {
    let deck = ["Island", "Island", "Island", "Island", "Island", "Bolt"];
    let sum = prepare_and_validate_deck(&deck, 6, 4, &["Island"]).unwrap();
    assert!(sum.valid_size);
    assert_eq!(sum.total_cards, 6);
    assert_eq!(sum.unique_cards, 2);
    "deck:valid".to_owned()
}

fn x34_deck_invalid_size_rejected() -> String {
    let deck = ["Island", "Bolt"];
    assert_eq!(
        prepare_and_validate_deck(&deck, 4, 4, &["Island"]).unwrap_err(),
        DeckPrepError::InvalidDeckSize {
            required: 4,
            actual: 2
        }
    );
    "deck:bad_size".to_owned()
}

fn x35_deck_too_many_nonbasic_copies_rejected() -> String {
    let deck = ["Bolt", "Bolt", "Bolt", "Bolt", "Bolt"];
    assert_eq!(
        prepare_and_validate_deck(&deck, 5, 4, &["Island"]).unwrap_err(),
        DeckPrepError::TooManyCopies {
            name: "bolt".to_owned(),
            copies: 5,
            limit: 4
        }
    );
    "deck:too_many".to_owned()
}

fn x36_deck_singleton_limit_one() -> String {
    let deck = ["Sol Ring", "Arcane Signet", "Command Tower"];
    let sum = prepare_and_validate_deck(&deck, 3, 1, &[]).unwrap();
    assert_eq!(sum.max_copies_found, 1);
    "deck:singleton".to_owned()
}

fn x37_deck_case_insensitive_copy_counting() -> String {
    let deck = ["Bolt", "bolt"];
    assert_eq!(
        prepare_and_validate_deck(&deck, 2, 1, &[]).unwrap_err(),
        DeckPrepError::TooManyCopies {
            name: "bolt".to_owned(),
            copies: 2,
            limit: 1
        }
    );
    "deck:icase_dup".to_owned()
}

fn x38_find_card_present() -> String {
    assert!(find_card_in_deck(&["Island", "Sol Ring"], "sol ring"));
    "find:yes".to_owned()
}

fn x39_find_card_absent() -> String {
    assert!(!find_card_in_deck(&["Island", "Sol Ring"], "Mana Crypt"));
    "find:no".to_owned()
}

fn x40_find_card_empty_deck() -> String {
    assert!(!find_card_in_deck(&[], "Island"));
    "find:empty".to_owned()
}

fn x41_unconstrained_empty_uses_default() -> String {
    assert_eq!(parse_unconstrained_value("", bounds()).unwrap(), 7);
    "unc:empty_def".to_owned()
}

fn x42_unconstrained_keyword_default() -> String {
    assert_eq!(parse_unconstrained_value("DEFAULT", bounds()).unwrap(), 7);
    "unc:kw_def".to_owned()
}

fn x43_unconstrained_keyword_max() -> String {
    assert_eq!(parse_unconstrained_value("max", bounds()).unwrap(), 100);
    "unc:kw_max".to_owned()
}

fn x44_unconstrained_star_uses_max() -> String {
    assert_eq!(parse_unconstrained_value("*", bounds()).unwrap(), 100);
    "unc:star_max".to_owned()
}

fn x45_unconstrained_valid_integer() -> String {
    assert_eq!(parse_unconstrained_value("42", bounds()).unwrap(), 42);
    "unc:42".to_owned()
}

fn x46_unconstrained_below_min_rejected() -> String {
    assert_eq!(
        parse_unconstrained_value("-1", bounds()).unwrap_err(),
        UnconstrainedParseError::OutOfBounds {
            value: -1,
            min: 0,
            max: 100
        }
    );
    "unc:low".to_owned()
}

fn x47_unconstrained_above_max_rejected() -> String {
    assert_eq!(
        parse_unconstrained_value("101", bounds()).unwrap_err(),
        UnconstrainedParseError::OutOfBounds {
            value: 101,
            min: 0,
            max: 100
        }
    );
    "unc:high".to_owned()
}

fn x48_unconstrained_bad_syntax_rejected() -> String {
    assert_eq!(
        parse_unconstrained_value("abc", bounds()).unwrap_err(),
        UnconstrainedParseError::InvalidSyntax
    );
    "unc:syntax".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Step Checks, Delayed Dies-Return, Token Batches & Source ID
// ---------------------------------------------------------------------------

fn x49_step_checkpoints_match() -> String {
    let expected = [StepCheckpoint {
        turn: 1,
        step_tag: "precombat_main".to_owned(),
        life_a: 20,
        life_b: 20,
    }];
    assert!(verify_step_checkpoints(&expected, &expected));
    "step:match".to_owned()
}

fn x50_step_checkpoints_mismatch() -> String {
    let exp = [StepCheckpoint {
        turn: 1,
        step_tag: "end_turn".to_owned(),
        life_a: 20,
        life_b: 17,
    }];
    let act = [StepCheckpoint {
        turn: 1,
        step_tag: "end_turn".to_owned(),
        life_a: 20,
        life_b: 20,
    }];
    assert!(!verify_step_checkpoints(&exp, &act));
    "step:mismatch".to_owned()
}

fn x51_step_checkpoints_empty_match() -> String {
    assert!(verify_step_checkpoints(&[], &[]));
    "step:empty".to_owned()
}

fn x52_source_identity_accepted() -> String {
    assert_eq!(
        verify_ability_source_identity(ObjectId(5), ObjectId(5), &[]),
        SourceIdentityVerdict::Accepted
    );
    "src:ok".to_owned()
}

fn x53_source_identity_mismatch() -> String {
    assert_eq!(
        verify_ability_source_identity(ObjectId(5), ObjectId(6), &[]),
        SourceIdentityVerdict::Mismatch
    );
    "src:mismatch".to_owned()
}

fn x54_source_identity_canceled() -> String {
    assert_eq!(
        verify_ability_source_identity(ObjectId(5), ObjectId(5), &[ObjectId(5)]),
        SourceIdentityVerdict::Canceled
    );
    "src:canceled".to_owned()
}

fn x55_delayed_dies_return_resolves_on_matching_step() -> String {
    let mut q = DelayedDiesReturnQueue::new();
    q.schedule(DelayedDiesReturn {
        object_id: ObjectId(40),
        owner: PlayerId(1),
        trigger_step: "upkeep".to_owned(),
        life_loss: 1,
    });
    assert_eq!(q.pending_len(), 1);
    let res = q.resolve_for_step("upkeep");
    assert_eq!(res, vec![(ObjectId(40), PlayerId(1), 1)]);
    assert_eq!(q.pending_len(), 0);
    "delay:upkeep".to_owned()
}

fn x56_delayed_dies_return_waits_for_correct_step() -> String {
    let mut q = DelayedDiesReturnQueue::new();
    q.schedule(DelayedDiesReturn {
        object_id: ObjectId(41),
        owner: PlayerId(2),
        trigger_step: "upkeep".to_owned(),
        life_loss: 1,
    });
    assert!(q.resolve_for_step("end_turn").is_empty());
    assert_eq!(q.pending_len(), 1);
    "delay:wait".to_owned()
}

fn x57_delayed_dies_return_multiple_same_step() -> String {
    let mut q = DelayedDiesReturnQueue::new();
    q.schedule(DelayedDiesReturn {
        object_id: ObjectId(42),
        owner: PlayerId(1),
        trigger_step: "upkeep".to_owned(),
        life_loss: 1,
    });
    q.schedule(DelayedDiesReturn {
        object_id: ObjectId(43),
        owner: PlayerId(1),
        trigger_step: "upkeep".to_owned(),
        life_loss: 1,
    });
    assert_eq!(q.resolve_for_step("upkeep").len(), 2);
    "delay:multi".to_owned()
}

fn x58_delayed_dies_return_empty_noop() -> String {
    let mut q = DelayedDiesReturnQueue::new();
    assert!(q.resolve_for_step("upkeep").is_empty());
    "delay:empty".to_owned()
}

fn x59_memorial_to_glory_creates_two_soldiers() -> String {
    let out = activate_token_batch(TokenBatchKind::MemorialToGlory, 4).unwrap();
    assert_eq!(out.count, 2);
    assert_eq!(out.token_pt, (1, 1));
    assert_eq!(out.token_tag, "white_soldier");
    "tok:memorial".to_owned()
}

fn x60_memorial_to_glory_insufficient_mana() -> String {
    assert_eq!(
        activate_token_batch(TokenBatchKind::MemorialToGlory, 3).unwrap_err(),
        TokenBatchError::InsufficientMana {
            required: 4,
            available: 3
        }
    );
    "tok:memorial_err".to_owned()
}

fn x61_the_hive_creates_flying_wasp() -> String {
    let out = activate_token_batch(TokenBatchKind::TheHive, 5).unwrap();
    assert_eq!(out.count, 1);
    assert_eq!(out.token_tag, "flying_wasp");
    "tok:hive".to_owned()
}

fn x62_the_hive_insufficient_mana() -> String {
    assert_eq!(
        activate_token_batch(TokenBatchKind::TheHive, 4).unwrap_err(),
        TokenBatchError::InsufficientMana {
            required: 5,
            available: 4
        }
    );
    "tok:hive_err".to_owned()
}

fn x63_sacred_cat_embalm_creates_lifelink_cat() -> String {
    let out = activate_token_batch(TokenBatchKind::SacredCatEmbalm, 1).unwrap();
    assert_eq!(out.count, 1);
    assert_eq!(out.token_tag, "lifelink_zombie_cat");
    "tok:sacred_cat".to_owned()
}

fn x64_sacred_cat_embalm_insufficient_mana() -> String {
    assert_eq!(
        activate_token_batch(TokenBatchKind::SacredCatEmbalm, 0).unwrap_err(),
        TokenBatchError::InsufficientMana {
            required: 1,
            available: 0
        }
    );
    "tok:sacred_cat_err".to_owned()
}

#[test]
fn wave_x_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "x01_single_legal_target_valid",
            x01_single_legal_target_valid,
        ),
        (
            "x02_multi_legal_targets_valid",
            x02_multi_legal_targets_valid,
        ),
        ("x03_too_few_targets_rejected", x03_too_few_targets_rejected),
        (
            "x04_too_many_targets_rejected",
            x04_too_many_targets_rejected,
        ),
        ("x05_illegal_target_rejected", x05_illegal_target_rejected),
        (
            "x06_duplicate_target_disallowed",
            x06_duplicate_target_disallowed,
        ),
        ("x07_duplicate_target_allowed", x07_duplicate_target_allowed),
        (
            "x08_zero_targets_allowed_when_min_zero",
            x08_zero_targets_allowed_when_min_zero,
        ),
        (
            "x09_remove_current_targets_filters_matches",
            x09_remove_current_targets_filters_matches,
        ),
        (
            "x10_remove_current_targets_empty_exclusion",
            x10_remove_current_targets_empty_exclusion,
        ),
        (
            "x11_remove_current_targets_removes_all",
            x11_remove_current_targets_removes_all,
        ),
        ("x12_auto_select_exact_single", x12_auto_select_exact_single),
        ("x13_auto_select_exact_two", x13_auto_select_exact_two),
        (
            "x14_auto_select_ambiguous_returns_none",
            x14_auto_select_ambiguous_returns_none,
        ),
        (
            "x15_auto_select_zero_min_empty_pool",
            x15_auto_select_zero_min_empty_pool,
        ),
        (
            "x16_auto_select_insufficient_pool_returns_none",
            x16_auto_select_insufficient_pool_returns_none,
        ),
        ("x17_alias_bind_and_resolve", x17_alias_bind_and_resolve),
        (
            "x18_alias_unbound_returns_none",
            x18_alias_unbound_returns_none,
        ),
        ("x19_alias_zone_match_true", x19_alias_zone_match_true),
        (
            "x20_alias_zone_mismatch_false",
            x20_alias_zone_mismatch_false,
        ),
        (
            "x21_alias_overwrite_updates_zone",
            x21_alias_overwrite_updates_zone,
        ),
        ("x22_alias_list_resolves_all", x22_alias_list_resolves_all),
        (
            "x23_alias_list_fails_if_any_missing",
            x23_alias_list_fails_if_any_missing,
        ),
        (
            "x24_alias_list_empty_returns_empty_vec",
            x24_alias_list_empty_returns_empty_vec,
        ),
        (
            "x25_filter_remaining_choices_excludes_chosen",
            x25_filter_remaining_choices_excludes_chosen,
        ),
        (
            "x26_filter_remaining_choices_all_excluded",
            x26_filter_remaining_choices_all_excluded,
        ),
        (
            "x27_filter_remaining_choices_none_excluded",
            x27_filter_remaining_choices_none_excluded,
        ),
        ("x28_visible_name_exact_match", x28_visible_name_exact_match),
        (
            "x29_visible_name_case_insensitive",
            x29_visible_name_case_insensitive,
        ),
        (
            "x30_visible_name_mismatch_false",
            x30_visible_name_mismatch_false,
        ),
        (
            "x31_visible_name_face_down_always_false",
            x31_visible_name_face_down_always_false,
        ),
        (
            "x32_visible_name_none_always_false",
            x32_visible_name_none_always_false,
        ),
        (
            "x33_deck_valid_with_basics_exempt",
            x33_deck_valid_with_basics_exempt,
        ),
        (
            "x34_deck_invalid_size_rejected",
            x34_deck_invalid_size_rejected,
        ),
        (
            "x35_deck_too_many_nonbasic_copies_rejected",
            x35_deck_too_many_nonbasic_copies_rejected,
        ),
        ("x36_deck_singleton_limit_one", x36_deck_singleton_limit_one),
        (
            "x37_deck_case_insensitive_copy_counting",
            x37_deck_case_insensitive_copy_counting,
        ),
        ("x38_find_card_present", x38_find_card_present),
        ("x39_find_card_absent", x39_find_card_absent),
        ("x40_find_card_empty_deck", x40_find_card_empty_deck),
        (
            "x41_unconstrained_empty_uses_default",
            x41_unconstrained_empty_uses_default,
        ),
        (
            "x42_unconstrained_keyword_default",
            x42_unconstrained_keyword_default,
        ),
        (
            "x43_unconstrained_keyword_max",
            x43_unconstrained_keyword_max,
        ),
        (
            "x44_unconstrained_star_uses_max",
            x44_unconstrained_star_uses_max,
        ),
        (
            "x45_unconstrained_valid_integer",
            x45_unconstrained_valid_integer,
        ),
        (
            "x46_unconstrained_below_min_rejected",
            x46_unconstrained_below_min_rejected,
        ),
        (
            "x47_unconstrained_above_max_rejected",
            x47_unconstrained_above_max_rejected,
        ),
        (
            "x48_unconstrained_bad_syntax_rejected",
            x48_unconstrained_bad_syntax_rejected,
        ),
        ("x49_step_checkpoints_match", x49_step_checkpoints_match),
        (
            "x50_step_checkpoints_mismatch",
            x50_step_checkpoints_mismatch,
        ),
        (
            "x51_step_checkpoints_empty_match",
            x51_step_checkpoints_empty_match,
        ),
        ("x52_source_identity_accepted", x52_source_identity_accepted),
        ("x53_source_identity_mismatch", x53_source_identity_mismatch),
        ("x54_source_identity_canceled", x54_source_identity_canceled),
        (
            "x55_delayed_dies_return_resolves_on_matching_step",
            x55_delayed_dies_return_resolves_on_matching_step,
        ),
        (
            "x56_delayed_dies_return_waits_for_correct_step",
            x56_delayed_dies_return_waits_for_correct_step,
        ),
        (
            "x57_delayed_dies_return_multiple_same_step",
            x57_delayed_dies_return_multiple_same_step,
        ),
        (
            "x58_delayed_dies_return_empty_noop",
            x58_delayed_dies_return_empty_noop,
        ),
        (
            "x59_memorial_to_glory_creates_two_soldiers",
            x59_memorial_to_glory_creates_two_soldiers,
        ),
        (
            "x60_memorial_to_glory_insufficient_mana",
            x60_memorial_to_glory_insufficient_mana,
        ),
        (
            "x61_the_hive_creates_flying_wasp",
            x61_the_hive_creates_flying_wasp,
        ),
        (
            "x62_the_hive_insufficient_mana",
            x62_the_hive_insufficient_mana,
        ),
        (
            "x63_sacred_cat_embalm_creates_lifelink_cat",
            x63_sacred_cat_embalm_creates_lifelink_cat,
        ),
        (
            "x64_sacred_cat_embalm_insufficient_mana",
            x64_sacred_cat_embalm_insufficient_mana,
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
    println!("G179_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}
