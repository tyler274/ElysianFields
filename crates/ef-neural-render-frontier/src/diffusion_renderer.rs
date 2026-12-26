//! Offline *DiffusionRenderer* inverse/forward relighting manifest contracts
//! bridging layered key-art bundles produced by `ef-asset-baker`.

use std::collections::BTreeSet;

use ef_asset_baker::KeyArtLayerBundle;
use serde::{Deserialize, Serialize};

use crate::FrontierError;

/// Current serialized schema version for [`DiffusionRelightManifest`].
pub const DIFFUSION_MANIFEST_SCHEMA_VERSION: u32 = 1;

const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;
const EPS_DIR: f32 = 1.0e-6;

/// Required intrinsic G-buffer channels decomposed by inverse rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GbufferChannelKind {
    /// Base surface albedo / diffuse reflectance.
    Albedo,
    /// Tangent- or world-space surface normal.
    Normal,
    /// Linear perceptual roughness channel.
    Roughness,
    /// Linear metallic foil mask channel.
    Metallic,
    /// Normalized linear depth channel.
    Depth,
}

impl GbufferChannelKind {
    /// Canonical ordered list of all five required G-buffer channels.
    pub const ALL: [Self; 5] = [
        Self::Albedo,
        Self::Normal,
        Self::Roughness,
        Self::Metallic,
        Self::Depth,
    ];

    /// Stable machine-readable channel identifier.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Albedo => "albedo",
            Self::Normal => "normal",
            Self::Roughness => "roughness",
            Self::Metallic => "metallic",
            Self::Depth => "depth",
        }
    }

    /// Return `true` when the channel encodes linear data rather than sRGB color.
    #[must_use]
    pub const fn is_linear(self) -> bool {
        !matches!(self, Self::Albedo)
    }
}

/// Offline inverse-rendering decomposition plan targeting intrinsic G-buffer maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InverseRenderPlan {
    /// Stable asset identifier (e.g., card ID or boss rig ID).
    pub asset_id: String,
    /// Target G-buffer width in pixels.
    pub width: u32,
    /// Target G-buffer height in pixels.
    pub height: u32,
    /// Ordered G-buffer channels emitted by the inverse pass.
    pub channels: Vec<GbufferChannelKind>,
    /// Deterministic diffusion denoising step count.
    pub diffusion_steps: u32,
    /// Fixed seed guaranteeing reproducible offline bakes.
    pub deterministic_seed: u64,
    /// Byte length of the source layered albedo PNG (`0` for planning-only manifests).
    pub key_art_albedo_bytes: usize,
    /// Byte length of the source roughness PNG (`0` for planning-only manifests).
    pub key_art_roughness_bytes: usize,
    /// Byte length of the source metallic PNG (`0` for planning-only manifests).
    pub key_art_metallic_bytes: usize,
    /// FNV-1a digest of the source layered key-art maps.
    pub key_art_digest: u64,
}

impl InverseRenderPlan {
    /// Validate dimensions, diffusion steps, and complete non-duplicate G-buffer coverage.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.asset_id.trim().is_empty() {
            return Err(FrontierError::InvalidManifest(
                "inverse render asset_id must not be empty",
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(FrontierError::InvalidManifest(
                "inverse render dimensions must be positive",
            ));
        }
        if self.diffusion_steps == 0 {
            return Err(FrontierError::InvalidManifest(
                "inverse render diffusion_steps must be positive",
            ));
        }

        let mut seen = BTreeSet::new();
        for channel in &self.channels {
            if !seen.insert(*channel) {
                return Err(FrontierError::InvalidManifest(
                    "inverse render plan contains duplicate g-buffer channel",
                ));
            }
        }
        for required in GbufferChannelKind::ALL {
            if !seen.contains(&required) {
                return Err(FrontierError::InvalidManifest(
                    "inverse render plan is missing a required g-buffer channel",
                ));
            }
        }
        Ok(())
    }

    /// Deterministic FNV-1a digest over the inverse-render plan metadata.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut hash = FNV_OFFSET_BASIS;
        hash = mix_bytes(hash, self.asset_id.as_bytes());
        hash = mix_u64(hash, u64::from(self.width));
        hash = mix_u64(hash, u64::from(self.height));
        hash = mix_u64(hash, u64::from(self.diffusion_steps));
        hash = mix_u64(hash, self.deterministic_seed);
        hash = mix_u64(hash, self.key_art_digest);
        for channel in &self.channels {
            hash = mix_bytes(hash, channel.name().as_bytes());
        }
        hash
    }
}

/// Curated lighting moods for consistent offline card and boss forward relighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForwardRelightPreset {
    /// Cool twilight blue key with pale sodium ambient bounce.
    BelobogTwilight,
    /// High-contrast magenta/cyan neon key lighting for dreamscape vistas.
    PenaconyNeon,
    /// Warm paper-lantern amber key with jade twilight fill.
    XianzhouLantern,
    /// Intense crimson/gold rim lighting for phase-two boss transitions.
    BossPhaseEnrage,
}

