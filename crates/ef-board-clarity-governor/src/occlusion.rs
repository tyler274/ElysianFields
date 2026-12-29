//! Summon-silhouette occlusion clamping preserving tabletop card, stack, and seat readability.

use ef_arena_table_ux::{
    BattlefieldLayout, NormalizedRect, TACTICAL_GHOST_MAX_OPACITY, TacticalClarityMode,
};
use serde::{Deserialize, Serialize};

use crate::error::BoardClarityError;
use crate::hash_digest;

/// Default maximum area-weighted occlusion fraction allowed over any critical safe zone.
pub const DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION: f32 = 0.30;

/// Opacity ceiling for holographic silhouettes overlapping critical zones in `Cinematic3d`.
pub const CINEMATIC_SAFE_ZONE_OPACITY_CAP: f32 = 0.40;

/// Opacity ceiling for holographic silhouettes positioned strictly outside safe zones in `Cinematic3d`.
pub const CINEMATIC_OUTER_OPACITY_CAP: f32 = 0.88;

/// Opacity ceiling for priority target silhouettes in `CombatFocus3d`.
pub const COMBAT_FOCUS_PRIORITY_OPACITY_CAP: f32 = 0.72;

/// Opacity ceiling for non-priority background silhouettes in `CombatFocus3d`.
pub const COMBAT_FOCUS_BACKGROUND_OPACITY_CAP: f32 = 0.35;

/// Elevation cap under [`TacticalClarityMode::TacticalFlatOverlay`].
pub const TACTICAL_FLAT_ELEVATION_CAP: f32 = 0.0;

/// Protected tabletop HUD or card zone that summon silhouettes must never obscure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeZoneKind {
    /// Opponent life/tax/commander-damage ribbons along the top viewport edge.
    OpponentRibbons,
    /// Central attacker/blocker lane.
    CombatLane,
    /// Local player's front creature row.
    CreatureRow,
    /// Local player's land row.
    LandRow,
    /// Center-right LIFO cascading stack overlay.
    StackCenter,
    /// Bottom-edge fanned hand arc.
    HandFan,
}

/// Named protected screen rectangle in normalized coordinates (`0.0..=1.0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SafeZoneRect {
    /// Semantic protected zone kind.
    pub kind: SafeZoneKind,
    /// Normalized screen-space bounds.
    pub rect: NormalizedRect,
}

/// Unclamped holographic summon silhouette proposed by presentation layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonSilhouetteInput {
    /// Unique summon silhouette identifier.
    pub silhouette_id: u64,
    /// Human-readable summon or card label.
    pub label: String,
    /// Normalized screen-space bounding rectangle (`0.0..=1.0`).
    pub bounds: NormalizedRect,
    /// Requested silhouette mesh opacity (`0.0..=1.0`).
    pub requested_opacity: f32,
    /// Requested vertical elevation multiplier (`>= 0.0`).
    pub requested_elevation: f32,
    /// Whether this silhouette belongs to the active priority target or top-of-stack cast.
    pub is_priority_target: bool,
}

/// Governed silhouette state after safe-zone occlusion clamping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClampedSummonSilhouette {
    /// Unique summon silhouette identifier.
    pub silhouette_id: u64,
    /// Human-readable summon or card label.
    pub label: String,
    /// Normalized screen-space bounding rectangle.
    pub bounds: NormalizedRect,
    /// Original requested opacity.
    pub requested_opacity: f32,
    /// Clamped safe opacity actually permitted on screen.
    pub clamped_opacity: f32,
    /// Original requested elevation multiplier.
    pub requested_elevation: f32,
    /// Clamped safe elevation multiplier.
    pub clamped_elevation: f32,
    /// Safe zones overlapped by this silhouette.
    pub overlapped_zones: Vec<SafeZoneKind>,
    /// Maximum fraction (`0.0..=1.0`) of any single safe zone covered by this silhouette.
    pub overlap_fraction: f32,
    /// `true` iff opacity or elevation was reduced from the request.
    pub was_clamped: bool,
    /// `true` iff hidden completely by `0 ms` instant skip.
    pub hidden_by_skip: bool,
}

