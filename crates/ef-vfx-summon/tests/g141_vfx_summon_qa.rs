#![forbid(unsafe_code)]

//! G141 QA verifying summon sequence determinism, non-finite timestamp
//! sanitization, particle budget conservation, LOD culling, and shader catalog
//! validity.

use ef_hsr_sets::PathIdentity;
use ef_vfx_summon::{
    LOD_FAR_MAX_MM, MAX_LOD_DISTANCE_MM, MAX_PARTICLE_CAP_HIGH, MAX_PARTICLE_CAP_LOW,
    ParticleBudgetPool, ParticleLodBand, ShaderAssetCatalog, SummonPhase, SummonSequence,
    VfxQualityTier, classify_lod_band_pure,
};

#[test]
fn summon_sequence_sanitizes_non_finite_times_and_stays_deterministic() {
    let mut seq_a = SummonSequence::new(
        "seq-1",
        "Hologram Test",
        PathIdentity::Destruction,
        None,
        2.0,
    );
    let seq_b = SummonSequence::new(
        "seq-1",
        "Hologram Test",
        PathIdentity::Destruction,
        None,
        2.0,
    );

    for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 99.0] {
        let pa = seq_a.sample_at(bad_t);
        let pb = seq_b.sample_at(bad_t);
        assert_eq!(pa, pb);
        assert!(pa.position.iter().all(|v| v.is_finite()));
        assert!(pa.look_at.iter().all(|v| v.is_finite()));
    }

    assert_eq!(seq_a.advance(f32::NAN), SummonPhase::CardZoom);
    assert_eq!(seq_a.advance(f32::NEG_INFINITY), SummonPhase::CardZoom);
    let _ = seq_a.advance(f32::INFINITY);
    let _ = seq_a.advance(10.0);
    assert!(seq_a.is_completed());
    assert_eq!(seq_a.current_phase(), SummonPhase::Completed);

    // Non-positive or NaN durations fall back safely to 1.0s.
    let safe_dur = SummonSequence::new("seq-2", "Safe", PathIdentity::Remembrance, None, f32::NAN);
    assert_eq!(safe_dur.duration_secs, 1.0);
}

#[test]
fn particle_budget_pool_conserves_counts_across_lod_and_tier_changes() {
    assert_eq!(classify_lod_band_pure(0), ParticleLodBand::Near);
    assert_eq!(classify_lod_band_pure(LOD_FAR_MAX_MM), ParticleLodBand::Far);
    assert!(classify_lod_band_pure(LOD_FAR_MAX_MM + 1).is_culled());
    assert!(classify_lod_band_pure(MAX_LOD_DISTANCE_MM).is_culled());

    let mut pool = ParticleBudgetPool::new(VfxQualityTier::High);
    assert_eq!(pool.cap(), MAX_PARTICLE_CAP_HIGH);

    let near = pool
        .request_burst(u32::MAX, 500, SummonPhase::HologramRise)
        .expect("near burst");
    assert!(near.granted > 0);
    assert!(pool.active() <= pool.cap());
    assert!(pool.is_conserved());

    let culled = pool
        .request_burst(200, LOD_FAR_MAX_MM + 100, SummonPhase::HologramRise)
        .expect("far burst culled");
    assert_eq!(culled.granted, 0);
    assert!(pool.culled_bursts() >= 1);
    assert!(pool.is_conserved());

    let _ = pool.set_tier(VfxQualityTier::Low);
    assert_eq!(pool.cap(), MAX_PARTICLE_CAP_LOW);
    assert!(pool.active() <= pool.cap());
    assert!(pool.is_conserved());

    let retired = pool.retire(u32::MAX);
    assert_eq!(pool.active(), 0);
    assert!(retired > 0);
    assert!(pool.is_conserved());
}

#[test]
fn shader_asset_catalog_validates_all_builtin_summon_shaders() {
    let catalog = ShaderAssetCatalog::embedded();
    catalog
        .validate_catalog()
        .expect("embedded WGSL shaders valid");
    assert_eq!(catalog.entries().len(), 3);
}
