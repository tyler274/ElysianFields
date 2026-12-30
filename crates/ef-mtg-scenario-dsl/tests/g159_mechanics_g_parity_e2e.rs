#![forbid(unsafe_code)]
//! Wave G159.2 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Mutate & merged permanents (CR 727)
//! - Copy effects, Clone exceptions, and stack spell copies (CR 707)
//! - Cost reduction, Affinity, Convoke, Delve, Evoke, Overload, and die rolls (CR 601.2f/702.41-96)
//! - Advanced combat keywords & defender-ordered damage replacement (CR 702.19/22/73/90/111, 616.1)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    AdvancedSpellCostSpec, CardDefId, Color, ColorIdentity, CopiableObject, CopyException,
    DamageSourceKind, DefenderDamageReplacement, DestructionEventKind, KeywordAbility,
    MergedPermanent, MutateComponent, MutateError, MutatePlacement, MutateResolution, ObjectId,
    PlayerId, StackSpellToCopy, WaveGAttacker, WaveGBlocker, WaveGDieRollQueue, ZoneKind,
    apply_defender_damage_replacements, compute_advanced_spell_cost, copy_permanent_via_layer1,
    copy_spell_on_stack, indestructible_survives, overload_rewrite_text, resolve_wave_g_strike,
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

fn comp(
    id: u64,
    name: &str,
    pt: (i32, i32),
    subtypes: &[&str],
    abilities: &[&str],
) -> MutateComponent {
    MutateComponent {
        object_id: ObjectId(id),
        name: name.to_owned(),
        power: pt.0,
        toughness: pt.1,
        subtypes: subtypes.iter().map(|s| (*s).to_owned()).collect(),
        abilities: abilities.iter().map(|s| (*s).to_owned()).collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Mutate & Merged Permanents (16 scenarios)
// ---------------------------------------------------------------------------

fn mut_01_over_replaces_top_characteristics() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Elk", (2, 2), &["Elk"], &["vigilance"]));
    let r = m
        .resolve_mutate(
            comp(2, "Apex", (6, 6), &["Cat"], &["trample"]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq("res", r, MutateResolution::Merged)?;
    expect_eq("name", m.top().name.as_str(), "Apex")?;
    expect_eq("pt", (m.top().power, m.top().toughness), (6, 6))?;
    Ok("over_6_6".to_owned())
}

fn mut_02_under_keeps_top_characteristics() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Elk", (2, 2), &["Elk"], &["vigilance"]));
    let _ = m
        .resolve_mutate(
            comp(2, "Apex", (6, 6), &["Cat"], &["trample"]),
            MutatePlacement::Under,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq("name", m.top().name.as_str(), "Elk")?;
    expect_eq("pt", (m.top().power, m.top().toughness), (2, 2))?;
    Ok("under_2_2".to_owned())
}

fn mut_03_merges_abilities_from_both_over() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "A", (1, 1), &["Beast"], &["hexproof"]));
    let _ = m
        .resolve_mutate(
            comp(2, "B", (3, 3), &["Elemental"], &["flying"]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq(
        "ab",
        m.merged_abilities(),
        vec!["flying".to_owned(), "hexproof".to_owned()],
    )?;
    Ok("merged_ab".to_owned())
}

fn mut_04_merges_abilities_from_both_under() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "A", (1, 1), &["Beast"], &["hexproof"]));
    let _ = m
        .resolve_mutate(
            comp(2, "B", (3, 3), &["Elemental"], &["flying"]),
            MutatePlacement::Under,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq(
        "ab",
        m.merged_abilities(),
        vec!["hexproof".to_owned(), "flying".to_owned()],
    )?;
    Ok("merged_under".to_owned())
}

fn mut_05_rejects_human_target() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Soldier", (1, 1), &["Human", "Soldier"], &[]));
    let err = m
        .resolve_mutate(
            comp(2, "Mutator", (3, 3), &["Beast"], &[]),
            MutatePlacement::Over,
            true,
        )
        .unwrap_err();
    expect_eq(
        "err",
        err,
        MutateError::TargetIsHuman {
            object_id: ObjectId(1),
        },
    )?;
    Ok("human_rejected".to_owned())
}

fn mut_06_human_case_insensitive() -> Result<String, String> {
    let m = MergedPermanent::new(comp(1, "Hero", (2, 2), &["human"], &[]));
    expect_true("is_human", m.top_is_human())?;
    Ok("human_ci".to_owned())
}

fn mut_07_missing_target_resolves_separately() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Elk", (2, 2), &["Elk"], &[]));
    let incoming = comp(2, "Strix", (3, 2), &["Bird"], &["flying"]);
    let r = m
        .resolve_mutate(incoming.clone(), MutatePlacement::Over, false)
        .map_err(|e| e.to_string())?;
    expect_eq(
        "sep",
        r,
        MutateResolution::ResolvedSeparatelyAsCreature(incoming),
    )?;
    expect_eq("len", m.components.len(), 1)?;
    Ok("fallback_sep".to_owned())
}

