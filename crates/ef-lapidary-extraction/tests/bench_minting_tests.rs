//! Integration tests exercising `ef_lapidary_extraction::bench` with the real
//! `bevy-gemcut-core` geometry builder, spectral raytracer, and Snell-refracted
//! intaglio relief-march evaluator.

use bevy_gemcut_core::{CarvingFinish, IntaglioMode, PresetCut, RaytraceConfig, ReliefArchetype};
use ef_lapidary_extraction::{
    BenchCutSource, BenchMintError, BenchMintRequest, IntaglioRequest, IntaglioTier,
    LearnedDesignId, LearnedDesignRecord, MasterIntaglioSchematicId, MasterIntaglioSchematicRecord,
    MaterialTier, MineralGrade, MineralSpecies, PlayerVault, RoughMineralLot, evaluate_cut_optics,
    mint_forged_card_from_gemcut,
};

fn test_bench_config() -> RaytraceConfig {
    RaytraceConfig {
        grid_res: 18,
        max_bounces: 12,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    }
}

fn setup_vault_with_design_and_lot(
    lot: RoughMineralLot,
    secured: bool,
) -> (PlayerVault, LearnedDesignId) {
    let mut vault = PlayerVault::new_with_starter_deck(
        "bench-tester",
        1,
        "Starter Anchor",
        vec![(100, "starter:anchor".to_owned())],
    );
    let design_id = LearnedDesignId(10);
    assert!(vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Round Brilliant",
        8,
        MaterialTier::Relic,
        10,
    )));
    if secured {
        vault.satchel.deposit_secured(lot);
    } else {
        vault.satchel.loot_to_satchel(lot);
    }
    (vault, design_id)
}

