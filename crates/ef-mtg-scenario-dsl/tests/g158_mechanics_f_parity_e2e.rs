#![forbid(unsafe_code)]
//! Wave G158.4 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Face-down permanents: Morph, Megamorph, Disguise, Cloak, Manifest (CR 708 / 116.2b)
//! - Split, Fuse, Aftermath, Adventure, and Room cards (CR 709 / 715)
//! - Level-Up, Class enchantments, Dungeon/Venture branching, and Initiative (CR 716 / 309 / 725)
//! - Goad, Monarch, Phasing, Ward, Protection (DEBT), and Hexproof-From (CR 701.38/724/702.26/21/16/11)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    CardDefId, ClassEnchantment, Color, ColorIdentity, DebtVerdict, FaceDownCardKind,
    FaceDownError, FaceDownMethod, FaceDownPermanentState, HexproofFilter, LevelBand, LevelError,
    LevelUpPermanent, ObjectId, PhasingState, PlayerId, ProtectionDomain, RoomState, SplitCardKind,
    SplitCastChoice, SplitCastError, SplitHalf, UndercityBranch, WardOutcome, WaveFGoadTracker,
    WaveFInitiativeState, WaveFMonarchState, WaveFUndercityRoom, ZoneKind, cast_split_card,
    evaluate_protection_debt, hexproof_blocks_targeting, resolve_ward, split_mana_value_off_stack,
    undercity_next_room,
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

fn fd(id: u64, method: FaceDownMethod, kind: FaceDownCardKind) -> FaceDownPermanentState {
    FaceDownPermanentState::new_face_down(
        ObjectId(id),
        CardDefId::new("mystery"),
        PlayerId(0),
        PlayerId(0),
        method,
        kind,
    )
}

fn half(name: &str, mv: u32) -> SplitHalf {
    SplitHalf {
        name: name.to_owned(),
        mana_value: mv,
    }
}

// ---------------------------------------------------------------------------
// 1. Face-Down Permanents (16 scenarios)
// ---------------------------------------------------------------------------

fn fd_01_morph_starts_2_2() -> Result<String, String> {
    let p = fd(
        1,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 5,
            toughness: 6,
        },
    );
    expect_eq("pt", p.effective_pt(), Some((2, 2)))?;
    expect_true("no_ward", !p.has_ward_two())?;
    Ok("morph_2_2".to_owned())
}

fn fd_02_morph_flips_special_action_no_stack() -> Result<String, String> {
    let mut p = fd(
        2,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 5,
        },
    );
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_true("no_stack", !out.uses_stack)?;
    expect_eq("id", out.object_id, ObjectId(2))?;
    expect_eq("pt", (out.power, out.toughness), (Some(4), Some(5)))?;
    expect_eq("ctr", out.plus_one_counters_added, 0)?;
    Ok("morph_flip".to_owned())
}

fn fd_03_megamorph_adds_plus_one_counter() -> Result<String, String> {
    let mut p = fd(
        3,
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 2,
        },
    );
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("added", out.plus_one_counters_added, 1)?;
    expect_eq("pt", (out.power, out.toughness), (Some(4), Some(3)))?;
    Ok("mega_4_3".to_owned())
}

fn fd_04_disguise_has_ward_two_while_face_down() -> Result<String, String> {
    let mut p = fd(
        4,
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    expect_true("ward_down", p.has_ward_two())?;
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_true("had_ward", out.had_ward_two_before_flip)?;
    expect_true("ward_gone", !p.has_ward_two())?;
    Ok("disg_ward".to_owned())
}

fn fd_05_cloak_has_ward_two_while_face_down() -> Result<String, String> {
    let p = fd(
        5,
        FaceDownMethod::Cloak,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 4,
        },
    );
    expect_true("ward", p.has_ward_two())?;
    Ok("cloak_ward".to_owned())
}

fn fd_06_cloak_creature_turns_face_up() -> Result<String, String> {
    let mut p = fd(
        6,
        FaceDownMethod::Cloak,
        FaceDownCardKind::Creature {
            power: 6,
            toughness: 6,
        },
    );
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("pt", (out.power, out.toughness), (Some(6), Some(6)))?;
    expect_true("no_stack", !out.uses_stack)?;
    Ok("cloak_up".to_owned())
}

fn fd_07_cloak_non_creature_cannot_turn_face_up() -> Result<String, String> {
    let mut p = fd(
        7,
        FaceDownMethod::Cloak,
        FaceDownCardKind::NonCreaturePermanent,
    );
    let err = p.turn_face_up().unwrap_err();
    expect_eq(
        "err",
        err,
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(7),
            method: FaceDownMethod::Cloak,
        },
    )?;
    Ok("cloak_nc_err".to_owned())
}

fn fd_08_manifest_creature_turns_face_up() -> Result<String, String> {
    let mut p = fd(
        8,
        FaceDownMethod::Manifest,
        FaceDownCardKind::Creature {
            power: 7,
            toughness: 7,
        },
    );
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("pt", (out.power, out.toughness), (Some(7), Some(7)))?;
    Ok("man_up".to_owned())
}