fn mut_08_triple_stack_preserves_order() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Base", (1, 1), &["Beast"], &["a"]));
    let _ = m
        .resolve_mutate(
            comp(2, "Top", (4, 4), &["Cat"], &["b"]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    let _ = m
        .resolve_mutate(
            comp(3, "Bot", (2, 2), &["Fish"], &["c"]),
            MutatePlacement::Under,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq("top", m.top().name.as_str(), "Top")?;
    expect_eq("len", m.components.len(), 3)?;
    expect_eq(
        "ab",
        m.merged_abilities(),
        vec!["b".to_owned(), "a".to_owned(), "c".to_owned()],
    )?;
    Ok("triple_ok".to_owned())
}

fn mut_09_ltb_graveyard_splits_all_cards() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "A", (1, 1), &["Elk"], &[]));
    let _ = m
        .resolve_mutate(
            comp(2, "B", (3, 3), &["Cat"], &[]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    let split = m.leave_battlefield(ZoneKind::Graveyard);
    expect_eq(
        "split",
        split,
        vec![
            (ObjectId(2), ZoneKind::Graveyard),
            (ObjectId(1), ZoneKind::Graveyard),
        ],
    )?;
    Ok("ltb_gy".to_owned())
}

fn mut_10_ltb_exile_splits_all_cards() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "A", (1, 1), &["Elk"], &[]));
    let _ = m
        .resolve_mutate(
            comp(2, "B", (3, 3), &["Cat"], &[]),
            MutatePlacement::Under,
            true,
        )
        .map_err(|e| e.to_string())?;
    let split = m.leave_battlefield(ZoneKind::Exile);
    expect_eq("len", split.len(), 2)?;
    expect_true(
        "all_exile",
        split.iter().all(|(_, z)| *z == ZoneKind::Exile),
    )?;
    Ok("ltb_ex".to_owned())
}

fn mut_11_ltb_bounce_returns_all_to_hand() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "A", (1, 1), &["Elk"], &[]));
    let _ = m
        .resolve_mutate(
            comp(2, "B", (3, 3), &["Cat"], &[]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    let split = m.leave_battlefield(ZoneKind::Hand);
    expect_true("all_hand", split.iter().all(|(_, z)| *z == ZoneKind::Hand))?;
    Ok("ltb_hand".to_owned())
}

fn mut_12_over_changes_top_from_human_free_to_human() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Wolf", (2, 2), &["Wolf"], &[]));
    let _ = m
        .resolve_mutate(
            comp(2, "Shifter", (3, 3), &["Human"], &[]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_true("now_human", m.top_is_human())?;
    Ok("now_human".to_owned())
}

fn mut_13_single_card_ltb_returns_one() -> Result<String, String> {
    let m = MergedPermanent::new(comp(10, "Solo", (2, 2), &["Bear"], &[]));
    expect_eq(
        "solo",
        m.leave_battlefield(ZoneKind::Graveyard),
        vec![(ObjectId(10), ZoneKind::Graveyard)],
    )?;
    Ok("solo_ltb".to_owned())
}

fn mut_14_under_preserves_top_object_id() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(10, "Base", (2, 2), &["Elk"], &[]));
    let _ = m
        .resolve_mutate(
            comp(20, "Under", (4, 4), &["Cat"], &[]),
            MutatePlacement::Under,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq("top_id", m.top().object_id, ObjectId(10))?;
    Ok("keep_id".to_owned())
}

fn mut_15_over_updates_top_object_id() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(10, "Base", (2, 2), &["Elk"], &[]));
    let _ = m
        .resolve_mutate(
            comp(20, "Over", (4, 4), &["Cat"], &[]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    expect_eq("top_id", m.top().object_id, ObjectId(20))?;
    Ok("new_id".to_owned())
}

fn mut_16_serde_roundtrip() -> Result<String, String> {
    let mut m = MergedPermanent::new(comp(1, "Elk", (2, 2), &["Elk"], &["vigilance"]));
    let _ = m
        .resolve_mutate(
            comp(2, "Cat", (3, 3), &["Cat"], &["trample"]),
            MutatePlacement::Over,
            true,
        )
        .map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&m).map_err(|e| e.to_string())?;
    let rt: MergedPermanent = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, m)?;
    Ok("serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Copy Effects, Clone Exceptions & Stack Spell Copies (16 scenarios)
// ---------------------------------------------------------------------------

fn sample_dragon() -> CopiableObject {
    CopiableObject {
        name: "Shivan Dragon".to_owned(),
        types: vec!["Creature".to_owned(), "Dragon".to_owned()],
        colors: ColorIdentity::from_color(Color::Red),
        keywords: BTreeSet::from([KeywordAbility::Flying]),
        power: 5,
        toughness: 5,
        is_legendary: true,
        is_token: false,
    }
}

fn cp_01_plain_clone_copies_all_values() -> Result<String, String> {
    let out = copy_permanent_via_layer1(
        ObjectId(2),
        PlayerId(0),
        &sample_dragon(),
        &CopyException::default(),
    );
    expect_eq("name", out.characteristics.name.as_str(), "Shivan Dragon")?;
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (5, 5),
    )?;
    expect_true(
        "fly",
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Flying),
    )?;
    expect_true("red", out.characteristics.colors.contains(Color::Red))?;
    expect_true("leg", out.is_legendary)?;
    Ok("clone_ok".to_owned())
}

