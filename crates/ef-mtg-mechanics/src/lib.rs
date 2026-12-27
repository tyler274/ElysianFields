//! Extended MTG mechanics: Planeswalkers, Sagas, Battles, MDFCs/TDFCs,
//! Auras/Equipment/Fortifications, the Legend Rule, and alternate casting costs.
//!
//! Pure, deterministic, `serde`-serializable, `wasm32`-clean domain module built
//! directly atop `ef_mtg_rules` identifiers and mana primitives.

#![forbid(unsafe_code)]

pub mod alt_costs;
pub mod attachments;
pub mod battles;
pub mod dfcs;
pub mod error;
pub mod legend_rule;
pub mod legend_saga_dfc_layer_guards;
pub mod planeswalkers;
pub mod sagas;

pub use alt_costs::{
    AdventureCardState, AltCastOutcome, AltCostKind, CastDestination, ForetoldCardState,
    RULE_ADVENTURE, RULE_ESCAPE, RULE_FLASHBACK, RULE_FORETELL, RULE_KICKER, cast_adventure_half,
    cast_creature_from_adventure, cast_foretold, cast_with_escape, cast_with_flashback,
    flashback_leave_stack_destination, foretell_from_hand, pay_kicker_cost,
};
pub use attachments::{
    AttachmentKind, AttachmentSbaAction, AttachmentState, HostKind, HostSnapshot, RULE_AURA_SBA,
    RULE_EQUIPMENT_SBA, RULE_FORTIFICATION_SBA, check_attachment_sba, detach_on_host_departure,
    validate_equip_activation,
};
pub use battles::{
    BattleSbaAction, BattleState, RULE_BATTLE_DEFEAT, check_battle_sba, deal_damage_to_battle,
};
pub use dfcs::{
    DfcKind, DoubleFacedCardState, FaceKind, firefly_sam_transforming_dfc, select_mdfc_cast_face,
    transform_dfc,
};
pub use error::{MechanicError, SorceryTimingContext};
pub use legend_rule::{
    LegendRuleResolution, LegendRuleViolation, LegendaryPermanent, RULE_LEGEND_RULE,
    detect_legend_rule_violations, resolve_legend_rule_choice,
};
pub use legend_saga_dfc_layer_guards::{
    Cr613Layer, Cr613LayerStamp, DfcFlipAudit, LEGEND_SAGA_DFC_LAYER_KANI_HARNESS_COUNT,
    LayerGuardError, LegendGroupAudit, LegendSurvivorOutcome, MAX_CR613_LAYER,
    MAX_CR613_SUBLAYER_ORDER, MIN_CR613_LAYER, RULE_CONTINUOUS_EFFECT_LAYERS, SagaStepOutcome,
    apply_dfc_flips_pure, audit_legend_resolution_uniqueness, evaluate_saga_guard,
    flip_tdfc_preserving_identity, legend_group_survivor_count, normalize_cr613_sublayer,
    resolve_all_legend_violations_unique, saga_chapter_step_pure, sort_cr613_stamps,
    toggle_face_u8, validate_cr613_layer_and_sublayer, verify_cr613_monotonic,
};
pub use planeswalkers::{
    LoyaltyAbility, LoyaltyActivationOutcome, PlaneswalkerSbaAction, PlaneswalkerState,
    RULE_PLANESWALKER_ZERO_LOYALTY, activate_loyalty_ability, apply_damage_to_planeswalker,
    check_planeswalker_sba, reset_loyalty_activation,
};
pub use sagas::{
    RULE_SAGA_SACRIFICE, SagaAdvanceTrigger, SagaChapter, SagaSbaAction, SagaState,
    advance_saga_lore, advance_saga_on_etb, advance_saga_on_precombat_main, check_saga_sba,
    mark_saga_stack_clear,
};

use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, Phase, PlayerId, ZoneKind,
};
use serde::{Deserialize, Serialize};

/// Result for a single module check in [`MechanicsSuiteReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicsCheckResult {
    /// Mechanic module exercised.
    pub module: String,
    /// Primary Comprehensive Rules citation.
    pub rule: String,
    /// Whether the parity assertion succeeded.
    pub passed: bool,
    /// Deterministic evidence summary.
    pub detail: String,
}

/// Deterministic summary produced by [`run_mechanics_parity_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicsSuiteReport {
    /// Ordered per-module verification results.
    pub checks: Vec<MechanicsCheckResult>,
    /// Total checks executed.
    pub total: usize,
    /// Number of checks that passed.
    pub passed: usize,
    /// `true` when every check passed.
    pub all_passed: bool,
}

