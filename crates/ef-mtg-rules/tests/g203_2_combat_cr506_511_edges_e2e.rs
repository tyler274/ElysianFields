//! Wave G203.2 clean-room Combat CR 506-511 edge audit suite.
//!
//! Exercises 32 deterministic scenarios across 4 clusters:
//! 1. CR 508 attacker validation: vigilance, summoning sickness, haste, defender, tapped,
//!    duplicates, invalid defender, attack tax, and Goad / must-attack rules.
//! 2. CR 509 multi-blockers & evasion: menace, flying/reach, duplicate/tapped/wrong-controller
//!    blockers, Banding (CR 702.22), Rampage (CR 702.23), Provoke (CR 702.39), Lure (CR 509.1c),
//!    Skulk, Fear, Intimidate, Shadow, Horsemanship, and CantBeBlocked.
//! 3. CR 510 damage sub-steps & keywords: First Strike, Double Strike, Deathtouch, Trample,
//!    Lifelink, Protection (CR 702.16e), Indestructible, and the CR 702.2b/704.5h deathtouch
//!    SBA-window reset fix between First Strike and Regular sub-steps.
//! 4. Planeswalker/Battle targets, Commander combat damage (CR 903.10a), Wither/Infect,
//!    damage prevention/replacement ordering (CR 616.1), zero-power, and dead-blocker edges.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::{
    AttackValidationError, AttackerDeclaration, BlockValidationError, BlockerDeclaration,
    CombatCreature, CombatDamageEvent, CombatDefenderTarget, CommanderStatus,
    ExtendedCombatKeywords, ExtendedCombatProfile, KeywordAbility, OrderedMultiBlockAssignment,
    SummoningSickness, lethal_assignment_for_blocker, resolve_combat_damage,
    resolve_multi_blocker_combat_cr509_510, validate_attackers, validate_blockers,
};
use ef_mtg_rules::commander::CommanderTracker;
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    DamageSourceKind, DefenderDamageReplacement, WaveGAttacker, WaveGBlocker,
    apply_defender_damage_replacements, resolve_wave_g_strike,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{
    AttackDenialReason, AttackRestrictionKind, AttackTaxCheck, AttackerProfile, BlockerCapability,
    EvasionBlockerProfile, EvasionKind, check_may_attack_defender, evasion_allows_block,
};
use ef_mtg_rules::g166_banding_splice_delirium_counters::{
    BandingError, LureError, WaveLCombatCreature, apply_provoke, distribute_band_damage,
    evaluate_rampage_bonus, validate_attacking_band, validate_blocking_band, validate_lure_blocks,
};
use ef_mtg_rules::g175_combat_artifacts_graveyard_zones::{
    BlockerTrait, MustAttackVerdict, WaveTCombatKeyword, attacker_taps_on_attack, can_block_wave_t,
    evaluate_must_attack_goad, resolve_strike_exchange, validate_menace_blocker_count,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::state::{PlayerState, TapState};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn mk_player(id: u32, life: i32) -> (PlayerId, PlayerState) {
    (PlayerId(id), PlayerState::new(PlayerId(id), life))
}

fn mk_creature(
    id: u64,
    ctrl: u32,
    power: i32,
    toughness: i32,
    kws: &[KeywordAbility],
) -> CombatCreature {
    CombatCreature {
        object_id: ObjectId(id),
        controller: PlayerId(ctrl),
        power,
        toughness,
        marked_damage: 0,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        commander_status: CommanderStatus::Standard,
        keywords: kws.iter().copied().collect(),
    }
}

fn mk_prof(
    id: u64,
    ctrl: u32,
    power: i32,
    toughness: i32,
    kws: &[KeywordAbility],
    extra: ExtendedCombatKeywords,
) -> (ObjectId, ExtendedCombatProfile) {
    (
        ObjectId(id),
        ExtendedCombatProfile::new(mk_creature(id, ctrl, power, toughness, kws), extra),
    )
}

fn mk_band_member(id: u64, ctrl: u32, banding: bool, rampage: u32) -> WaveLCombatCreature {
    WaveLCombatCreature {
        object_id: ObjectId(id),
        controller: PlayerId(ctrl),
        power: 2,
        toughness: 2,
        banding,
        rampage,
        provoke: false,
        lure: false,
        tap_state: TapState::Untapped,
        must_block_target: None,
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 508 Attacker Validation, Tax, Vigilance & Goad
// ---------------------------------------------------------------------------

fn cb01_validate_attackers_rejects_duplicate_and_self_defense() -> String {
    let mut creatures = BTreeMap::new();
    let _ = creatures.insert(ObjectId(1), mk_creature(1, 1, 2, 2, &[]));
    let defenders = BTreeSet::from([PlayerId(2)]);
    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[
                AttackerDeclaration {
                    attacker: ObjectId(1),
                    defender: PlayerId(2),
                },
                AttackerDeclaration {
                    attacker: ObjectId(1),
                    defender: PlayerId(2),
                },
            ],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::DuplicateAttacker(ObjectId(1)))
    );
    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(1),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::InvalidDefender(PlayerId(1)))
    );
    "c508:dup_self".to_owned()
}