fn cp_02_excludes_counters_damage_attachments() -> Result<String, String> {
    let out = copy_permanent_via_layer1(
        ObjectId(2),
        PlayerId(0),
        &sample_dragon(),
        &CopyException::default(),
    );
    expect_eq("ctr", out.copied_counters, 0)?;
    expect_eq("dmg", out.copied_damage, 0)?;
    expect_eq("att", out.copied_attachments, 0)?;
    Ok("non_copiable_0".to_owned())
}

fn cp_03_except_not_legendary() -> Result<String, String> {
    let ex = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(0), &sample_dragon(), &ex);
    expect_true("not_leg", !out.is_legendary)?;
    Ok("non_leg".to_owned())
}

fn cp_04_except_add_artifact_type() -> Result<String, String> {
    let ex = CopyException {
        add_types: vec!["Artifact".to_owned()],
        ..CopyException::default()
    };
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(0), &sample_dragon(), &ex);
    expect_true(
        "art",
        out.characteristics.types.contains(&"Artifact".to_owned()),
    )?;
    Ok("add_art".to_owned())
}

fn cp_05_except_override_name() -> Result<String, String> {
    let ex = CopyException {
        override_name: Some("Sakashima".to_owned()),
        ..CopyException::default()
    };
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(0), &sample_dragon(), &ex);
    expect_eq("name", out.characteristics.name.as_str(), "Sakashima")?;
    Ok("rename_ok".to_owned())
}

fn cp_06_except_add_keyword_haste() -> Result<String, String> {
    let ex = CopyException {
        add_keywords: BTreeSet::from([KeywordAbility::Haste]),
        ..CopyException::default()
    };
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(0), &sample_dragon(), &ex);
    expect_true(
        "haste",
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Haste),
    )?;
    expect_true(
        "fly",
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Flying),
    )?;
    Ok("add_haste".to_owned())
}

fn cp_07_add_duplicate_type_deduped() -> Result<String, String> {
    let ex = CopyException {
        add_types: vec!["Dragon".to_owned()],
        ..CopyException::default()
    };
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(0), &sample_dragon(), &ex);
    let count = out
        .characteristics
        .types
        .iter()
        .filter(|t| t.as_str() == "Dragon")
        .count();
    expect_eq("count", count, 1)?;
    Ok("dedup_type".to_owned())
}

fn cp_08_copy_token_copies_printed_values() -> Result<String, String> {
    let mut tok = sample_dragon();
    tok.is_token = true;
    tok.is_legendary = false;
    let out = copy_permanent_via_layer1(ObjectId(9), PlayerId(1), &tok, &CopyException::default());
    expect_eq("ctrl", out.characteristics.controller, PlayerId(1))?;
    expect_true("not_leg", !out.is_legendary)?;
    Ok("copy_tok".to_owned())
}

fn cp_09_stack_copy_preserves_x() -> Result<String, String> {
    let orig = StackSpellToCopy {
        original_id: ObjectId(1),
        card_def_id: CardDefId::new("fireball"),
        x_value: 7,
        targets: vec![ObjectId(50)],
    };
    let c = copy_spell_on_stack(&orig, ObjectId(2), None);
    expect_eq("x", c.x_value, 7)?;
    expect_eq("tgt", c.targets, vec![ObjectId(50)])?;
    Ok("keep_x7".to_owned())
}

fn cp_10_stack_copy_does_not_trigger_on_cast() -> Result<String, String> {
    let orig = StackSpellToCopy {
        original_id: ObjectId(1),
        card_def_id: CardDefId::new("lightning_bolt"),
        x_value: 0,
        targets: vec![ObjectId(10)],
    };
    let c = copy_spell_on_stack(&orig, ObjectId(2), None);
    expect_true("no_cast_trig", !c.triggered_on_cast)?;
    expect_true("is_copy", c.is_copy)?;
    Ok("no_cast".to_owned())
}

fn cp_11_stack_copy_can_retarget() -> Result<String, String> {
    let orig = StackSpellToCopy {
        original_id: ObjectId(1),
        card_def_id: CardDefId::new("bolt"),
        x_value: 0,
        targets: vec![ObjectId(10)],
    };
    let c = copy_spell_on_stack(&orig, ObjectId(2), Some(vec![ObjectId(20)]));
    expect_eq("new_tgt", c.targets, vec![ObjectId(20)])?;
    Ok("retarget".to_owned())
}

fn cp_12_stack_copy_gets_fresh_id() -> Result<String, String> {
    let orig = StackSpellToCopy {
        original_id: ObjectId(100),
        card_def_id: CardDefId::new("grapeshot"),
        x_value: 0,
        targets: vec![ObjectId(1)],
    };
    let c = copy_spell_on_stack(&orig, ObjectId(101), None);
    expect_eq("id", c.copy_id, ObjectId(101))?;
    Ok("fresh_id".to_owned())
}