#[test]
fn real_gemcut_diamond_outperforms_quartz_in_dispersion_fire_and_mints_card() {
    let cfg = test_bench_config();
    let diamond_preview = evaluate_cut_optics(
        &BenchCutSource::Preset(PresetCut::RoundBrilliant),
        MineralSpecies::Diamond,
        Some(&cfg),
    )
    .expect("diamond preview succeeds");
    let quartz_preview = evaluate_cut_optics(
        &BenchCutSource::Preset(PresetCut::RoundBrilliant),
        MineralSpecies::Quartz,
        Some(&cfg),
    )
    .expect("quartz preview succeeds");

    println!(
        "DIAMOND_ROUND_BRILLIANT raw=(iso={:.4}, cos={:.4}, fire={:.4}, scint={:.4}, win={:.4}, rays={}) bps=({}, {}, {}, {}, {}) facets={} vol={:.4}",
        diamond_preview.raw_optics.iso_brightness,
        diamond_preview.raw_optics.cos_brightness,
        diamond_preview.raw_optics.fire,
        diamond_preview.raw_optics.scintillation,
        diamond_preview.raw_optics.windowing,
        diamond_preview.rays_traced,
        diamond_preview.optics_bps.iso_bps,
        diamond_preview.optics_bps.cos_bps,
        diamond_preview.optics_bps.fire_bps,
        diamond_preview.optics_bps.scintillation_bps,
        diamond_preview.optics_bps.windowing_penalty_bps,
        diamond_preview.facet_count,
        diamond_preview.mesh_volume_mm3,
    );
    println!(
        "QUARTZ_ROUND_BRILLIANT raw=(iso={:.4}, cos={:.4}, fire={:.4}, scint={:.4}, win={:.4}, rays={}) bps=({}, {}, {}, {}, {}) facets={} vol={:.4}",
        quartz_preview.raw_optics.iso_brightness,
        quartz_preview.raw_optics.cos_brightness,
        quartz_preview.raw_optics.fire,
        quartz_preview.raw_optics.scintillation,
        quartz_preview.raw_optics.windowing,
        quartz_preview.rays_traced,
        quartz_preview.optics_bps.iso_bps,
        quartz_preview.optics_bps.cos_bps,
        quartz_preview.optics_bps.fire_bps,
        quartz_preview.optics_bps.scintillation_bps,
        quartz_preview.optics_bps.windowing_penalty_bps,
        quartz_preview.facet_count,
        quartz_preview.mesh_volume_mm3,
    );

    assert!(diamond_preview.rays_traced > 100);
    assert!(quartz_preview.rays_traced > 100);
    assert!(
        diamond_preview.optics_bps.fire_bps > quartz_preview.optics_bps.fire_bps,
        "diamond fire ({}) must exceed quartz fire ({})",
        diamond_preview.optics_bps.fire_bps,
        quartz_preview.optics_bps.fire_bps
    );

    let (mut d_vault, d_design) = setup_vault_with_design_and_lot(
        RoughMineralLot::new(
            701,
            MineralSpecies::Diamond,
            MineralGrade::Imperial,
            520,
            "prism-vault",
        ),
        true,
    );
    let essex_id = MasterIntaglioSchematicId(900);
    assert!(
        d_vault.learn_intaglio_schematic(MasterIntaglioSchematicRecord::new(
            essex_id,
            "Starborn Sovereign Bust",
            "starborn_sovereign",
            ef_lapidary_extraction::AscendancyGrade::Flawless,
            true,
            25,
        ))
    );

    let d_receipt = mint_forged_card_from_gemcut(
        &mut d_vault,
        &BenchMintRequest {
            base_card_id: "card:trailblazer-crown".to_owned(),
            forged_instance_id: 9001,
            design_id: d_design,
            secured_lot_id: 701,
            cut: BenchCutSource::AscDiagram(PresetCut::RoundBrilliant.to_asc().to_owned()),
            raytrace_config: Some(cfg.clone()),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::GildedEnamel,
                archetype: ReliefArchetype::StarbornCrest,
                master_schematic_id: Some(essex_id),
            }),
        },
    )
    .expect("diamond mint succeeds");

    let (mut q_vault, q_design) = setup_vault_with_design_and_lot(
        RoughMineralLot::new(
            702,
            MineralSpecies::Quartz,
            MineralGrade::Low,
            100,
            "quarry",
        ),
        true,
    );
    let q_receipt = mint_forged_card_from_gemcut(
        &mut q_vault,
        &BenchMintRequest {
            base_card_id: "card:trailblazer-crown".to_owned(),
            forged_instance_id: 9002,
            design_id: q_design,
            secured_lot_id: 702,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg),
            intaglio: None,
        },
    )
    .expect("quartz mint succeeds");

    println!(
        "MINTED_DIAMOND score_bps={} grade={:?} intaglio_tier={:?} fire_bps={} iso_bps={} cos_bps={} win_bps={} hit_relief={} tir_framed={}",
        d_receipt.card.score.final_bps,
        d_receipt.card.score.grade,
        d_receipt.intaglio_tier,
        d_receipt.optics_bps.fire_bps,
        d_receipt.optics_bps.iso_bps,
        d_receipt.optics_bps.cos_bps,
        d_receipt.optics_bps.windowing_penalty_bps,
        d_receipt
            .intaglio_evaluation
            .expect("intaglio eval present")
            .hit_relief,
        d_receipt
            .intaglio_evaluation
            .expect("intaglio eval present")
            .tir_framed,
    );
    println!(
        "MINTED_QUARTZ score_bps={} grade={:?} intaglio_tier={:?} fire_bps={} iso_bps={} cos_bps={} win_bps={}",
        q_receipt.card.score.final_bps,
        q_receipt.card.score.grade,
        q_receipt.intaglio_tier,
        q_receipt.optics_bps.fire_bps,
        q_receipt.optics_bps.iso_bps,
        q_receipt.optics_bps.cos_bps,
        q_receipt.optics_bps.windowing_penalty_bps,
    );

    assert!(d_receipt.mineral_consumed);
    assert!(d_receipt.design_preserved);
    assert!(d_vault.grimoire().contains(d_design));
    assert!(d_vault.grimoire().contains_intaglio_schematic(essex_id));
    assert!(d_vault.satchel.secured_stash().is_empty());
    assert!(d_receipt.card.score.final_bps > q_receipt.card.score.final_bps);
    assert!(d_receipt.card.score.grade > q_receipt.card.score.grade);
    assert_eq!(q_receipt.intaglio_tier, IntaglioTier::None);
}