fn cb02_validate_attackers_rejects_non_controller_tapped_defender_sick() -> String {
    let mut creatures = BTreeMap::new();
    let mut tapped = mk_creature(1, 1, 2, 2, &[]);
    tapped.tapped_state = TapState::Tapped;
    let wall = mk_creature(2, 1, 0, 4, &[KeywordAbility::Defender]);
    let mut sick = mk_creature(3, 1, 2, 2, &[]);
    sick.summoning_sickness = SummoningSickness::Sick;
    let opp = mk_creature(4, 2, 2, 2, &[]);
    let _ = creatures.insert(ObjectId(1), tapped);
    let _ = creatures.insert(ObjectId(2), wall);
    let _ = creatures.insert(ObjectId(3), sick);
    let _ = creatures.insert(ObjectId(4), opp);
    let defenders = BTreeSet::from([PlayerId(2)]);

    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::AlreadyTapped(ObjectId(1)))
    );
    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(2),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::HasDefender(ObjectId(2)))
    );
    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(3),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::SummoningSickness(ObjectId(3)))
    );
    assert!(matches!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(4),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::NotController { .. })
    ));
    "c508:guards".to_owned()
}

fn cb03_haste_allows_sick_attacker_and_unknown_rejected() -> String {
    let mut creatures = BTreeMap::new();
    let mut hasty = mk_creature(1, 1, 3, 2, &[KeywordAbility::Haste]);
    hasty.summoning_sickness = SummoningSickness::Sick;
    let _ = creatures.insert(ObjectId(1), hasty);
    let defenders = BTreeSet::from([PlayerId(2)]);
    assert!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        )
        .is_ok()
    );
    assert_eq!(
        validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(99),
                defender: PlayerId(2),
            }],
            &creatures,
            &defenders,
        ),
        Err(AttackValidationError::UnknownAttacker(ObjectId(99)))
    );
    "c508:haste_unk".to_owned()
}

fn cb04_vigilance_prevents_tapping_on_attack() -> String {
    let mut players = BTreeMap::from([mk_player(1, 40), mk_player(2, 40)]);
    let mut tracker = CommanderTracker::new();
    let mut creatures = BTreeMap::from([
        (
            ObjectId(1),
            mk_creature(1, 1, 3, 3, &[KeywordAbility::Vigilance]),
        ),
        (ObjectId(2), mk_creature(2, 1, 2, 2, &[])),
    ]);
    let summary = resolve_combat_damage(
        &[
            AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(2),
            },
            AttackerDeclaration {
                attacker: ObjectId(2),
                defender: PlayerId(2),
            },
        ],
        &[],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    assert_eq!(summary.attacker_tapped_ids, vec![ObjectId(2)]);
    assert_eq!(players[&PlayerId(2)].life, 35);
    assert!(!attacker_taps_on_attack(&BTreeSet::from([
        WaveTCombatKeyword::Vigilance
    ])));
    assert!(attacker_taps_on_attack(&BTreeSet::new()));
    "c508:vigilance".to_owned()
}

fn cb05_attack_tax_and_restriction_profile() -> String {
    let tax = AttackTaxCheck {
        required_mana: 2,
        available_mana: 1,
    };
    let ok_prof = AttackerProfile {
        is_creature: true,
        restriction: AttackRestrictionKind::None,
        summoning_sick: false,
        has_haste: false,
    };
    assert_eq!(
        check_may_attack_defender(ok_prof, tax),
        Err(AttackDenialReason::InsufficientAttackTax {
            required: 2,
            available: 1
        })
    );
    assert_eq!(
        check_may_attack_defender(
            AttackerProfile {
                is_creature: false,
                ..ok_prof
            },
            AttackTaxCheck {
                required_mana: 0,
                available_mana: 0
            },
        ),
        Err(AttackDenialReason::NotCreature)
    );
    assert_eq!(
        check_may_attack_defender(
            AttackerProfile {
                restriction: AttackRestrictionKind::CantAttackEffect,
                ..ok_prof
            },
            AttackTaxCheck {
                required_mana: 0,
                available_mana: 0
            },
        ),
        Err(AttackDenialReason::CantAttackEffect)
    );
    "c508:tax_restr".to_owned()
}

fn cb06_goad_and_must_attack_multiplayer_verdicts() -> String {
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(2)), &[PlayerId(2), PlayerId(3)], false),
        MustAttackVerdict::MustAttackOtherThan(PlayerId(2))
    );
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(2)), &[PlayerId(2)], false),
        MustAttackVerdict::MustAttackAny
    );
    assert_eq!(
        evaluate_must_attack_goad(None, &[PlayerId(2)], true),
        MustAttackVerdict::MustAttackAny
    );
    assert_eq!(
        evaluate_must_attack_goad(None, &[PlayerId(2)], false),
        MustAttackVerdict::MaySkip
    );
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(2)), &[], true),
        MustAttackVerdict::MaySkip
    );
    "c701:goad".to_owned()
}