fn cp_13_color_override_replaces_blue_clone() -> Result<String, String> {
    let out = copy_permanent_via_layer1(
        ObjectId(2),
        PlayerId(0),
        &sample_dragon(),
        &CopyException::default(),
    );
    expect_true(
        "not_blue",
        !out.characteristics.colors.contains(Color::Blue),
    )?;
    expect_true("is_red", out.characteristics.colors.contains(Color::Red))?;
    Ok("color_red".to_owned())
}

fn cp_14_copy_preserves_object_id() -> Result<String, String> {
    let out = copy_permanent_via_layer1(
        ObjectId(77),
        PlayerId(0),
        &sample_dragon(),
        &CopyException::default(),
    );
    expect_eq("oid", out.characteristics.object_id, ObjectId(77))?;
    Ok("oid_77".to_owned())
}

fn cp_15_copy_non_legendary_stays_non_legendary() -> Result<String, String> {
    let mut src = sample_dragon();
    src.is_legendary = false;
    let out = copy_permanent_via_layer1(ObjectId(5), PlayerId(0), &src, &CopyException::default());
    expect_true("not_leg", !out.is_legendary)?;
    Ok("non_leg_keep".to_owned())
}

fn cp_16_serde_roundtrip() -> Result<String, String> {
    let orig = StackSpellToCopy {
        original_id: ObjectId(1),
        card_def_id: CardDefId::new("banefire"),
        x_value: 9,
        targets: vec![ObjectId(5)],
    };
    let copy = copy_spell_on_stack(&orig, ObjectId(2), None);
    let json = serde_json::to_string(&copy).map_err(|e| e.to_string())?;
    let rt: ef_mtg_rules::CopiedStackSpell =
        serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, copy)?;
    Ok("serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Affinity / Convoke / Delve / Evoke / Overload / Die Rolls (16 scenarios)
// ---------------------------------------------------------------------------

fn mc_spec(generic: u32, colored: &[(Color, u32)]) -> AdvancedSpellCostSpec {
    let mut map = BTreeMap::new();
    for &(c, n) in colored {
        let _ = map.insert(c, n);
    }
    AdvancedSpellCostSpec {
        generic,
        colored: map,
        ..AdvancedSpellCostSpec::default()
    }
}

fn cost_01_affinity_reduces_generic_only() -> Result<String, String> {
    let mut s = mc_spec(4, &[(Color::Blue, 1)]);
    s.affinity_count = 6;
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 0)?;
    expect_eq("u", r.remaining_colored.get(&Color::Blue).copied(), Some(1))?;
    Ok("aff_floor".to_owned())
}

fn cost_02_flat_reduction_never_touches_colors() -> Result<String, String> {
    let mut s = mc_spec(1, &[(Color::Red, 2)]);
    s.flat_generic_reduction = 5;
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 0)?;
    expect_eq("r", r.remaining_colored.get(&Color::Red).copied(), Some(2))?;
    Ok("flat_floor".to_owned())
}

fn cost_03_convoke_pays_matching_color() -> Result<String, String> {
    let mut s = mc_spec(2, &[(Color::White, 2)]);
    s.convoke_taps = vec![Some(Color::White), Some(Color::White)];
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 2)?;
    expect_true("no_w", r.remaining_colored.is_empty())?;
    Ok("conv_color".to_owned())
}

fn cost_04_convoke_extra_color_pays_generic() -> Result<String, String> {
    let mut s = mc_spec(3, &[(Color::Green, 1)]);
    s.convoke_taps = vec![Some(Color::Green), Some(Color::Green), None];
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 1)?;
    expect_true("no_g", r.remaining_colored.is_empty())?;
    Ok("conv_gen".to_owned())
}

fn cost_05_convoke_unmatched_color_pays_generic() -> Result<String, String> {
    let mut s = mc_spec(2, &[(Color::Blue, 1)]);
    s.convoke_taps = vec![Some(Color::Red)];
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 1)?;
    expect_eq("u", r.remaining_colored.get(&Color::Blue).copied(), Some(1))?;
    Ok("conv_miss".to_owned())
}

fn cost_06_delve_pays_generic_only() -> Result<String, String> {
    let mut s = mc_spec(7, &[(Color::Black, 1)]);
    s.delve_exile_count = 7;
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 0)?;
    expect_eq(
        "b",
        r.remaining_colored.get(&Color::Black).copied(),
        Some(1),
    )?;
    Ok("delve_ok".to_owned())
}

fn cost_07_delve_plus_affinity_stack() -> Result<String, String> {
    let mut s = mc_spec(6, &[(Color::Blue, 1)]);
    s.affinity_count = 2;
    s.delve_exile_count = 3;
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 1)?;
    Ok("stack_red".to_owned())
}

