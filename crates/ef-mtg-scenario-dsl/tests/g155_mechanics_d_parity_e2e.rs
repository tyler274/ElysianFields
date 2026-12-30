#![forbid(unsafe_code)]
//! Wave G155.2 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Equipment / Aura attachment validation, CR 301.5c detachment, and CR 704.5m-n SBAs
//! - Daybound / Nightbound global daytime transitions and transform sync (CR 702.145 / 730)
//! - X-spells, kicker/multikicker, alternate costs, cost reduction, and CR 202.3e mana value
//! - Concede and multiplayer loss cleanup (CR 104.3a / CR 800.4)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::g155_attachments_daynight_xspells::{
    AlternateCostKind, AttachHostSpec, AttachmentSbaInput, DayNightController, EquipError,
    EquipTimingContext, HostBlockReason, SpellCostSpec, attach_aura_checked,
    attach_equipment_checked, compute_spell_cost, concede_player,
    evaluate_and_apply_attachment_sbas, is_attached_to,
};
use ef_mtg_rules::zones::AttachmentRegistry;
use ef_mtg_rules::{
    AbilityId, CardDefId, Color, DayNightState, FormatRules, GameState, LossReason, ManaCost,
    ManaSymbol, ObjectId, PermanentState, PlayerId, PlayerStatus, Stack, StackItem, StackItemKind,
    TapState, TurnOrder,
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

fn sorcery_ctx(player: PlayerId, equipment_is_creature: bool) -> EquipTimingContext {
    EquipTimingContext {
        actor: player,
        active_player: player,
        equipment_controller: player,
        sorcery_speed: true,
        equipment_is_creature,
    }
}

fn valid_creature_host(host_id: ObjectId) -> AttachHostSpec {
    AttachHostSpec {
        host_id,
        exists: true,
        is_creature: true,
        blocked_by_warding: HostBlockReason::None,
    }
}

fn insert_perm(
    gs: &mut GameState,
    id: u64,
    def: &str,
    owner: PlayerId,
    controller: PlayerId,
    is_creature: bool,
) -> ObjectId {
    let oid = ObjectId(id);
    let _ = gs.permanents.insert(
        oid,
        PermanentState {
            object_id: oid,
            card_def_id: CardDefId::new(def),
            controller,
            owner,
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature,
        },
    );
    oid
}

fn push_stack_spell(stack: &mut Stack, id: u64, controller: PlayerId, def: &str) {
    stack.push(StackItem {
        id: ObjectId(id),
        kind: StackItemKind::Spell {
            object_id: ObjectId(id),
            controller,
            card_def_id: CardDefId::new(def),
        },
    });
}

fn push_stack_trigger(stack: &mut Stack, id: u64, controller: PlayerId, ab: u64) {
    stack.push(StackItem {
        id: ObjectId(id),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(id),
            controller,
            ability_id: AbilityId(ab),
        },
    });
}

// ---------------------------------------------------------------------------
// 1. Attachments, Equip & SBA Unattach (16 scenarios)
// ---------------------------------------------------------------------------

fn att_01_equip_valid_creature() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let p0 = PlayerId(0);
    attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(p0, false),
        valid_creature_host(ObjectId(2)),
    )
    .map_err(|e| e.to_string())?;
    expect_true("attached", is_attached_to(&reg, ObjectId(1), ObjectId(2)))?;
    Ok("eq_attached".to_owned())
}

fn att_02_equip_moves_between_hosts() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let p0 = PlayerId(0);
    attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(p0, false),
        valid_creature_host(ObjectId(2)),
    )
    .map_err(|e| e.to_string())?;
    attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(p0, false),
        valid_creature_host(ObjectId(3)),
    )
    .map_err(|e| e.to_string())?;
    expect_true(
        "old_detached",
        !is_attached_to(&reg, ObjectId(1), ObjectId(2)),
    )?;
    expect_true(
        "new_attached",
        is_attached_to(&reg, ObjectId(1), ObjectId(3)),
    )?;
    Ok("eq_moved".to_owned())
}

fn att_03_equip_rejects_non_controller() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut ctx = sorcery_ctx(PlayerId(0), false);
    ctx.actor = PlayerId(1);
    let err =
        attach_equipment_checked(&mut reg, ObjectId(1), ctx, valid_creature_host(ObjectId(2)))
            .unwrap_err();
    expect_eq(
        "err",
        err,
        EquipError::NotController {
            equipment_id: ObjectId(1),
            controller: PlayerId(0),
            actor: PlayerId(1),
        },
    )?;
    Ok("not_ctrl".to_owned())
}

fn att_04_equip_rejects_instant_speed() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut ctx = sorcery_ctx(PlayerId(0), false);
    ctx.sorcery_speed = false;
    let err =
        attach_equipment_checked(&mut reg, ObjectId(1), ctx, valid_creature_host(ObjectId(2)))
            .unwrap_err();
    expect_eq(
        "err",
        err,
        EquipError::NotSorcerySpeed {
            equipment_id: ObjectId(1),
        },
    )?;
    Ok("not_sorcery".to_owned())
}