fn fd_09_manifest_instant_cannot_turn_face_up() -> Result<String, String> {
    let mut p = fd(
        9,
        FaceDownMethod::Manifest,
        FaceDownCardKind::InstantOrSorcery,
    );
    let err = p.turn_face_up().unwrap_err();
    expect_eq(
        "err",
        err,
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(9),
            method: FaceDownMethod::Manifest,
        },
    )?;
    Ok("man_inst_err".to_owned())
}

fn fd_10_manifest_non_creature_perm_cannot_turn_face_up() -> Result<String, String> {
    let mut p = fd(
        10,
        FaceDownMethod::Manifest,
        FaceDownCardKind::NonCreaturePermanent,
    );
    let err = p.turn_face_up().unwrap_err();
    expect_eq(
        "err",
        err,
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(10),
            method: FaceDownMethod::Manifest,
        },
    )?;
    Ok("man_nc_err".to_owned())
}

fn fd_11_manifest_has_no_ward_two() -> Result<String, String> {
    let p = fd(
        11,
        FaceDownMethod::Manifest,
        FaceDownCardKind::Creature {
            power: 1,
            toughness: 1,
        },
    );
    expect_true("no_ward", !p.has_ward_two())?;
    Ok("man_no_ward".to_owned())
}

fn fd_12_double_turn_face_up_rejected() -> Result<String, String> {
    let mut p = fd(
        12,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    let _ = p.turn_face_up().map_err(|e| e.to_string())?;
    let err = p.turn_face_up().unwrap_err();
    expect_eq(
        "err",
        err,
        FaceDownError::AlreadyFaceUp {
            object_id: ObjectId(12),
        },
    )?;
    Ok("dbl_flip_err".to_owned())
}

fn fd_13_existing_counters_preserved_on_flip() -> Result<String, String> {
    let mut p = fd(
        13,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 4,
        },
    );
    p.plus_one_counters = 2;
    expect_eq("down_pt", p.effective_pt(), Some((4, 4)))?;
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("up_pt", (out.power, out.toughness), (Some(5), Some(6)))?;
    Ok("ctr_keep".to_owned())
}

fn fd_14_megamorph_stacks_with_existing_counters() -> Result<String, String> {
    let mut p = fd(
        14,
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 2,
        },
    );
    p.plus_one_counters = 1;
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("pt", (out.power, out.toughness), (Some(4), Some(4)))?;
    Ok("mega_stack".to_owned())
}

fn fd_15_morph_non_creature_flips_cleanly() -> Result<String, String> {
    let mut p = fd(
        15,
        FaceDownMethod::Morph,
        FaceDownCardKind::NonCreaturePermanent,
    );
    let out = p.turn_face_up().map_err(|e| e.to_string())?;
    expect_eq("pt", (out.power, out.toughness), (None, None))?;
    Ok("morph_nc".to_owned())
}

fn fd_16_serde_roundtrip() -> Result<String, String> {
    let p = fd(
        16,
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 4,
        },
    );
    let json = serde_json::to_string(&p).map_err(|e| e.to_string())?;
    let rt: FaceDownPermanentState = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, p)?;
    Ok("serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Split / Fuse / Aftermath / Adventure / Rooms (16 scenarios)
// ---------------------------------------------------------------------------

fn sp_01_standard_split_off_stack_combined_mv() -> Result<String, String> {
    let c = SplitCardKind::StandardSplit {
        left: half("Fire", 2),
        right: half("Ice", 2),
    };
    expect_eq("mv", split_mana_value_off_stack(&c), 4)?;
    Ok("split_4".to_owned())
}

fn sp_02_standard_split_left_on_stack_mv() -> Result<String, String> {
    let c = SplitCardKind::StandardSplit {
        left: half("Fire", 2),
        right: half("Ice", 3),
    };
    let out =
        cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::Left).map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 2)?;
    expect_eq("dst", out.zone_after_resolution, ZoneKind::Graveyard)?;
    Ok("split_l".to_owned())
}

fn sp_03_standard_split_right_on_stack_mv() -> Result<String, String> {
    let c = SplitCardKind::StandardSplit {
        left: half("Fire", 2),
        right: half("Ice", 3),
    };
    let out =
        cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::Right).map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 3)?;
    Ok("split_r".to_owned())
}

fn sp_04_fuse_both_from_hand_combines_mv() -> Result<String, String> {
    let c = SplitCardKind::Fuse {
        left: half("Wear", 2),
        right: half("Tear", 1),
    };
    let out = cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::BothFuse)
        .map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 3)?;
    Ok("fuse_3".to_owned())
}

fn sp_05_fuse_both_from_graveyard_rejected() -> Result<String, String> {
    let c = SplitCardKind::Fuse {
        left: half("Wear", 2),
        right: half("Tear", 1),
    };
    let err = cast_split_card(&c, ZoneKind::Graveyard, SplitCastChoice::BothFuse).unwrap_err();
    expect_eq(
        "err",
        err,
        SplitCastError::FuseRequiresHand {
            actual_zone: ZoneKind::Graveyard,
        },
    )?;
    Ok("fuse_gy_err".to_owned())
}

fn sp_06_fuse_single_half_from_graveyard_allowed() -> Result<String, String> {
    let c = SplitCardKind::Fuse {
        left: half("Wear", 2),
        right: half("Tear", 1),
    };
    let out = cast_split_card(&c, ZoneKind::Graveyard, SplitCastChoice::Left)
        .map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 2)?;
    Ok("fuse_1h".to_owned())
}