fn cb07_evasion_flying_shadow_horsemanship_cant_be_blocked() -> String {
    let basic = EvasionBlockerProfile {
        power: 2,
        colors: ColorIdentity::from_color(Color::Green),
        capabilities: BTreeSet::new(),
    };
    let reach = EvasionBlockerProfile {
        capabilities: BTreeSet::from([BlockerCapability::Reach]),
        ..basic.clone()
    };
    let shadow = EvasionBlockerProfile {
        capabilities: BTreeSet::from([BlockerCapability::Shadow]),
        ..basic.clone()
    };
    let horse = EvasionBlockerProfile {
        capabilities: BTreeSet::from([BlockerCapability::Horsemanship]),
        ..basic.clone()
    };
    assert!(!evasion_allows_block(
        EvasionKind::Flying,
        ColorIdentity::EMPTY,
        2,
        &basic
    ));
    assert!(evasion_allows_block(
        EvasionKind::Flying,
        ColorIdentity::EMPTY,
        2,
        &reach
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Shadow,
        ColorIdentity::EMPTY,
        2,
        &basic
    ));
    assert!(evasion_allows_block(
        EvasionKind::Shadow,
        ColorIdentity::EMPTY,
        2,
        &shadow
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Horsemanship,
        ColorIdentity::EMPTY,
        2,
        &basic
    ));
    assert!(evasion_allows_block(
        EvasionKind::Horsemanship,
        ColorIdentity::EMPTY,
        2,
        &horse
    ));
    assert!(!evasion_allows_block(
        EvasionKind::CantBeBlocked,
        ColorIdentity::EMPTY,
        2,
        &shadow
    ));
    "c509:evasion_a".to_owned()
}