fn att_05_equip_rejects_opponents_turn() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut ctx = sorcery_ctx(PlayerId(0), false);
    ctx.active_player = PlayerId(1);
    let err =
        attach_equipment_checked(&mut reg, ObjectId(1), ctx, valid_creature_host(ObjectId(2)))
            .unwrap_err();
    expect_eq(
        "err",
        err,
        EquipError::NotSorcerySpeed {
            equipment_id: ObjectId(1),
        },
    )?;
    Ok("opp_turn".to_owned())
}

fn att_06_equip_rejects_equipment_is_creature() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let err = attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(PlayerId(0), true),
        valid_creature_host(ObjectId(2)),
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        EquipError::EquipmentIsCreature {
            equipment_id: ObjectId(1),
        },
    )?;
    Ok("eq_creature".to_owned())
}

fn att_07_equip_rejects_non_creature_host() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut host = valid_creature_host(ObjectId(2));
    host.is_creature = false;
    let err =
        attach_equipment_checked(&mut reg, ObjectId(1), sorcery_ctx(PlayerId(0), false), host)
            .unwrap_err();
    expect_eq(
        "err",
        err,
        EquipError::HostNotCreature {
            host_id: ObjectId(2),
        },
    )?;
    Ok("host_not_cre".to_owned())
}

fn att_08_equip_rejects_shroud_and_protection() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut shroud = valid_creature_host(ObjectId(2));
    shroud.blocked_by_warding = HostBlockReason::Shroud;
    let e1 = attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(PlayerId(0), false),
        shroud,
    )
    .unwrap_err();
    expect_eq(
        "shroud",
        e1,
        EquipError::HostBlocked {
            host_id: ObjectId(2),
            reason: HostBlockReason::Shroud,
        },
    )?;

    let mut prot = valid_creature_host(ObjectId(2));
    prot.blocked_by_warding = HostBlockReason::ProtectionFromSource;
    let e2 = attach_equipment_checked(&mut reg, ObjectId(1), sorcery_ctx(PlayerId(0), false), prot)
        .unwrap_err();
    expect_eq(
        "prot",
        e2,
        EquipError::HostBlocked {
            host_id: ObjectId(2),
            reason: HostBlockReason::ProtectionFromSource,
        },
    )?;
    Ok("ward_ok".to_owned())
}

fn att_09_equip_rejects_self_attach_and_missing_host() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let e1 = attach_equipment_checked(
        &mut reg,
        ObjectId(5),
        sorcery_ctx(PlayerId(0), false),
        valid_creature_host(ObjectId(5)),
    )
    .unwrap_err();
    expect_eq(
        "self",
        e1,
        EquipError::SelfAttachment {
            object_id: ObjectId(5),
        },
    )?;
    let mut missing = valid_creature_host(ObjectId(6));
    missing.exists = false;
    let e2 = attach_equipment_checked(
        &mut reg,
        ObjectId(5),
        sorcery_ctx(PlayerId(0), false),
        missing,
    )
    .unwrap_err();
    expect_eq(
        "missing",
        e2,
        EquipError::HostMissing {
            host_id: ObjectId(6),
        },
    )?;
    Ok("self_miss".to_owned())
}

fn att_10_aura_attaches_to_non_creature_host() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    let mut land = valid_creature_host(ObjectId(9));
    land.is_creature = false;
    attach_aura_checked(&mut reg, ObjectId(8), land).map_err(|e| e.to_string())?;
    expect_true("aura_land", is_attached_to(&reg, ObjectId(8), ObjectId(9)))?;
    Ok("aura_land_ok".to_owned())
}

