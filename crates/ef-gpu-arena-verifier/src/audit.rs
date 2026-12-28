//! Multi-platform VRAM tier budget audits, uniform alignment verification,
//! and 300-frame zero-leak soak reporting bridging `ef-render-pathtrace`,
//! `ef-render-viewport-plan`, and `ef-viewport-wgpu-bridge`.

use ef_render_pathtrace::{NRC_ENTRY_VRAM_BYTES, TargetProfile};
use ef_render_viewport_plan::{
    HosieryWeaveKind, PlatformRenderTarget, plan_all_platform_viewports_showcase,
};
use ef_viewport_wgpu_bridge::{
    HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock, build_hosiery_uniform_block,
    build_wgpu_pass_descriptors_showcase,
};
use serde::{Deserialize, Serialize};

use crate::arena::{
    ArenaError, GpuArenaAllocator, GpuArenaKind, checked_reservoir_ring_bytes, high_water_ratio_bps,
};

/// Bytes in one mebibyte (1024 x 1024).
pub const BYTES_PER_MIB: u64 = 1024 * 1024;

/// Required byte alignment for uniform parameter blocks bound to shaders.
pub const HOSIERY_UNIFORM_ALIGNMENT_BYTES: usize = 16;

/// Default frame count exercised by the showcase zero-leak soak audit.
pub const SHOWCASE_SOAK_FRAMES: u32 = 300;

/// Per-arena capacity and peak utilization snapshot for one target platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaTierCap {
    /// Audited GPU arena category.
    pub arena_kind: GpuArenaKind,
    /// Configured arena capacity in bytes.
    pub capacity_bytes: u64,
    /// Hard tier budget limit in bytes.
    pub limit_bytes: u64,
    /// Peak live bytes observed during the platform smoke check.
    pub peak_live_bytes: u64,
    /// Peak utilization ratio in basis points (`0..=10_000`).
    pub high_water_ratio_bps: u32,
    /// Whether both capacity and peak usage stayed strictly inside the limit.
    pub within_budget: bool,
}

/// Consolidated VRAM tier and pass-descriptor audit for one target platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformArenaAudit {
    /// Platform render target evaluated.
    pub target: PlatformRenderTarget,
    /// Matching budget profile label from `ef-render-pathtrace`.
    pub profile_label: String,
    /// Number of compiled render-graph passes verified.
    pub pass_count: usize,
    /// Planned VRAM footprint reported by `ef-render-viewport-plan` in MiB.
    pub planned_vram_mb: u32,
    /// Hard combined VRAM cap reported by `ef-render-pathtrace` in MiB.
    pub budget_vram_mb: u32,
    /// Whether compiled pass bindings satisfy browser WebGPU compatibility.
    pub webgpu_compatible: bool,
    /// Whether online Neural Radiance Cache budget is enabled on this tier.
    pub nrc_budget_bytes: u64,
    /// Exact ReSTIR reservoir ring byte footprint computed without overflow.
    pub reservoir_ring_bytes: u64,
    /// Sum of configured per-arena capacities in bytes.
    pub total_arena_capacity_bytes: u64,
    /// Combined hard VRAM cap in bytes.
    pub vram_limit_bytes: u64,
    /// Per-arena budget breakdown.
    pub arenas: Vec<ArenaTierCap>,
    /// Whether every arena and total capacity stayed within the tier budget.
    pub all_arenas_within_budget: bool,
    /// Whether every arena passed exact byte conservation checks.
    pub conservation_verified: bool,
}

/// Alignment and packing verification summary for [`HosieryUniformBlock`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HosieryUniformAlignmentAudit {
    /// Exact `size_of::<HosieryUniformBlock>()` in bytes (expected `48`).
    pub block_size_bytes: usize,
    /// Required uniform buffer alignment in bytes (expected `16`).
    pub required_alignment_bytes: usize,
    /// Whether `block_size_bytes == 48` and is divisible by `16`.
    pub size_is_aligned: bool,
    /// Number of canonical hosiery weave blocks verified.
    pub verified_weave_count: usize,
    /// Whether every packed block allocated inside `HosieryUniformBuffer` at a 16-byte offset.
    pub arena_alloc_aligned: bool,
    /// Whether every trailing padding byte (`[36..48]`) remained zeroed.
    pub all_padding_zeroed: bool,
}