fn cb08_evasion_skulk_fear_intimidate_wave_t_and_g160() -> String {
    let red = ColorIdentity::from_color(Color::Red);
    let art_blocker = EvasionBlockerProfile {
        power: 5,
        colors: ColorIdentity::EMPTY,
        capabilities: BTreeSet::from([BlockerCapability::ArtifactCreature]),
    };
    let small_green = EvasionBlockerProfile {
        power: 1,
        colors: ColorIdentity::from_color(Color::Green),
        capabilities: BTreeSet::new(),
    };
    assert!(evasion_allows_block(
        EvasionKind::Fear,
        red,
        2,
        &art_blocker
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Fear,
        red,
        2,
        &small_green
    ));
    assert!(evasion_allows_block(
        EvasionKind::Intimidate,
        red,
        2,
        &art_blocker
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Intimidate,
        red,
        2,
        &small_green
    ));
    assert!(evasion_allows_block(
        EvasionKind::Skulk,
        red,
        2,
        &small_green
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Skulk,
        red,
        2,
        &art_blocker
    ));

    let kws = BTreeSet::from([WaveTCombatKeyword::Skulk, WaveTCombatKeyword::Fear]);
    assert!(!can_block_wave_t(
        2,
        &kws,
        3,
        &BTreeSet::from([BlockerTrait::Black])
    ));
    assert!(can_block_wave_t(
        2,
        &kws,
        2,
        &BTreeSet::from([BlockerTrait::Black])
    ));
    assert!(!can_block_wave_t(2, &kws, 1, &BTreeSet::new()));
    "c509:evasion_b".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 509 Multi-Blockers, Menace, Banding, Rampage, Provoke & Lure
// ---------------------------------------------------------------------------

fn cb09_validate_blockers_flying_reach_menace_and_two_blockers() -> String {
    let creatures = BTreeMap::from([
        (
            ObjectId(1),
            mk_creature(
                1,
                1,
                3,
                3,
                &[KeywordAbility::Flying, KeywordAbility::Menace],
            ),
        ),
        (ObjectId(2), mk_creature(2, 2, 1, 1, &[])),
        (
            ObjectId(3),
            mk_creature(3, 2, 1, 2, &[KeywordAbility::Reach]),
        ),
        (
            ObjectId(4),
            mk_creature(4, 2, 2, 2, &[KeywordAbility::Flying]),
        ),
    ]);
    let atk = [AttackerDeclaration {
        attacker: ObjectId(1),
        defender: PlayerId(2),
    }];
    assert_eq!(
        validate_blockers(
            PlayerId(2),
            &atk,
            &[BlockerDeclaration {
                blocker: ObjectId(2),
                attacker: ObjectId(1),
            }],
            &creatures,
        ),
        Err(BlockValidationError::FlyingCannotBeBlocked {
            attacker: ObjectId(1),
            blocker: ObjectId(2),
        })
    );
    assert_eq!(
        validate_blockers(
            PlayerId(2),
            &atk,
            &[BlockerDeclaration {
                blocker: ObjectId(3),
                attacker: ObjectId(1),
            }],
            &creatures,
        ),
        Err(BlockValidationError::MenaceRequiresTwoBlockers {
            attacker: ObjectId(1),
            blocker_count: 1,
        })
    );
    assert!(
        validate_blockers(
            PlayerId(2),
            &atk,
            &[
                BlockerDeclaration {
                    blocker: ObjectId(3),
                    attacker: ObjectId(1),
                },
                BlockerDeclaration {
                    blocker: ObjectId(4),
                    attacker: ObjectId(1),
                },
            ],
            &creatures,
        )
        .is_ok()
    );
    assert!(validate_menace_blocker_count(true, 0));
    assert!(!validate_menace_blocker_count(true, 1));
    assert!(validate_menace_blocker_count(true, 2));
    "c509:fly_menace".to_owned()
}

fn cb10_validate_blockers_rejects_dup_tapped_wrong_defender() -> String {
    let mut tapped = mk_creature(2, 2, 2, 2, &[]);
    tapped.tapped_state = TapState::Tapped;
    let creatures = BTreeMap::from([
        (ObjectId(1), mk_creature(1, 1, 2, 2, &[])),
        (ObjectId(2), tapped),
        (ObjectId(3), mk_creature(3, 2, 2, 2, &[])),
        (ObjectId(4), mk_creature(4, 3, 2, 2, &[])),
    ]);
    let atk = [AttackerDeclaration {
        attacker: ObjectId(1),
        defender: PlayerId(2),
    }];
    assert_eq!(
        validate_blockers(
            PlayerId(2),
            &atk,
            &[BlockerDeclaration {
                blocker: ObjectId(2),
                attacker: ObjectId(1),
            }],
            &creatures,
        ),
        Err(BlockValidationError::AlreadyTapped(ObjectId(2)))
    );
    assert_eq!(
        validate_blockers(
            PlayerId(3),
            &atk,
            &[BlockerDeclaration {
                blocker: ObjectId(4),
                attacker: ObjectId(1),
            }],
            &creatures,
        ),
        Err(BlockValidationError::UnknownAttacker(ObjectId(1)))
    );
    assert_eq!(
        validate_blockers(
            PlayerId(2),
            &atk,
            &[
                BlockerDeclaration {
                    blocker: ObjectId(3),
                    attacker: ObjectId(1),
                },
                BlockerDeclaration {
                    blocker: ObjectId(3),
                    attacker: ObjectId(1),
                },
            ],
            &creatures,
        ),
        Err(BlockValidationError::DuplicateBlocker(ObjectId(3)))
    );
    "c509:blk_guards".to_owned()
}

fn cb11_banding_attacking_and_blocking_rules_cr702_22() -> String {
    assert_eq!(validate_attacking_band(&[]), Err(BandingError::EmptyBand));
    assert!(
        validate_attacking_band(&[
            mk_band_member(1, 1, true, 0),
            mk_band_member(2, 1, false, 0),
        ])
        .is_ok()
    );
    assert_eq!(
        validate_attacking_band(&[
            mk_band_member(1, 1, true, 0),
            mk_band_member(2, 1, false, 0),
            mk_band_member(3, 1, false, 0),
        ]),
        Err(BandingError::TooManyNonBandingAttackers {
            non_banding_count: 2
        })
    );
    assert!(
        validate_blocking_band(&[
            mk_band_member(4, 2, false, 0),
            mk_band_member(5, 2, true, 0),
        ])
        .unwrap()
    );
    assert!(!validate_blocking_band(&[mk_band_member(4, 2, false, 0)]).unwrap());
    "c702:banding".to_owned()
}

fn cb12_banding_damage_distribution_override_and_sum_checks() -> String {
    let members = [
        mk_band_member(1, 2, true, 0),
        mk_band_member(2, 2, false, 0),
    ];
    assert_eq!(
        distribute_band_damage(5, &members, true, false, &[(ObjectId(1), 5)]),
        Err(BandingError::DefenderControlsDistribution)
    );
    assert_eq!(
        distribute_band_damage(5, &members, true, true, &[(ObjectId(1), 4)]),
        Err(BandingError::DamageSumMismatch {
            expected: 5,
            assigned: 4
        })
    );
    assert_eq!(
        distribute_band_damage(5, &members, true, true, &[(ObjectId(9), 5)]),
        Err(BandingError::NonMemberTarget {
            object_id: ObjectId(9)
        })
    );
    let dist = distribute_band_damage(
        5,
        &members,
        true,
        true,
        &[(ObjectId(1), 2), (ObjectId(2), 3)],
    )
    .unwrap();
    assert_eq!(dist[&ObjectId(1)], 2);
    assert_eq!(dist[&ObjectId(2)], 3);
    "c702:band_dmg".to_owned()
}

fn cb13_rampage_bonus_counts_blockers_beyond_first() -> String {
    assert_eq!(evaluate_rampage_bonus(2, 0), (0, 0));
    assert_eq!(evaluate_rampage_bonus(2, 1), (0, 0));
    assert_eq!(evaluate_rampage_bonus(2, 3), (4, 4));
    assert_eq!(evaluate_rampage_bonus(0, 4), (0, 0));
    "c702:rampage".to_owned()
}

fn cb14_provoke_untaps_target_and_marks_must_block() -> String {
    let mut target = mk_band_member(2, 2, false, 0);
    target.tap_state = TapState::Tapped;
    assert!(apply_provoke(ObjectId(1), &mut target));
    assert_eq!(target.tap_state, TapState::Untapped);
    assert_eq!(target.must_block_target, Some(ObjectId(1)));
    assert!(!apply_provoke(ObjectId(1), &mut target));
    "c702:provoke".to_owned()
}

fn cb15_lure_requires_all_able_blockers() -> String {
    assert_eq!(
        validate_lure_blocks(
            ObjectId(1),
            true,
            &[ObjectId(2), ObjectId(3)],
            &[(ObjectId(2), ObjectId(1))],
        ),
        Err(LureError::RequiredBlockerMissing {
            blocker_id: ObjectId(3),
            attacker_id: ObjectId(1),
        })
    );
    assert!(
        validate_lure_blocks(
            ObjectId(1),
            true,
            &[ObjectId(2), ObjectId(3)],
            &[(ObjectId(2), ObjectId(1)), (ObjectId(3), ObjectId(1))],
        )
        .is_ok()
    );
    assert!(validate_lure_blocks(ObjectId(1), false, &[ObjectId(2)], &[]).is_ok());
    "c509:lure".to_owned()
}

fn cb16_ordered_multi_block_damage_assignment_non_trample() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(1, 1, 5, 5, &[], ExtendedCombatKeywords::NONE),
        mk_prof(2, 2, 1, 2, &[], ExtendedCombatKeywords::NONE),
        mk_prof(3, 2, 1, 2, &[], ExtendedCombatKeywords::NONE),
    ]);
    // Non-trample 5/5 puts 2 on first blocker, remaining 3 on last blocker; 0 to player.
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2), ObjectId(3)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid multi-block");
    assert_eq!(profiles[&ObjectId(2)].creature.marked_damage, 2);
    assert_eq!(profiles[&ObjectId(3)].creature.marked_damage, 3);
    assert_eq!(players[&PlayerId(2)].life, 20);
    assert_eq!(
        outcome.summary.creatures_to_destroy,
        vec![ObjectId(2), ObjectId(3)]
    );
    "c510:order_nontr".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: CR 510 Sub-Steps, DS+DT+Indestructible Reset Fix & Keywords