fn att_11_aura_sba_graveyard_when_host_leaves() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_aura_checked(&mut reg, ObjectId(10), valid_creature_host(ObjectId(20)))
        .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(10)]),
        valid_hosts: BTreeSet::new(),
        creature_hosts: BTreeSet::new(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
        creature_equipments: BTreeSet::new(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_eq("aura_gy", out.auras_to_graveyard, vec![ObjectId(10)])?;
    expect_true(
        "detached",
        !is_attached_to(&reg, ObjectId(10), ObjectId(20)),
    )?;
    Ok("aura_gy".to_owned())
}

fn att_12_equipment_sba_stays_on_battlefield_when_host_leaves() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_equipment_checked(
        &mut reg,
        ObjectId(11),
        sorcery_ctx(PlayerId(0), false),
        valid_creature_host(ObjectId(21)),
    )
    .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(11)]),
        valid_hosts: BTreeSet::new(),
        creature_hosts: BTreeSet::new(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
        creature_equipments: BTreeSet::new(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_true("no_gy", out.auras_to_graveyard.is_empty())?;
    expect_eq(
        "eq_stays",
        out.equipments_remaining_on_battlefield,
        vec![ObjectId(11)],
    )?;
    expect_true(
        "detached",
        !is_attached_to(&reg, ObjectId(11), ObjectId(21)),
    )?;
    Ok("eq_stays".to_owned())
}

fn att_13_equipment_detaches_when_host_stops_being_creature() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_equipment_checked(
        &mut reg,
        ObjectId(12),
        sorcery_ctx(PlayerId(0), false),
        valid_creature_host(ObjectId(22)),
    )
    .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(12)]),
        valid_hosts: BTreeSet::from([ObjectId(22)]),
        creature_hosts: BTreeSet::new(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
        creature_equipments: BTreeSet::new(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_eq(
        "eq_detached",
        out.equipments_remaining_on_battlefield,
        vec![ObjectId(12)],
    )?;
    Ok("host_unanim".to_owned())
}

fn att_14_equipment_detaches_when_it_becomes_creature_cr301_5c() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_equipment_checked(
        &mut reg,
        ObjectId(13),
        sorcery_ctx(PlayerId(0), false),
        valid_creature_host(ObjectId(23)),
    )
    .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(13)]),
        valid_hosts: BTreeSet::from([ObjectId(23)]),
        creature_hosts: BTreeSet::from([ObjectId(23)]),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
        creature_equipments: BTreeSet::from([ObjectId(13)]),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_eq(
        "eq_detached",
        out.equipments_remaining_on_battlefield,
        vec![ObjectId(13)],
    )?;
    expect_true(
        "unattached",
        !is_attached_to(&reg, ObjectId(13), ObjectId(23)),
    )?;
    Ok("eq_anim".to_owned())
}

fn att_15_aura_protection_sba_moves_to_graveyard() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_aura_checked(&mut reg, ObjectId(14), valid_creature_host(ObjectId(24)))
        .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(14)]),
        valid_hosts: BTreeSet::from([ObjectId(24)]),
        creature_hosts: BTreeSet::from([ObjectId(24)]),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::from([ObjectId(14)]),
        creature_equipments: BTreeSet::new(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_eq("aura_gy", out.auras_to_graveyard, vec![ObjectId(14)])?;
    Ok("aura_prot_gy".to_owned())
}

fn att_16_phased_out_host_detaches_aura_without_graveyard() -> Result<String, String> {
    let mut reg = AttachmentRegistry::new();
    attach_aura_checked(&mut reg, ObjectId(15), valid_creature_host(ObjectId(25)))
        .map_err(|e| e.to_string())?;
    let input = AttachmentSbaInput {
        present_attachments: BTreeSet::from([ObjectId(15)]),
        valid_hosts: BTreeSet::from([ObjectId(25)]),
        creature_hosts: BTreeSet::from([ObjectId(25)]),
        phased_out_hosts: BTreeSet::from([ObjectId(25)]),
        protected_attachments: BTreeSet::new(),
        creature_equipments: BTreeSet::new(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    expect_true("no_gy", out.auras_to_graveyard.is_empty())?;
    expect_eq("detached_count", out.detached_sbas.len(), 1)?;
    Ok("phased_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Daybound / Nightbound & Daytime Transitions (16 scenarios)
// ---------------------------------------------------------------------------

fn dn_01_starts_neither() -> Result<String, String> {
    let dn = DayNightController::new();
    expect_eq("state", dn.state(), DayNightState::Neither)?;
    Ok("neither".to_owned())
}

fn dn_02_set_daytime() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let out = dn.set_daytime();
    expect_eq("next", out.next, DayNightState::Day)?;
    expect_true("changed", out.changed)?;
    Ok("day".to_owned())
}

fn dn_03_set_nighttime() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let out = dn.set_nighttime();
    expect_eq("next", out.next, DayNightState::Night)?;
    expect_true("changed", out.changed)?;
    Ok("night".to_owned())
}

fn dn_04_neither_stays_neither_on_turn_pass() -> Result<String, String> {
    let mut dn = DayNightController::new();
    dn.record_spells_cast(0);
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Neither)?;
    expect_true("unchanged", !out.changed)?;
    Ok("stay_neither".to_owned())
}

fn dn_05_day_zero_spells_becomes_night() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Night)?;
    expect_true("changed", out.changed)?;
    Ok("day_to_night".to_owned())
}

fn dn_06_day_one_spell_stays_day() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    dn.record_spells_cast(1);
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Day)?;
    expect_true("unchanged", !out.changed)?;
    Ok("day_stays_1".to_owned())
}

fn dn_07_day_three_spells_stays_day() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    dn.record_spells_cast(3);
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Day)?;
    Ok("day_stays_3".to_owned())
}

fn dn_08_night_zero_spells_stays_night() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Night)?;
    expect_true("unchanged", !out.changed)?;
    Ok("night_stays_0".to_owned())
}

fn dn_09_night_one_spell_stays_night() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.record_spells_cast(1);
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Night)?;
    Ok("night_stays_1".to_owned())
}

fn dn_10_night_two_spells_becomes_day() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.record_spells_cast(2);
    let out = dn.advance_turn_check();
    expect_eq("next", out.next, DayNightState::Day)?;
    expect_true("changed", out.changed)?;
    Ok("night_to_day".to_owned())
}

