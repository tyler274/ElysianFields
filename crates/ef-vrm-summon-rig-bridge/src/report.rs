//! Deterministic showcase runner and JSON report export for `ef-vrm-summon-rig-bridge`.

use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};
use crate::material::{
    default_summon_material_table, evaluate_hosiery_material, validate_material_table,
};
use crate::rig::{
    StageSlot, build_default_summon_binding, export_binding_capsules, preview_spring_bone_hair_sim,
};
use crate::timeline::{
    build_summon_choreography_plan, hash_bytes, hash_u64, step_summon_choreography,
    validate_summon_choreography_plan,
};

/// Deterministic showcase seed identifying the G43.3 VRM summon rig report.
pub const SHOWCASE_SEED: u64 = 0x4743_0003_5652_4D31;

/// Per-material optical evaluation record embedded in [`VrmSummonRigReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialShowcaseSummary {
    /// Material identifier key.
    pub material_id: String,
    /// Grazing-angle (`cos_theta_v = 0.35`) Beer-Lambert transmittance.
    pub grazing_transmittance: f32,
    /// Grazing-angle anisotropic microcylinder sheen.
    pub grazing_sheen: f32,
    /// Anti-aliased lattice coverage at 1.0 mm filter width.
    pub fishnet_coverage: f32,
    /// True if assigned an alpha-masked ray rule.
    pub alpha_masked: bool,
    /// True if all evaluated outputs were finite.
    pub all_finite: bool,
}

/// Complete deterministic showcase verification report for G43.3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrmSummonRigReport {
    /// Deterministic showcase seed.
    pub seed: u64,
    /// Number of validated humanoid VRM summon bindings.
    pub binding_count: usize,
    /// Total spring-bone chains validated across showcase bindings.
    pub spring_chain_count: usize,
    /// Total spring-bone nodes simulated across showcase bindings.
    pub spring_node_count: usize,
    /// Total body collider capsules exported for `ef-cloth-hair-sim`.
    pub collider_capsule_count: usize,
    /// True when all simulated hair/spring-bone nodes stayed finite.
    pub hair_sim_all_finite: bool,
    /// Number of validated hosiery presets in the material table.
    pub hosiery_preset_count: usize,
    /// Number of validated card-foil finishes in the material table.
    pub card_foil_finish_count: usize,
    /// Per-hosiery optical sample summaries.
    pub hosiery_samples: Vec<MaterialShowcaseSummary>,
    /// Number of choreography plans compiled and stepped across all kinds and pace modes.
    pub choreography_plan_count: usize,
    /// Total timeline events emitted during showcase playback.
    pub total_emitted_events: usize,
    /// True when every `InstantTacticalSkip` plan enforced `0 ms` blocking duration.
    pub all_skip_modes_zero_ms: bool,
    /// True when all materials, bindings, and timelines passed validation with zero NaN.
    pub all_invariants_passed: bool,
    /// Deterministic 64-bit FNV-1a digest sealing the report.
    pub digest: u64,
}