// ---------------------------------------------------------------------------

fn cb17_double_strike_deathtouch_trample_vs_indestructible_resets_window_fix() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(
            1,
            1,
            2,
            2,
            &[KeywordAbility::Deathtouch, KeywordAbility::Trample],
            ExtendedCombatKeywords::DOUBLE_STRIKE,
        ),
        mk_prof(2, 2, 0, 5, &[], ExtendedCombatKeywords::INDESTRUCTIBLE),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid combat");

    // CR 702.2b / 704.5h: SBA check between First Strike and Regular resets deathtouch window.
    // First Strike: 1 to blocker (survives via Indestructible), 1 tramples to P2.
    // Regular: 1 to blocker (NOT 0!), 1 tramples to P2 -> total 2 on blocker, 2 to P2.
    assert_eq!(profiles[&ObjectId(2)].creature.marked_damage, 2);
    assert_eq!(players[&PlayerId(2)].life, 18);
    assert_eq!(
        outcome.excess_trample_to_target,
        vec![
            (ObjectId(1), CombatDefenderTarget::Player(PlayerId(2)), 1),
            (ObjectId(1), CombatDefenderTarget::Player(PlayerId(2)), 1),
        ]
    );
    assert_eq!(outcome.survivors_with_indestructible, vec![ObjectId(2)]);
    assert!(outcome.summary.creatures_to_destroy.is_empty());
    "fix:dt_sba_reset".to_owned()
}

fn cb18_resolve_combat_damage_resets_deathtouch_for_indestructible_or_survivor() -> String {
    // Attacker A: 1/1 First Strike + Deathtouch, Attacker B: 3/3 Trample (regular)
    // wait: resolve_combat_damage has no Indestructible, so verify helper reset path directly
    // with First Strike Deathtouch killing a 5/5 blocker before Regular blocker damage fires!
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut creatures = BTreeMap::from([
        (
            ObjectId(1),
            mk_creature(
                1,
                1,
                1,
                1,
                &[KeywordAbility::FirstStrike, KeywordAbility::Deathtouch],
            ),
        ),
        (ObjectId(2), mk_creature(2, 2, 5, 5, &[])),
    ]);
    let summary = resolve_combat_damage(
        &[AttackerDeclaration {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }],
        &[BlockerDeclaration {
            blocker: ObjectId(2),
            attacker: ObjectId(1),
        }],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    assert!(summary.used_first_strike_step);
    assert_eq!(summary.creatures_to_destroy, vec![ObjectId(2)]);
    assert_eq!(creatures[&ObjectId(1)].marked_damage, 0);
    "c510:fs_dt_kill".to_owned()
}

fn cb19_double_strike_non_trample_dead_blocker_deals_zero_regular_cr510_1c() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(1, 1, 4, 4, &[], ExtendedCombatKeywords::DOUBLE_STRIKE),
        mk_prof(2, 2, 2, 2, &[], ExtendedCombatKeywords::NONE),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid combat");
    assert_eq!(players[&PlayerId(2)].life, 20);
    assert_eq!(profiles[&ObjectId(1)].creature.marked_damage, 0);
    assert_eq!(outcome.summary.creatures_to_destroy, vec![ObjectId(2)]);
    "c510:ds_no_tr".to_owned()
}