fn dn_11_spell_counter_resets_after_turn_check() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    dn.record_spells_cast(2);
    let _ = dn.advance_turn_check();
    expect_eq("reset", dn.spells_cast_this_turn(), 0)?;
    let out = dn.advance_turn_check();
    expect_eq("now_night", out.next, DayNightState::Night)?;
    Ok("reset_ok".to_owned())
}

fn dn_12_permanent_syncs_to_night_on_register() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.register_permanent(ObjectId(50));
    expect_eq("night_face", dn.is_night_face(ObjectId(50)), Some(true))?;
    Ok("reg_night".to_owned())
}

fn dn_13_permanent_transforms_day_to_night() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    dn.register_permanent(ObjectId(51));
    let out = dn.advance_turn_check();
    expect_eq("transformed", out.transformed_objects, vec![ObjectId(51)])?;
    expect_eq("night_face", dn.is_night_face(ObjectId(51)), Some(true))?;
    Ok("tx_night".to_owned())
}

fn dn_14_multiple_permanents_transform_together() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.register_permanent(ObjectId(60));
    dn.register_permanent(ObjectId(61));
    dn.record_spells_cast(2);
    let out = dn.advance_turn_check();
    expect_eq(
        "tx_both",
        out.transformed_objects,
        vec![ObjectId(60), ObjectId(61)],
    )?;
    expect_eq("f60", dn.is_night_face(ObjectId(60)), Some(false))?;
    expect_eq("f61", dn.is_night_face(ObjectId(61)), Some(false))?;
    Ok("tx_2".to_owned())
}

fn dn_15_setting_same_state_does_not_retransform() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    dn.register_permanent(ObjectId(70));
    let out = dn.set_daytime();
    expect_true("unchanged", !out.changed)?;
    expect_true("no_tx", out.transformed_objects.is_empty())?;
    Ok("idempotent".to_owned())
}

fn dn_16_serde_roundtrip() -> Result<String, String> {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.register_permanent(ObjectId(80));
    dn.record_spells_cast(1);
    let json = serde_json::to_string(&dn).map_err(|e| e.to_string())?;
    let rt: DayNightController = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, dn)?;
    Ok("serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 3. X-Spells, Kicker, Alternate Costs & Cost Reduction (16 scenarios)
// ---------------------------------------------------------------------------

fn mc(syms: Vec<ManaSymbol>) -> ManaCost {
    ManaCost::new(syms)
}

fn cost_01_plain_spell() -> Result<String, String> {
    let spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
    ]));
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 2)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 3)?;
    expect_eq("mv_off", out.mana_value_off_stack, 3)?;
    Ok("plain=3".to_owned())
}

fn cost_02_x_spell_stack_vs_off_stack_mv() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::VariableX,
        ManaSymbol::Colored(Color::Red),
    ]));
    spec.x_value = 5;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 5)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 6)?;
    expect_eq("mv_off", out.mana_value_off_stack, 1)?;
    Ok("x5=6/1".to_owned())
}

fn cost_03_double_x_spell() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![ManaSymbol::VariableX, ManaSymbol::VariableX]));
    spec.x_value = 3;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 6)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 6)?;
    expect_eq("mv_off", out.mana_value_off_stack, 0)?;
    Ok("xx3=6/0".to_owned())
}

fn cost_04_x_equals_zero() -> Result<String, String> {
    let spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::VariableX,
        ManaSymbol::Colored(Color::Green),
    ]));
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 0)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 1)?;
    Ok("x0=1".to_owned())
}

fn cost_05_kicker_adds_cost_not_mv() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Green),
    ]));
    spec.kicker_cost = Some(mc(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Red),
    ]));
    spec.kicker_count = 1;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 3)?;
    expect_eq("g", out.colored_counts.get(&Color::Green).copied(), Some(1))?;
    expect_eq("r", out.colored_counts.get(&Color::Red).copied(), Some(1))?;
    expect_eq("mv_stack", out.mana_value_on_stack, 2)?;
    Ok("kicked=3GR".to_owned())
}

fn cost_06_multikicker_multiplies_cost() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![ManaSymbol::Colored(Color::Blue)]));
    spec.kicker_cost = Some(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]));
    spec.kicker_count = 3;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 3)?;
    expect_eq("u", out.colored_counts.get(&Color::Blue).copied(), Some(4))?;
    expect_eq("mv_stack", out.mana_value_on_stack, 1)?;
    Ok("mk3=3UUUU".to_owned())
}

fn cost_07_kicker_count_zero_ignored() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![ManaSymbol::Generic(2)]));
    spec.kicker_cost = Some(mc(vec![ManaSymbol::Generic(4)]));
    spec.kicker_count = 0;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 2)?;
    Ok("unkicked".to_owned())
}

fn cost_08_evoke_replaces_base_keeps_mv() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(4),
        ManaSymbol::Colored(Color::Blue),
    ]));
    spec.alternate_cost = Some(AlternateCostKind::Evoke(mc(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
    ])));
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 2)?;
    expect_true("used_alt", out.used_alternate_cost)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 5)?;
    Ok("evoke=2U".to_owned())
}

