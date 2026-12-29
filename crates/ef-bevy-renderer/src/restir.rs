//! RTXDI 3.0 & *ReSTIR PT Enhanced* (I3D 2026) configuration contracts for
//! `EfRestirDiGiNode`, covering unified DI+GI+PT path reservoirs, footprint-based
//! hybrid reconnection criteria, reciprocal neighbor pairing, checked Jacobian
//! clamping, and stochastic decorrelation with duplication maps.

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

use crate::RendererError;
use crate::upscaler::ActiveUpscalerKind;

/// Shift-mapping reconnection criterion balancing random replay against vertex reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ReconnectionMode {
    /// Legacy fixed distance/roughness threshold shift mapping.
    FixedThreshold,
    /// Footprint-based hybrid reconnection (random replay on glossy foil / anisotropic
    /// hosiery lobes; reconnection on diffuse lobes) with stochastic jitter.
    #[default]
    Footprint,
}

impl ReconnectionMode {
    /// Ordered list of supported reconnection modes.
    pub const ALL: [Self; 2] = [Self::FixedThreshold, Self::Footprint];

    /// Stable lowercase label for reports and deterministic digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FixedThreshold => "fixed_threshold",
            Self::Footprint => "footprint",
        }
    }
}

/// Stochastic decorrelation and duplication-map configuration mitigating temporal
/// correlation ghosting when feeding neural denoisers such as DLSS Ray Reconstruction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DecorrelationConfig {
    /// Whether 1-sample MIS Bernoulli decorrelation blending is enabled.
    pub enabled: bool,
    /// Probability weight in `[0.0, 1.0]` blending toward the independent initial reservoir.
    pub decorrelation_factor: f32,
    /// Whether duplication-map tracking is active across spatial/temporal reuse passes.
    pub duplication_map_enabled: bool,
}

impl Default for DecorrelationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            decorrelation_factor: 0.0,
            duplication_map_enabled: false,
        }
    }
}

impl DecorrelationConfig {
    /// Derive default decorrelation settings for the selected upscaler backend.
    ///
    /// Auto-enables stochastic decorrelation and duplication maps whenever
    /// [`ActiveUpscalerKind::DlssSrRr`] is selected.
    #[must_use]
    pub const fn for_upscaler(upscaler: ActiveUpscalerKind) -> Self {
        match upscaler {
            ActiveUpscalerKind::DlssSrRr => Self {
                enabled: true,
                decorrelation_factor: 0.35,
                duplication_map_enabled: true,
            },
            ActiveUpscalerKind::Fsr4
            | ActiveUpscalerKind::Xess2
            | ActiveUpscalerKind::SvgfTaaFallback => Self {
                enabled: false,
                decorrelation_factor: 0.0,
                duplication_map_enabled: false,
            },
        }
    }

    /// Validate that `decorrelation_factor` is finite and within `[0.0, 1.0]`.
    pub fn validate(&self) -> Result<(), RendererError> {
        if !self.decorrelation_factor.is_finite()
            || !(0.0..=1.0).contains(&self.decorrelation_factor)
        {
            return Err(RendererError::InvalidRestirConfig(
                "decorrelation_factor must be finite and within [0.0, 1.0]",
            ));
        }
        Ok(())
    }
}

/// Complete configuration for the unified `EfRestirDiGiNode` RTXDI 3.0 /
/// *ReSTIR PT Enhanced* path-resampling pipeline.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestirPtEnhancedConfig {
    /// Reconnection criterion (defaults to [`ReconnectionMode::Footprint`]).
    pub reconnection_mode: ReconnectionMode,
    /// Minimum path footprint required before attempting vertex reconnection.
    pub min_connection_footprint: f32,
    /// Minimum surface roughness required to classify a lobe as reconnectable.
    pub min_pdf_roughness: f32,
    /// Standard deviation for stochastic jitter on `min_connection_footprint`.
    pub min_connection_footprint_sigma: f32,
    /// Standard deviation for stochastic jitter on `min_pdf_roughness`.
    pub min_pdf_roughness_sigma: f32,
    /// Hard upper bound applied to absolute shift-mapping Jacobian determinants `|J|`.
    pub max_jacobian_clamp: f32,
    /// Whether DI, GI, and indirect PT share a single unified 64-byte path reservoir.
    pub unified_di_gi_reservoir: bool,
    /// Whether symmetric reciprocal neighbor pairing halves spatial reuse shift cost.
    pub reciprocal_neighbor_pairing: bool,
    /// Stochastic decorrelation and duplication-map configuration.
    pub decorrelation: DecorrelationConfig,
}

impl Default for RestirPtEnhancedConfig {
    fn default() -> Self {
        Self {
            reconnection_mode: ReconnectionMode::Footprint,
            min_connection_footprint: 0.05,
            min_pdf_roughness: 0.22,
            min_connection_footprint_sigma: 0.015,
            min_pdf_roughness_sigma: 0.08,
            max_jacobian_clamp: 10.0,
            unified_di_gi_reservoir: true,
            reciprocal_neighbor_pairing: true,
            decorrelation: DecorrelationConfig::default(),
        }
    }
}

impl RestirPtEnhancedConfig {
    /// Build a default configuration inheriting decorrelation settings from `upscaler`.
    #[must_use]
    pub fn for_upscaler(upscaler: ActiveUpscalerKind) -> Self {
        Self {
            decorrelation: DecorrelationConfig::for_upscaler(upscaler),
            ..Self::default()
        }
    }

    /// Validate all footprint thresholds, jitter sigmas, Jacobian clamp, and decorrelation fields.
    pub fn validate(&self) -> Result<(), RendererError> {
        let non_negative_fields = [
            (
                self.min_connection_footprint,
                "min_connection_footprint must be finite and >= 0.0",
            ),
            (
                self.min_pdf_roughness,
                "min_pdf_roughness must be finite and >= 0.0",
            ),
            (
                self.min_connection_footprint_sigma,
                "min_connection_footprint_sigma must be finite and >= 0.0",
            ),
            (
                self.min_pdf_roughness_sigma,
                "min_pdf_roughness_sigma must be finite and >= 0.0",
            ),
        ];
        for (value, msg) in non_negative_fields {
            if !value.is_finite() || value < 0.0 {
                return Err(RendererError::InvalidRestirConfig(msg));
            }
        }
        if !self.max_jacobian_clamp.is_finite() || self.max_jacobian_clamp < 1.0 {
            return Err(RendererError::InvalidRestirConfig(
                "max_jacobian_clamp must be finite and >= 1.0",
            ));
        }
        self.decorrelation.validate()?;
        Ok(())
    }

    /// Safely compute a finite, non-negative, bounded shift-mapping Jacobian `|J|`.
    ///
    /// Non-finite (`NaN`, `+/-inf`) or non-positive values fail closed to `0.0`.
    #[must_use]
    pub fn clamp_jacobian(&self, raw_jacobian: f32) -> f32 {
        if !raw_jacobian.is_finite() || !self.max_jacobian_clamp.is_finite() {
            return 0.0;
        }
        let abs_j = raw_jacobian.abs();
        if abs_j <= 0.0 {
            return 0.0;
        }
        abs_j.min(self.max_jacobian_clamp.max(0.0))
    }

    /// Whether the unified DI+GI+PT reservoir layout is active.
    #[must_use]
    pub const fn uses_unified_reservoir(&self) -> bool {
        self.unified_di_gi_reservoir
    }

    /// Whether symmetric reciprocal spatial neighbor pairing is active.
    #[must_use]
    pub const fn uses_reciprocal_pairing(&self) -> bool {
        self.reciprocal_neighbor_pairing
    }
}
