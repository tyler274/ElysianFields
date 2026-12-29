//! One-thumb bottom Phase Ring radial layout and hit-test geometry with
//! mirrored left/right-handed ergonomics in pure integer decidegree math.

use serde::{Deserialize, Serialize};

use crate::error::MobileShellError;
use crate::layout::ScreenRect;
use crate::trig::{
    BPS_ONE, angle_in_arc, atan2_ddeg, cos_bps, distance_px, mirror_ddeg_horizontal,
    normalize_ddeg, sin_bps,
};

/// Thumb ergonomic handedness for the bottom Phase Ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Handedness {
    RightHanded,
    LeftHanded,
}

/// Ordered turn-phase slots displayed around the one-thumb bottom Phase Ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnPhaseSlot {
    Upkeep,
    Draw,
    Main1,
    Combat,
    Main2,
    End,
}

impl TurnPhaseSlot {
    /// Canonical ordered list of all six ring slots.
    pub const ALL: [Self; 6] = [
        Self::Upkeep,
        Self::Draw,
        Self::Main1,
        Self::Combat,
        Self::Main2,
        Self::End,
    ];

    /// Short display badge for the radial segment.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Upkeep => "UPK",
            Self::Draw => "DRW",
            Self::Main1 => "M1",
            Self::Combat => "CMB",
            Self::Main2 => "M2",
            Self::End => "END",
        }
    }
}

/// Configuration for the bottom radial Phase Ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRingConfig {
    /// Start angle in screen-space decidegrees for `RightHanded` mode (`0`=right, `900`=down, `1800`=left, `2700`=up).
    pub right_handed_start_ddeg: u16,
    /// Total clockwise angular sweep in decidegrees (`100..=1800`).
    pub sweep_ddeg: u16,
    /// Inner arc radius as basis points of the ring outer radius (`2000..=8500`).
    pub inner_radius_bps: u32,
    /// Central ActionHub button radius as basis points of the ring outer radius (`1000..=inner_radius_bps`).
    pub hub_radius_bps: u32,
    /// Angular gap between adjacent phase segments in decidegrees.
    pub segment_gap_ddeg: u16,
}

impl Default for PhaseRingConfig {
    fn default() -> Self {
        Self {
            // Sweeps comfortably around a right thumb from 180 deg (left) clockwise up to 270 deg (straight up).
            right_handed_start_ddeg: 1_800,
            sweep_ddeg: 900,
            inner_radius_bps: 5_200,
            hub_radius_bps: 4_200,
            segment_gap_ddeg: 18,
        }
    }
}

impl PhaseRingConfig {
    /// Validates Phase Ring geometry constraints.
    pub fn validate(self) -> Result<Self, MobileShellError> {
        if !(120..=1_800).contains(&self.sweep_ddeg) {
            return Err(MobileShellError::InvalidPhaseRingConfig {
                reason: format!("sweep_ddeg {} must be in 120..=1800", self.sweep_ddeg),
            });
        }
        if !(2_000..=8_500).contains(&self.inner_radius_bps) {
            return Err(MobileShellError::InvalidPhaseRingConfig {
                reason: format!(
                    "inner_radius_bps {} must be in 2000..=8500",
                    self.inner_radius_bps
                ),
            });
        }
        if self.hub_radius_bps == 0 || self.hub_radius_bps > self.inner_radius_bps {
            return Err(MobileShellError::InvalidPhaseRingConfig {
                reason: format!(
                    "hub_radius_bps {} must be in 1..=inner_radius_bps ({})",
                    self.hub_radius_bps, self.inner_radius_bps
                ),
            });
        }
        let max_total_gap = self.sweep_ddeg / 2;
        if self.segment_gap_ddeg.saturating_mul(6) >= max_total_gap {
            return Err(MobileShellError::InvalidPhaseRingConfig {
                reason: format!(
                    "segment_gap_ddeg {} leaves insufficient room in sweep {}",
                    self.segment_gap_ddeg, self.sweep_ddeg
                ),
            });
        }
        Ok(self)
    }
}

/// Geometry and toggle state for one phase arc segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRingZone {
    pub slot: TurnPhaseSlot,
    pub start_ddeg: u16,
    pub end_ddeg: u16,
    pub mid_ddeg: u16,
    /// Anchor center of this zone in physical pixels for badge/label rendering.
    pub center_x_px: i32,
    pub center_y_px: i32,
    pub inner_radius_px: u32,
    pub outer_radius_px: u32,
    pub stop_enabled: bool,
    pub active: bool,
}

/// Result of hit-testing a physical pixel coordinate against [`PhaseRingLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhaseRingHit {
    /// Hit inside the central Resolve / Pass Priority hub button.
    ActionHub,
    /// Hit inside one of the six radial turn-phase arc segments.
    Phase(TurnPhaseSlot),
}

/// Computed bottom one-thumb Phase Ring layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRingLayout {
    pub handedness: Handedness,
    pub config: PhaseRingConfig,
    pub bounds: ScreenRect,
    pub hub_center_x_px: i32,
    pub hub_center_y_px: i32,
    pub hub_radius_px: u32,
    pub inner_radius_px: u32,
    pub outer_radius_px: u32,
    pub active_phase: TurnPhaseSlot,
    pub zones: Vec<PhaseRingZone>,
}

