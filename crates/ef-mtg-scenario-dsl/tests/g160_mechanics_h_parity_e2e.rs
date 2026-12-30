#![forbid(unsafe_code)]
//! Wave G160.2 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Suspect, Impending, Plot, and Foretell (CR 701.58 / 702.176 / 702.170 / 702.143)
//! - Double-faced cards (TDFC / MDFC) and Meld (CR 712 / 701.28)
//! - Predefined artifact/enchantment tokens (Food/Clue/Treasure/Blood/Map/Role; CR 111.10 / 303.4n)
//! - Attack restrictions/tax and blocking evasion legality (CR 508.1c-d / 509.1b-c)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    AttackDenialReason, AttackRestrictionKind, AttackTaxCheck, AttackerProfile, BlockerCapability,
    CardDefId, Color, ColorIdentity, DfcFace, DfcFaceSpec, DfcState, EvasionBlockerProfile,
    EvasionKind, ExiledPlanCard, ExiledPlanError, ImpendingState, MdfcCardSpec, MdfcChoice,
    MdfcError, MeldPairState, ObjectId, PlayerId, PredefinedTokenEffect, PredefinedTokenKind,
    RoleAuraRegistry, SuspectState, TdfcTransformError, ZoneKind, cast_or_play_mdfc,
    check_may_attack_defender, evasion_allows_block, predefined_token_cost,
    predefined_token_effect, try_transform_tdfc,
};

struct ParityCase {
    id: &'static str,
    category: &'static str,
    run: fn() -> Result<String, String>,
}

struct ParitySummary {
    total: usize,
    passed: usize,
    failed: usize,
    failures: Vec<String>,
    digest: u64,
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    label: &str,
    actual: T,
    expected: T,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "MISMATCH[{label}]: expected={expected:?} actual={actual:?}"
        ))
    }
}

fn expect_true(label: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected true, got false"))
    }
}

// ---------------------------------------------------------------------------
// 1. Suspect, Impending, Plot & Foretell (16 scenarios)
// ---------------------------------------------------------------------------

fn sip_01_suspect_grants_menace_and_blocks_blocking() -> Result<String, String> {
    let mut s = SuspectState::default();
    expect_true("init_block", s.can_block())?;
    s.suspect();
    expect_true("menace", s.grants_menace())?;
    expect_true("no_block", !s.can_block())?;
    Ok("susp_on".to_owned())
}

fn sip_02_clear_suspect_restores_normal() -> Result<String, String> {
    let mut s = SuspectState::default();
    s.suspect();
    s.clear();
    expect_true("no_menace", !s.grants_menace())?;
    expect_true("can_block", s.can_block())?;
    Ok("susp_off".to_owned())
}

fn sip_03_impending_starts_non_creature() -> Result<String, String> {
    let imp = ImpendingState::new(3);
    expect_true("not_cre", !imp.is_creature())?;
    expect_eq("ctrs", imp.time_counters, 3)?;
    Ok("imp_3".to_owned())
}

fn sip_04_impending_ticks_down_to_creature() -> Result<String, String> {
    let mut imp = ImpendingState::new(2);
    expect_true("t1_not_yet", !imp.tick_end_step())?;
    expect_true("still_not_cre", !imp.is_creature())?;
    expect_true("t2_turns_on", imp.tick_end_step())?;
    expect_true("now_cre", imp.is_creature())?;
    Ok("imp_0".to_owned())
}

fn sip_05_impending_zero_tick_noop() -> Result<String, String> {
    let mut imp = ImpendingState::new(0);
    expect_true("is_cre", imp.is_creature())?;
    expect_true("noop", !imp.tick_end_step())?;
    Ok("imp_noop".to_owned())
}

fn sip_06_plot_is_face_up_and_free() -> Result<String, String> {
    let p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 2);
    expect_true("face_up", !p.is_face_down)?;
    expect_eq("free", p.later_generic_cost, 0)?;
    Ok("plot_up".to_owned())
}

fn sip_07_plot_rejects_same_turn() -> Result<String, String> {
    let mut p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 2);
    let err = p.cast_from_exile(PlayerId(0), 2, true).unwrap_err();
    expect_eq(
        "err",
        err,
        ExiledPlanError::SameTurnForbidden {
            current_turn: 2,
            exiled_on_turn: 2,
        },
    )?;
    Ok("plot_same".to_owned())
}

fn sip_08_plot_rejects_instant_speed() -> Result<String, String> {
    let mut p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 2);
    let err = p.cast_from_exile(PlayerId(0), 3, false).unwrap_err();
    expect_eq(
        "err",
        err,
        ExiledPlanError::PlotRequiresSorcerySpeed {
            object_id: ObjectId(1),
        },
    )?;
    Ok("plot_sorc".to_owned())
}

fn sip_09_plot_casts_free_later_turn_sorcery() -> Result<String, String> {
    let mut p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 2);
    let cost = p
        .cast_from_exile(PlayerId(0), 3, true)
        .map_err(|e| e.to_string())?;
    expect_eq("cost", cost, 0)?;
    expect_true("consumed", p.consumed)?;
    Ok("plot_ok".to_owned())
}

fn sip_10_plot_cannot_cast_twice() -> Result<String, String> {
    let mut p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 1);
    let _ = p
        .cast_from_exile(PlayerId(0), 2, true)
        .map_err(|e| e.to_string())?;
    let err = p.cast_from_exile(PlayerId(0), 3, true).unwrap_err();
    expect_eq(
        "err",
        err,
        ExiledPlanError::AlreadyCast {
            object_id: ObjectId(1),
        },
    )?;
    Ok("plot_twice".to_owned())
}