/// Deterministic multi-frame soak result checking leak freedom and high-water stability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakAuditResult {
    /// Number of complete frames executed.
    pub frame_count: u32,
    /// Total allocations performed across all frames.
    pub total_allocs: u64,
    /// Total releases performed across all frames.
    pub total_frees: u64,
    /// Peak live bytes measured during frame 0.
    pub first_frame_peak_bytes: u64,
    /// Peak live bytes measured across the final frame (`frame_count - 1`).
    pub final_frame_peak_bytes: u64,
    /// High-water growth between frame 0 and final frame (must be `0`).
    pub high_water_growth_bytes: u64,
    /// Live bytes remaining after soak completion (expected `0` once persistent state is freed).
    pub end_live_bytes: u64,
    /// Free bytes remaining after soak completion (must equal capacity).
    pub end_free_bytes: u64,
    /// Whether byte conservation succeeded after every single frame.
    pub conservation_verified: bool,
    /// Whether every transient and persistent allocation was cleanly released.
    pub zero_leak_verified: bool,
    /// Whether peak live memory exhibited zero monotonic growth.
    pub zero_growth_verified: bool,
}

/// Complete cross-platform GPU arena, descriptor alignment, and soak audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuArenaAuditReport {
    /// Per-platform tier budget audits (Desktop RT, Mobile hybrid RT, Browser WebGPU).
    pub platforms: Vec<PlatformArenaAudit>,
    /// Hosiery uniform block size/alignment/padding audit.
    pub hosiery_alignment: HosieryUniformAlignmentAudit,
    /// 300-frame zero-leak, zero-growth soak audit result.
    pub soak: SoakAuditResult,
    /// Overall pass/fail gate across all platforms, alignment, and soak checks.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest over the audit report.
    pub report_digest: u64,
}

/// Return the strict per-arena byte limit derived from a `TargetProfile`.
#[must_use]
pub const fn arena_tier_limit_bytes(profile: TargetProfile, kind: GpuArenaKind) -> u64 {
    let geometry_bytes = (profile.max_geometry_mb() as u64) * BYTES_PER_MIB;
    let upscaler_bytes = (profile.max_upscaler_mb() as u64) * BYTES_PER_MIB;
    let textures_bytes = (profile.max_textures_mb() as u64) * BYTES_PER_MIB;
    match kind {
        GpuArenaKind::BlasScratch => (geometry_bytes / 4) * 3,
        GpuArenaKind::TlasInstances => geometry_bytes / 4,
        GpuArenaKind::RestirReservoirRing => upscaler_bytes / 2,
        GpuArenaKind::TextureLruPool => textures_bytes,
        GpuArenaKind::StagingUploadRing => match profile {
            TargetProfile::Desktop60Hz | TargetProfile::Desktop120Hz => 16 * BYTES_PER_MIB,
            TargetProfile::Handheld60Hz => 16 * BYTES_PER_MIB,
            TargetProfile::MobileWebGpu30Hz => 8 * BYTES_PER_MIB,
        },
        GpuArenaKind::HosieryUniformBuffer => BYTES_PER_MIB,
    }
}

/// Validate that `observed_bytes` does not exceed the `TargetProfile` byte cap for `kind`.
pub fn validate_arena_tier_budget(
    profile: TargetProfile,
    kind: GpuArenaKind,
    observed_bytes: u64,
) -> Result<(), ArenaError> {
    let limit_bytes = arena_tier_limit_bytes(profile, kind);
    if observed_bytes > limit_bytes {
        return Err(ArenaError::VramTierExceeded {
            profile: profile_label(profile),
            arena: kind,
            observed_bytes,
            limit_bytes,
        });
    }
    Ok(())
}

/// Return the compact reservoir ring sizing tuple `(width, height, entry_bytes, slots)`
/// appropriate for `target`.
#[must_use]
pub const fn platform_reservoir_ring_spec(target: PlatformRenderTarget) -> (u32, u32, u64, u32) {
    match target {
        PlatformRenderTarget::DesktopHardwareRt => (960, 540, 32, 2),
        PlatformRenderTarget::MobileHybridRt => (640, 360, 32, 2),
        PlatformRenderTarget::BrowserWebGpuPbr => (640, 360, 16, 2),
    }
}

/// Stable lowercase label for a `TargetProfile`.
#[must_use]
pub const fn profile_label(profile: TargetProfile) -> &'static str {
    match profile {
        TargetProfile::Desktop60Hz => "desktop_60hz",
        TargetProfile::Desktop120Hz => "desktop_120hz",
        TargetProfile::Handheld60Hz => "handheld_60hz",
        TargetProfile::MobileWebGpu30Hz => "mobile_webgpu_30hz",
    }
}

