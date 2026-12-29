//! Pure-integer VRM stage camera distance (mm) and FOV (decidegrees) clamping
//! bounds plus active stage-light pool caps for `ef-vrm-stage`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Minimum clamped camera distance from the VRM stage focal point in millimeters (`0.5 m`).
pub const MIN_STAGE_CAMERA_DISTANCE_MM: u32 = 500;

/// Default VRM stage camera distance in millimeters (`4.5 m`).
pub const DEFAULT_STAGE_CAMERA_DISTANCE_MM: u32 = 4_500;

/// Maximum clamped camera distance from the VRM stage focal point in millimeters (`30.0 m`).
pub const MAX_STAGE_CAMERA_DISTANCE_MM: u32 = 30_000;

/// Minimum clamped vertical camera field of view in decidegrees (`20.0 deg`).
pub const MIN_STAGE_CAMERA_FOV_DDEG: u32 = 200;

/// Default vertical camera field of view in decidegrees (`45.0 deg`).
pub const DEFAULT_STAGE_CAMERA_FOV_DDEG: u32 = 450;

/// Maximum clamped vertical camera field of view in decidegrees (`95.0 deg`).
pub const MAX_STAGE_CAMERA_FOV_DDEG: u32 = 950;

/// Hard maximum active stage lights supported simultaneously on a VRM stage.
pub const MAX_STAGE_LIGHTS: u32 = 16;

/// Default active stage-light budget for a standard play theater scene.
pub const DEFAULT_STAGE_LIGHT_CAP: u32 = 8;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const VRM_STAGE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer VRM stage camera framing parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageCameraParams {
    /// Distance from the camera to the stage target in millimeters.
    pub distance_mm: u32,
    /// Vertical field of view in decidegrees (`450` = `45.0 deg`).
    pub fov_ddeg: u32,
}

impl Default for StageCameraParams {
    fn default() -> Self {
        Self {
            distance_mm: DEFAULT_STAGE_CAMERA_DISTANCE_MM,
            fov_ddeg: DEFAULT_STAGE_CAMERA_FOV_DDEG,
        }
    }
}

/// Validation failures returned by VRM stage camera and light bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageBoundsError {
    /// Camera distance fell outside `MIN_STAGE_CAMERA_DISTANCE_MM..=MAX_STAGE_CAMERA_DISTANCE_MM`.
    CameraDistanceOutOfBounds { distance_mm: u32 },
    /// Camera FOV fell outside `MIN_STAGE_CAMERA_FOV_DDEG..=MAX_STAGE_CAMERA_FOV_DDEG`.
    CameraFovOutOfBounds { fov_ddeg: u32 },
    /// Active light count exceeded the clamped stage-light cap.
    StageLightCapExceeded { active: u32, cap: u32 },
    /// Attempted to release a stage light while zero lights were active.
    StageLightReleaseUnderflow,
}

/// Pure-integer active stage-light pool state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageLightPoolState {
    /// Currently active stage lights (`<= light_cap`).
    pub active_lights: u32,
    /// Clamped light cap (`1..=MAX_STAGE_LIGHTS`).
    pub light_cap: u32,
}

impl StageLightPoolState {
    /// Creates an empty stage-light pool with `light_cap` clamped into `1..=MAX_STAGE_LIGHTS`.
    #[must_use]
    pub const fn new(requested_cap: u32) -> Self {
        Self {
            active_lights: 0,
            light_cap: clamp_stage_light_cap_pure(requested_cap),
        }
    }

    /// Acquires one active light slot, failing closed when `active_lights >= light_cap`.
    pub const fn acquire_one_pure(self) -> Result<Self, StageBoundsError> {
        if self.active_lights >= self.light_cap {
            return Err(StageBoundsError::StageLightCapExceeded {
                active: self.active_lights,
                cap: self.light_cap,
            });
        }
        Ok(Self {
            active_lights: self.active_lights + 1,
            light_cap: self.light_cap,
        })
    }

    /// Releases one active light slot, failing closed when `active_lights == 0`.
    pub const fn release_one_pure(self) -> Result<Self, StageBoundsError> {
        if self.active_lights == 0 {
            return Err(StageBoundsError::StageLightReleaseUnderflow);
        }
        Ok(Self {
            active_lights: self.active_lights - 1,
            light_cap: self.light_cap,
        })
    }
}

const fn clamp_u32(value: u32, min: u32, max: u32) -> u32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Idempotently clamps camera distance in millimeters into
/// `MIN_STAGE_CAMERA_DISTANCE_MM..=MAX_STAGE_CAMERA_DISTANCE_MM`.
#[must_use]
pub const fn clamp_stage_camera_distance_mm_pure(requested_mm: u32) -> u32 {
    clamp_u32(
        requested_mm,
        MIN_STAGE_CAMERA_DISTANCE_MM,
        MAX_STAGE_CAMERA_DISTANCE_MM,
    )
}

/// Idempotently clamps camera vertical FOV in decidegrees into
/// `MIN_STAGE_CAMERA_FOV_DDEG..=MAX_STAGE_CAMERA_FOV_DDEG`.
#[must_use]
pub const fn clamp_stage_camera_fov_ddeg_pure(requested_ddeg: u32) -> u32 {
    clamp_u32(
        requested_ddeg,
        MIN_STAGE_CAMERA_FOV_DDEG,
        MAX_STAGE_CAMERA_FOV_DDEG,
    )
}

