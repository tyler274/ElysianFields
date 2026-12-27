//! Integration tests for GemCAD & Intaglio permanence vault guards,
//! fixed-point integer optical bounds, relief depth validation, and
//! card power-bonus monotonicity.

use ef_gemology_catalog::{
    DesignKind, IntaglioReliefBoundsError, IntaglioReliefSpec, LearnedDesignEntry,
    LearnedDesignVault, MAX_FACET_ANGLE_MDEG, MAX_RI_MILLI, MAX_TILT_MDEG, MIN_FACET_ANGLE_MDEG,
    MIN_REMAINING_WALL_UM, MIN_RI_MILLI, MIN_TILT_MDEG, OpticalCutBoundsError, OpticalCutSpec,
    QualityTier, ReliefCarvingFace, VaultError, VaultInsertOutcome,
    card_power_bonus_from_optical_score, is_power_bonus_monotone_pair,
    validate_intaglio_relief_spec, validate_optical_cut_spec,
};

fn valid_cut() -> OpticalCutSpec {
    OpticalCutSpec {
        refractive_index_milli: 1_544, // quartz
        crown_angle_mdeg: 42_000,
        pavilion_angle_mdeg: 43_000,
        tilt_mdeg: 0,
        facet_count: 57,
    }
}

fn valid_relief() -> IntaglioReliefSpec {
    IntaglioReliefSpec {
        face: ReliefCarvingFace::PavilionReverse,
        host_thickness_um: 3_000,
        relief_depth_um: 2_400,
        width_px: 128,
        height_px: 128,
    }
}

#[test]
fn optical_cut_fixed_point_bounds_enforce_ri_angle_and_tilt() {
    assert!(validate_optical_cut_spec(valid_cut()).is_ok());

    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            refractive_index_milli: MIN_RI_MILLI - 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::RefractiveIndexOutOfBounds {
            value: MIN_RI_MILLI - 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            refractive_index_milli: MAX_RI_MILLI + 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::RefractiveIndexOutOfBounds {
            value: MAX_RI_MILLI + 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            crown_angle_mdeg: MIN_FACET_ANGLE_MDEG - 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::CrownAngleOutOfBounds {
            value: MIN_FACET_ANGLE_MDEG - 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            pavilion_angle_mdeg: MAX_FACET_ANGLE_MDEG + 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::PavilionAngleOutOfBounds {
            value: MAX_FACET_ANGLE_MDEG + 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            tilt_mdeg: MIN_TILT_MDEG - 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::TiltOutOfBounds {
            value: MIN_TILT_MDEG - 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            tilt_mdeg: MAX_TILT_MDEG + 1,
            ..valid_cut()
        }),
        Err(OpticalCutBoundsError::TiltOutOfBounds {
            value: MAX_TILT_MDEG + 1
        })
    );
}

#[test]
fn intaglio_relief_depth_validates_against_host_thickness_and_wall() {
    assert!(validate_intaglio_relief_spec(valid_relief()).is_ok());

    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            relief_depth_um: -1,
            ..valid_relief()
        }),
        Err(IntaglioReliefBoundsError::NegativeReliefDepth { value: -1 })
    );

    let max_safe = 3_000 - MIN_REMAINING_WALL_UM;
    assert!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            relief_depth_um: max_safe as i32,
            ..valid_relief()
        })
        .is_ok()
    );
    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            relief_depth_um: (max_safe + 1) as i32,
            ..valid_relief()
        }),
        Err(IntaglioReliefBoundsError::ReliefDepthExceedsHost {
            depth_um: max_safe + 1,
            host_thickness_um: 3_000,
            max_safe_um: max_safe,
        })
    );
}

#[test]
fn learned_design_vault_is_append_only_and_rejects_downgrades_and_conflicts() {
    let mut vault = LearnedDesignVault::new();
    let fine = LearnedDesignEntry {
        design_id: 42,
        kind: DesignKind::GemCadCut,
        tier: QualityTier::Fine,
        optical_score_bps: 7_500,
        version: 2,
        payload_hash_prefix: 0xAAAA_BBBB_CCCC_0001,
        optical_cut: Some(valid_cut()),
        relief: None,
    };

    assert_eq!(vault.learn(fine), Ok(VaultInsertOutcome::Inserted));
    assert_eq!(vault.len(), 1);
    assert_eq!(vault.learn(fine), Ok(VaultInsertOutcome::AlreadyPresent));

    // Deletion is always forbidden.
    assert_eq!(
        vault.attempt_delete(42),
        Err(VaultError::DeletionForbidden { design_id: 42 })
    );
    assert!(vault.contains(42));

    // Lower-tier overwrite rejected.
    let lower = LearnedDesignEntry {
        tier: QualityTier::Standard,
        ..fine
    };
    assert_eq!(
        vault.learn(lower),
        Err(VaultError::OverwriteByLowerTier {
            design_id: 42,
            existing: QualityTier::Fine,
            incoming: QualityTier::Standard,
        })
    );

    // Same-tier conflicting payload rejected.
    let conflict = LearnedDesignEntry {
        payload_hash_prefix: 0xDEAD_BEEF,
        ..fine
    };
    assert_eq!(
        vault.learn(conflict),
        Err(VaultError::ConflictingSameTierPayload {
            design_id: 42,
            existing_hash: 0xAAAA_BBBB_CCCC_0001,
            incoming_hash: 0xDEAD_BEEF,
        })
    );

    // Strictly higher tier with non-regressing score & version succeeds.
    let masterwork = LearnedDesignEntry {
        tier: QualityTier::Masterwork,
        optical_score_bps: 8_800,
        version: 3,
        payload_hash_prefix: 0xAAAA_BBBB_CCCC_0002,
        ..fine
    };
    assert_eq!(
        vault.learn(masterwork),
        Ok(VaultInsertOutcome::UpgradedTier)
    );
    assert_eq!(
        vault.get(42).expect("retained").tier,
        QualityTier::Masterwork
    );

    // Relief entry with valid spec succeeds.
    let relief_entry = LearnedDesignEntry {
        design_id: 77,
        kind: DesignKind::ReverseIntaglioRelief,
        tier: QualityTier::Standard,
        optical_score_bps: 5_000,
        version: 1,
        payload_hash_prefix: 0x1234,
        optical_cut: None,
        relief: Some(valid_relief()),
    };
    assert_eq!(vault.learn(relief_entry), Ok(VaultInsertOutcome::Inserted));
    assert_eq!(vault.len(), 2);
}

#[test]
fn card_power_bonus_is_monotone_across_tiers_and_scores() {
    let scores = [0_u16, 1_000, 2_500, 5_000, 7_500, 10_000, 12_000];
    for t1 in 0_u8..=4 {
        for t2 in t1..=4 {
            let tier1 = QualityTier::from_rank(t1);
            let tier2 = QualityTier::from_rank(t2);
            for (i, &s1) in scores.iter().enumerate() {
                for &s2 in &scores[i..] {
                    assert!(is_power_bonus_monotone_pair(tier1, s1, tier2, s2));
                    assert!(
                        card_power_bonus_from_optical_score(tier2, s2)
                            >= card_power_bonus_from_optical_score(tier1, s1)
                    );
                }
            }
        }
    }
}