/// Verify [`HosieryUniformBlock`] size, 16-byte alignment, zero padding, and arena allocation.
#[must_use]
pub fn audit_hosiery_uniform_alignment() -> HosieryUniformAlignmentAudit {
    let block_size_bytes = std::mem::size_of::<HosieryUniformBlock>();
    let size_is_aligned = block_size_bytes == HOSIERY_UNIFORM_BLOCK_SIZE
        && block_size_bytes.is_multiple_of(HOSIERY_UNIFORM_ALIGNMENT_BYTES);

    let mut arena = GpuArenaAllocator::new(GpuArenaKind::HosieryUniformBuffer, BYTES_PER_MIB, 16)
        .expect("hosiery uniform arena construction");

    let mut verified_weave_count = 0_usize;
    let mut arena_alloc_aligned = true;
    let mut all_padding_zeroed = true;
    let mut handles = Vec::with_capacity(HosieryWeaveKind::ALL.len());

    for weave in HosieryWeaveKind::ALL {
        let spec = weave.default_spec();
        if let Ok(block) = build_hosiery_uniform_block(&spec, spec.max_screen_coverage_px) {
            let bytes = block.as_bytes();
            if bytes.len() != HOSIERY_UNIFORM_BLOCK_SIZE || bytes.get(36..48) != Some(&[0_u8; 12]) {
                all_padding_zeroed = false;
            }
            match arena.alloc(
                bytes.len() as u64,
                HOSIERY_UNIFORM_ALIGNMENT_BYTES as u64,
                false,
            ) {
                Ok(handle) => {
                    if !handle
                        .byte_offset
                        .is_multiple_of(HOSIERY_UNIFORM_ALIGNMENT_BYTES as u64)
                    {
                        arena_alloc_aligned = false;
                    }
                    handles.push(handle);
                    verified_weave_count += 1;
                }
                Err(_) => {
                    arena_alloc_aligned = false;
                }
            }
        }
    }

    for handle in handles {
        if arena.free(handle).is_err() {
            arena_alloc_aligned = false;
        }
    }
    if arena.check_conservation().is_err() || arena.live_bytes() != 0 {
        arena_alloc_aligned = false;
    }

    HosieryUniformAlignmentAudit {
        block_size_bytes,
        required_alignment_bytes: HOSIERY_UNIFORM_ALIGNMENT_BYTES,
        size_is_aligned,
        verified_weave_count,
        arena_alloc_aligned,
        all_padding_zeroed,
    }
}

/// Run a deterministic multi-frame zero-leak soak over a bounded arena.
/// Persistent allocations stay resident across all frames while frame-transient
/// allocations are opened, reserved, verified, and released inside each frame boundary.
pub fn run_multi_frame_soak(frame_count: u32) -> Result<SoakAuditResult, ArenaError> {
    let capacity_bytes = 256 * 1024_u64;
    let mut arena = GpuArenaAllocator::new(GpuArenaKind::RestirReservoirRing, capacity_bytes, 16)?;

    let mut total_allocs = 0_u64;
    let mut total_frees = 0_u64;

    let persistent_a = arena.alloc(4096, 256, false)?;
    let persistent_b = arena.alloc(HOSIERY_UNIFORM_BLOCK_SIZE as u64, 16, false)?;
    total_allocs = total_allocs.saturating_add(2);

    let mut first_frame_peak_bytes = 0_u64;
    let mut final_frame_peak_bytes = 0_u64;
    let mut conservation_verified = true;

    for frame_idx in 0..frame_count {
        arena.begin_frame()?;

        let t1 = arena.alloc(8192, 256, true)?;
        let t2 = arena.alloc(1024, 64, true)?;
        let t3 = arena.alloc(HOSIERY_UNIFORM_BLOCK_SIZE as u64, 16, true)?;
        total_allocs = total_allocs.saturating_add(3);

        let frame_peak = arena.live_bytes();
        if frame_idx == 0 {
            first_frame_peak_bytes = frame_peak;
        }
        if frame_idx.saturating_add(1) == frame_count {
            final_frame_peak_bytes = frame_peak;
        }

        // Alternate release orders across frames to exercise coalescing in both directions.
        if frame_idx % 2 == 0 {
            arena.free(t2)?;
            arena.free(t1)?;
            arena.free(t3)?;
        } else {
            arena.free(t3)?;
            arena.free(t2)?;
            arena.free(t1)?;
        }
        total_frees = total_frees.saturating_add(3);

        arena.end_frame()?;
        if arena.check_conservation().is_err() {
            conservation_verified = false;
        }
    }

    arena.free(persistent_b)?;
    arena.free(persistent_a)?;
    total_frees = total_frees.saturating_add(2);

    if arena.check_conservation().is_err() {
        conservation_verified = false;
    }

    let high_water_growth_bytes = final_frame_peak_bytes.saturating_sub(first_frame_peak_bytes);
    let end_live_bytes = arena.live_bytes();
    let end_free_bytes = arena.free_bytes();
    let zero_leak_verified = end_live_bytes == 0
        && end_free_bytes == capacity_bytes
        && arena.live_slot_count() == 0
        && arena.live_transient_count() == 0;
    let zero_growth_verified = frame_count == 0 || high_water_growth_bytes == 0;

    Ok(SoakAuditResult {
        frame_count,
        total_allocs,
        total_frees,
        first_frame_peak_bytes,
        final_frame_peak_bytes,
        high_water_growth_bytes,
        end_live_bytes,
        end_free_bytes,
        conservation_verified,
        zero_leak_verified,
        zero_growth_verified,
    })
}