fn cost_08_evoke_replaces_cost_and_flags_sacrifice() -> Result<String, String> {
    let mut s = mc_spec(4, &[(Color::Blue, 1)]);
    s.evoke_cost = Some((2, BTreeMap::from([(Color::Blue, 1)])));
    let r = compute_advanced_spell_cost(&s);
    expect_eq("gen", r.remaining_generic, 2)?;
    expect_true("sac", r.evoke_triggers_sacrifice)?;
    Ok("evoke_sac".to_owned())
}

fn cost_09_evoke_none_no_sacrifice() -> Result<String, String> {
    let s = mc_spec(4, &[(Color::Blue, 1)]);
    let r = compute_advanced_spell_cost(&s);
    expect_true("no_sac", !r.evoke_triggers_sacrifice)?;
    Ok("no_evoke".to_owned())
}

fn cost_10_overload_rewrites_lowercase_target() -> Result<String, String> {
    let txt = overload_rewrite_text("Destroy target artifact you don't control.", true);
    expect_eq(
        "txt",
        txt.as_str(),
        "Destroy each artifact you don't control.",
    )?;
    Ok("ovl_lo".to_owned())
}

fn cost_11_overload_rewrites_capitalized_target() -> Result<String, String> {
    let txt = overload_rewrite_text("Target creature gets +2/+0.", true);
    expect_eq("txt", txt.as_str(), "Each creature gets +2/+0.")?;
    Ok("ovl_cap".to_owned())
}

fn cost_12_overload_preserves_non_word_matches() -> Result<String, String> {
    let txt = overload_rewrite_text("Untargetable target spell.", true);
    expect_eq("txt", txt.as_str(), "Untargetable each spell.")?;
    Ok("ovl_word".to_owned())
}

fn cost_13_overload_false_leaves_text_unchanged() -> Result<String, String> {
    let txt = overload_rewrite_text("Destroy target artifact.", false);
    expect_eq("txt", txt.as_str(), "Destroy target artifact.")?;
    Ok("ovl_off".to_owned())
}

fn cost_14_die_roll_scripted_d6_d20() -> Result<String, String> {
    let mut q = WaveGDieRollQueue::new(42);
    expect_true("enq6", q.set_die_roll_result(5))?;
    expect_true("enq20", q.set_die_roll_result(19))?;
    expect_eq("d6", q.roll_d6(), 5)?;
    expect_eq("d20", q.roll_d20(), 19)?;
    Ok("die_script".to_owned())
}

fn cost_15_die_roll_clamps_bounds() -> Result<String, String> {
    let mut q = WaveGDieRollQueue::new(42);
    let _ = q.set_die_roll_results([0, 99]);
    expect_eq("lo", q.roll_d6(), 1)?;
    expect_eq("hi", q.roll_d6(), 6)?;
    Ok("die_clamp".to_owned())
}