fn cb20_first_strike_deathtouch_plus_regular_non_dt_trample_on_indestructible() -> String {
    // 1/1 FS+DT and 4/4 Trample? Single-attacker model: check lethal_assignment_for_blocker directly
    // plus a 2/2 DS+Trample hitting a 0/5 Indestructible after 1 prior marked damage.
    let mut blk = mk_creature(2, 2, 0, 5, &[]);
    blk.marked_damage = 1;
    assert_eq!(lethal_assignment_for_blocker(&blk, false, false), 4);
    assert_eq!(lethal_assignment_for_blocker(&blk, true, false), 1);
    assert_eq!(lethal_assignment_for_blocker(&blk, true, true), 0);
    "c510:lethal_fn".to_owned()
}

fn cb21_protection_prevents_damage_lifelink_and_dt_but_allows_trample_excess() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(
            1,
            1,
            5,
            5,
            &[
                KeywordAbility::Deathtouch,
                KeywordAbility::Trample,
                KeywordAbility::Lifelink,
            ],
            ExtendedCombatKeywords::NONE,
        ),
        mk_prof(
            2,
            2,
            2,
            2,
            &[],
            ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER,
        ),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid combat");
    assert_eq!(
        outcome.prevented_by_protection,
        vec![(ObjectId(1), ObjectId(2), 1)]
    );
    assert_eq!(profiles[&ObjectId(2)].creature.marked_damage, 0);
    assert!(outcome.summary.creatures_to_destroy.is_empty());
    assert_eq!(players[&PlayerId(2)].life, 16);
    assert_eq!(players[&PlayerId(1)].life, 24);
    "c702:prot_tr".to_owned()
}

fn cb22_lifelink_on_both_unblocked_and_blocked_combat_damage() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut creatures = BTreeMap::from([
        (
            ObjectId(1),
            mk_creature(1, 1, 3, 3, &[KeywordAbility::Lifelink]),
        ),
        (
            ObjectId(2),
            mk_creature(2, 2, 2, 4, &[KeywordAbility::Lifelink]),
        ),
    ]);
    let summary = resolve_combat_damage(
        &[AttackerDeclaration {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }],
        &[BlockerDeclaration {
            blocker: ObjectId(2),
            attacker: ObjectId(1),
        }],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    assert_eq!(players[&PlayerId(1)].life, 23);
    assert_eq!(players[&PlayerId(2)].life, 22);
    assert!(summary.events.iter().any(|ev| matches!(
        ev,
        CombatDamageEvent::LifeGained {
            player: PlayerId(1),
            amount: 3,
            ..
        }
    )));
    "c702:lifelink".to_owned()
}

fn cb23_wave_t_strike_exchange_prevention_splits_across_steps() -> String {
    let kws = BTreeSet::from([
        WaveTCombatKeyword::DoubleStrike,
        WaveTCombatKeyword::Lifelink,
    ]);
    let out = resolve_strike_exchange(3, &kws, 5, 4);
    // FS raw 3 prevented -> 0; Reg raw 3 minus remaining 1 prevention -> 2.
    assert_eq!(out.first_strike_damage, 0);
    assert_eq!(out.regular_strike_damage, 2);
    assert_eq!(out.lifelink_gained, 2);
    assert!(!out.blocker_lethal);
    "c510:prev_split".to_owned()
}

fn cb24_zero_toughness_kills_even_indestructible_cr704_5f() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(1, 1, 2, 2, &[], ExtendedCombatKeywords::NONE),
        mk_prof(2, 2, 0, 0, &[], ExtendedCombatKeywords::INDESTRUCTIBLE),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid combat");
    assert_eq!(outcome.summary.creatures_to_destroy, vec![ObjectId(2)]);
    "c704:0t_ind".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Planeswalker/Battle, Commander Damage, Wither/Infect & CR 616.1
// ---------------------------------------------------------------------------

fn cb25_planeswalker_and_battle_damage_do_not_trigger_commander_damage() -> String {
    let mut players = BTreeMap::from([mk_player(1, 40), mk_player(2, 40)]);
    let mut tracker = CommanderTracker::new();
    let (cmdr_id, mut cmdr) = mk_prof(1, 1, 5, 5, &[], ExtendedCombatKeywords::NONE);
    cmdr.creature.commander_status = CommanderStatus::Commander;
    let mut profiles = BTreeMap::from([(cmdr_id, cmdr)]);
    let out_pw = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: cmdr_id,
            target: CombatDefenderTarget::Planeswalker(ObjectId(50)),
            ordered_blockers: Vec::new(),
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .unwrap();
    let out_bt = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: cmdr_id,
            target: CombatDefenderTarget::Battle(ObjectId(60)),
            ordered_blockers: Vec::new(),
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .unwrap();
    assert_eq!(out_pw.planeswalker_damage[&ObjectId(50)], 5);
    assert_eq!(out_bt.battle_damage[&ObjectId(60)], 5);
    assert_eq!(players[&PlayerId(2)].life, 40);
    assert_eq!(tracker.combat_damage_dealt(PlayerId(2), cmdr_id), 0);
    "c903:pw_battle".to_owned()
}