#[test]
fn bench_fails_closed_for_unsecured_mineral_unlearned_design_and_missing_essex_schematic() {
    let cfg = test_bench_config();

    // 1. Mineral still in raid_satchel fails closed.
    let (mut vault, design_id) = setup_vault_with_design_and_lot(
        RoughMineralLot::new(
            11,
            MineralSpecies::Diamond,
            MineralGrade::Fine,
            200,
            "sector-a",
        ),
        false,
    );
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 500,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: None,
        },
    )
    .expect_err("unsecured raid satchel lot must fail");
    assert_eq!(err, BenchMintError::MineralUnsecured { lot_id: 11 });
    assert_eq!(vault.satchel.raid_satchel().len(), 1);

    // 2. Mineral still in safe_pocket fails closed until extracted.
    vault
        .satchel
        .move_satchel_to_safe_pocket(11)
        .expect("move to safe pocket");
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 500,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: None,
        },
    )
    .expect_err("safe pocket lot must fail before extraction");
    assert_eq!(err, BenchMintError::MineralUnsecured { lot_id: 11 });
    assert_eq!(vault.satchel.safe_pocket().len(), 1);

    // Extract so subsequent checks test design/schematic authorization.
    let _ = vault.satchel.extract();
    assert_eq!(vault.satchel.secured_stash().len(), 1);

    // 3. Unlearned design fails closed without consuming mineral.
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 501,
            design_id: LearnedDesignId(999),
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: None,
        },
    )
    .expect_err("unlearned design must fail");
    assert_eq!(
        err,
        BenchMintError::DesignNotLearned {
            design_id: LearnedDesignId(999)
        }
    );
    assert_eq!(vault.satchel.secured_stash().len(), 1);

    // 4. EssexCrystal without master schematic fails closed.
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 502,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::Polished,
                archetype: ReliefArchetype::CrownedSilhouette,
                master_schematic_id: None,
            }),
        },
    )
    .expect_err("essex without schematic must fail");
    assert_eq!(err, BenchMintError::MasterSchematicRequired);
    assert_eq!(vault.satchel.secured_stash().len(), 1);

    // 5. EssexCrystal with unlearned schematic ID fails closed.
    let missing_sid = MasterIntaglioSchematicId(404);
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 503,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::FrostedMatte,
                archetype: ReliefArchetype::CrescentProfile,
                master_schematic_id: Some(missing_sid),
            }),
        },
    )
    .expect_err("essex with unlearned schematic must fail");
    assert_eq!(
        err,
        BenchMintError::MasterSchematicNotLearned {
            schematic_id: missing_sid
        }
    );
    assert_eq!(vault.satchel.secured_stash().len(), 1);

    // 6. EssexCrystal with non-essex-capable schematic fails closed.
    let weak_sid = MasterIntaglioSchematicId(405);
    assert!(
        vault.learn_intaglio_schematic(MasterIntaglioSchematicRecord::new(
            weak_sid,
            "Basic Front Signet",
            "signet",
            ef_lapidary_extraction::AscendancyGrade::Prismatic,
            false,
            50,
        ))
    );
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 504,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::LuminescentInlay,
                archetype: ReliefArchetype::StarbornCrest,
                master_schematic_id: Some(weak_sid),
            }),
        },
    )
    .expect_err("non-essex schematic must fail for essex crystal");
    assert_eq!(
        err,
        BenchMintError::SchematicNotEssexCapable {
            schematic_id: weak_sid
        }
    );
    assert_eq!(vault.satchel.secured_stash().len(), 1);

    // 7. Malformed .asc fails closed without consuming mineral.
    let err = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:test".to_owned(),
            forged_instance_id: 505,
            design_id,
            secured_lot_id: 11,
            cut: BenchCutSource::AscDiagram("NotGemCad 1.0\n".to_owned()),
            raytrace_config: None,
            intaglio: None,
        },
    )
    .expect_err("malformed asc must fail");
    assert!(matches!(err, BenchMintError::GemFormat(_)));
    assert_eq!(vault.satchel.secured_stash().len(), 1);
}