fn sp_07_aftermath_front_from_hand() -> Result<String, String> {
    let c = SplitCardKind::Aftermath {
        front: half("Commit", 4),
        aftermath: half("Memory", 6),
    };
    expect_eq("off_mv", split_mana_value_off_stack(&c), 10)?;
    let out =
        cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::Left).map_err(|e| e.to_string())?;
    expect_eq("dst", out.zone_after_resolution, ZoneKind::Graveyard)?;
    Ok("aft_front".to_owned())
}

fn sp_08_aftermath_second_from_graveyard_exiles() -> Result<String, String> {
    let c = SplitCardKind::Aftermath {
        front: half("Commit", 4),
        aftermath: half("Memory", 6),
    };
    let out = cast_split_card(&c, ZoneKind::Graveyard, SplitCastChoice::Right)
        .map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 6)?;
    expect_eq("dst", out.zone_after_resolution, ZoneKind::Exile)?;
    Ok("aft_exile".to_owned())
}

fn sp_09_aftermath_second_from_hand_rejected() -> Result<String, String> {
    let c = SplitCardKind::Aftermath {
        front: half("Commit", 4),
        aftermath: half("Memory", 6),
    };
    let err = cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::Right).unwrap_err();
    expect_eq(
        "err",
        err,
        SplitCastError::AftermathRequiresGraveyard {
            actual_zone: ZoneKind::Hand,
        },
    )?;
    Ok("aft_hand_err".to_owned())
}

fn sp_10_aftermath_front_from_graveyard_rejected() -> Result<String, String> {
    let c = SplitCardKind::Aftermath {
        front: half("Commit", 4),
        aftermath: half("Memory", 6),
    };
    let err = cast_split_card(&c, ZoneKind::Graveyard, SplitCastChoice::Left).unwrap_err();
    expect_eq("err", err, SplitCastError::AftermathFrontFromGraveyard)?;
    Ok("aft_fgy_err".to_owned())
}

fn sp_11_adventure_off_stack_mv_is_creature_only() -> Result<String, String> {
    let c = SplitCardKind::Adventure {
        creature: half("Bonecrusher Giant", 3),
        adventure: half("Stomp", 2),
    };
    expect_eq("mv", split_mana_value_off_stack(&c), 3)?;
    Ok("adv_mv_3".to_owned())
}

fn sp_12_adventure_half_resolves_to_exile_castable_later() -> Result<String, String> {
    let c = SplitCardKind::Adventure {
        creature: half("Bonecrusher Giant", 3),
        adventure: half("Stomp", 2),
    };
    let out =
        cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::Right).map_err(|e| e.to_string())?;
    expect_eq("mv", out.stack_mana_value, 2)?;
    expect_eq("dst", out.zone_after_resolution, ZoneKind::Exile)?;
    expect_true("cast_later", out.can_cast_creature_later)?;
    Ok("adv_exile".to_owned())
}

fn sp_13_adventure_creature_cast_from_exile() -> Result<String, String> {
    let c = SplitCardKind::Adventure {
        creature: half("Bonecrusher Giant", 3),
        adventure: half("Stomp", 2),
    };
    let out =
        cast_split_card(&c, ZoneKind::Exile, SplitCastChoice::Left).map_err(|e| e.to_string())?;
    expect_eq("dst", out.zone_after_resolution, ZoneKind::Battlefield)?;
    expect_true("no_adv", !out.can_cast_creature_later)?;
    Ok("adv_cre".to_owned())
}

fn sp_14_room_left_then_unlock_right_mv() -> Result<String, String> {
    let mut r = RoomState::enter_left(1, 5);
    expect_eq("off_mv", r.off_battlefield_mana_value(), 6)?;
    expect_eq("bf_l", r.battlefield_mana_value(), 1)?;
    expect_true("unlocked_r", r.unlock_right())?;
    expect_eq("bf_both", r.battlefield_mana_value(), 6)?;
    expect_true("idempotent", !r.unlock_right())?;
    Ok("room_l_r".to_owned())
}

fn sp_15_room_enter_right_then_unlock_left() -> Result<String, String> {
    let mut r = RoomState::enter_right(2, 4);
    expect_eq("bf_r", r.battlefield_mana_value(), 4)?;
    expect_true("unlock_l", r.unlock_left())?;
    expect_eq("bf_both", r.battlefield_mana_value(), 6)?;
    Ok("room_r_l".to_owned())
}