fn cost_09_dash_replaces_base() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Red),
    ]));
    spec.alternate_cost = Some(AlternateCostKind::Dash(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Red),
    ])));
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 1)?;
    expect_true("used_alt", out.used_alternate_cost)?;
    Ok("dash=1R".to_owned())
}

fn cost_10_free_cast_zeroes_base() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(6),
        ManaSymbol::Colored(Color::Black),
        ManaSymbol::Colored(Color::Black),
    ]));
    spec.alternate_cost = Some(AlternateCostKind::FreeCast);
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 0)?;
    expect_true("no_colors", out.colored_counts.is_empty())?;
    expect_eq("mv_stack", out.mana_value_on_stack, 8)?;
    Ok("free=0".to_owned())
}

fn cost_11_generic_reduction_reduces_generic_only() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(3),
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::White),
    ]));
    spec.generic_reduction = 2;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 1)?;
    expect_eq("w", out.colored_counts.get(&Color::White).copied(), Some(2))?;
    Ok("red=1WW".to_owned())
}

fn cost_12_generic_reduction_floors_at_zero_keeps_colors() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Colorless,
    ]));
    spec.generic_reduction = 10;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 0)?;
    expect_eq("u", out.colored_counts.get(&Color::Blue).copied(), Some(1))?;
    expect_eq("c", out.colorless_count, 1)?;
    Ok("floor=UC".to_owned())
}

fn cost_13_reduction_applies_after_tax() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Red),
    ]));
    spec.additional_generic = 2;
    spec.generic_reduction = 2;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 1)?;
    Ok("tax_red=1R".to_owned())
}

fn cost_14_free_cast_plus_commander_tax() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(4),
        ManaSymbol::Colored(Color::Green),
    ]));
    spec.alternate_cost = Some(AlternateCostKind::FreeCast);
    spec.additional_generic = 2;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 2)?;
    expect_true("no_colors", out.colored_counts.is_empty())?;
    Ok("free_tax=2".to_owned())
}

fn cost_15_hybrid_and_phyrexian_preserved() -> Result<String, String> {
    let spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Phyrexian(Color::Black),
    ]));
    let out = compute_spell_cost(&spec);
    expect_eq("mv", out.mana_value_on_stack, 2)?;
    expect_eq("syms", out.payable_cost.symbols.len(), 2)?;
    Ok("hyb_phyx".to_owned())
}

fn cost_16_x_spell_with_generic_reduction() -> Result<String, String> {
    let mut spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::VariableX,
        ManaSymbol::Colored(Color::Red),
    ]));
    spec.x_value = 4;
    spec.generic_reduction = 1;
    let out = compute_spell_cost(&spec);
    expect_eq("gen", out.total_generic, 3)?;
    expect_eq("mv_stack", out.mana_value_on_stack, 5)?;
    Ok("x4_red1=3R".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Concede & Multiplayer Loss Cleanup (16 scenarios)
// ---------------------------------------------------------------------------

fn pod4_state() -> (GameState, Stack, TurnOrder) {
    let players = vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];
    let gs = GameState::new_game(FormatRules::Commander, players.clone()).expect("4p cmd");
    let to = TurnOrder::new(players).expect("4p to");
    (gs, Stack::new(), to)
}

fn conc_01_marks_player_lost_conceded() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_eq(
        "status",
        gs.players.get(&PlayerId(1)).expect("p1").status,
        PlayerStatus::Lost(LossReason::Conceded),
    )?;
    expect_true("elim", to.is_eliminated(PlayerId(1)))?;
    Ok("lost_conc".to_owned())
}

fn conc_02_removes_owned_permanents() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let a = insert_perm(&mut gs, 1, "a", PlayerId(1), PlayerId(1), true);
    let b = insert_perm(&mut gs, 2, "b", PlayerId(1), PlayerId(1), false);
    let c = insert_perm(&mut gs, 3, "c", PlayerId(0), PlayerId(0), true);
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_eq("removed", out.removed_owned_permanents, vec![a, b])?;
    expect_true("a_gone", !gs.permanents.contains_key(&a))?;
    expect_true("b_gone", !gs.permanents.contains_key(&b))?;
    expect_true("c_stays", gs.permanents.contains_key(&c))?;
    Ok("owned_rm".to_owned())
}

fn conc_03_reverts_stolen_permanents_to_owner() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let stolen = insert_perm(&mut gs, 10, "titan", PlayerId(0), PlayerId(1), true);
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_eq(
        "reverted",
        out.reverted_to_owners,
        vec![(stolen, PlayerId(0))],
    )?;
    expect_eq(
        "new_ctrl",
        gs.permanents.get(&stolen).expect("stays").controller,
        PlayerId(0),
    )?;
    Ok("reverted_p0".to_owned())
}