impl ForwardRelightPreset {
    /// Canonical ordered list of all built-in relighting presets.
    pub const ALL: [Self; 4] = [
        Self::BelobogTwilight,
        Self::PenaconyNeon,
        Self::XianzhouLantern,
        Self::BossPhaseEnrage,
    ];

    /// Stable machine-readable preset identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BelobogTwilight => "belobog_twilight",
            Self::PenaconyNeon => "penacony_neon",
            Self::XianzhouLantern => "xianzhou_lantern",
            Self::BossPhaseEnrage => "boss_phase_enrage",
        }
    }

    /// World-space directional key-light vector (unit length).
    #[must_use]
    pub const fn key_light_dir(self) -> [f32; 3] {
        match self {
            Self::BelobogTwilight => [-0.45, 0.75, 0.484_768],
            Self::PenaconyNeon => [0.60, 0.48, 0.639_999_9],
            Self::XianzhouLantern => [0.32, 0.80, 0.507_543_1],
            Self::BossPhaseEnrage => [-0.72, 0.44, 0.536_656_3],
        }
    }

    /// Linear RGB intensity of the primary directional key light.
    #[must_use]
    pub const fn key_light_rgb(self) -> [f32; 3] {
        match self {
            Self::BelobogTwilight => [0.68, 0.78, 1.15],
            Self::PenaconyNeon => [1.35, 0.52, 1.25],
            Self::XianzhouLantern => [1.28, 0.86, 0.44],
            Self::BossPhaseEnrage => [1.65, 0.34, 0.22],
        }
    }

    /// Linear RGB ambient fill radiance.
    #[must_use]
    pub const fn ambient_rgb(self) -> [f32; 3] {
        match self {
            Self::BelobogTwilight => [0.18, 0.22, 0.34],
            Self::PenaconyNeon => [0.14, 0.20, 0.36],
            Self::XianzhouLantern => [0.22, 0.24, 0.20],
            Self::BossPhaseEnrage => [0.26, 0.08, 0.06],
        }
    }

    /// Exposure compensation in EV stops paired with this preset.
    #[must_use]
    pub const fn exposure_ev(self) -> f32 {
        match self {
            Self::BelobogTwilight => -0.25,
            Self::PenaconyNeon => 0.15,
            Self::XianzhouLantern => 0.0,
            Self::BossPhaseEnrage => 0.45,
        }
    }
}

/// Forward relighting pass entry baked from an [`InverseRenderPlan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForwardRelightPass {
    /// Selected lighting preset.
    pub preset: ForwardRelightPreset,
    /// Directional key-light vector.
    pub key_light_dir: [f32; 3],
    /// Linear RGB key-light intensity.
    pub key_light_rgb: [f32; 3],
    /// Linear RGB ambient radiance.
    pub ambient_rgb: [f32; 3],
    /// Exposure offset in EV stops.
    pub exposure_ev: f32,
    /// Deterministic digest linking the inverse plan digest and preset parameters.
    pub output_digest: u64,
}

impl ForwardRelightPass {
    /// Build a relight pass from `preset` bound to `inverse_digest`.
    #[must_use]
    pub fn from_preset(preset: ForwardRelightPreset, inverse_digest: u64) -> Self {
        let key_light_dir = preset.key_light_dir();
        let key_light_rgb = preset.key_light_rgb();
        let ambient_rgb = preset.ambient_rgb();
        let exposure_ev = preset.exposure_ev();

        let mut hash = inverse_digest;
        hash = mix_bytes(hash, preset.label().as_bytes());
        for v in key_light_dir
            .into_iter()
            .chain(key_light_rgb)
            .chain(ambient_rgb)
            .chain(std::iter::once(exposure_ev))
        {
            hash = mix_u64(hash, u64::from(v.to_bits()));
        }

        Self {
            preset,
            key_light_dir,
            key_light_rgb,
            ambient_rgb,
            exposure_ev,
            output_digest: hash,
        }
    }

    /// Validate that direction, radiance, and exposure values are finite and well-formed.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.key_light_dir.iter().any(|v| !v.is_finite()) {
            return Err(FrontierError::NonFiniteInput(
                "forward relight key_light_dir must be finite",
            ));
        }
        let len_sq = self.key_light_dir[0] * self.key_light_dir[0]
            + self.key_light_dir[1] * self.key_light_dir[1]
            + self.key_light_dir[2] * self.key_light_dir[2];
        if len_sq <= EPS_DIR * EPS_DIR {
            return Err(FrontierError::InvalidManifest(
                "forward relight key_light_dir must be non-zero",
            ));
        }
        if self
            .key_light_rgb
            .iter()
            .chain(self.ambient_rgb.iter())
            .any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err(FrontierError::InvalidManifest(
                "forward relight RGB terms must be finite and non-negative",
            ));
        }
        if !self.exposure_ev.is_finite() {
            return Err(FrontierError::NonFiniteInput(
                "forward relight exposure_ev must be finite",
            ));
        }
        Ok(())
    }
}