/// Run the full cross-platform GPU arena verifier showcase bridging
/// `ef-render-pathtrace`, `ef-render-viewport-plan`, and `ef-viewport-wgpu-bridge`.
#[must_use]
pub fn run_gpu_arena_verifier_showcase() -> GpuArenaAuditReport {
    let viewport_report = plan_all_platform_viewports_showcase();
    let bridge_report = build_wgpu_pass_descriptors_showcase();

    let entries = [
        (
            PlatformRenderTarget::DesktopHardwareRt,
            &viewport_report.desktop,
            &bridge_report.desktop,
        ),
        (
            PlatformRenderTarget::MobileHybridRt,
            &viewport_report.mobile,
            &bridge_report.mobile,
        ),
        (
            PlatformRenderTarget::BrowserWebGpuPbr,
            &viewport_report.webgpu,
            &bridge_report.webgpu,
        ),
    ];

    let mut platforms = Vec::with_capacity(entries.len());
    for (target, plan, graph) in entries {
        let profile = target.to_pathtrace_profile();
        let (rw, rh, entry_bytes, slots) = platform_reservoir_ring_spec(target);
        let reservoir_ring_bytes =
            checked_reservoir_ring_bytes(rw, rh, entry_bytes, slots).unwrap_or(u64::MAX);

        let nrc_budget_bytes = (profile.max_radiance_cache_mb() as u64) * BYTES_PER_MIB;
        let vram_limit_bytes = (profile.max_vram_mb() as u64) * BYTES_PER_MIB;

        let mut arenas = Vec::with_capacity(GpuArenaKind::ALL.len());
        let mut total_arena_capacity_bytes = 0_u64;
        let mut all_arenas_within_budget = true;
        let mut conservation_verified = true;

        for kind in GpuArenaKind::ALL {
            let limit_bytes = arena_tier_limit_bytes(profile, kind);
            let capacity_bytes = limit_bytes;
            total_arena_capacity_bytes = total_arena_capacity_bytes.saturating_add(capacity_bytes);

            let mut arena =
                GpuArenaAllocator::new(kind, capacity_bytes, 16).expect("tier arena construction");

            let sample_bytes = match kind {
                GpuArenaKind::RestirReservoirRing => reservoir_ring_bytes,
                GpuArenaKind::HosieryUniformBuffer => HOSIERY_UNIFORM_BLOCK_SIZE as u64,
                GpuArenaKind::BlasScratch => (NRC_ENTRY_VRAM_BYTES as u64) * 64,
                GpuArenaKind::TlasInstances => 64 * 16,
                GpuArenaKind::TextureLruPool => 4096,
                GpuArenaKind::StagingUploadRing => 1024,
            };

            let mut alloc_ok = false;
            if let Ok(handle) = arena.alloc(sample_bytes, kind.default_alignment(), false) {
                alloc_ok = arena.free(handle).is_ok();
            }
            if arena.check_conservation().is_err() || !alloc_ok {
                conservation_verified = false;
            }

            let peak_live_bytes = arena.peak_live_bytes();
            let within_budget = capacity_bytes <= limit_bytes
                && validate_arena_tier_budget(profile, kind, peak_live_bytes).is_ok();
            if !within_budget {
                all_arenas_within_budget = false;
            }

            arenas.push(ArenaTierCap {
                arena_kind: kind,
                capacity_bytes,
                limit_bytes,
                peak_live_bytes,
                high_water_ratio_bps: high_water_ratio_bps(peak_live_bytes, capacity_bytes),
                within_budget,
            });
        }

        if total_arena_capacity_bytes > vram_limit_bytes
            || plan.total_vram_mb > profile.max_vram_mb()
            || !plan.vram_budget_ok
        {
            all_arenas_within_budget = false;
        }
        if target == PlatformRenderTarget::BrowserWebGpuPbr && !graph.webgpu_compatible {
            all_arenas_within_budget = false;
        }

        platforms.push(PlatformArenaAudit {
            target,
            profile_label: profile_label(profile).to_owned(),
            pass_count: graph.passes.len(),
            planned_vram_mb: plan.total_vram_mb,
            budget_vram_mb: profile.max_vram_mb(),
            webgpu_compatible: graph.webgpu_compatible,
            nrc_budget_bytes,
            reservoir_ring_bytes,
            total_arena_capacity_bytes,
            vram_limit_bytes,
            arenas,
            all_arenas_within_budget,
            conservation_verified,
        });
    }

    let hosiery_alignment = audit_hosiery_uniform_alignment();
    let soak = run_multi_frame_soak(SHOWCASE_SOAK_FRAMES).expect("300-frame soak must succeed");

    let all_platforms_ok = platforms
        .iter()
        .all(|p| p.all_arenas_within_budget && p.conservation_verified);
    let alignment_ok = hosiery_alignment.size_is_aligned
        && hosiery_alignment.verified_weave_count == HosieryWeaveKind::ALL.len()
        && hosiery_alignment.arena_alloc_aligned
        && hosiery_alignment.all_padding_zeroed;
    let soak_ok =
        soak.conservation_verified && soak.zero_leak_verified && soak.zero_growth_verified;
    let all_passed = all_platforms_ok && alignment_ok && soak_ok;

    let report_digest = compute_audit_digest(&platforms, &hosiery_alignment, &soak, all_passed);

    GpuArenaAuditReport {
        platforms,
        hosiery_alignment,
        soak,
        all_passed,
        report_digest,
    }
}