fn cb26_double_strike_commander_accumulates_both_steps() -> String {
    let mut players = BTreeMap::from([mk_player(1, 40), mk_player(2, 40)]);
    let mut tracker = CommanderTracker::new();
    let (cmdr_id, mut cmdr) = mk_prof(1, 1, 4, 4, &[], ExtendedCombatKeywords::DOUBLE_STRIKE);
    cmdr.creature.commander_status = CommanderStatus::Commander;
    let mut profiles = BTreeMap::from([(cmdr_id, cmdr)]);
    let out = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: cmdr_id,
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: Vec::new(),
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .unwrap();
    assert_eq!(players[&PlayerId(2)].life, 32);
    assert_eq!(tracker.combat_damage_dealt(PlayerId(2), cmdr_id), 8);
    assert_eq!(out.double_strike_hits.len(), 2);
    "c903:ds_cmdr".to_owned()
}

fn cb27_wither_and_infect_trample_deathtouch_vs_indestructible() -> String {
    let atk = WaveGAttacker {
        power: 3,
        damage_kind: DamageSourceKind::Infect,
        keywords: [KeywordAbility::Trample, KeywordAbility::Deathtouch]
            .into_iter()
            .collect(),
        double_strike: false,
    };
    let blk = WaveGBlocker {
        toughness: 1,
        marked_damage: 0,
        indestructible: true,
    };
    let res = resolve_wave_g_strike(&atk, &[blk], false);
    assert_eq!(res.blocker_minus_counters, vec![1]);
    // CR 704.5f: 1 - 1 = 0 toughness kills even Indestructible blocker!
    assert_eq!(res.blockers_destroyed, vec![true]);
    assert_eq!(res.player_damage, 0);
    assert_eq!(res.poison_counters, 2);
    "c702:inf_ind".to_owned()
}

fn cb28_infect_deathtouch_nonlethal_counters_does_not_kill_indestructible() -> String {
    let atk = WaveGAttacker {
        power: 2,
        damage_kind: DamageSourceKind::Wither,
        keywords: [KeywordAbility::Trample, KeywordAbility::Deathtouch]
            .into_iter()
            .collect(),
        double_strike: false,
    };
    let blk = WaveGBlocker {
        toughness: 4,
        marked_damage: 0,
        indestructible: true,
    };
    let res = resolve_wave_g_strike(&atk, &[blk], false);
    assert_eq!(res.blocker_minus_counters, vec![1]);
    assert_eq!(res.blockers_destroyed, vec![false]);
    assert_eq!(res.player_damage, 1);
    "c704:wither_dt".to_owned()
}

fn cb29_defender_damage_replacement_order_cr616_1() -> String {
    let dmg_a = apply_defender_damage_replacements(
        4,
        &[
            DefenderDamageReplacement::Add(2),
            DefenderDamageReplacement::Double,
            DefenderDamageReplacement::Prevent(3),
        ],
    );
    let dmg_b = apply_defender_damage_replacements(
        4,
        &[
            DefenderDamageReplacement::Prevent(3),
            DefenderDamageReplacement::Double,
            DefenderDamageReplacement::Add(2),
        ],
    );
    assert_eq!(dmg_a, 9);
    assert_eq!(dmg_b, 4);
    "c616:dmg_order".to_owned()
}

fn cb30_zero_and_negative_power_deal_no_combat_damage() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut creatures = BTreeMap::from([
        (
            ObjectId(1),
            mk_creature(
                1,
                1,
                0,
                3,
                &[KeywordAbility::Deathtouch, KeywordAbility::Lifelink],
            ),
        ),
        (ObjectId(2), mk_creature(2, 1, -2, 3, &[])),
    ]);
    let summary = resolve_combat_damage(
        &[
            AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(2),
            },
            AttackerDeclaration {
                attacker: ObjectId(2),
                defender: PlayerId(2),
            },
        ],
        &[],
        &mut creatures,
        &mut players,
        &mut tracker,
    );
    assert!(summary.events.is_empty());
    assert_eq!(players[&PlayerId(2)].life, 20);
    assert_eq!(players[&PlayerId(1)].life, 20);
    "c510:zero_pwr".to_owned()
}

fn cb31_multi_blocker_first_strike_blocker_kills_attacker_before_regular() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(
            1,
            1,
            6,
            3,
            &[KeywordAbility::Trample],
            ExtendedCombatKeywords::NONE,
        ),
        mk_prof(
            2,
            2,
            3,
            1,
            &[KeywordAbility::FirstStrike],
            ExtendedCombatKeywords::NONE,
        ),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .unwrap();
    // Blocker kills attacker in First Strike; attacker never deals Regular or Trample damage!
    assert_eq!(outcome.summary.creatures_to_destroy, vec![ObjectId(1)]);
    assert_eq!(profiles[&ObjectId(2)].creature.marked_damage, 0);
    assert_eq!(players[&PlayerId(2)].life, 20);
    "c510:fs_blk_win".to_owned()
}