/// Consolidated occlusion governance report emitted by [`clamp_summon_silhouettes`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcclusionGovernorReport {
    /// Active clarity mode governing opacity/elevation ceilings.
    pub clarity_mode: TacticalClarityMode,
    /// Whether `0 ms` instant skip suppressed all summon silhouettes.
    pub instant_skip: bool,
    /// Configured maximum area-weighted occlusion fraction allowed over any safe zone.
    pub max_safe_zone_occlusion_fraction: f32,
    /// Highest area-weighted occlusion fraction remaining across all safe zones after clamping.
    pub peak_zone_occlusion_fraction: f32,
    /// Governed silhouettes in deterministic input order.
    pub silhouettes: Vec<ClampedSummonSilhouette>,
    /// Number of silhouettes whose opacity or elevation was clamped.
    pub clamped_count: usize,
    /// `true` iff every safe zone remains at or below `max_safe_zone_occlusion_fraction`.
    pub all_within_occlusion_budget: bool,
    /// `true` iff every silhouette satisfies `TacticalFlatOverlay` ghost limits when applicable.
    pub tactical_ghost_invariant_ok: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Extracts all protected safe-zone rectangles from an `ef_arena_table_ux::BattlefieldLayout`.
#[must_use]
pub fn derive_safe_zones_from_layout(layout: &BattlefieldLayout) -> Vec<SafeZoneRect> {
    let mut zones = Vec::with_capacity(layout.opponent_ribbons.len() + 5);
    if !layout.opponent_ribbons.is_empty() {
        let min_x = layout
            .opponent_ribbons
            .iter()
            .map(|r| r.bounds.x)
            .fold(1.0_f32, f32::min);
        let min_y = layout
            .opponent_ribbons
            .iter()
            .map(|r| r.bounds.y)
            .fold(1.0_f32, f32::min);
        let max_x = layout
            .opponent_ribbons
            .iter()
            .map(|r| r.bounds.x + r.bounds.width)
            .fold(0.0_f32, f32::max);
        let max_y = layout
            .opponent_ribbons
            .iter()
            .map(|r| r.bounds.y + r.bounds.height)
            .fold(0.0_f32, f32::max);
        zones.push(SafeZoneRect {
            kind: SafeZoneKind::OpponentRibbons,
            rect: NormalizedRect::new(
                min_x,
                min_y,
                (max_x - min_x).max(0.0),
                (max_y - min_y).max(0.0),
            ),
        });
    }
    zones.push(SafeZoneRect {
        kind: SafeZoneKind::CombatLane,
        rect: layout.combat_lane_bounds,
    });
    zones.push(SafeZoneRect {
        kind: SafeZoneKind::CreatureRow,
        rect: layout.creature_row_bounds,
    });
    zones.push(SafeZoneRect {
        kind: SafeZoneKind::LandRow,
        rect: layout.land_row_bounds,
    });
    zones.push(SafeZoneRect {
        kind: SafeZoneKind::StackCenter,
        rect: NormalizedRect::new(0.46, 0.22, 0.22, 0.56),
    });
    zones.push(SafeZoneRect {
        kind: SafeZoneKind::HandFan,
        rect: NormalizedRect::new(0.18, 0.83, 0.64, 0.16),
    });
    zones
}