fn cost_16_die_roll_seeded_fallback_deterministic() -> Result<String, String> {
    let mut a = WaveGDieRollQueue::new(0xCAFE_BABE);
    let mut b = WaveGDieRollQueue::new(0xCAFE_BABE);
    let ra: Vec<u32> = (0..6).map(|_| a.roll_d20()).collect();
    let rb: Vec<u32> = (0..6).map(|_| b.roll_d20()).collect();
    expect_eq("det", ra, rb)?;
    Ok("die_det".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Advanced Combat Keywords & Damage Replacement (16 scenarios)
// ---------------------------------------------------------------------------

fn atk(
    power: i32,
    kws: &[KeywordAbility],
    double_strike: bool,
    kind: DamageSourceKind,
) -> WaveGAttacker {
    WaveGAttacker {
        power,
        keywords: kws.iter().copied().collect(),
        double_strike,
        damage_kind: kind,
    }
}

fn blk(toughness: i32, marked_damage: u32, indestructible: bool) -> WaveGBlocker {
    WaveGBlocker {
        toughness,
        marked_damage,
        indestructible,
    }
}

fn cmb_01_trample_deathtouch_assigns_one_each() -> Result<String, String> {
    let a = atk(
        6,
        &[KeywordAbility::Trample, KeywordAbility::Deathtouch],
        false,
        DamageSourceKind::Normal,
    );
    let bs = [blk(5, 0, false), blk(4, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("b_dmg", s.blocker_marked_damage, vec![1, 1])?;
    expect_eq("dead", s.blockers_destroyed, vec![true, true])?;
    expect_eq("player", s.player_damage, 4)?;
    Ok("tramp_dt=4".to_owned())
}

fn cmb_02_trample_without_deathtouch_uses_toughness() -> Result<String, String> {
    let a = atk(
        6,
        &[KeywordAbility::Trample],
        false,
        DamageSourceKind::Normal,
    );
    let bs = [blk(4, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("b_dmg", s.blocker_marked_damage, vec![4])?;
    expect_eq("player", s.player_damage, 2)?;
    Ok("tramp=2".to_owned())
}

fn cmb_03_non_trample_deals_all_to_blocker() -> Result<String, String> {
    let a = atk(5, &[], false, DamageSourceKind::Normal);
    let bs = [blk(2, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("b_dmg", s.blocker_marked_damage, vec![5])?;
    expect_eq("player", s.player_damage, 0)?;
    Ok("no_tramp".to_owned())
}

fn cmb_04_first_strike_only_hits_first_step() -> Result<String, String> {
    let a = atk(
        3,
        &[KeywordAbility::FirstStrike],
        false,
        DamageSourceKind::Normal,
    );
    let fs = resolve_wave_g_strike(&a, &[], true);
    let norm = resolve_wave_g_strike(&a, &[], false);
    expect_eq("fs", fs.player_damage, 3)?;
    expect_eq("norm", norm.player_damage, 0)?;
    Ok("fs_ok".to_owned())
}

fn cmb_05_double_strike_hits_both_steps() -> Result<String, String> {
    let a = atk(3, &[], true, DamageSourceKind::Normal);
    let fs = resolve_wave_g_strike(&a, &[], true);
    let norm = resolve_wave_g_strike(&a, &[], false);
    expect_eq("fs", fs.player_damage, 3)?;
    expect_eq("norm", norm.player_damage, 3)?;
    Ok("ds_ok".to_owned())
}

fn cmb_06_lifelink_gains_total_damage_dealt() -> Result<String, String> {
    let a = atk(
        5,
        &[KeywordAbility::Lifelink, KeywordAbility::Trample],
        false,
        DamageSourceKind::Normal,
    );
    let bs = [blk(2, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("life", s.controller_life_gain, 5)?;
    Ok("ll_5".to_owned())
}

fn cmb_07_menace_rejects_single_blocker() -> Result<String, String> {
    let a = atk(
        3,
        &[KeywordAbility::Menace],
        false,
        DamageSourceKind::Normal,
    );
    let bs = [blk(2, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_true("illegal", !s.menace_legal)?;
    Ok("menace_1".to_owned())
}

fn cmb_08_menace_allows_two_or_zero_blockers() -> Result<String, String> {
    let a = atk(
        3,
        &[KeywordAbility::Menace],
        false,
        DamageSourceKind::Normal,
    );
    expect_true("zero", resolve_wave_g_strike(&a, &[], false).menace_legal)?;
    let bs = [blk(1, 0, false), blk(1, 0, false)];
    expect_true("two", resolve_wave_g_strike(&a, &bs, false).menace_legal)?;
    Ok("menace_ok".to_owned())
}

fn cmb_09_indestructible_survives_lethal_and_destroy() -> Result<String, String> {
    expect_true(
        "dmg",
        indestructible_survives(true, DestructionEventKind::LethalDamage),
    )?;
    expect_true(
        "dest",
        indestructible_survives(true, DestructionEventKind::DestroyEffect),
    )?;
    Ok("ind_surv".to_owned())
}

fn cmb_10_indestructible_dies_to_zero_toughness_and_sacrifice() -> Result<String, String> {
    expect_true(
        "zero_t",
        !indestructible_survives(true, DestructionEventKind::ZeroToughness),
    )?;
    expect_true(
        "sac",
        !indestructible_survives(true, DestructionEventKind::Sacrifice),
    )?;
    Ok("ind_dies".to_owned())
}

fn cmb_11_wither_places_minus_counters_killing_indestructible() -> Result<String, String> {
    let a = atk(3, &[], false, DamageSourceKind::Wither);
    let bs = [blk(3, 0, true)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("ctrs", s.blocker_minus_counters, vec![3])?;
    expect_eq("dead", s.blockers_destroyed, vec![true])?;
    Ok("wither_kill".to_owned())
}

fn cmb_12_infect_deals_poison_to_player() -> Result<String, String> {
    let a = atk(4, &[], false, DamageSourceKind::Infect);
    let s = resolve_wave_g_strike(&a, &[], false);
    expect_eq("player", s.player_damage, 0)?;
    expect_eq("poison", s.poison_counters, 4)?;
    Ok("infect_p4".to_owned())
}

fn cmb_13_infect_trample_deathtouch_combo() -> Result<String, String> {
    let a = atk(
        4,
        &[KeywordAbility::Trample, KeywordAbility::Deathtouch],
        false,
        DamageSourceKind::Infect,
    );
    let bs = [blk(5, 0, false)];
    let s = resolve_wave_g_strike(&a, &bs, false);
    expect_eq("ctrs", s.blocker_minus_counters, vec![1])?;
    expect_eq("poison", s.poison_counters, 3)?;
    Ok("inf_tr_dt".to_owned())
}

fn cmb_14_damage_replacement_prevent_then_double() -> Result<String, String> {
    let d = apply_defender_damage_replacements(
        5,
        &[
            DefenderDamageReplacement::Prevent(2),
            DefenderDamageReplacement::Double,
        ],
    );
    expect_eq("dmg", d, 6)?;
    Ok("prev_dbl=6".to_owned())
}

fn cmb_15_damage_replacement_double_then_prevent() -> Result<String, String> {
    let d = apply_defender_damage_replacements(
        5,
        &[
            DefenderDamageReplacement::Double,
            DefenderDamageReplacement::Prevent(2),
        ],
    );
    expect_eq("dmg", d, 8)?;
    Ok("dbl_prev=8".to_owned())
}

fn cmb_16_damage_replacement_add_and_floor_zero() -> Result<String, String> {
    let d = apply_defender_damage_replacements(
        2,
        &[
            DefenderDamageReplacement::Add(1),
            DefenderDamageReplacement::Prevent(10),
        ],
    );
    expect_eq("dmg", d, 0)?;
    Ok("floor_0".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Mutate (16)
        ParityCase {
            id: "mut-01",
            category: "mutate",
            run: mut_01_over_replaces_top_characteristics,
        },
        ParityCase {
            id: "mut-02",
            category: "mutate",
            run: mut_02_under_keeps_top_characteristics,
        },
        ParityCase {
            id: "mut-03",
            category: "mutate",
            run: mut_03_merges_abilities_from_both_over,
        },
        ParityCase {
            id: "mut-04",
            category: "mutate",
            run: mut_04_merges_abilities_from_both_under,
        },
        ParityCase {
            id: "mut-05",
            category: "mutate",
            run: mut_05_rejects_human_target,
        },
        ParityCase {
            id: "mut-06",
            category: "mutate",
            run: mut_06_human_case_insensitive,
        },
        ParityCase {
            id: "mut-07",
            category: "mutate",
            run: mut_07_missing_target_resolves_separately,
        },
        ParityCase {
            id: "mut-08",
            category: "mutate",
            run: mut_08_triple_stack_preserves_order,
        },
        ParityCase {
            id: "mut-09",
            category: "mutate",
            run: mut_09_ltb_graveyard_splits_all_cards,
        },
        ParityCase {
            id: "mut-10",
            category: "mutate",
            run: mut_10_ltb_exile_splits_all_cards,
        },
        ParityCase {
            id: "mut-11",
            category: "mutate",
            run: mut_11_ltb_bounce_returns_all_to_hand,
        },
        ParityCase {
            id: "mut-12",
            category: "mutate",
            run: mut_12_over_changes_top_from_human_free_to_human,
        },
        ParityCase {
            id: "mut-13",
            category: "mutate",
            run: mut_13_single_card_ltb_returns_one,
        },
        ParityCase {
            id: "mut-14",
            category: "mutate",
            run: mut_14_under_preserves_top_object_id,
        },
        ParityCase {
            id: "mut-15",
            category: "mutate",
            run: mut_15_over_updates_top_object_id,
        },
        ParityCase {
            id: "mut-16",
            category: "mutate",
            run: mut_16_serde_roundtrip,
        },
        // Copy (16)
        ParityCase {
            id: "cp-01",
            category: "copy",
            run: cp_01_plain_clone_copies_all_values,
        },
        ParityCase {
            id: "cp-02",
            category: "copy",
            run: cp_02_excludes_counters_damage_attachments,
        },
        ParityCase {
            id: "cp-03",
            category: "copy",
            run: cp_03_except_not_legendary,
        },
        ParityCase {
            id: "cp-04",
            category: "copy",
            run: cp_04_except_add_artifact_type,
        },
        ParityCase {
            id: "cp-05",
            category: "copy",
            run: cp_05_except_override_name,
        },
        ParityCase {
            id: "cp-06",
            category: "copy",
            run: cp_06_except_add_keyword_haste,
        },
        ParityCase {
            id: "cp-07",
            category: "copy",
            run: cp_07_add_duplicate_type_deduped,
        },
        ParityCase {
            id: "cp-08",
            category: "copy",
            run: cp_08_copy_token_copies_printed_values,
        },
        ParityCase {
            id: "cp-09",
            category: "copy",
            run: cp_09_stack_copy_preserves_x,
        },
        ParityCase {
            id: "cp-10",
            category: "copy",
            run: cp_10_stack_copy_does_not_trigger_on_cast,
        },
        ParityCase {
            id: "cp-11",
            category: "copy",
            run: cp_11_stack_copy_can_retarget,
        },
        ParityCase {
            id: "cp-12",
            category: "copy",
            run: cp_12_stack_copy_gets_fresh_id,
        },
        ParityCase {
            id: "cp-13",
            category: "copy",
            run: cp_13_color_override_replaces_blue_clone,
        },
        ParityCase {
            id: "cp-14",
            category: "copy",
            run: cp_14_copy_preserves_object_id,
        },
        ParityCase {
            id: "cp-15",
            category: "copy",
            run: cp_15_copy_non_legendary_stays_non_legendary,
        },
        ParityCase {
            id: "cp-16",
            category: "copy",
            run: cp_16_serde_roundtrip,
        },
        // Cost / Die rolls (16)
        ParityCase {
            id: "cost-01",
            category: "cost_die",
            run: cost_01_affinity_reduces_generic_only,
        },
        ParityCase {
            id: "cost-02",
            category: "cost_die",
            run: cost_02_flat_reduction_never_touches_colors,
        },
        ParityCase {
            id: "cost-03",
            category: "cost_die",
            run: cost_03_convoke_pays_matching_color,
        },
        ParityCase {
            id: "cost-04",
            category: "cost_die",
            run: cost_04_convoke_extra_color_pays_generic,
        },
        ParityCase {
            id: "cost-05",
            category: "cost_die",
            run: cost_05_convoke_unmatched_color_pays_generic,
        },
        ParityCase {
            id: "cost-06",
            category: "cost_die",
            run: cost_06_delve_pays_generic_only,
        },
        ParityCase {
            id: "cost-07",
            category: "cost_die",
            run: cost_07_delve_plus_affinity_stack,
        },
        ParityCase {
            id: "cost-08",
            category: "cost_die",
            run: cost_08_evoke_replaces_cost_and_flags_sacrifice,
        },
        ParityCase {
            id: "cost-09",
            category: "cost_die",
            run: cost_09_evoke_none_no_sacrifice,
        },
        ParityCase {
            id: "cost-10",
            category: "cost_die",
            run: cost_10_overload_rewrites_lowercase_target,
        },
        ParityCase {
            id: "cost-11",
            category: "cost_die",
            run: cost_11_overload_rewrites_capitalized_target,
        },
        ParityCase {
            id: "cost-12",
            category: "cost_die",
            run: cost_12_overload_preserves_non_word_matches,
        },
        ParityCase {
            id: "cost-13",
            category: "cost_die",
            run: cost_13_overload_false_leaves_text_unchanged,
        },
        ParityCase {
            id: "cost-14",
            category: "cost_die",
            run: cost_14_die_roll_scripted_d6_d20,
        },
        ParityCase {
            id: "cost-15",
            category: "cost_die",
            run: cost_15_die_roll_clamps_bounds,
        },
        ParityCase {
            id: "cost-16",
            category: "cost_die",
            run: cost_16_die_roll_seeded_fallback_deterministic,
        },
        // Combat (16)
        ParityCase {
            id: "cmb-01",
            category: "combat",
            run: cmb_01_trample_deathtouch_assigns_one_each,
        },
        ParityCase {
            id: "cmb-02",
            category: "combat",
            run: cmb_02_trample_without_deathtouch_uses_toughness,
        },
        ParityCase {
            id: "cmb-03",
            category: "combat",
            run: cmb_03_non_trample_deals_all_to_blocker,
        },
        ParityCase {
            id: "cmb-04",
            category: "combat",
            run: cmb_04_first_strike_only_hits_first_step,
        },
        ParityCase {
            id: "cmb-05",
            category: "combat",
            run: cmb_05_double_strike_hits_both_steps,
        },
        ParityCase {
            id: "cmb-06",
            category: "combat",
            run: cmb_06_lifelink_gains_total_damage_dealt,
        },
        ParityCase {
            id: "cmb-07",
            category: "combat",
            run: cmb_07_menace_rejects_single_blocker,
        },
        ParityCase {
            id: "cmb-08",
            category: "combat",
            run: cmb_08_menace_allows_two_or_zero_blockers,
        },
        ParityCase {
            id: "cmb-09",
            category: "combat",
            run: cmb_09_indestructible_survives_lethal_and_destroy,
        },
        ParityCase {
            id: "cmb-10",
            category: "combat",
            run: cmb_10_indestructible_dies_to_zero_toughness_and_sacrifice,
        },
        ParityCase {
            id: "cmb-11",
            category: "combat",
            run: cmb_11_wither_places_minus_counters_killing_indestructible,
        },
        ParityCase {
            id: "cmb-12",
            category: "combat",
            run: cmb_12_infect_deals_poison_to_player,
        },
        ParityCase {
            id: "cmb-13",
            category: "combat",
            run: cmb_13_infect_trample_deathtouch_combo,
        },
        ParityCase {
            id: "cmb-14",
            category: "combat",
            run: cmb_14_damage_replacement_prevent_then_double,
        },
        ParityCase {
            id: "cmb-15",
            category: "combat",
            run: cmb_15_damage_replacement_double_then_prevent,
        },
        ParityCase {
            id: "cmb-16",
            category: "combat",
            run: cmb_16_damage_replacement_add_and_floor_zero,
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
fn g159_mechanics_g_64_parity_scenarios_pass_deterministically() {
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
        "G159_2_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g159_mechanics_g_negative_mismatch_diagnostics_fail_loudly() {
    let mut m = MergedPermanent::new(comp(1, "Guard", (1, 1), &["Human"], &[]));
    let bad = m.resolve_mutate(
        comp(2, "Cat", (3, 3), &["Cat"], &[]),
        MutatePlacement::Over,
        true,
    );
    let e1 = expect_true("human_mutate_should_fail", bad.is_ok()).unwrap_err();
    assert!(e1.contains("MISMATCH[human_mutate_should_fail]"));

    let e2 = expect_eq(
        "ovl",
        overload_rewrite_text("target", true),
        "target".to_owned(),
    )
    .unwrap_err();
    assert!(e2.contains("MISMATCH[ovl]"));

    let e3 = expect_true(
        "ind_zero_t_should_die",
        indestructible_survives(true, DestructionEventKind::ZeroToughness),
    )
    .unwrap_err();
    assert!(e3.contains("MISMATCH[ind_zero_t_should_die]"));
}