fn sip_11_foretell_is_face_down() -> Result<String, String> {
    let f = ExiledPlanCard::foretell(ObjectId(2), PlayerId(0), 2, 1);
    expect_true("down", f.is_face_down)?;
    expect_eq("cost", f.later_generic_cost, 1)?;
    Ok("ft_down".to_owned())
}

fn sip_12_foretell_rejects_same_turn() -> Result<String, String> {
    let mut f = ExiledPlanCard::foretell(ObjectId(2), PlayerId(0), 2, 1);
    let err = f.cast_from_exile(PlayerId(0), 2, false).unwrap_err();
    expect_eq(
        "err",
        err,
        ExiledPlanError::SameTurnForbidden {
            current_turn: 2,
            exiled_on_turn: 2,
        },
    )?;
    Ok("ft_same".to_owned())
}

fn sip_13_foretell_allows_instant_speed_later_turn() -> Result<String, String> {
    let mut f = ExiledPlanCard::foretell(ObjectId(2), PlayerId(0), 2, 1);
    let cost = f
        .cast_from_exile(PlayerId(0), 3, false)
        .map_err(|e| e.to_string())?;
    expect_eq("cost", cost, 1)?;
    Ok("ft_inst".to_owned())
}

fn sip_14_foretell_rejects_non_owner() -> Result<String, String> {
    let mut f = ExiledPlanCard::foretell(ObjectId(2), PlayerId(0), 1, 2);
    let err = f.cast_from_exile(PlayerId(1), 2, true).unwrap_err();
    expect_eq(
        "err",
        err,
        ExiledPlanError::NotOwner {
            actor: PlayerId(1),
            owner: PlayerId(0),
        },
    )?;
    Ok("ft_owner".to_owned())
}

fn sip_15_impending_serde_roundtrip() -> Result<String, String> {
    let imp = ImpendingState::new(4);
    let json = serde_json::to_string(&imp).map_err(|e| e.to_string())?;
    let rt: ImpendingState = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, imp)?;
    Ok("imp_ser".to_owned())
}