/// Exercises all seven extended mechanics modules deterministically and emits a summary report.
#[must_use]
pub fn run_mechanics_parity_suite() -> MechanicsSuiteReport {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let main_timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);

    let checks = vec![
        check_planeswalkers_module(p1, main_timing),
        check_sagas_module(p1),
        check_battles_module(p1, p2),
        check_dfcs_module(),
        check_attachments_module(p1, main_timing),
        check_legend_rule_module(p1, p2),
        check_alt_costs_module(p1),
    ];

    let total = checks.len();
    let passed = checks.iter().filter(|c| c.passed).count();
    MechanicsSuiteReport {
        checks,
        total,
        passed,
        all_passed: passed == total,
    }
}

fn check_planeswalkers_module(p1: PlayerId, timing: SorceryTimingContext) -> MechanicsCheckResult {
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(101),
        controller: p1,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: 1,
                effect_label: "Scry 1".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: -5,
                effect_label: "Emblem".to_owned(),
            },
        ],
    };
    let rejected_negative = activate_loyalty_ability(&mut pw, p1, 1, timing).is_err();
    let plus_ok = activate_loyalty_ability(&mut pw, p1, 0, timing)
        .map(|o| o.new_loyalty == 4)
        .unwrap_or(false);
    let remaining = apply_damage_to_planeswalker(&mut pw, 4);
    let sba_ok = check_planeswalker_sba(&[pw]).len() == 1;
    let passed = rejected_negative && plus_ok && remaining == 0 && sba_ok;
    MechanicsCheckResult {
        module: "planeswalkers".to_owned(),
        rule: "CR 306.5 / CR 704.5i".to_owned(),
        passed,
        detail: format!("neg_rejected={rejected_negative}, plus_ok={plus_ok}, sba_ok={sba_ok}"),
    }
}

fn check_sagas_module(p1: PlayerId) -> MechanicsCheckResult {
    let mut saga = SagaState {
        object_id: ObjectId(201),
        controller: p1,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 1,
                effect_label: "Search".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "Buff".to_owned(),
            },
        ],
        source_on_stack: false,
    };
    let ch1 = advance_saga_on_etb(&mut saga);
    mark_saga_stack_clear(&mut saga);
    let ch2 = advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain);
    let held_while_on_stack = check_saga_sba(&[saga.clone()]).is_empty();
    mark_saga_stack_clear(&mut saga);
    let sac_after_clear = check_saga_sba(&[saga]).len() == 1;
    let passed = ch1.len() == 1 && ch2.len() == 1 && held_while_on_stack && sac_after_clear;
    MechanicsCheckResult {
        module: "sagas".to_owned(),
        rule: "CR 714 / CR 704.5s".to_owned(),
        passed,
        detail: format!(
            "ch1={}, ch2={}, held_on_stack={held_while_on_stack}, sac_clear={sac_after_clear}",
            ch1.len(),
            ch2.len()
        ),
    }
}

fn check_battles_module(p1: PlayerId, p2: PlayerId) -> MechanicsCheckResult {
    let mut battle = BattleState {
        object_id: ObjectId(301),
        owner: p1,
        controller: p1,
        protector: p2,
        defense: 5,
        transformed_back_face: CardDefId::new("invasion_back_face"),
    };
    let mid = deal_damage_to_battle(&mut battle, 3);
    let still_alive = check_battle_sba(&[battle.clone()]).is_empty();
    let final_def = deal_damage_to_battle(&mut battle, 4);
    let defeated = check_battle_sba(&[battle]).len() == 1;
    let passed = mid == 2 && still_alive && final_def == 0 && defeated;
    MechanicsCheckResult {
        module: "battles".to_owned(),
        rule: "CR 310 / CR 704.5v".to_owned(),
        passed,
        detail: format!("mid={mid}, final={final_def}, defeated={defeated}"),
    }
}