#[test]
fn intaglio_modes_exhibit_increasing_snell_parallax_on_real_relief() {
    let cfg = test_bench_config();
    let (mut vault, design_id) = setup_vault_with_design_and_lot(
        RoughMineralLot::new(
            801,
            MineralSpecies::Diamond,
            MineralGrade::Imperial,
            520,
            "prism-vault",
        ),
        true,
    );
    vault.satchel.deposit_secured(RoughMineralLot::new(
        802,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        520,
        "prism-vault",
    ));
    vault.satchel.deposit_secured(RoughMineralLot::new(
        803,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        520,
        "prism-vault",
    ));
    let essex_id = MasterIntaglioSchematicId(901);
    assert!(
        vault.learn_intaglio_schematic(MasterIntaglioSchematicRecord::new(
            essex_id,
            "Sovereign Essex Dome",
            "sovereign_dome",
            ef_lapidary_extraction::AscendancyGrade::Flawless,
            true,
            100,
        ))
    );

    let front = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:intaglio-a".to_owned(),
            forged_instance_id: 9101,
            design_id,
            secured_lot_id: 801,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::FrontTableIntaglio,
                finish: CarvingFinish::Polished,
                archetype: ReliefArchetype::StarbornCrest,
                master_schematic_id: None,
            }),
        },
    )
    .expect("front intaglio mint")
    .intaglio_evaluation
    .expect("front eval");

    let reverse = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:intaglio-b".to_owned(),
            forged_instance_id: 9102,
            design_id,
            secured_lot_id: 802,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg.clone()),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::ReversePavilionIntaglio,
                finish: CarvingFinish::FrostedMatte,
                archetype: ReliefArchetype::StarbornCrest,
                master_schematic_id: None,
            }),
        },
    )
    .expect("reverse intaglio mint")
    .intaglio_evaluation
    .expect("reverse eval");

    let essex = mint_forged_card_from_gemcut(
        &mut vault,
        &BenchMintRequest {
            base_card_id: "card:intaglio-c".to_owned(),
            forged_instance_id: 9103,
            design_id,
            secured_lot_id: 803,
            cut: BenchCutSource::Preset(PresetCut::RoundBrilliant),
            raytrace_config: Some(cfg),
            intaglio: Some(IntaglioRequest {
                mode: IntaglioMode::EssexDomeReverseIntaglio,
                finish: CarvingFinish::GildedEnamel,
                archetype: ReliefArchetype::StarbornCrest,
                master_schematic_id: Some(essex_id),
            }),
        },
    )
    .expect("essex intaglio mint")
    .intaglio_evaluation
    .expect("essex eval");

    let p_front = front.parallax_x_bps.abs() + front.parallax_y_bps.abs();
    let p_rev = reverse.parallax_x_bps.abs() + reverse.parallax_y_bps.abs();
    let p_essex = essex.parallax_x_bps.abs() + essex.parallax_y_bps.abs();

    println!("PARALLAX front={p_front} reverse={p_rev} essex={p_essex}");
    assert!(
        p_rev >= p_front,
        "reverse parallax ({p_rev}) >= front ({p_front})"
    );
    assert!(
        p_essex >= p_rev,
        "essex parallax ({p_essex}) >= reverse ({p_rev})"
    );
    assert!(vault.grimoire().contains(design_id));
    assert!(vault.grimoire().contains_intaglio_schematic(essex_id));
}