fn sp_16_invalid_fuse_choice_on_standard_split() -> Result<String, String> {
    let c = SplitCardKind::StandardSplit {
        left: half("A", 1),
        right: half("B", 2),
    };
    let err = cast_split_card(&c, ZoneKind::Hand, SplitCastChoice::BothFuse).unwrap_err();
    expect_eq(
        "err",
        err,
        SplitCastError::InvalidChoice {
            choice: SplitCastChoice::BothFuse,
        },
    )?;
    Ok("bad_fuse".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Level-Up / Class Enchantments & Dungeon/Venture + Initiative (16 scenarios)
// ---------------------------------------------------------------------------

fn figure_of_destiny() -> LevelUpPermanent {
    LevelUpPermanent::new(vec![
        LevelBand {
            min_level: 0,
            max_level: Some(1),
            power: 1,
            toughness: 1,
            ability_tag: "base".to_owned(),
        },
        LevelBand {
            min_level: 2,
            max_level: Some(3),
            power: 3,
            toughness: 3,
            ability_tag: "flying".to_owned(),
        },
        LevelBand {
            min_level: 4,
            max_level: None,
            power: 5,
            toughness: 5,
            ability_tag: "flying_vigilance".to_owned(),
        },
    ])
}

fn lvl_01_level_up_starts_at_band_zero() -> Result<String, String> {
    let p = figure_of_destiny();
    expect_eq(
        "tag",
        p.current_band().expect("band").ability_tag.as_str(),
        "base",
    )?;
    Ok("band0".to_owned())
}

fn lvl_02_level_up_advances_tiers() -> Result<String, String> {
    let mut p = figure_of_destiny();
    let _ = p.activate_level_up(true, true).map_err(|e| e.to_string())?;
    let _ = p.activate_level_up(true, true).map_err(|e| e.to_string())?;
    expect_eq("b2", p.current_band().expect("b").power, 3)?;
    let _ = p.activate_level_up(true, true).map_err(|e| e.to_string())?;
    let _ = p.activate_level_up(true, true).map_err(|e| e.to_string())?;
    expect_eq("b4", p.current_band().expect("b").power, 5)?;
    Ok("tiers_ok".to_owned())
}

fn lvl_03_level_up_rejects_instant_speed() -> Result<String, String> {
    let mut p = figure_of_destiny();
    let err = p.activate_level_up(false, true).unwrap_err();
    expect_eq("err", err, LevelError::NotSorcerySpeed)?;
    Ok("not_sorc".to_owned())
}

fn lvl_04_level_up_rejects_non_active_player() -> Result<String, String> {
    let mut p = figure_of_destiny();
    let err = p.activate_level_up(true, false).unwrap_err();
    expect_eq("err", err, LevelError::NotSorcerySpeed)?;
    Ok("not_active".to_owned())
}

fn lvl_05_class_starts_at_level_one_cumulative() -> Result<String, String> {
    let c = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned(), "l3".to_owned()]);
    expect_eq("lvl", c.current_level, 1)?;
    expect_eq("ab", c.active_abilities(), &["l1".to_owned()])?;
    Ok("cls_1".to_owned())
}

fn lvl_06_class_advances_sequentially_1_2_3() -> Result<String, String> {
    let mut c = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned(), "l3".to_owned()]);
    expect_eq(
        "to_2",
        c.advance_level(true, true).map_err(|e| e.to_string())?,
        2,
    )?;
    expect_eq(
        "ab2",
        c.active_abilities(),
        &["l1".to_owned(), "l2".to_owned()],
    )?;
    expect_eq(
        "to_3",
        c.advance_level(true, true).map_err(|e| e.to_string())?,
        3,
    )?;
    expect_eq(
        "ab3",
        c.active_abilities(),
        &["l1".to_owned(), "l2".to_owned(), "l3".to_owned()],
    )?;
    Ok("cls_123".to_owned())
}

fn lvl_07_class_rejects_above_max() -> Result<String, String> {
    let mut c = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned()]);
    let _ = c.advance_level(true, true).map_err(|e| e.to_string())?;
    let err = c.advance_level(true, true).unwrap_err();
    expect_eq("err", err, LevelError::AlreadyMaxLevel { max_level: 2 })?;
    Ok("cls_max".to_owned())
}

fn lvl_08_class_rejects_instant_speed() -> Result<String, String> {
    let mut c = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned()]);
    let err = c.advance_level(false, true).unwrap_err();
    expect_eq("err", err, LevelError::NotSorcerySpeed)?;
    Ok("cls_sorc".to_owned())
}

fn lvl_09_undercity_branch_left_path() -> Result<String, String> {
    let r1 = undercity_next_room(WaveFUndercityRoom::SecretEntrance, UndercityBranch::Left);
    expect_eq("r1", r1, Some(WaveFUndercityRoom::Forge))?;
    let r2 = undercity_next_room(WaveFUndercityRoom::Forge, UndercityBranch::Left);
    expect_eq("r2", r2, Some(WaveFUndercityRoom::Trap))?;
    let r3 = undercity_next_room(WaveFUndercityRoom::Trap, UndercityBranch::Left);
    expect_eq("r3", r3, Some(WaveFUndercityRoom::Archives))?;
    let r4 = undercity_next_room(WaveFUndercityRoom::Archives, UndercityBranch::Left);
    expect_eq("r4", r4, Some(WaveFUndercityRoom::ThroneOfTheDeadThree))?;
    let end = undercity_next_room(
        WaveFUndercityRoom::ThroneOfTheDeadThree,
        UndercityBranch::Left,
    );
    expect_eq("end", end, None)?;
    Ok("uc_left".to_owned())
}