fn check_dfcs_module() -> MechanicsCheckResult {
    let mut tdfc = firefly_sam_transforming_dfc(ObjectId(401));
    let transformed_ok = transform_dfc(&mut tdfc)
        .map(|id| id.as_str() == "hsr_sam_complete_combustion")
        .unwrap_or(false);
    let mut mdfc = DoubleFacedCardState {
        object_id: ObjectId(402),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("mdfc_front"),
        back_def_id: CardDefId::new("mdfc_back"),
    };
    let cast_back_ok = select_mdfc_cast_face(&mut mdfc, FaceKind::Back)
        .map(|id| id.as_str() == "mdfc_back")
        .unwrap_or(false);
    let mdfc_transform_rejected = matches!(
        transform_dfc(&mut mdfc),
        Err(MechanicError::CannotTransformModalDfc { .. })
    );
    let passed = transformed_ok && cast_back_ok && mdfc_transform_rejected;
    MechanicsCheckResult {
        module: "dfcs".to_owned(),
        rule: "CR 712 / CR 712.14a".to_owned(),
        passed,
        detail: format!(
            "tdfc={transformed_ok}, mdfc_back={cast_back_ok}, mdfc_no_transform={mdfc_transform_rejected}"
        ),
    }
}

fn check_attachments_module(p1: PlayerId, timing: SorceryTimingContext) -> MechanicsCheckResult {
    let host_id = ObjectId(500);
    let host = HostSnapshot {
        object_id: host_id,
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 2);
    let equipment = AttachmentState {
        object_id: ObjectId(501),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
    };
    let equip_ok = validate_equip_activation(&equipment, p1, &host, timing, &pool).is_ok();
    let mut attached = vec![
        AttachmentState {
            object_id: ObjectId(502),
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(503),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
        },
    ];
    let detached = detach_on_host_departure(&mut attached, host_id);
    let sbas = check_attachment_sba(&attached, &[]);
    let aura_only = sbas.len() == 1
        && matches!(
            sbas.first(),
            Some(AttachmentSbaAction::PutAuraIntoGraveyard { .. })
        );
    let passed = equip_ok && detached.len() == 2 && aura_only;
    MechanicsCheckResult {
        module: "attachments".to_owned(),
        rule: "CR 704.5m / CR 704.5n / CR 704.5p".to_owned(),
        passed,
        detail: format!(
            "equip_ok={equip_ok}, detached={}, aura_only={aura_only}",
            detached.len()
        ),
    }
}

fn check_legend_rule_module(p1: PlayerId, p2: PlayerId) -> MechanicsCheckResult {
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(601),
            controller: p1,
            owner: p1,
            name: "Kafka".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(602),
            controller: p1,
            owner: p1,
            name: "Kafka".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(603),
            controller: p2,
            owner: p2,
            name: "Kafka".to_owned(),
        },
    ];
    let violations = detect_legend_rule_violations(&perms);
    let resolved_ok = violations
        .first()
        .and_then(|v| resolve_legend_rule_choice(v, ObjectId(601)).ok())
        .is_some_and(|r| r.put_into_graveyard == vec![ObjectId(602)]);
    let passed = violations.len() == 1 && resolved_ok;
    MechanicsCheckResult {
        module: "legend_rule".to_owned(),
        rule: "CR 704.5j".to_owned(),
        passed,
        detail: format!("violations={}, resolved_ok={resolved_ok}", violations.len()),
    }
}

fn check_alt_costs_module(p1: PlayerId) -> MechanicsCheckResult {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 2);
    pool.add(ManaUnit::Colorless, 4);

    let flashback = AltCostKind::Flashback(ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Red),
    ]));
    let fb_ok = cast_with_flashback(ObjectId(701), ZoneKind::Graveyard, &flashback, &pool)
        .is_ok_and(|out| out.destination == CastDestination::Exile);

    let foretell = AltCostKind::Foretell {
        foretell_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        cast_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
    };
    let ft_ok = foretell_from_hand(ObjectId(702), p1, ZoneKind::Hand, 2, &foretell, &pool)
        .is_ok_and(|(state, rem)| {
            cast_foretold(&state, 2, CastDestination::Graveyard, &rem).is_err()
                && cast_foretold(&state, 3, CastDestination::Graveyard, &rem).is_ok()
        });

    let mut adv = AdventureCardState {
        object_id: ObjectId(703),
        controller: p1,
        on_adventure: false,
        adventure_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        creature_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
    };
    let adv_ok = cast_adventure_half(&mut adv, ZoneKind::Hand, &pool)
        .and_then(|out| {
            let rem = out.remaining_mana;
            cast_creature_from_adventure(&mut adv, &rem)
        })
        .is_ok_and(|out| out.destination == CastDestination::Battlefield && !adv.on_adventure);

    let passed = fb_ok && ft_ok && adv_ok;
    MechanicsCheckResult {
        module: "alt_costs".to_owned(),
        rule: "CR 702.33 / 702.34 / 702.138 / 702.143 / 715".to_owned(),
        passed,
        detail: format!("flashback={fb_ok}, foretell={ft_ok}, adventure={adv_ok}"),
    }
}