/// Clamps summon silhouette opacities and elevations so interactive safe zones never exceed
/// `max_safe_zone_occlusion_fraction` and `TacticalFlatOverlay` preserves the `<= 0.25` ghost cap.
pub fn clamp_summon_silhouettes(
    layout: &BattlefieldLayout,
    clarity_mode: TacticalClarityMode,
    instant_skip: bool,
    silhouettes: &[SummonSilhouetteInput],
    max_safe_zone_occlusion_fraction: f32,
) -> Result<OcclusionGovernorReport, BoardClarityError> {
    if !max_safe_zone_occlusion_fraction.is_finite()
        || !(0.0..=1.0).contains(&max_safe_zone_occlusion_fraction)
    {
        return Err(BoardClarityError::InvalidOcclusionLimit {
            detail: "limit must be finite and within 0.0..=1.0",
        });
    }

    let safe_zones = derive_safe_zones_from_layout(layout);
    let mut governed = Vec::with_capacity(silhouettes.len());

    // Pass 1: Mode-specific and per-zone overlap caps.
    for input in silhouettes {
        let req_opacity = if input.requested_opacity.is_finite() {
            input.requested_opacity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let req_elev = if input.requested_elevation.is_finite() {
            input.requested_elevation.max(0.0)
        } else {
            0.0
        };

        let mut overlapped_zones = Vec::new();
        let mut max_overlap_fraction = 0.0_f32;
        for zone in &safe_zones {
            let frac = intersection_fraction_of_zone(input.bounds, zone.rect);
            if frac > 0.0 {
                overlapped_zones.push(zone.kind);
                if frac > max_overlap_fraction {
                    max_overlap_fraction = frac;
                }
            }
        }

        let (mut clamped_opacity, mut clamped_elevation, hidden_by_skip) = if instant_skip {
            (0.0, 0.0, true)
        } else {
            match clarity_mode {
                TacticalClarityMode::TacticalFlatOverlay => (
                    req_opacity.min(TACTICAL_GHOST_MAX_OPACITY),
                    req_elev.min(TACTICAL_FLAT_ELEVATION_CAP),
                    false,
                ),
                TacticalClarityMode::CombatFocus3d => {
                    let cap = if input.is_priority_target {
                        COMBAT_FOCUS_PRIORITY_OPACITY_CAP
                    } else {
                        COMBAT_FOCUS_BACKGROUND_OPACITY_CAP
                    };
                    let elev_cap = if input.is_priority_target { 0.85 } else { 0.40 };
                    (req_opacity.min(cap), req_elev.min(elev_cap), false)
                }
                TacticalClarityMode::Cinematic3d => {
                    let cap = if !overlapped_zones.is_empty() {
                        CINEMATIC_SAFE_ZONE_OPACITY_CAP
                    } else {
                        CINEMATIC_OUTER_OPACITY_CAP
                    };
                    (req_opacity.min(cap), req_elev.min(1.0), false)
                }
            }
        };

        // Ensure a single silhouette's area-weighted occlusion on any zone stays within budget.
        if !instant_skip
            && max_overlap_fraction > 0.0
            && max_overlap_fraction * clamped_opacity > max_safe_zone_occlusion_fraction
        {
            clamped_opacity =
                (max_safe_zone_occlusion_fraction / max_overlap_fraction).clamp(0.0, 1.0);
        }
        if clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
            clamped_opacity = clamped_opacity.min(TACTICAL_GHOST_MAX_OPACITY);
            clamped_elevation = 0.0;
        }

        governed.push(ClampedSummonSilhouette {
            silhouette_id: input.silhouette_id,
            label: input.label.clone(),
            bounds: input.bounds,
            requested_opacity: req_opacity,
            clamped_opacity,
            requested_elevation: req_elev,
            clamped_elevation,
            overlapped_zones,
            overlap_fraction: max_overlap_fraction,
            was_clamped: clamped_opacity + 1e-5 < req_opacity
                || clamped_elevation + 1e-5 < req_elev,
            hidden_by_skip,
        });
    }

    // Pass 2: Enforce combined area-weighted occlusion ceiling across every safe zone.
    if !instant_skip && !governed.is_empty() {
        let mut scale_factor = 1.0_f32;
        for zone in &safe_zones {
            let total_weighted: f32 = governed
                .iter()
                .map(|sil| {
                    intersection_fraction_of_zone(sil.bounds, zone.rect) * sil.clamped_opacity
                })
                .sum();
            if total_weighted > max_safe_zone_occlusion_fraction && total_weighted > 0.0 {
                let needed = (max_safe_zone_occlusion_fraction / total_weighted).clamp(0.0, 1.0);
                if needed < scale_factor {
                    scale_factor = needed;
                }
            }
        }
        if scale_factor < 1.0 {
            for sil in &mut governed {
                if !sil.overlapped_zones.is_empty() {
                    sil.clamped_opacity = (sil.clamped_opacity * scale_factor).clamp(0.0, 1.0);
                    sil.was_clamped = sil.clamped_opacity + 1e-5 < sil.requested_opacity
                        || sil.clamped_elevation + 1e-5 < sil.requested_elevation;
                }
            }
        }
    }

    let peak_zone_occlusion_fraction = safe_zones
        .iter()
        .map(|zone| {
            governed
                .iter()
                .map(|sil| {
                    intersection_fraction_of_zone(sil.bounds, zone.rect) * sil.clamped_opacity
                })
                .sum::<f32>()
        })
        .fold(0.0_f32, f32::max);

    let clamped_count = governed.iter().filter(|s| s.was_clamped).count();
    let all_within_occlusion_budget =
        peak_zone_occlusion_fraction <= max_safe_zone_occlusion_fraction + 1e-4;
    let tactical_ghost_invariant_ok = if clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
        governed.iter().all(|s| {
            s.clamped_opacity <= TACTICAL_GHOST_MAX_OPACITY + 1e-5
                && s.clamped_elevation.abs() <= 1e-5
        })
    } else {
        true
    };

    let mut digest_parts = vec![
        format!("mode={clarity_mode:?}"),
        format!("skip={}", u8::from(instant_skip)),
        format!("cap={max_safe_zone_occlusion_fraction:.4}"),
        format!("peak={peak_zone_occlusion_fraction:.4}"),
        format!("clamped={clamped_count}"),
        format!("ok={}", u8::from(all_within_occlusion_budget)),
    ];
    for sil in &governed {
        digest_parts.push(format!(
            "SL:{}:{:.3}:{:.3}:{}",
            sil.silhouette_id,
            sil.clamped_opacity,
            sil.clamped_elevation,
            u8::from(sil.hidden_by_skip)
        ));
    }

    Ok(OcclusionGovernorReport {
        clarity_mode,
        instant_skip,
        max_safe_zone_occlusion_fraction,
        peak_zone_occlusion_fraction,
        silhouettes: governed,
        clamped_count,
        all_within_occlusion_budget,
        tactical_ghost_invariant_ok,
        digest: hash_digest(&digest_parts),
    })
}

/// Fraction (`0.0..=1.0`) of `zone` covered by `silhouette`.
fn intersection_fraction_of_zone(silhouette: NormalizedRect, zone: NormalizedRect) -> f32 {
    if !silhouette.x.is_finite()
        || !silhouette.y.is_finite()
        || !silhouette.width.is_finite()
        || !silhouette.height.is_finite()
        || !zone.x.is_finite()
        || !zone.y.is_finite()
        || !zone.width.is_finite()
        || !zone.height.is_finite()
    {
        return 0.0;
    }
    let zone_area = zone.width.max(0.0) * zone.height.max(0.0);
    if !zone_area.is_finite() || zone_area <= f32::EPSILON {
        return 0.0;
    }
    let ix0 = silhouette.x.max(zone.x);
    let iy0 = silhouette.y.max(zone.y);
    let ix1 = (silhouette.x + silhouette.width.max(0.0)).min(zone.x + zone.width.max(0.0));
    let iy1 = (silhouette.y + silhouette.height.max(0.0)).min(zone.y + zone.height.max(0.0));
    let iw = (ix1 - ix0).max(0.0);
    let ih = (iy1 - iy0).max(0.0);
    let raw = (iw * ih) / zone_area;
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