impl PhaseRingLayout {
    /// Builds the Phase Ring geometry inside `bounds` respecting `handedness`.
    pub fn build(
        bounds: ScreenRect,
        handedness: Handedness,
        config: PhaseRingConfig,
        active_phase: TurnPhaseSlot,
        stops: &[TurnPhaseSlot],
    ) -> Result<Self, MobileShellError> {
        let config = config.validate()?;
        let side = bounds.width_px.min(bounds.height_px).max(16);
        let padding = side / 12;
        let outer_radius_px = side.saturating_sub(padding).max(10);
        let inner_radius_px = (u64::from(outer_radius_px) * u64::from(config.inner_radius_bps)
            / (BPS_ONE as u64)) as u32;
        let hub_radius_px = (u64::from(outer_radius_px) * u64::from(config.hub_radius_bps)
            / (BPS_ONE as u64)) as u32;

        // Place thumb hub near the ergonomic bottom corner inside safe bounds.
        let corner_inset = (padding / 2).max(2) as i32;
        let hub_center_y_px = bounds.bottom_px().saturating_sub(corner_inset);
        let hub_center_x_px = match handedness {
            Handedness::RightHanded => bounds.right_px().saturating_sub(corner_inset),
            Handedness::LeftHanded => bounds.x_px.saturating_add(corner_inset),
        };

        let mid_radius = i64::from(inner_radius_px.saturating_add(outer_radius_px) / 2);
        let count = TurnPhaseSlot::ALL.len() as u16;
        let total_gaps = config
            .segment_gap_ddeg
            .saturating_mul(count.saturating_sub(1));
        let span_per_slot = config.sweep_ddeg.saturating_sub(total_gaps) / count;

        let mut zones = Vec::with_capacity(TurnPhaseSlot::ALL.len());
        for (idx, slot) in TurnPhaseSlot::ALL.iter().copied().enumerate() {
            let step = span_per_slot.saturating_add(config.segment_gap_ddeg);
            let rh_start = normalize_ddeg(
                i32::from(config.right_handed_start_ddeg) + i32::from(step) * (idx as i32),
            );
            let rh_end = normalize_ddeg(i32::from(rh_start) + i32::from(span_per_slot));

            let (start_ddeg, end_ddeg, mid_ddeg) = match handedness {
                Handedness::RightHanded => {
                    let mid = normalize_ddeg(i32::from(rh_start) + i32::from(span_per_slot / 2));
                    (rh_start, rh_end, mid)
                }
                Handedness::LeftHanded => {
                    // Horizontal mirror swaps start and end so clockwise arc ordering remains valid.
                    let lh_start = mirror_ddeg_horizontal(rh_end);
                    let lh_end = mirror_ddeg_horizontal(rh_start);
                    let rh_mid = normalize_ddeg(i32::from(rh_start) + i32::from(span_per_slot / 2));
                    let lh_mid = mirror_ddeg_horizontal(rh_mid);
                    (lh_start, lh_end, lh_mid)
                }
            };

            let dx =
                (mid_radius * i64::from(cos_bps(i32::from(mid_ddeg))) / i64::from(BPS_ONE)) as i32;
            let dy =
                (mid_radius * i64::from(sin_bps(i32::from(mid_ddeg))) / i64::from(BPS_ONE)) as i32;

            zones.push(PhaseRingZone {
                slot,
                start_ddeg,
                end_ddeg,
                mid_ddeg,
                center_x_px: hub_center_x_px.saturating_add(dx),
                center_y_px: hub_center_y_px.saturating_add(dy),
                inner_radius_px,
                outer_radius_px,
                stop_enabled: stops.contains(&slot),
                active: slot == active_phase,
            });
        }

        Ok(Self {
            handedness,
            config,
            bounds,
            hub_center_x_px,
            hub_center_y_px,
            hub_radius_px,
            inner_radius_px,
            outer_radius_px,
            active_phase,
            zones,
        })
    }

    /// Hit-tests a physical pixel coordinate against the ActionHub and phase segments.
    #[must_use]
    pub fn hit_test(&self, x_px: i32, y_px: i32) -> Option<PhaseRingHit> {
        let dist = distance_px(self.hub_center_x_px, self.hub_center_y_px, x_px, y_px);
        if dist <= self.hub_radius_px {
            return Some(PhaseRingHit::ActionHub);
        }
        if dist < self.inner_radius_px || dist > self.outer_radius_px {
            return None;
        }
        let angle = atan2_ddeg(
            y_px.saturating_sub(self.hub_center_y_px),
            x_px.saturating_sub(self.hub_center_x_px),
        );
        self.zones
            .iter()
            .find(|zone| angle_in_arc(angle, zone.start_ddeg, zone.end_ddeg))
            .map(|zone| PhaseRingHit::Phase(zone.slot))
    }

    /// Updates which phase slot is marked active.
    pub fn set_active_phase(&mut self, slot: TurnPhaseSlot) {
        self.active_phase = slot;
        for zone in &mut self.zones {
            zone.active = zone.slot == slot;
        }
    }

    /// Toggles the stop marker on `slot`, returning its new `stop_enabled` state.
    pub fn toggle_stop(&mut self, slot: TurnPhaseSlot) -> bool {
        let mut enabled = false;
        for zone in &mut self.zones {
            if zone.slot == slot {
                zone.stop_enabled = !zone.stop_enabled;
                enabled = zone.stop_enabled;
            }
        }
        enabled
    }

    /// Returns the list of phase slots with stops currently enabled.
    #[must_use]
    pub fn enabled_stops(&self) -> Vec<TurnPhaseSlot> {
        self.zones
            .iter()
            .filter(|z| z.stop_enabled)
            .map(|z| z.slot)
            .collect()
    }
}