fn sip_16_exiled_plan_serde_roundtrip() -> Result<String, String> {
    let f = ExiledPlanCard::foretell(ObjectId(9), PlayerId(1), 3, 2);
    let json = serde_json::to_string(&f).map_err(|e| e.to_string())?;
    let rt: ExiledPlanCard = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, f)?;
    Ok("ft_ser".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Double-Faced Cards (TDFC / MDFC) & Meld (16 scenarios)
// ---------------------------------------------------------------------------

fn sample_dfc() -> DfcState {
    DfcState::new(
        DfcFaceSpec::creature("Delver", CardDefId::new("delver"), 1, 1, 1),
        DfcFaceSpec::creature(
            "Insectile Aberration",
            CardDefId::new("aberration"),
            0,
            3,
            2,
        ),
    )
}

fn dfc_01_tdfc_starts_front() -> Result<String, String> {
    let s = sample_dfc();
    expect_eq("face", s.current_face, DfcFace::Front)?;
    Ok("front".to_owned())
}

fn dfc_02_tdfc_transforms_front_to_back() -> Result<String, String> {
    let mut s = sample_dfc();
    let f = try_transform_tdfc(&mut s, false).map_err(|e| e.to_string())?;
    expect_eq("face", f, DfcFace::Back)?;
    expect_eq("cnt", s.transform_count, 1)?;
    Ok("to_back".to_owned())
}

fn dfc_03_tdfc_transforms_back_to_front() -> Result<String, String> {
    let mut s = sample_dfc();
    let _ = try_transform_tdfc(&mut s, false).map_err(|e| e.to_string())?;
    let f = try_transform_tdfc(&mut s, false).map_err(|e| e.to_string())?;
    expect_eq("face", f, DfcFace::Front)?;
    expect_eq("cnt", s.transform_count, 2)?;
    Ok("to_front".to_owned())
}

fn dfc_04_tdfc_rejects_instant_sorcery_back_face() -> Result<String, String> {
    let mut s = sample_dfc();
    let err = try_transform_tdfc(&mut s, true).unwrap_err();
    expect_eq("err", err, TdfcTransformError::BackFaceIsInstantOrSorcery)?;
    expect_eq("still_front", s.current_face, DfcFace::Front)?;
    Ok("block_inst".to_owned())
}

fn dfc_05_tdfc_back_face_inherits_front_name_change_only() -> Result<String, String> {
    let mut s = sample_dfc();
    let _ = try_transform_tdfc(&mut s, false).map_err(|e| e.to_string())?;
    expect_eq(
        "name",
        s.active_face().name.as_str(),
        "Insectile Aberration",
    )?;
    Ok("back_name".to_owned())
}

fn dfc_06_mdfc_land_front_spell() -> Result<String, String> {
    let spec = MdfcCardSpec {
        front_name: "Sejiri Shelter".to_owned(),
        back_name: "Sejiri Glacier".to_owned(),
        front_mv: 2,
        back_mv: 0,
        back_is_land: true,
    };
    let (name, mv, z) =
        cast_or_play_mdfc(&spec, MdfcChoice::FrontSpell).map_err(|e| e.to_string())?;
    expect_eq("name", name.as_str(), "Sejiri Shelter")?;
    expect_eq("mv", mv, 2)?;
    expect_eq("zone", z, ZoneKind::Stack)?;
    Ok("mdfc_front".to_owned())
}

fn dfc_07_mdfc_land_back_land() -> Result<String, String> {
    let spec = MdfcCardSpec {
        front_name: "Sejiri Shelter".to_owned(),
        back_name: "Sejiri Glacier".to_owned(),
        front_mv: 2,
        back_mv: 0,
        back_is_land: true,
    };
    let (name, mv, z) =
        cast_or_play_mdfc(&spec, MdfcChoice::BackLand).map_err(|e| e.to_string())?;
    expect_eq("name", name.as_str(), "Sejiri Glacier")?;
    expect_eq("mv", mv, 0)?;
    expect_eq("zone", z, ZoneKind::Battlefield)?;
    Ok("mdfc_land".to_owned())
}

fn dfc_08_mdfc_land_cannot_cast_back_as_spell() -> Result<String, String> {
    let spec = MdfcCardSpec {
        front_name: "Shelter".to_owned(),
        back_name: "Glacier".to_owned(),
        front_mv: 2,
        back_mv: 0,
        back_is_land: true,
    };
    let err = cast_or_play_mdfc(&spec, MdfcChoice::BackSpell).unwrap_err();
    expect_eq("err", err, MdfcError::BackFaceIsLand)?;
    Ok("mdfc_no_spell".to_owned())
}

fn dfc_09_mdfc_spell_back_spell() -> Result<String, String> {
    let spec = MdfcCardSpec {
        front_name: "Esika".to_owned(),
        back_name: "Prismatic Bridge".to_owned(),
        front_mv: 3,
        back_mv: 5,
        back_is_land: false,
    };
    let (name, mv, z) =
        cast_or_play_mdfc(&spec, MdfcChoice::BackSpell).map_err(|e| e.to_string())?;
    expect_eq("name", name.as_str(), "Prismatic Bridge")?;
    expect_eq("mv", mv, 5)?;
    expect_eq("zone", z, ZoneKind::Stack)?;
    Ok("mdfc_bridge".to_owned())
}

fn dfc_10_mdfc_spell_back_rejects_land_play() -> Result<String, String> {
    let spec = MdfcCardSpec {
        front_name: "Esika".to_owned(),
        back_name: "Prismatic Bridge".to_owned(),
        front_mv: 3,
        back_mv: 5,
        back_is_land: false,
    };
    let err = cast_or_play_mdfc(&spec, MdfcChoice::BackLand).unwrap_err();
    expect_eq("err", err, MdfcError::BackFaceNotLand)?;
    Ok("mdfc_no_land".to_owned())
}

fn dfc_11_meld_combines_two_cards() -> Result<String, String> {
    let m = MeldPairState::meld(ObjectId(1), ObjectId(2), ObjectId(3));
    expect_true("melded", m.is_melded)?;
    expect_eq("id", m.melded_id, ObjectId(3))?;
    Ok("meld_on".to_owned())
}

fn dfc_12_meld_ltb_graveyard_splits_two() -> Result<String, String> {
    let mut m = MeldPairState::meld(ObjectId(1), ObjectId(2), ObjectId(3));
    let out = m.leave_battlefield(ZoneKind::Graveyard);
    expect_true("unmelded", !m.is_melded)?;
    expect_eq(
        "split",
        out,
        [
            (ObjectId(1), ZoneKind::Graveyard),
            (ObjectId(2), ZoneKind::Graveyard),
        ],
    )?;
    Ok("meld_gy".to_owned())
}

fn dfc_13_meld_ltb_exile_splits_two() -> Result<String, String> {
    let mut m = MeldPairState::meld(ObjectId(10), ObjectId(20), ObjectId(30));
    let out = m.leave_battlefield(ZoneKind::Exile);
    expect_eq(
        "split",
        out,
        [
            (ObjectId(10), ZoneKind::Exile),
            (ObjectId(20), ZoneKind::Exile),
        ],
    )?;
    Ok("meld_ex".to_owned())
}

fn dfc_14_meld_ltb_hand_splits_two() -> Result<String, String> {
    let mut m = MeldPairState::meld(ObjectId(10), ObjectId(20), ObjectId(30));
    let out = m.leave_battlefield(ZoneKind::Hand);
    expect_eq(
        "split",
        out,
        [
            (ObjectId(10), ZoneKind::Hand),
            (ObjectId(20), ZoneKind::Hand),
        ],
    )?;
    Ok("meld_hand".to_owned())
}

fn dfc_15_meld_serde_roundtrip() -> Result<String, String> {
    let m = MeldPairState::meld(ObjectId(1), ObjectId(2), ObjectId(3));
    let json = serde_json::to_string(&m).map_err(|e| e.to_string())?;
    let rt: MeldPairState = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, m)?;
    Ok("meld_ser".to_owned())
}