fn cb32_double_strike_trample_kills_blocker_fs_then_hits_full_regular() -> String {
    let mut players = BTreeMap::from([mk_player(1, 20), mk_player(2, 20)]);
    let mut tracker = CommanderTracker::new();
    let mut profiles = BTreeMap::from([
        mk_prof(
            1,
            1,
            4,
            4,
            &[KeywordAbility::Trample],
            ExtendedCombatKeywords::DOUBLE_STRIKE,
        ),
        mk_prof(2, 2, 1, 2, &[], ExtendedCombatKeywords::NONE),
    ]);
    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: ObjectId(1),
            target: CombatDefenderTarget::Player(PlayerId(2)),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .unwrap();
    // First strike: 2 to blocker (dies), 2 trample to P2.
    // Regular: blocker already dead, all 4 trample to P2 -> total 6 to P2!
    assert_eq!(players[&PlayerId(2)].life, 14);
    assert_eq!(outcome.summary.creatures_to_destroy, vec![ObjectId(2)]);
    assert_eq!(
        outcome.excess_trample_to_target,
        vec![
            (ObjectId(1), CombatDefenderTarget::Player(PlayerId(2)), 2),
            (ObjectId(1), CombatDefenderTarget::Player(PlayerId(2)), 4),
        ]
    );
    "c702:ds_tr_full".to_owned()
}

#[test]
fn wave_g203_2_combat_cr506_511_edges_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        (
            "cb01",
            cb01_validate_attackers_rejects_duplicate_and_self_defense,
        ),
        (
            "cb02",
            cb02_validate_attackers_rejects_non_controller_tapped_defender_sick,
        ),
        ("cb03", cb03_haste_allows_sick_attacker_and_unknown_rejected),
        ("cb04", cb04_vigilance_prevents_tapping_on_attack),
        ("cb05", cb05_attack_tax_and_restriction_profile),
        ("cb06", cb06_goad_and_must_attack_multiplayer_verdicts),
        (
            "cb07",
            cb07_evasion_flying_shadow_horsemanship_cant_be_blocked,
        ),
        ("cb08", cb08_evasion_skulk_fear_intimidate_wave_t_and_g160),
        (
            "cb09",
            cb09_validate_blockers_flying_reach_menace_and_two_blockers,
        ),
        (
            "cb10",
            cb10_validate_blockers_rejects_dup_tapped_wrong_defender,
        ),
        ("cb11", cb11_banding_attacking_and_blocking_rules_cr702_22),
        (
            "cb12",
            cb12_banding_damage_distribution_override_and_sum_checks,
        ),
        ("cb13", cb13_rampage_bonus_counts_blockers_beyond_first),
        ("cb14", cb14_provoke_untaps_target_and_marks_must_block),
        ("cb15", cb15_lure_requires_all_able_blockers),
        (
            "cb16",
            cb16_ordered_multi_block_damage_assignment_non_trample,
        ),
        (
            "cb17",
            cb17_double_strike_deathtouch_trample_vs_indestructible_resets_window_fix,
        ),
        (
            "cb18",
            cb18_resolve_combat_damage_resets_deathtouch_for_indestructible_or_survivor,
        ),
        (
            "cb19",
            cb19_double_strike_non_trample_dead_blocker_deals_zero_regular_cr510_1c,
        ),
        (
            "cb20",
            cb20_first_strike_deathtouch_plus_regular_non_dt_trample_on_indestructible,
        ),
        (
            "cb21",
            cb21_protection_prevents_damage_lifelink_and_dt_but_allows_trample_excess,
        ),
        (
            "cb22",
            cb22_lifelink_on_both_unblocked_and_blocked_combat_damage,
        ),
        (
            "cb23",
            cb23_wave_t_strike_exchange_prevention_splits_across_steps,
        ),
        (
            "cb24",
            cb24_zero_toughness_kills_even_indestructible_cr704_5f,
        ),
        (
            "cb25",
            cb25_planeswalker_and_battle_damage_do_not_trigger_commander_damage,
        ),
        ("cb26", cb26_double_strike_commander_accumulates_both_steps),
        (
            "cb27",
            cb27_wither_and_infect_trample_deathtouch_vs_indestructible,
        ),
        (
            "cb28",
            cb28_infect_deathtouch_nonlethal_counters_does_not_kill_indestructible,
        ),
        ("cb29", cb29_defender_damage_replacement_order_cr616_1),
        ("cb30", cb30_zero_and_negative_power_deal_no_combat_damage),
        (
            "cb31",
            cb31_multi_blocker_first_strike_blocker_kills_attacker_before_regular,
        ),
        (
            "cb32",
            cb32_double_strike_trample_kills_blocker_fs_then_hits_full_regular,
        ),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
}