/// Runs the deterministic G43.3 showcase and returns a typed [`Result<VrmSummonRigReport>`].
pub fn try_run_vrm_summon_rig_showcase() -> Result<VrmSummonRigReport> {
    let bindings = [
        build_default_summon_binding("hero_stelle", "Stelle", 1001, StageSlot::Center, 0.92)?,
        build_default_summon_binding(
            "boss_aeon_echo",
            "Aeon Echo",
            2002,
            StageSlot::Upstage,
            1.35,
        )?,
    ];

    let mut spring_chain_count = 0usize;
    let mut spring_node_count = 0usize;
    let mut collider_capsule_count = 0usize;
    let mut hair_sim_all_finite = true;

    for binding in &bindings {
        spring_chain_count += binding.spring_chains.len();
        let capsules = export_binding_capsules(binding)?;
        collider_capsule_count += capsules.len();
        let (sim_nodes, _sim_caps, finite) = preview_spring_bone_hair_sim(binding, 4)?;
        spring_node_count += sim_nodes;
        hair_sim_all_finite &= finite;
    }

    let table = default_summon_material_table();
    validate_material_table(&table)?;

    let mut hosiery_samples = Vec::with_capacity(table.hosiery_entries.len());
    let mut all_samples_finite = true;
    for entry in &table.hosiery_entries {
        let eval = evaluate_hosiery_material(entry, 0.35, 1.15, [2.25, 2.25], 1.0)?;
        all_samples_finite &= eval.all_finite;
        hosiery_samples.push(MaterialShowcaseSummary {
            material_id: eval.material_id,
            grazing_transmittance: eval.optics_sample.transmittance,
            grazing_sheen: eval.optics_sample.anisotropic_sheen,
            fishnet_coverage: eval.fishnet_sample.coverage,
            alpha_masked: eval.alpha_masked,
            all_finite: eval.all_finite,
        });
    }

    let mut choreography_plan_count = 0usize;
    let mut total_emitted_events = 0usize;
    let mut all_skip_modes_zero_ms = true;

    for (idx, &kind) in ChoreographyKind::ALL.iter().enumerate() {
        for &mode in &AnimationPaceMode::ALL {
            let slot = StageSlot::ALL[idx % StageSlot::ALL.len()];
            let plan = build_summon_choreography_plan(
                "hero_stelle",
                SHOWCASE_SEED.wrapping_add(idx as u64),
                slot,
                kind,
                mode,
            )?;
            validate_summon_choreography_plan(&plan)?;
            if matches!(mode, AnimationPaceMode::InstantTacticalSkip)
                && (plan.blocking_duration_ms != 0 || plan.total_duration_ms != 0)
            {
                all_skip_modes_zero_ms = false;
            }
            let events = step_summon_choreography(&plan, 50)?;
            total_emitted_events += events.len();
            choreography_plan_count += 1;
        }
    }

    let all_invariants_passed = hair_sim_all_finite && all_samples_finite && all_skip_modes_zero_ms;

    let mut report = VrmSummonRigReport {
        seed: SHOWCASE_SEED,
        binding_count: bindings.len(),
        spring_chain_count,
        spring_node_count,
        collider_capsule_count,
        hair_sim_all_finite,
        hosiery_preset_count: table.hosiery_entries.len(),
        card_foil_finish_count: table.card_foil_entries.len(),
        hosiery_samples,
        choreography_plan_count,
        total_emitted_events,
        all_skip_modes_zero_ms,
        all_invariants_passed,
        digest: 0,
    };
    report.digest = compute_report_digest(&report);
    Ok(report)
}

/// Runs the deterministic G43.3 showcase and returns [`VrmSummonRigReport`].
///
/// # Panics
///
/// Panics only if an internal showcase invariant unexpectedly fails validation.
#[must_use]
pub fn run_vrm_summon_rig_showcase() -> VrmSummonRigReport {
    try_run_vrm_summon_rig_showcase().expect("G43.3 VRM summon rig showcase must succeed")
}

/// Runs the deterministic G43.3 showcase and serializes the report as pretty JSON.
///
/// # Panics
///
/// Panics only if showcase execution or JSON serialization unexpectedly fails.
#[must_use]
pub fn run_vrm_summon_rig_showcase_json() -> String {
    let report = try_run_vrm_summon_rig_showcase().and_then(|r| {
        serde_json::to_string_pretty(&r).map_err(|e| VrmSummonError::Serialization(e.to_string()))
    });
    report.expect("G43.3 VRM summon rig showcase JSON must serialize")
}

fn compute_report_digest(report: &VrmSummonRigReport) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    hash_u64(&mut h, report.seed);
    hash_u64(&mut h, report.binding_count as u64);
    hash_u64(&mut h, report.spring_chain_count as u64);
    hash_u64(&mut h, report.spring_node_count as u64);
    hash_u64(&mut h, report.collider_capsule_count as u64);
    hash_bytes(&mut h, &[u8::from(report.hair_sim_all_finite)]);
    hash_u64(&mut h, report.hosiery_preset_count as u64);
    hash_u64(&mut h, report.card_foil_finish_count as u64);
    hash_u64(&mut h, report.choreography_plan_count as u64);
    hash_u64(&mut h, report.total_emitted_events as u64);
    hash_bytes(&mut h, &[u8::from(report.all_skip_modes_zero_ms)]);
    hash_bytes(&mut h, &[u8::from(report.all_invariants_passed)]);
    for s in &report.hosiery_samples {
        hash_bytes(&mut h, s.material_id.as_bytes());
        hash_bytes(&mut h, &s.grazing_transmittance.to_bits().to_le_bytes());
        hash_bytes(&mut h, &s.grazing_sheen.to_bits().to_le_bytes());
        hash_bytes(&mut h, &s.fishnet_coverage.to_bits().to_le_bytes());
        hash_bytes(&mut h, &[u8::from(s.alpha_masked), u8::from(s.all_finite)]);
    }
    h
}