fn dfc_16_tdfc_multiple_transforms_count() -> Result<String, String> {
    let mut s = sample_dfc();
    for _ in 0..4 {
        let _ = try_transform_tdfc(&mut s, false).map_err(|e| e.to_string())?;
    }
    expect_eq("face", s.current_face, DfcFace::Front)?;
    expect_eq("cnt", s.transform_count, 4)?;
    Ok("cnt_4".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Predefined Tokens & Role Aura Uniqueness (16 scenarios)
// ---------------------------------------------------------------------------

fn tok_01_food_cost_and_effect() -> Result<String, String> {
    let c = predefined_token_cost(&PredefinedTokenKind::Food);
    expect_eq("g", c.generic_mana, 2)?;
    expect_true("tap", c.requires_tap)?;
    expect_true("sac", c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&PredefinedTokenKind::Food),
        PredefinedTokenEffect::GainLife(3),
    )?;
    Ok("food_ok".to_owned())
}

fn tok_02_clue_cost_and_effect() -> Result<String, String> {
    let c = predefined_token_cost(&PredefinedTokenKind::Clue);
    expect_eq("g", c.generic_mana, 2)?;
    expect_true("no_tap", !c.requires_tap)?;
    expect_true("sac", c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&PredefinedTokenKind::Clue),
        PredefinedTokenEffect::DrawCards(1),
    )?;
    Ok("clue_ok".to_owned())
}

fn tok_03_treasure_cost_and_effect() -> Result<String, String> {
    let c = predefined_token_cost(&PredefinedTokenKind::Treasure);
    expect_eq("g", c.generic_mana, 0)?;
    expect_true("tap", c.requires_tap)?;
    expect_true("sac", c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&PredefinedTokenKind::Treasure),
        PredefinedTokenEffect::AddAnyColorMana(1),
    )?;
    Ok("tr_ok".to_owned())
}

fn tok_04_blood_cost_and_effect() -> Result<String, String> {
    let c = predefined_token_cost(&PredefinedTokenKind::Blood);
    expect_eq("g", c.generic_mana, 1)?;
    expect_true("tap", c.requires_tap)?;
    expect_true("disc", c.requires_discard)?;
    expect_true("sac", c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&PredefinedTokenKind::Blood),
        PredefinedTokenEffect::DiscardThenDraw,
    )?;
    Ok("blood_ok".to_owned())
}

fn tok_05_map_cost_and_effect() -> Result<String, String> {
    let c = predefined_token_cost(&PredefinedTokenKind::Map);
    expect_eq("g", c.generic_mana, 1)?;
    expect_true("tap", c.requires_tap)?;
    expect_true("sac", c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&PredefinedTokenKind::Map),
        PredefinedTokenEffect::Explore,
    )?;
    Ok("map_ok".to_owned())
}

fn tok_06_role_cost_and_effect() -> Result<String, String> {
    let k = PredefinedTokenKind::Role("Wicked".to_owned());
    let c = predefined_token_cost(&k);
    expect_eq("g", c.generic_mana, 0)?;
    expect_true("no_sac", !c.requires_sacrifice)?;
    expect_eq(
        "eff",
        predefined_token_effect(&k),
        PredefinedTokenEffect::AttachRoleAura,
    )?;
    Ok("role_ok".to_owned())
}

fn tok_07_role_first_attach_returns_none() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    expect_eq(
        "prev",
        reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10)),
        None,
    )?;
    expect_eq(
        "act",
        reg.active_role(ObjectId(1), PlayerId(0)),
        Some(ObjectId(10)),
    )?;
    Ok("role_1".to_owned())
}

fn tok_08_role_same_controller_replaces_old() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    let _ = reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10));
    let replaced = reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(11));
    expect_eq("rep", replaced, Some(ObjectId(10)))?;
    expect_eq(
        "act",
        reg.active_role(ObjectId(1), PlayerId(0)),
        Some(ObjectId(11)),
    )?;
    Ok("role_rep".to_owned())
}

fn tok_09_role_different_controllers_coexist() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    let _ = reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10));
    let replaced = reg.attach_role(ObjectId(1), PlayerId(1), ObjectId(20));
    expect_eq("rep", replaced, None)?;
    expect_eq(
        "p0",
        reg.active_role(ObjectId(1), PlayerId(0)),
        Some(ObjectId(10)),
    )?;
    expect_eq(
        "p1",
        reg.active_role(ObjectId(1), PlayerId(1)),
        Some(ObjectId(20)),
    )?;
    Ok("role_coex".to_owned())
}

fn tok_10_role_different_creatures_independent() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    let _ = reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10));
    let replaced = reg.attach_role(ObjectId(2), PlayerId(0), ObjectId(11));
    expect_eq("rep", replaced, None)?;
    expect_eq(
        "c1",
        reg.active_role(ObjectId(1), PlayerId(0)),
        Some(ObjectId(10)),
    )?;
    expect_eq(
        "c2",
        reg.active_role(ObjectId(2), PlayerId(0)),
        Some(ObjectId(11)),
    )?;
    Ok("role_ind".to_owned())
}

fn tok_11_food_does_not_require_discard() -> Result<String, String> {
    expect_true(
        "no_disc",
        !predefined_token_cost(&PredefinedTokenKind::Food).requires_discard,
    )?;
    Ok("food_nodisc".to_owned())
}

fn tok_12_clue_does_not_require_tap() -> Result<String, String> {
    expect_true(
        "no_tap",
        !predefined_token_cost(&PredefinedTokenKind::Clue).requires_tap,
    )?;
    Ok("clue_notap".to_owned())
}

fn tok_13_treasure_costs_zero_mana() -> Result<String, String> {
    expect_eq(
        "g0",
        predefined_token_cost(&PredefinedTokenKind::Treasure).generic_mana,
        0,
    )?;
    Ok("tr_0".to_owned())
}