fn compute_audit_digest(
    platforms: &[PlatformArenaAudit],
    alignment: &HosieryUniformAlignmentAudit,
    soak: &SoakAuditResult,
    all_passed: bool,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    let mix_str = |h: &mut u64, value: &str| {
        mix(h, &(value.len() as u64).to_le_bytes());
        mix(h, value.as_bytes());
    };

    for p in platforms {
        mix_str(&mut hash, p.target.label());
        mix_str(&mut hash, &p.profile_label);
        mix(&mut hash, &(p.pass_count as u64).to_le_bytes());
        mix(&mut hash, &p.planned_vram_mb.to_le_bytes());
        mix(&mut hash, &p.budget_vram_mb.to_le_bytes());
        mix(&mut hash, &p.reservoir_ring_bytes.to_le_bytes());
        mix(&mut hash, &p.total_arena_capacity_bytes.to_le_bytes());
        mix(&mut hash, &[u8::from(p.all_arenas_within_budget)]);
        mix(&mut hash, &[u8::from(p.conservation_verified)]);
        for a in &p.arenas {
            mix_str(&mut hash, a.arena_kind.label());
            mix(&mut hash, &a.capacity_bytes.to_le_bytes());
            mix(&mut hash, &a.peak_live_bytes.to_le_bytes());
            mix(&mut hash, &a.high_water_ratio_bps.to_le_bytes());
        }
    }

    mix(
        &mut hash,
        &(alignment.block_size_bytes as u64).to_le_bytes(),
    );
    mix(
        &mut hash,
        &(alignment.verified_weave_count as u64).to_le_bytes(),
    );
    mix(&mut hash, &[u8::from(alignment.size_is_aligned)]);
    mix(&mut hash, &[u8::from(alignment.arena_alloc_aligned)]);
    mix(&mut hash, &[u8::from(alignment.all_padding_zeroed)]);

    mix(&mut hash, &soak.frame_count.to_le_bytes());
    mix(&mut hash, &soak.total_allocs.to_le_bytes());
    mix(&mut hash, &soak.total_frees.to_le_bytes());
    mix(&mut hash, &soak.first_frame_peak_bytes.to_le_bytes());
    mix(&mut hash, &soak.final_frame_peak_bytes.to_le_bytes());
    mix(&mut hash, &soak.high_water_growth_bytes.to_le_bytes());
    mix(&mut hash, &[u8::from(all_passed)]);

    hash
}