fn lvl_10_undercity_branch_right_path() -> Result<String, String> {
    let r1 = undercity_next_room(WaveFUndercityRoom::SecretEntrance, UndercityBranch::Right);
    expect_eq("r1", r1, Some(WaveFUndercityRoom::LostWell))?;
    let r2 = undercity_next_room(WaveFUndercityRoom::LostWell, UndercityBranch::Right);
    expect_eq("r2", r2, Some(WaveFUndercityRoom::Stash))?;
    let r3 = undercity_next_room(WaveFUndercityRoom::Stash, UndercityBranch::Right);
    expect_eq("r3", r3, Some(WaveFUndercityRoom::Catacombs))?;
    let r4 = undercity_next_room(WaveFUndercityRoom::Catacombs, UndercityBranch::Right);
    expect_eq("r4", r4, Some(WaveFUndercityRoom::ThroneOfTheDeadThree))?;
    Ok("uc_right".to_owned())
}

fn lvl_11_initiative_take_enters_secret_entrance() -> Result<String, String> {
    let mut init = WaveFInitiativeState::new();
    let r = init.take_initiative(PlayerId(0));
    expect_eq("holder", init.holder(), Some(PlayerId(0)))?;
    expect_eq("room", r, Some(WaveFUndercityRoom::SecretEntrance))?;
    Ok("init_take".to_owned())
}

fn lvl_12_initiative_upkeep_ventures_holder_only() -> Result<String, String> {
    let mut init = WaveFInitiativeState::new();
    let _ = init.take_initiative(PlayerId(0));
    expect_eq("opp", init.upkeep_venture(PlayerId(1)), None)?;
    expect_eq(
        "own",
        init.upkeep_venture(PlayerId(0)),
        Some(WaveFUndercityRoom::Forge),
    )?;
    Ok("init_upk".to_owned())
}

fn lvl_13_initiative_steal_on_combat_damage() -> Result<String, String> {
    let mut init = WaveFInitiativeState::new();
    let _ = init.take_initiative(PlayerId(0));
    let r = init.steal_on_combat_damage(PlayerId(2), PlayerId(0));
    expect_eq("holder", init.holder(), Some(PlayerId(2)))?;
    expect_eq("room", r, Some(WaveFUndercityRoom::SecretEntrance))?;
    Ok("init_steal".to_owned())
}

fn lvl_14_initiative_completion_increments_counter() -> Result<String, String> {
    let mut init = WaveFInitiativeState::new();
    let _ = init.take_initiative(PlayerId(0));
    let _ = init.advance_room(PlayerId(0)); // Forge
    let _ = init.advance_room(PlayerId(0)); // Arena
    let _ = init.advance_room(PlayerId(0)); // Archives
    let _ = init.advance_room(PlayerId(0)); // Throne
    let end = init.advance_room(PlayerId(0)); // Complete
    expect_eq("end", end, None)?;
    expect_eq("runs", init.completed_runs(PlayerId(0)), 1)?;
    Ok("init_done".to_owned())
}

fn lvl_15_initiative_player_left_game_transfers() -> Result<String, String> {
    let mut init = WaveFInitiativeState::new();
    let _ = init.take_initiative(PlayerId(0));
    init.on_player_left_game(PlayerId(0), Some(PlayerId(1)));
    expect_eq("holder", init.holder(), Some(PlayerId(1)))?;
    expect_eq("room_cleared", init.current_room(PlayerId(0)), None)?;
    Ok("init_leave".to_owned())
}