fn conc_04_removes_owned_permanent_even_if_opponent_controls_it() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let loaned = insert_perm(&mut gs, 11, "gilded_drake", PlayerId(1), PlayerId(2), true);
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_eq("removed", out.removed_owned_permanents, vec![loaned])?;
    expect_true("gone", !gs.permanents.contains_key(&loaned))?;
    Ok("loaned_rm".to_owned())
}

fn conc_05_removes_stack_spells_and_triggers() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    push_stack_spell(&mut st, 100, PlayerId(0), "p0_spell");
    push_stack_spell(&mut st, 101, PlayerId(2), "p2_spell");
    push_stack_trigger(&mut st, 102, PlayerId(2), 77);
    push_stack_spell(&mut st, 103, PlayerId(3), "p3_spell");
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    expect_eq(
        "rm_stack",
        out.removed_stack_items,
        vec![ObjectId(101), ObjectId(102)],
    )?;
    let left: Vec<u64> = st.iter_top_down().map(|i| i.id.0).collect();
    expect_eq("lifo_left", left, vec![103, 100])?;
    Ok("stack_clean".to_owned())
}

fn conc_06_active_player_concede_advances_turn() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(0));
    expect_eq("next_active", out.next_active_player, Some(PlayerId(1)))?;
    expect_eq("to_active", to.active_player(), PlayerId(1))?;
    Ok("adv_p1".to_owned())
}

fn conc_07_non_active_concede_keeps_active_player() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    expect_eq("active", out.next_active_player, Some(PlayerId(0)))?;
    expect_eq("to_active", to.active_player(), PlayerId(0))?;
    Ok("keep_p0".to_owned())
}

fn conc_08_turn_rotation_skips_conceded_seat() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_eq("skip_p1", to.advance_turn(), Some(PlayerId(2)))?;
    Ok("skipped_p1".to_owned())
}

fn conc_09_detaches_attachments_on_removed_permanent() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let host = insert_perm(&mut gs, 20, "bear", PlayerId(1), PlayerId(1), true);
    let equip = insert_perm(&mut gs, 21, "sword", PlayerId(0), PlayerId(0), false);
    gs.attachments
        .attach(equip, host, ef_mtg_rules::zones::AttachmentKind::Equipment)
        .expect("attach");
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_true("unattached", gs.attachments.host_of(equip).is_none())?;
    expect_true("equip_stays", gs.permanents.contains_key(&equip))?;
    Ok("att_clean".to_owned())
}

fn conc_10_apnap_order_excludes_conceded_players() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(3));
    expect_eq("apnap", to.apnap_order(), vec![PlayerId(0), PlayerId(2)])?;
    Ok("apnap_02".to_owned())
}

fn conc_11_all_others_concede_leaves_single_winner() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(3));
    expect_eq("survivor", to.apnap_order(), vec![PlayerId(0)])?;
    Ok("winner_p0".to_owned())
}

fn conc_12_last_player_concede_returns_none() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(3));
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(0));
    expect_eq("none_left", out.next_active_player, None)?;
    Ok("all_gone".to_owned())
}

fn conc_13_concede_clears_attacking_blitzed_markers() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let oid = insert_perm(&mut gs, 30, "raider", PlayerId(1), PlayerId(1), true);
    let _ = gs.attacking_objects.insert(oid);
    let _ = gs
        .blitzed
        .insert(oid, ef_mtg_rules::BlitzedMarker::new(PlayerId(1)));
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    expect_true("no_atk", !gs.attacking_objects.contains(&oid))?;
    expect_true("no_blitz", !gs.blitzed.contains_key(&oid))?;
    Ok("markers_clean".to_owned())
}

fn conc_14_concede_idempotent_on_empty_board() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let first = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    let second = concede_player(&mut gs, &mut st, &mut to, PlayerId(2));
    expect_true("f_empty", first.removed_owned_permanents.is_empty())?;
    expect_true("s_empty", second.removed_owned_permanents.is_empty())?;
    Ok("idempotent".to_owned())
}

fn conc_15_other_players_statuses_unaffected() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = concede_player(&mut gs, &mut st, &mut to, PlayerId(3));
    expect_eq(
        "p0_active",
        gs.players.get(&PlayerId(0)).expect("p0").status,
        PlayerStatus::Active,
    )?;
    expect_eq(
        "p1_active",
        gs.players.get(&PlayerId(1)).expect("p1").status,
        PlayerStatus::Active,
    )?;
    expect_eq(
        "p2_active",
        gs.players.get(&PlayerId(2)).expect("p2").status,
        PlayerStatus::Active,
    )?;
    Ok("others_active".to_owned())
}