/// Idempotently clamps both camera distance and vertical FOV.
#[must_use]
pub const fn clamp_stage_camera_params_pure(params: StageCameraParams) -> StageCameraParams {
    StageCameraParams {
        distance_mm: clamp_stage_camera_distance_mm_pure(params.distance_mm),
        fov_ddeg: clamp_stage_camera_fov_ddeg_pure(params.fov_ddeg),
    }
}

/// Validates that camera distance and FOV are both within safe VRM stage bounds.
pub const fn validate_stage_camera_params_pure(
    params: StageCameraParams,
) -> Result<StageCameraParams, StageBoundsError> {
    if params.distance_mm < MIN_STAGE_CAMERA_DISTANCE_MM
        || params.distance_mm > MAX_STAGE_CAMERA_DISTANCE_MM
    {
        return Err(StageBoundsError::CameraDistanceOutOfBounds {
            distance_mm: params.distance_mm,
        });
    }
    if params.fov_ddeg < MIN_STAGE_CAMERA_FOV_DDEG || params.fov_ddeg > MAX_STAGE_CAMERA_FOV_DDEG {
        return Err(StageBoundsError::CameraFovOutOfBounds {
            fov_ddeg: params.fov_ddeg,
        });
    }
    Ok(params)
}

/// Clamps a requested stage-light cap into `1..=MAX_STAGE_LIGHTS`.
#[must_use]
pub const fn clamp_stage_light_cap_pure(requested: u32) -> u32 {
    clamp_u32(requested, 1, MAX_STAGE_LIGHTS)
}

/// Clamps an active light count into `0..=clamp_stage_light_cap_pure(requested_cap)`.
#[must_use]
pub const fn clamp_active_stage_lights_pure(active: u32, requested_cap: u32) -> u32 {
    let cap = clamp_stage_light_cap_pure(requested_cap);
    if active > cap { cap } else { active }
}

/// Validates that `active <= clamp_stage_light_cap_pure(requested_cap)`.
pub const fn validate_active_stage_lights_pure(
    active: u32,
    requested_cap: u32,
) -> Result<u32, StageBoundsError> {
    let cap = clamp_stage_light_cap_pure(requested_cap);
    if active > cap {
        return Err(StageBoundsError::StageLightCapExceeded { active, cap });
    }
    Ok(active)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_FOV_DDEG, MAX_STAGE_LIGHTS,
        MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, StageCameraParams,
        StageLightPoolState, clamp_active_stage_lights_pure, clamp_stage_camera_params_pure,
        clamp_stage_light_cap_pure, validate_active_stage_lights_pure,
        validate_stage_camera_params_pure,
    };

    #[kani::proof]
    fn kani_stage_camera_distance_and_fov_clamping() {
        let distance_mm: u32 = kani::any();
        let fov_ddeg: u32 = kani::any();
        let params = StageCameraParams {
            distance_mm,
            fov_ddeg,
        };

        let clamped = clamp_stage_camera_params_pure(params);
        assert!(clamped.distance_mm >= MIN_STAGE_CAMERA_DISTANCE_MM);
        assert!(clamped.distance_mm <= MAX_STAGE_CAMERA_DISTANCE_MM);
        assert!(clamped.fov_ddeg >= MIN_STAGE_CAMERA_FOV_DDEG);
        assert!(clamped.fov_ddeg <= MAX_STAGE_CAMERA_FOV_DDEG);
        assert_eq!(clamp_stage_camera_params_pure(clamped), clamped);

        let expected_ok = distance_mm >= MIN_STAGE_CAMERA_DISTANCE_MM
            && distance_mm <= MAX_STAGE_CAMERA_DISTANCE_MM
            && fov_ddeg >= MIN_STAGE_CAMERA_FOV_DDEG
            && fov_ddeg <= MAX_STAGE_CAMERA_FOV_DDEG;
        assert_eq!(
            validate_stage_camera_params_pure(params).is_ok(),
            expected_ok
        );
    }

    #[kani::proof]
    fn kani_stage_light_cap_and_pool_bounds() {
        let active: u32 = kani::any();
        let requested_cap: u32 = kani::any();

        let eff_cap = clamp_stage_light_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_STAGE_LIGHTS);
        assert_eq!(clamp_stage_light_cap_pure(eff_cap), eff_cap);

        let clamped_active = clamp_active_stage_lights_pure(active, requested_cap);
        assert!(clamped_active <= eff_cap);
        assert_eq!(
            validate_active_stage_lights_pure(active, requested_cap).is_ok(),
            active <= eff_cap
        );

        let pool = StageLightPoolState {
            active_lights: clamped_active,
            light_cap: eff_cap,
        };
        if let Ok(acquired) = pool.acquire_one_pure() {
            assert!(acquired.active_lights <= acquired.light_cap);
            assert!(acquired.light_cap <= MAX_STAGE_LIGHTS);
            assert_eq!(acquired.release_one_pure(), Ok(pool));
        }
        if pool.active_lights == 0 {
            assert!(pool.release_one_pure().is_err());
        }
    }
}
