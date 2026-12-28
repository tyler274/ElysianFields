//! Integration tests for `ef_gpu_pathtrace_tabletop::restir_reservoir_and_bounce_bounds`.

use ef_gpu_pathtrace_tabletop::{
    ARENA_ALIGNMENT_BYTES, DEFAULT_RAY_BOUNCES, DEFAULT_RESTIR_M_CAP, MAX_BYTES_PER_PIXEL,
    MAX_PATHTRACE_DIMENSION, MAX_RAY_BOUNCES, MAX_RESTIR_M_CAP, MAX_TILE_DIM,
    MAX_VRAM_TILE_BUFFER_BYTES, MIN_BYTES_PER_PIXEL, MIN_RAY_BOUNCES, MIN_RESTIR_M_CAP,
    PATHTRACE_BOUNDS_KANI_HARNESS_COUNT, PathtraceBoundsError, RestirTemporalState,
    TILE_BUFFER_ALIGN_BYTES, align_up_checked_u64, checked_tile_buffer_bytes, clamp_ray_bounces,
    clamp_restir_m, clamp_restir_m_cap,
};

#[test]
fn restir_m_cap_and_ray_bounce_clamping_hold() {
    assert_eq!(PATHTRACE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MAX_TILE_DIM, MAX_PATHTRACE_DIMENSION);
    assert_eq!(TILE_BUFFER_ALIGN_BYTES, ARENA_ALIGNMENT_BYTES);

    assert_eq!(clamp_restir_m_cap(0), MIN_RESTIR_M_CAP);
    assert_eq!(
        clamp_restir_m_cap(DEFAULT_RESTIR_M_CAP),
        DEFAULT_RESTIR_M_CAP
    );
    assert_eq!(clamp_restir_m_cap(u32::MAX), MAX_RESTIR_M_CAP);

    assert_eq!(clamp_restir_m(0, 20), MIN_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m(u32::MAX, 20), 20);
    assert_eq!(clamp_restir_m(u32::MAX, u32::MAX), MAX_RESTIR_M_CAP);

    let state = RestirTemporalState::new(32).accumulate_temporal(25, u32::MAX);
    assert_eq!(state.m_cap, 32);
    assert_eq!(state.sample_count_m, 32);

    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(DEFAULT_RAY_BOUNCES), DEFAULT_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);
}

#[test]
fn vram_tile_buffer_bytes_enforces_alignment_budget_and_overflow_guards() {
    assert_eq!(align_up_checked_u64(0, 16), Some(0));
    assert_eq!(align_up_checked_u64(1, 16), Some(16));
    assert_eq!(align_up_checked_u64(16, 16), Some(16));
    assert_eq!(align_up_checked_u64(u64::MAX, 16), None);
    assert_eq!(align_up_checked_u64(16, 0), None);

    let spec = checked_tile_buffer_bytes(64, 64, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES)
        .expect("valid tile buffer");
    assert_eq!(spec.aligned_bytes, 64 * 64 * 16 * 2);
    assert_eq!(spec.aligned_bytes % TILE_BUFFER_ALIGN_BYTES, 0);

    // Odd byte total rounds up to 16-byte alignment.
    let odd = checked_tile_buffer_bytes(3, 3, MIN_BYTES_PER_PIXEL, 1, 64)
        .expect("odd byte count should align up");
    assert_eq!(odd.aligned_bytes, 48);

    assert_eq!(
        checked_tile_buffer_bytes(0, 64, 16, 1, 1024),
        Err(PathtraceBoundsError::ZeroTileDimension {
            width: 0,
            height: 64,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(MAX_TILE_DIM + 1, 64, 16, 1, 1024),
        Err(PathtraceBoundsError::TileDimensionTooLarge {
            width: MAX_TILE_DIM + 1,
            height: 64,
            max_dim: MAX_TILE_DIM,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(64, 64, MAX_BYTES_PER_PIXEL + 1, 1, 1024),
        Err(PathtraceBoundsError::InvalidBytesPerPixel {
            bytes_per_pixel: MAX_BYTES_PER_PIXEL + 1,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(64, 64, 16, 0, 1024),
        Err(PathtraceBoundsError::ZeroLayerCount)
    );
    assert_eq!(
        checked_tile_buffer_bytes(MAX_TILE_DIM, MAX_TILE_DIM, MAX_BYTES_PER_PIXEL, 1, u64::MAX,),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded {
            required_bytes: 536_870_912,
            budget_bytes: MAX_VRAM_TILE_BUFFER_BYTES,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(
            MAX_TILE_DIM,
            MAX_TILE_DIM,
            MAX_BYTES_PER_PIXEL,
            u32::MAX,
            u64::MAX,
        ),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded {
            required_bytes: 536_870_912_u64 * u64::from(u32::MAX),
            budget_bytes: MAX_VRAM_TILE_BUFFER_BYTES,
        })
    );
}