fn conc_16_concede_outcome_serde_roundtrip() -> Result<String, String> {
    let (mut gs, mut st, mut to) = pod4_state();
    let _ = insert_perm(&mut gs, 40, "elf", PlayerId(1), PlayerId(1), true);
    let out = concede_player(&mut gs, &mut st, &mut to, PlayerId(1));
    let json = serde_json::to_string(&out).map_err(|e| e.to_string())?;
    let rt: ef_mtg_rules::g155_attachments_daynight_xspells::ConcedeOutcome =
        serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, out)?;
    Ok("serde_ok".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Attachments (16)
        ParityCase {
            id: "att-01",
            category: "attachments",
            run: att_01_equip_valid_creature,
        },
        ParityCase {
            id: "att-02",
            category: "attachments",
            run: att_02_equip_moves_between_hosts,
        },
        ParityCase {
            id: "att-03",
            category: "attachments",
            run: att_03_equip_rejects_non_controller,
        },
        ParityCase {
            id: "att-04",
            category: "attachments",
            run: att_04_equip_rejects_instant_speed,
        },
        ParityCase {
            id: "att-05",
            category: "attachments",
            run: att_05_equip_rejects_opponents_turn,
        },
        ParityCase {
            id: "att-06",
            category: "attachments",
            run: att_06_equip_rejects_equipment_is_creature,
        },
        ParityCase {
            id: "att-07",
            category: "attachments",
            run: att_07_equip_rejects_non_creature_host,
        },
        ParityCase {
            id: "att-08",
            category: "attachments",
            run: att_08_equip_rejects_shroud_and_protection,
        },
        ParityCase {
            id: "att-09",
            category: "attachments",
            run: att_09_equip_rejects_self_attach_and_missing_host,
        },
        ParityCase {
            id: "att-10",
            category: "attachments",
            run: att_10_aura_attaches_to_non_creature_host,
        },
        ParityCase {
            id: "att-11",
            category: "attachments",
            run: att_11_aura_sba_graveyard_when_host_leaves,
        },
        ParityCase {
            id: "att-12",
            category: "attachments",
            run: att_12_equipment_sba_stays_on_battlefield_when_host_leaves,
        },
        ParityCase {
            id: "att-13",
            category: "attachments",
            run: att_13_equipment_detaches_when_host_stops_being_creature,
        },
        ParityCase {
            id: "att-14",
            category: "attachments",
            run: att_14_equipment_detaches_when_it_becomes_creature_cr301_5c,
        },
        ParityCase {
            id: "att-15",
            category: "attachments",
            run: att_15_aura_protection_sba_moves_to_graveyard,
        },
        ParityCase {
            id: "att-16",
            category: "attachments",
            run: att_16_phased_out_host_detaches_aura_without_graveyard,
        },
        // Day/Night (16)
        ParityCase {
            id: "dn-01",
            category: "day_night",
            run: dn_01_starts_neither,
        },
        ParityCase {
            id: "dn-02",
            category: "day_night",
            run: dn_02_set_daytime,
        },
        ParityCase {
            id: "dn-03",
            category: "day_night",
            run: dn_03_set_nighttime,
        },
        ParityCase {
            id: "dn-04",
            category: "day_night",
            run: dn_04_neither_stays_neither_on_turn_pass,
        },
        ParityCase {
            id: "dn-05",
            category: "day_night",
            run: dn_05_day_zero_spells_becomes_night,
        },
        ParityCase {
            id: "dn-06",
            category: "day_night",
            run: dn_06_day_one_spell_stays_day,
        },
        ParityCase {
            id: "dn-07",
            category: "day_night",
            run: dn_07_day_three_spells_stays_day,
        },
        ParityCase {
            id: "dn-08",
            category: "day_night",
            run: dn_08_night_zero_spells_stays_night,
        },
        ParityCase {
            id: "dn-09",
            category: "day_night",
            run: dn_09_night_one_spell_stays_night,
        },
        ParityCase {
            id: "dn-10",
            category: "day_night",
            run: dn_10_night_two_spells_becomes_day,
        },
        ParityCase {
            id: "dn-11",
            category: "day_night",
            run: dn_11_spell_counter_resets_after_turn_check,
        },
        ParityCase {
            id: "dn-12",
            category: "day_night",
            run: dn_12_permanent_syncs_to_night_on_register,
        },
        ParityCase {
            id: "dn-13",
            category: "day_night",
            run: dn_13_permanent_transforms_day_to_night,
        },
        ParityCase {
            id: "dn-14",
            category: "day_night",
            run: dn_14_multiple_permanents_transform_together,
        },
        ParityCase {
            id: "dn-15",
            category: "day_night",
            run: dn_15_setting_same_state_does_not_retransform,
        },
        ParityCase {
            id: "dn-16",
            category: "day_night",
            run: dn_16_serde_roundtrip,
        },
        // X-spells / Kicker / Alternate / Reduction (16)
        ParityCase {
            id: "cost-01",
            category: "costs",
            run: cost_01_plain_spell,
        },
        ParityCase {
            id: "cost-02",
            category: "costs",
            run: cost_02_x_spell_stack_vs_off_stack_mv,
        },
        ParityCase {
            id: "cost-03",
            category: "costs",
            run: cost_03_double_x_spell,
        },
        ParityCase {
            id: "cost-04",
            category: "costs",
            run: cost_04_x_equals_zero,
        },
        ParityCase {
            id: "cost-05",
            category: "costs",
            run: cost_05_kicker_adds_cost_not_mv,
        },
        ParityCase {
            id: "cost-06",
            category: "costs",
            run: cost_06_multikicker_multiplies_cost,
        },
        ParityCase {
            id: "cost-07",
            category: "costs",
            run: cost_07_kicker_count_zero_ignored,
        },
        ParityCase {
            id: "cost-08",
            category: "costs",
            run: cost_08_evoke_replaces_base_keeps_mv,
        },
        ParityCase {
            id: "cost-09",
            category: "costs",
            run: cost_09_dash_replaces_base,
        },
        ParityCase {
            id: "cost-10",
            category: "costs",
            run: cost_10_free_cast_zeroes_base,
        },
        ParityCase {
            id: "cost-11",
            category: "costs",
            run: cost_11_generic_reduction_reduces_generic_only,
        },
        ParityCase {
            id: "cost-12",
            category: "costs",
            run: cost_12_generic_reduction_floors_at_zero_keeps_colors,
        },
        ParityCase {
            id: "cost-13",
            category: "costs",
            run: cost_13_reduction_applies_after_tax,
        },
        ParityCase {
            id: "cost-14",
            category: "costs",
            run: cost_14_free_cast_plus_commander_tax,
        },
        ParityCase {
            id: "cost-15",
            category: "costs",
            run: cost_15_hybrid_and_phyrexian_preserved,
        },
        ParityCase {
            id: "cost-16",
            category: "costs",
            run: cost_16_x_spell_with_generic_reduction,
        },
        // Concede (16)
        ParityCase {
            id: "conc-01",
            category: "concede",
            run: conc_01_marks_player_lost_conceded,
        },
        ParityCase {
            id: "conc-02",
            category: "concede",
            run: conc_02_removes_owned_permanents,
        },
        ParityCase {
            id: "conc-03",
            category: "concede",
            run: conc_03_reverts_stolen_permanents_to_owner,
        },
        ParityCase {
            id: "conc-04",
            category: "concede",
            run: conc_04_removes_owned_permanent_even_if_opponent_controls_it,
        },
        ParityCase {
            id: "conc-05",
            category: "concede",
            run: conc_05_removes_stack_spells_and_triggers,
        },
        ParityCase {
            id: "conc-06",
            category: "concede",
            run: conc_06_active_player_concede_advances_turn,
        },
        ParityCase {
            id: "conc-07",
            category: "concede",
            run: conc_07_non_active_concede_keeps_active_player,
        },
        ParityCase {
            id: "conc-08",
            category: "concede",
            run: conc_08_turn_rotation_skips_conceded_seat,
        },
        ParityCase {
            id: "conc-09",
            category: "concede",
            run: conc_09_detaches_attachments_on_removed_permanent,
        },
        ParityCase {
            id: "conc-10",
            category: "concede",
            run: conc_10_apnap_order_excludes_conceded_players,
        },
        ParityCase {
            id: "conc-11",
            category: "concede",
            run: conc_11_all_others_concede_leaves_single_winner,
        },
        ParityCase {
            id: "conc-12",
            category: "concede",
            run: conc_12_last_player_concede_returns_none,
        },
        ParityCase {
            id: "conc-13",
            category: "concede",
            run: conc_13_concede_clears_attacking_blitzed_markers,
        },
        ParityCase {
            id: "conc-14",
            category: "concede",
            run: conc_14_concede_idempotent_on_empty_board,
        },
        ParityCase {
            id: "conc-15",
            category: "concede",
            run: conc_15_other_players_statuses_unaffected,
        },
        ParityCase {
            id: "conc-16",
            category: "concede",
            run: conc_16_concede_outcome_serde_roundtrip,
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
fn g155_mechanics_d_64_parity_scenarios_pass_deterministically() {
    let run1 = execute_suite();
    let run2 = execute_suite();
    assert!(
        run1.total >= 60,
        "expected >= 60 scenarios, got {}",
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
        "G155_2_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g155_mechanics_d_negative_mismatch_diagnostics_fail_loudly() {
    let mut reg = AttachmentRegistry::new();
    let err_eq = attach_equipment_checked(
        &mut reg,
        ObjectId(1),
        sorcery_ctx(PlayerId(0), true),
        valid_creature_host(ObjectId(2)),
    );
    let e1 = expect_true("creature_eq_should_fail", err_eq.is_ok()).unwrap_err();
    assert!(e1.contains("MISMATCH[creature_eq_should_fail]"));

    let mut dn = DayNightController::new();
    let _ = dn.set_daytime();
    let e2 = expect_eq("wrong_state", dn.state(), DayNightState::Night).unwrap_err();
    assert!(e2.contains("MISMATCH[wrong_state]"));

    let spec = SpellCostSpec::plain(mc(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]));
    let c = compute_spell_cost(&spec);
    let e3 = expect_eq("wrong_mv", c.mana_value_on_stack, 99).unwrap_err();
    assert!(e3.contains("MISMATCH[wrong_mv]"));
}