fn lvl_16_class_empty_abilities_level_zero() -> Result<String, String> {
    let mut c = ClassEnchantment::new(vec![]);
    expect_eq("lvl", c.current_level, 0)?;
    let err = c.advance_level(true, true).unwrap_err();
    expect_eq("err", err, LevelError::AlreadyMaxLevel { max_level: 0 })?;
    Ok("cls_empty".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Goad / Monarch / Phasing / Ward / Protection / Hexproof-From (16 scenarios)
// ---------------------------------------------------------------------------

fn mp_01_goad_excludes_goader_when_other_opponent_alive() -> Result<String, String> {
    let mut g = WaveFGoadTracker::new();
    g.goad_creature(ObjectId(1), PlayerId(1));
    let targets = g.legal_attack_targets(ObjectId(1), &[PlayerId(1), PlayerId(2), PlayerId(3)]);
    expect_eq("targets", targets, vec![PlayerId(2), PlayerId(3)])?;
    Ok("goad_excl".to_owned())
}

fn mp_02_goad_allows_goader_if_only_opponent_left() -> Result<String, String> {
    let mut g = WaveFGoadTracker::new();
    g.goad_creature(ObjectId(1), PlayerId(1));
    let targets = g.legal_attack_targets(ObjectId(1), &[PlayerId(1)]);
    expect_eq("targets", targets, vec![PlayerId(1)])?;
    Ok("goad_only".to_owned())
}

fn mp_03_goad_clears_on_goaders_next_turn() -> Result<String, String> {
    let mut g = WaveFGoadTracker::new();
    g.goad_creature(ObjectId(1), PlayerId(1));
    expect_true("goaded", g.is_goaded(ObjectId(1)))?;
    g.clear_for_goader_turn_start(PlayerId(1));
    expect_true("cleared", !g.is_goaded(ObjectId(1)))?;
    Ok("goad_clear".to_owned())
}

fn mp_04_monarch_end_step_draw_and_transfer() -> Result<String, String> {
    let mut m = WaveFMonarchState::new();
    m.become_monarch(PlayerId(0));
    expect_true("draw_p0", m.should_draw_at_end_step(PlayerId(0)))?;
    expect_true("no_draw_p1", !m.should_draw_at_end_step(PlayerId(1)))?;
    expect_true("tx", m.transfer_on_combat_damage(PlayerId(2), PlayerId(0)))?;
    expect_eq("now_p2", m.current(), Some(PlayerId(2)))?;
    Ok("monarch_tx".to_owned())
}

fn mp_05_monarch_self_damage_does_not_transfer() -> Result<String, String> {
    let mut m = WaveFMonarchState::new();
    m.become_monarch(PlayerId(0));
    expect_true(
        "no_tx",
        !m.transfer_on_combat_damage(PlayerId(0), PlayerId(0)),
    )?;
    Ok("monarch_self".to_owned())
}

fn mp_06_monarch_player_left_game_transfers() -> Result<String, String> {
    let mut m = WaveFMonarchState::new();
    m.become_monarch(PlayerId(0));
    m.on_player_left_game(PlayerId(0), Some(PlayerId(3)));
    expect_eq("now_p3", m.current(), Some(PlayerId(3)))?;
    Ok("monarch_leave".to_owned())
}

fn mp_07_phasing_out_and_in_no_ltb_etb() -> Result<String, String> {
    let mut ph = PhasingState::new();
    let out = ph.phase_out();
    expect_true("out", out.phased_out)?;
    expect_true("no_ltb", !out.triggers_ltb)?;
    let back = ph.phase_in_before_untap();
    expect_true("in", !back.phased_out)?;
    expect_true("no_etb", !back.triggers_etb)?;
    Ok("phase_ok".to_owned())
}

fn mp_08_ward_paid_resolves() -> Result<String, String> {
    expect_eq("paid", resolve_ward(true, false), WardOutcome::ResolvedPaid)?;
    Ok("ward_paid".to_owned())
}

fn mp_09_ward_unpaid_counters() -> Result<String, String> {
    expect_eq(
        "ctr",
        resolve_ward(false, false),
        WardOutcome::CounteredUnpaid,
    )?;
    Ok("ward_ctr".to_owned())
}

fn mp_10_ward_bypassed_by_uncounterable() -> Result<String, String> {
    expect_eq(
        "bypass",
        resolve_ward(false, true),
        WardOutcome::BypassedUncounterable,
    )?;
    Ok("ward_bypass".to_owned())
}

fn mp_11_protection_debt_all_four_domains() -> Result<String, String> {
    expect_eq(
        "d",
        evaluate_protection_debt(true, ProtectionDomain::Damage),
        DebtVerdict::DamagePrevented,
    )?;
    expect_eq(
        "e",
        evaluate_protection_debt(true, ProtectionDomain::EnchantOrEquip),
        DebtVerdict::AttachmentDetached,
    )?;
    expect_eq(
        "b",
        evaluate_protection_debt(true, ProtectionDomain::Block),
        DebtVerdict::IllegalBlock,
    )?;
    expect_eq(
        "t",
        evaluate_protection_debt(true, ProtectionDomain::Target),
        DebtVerdict::IllegalTarget,
    )?;
    Ok("debt_all".to_owned())
}

fn mp_12_no_protection_allows_interaction() -> Result<String, String> {
    expect_eq(
        "allow",
        evaluate_protection_debt(false, ProtectionDomain::Damage),
        DebtVerdict::Allowed,
    )?;
    Ok("debt_allow".to_owned())
}

fn mp_13_hexproof_all_blocks_opponent_not_self() -> Result<String, String> {
    expect_true(
        "opp_blocked",
        hexproof_blocks_targeting(&HexproofFilter::All, true, ColorIdentity::EMPTY, &[]),
    )?;
    expect_true(
        "self_allowed",
        !hexproof_blocks_targeting(&HexproofFilter::All, false, ColorIdentity::EMPTY, &[]),
    )?;
    Ok("hx_all".to_owned())
}

fn mp_14_hexproof_from_color_filters_matching_only() -> Result<String, String> {
    let f = HexproofFilter::Color(Color::Black);
    expect_true(
        "blk_blocked",
        hexproof_blocks_targeting(&f, true, ColorIdentity::from_color(Color::Black), &[]),
    )?;
    expect_true(
        "red_allowed",
        !hexproof_blocks_targeting(&f, true, ColorIdentity::from_color(Color::Red), &[]),
    )?;
    Ok("hx_color".to_owned())
}

fn mp_15_hexproof_from_card_type_case_insensitive() -> Result<String, String> {
    let f = HexproofFilter::CardType("Instant".to_owned());
    expect_true(
        "inst_blocked",
        hexproof_blocks_targeting(&f, true, ColorIdentity::EMPTY, &["instant"]),
    )?;
    expect_true(
        "sorc_allowed",
        !hexproof_blocks_targeting(&f, true, ColorIdentity::EMPTY, &["sorcery"]),
    )?;
    Ok("hx_type".to_owned())
}

fn mp_16_goad_cleared_on_player_left_game() -> Result<String, String> {
    let mut g = WaveFGoadTracker::new();
    g.goad_creature(ObjectId(5), PlayerId(2));
    g.on_player_left_game(PlayerId(2));
    expect_true("cleared", !g.is_goaded(ObjectId(5)))?;
    Ok("goad_leave".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Face-down (16)
        ParityCase {
            id: "fd-01",
            category: "face_down",
            run: fd_01_morph_starts_2_2,
        },
        ParityCase {
            id: "fd-02",
            category: "face_down",
            run: fd_02_morph_flips_special_action_no_stack,
        },
        ParityCase {
            id: "fd-03",
            category: "face_down",
            run: fd_03_megamorph_adds_plus_one_counter,
        },
        ParityCase {
            id: "fd-04",
            category: "face_down",
            run: fd_04_disguise_has_ward_two_while_face_down,
        },
        ParityCase {
            id: "fd-05",
            category: "face_down",
            run: fd_05_cloak_has_ward_two_while_face_down,
        },
        ParityCase {
            id: "fd-06",
            category: "face_down",
            run: fd_06_cloak_creature_turns_face_up,
        },
        ParityCase {
            id: "fd-07",
            category: "face_down",
            run: fd_07_cloak_non_creature_cannot_turn_face_up,
        },
        ParityCase {
            id: "fd-08",
            category: "face_down",
            run: fd_08_manifest_creature_turns_face_up,
        },
        ParityCase {
            id: "fd-09",
            category: "face_down",
            run: fd_09_manifest_instant_cannot_turn_face_up,
        },
        ParityCase {
            id: "fd-10",
            category: "face_down",
            run: fd_10_manifest_non_creature_perm_cannot_turn_face_up,
        },
        ParityCase {
            id: "fd-11",
            category: "face_down",
            run: fd_11_manifest_has_no_ward_two,
        },
        ParityCase {
            id: "fd-12",
            category: "face_down",
            run: fd_12_double_turn_face_up_rejected,
        },
        ParityCase {
            id: "fd-13",
            category: "face_down",
            run: fd_13_existing_counters_preserved_on_flip,
        },
        ParityCase {
            id: "fd-14",
            category: "face_down",
            run: fd_14_megamorph_stacks_with_existing_counters,
        },
        ParityCase {
            id: "fd-15",
            category: "face_down",
            run: fd_15_morph_non_creature_flips_cleanly,
        },
        ParityCase {
            id: "fd-16",
            category: "face_down",
            run: fd_16_serde_roundtrip,
        },
        // Split / Fuse / Aftermath / Adventure / Rooms (16)
        ParityCase {
            id: "sp-01",
            category: "split",
            run: sp_01_standard_split_off_stack_combined_mv,
        },
        ParityCase {
            id: "sp-02",
            category: "split",
            run: sp_02_standard_split_left_on_stack_mv,
        },
        ParityCase {
            id: "sp-03",
            category: "split",
            run: sp_03_standard_split_right_on_stack_mv,
        },
        ParityCase {
            id: "sp-04",
            category: "split",
            run: sp_04_fuse_both_from_hand_combines_mv,
        },
        ParityCase {
            id: "sp-05",
            category: "split",
            run: sp_05_fuse_both_from_graveyard_rejected,
        },
        ParityCase {
            id: "sp-06",
            category: "split",
            run: sp_06_fuse_single_half_from_graveyard_allowed,
        },
        ParityCase {
            id: "sp-07",
            category: "split",
            run: sp_07_aftermath_front_from_hand,
        },
        ParityCase {
            id: "sp-08",
            category: "split",
            run: sp_08_aftermath_second_from_graveyard_exiles,
        },
        ParityCase {
            id: "sp-09",
            category: "split",
            run: sp_09_aftermath_second_from_hand_rejected,
        },
        ParityCase {
            id: "sp-10",
            category: "split",
            run: sp_10_aftermath_front_from_graveyard_rejected,
        },
        ParityCase {
            id: "sp-11",
            category: "split",
            run: sp_11_adventure_off_stack_mv_is_creature_only,
        },
        ParityCase {
            id: "sp-12",
            category: "split",
            run: sp_12_adventure_half_resolves_to_exile_castable_later,
        },
        ParityCase {
            id: "sp-13",
            category: "split",
            run: sp_13_adventure_creature_cast_from_exile,
        },
        ParityCase {
            id: "sp-14",
            category: "split",
            run: sp_14_room_left_then_unlock_right_mv,
        },
        ParityCase {
            id: "sp-15",
            category: "split",
            run: sp_15_room_enter_right_then_unlock_left,
        },
        ParityCase {
            id: "sp-16",
            category: "split",
            run: sp_16_invalid_fuse_choice_on_standard_split,
        },
        // Level-Up / Class / Dungeon / Initiative (16)
        ParityCase {
            id: "lvl-01",
            category: "level_dungeon",
            run: lvl_01_level_up_starts_at_band_zero,
        },
        ParityCase {
            id: "lvl-02",
            category: "level_dungeon",
            run: lvl_02_level_up_advances_tiers,
        },
        ParityCase {
            id: "lvl-03",
            category: "level_dungeon",
            run: lvl_03_level_up_rejects_instant_speed,
        },
        ParityCase {
            id: "lvl-04",
            category: "level_dungeon",
            run: lvl_04_level_up_rejects_non_active_player,
        },
        ParityCase {
            id: "lvl-05",
            category: "level_dungeon",
            run: lvl_05_class_starts_at_level_one_cumulative,
        },
        ParityCase {
            id: "lvl-06",
            category: "level_dungeon",
            run: lvl_06_class_advances_sequentially_1_2_3,
        },
        ParityCase {
            id: "lvl-07",
            category: "level_dungeon",
            run: lvl_07_class_rejects_above_max,
        },
        ParityCase {
            id: "lvl-08",
            category: "level_dungeon",
            run: lvl_08_class_rejects_instant_speed,
        },
        ParityCase {
            id: "lvl-09",
            category: "level_dungeon",
            run: lvl_09_undercity_branch_left_path,
        },
        ParityCase {
            id: "lvl-10",
            category: "level_dungeon",
            run: lvl_10_undercity_branch_right_path,
        },
        ParityCase {
            id: "lvl-11",
            category: "level_dungeon",
            run: lvl_11_initiative_take_enters_secret_entrance,
        },
        ParityCase {
            id: "lvl-12",
            category: "level_dungeon",
            run: lvl_12_initiative_upkeep_ventures_holder_only,
        },
        ParityCase {
            id: "lvl-13",
            category: "level_dungeon",
            run: lvl_13_initiative_steal_on_combat_damage,
        },
        ParityCase {
            id: "lvl-14",
            category: "level_dungeon",
            run: lvl_14_initiative_completion_increments_counter,
        },
        ParityCase {
            id: "lvl-15",
            category: "level_dungeon",
            run: lvl_15_initiative_player_left_game_transfers,
        },
        ParityCase {
            id: "lvl-16",
            category: "level_dungeon",
            run: lvl_16_class_empty_abilities_level_zero,
        },
        // Multiplayer / Phasing / Ward / DEBT / Hexproof-From (16)
        ParityCase {
            id: "mp-01",
            category: "multi_def",
            run: mp_01_goad_excludes_goader_when_other_opponent_alive,
        },
        ParityCase {
            id: "mp-02",
            category: "multi_def",
            run: mp_02_goad_allows_goader_if_only_opponent_left,
        },
        ParityCase {
            id: "mp-03",
            category: "multi_def",
            run: mp_03_goad_clears_on_goaders_next_turn,
        },
        ParityCase {
            id: "mp-04",
            category: "multi_def",
            run: mp_04_monarch_end_step_draw_and_transfer,
        },
        ParityCase {
            id: "mp-05",
            category: "multi_def",
            run: mp_05_monarch_self_damage_does_not_transfer,
        },
        ParityCase {
            id: "mp-06",
            category: "multi_def",
            run: mp_06_monarch_player_left_game_transfers,
        },
        ParityCase {
            id: "mp-07",
            category: "multi_def",
            run: mp_07_phasing_out_and_in_no_ltb_etb,
        },
        ParityCase {
            id: "mp-08",
            category: "multi_def",
            run: mp_08_ward_paid_resolves,
        },
        ParityCase {
            id: "mp-09",
            category: "multi_def",
            run: mp_09_ward_unpaid_counters,
        },
        ParityCase {
            id: "mp-10",
            category: "multi_def",
            run: mp_10_ward_bypassed_by_uncounterable,
        },
        ParityCase {
            id: "mp-11",
            category: "multi_def",
            run: mp_11_protection_debt_all_four_domains,
        },
        ParityCase {
            id: "mp-12",
            category: "multi_def",
            run: mp_12_no_protection_allows_interaction,
        },
        ParityCase {
            id: "mp-13",
            category: "multi_def",
            run: mp_13_hexproof_all_blocks_opponent_not_self,
        },
        ParityCase {
            id: "mp-14",
            category: "multi_def",
            run: mp_14_hexproof_from_color_filters_matching_only,
        },
        ParityCase {
            id: "mp-15",
            category: "multi_def",
            run: mp_15_hexproof_from_card_type_case_insensitive,
        },
        ParityCase {
            id: "mp-16",
            category: "multi_def",
            run: mp_16_goad_cleared_on_player_left_game,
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
fn g158_mechanics_f_64_parity_scenarios_pass_deterministically() {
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
        "G158_4_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g158_mechanics_f_negative_mismatch_diagnostics_fail_loudly() {
    let mut p = fd(
        99,
        FaceDownMethod::Manifest,
        FaceDownCardKind::InstantOrSorcery,
    );
    let e1 = expect_true("manifest_instant_should_fail", p.turn_face_up().is_ok()).unwrap_err();
    assert!(e1.contains("MISMATCH[manifest_instant_should_fail]"));

    let e2 = expect_eq(
        "ward_bypass",
        resolve_ward(false, true),
        WardOutcome::CounteredUnpaid,
    )
    .unwrap_err();
    assert!(e2.contains("MISMATCH[ward_bypass]"));

    let e3 = expect_eq(
        "debt_dmg",
        evaluate_protection_debt(true, ProtectionDomain::Damage),
        DebtVerdict::Allowed,
    )
    .unwrap_err();
    assert!(e3.contains("MISMATCH[debt_dmg]"));
}
