use ef_vfx_summon::{
    BurstAllocationOutcome, LOD_FAR_MAX_MM, LOD_MID_MAX_MM, LOD_NEAR_MAX_MM, MAX_PARTICLE_CAP_HIGH,
    MAX_PARTICLE_CAP_LOW, MAX_PARTICLE_CAP_MEDIUM, MAX_PARTICLE_CAP_ULTRA, ParticleBudgetError,
    ParticleBudgetPool, ParticleLodBand, SummonPhase, VfxQualityTier, clamp_burst_request_pure,
    classify_lod_band_pure,
};

#[test]
fn lod_bands_burst_clamping_and_zero_fail_closed_checks() {
    assert_eq!(classify_lod_band_pure(0), ParticleLodBand::Near);
    assert_eq!(
        classify_lod_band_pure(LOD_NEAR_MAX_MM),
        ParticleLodBand::Near
    );
    assert_eq!(
        classify_lod_band_pure(LOD_NEAR_MAX_MM + 1),
        ParticleLodBand::Mid
    );
    assert_eq!(classify_lod_band_pure(LOD_MID_MAX_MM), ParticleLodBand::Mid);
    assert_eq!(
        classify_lod_band_pure(LOD_MID_MAX_MM + 1),
        ParticleLodBand::Far
    );
    assert_eq!(classify_lod_band_pure(LOD_FAR_MAX_MM), ParticleLodBand::Far);
    assert_eq!(
        classify_lod_band_pure(LOD_FAR_MAX_MM + 1),
        ParticleLodBand::Culled
    );
    assert!(ParticleLodBand::Culled.is_culled());

    assert_eq!(VfxQualityTier::Low.particle_cap(), MAX_PARTICLE_CAP_LOW);
    assert_eq!(
        VfxQualityTier::Medium.particle_cap(),
        MAX_PARTICLE_CAP_MEDIUM
    );
    assert_eq!(VfxQualityTier::High.particle_cap(), MAX_PARTICLE_CAP_HIGH);
    assert_eq!(VfxQualityTier::Ultra.particle_cap(), MAX_PARTICLE_CAP_ULTRA);

    assert_eq!(clamp_burst_request_pure(1000, 384, 1_000), 384);
    assert_eq!(clamp_burst_request_pure(200, 384, 12_000), 100);
    assert_eq!(clamp_burst_request_pure(200, 384, 30_000), 50);
    assert_eq!(clamp_burst_request_pure(200, 384, 50_000), 0);

    assert_eq!(
        ParticleBudgetPool::with_custom_cap(VfxQualityTier::Low, 0),
        Err(ParticleBudgetError::ZeroBudgetCap)
    );
    let mut pool = ParticleBudgetPool::new(VfxQualityTier::Low);
    assert_eq!(
        pool.request_burst(0, 1_000, SummonPhase::BossRoar),
        Err(ParticleBudgetError::ZeroBurstRequest)
    );
    assert!(pool.is_conserved());
}

#[test]
fn particle_pool_conservation_exhaustion_and_tier_downgrade() {
    let mut pool =
        ParticleBudgetPool::with_custom_cap(VfxQualityTier::High, 100).expect("valid custom cap");
    assert_eq!(pool.cap(), 100);

    // Near BossRoar burst granted at 100% weight.
    let first = pool
        .request_burst(60, 2_000, SummonPhase::BossRoar)
        .expect("first burst");
    assert_eq!(
        first,
        BurstAllocationOutcome {
            lod_band: ParticleLodBand::Near,
            requested: 60,
            granted: 60,
            dropped: 0,
            active_after: 60,
        }
    );

    // Mid-distance CircleIgnite burst clamps and saturates against remaining headroom (40).
    let second = pool
        .request_burst(120, 12_000, SummonPhase::CircleIgnite)
        .expect("partial burst");
    assert_eq!(second.lod_band, ParticleLodBand::Mid);
    assert_eq!(second.granted, 40);
    assert_eq!(second.dropped, 80);
    assert_eq!(second.active_after, 100);
    assert_eq!(pool.headroom(), 0);
    assert!(pool.is_conserved());

    // Exhausted pool rejects non-culled requests fail-closed.
    assert_eq!(
        pool.request_burst(10, 1_000, SummonPhase::HologramRise),
        Err(ParticleBudgetError::BudgetExhausted {
            active: 100,
            cap: 100
        })
    );

    // Culled burst succeeds with 0 granted and increments culled counter.
    let culled = pool
        .request_burst(50, LOD_FAR_MAX_MM + 500, SummonPhase::BossRoar)
        .expect("culled burst");
    assert_eq!(culled.granted, 0);
    assert_eq!(culled.dropped, 50);
    assert_eq!(pool.culled_bursts(), 1);

    // Completed phase also culls to 0 particles.
    let completed = pool
        .request_burst(20, 1_000, SummonPhase::Completed)
        .expect("completed phase burst");
    assert_eq!(completed.granted, 0);
    assert_eq!(pool.culled_bursts(), 2);

    // Retire more than active saturates safely.
    assert_eq!(pool.retire(500), 100);
    assert_eq!(pool.active(), 0);
    assert!(pool.is_conserved());

    // Tier downgrade trims active particles above new tier cap while preserving conservation.
    let mut big = ParticleBudgetPool::new(VfxQualityTier::Ultra);
    for _ in 0..2 {
        big.request_burst(512, 1_000, SummonPhase::BossRoar)
            .expect("fill ultra pool");
    }
    assert_eq!(big.active(), 1_024);
    let trimmed = big.set_tier(VfxQualityTier::Low);
    assert_eq!(trimmed, 768);
    assert_eq!(big.active(), MAX_PARTICLE_CAP_LOW);
    assert!(big.is_conserved());
}