fn tok_14_blood_requires_discard() -> Result<String, String> {
    expect_true(
        "disc",
        predefined_token_cost(&PredefinedTokenKind::Blood).requires_discard,
    )?;
    Ok("blood_disc".to_owned())
}

fn tok_15_role_triple_replace_chain() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    expect_eq(
        "r1",
        reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10)),
        None,
    )?;
    expect_eq(
        "r2",
        reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(11)),
        Some(ObjectId(10)),
    )?;
    expect_eq(
        "r3",
        reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(12)),
        Some(ObjectId(11)),
    )?;
    Ok("role_chain".to_owned())
}

fn tok_16_role_registry_serde_roundtrip() -> Result<String, String> {
    let mut reg = RoleAuraRegistry::new();
    let _ = reg.attach_role(ObjectId(1), PlayerId(0), ObjectId(10));
    let json = serde_json::to_string(&reg).map_err(|e| e.to_string())?;
    let rt: RoleAuraRegistry = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, reg)?;
    Ok("role_ser".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Attack Restrictions / Tax & Evasion Legality (16 scenarios)
// ---------------------------------------------------------------------------

fn ready_atk() -> AttackerProfile {
    AttackerProfile {
        is_creature: true,
        summoning_sick: false,
        has_haste: false,
        restriction: AttackRestrictionKind::None,
    }
}

fn blocker(power: i32, colors: ColorIdentity, caps: &[BlockerCapability]) -> EvasionBlockerProfile {
    EvasionBlockerProfile {
        power,
        colors,
        capabilities: caps.iter().copied().collect(),
    }
}

fn ev_01_ready_creature_attacks() -> Result<String, String> {
    check_may_attack_defender(ready_atk(), AttackTaxCheck::default()).map_err(|e| e.to_string())?;
    Ok("atk_ok".to_owned())
}

fn ev_02_non_creature_cannot_attack() -> Result<String, String> {
    let mut a = ready_atk();
    a.is_creature = false;
    let err = check_may_attack_defender(a, AttackTaxCheck::default()).unwrap_err();
    expect_eq("err", err, AttackDenialReason::NotCreature)?;
    Ok("no_nc".to_owned())
}

fn ev_03_defender_cannot_attack() -> Result<String, String> {
    let mut a = ready_atk();
    a.restriction = AttackRestrictionKind::Defender;
    let err = check_may_attack_defender(a, AttackTaxCheck::default()).unwrap_err();
    expect_eq("err", err, AttackDenialReason::HasDefender)?;
    Ok("no_def".to_owned())
}

fn ev_04_summoning_sickness_blocks_without_haste() -> Result<String, String> {
    let mut a = ready_atk();
    a.summoning_sick = true;
    let err = check_may_attack_defender(a, AttackTaxCheck::default()).unwrap_err();
    expect_eq("err", err, AttackDenialReason::SummoningSickness)?;
    Ok("sick_blk".to_owned())
}

fn ev_05_haste_bypasses_summoning_sickness() -> Result<String, String> {
    let mut a = ready_atk();
    a.summoning_sick = true;
    a.has_haste = true;
    check_may_attack_defender(a, AttackTaxCheck::default()).map_err(|e| e.to_string())?;
    Ok("haste_ok".to_owned())
}

fn ev_06_cant_attack_effect_blocks() -> Result<String, String> {
    let mut a = ready_atk();
    a.restriction = AttackRestrictionKind::CantAttackEffect;
    let err = check_may_attack_defender(a, AttackTaxCheck::default()).unwrap_err();
    expect_eq("err", err, AttackDenialReason::CantAttackEffect)?;
    Ok("cant_atk".to_owned())
}

fn ev_07_propaganda_tax_blocks_short_mana() -> Result<String, String> {
    let tax = AttackTaxCheck {
        required_mana: 2,
        available_mana: 1,
    };
    let err = check_may_attack_defender(ready_atk(), tax).unwrap_err();
    expect_eq(
        "err",
        err,
        AttackDenialReason::InsufficientAttackTax {
            required: 2,
            available: 1,
        },
    )?;
    Ok("tax_blk".to_owned())
}

fn ev_08_propaganda_tax_paid_allows_attack() -> Result<String, String> {
    let tax = AttackTaxCheck {
        required_mana: 2,
        available_mana: 2,
    };
    check_may_attack_defender(ready_atk(), tax).map_err(|e| e.to_string())?;
    Ok("tax_ok".to_owned())
}

fn ev_09_flying_blocked_by_flying_or_reach_only() -> Result<String, String> {
    let ground = blocker(2, ColorIdentity::EMPTY, &[]);
    let fly = blocker(1, ColorIdentity::EMPTY, &[BlockerCapability::Flying]);
    let reach = blocker(1, ColorIdentity::EMPTY, &[BlockerCapability::Reach]);
    expect_true(
        "no_ground",
        !evasion_allows_block(EvasionKind::Flying, ColorIdentity::EMPTY, 2, &ground),
    )?;
    expect_true(
        "fly_ok",
        evasion_allows_block(EvasionKind::Flying, ColorIdentity::EMPTY, 2, &fly),
    )?;
    expect_true(
        "reach_ok",
        evasion_allows_block(EvasionKind::Flying, ColorIdentity::EMPTY, 2, &reach),
    )?;
    Ok("fly_ok".to_owned())
}

fn ev_10_shadow_requires_shadow() -> Result<String, String> {
    let plain = blocker(2, ColorIdentity::EMPTY, &[]);
    let sh = blocker(2, ColorIdentity::EMPTY, &[BlockerCapability::Shadow]);
    expect_true(
        "no_plain",
        !evasion_allows_block(EvasionKind::Shadow, ColorIdentity::EMPTY, 2, &plain),
    )?;
    expect_true(
        "sh_ok",
        evasion_allows_block(EvasionKind::Shadow, ColorIdentity::EMPTY, 2, &sh),
    )?;
    Ok("shadow_ok".to_owned())
}

fn ev_11_horsemanship_requires_horsemanship() -> Result<String, String> {
    let plain = blocker(2, ColorIdentity::EMPTY, &[]);
    let hm = blocker(2, ColorIdentity::EMPTY, &[BlockerCapability::Horsemanship]);
    expect_true(
        "no_plain",
        !evasion_allows_block(EvasionKind::Horsemanship, ColorIdentity::EMPTY, 2, &plain),
    )?;
    expect_true(
        "hm_ok",
        evasion_allows_block(EvasionKind::Horsemanship, ColorIdentity::EMPTY, 2, &hm),
    )?;
    Ok("horse_ok".to_owned())
}

fn ev_12_fear_allows_black_or_artifact_only() -> Result<String, String> {
    let green = blocker(2, ColorIdentity::from_color(Color::Green), &[]);
    let black = blocker(2, ColorIdentity::from_color(Color::Black), &[]);
    let art = blocker(
        2,
        ColorIdentity::EMPTY,
        &[BlockerCapability::ArtifactCreature],
    );
    expect_true(
        "no_g",
        !evasion_allows_block(
            EvasionKind::Fear,
            ColorIdentity::from_color(Color::Black),
            2,
            &green,
        ),
    )?;
    expect_true(
        "b_ok",
        evasion_allows_block(
            EvasionKind::Fear,
            ColorIdentity::from_color(Color::Black),
            2,
            &black,
        ),
    )?;
    expect_true(
        "art_ok",
        evasion_allows_block(
            EvasionKind::Fear,
            ColorIdentity::from_color(Color::Black),
            2,
            &art,
        ),
    )?;
    Ok("fear_ok".to_owned())
}

fn ev_13_intimidate_allows_shared_color_or_artifact() -> Result<String, String> {
    let red = blocker(2, ColorIdentity::from_color(Color::Red), &[]);
    let blue = blocker(2, ColorIdentity::from_color(Color::Blue), &[]);
    let art = blocker(
        2,
        ColorIdentity::EMPTY,
        &[BlockerCapability::ArtifactCreature],
    );
    expect_true(
        "r_ok",
        evasion_allows_block(
            EvasionKind::Intimidate,
            ColorIdentity::from_color(Color::Red),
            2,
            &red,
        ),
    )?;
    expect_true(
        "no_u",
        !evasion_allows_block(
            EvasionKind::Intimidate,
            ColorIdentity::from_color(Color::Red),
            2,
            &blue,
        ),
    )?;
    expect_true(
        "art_ok",
        evasion_allows_block(
            EvasionKind::Intimidate,
            ColorIdentity::from_color(Color::Red),
            2,
            &art,
        ),
    )?;
    Ok("intim_ok".to_owned())
}

fn ev_14_skulk_blocks_strictly_higher_power() -> Result<String, String> {
    let small = blocker(1, ColorIdentity::EMPTY, &[]);
    let equal = blocker(2, ColorIdentity::EMPTY, &[]);
    let big = blocker(3, ColorIdentity::EMPTY, &[]);
    expect_true(
        "small_ok",
        evasion_allows_block(EvasionKind::Skulk, ColorIdentity::EMPTY, 2, &small),
    )?;
    expect_true(
        "eq_ok",
        evasion_allows_block(EvasionKind::Skulk, ColorIdentity::EMPTY, 2, &equal),
    )?;
    expect_true(
        "no_big",
        !evasion_allows_block(EvasionKind::Skulk, ColorIdentity::EMPTY, 2, &big),
    )?;
    Ok("skulk_ok".to_owned())
}

fn ev_15_cant_be_blocked_rejects_all() -> Result<String, String> {
    let all = blocker(
        0,
        ColorIdentity::from_color(Color::Black),
        &[
            BlockerCapability::Flying,
            BlockerCapability::Reach,
            BlockerCapability::Shadow,
            BlockerCapability::Horsemanship,
            BlockerCapability::ArtifactCreature,
        ],
    );
    expect_true(
        "blocked",
        !evasion_allows_block(EvasionKind::CantBeBlocked, ColorIdentity::EMPTY, 5, &all),
    )?;
    Ok("unblockable".to_owned())
}

fn ev_16_must_be_blocked_if_able_allows_legal_block() -> Result<String, String> {
    let b = blocker(2, ColorIdentity::EMPTY, &[]);
    expect_true(
        "allow",
        evasion_allows_block(
            EvasionKind::MustBeBlockedIfAble,
            ColorIdentity::EMPTY,
            2,
            &b,
        ),
    )?;
    Ok("must_blk".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Suspect / Impending / Plot / Foretell (16)
        ParityCase {
            id: "sip-01",
            category: "sipf",
            run: sip_01_suspect_grants_menace_and_blocks_blocking,
        },
        ParityCase {
            id: "sip-02",
            category: "sipf",
            run: sip_02_clear_suspect_restores_normal,
        },
        ParityCase {
            id: "sip-03",
            category: "sipf",
            run: sip_03_impending_starts_non_creature,
        },
        ParityCase {
            id: "sip-04",
            category: "sipf",
            run: sip_04_impending_ticks_down_to_creature,
        },
        ParityCase {
            id: "sip-05",
            category: "sipf",
            run: sip_05_impending_zero_tick_noop,
        },
        ParityCase {
            id: "sip-06",
            category: "sipf",
            run: sip_06_plot_is_face_up_and_free,
        },
        ParityCase {
            id: "sip-07",
            category: "sipf",
            run: sip_07_plot_rejects_same_turn,
        },
        ParityCase {
            id: "sip-08",
            category: "sipf",
            run: sip_08_plot_rejects_instant_speed,
        },
        ParityCase {
            id: "sip-09",
            category: "sipf",
            run: sip_09_plot_casts_free_later_turn_sorcery,
        },
        ParityCase {
            id: "sip-10",
            category: "sipf",
            run: sip_10_plot_cannot_cast_twice,
        },
        ParityCase {
            id: "sip-11",
            category: "sipf",
            run: sip_11_foretell_is_face_down,
        },
        ParityCase {
            id: "sip-12",
            category: "sipf",
            run: sip_12_foretell_rejects_same_turn,
        },
        ParityCase {
            id: "sip-13",
            category: "sipf",
            run: sip_13_foretell_allows_instant_speed_later_turn,
        },
        ParityCase {
            id: "sip-14",
            category: "sipf",
            run: sip_14_foretell_rejects_non_owner,
        },
        ParityCase {
            id: "sip-15",
            category: "sipf",
            run: sip_15_impending_serde_roundtrip,
        },
        ParityCase {
            id: "sip-16",
            category: "sipf",
            run: sip_16_exiled_plan_serde_roundtrip,
        },
        // DFC / Meld (16)
        ParityCase {
            id: "dfc-01",
            category: "dfc_meld",
            run: dfc_01_tdfc_starts_front,
        },
        ParityCase {
            id: "dfc-02",
            category: "dfc_meld",
            run: dfc_02_tdfc_transforms_front_to_back,
        },
        ParityCase {
            id: "dfc-03",
            category: "dfc_meld",
            run: dfc_03_tdfc_transforms_back_to_front,
        },
        ParityCase {
            id: "dfc-04",
            category: "dfc_meld",
            run: dfc_04_tdfc_rejects_instant_sorcery_back_face,
        },
        ParityCase {
            id: "dfc-05",
            category: "dfc_meld",
            run: dfc_05_tdfc_back_face_inherits_front_name_change_only,
        },
        ParityCase {
            id: "dfc-06",
            category: "dfc_meld",
            run: dfc_06_mdfc_land_front_spell,
        },
        ParityCase {
            id: "dfc-07",
            category: "dfc_meld",
            run: dfc_07_mdfc_land_back_land,
        },
        ParityCase {
            id: "dfc-08",
            category: "dfc_meld",
            run: dfc_08_mdfc_land_cannot_cast_back_as_spell,
        },
        ParityCase {
            id: "dfc-09",
            category: "dfc_meld",
            run: dfc_09_mdfc_spell_back_spell,
        },
        ParityCase {
            id: "dfc-10",
            category: "dfc_meld",
            run: dfc_10_mdfc_spell_back_rejects_land_play,
        },
        ParityCase {
            id: "dfc-11",
            category: "dfc_meld",
            run: dfc_11_meld_combines_two_cards,
        },
        ParityCase {
            id: "dfc-12",
            category: "dfc_meld",
            run: dfc_12_meld_ltb_graveyard_splits_two,
        },
        ParityCase {
            id: "dfc-13",
            category: "dfc_meld",
            run: dfc_13_meld_ltb_exile_splits_two,
        },
        ParityCase {
            id: "dfc-14",
            category: "dfc_meld",
            run: dfc_14_meld_ltb_hand_splits_two,
        },
        ParityCase {
            id: "dfc-15",
            category: "dfc_meld",
            run: dfc_15_meld_serde_roundtrip,
        },
        ParityCase {
            id: "dfc-16",
            category: "dfc_meld",
            run: dfc_16_tdfc_multiple_transforms_count,
        },
        // Tokens (16)
        ParityCase {
            id: "tok-01",
            category: "tokens",
            run: tok_01_food_cost_and_effect,
        },
        ParityCase {
            id: "tok-02",
            category: "tokens",
            run: tok_02_clue_cost_and_effect,
        },
        ParityCase {
            id: "tok-03",
            category: "tokens",
            run: tok_03_treasure_cost_and_effect,
        },
        ParityCase {
            id: "tok-04",
            category: "tokens",
            run: tok_04_blood_cost_and_effect,
        },
        ParityCase {
            id: "tok-05",
            category: "tokens",
            run: tok_05_map_cost_and_effect,
        },
        ParityCase {
            id: "tok-06",
            category: "tokens",
            run: tok_06_role_cost_and_effect,
        },
        ParityCase {
            id: "tok-07",
            category: "tokens",
            run: tok_07_role_first_attach_returns_none,
        },
        ParityCase {
            id: "tok-08",
            category: "tokens",
            run: tok_08_role_same_controller_replaces_old,
        },
        ParityCase {
            id: "tok-09",
            category: "tokens",
            run: tok_09_role_different_controllers_coexist,
        },
        ParityCase {
            id: "tok-10",
            category: "tokens",
            run: tok_10_role_different_creatures_independent,
        },
        ParityCase {
            id: "tok-11",
            category: "tokens",
            run: tok_11_food_does_not_require_discard,
        },
        ParityCase {
            id: "tok-12",
            category: "tokens",
            run: tok_12_clue_does_not_require_tap,
        },
        ParityCase {
            id: "tok-13",
            category: "tokens",
            run: tok_13_treasure_costs_zero_mana,
        },
        ParityCase {
            id: "tok-14",
            category: "tokens",
            run: tok_14_blood_requires_discard,
        },
        ParityCase {
            id: "tok-15",
            category: "tokens",
            run: tok_15_role_triple_replace_chain,
        },
        ParityCase {
            id: "tok-16",
            category: "tokens",
            run: tok_16_role_registry_serde_roundtrip,
        },
        // Evasion & attack restrictions (16)
        ParityCase {
            id: "ev-01",
            category: "evasion",
            run: ev_01_ready_creature_attacks,
        },
        ParityCase {
            id: "ev-02",
            category: "evasion",
            run: ev_02_non_creature_cannot_attack,
        },
        ParityCase {
            id: "ev-03",
            category: "evasion",
            run: ev_03_defender_cannot_attack,
        },
        ParityCase {
            id: "ev-04",
            category: "evasion",
            run: ev_04_summoning_sickness_blocks_without_haste,
        },
        ParityCase {
            id: "ev-05",
            category: "evasion",
            run: ev_05_haste_bypasses_summoning_sickness,
        },
        ParityCase {
            id: "ev-06",
            category: "evasion",
            run: ev_06_cant_attack_effect_blocks,
        },
        ParityCase {
            id: "ev-07",
            category: "evasion",
            run: ev_07_propaganda_tax_blocks_short_mana,
        },
        ParityCase {
            id: "ev-08",
            category: "evasion",
            run: ev_08_propaganda_tax_paid_allows_attack,
        },
        ParityCase {
            id: "ev-09",
            category: "evasion",
            run: ev_09_flying_blocked_by_flying_or_reach_only,
        },
        ParityCase {
            id: "ev-10",
            category: "evasion",
            run: ev_10_shadow_requires_shadow,
        },
        ParityCase {
            id: "ev-11",
            category: "evasion",
            run: ev_11_horsemanship_requires_horsemanship,
        },
        ParityCase {
            id: "ev-12",
            category: "evasion",
            run: ev_12_fear_allows_black_or_artifact_only,
        },
        ParityCase {
            id: "ev-13",
            category: "evasion",
            run: ev_13_intimidate_allows_shared_color_or_artifact,
        },
        ParityCase {
            id: "ev-14",
            category: "evasion",
            run: ev_14_skulk_blocks_strictly_higher_power,
        },
        ParityCase {
            id: "ev-15",
            category: "evasion",
            run: ev_15_cant_be_blocked_rejects_all,
        },
        ParityCase {
            id: "ev-16",
            category: "evasion",
            run: ev_16_must_be_blocked_if_able_allows_legal_block,
        },
    ]
}

fn execute_suite() -> ParitySummary {
    let cases = all_parity_cases();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut transcript = String::new();

    for case in &cases {
        match (case.run)() {
            Ok(detail) => {
                passed += 1;
                transcript.push_str(case.id);
                transcript.push(':');
                transcript.push_str(case.category);
                transcript.push(':');
                transcript.push_str(&detail);
                transcript.push('\n');
            }
            Err(err) => {
                failed += 1;
                failures.push(format!("{} ({}): {err}", case.id, case.category));
            }
        }
    }

    ParitySummary {
        total: cases.len(),
        passed,
        failed,
        failures,
        digest: fnv1a_64_str(&transcript),
    }
}

#[test]
fn g160_mechanics_h_64_parity_scenarios_pass_deterministically() {
    let run1 = execute_suite();
    let run2 = execute_suite();
    assert!(
        run1.total >= 64,
        "expected >= 64 scenarios, got {}",
        run1.total
    );
    assert_eq!(run1.failed, 0, "failures: {:?}", run1.failures);
    assert_eq!(run1.total, 64);
    assert_eq!(run1.passed, 64);
    assert_eq!(run2.failed, 0, "failures: {:?}", run2.failures);
    assert_eq!(
        run1.digest, run2.digest,
        "parity digest must repeat cleanly"
    );
    println!(
        "G160_2_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g160_mechanics_h_negative_mismatch_diagnostics_fail_loudly() {
    let mut p = ExiledPlanCard::plot(ObjectId(1), PlayerId(0), 2);
    let e1 = expect_true(
        "same_turn_plot_should_fail",
        p.cast_from_exile(PlayerId(0), 2, true).is_ok(),
    )
    .unwrap_err();
    assert!(e1.contains("MISMATCH[same_turn_plot_should_fail]"));

    let mut s = sample_dfc();
    let e2 = expect_true(
        "inst_back_should_fail",
        try_transform_tdfc(&mut s, true).is_ok(),
    )
    .unwrap_err();
    assert!(e2.contains("MISMATCH[inst_back_should_fail]"));

    let ground = blocker(2, ColorIdentity::EMPTY, &[]);
    let e3 = expect_true(
        "ground_block_fly_should_fail",
        evasion_allows_block(EvasionKind::Flying, ColorIdentity::EMPTY, 2, &ground),
    )
    .unwrap_err();
    assert!(e3.contains("MISMATCH[ground_block_fly_should_fail]"));
}