/// Complete offline *DiffusionRenderer* inverse-render and forward-relight manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffusionRelightManifest {
    /// Serialized manifest schema version (`1`).
    pub schema_version: u32,
    /// Intrinsic G-buffer inverse-rendering plan.
    pub inverse_plan: InverseRenderPlan,
    /// Ordered forward-relighting passes generated for this asset.
    pub relight_passes: Vec<ForwardRelightPass>,
    /// Number of upstream `ef-asset-baker` craft upgrade plans linked to this asset.
    pub craft_plan_count: usize,
    /// Deterministic FNV-1a digest over the full manifest.
    pub manifest_digest: u64,
}

impl DiffusionRelightManifest {
    /// Construct a planning manifest for `asset_id` across the supplied `presets`.
    pub fn build_manifest(
        asset_id: impl Into<String>,
        width: u32,
        height: u32,
        presets: &[ForwardRelightPreset],
        diffusion_steps: u32,
        seed: u64,
    ) -> Result<Self, FrontierError> {
        let inverse_plan = InverseRenderPlan {
            asset_id: asset_id.into(),
            width,
            height,
            channels: GbufferChannelKind::ALL.to_vec(),
            diffusion_steps,
            deterministic_seed: seed,
            key_art_albedo_bytes: 0,
            key_art_roughness_bytes: 0,
            key_art_metallic_bytes: 0,
            key_art_digest: 0,
        };
        Self::finalize(inverse_plan, presets, 0)
    }

    /// Construct a relighting manifest bridged directly from an `ef-asset-baker` key-art bundle.
    pub fn from_key_art_bundle(
        asset_id: impl Into<String>,
        width: u32,
        height: u32,
        bundle: &KeyArtLayerBundle,
        presets: &[ForwardRelightPreset],
        diffusion_steps: u32,
        seed: u64,
    ) -> Result<Self, FrontierError> {
        let mut key_art_digest = FNV_OFFSET_BASIS;
        key_art_digest = mix_bytes(key_art_digest, &bundle.albedo_png);
        key_art_digest = mix_bytes(key_art_digest, &bundle.roughness_png);
        key_art_digest = mix_bytes(key_art_digest, &bundle.metallic_png);

        let inverse_plan = InverseRenderPlan {
            asset_id: asset_id.into(),
            width,
            height,
            channels: GbufferChannelKind::ALL.to_vec(),
            diffusion_steps,
            deterministic_seed: seed,
            key_art_albedo_bytes: bundle.albedo_png.len(),
            key_art_roughness_bytes: bundle.roughness_png.len(),
            key_art_metallic_bytes: bundle.metallic_png.len(),
            key_art_digest,
        };
        Self::finalize(inverse_plan, presets, bundle.craft_plans.len())
    }

    fn finalize(
        inverse_plan: InverseRenderPlan,
        presets: &[ForwardRelightPreset],
        craft_plan_count: usize,
    ) -> Result<Self, FrontierError> {
        inverse_plan.validate()?;
        if presets.is_empty() {
            return Err(FrontierError::InvalidManifest(
                "diffusion manifest requires at least one forward relight preset",
            ));
        }
        let inv_digest = inverse_plan.digest();
        let relight_passes: Vec<ForwardRelightPass> = presets
            .iter()
            .copied()
            .map(|preset| ForwardRelightPass::from_preset(preset, inv_digest))
            .collect();

        let mut manifest_digest = inv_digest;
        manifest_digest = mix_u64(
            manifest_digest,
            u64::from(DIFFUSION_MANIFEST_SCHEMA_VERSION),
        );
        manifest_digest = mix_u64(manifest_digest, craft_plan_count as u64);
        for pass in &relight_passes {
            manifest_digest = mix_u64(manifest_digest, pass.output_digest);
        }

        let manifest = Self {
            schema_version: DIFFUSION_MANIFEST_SCHEMA_VERSION,
            inverse_plan,
            relight_passes,
            craft_plan_count,
            manifest_digest,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validate schema version, G-buffer channel completeness, and every relight pass.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.schema_version != DIFFUSION_MANIFEST_SCHEMA_VERSION {
            return Err(FrontierError::InvalidManifest(
                "unsupported diffusion manifest schema_version",
            ));
        }
        self.inverse_plan.validate()?;
        if self.relight_passes.is_empty() {
            return Err(FrontierError::InvalidManifest(
                "diffusion manifest requires at least one forward relight pass",
            ));
        }
        for pass in &self.relight_passes {
            pass.validate()?;
        }
        Ok(())
    }
}

fn mix_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn mix_u64(hash: u64, value: u64) -> u64 {
    mix_bytes(hash, &value.to_le_bytes())
}
