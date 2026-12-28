//! Strict `non_commercial_only` licensing gate for imported third-party PMX
//! models, mandatory clean-room replacement prompt slots, and typed
//! optical/physics rig capability flags for nine character archetypes.
//!
//! Pure-Rust, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `ef_core::digest::fnv1a_64`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PMX_LICENSE_GATE_KANI_HARNESS_COUNT: usize = 2;

/// Compact bitflags describing optical and physics rig capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub struct RigCapabilityFlags(pub u16);

impl RigCapabilityFlags {
    /// Sheer/denier anisotropic hosiery shader pass.
    pub const HOSIERY_SHEER: u16 = 1 << 0;
    /// Fishnet lattice weave hosiery shader pass.
    pub const HOSIERY_FISHNET: u16 = 1 << 1;
    /// Matte/opaque hosiery or thigh-high shader pass.
    pub const HOSIERY_OPAQUE: u16 = 1 << 2;
    /// Rigid-to-cloth garter-belt tension straps.
    pub const GARTER_BELT_STRAPS: u16 = 1 << 3;
    /// Volume-preserving skindentation pressure trough/bulge ring.
    pub const SKINDENTATION_RING: u16 = 1 << 4;
    /// Damped 120 Hz secondary soft-tissue/hair/ribbon jiggle physics.
    pub const SECONDARY_JIGGLE: u16 = 1 << 5;
    /// Gravity-driven rain wetness rivulet channel path.
    pub const RAIN_WETNESS_RIVULETS: u16 = 1 << 6;
    /// Abyssal subsurface scattering shader layer.
    pub const ABYSSAL_SUBSURFACE: u16 = 1 << 7;

    /// Returns `true` when every bit in `mask` is enabled.
    #[must_use]
    pub const fn contains(self, mask: u16) -> bool {
        (self.0 & mask) == mask
    }

    /// Count of enabled capability flags.
    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }
}

/// Target distribution profile controlling third-party PMX asset gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PmxDistributionProfile {
    /// Community/research profile permitting `non_commercial_only` PMX models.
    NonCommercial,
    /// Commercial profile that fails closed until swapped to a clean-room asset.
    Commercial,
}

/// Canonical character archetype presets covered by the PMX rig capability table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterRigArchetype {
    /// Anastasya archetype preset.
    Anastasya,
    /// Escoffier archetype preset.
    Escoffier,
    /// Sandrone archetype preset.
    Sandrone,
    /// Kafka archetype preset.
    Kafka,
    /// Firefly archetype preset.
    Firefly,
    /// Herta archetype preset.
    Herta,
    /// Skirk archetype preset.
    Skirk,
    /// Yixuan archetype preset.
    Yixuan,
    /// Remielle archetype preset.
    Remielle,
}

impl CharacterRigArchetype {
    /// All nine canonical character rig archetypes in deterministic order.
    pub const ALL: [Self; 9] = [
        Self::Anastasya,
        Self::Escoffier,
        Self::Sandrone,
        Self::Kafka,
        Self::Firefly,
        Self::Herta,
        Self::Skirk,
        Self::Yixuan,
        Self::Remielle,
    ];

    /// Stable machine identifier.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Anastasya => "anastasya",
            Self::Escoffier => "escoffier",
            Self::Sandrone => "sandrone",
            Self::Kafka => "kafka",
            Self::Firefly => "firefly",
            Self::Herta => "herta",
            Self::Skirk => "skirk",
            Self::Yixuan => "yixuan",
            Self::Remielle => "remielle",
        }
    }

    /// Mandatory clean-room replacement prompt key for Commercial swaps.
    #[must_use]
    pub const fn replacement_prompt_key(self) -> &'static str {
        match self {
            Self::Anastasya => "cleanroom.anastasya.formal_hosiery_v1",
            Self::Escoffier => "cleanroom.escoffier.patissier_garter_v1",
            Self::Sandrone => "cleanroom.sandrone.automaton_gothic_v1",
            Self::Kafka => "cleanroom.kafka.trench_sheer_v1",
            Self::Firefly => "cleanroom.firefly.mecha_thighhigh_v1",
            Self::Herta => "cleanroom.herta.doll_ribbon_v1",
            Self::Skirk => "cleanroom.skirk.abyssal_sss_v1",
            Self::Yixuan => "cleanroom.yixuan.ink_silk_v1",
            Self::Remielle => "cleanroom.remielle.celestial_sheer_v1",
        }
    }

    /// Typed optical and physics rig capability flags for this archetype.
    #[must_use]
    pub const fn rig_capabilities(self) -> RigCapabilityFlags {
        use RigCapabilityFlags as F;
        let bits = match self {
            Self::Anastasya => {
                F::HOSIERY_SHEER
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
            }
            Self::Escoffier => {
                F::HOSIERY_OPAQUE
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
            }
            Self::Sandrone => {
                F::HOSIERY_FISHNET
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
            }
            Self::Kafka => {
                F::HOSIERY_SHEER
                    | F::HOSIERY_FISHNET
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
            }
            Self::Firefly => {
                F::HOSIERY_OPAQUE
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
            }
            Self::Herta => F::HOSIERY_OPAQUE | F::SECONDARY_JIGGLE | F::RAIN_WETNESS_RIVULETS,
            Self::Skirk => {
                F::HOSIERY_SHEER
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
                    | F::ABYSSAL_SUBSURFACE
            }
            Self::Yixuan => {
                F::HOSIERY_SHEER
                    | F::GARTER_BELT_STRAPS
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
            }
            Self::Remielle => {
                F::HOSIERY_SHEER
                    | F::SKINDENTATION_RING
                    | F::SECONDARY_JIGGLE
                    | F::RAIN_WETNESS_RIVULETS
                    | F::ABYSSAL_SUBSURFACE
            }
        };
        RigCapabilityFlags(bits)
    }
}

/// Complete preset descriptor for an imported PMX character archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxArchetypePreset {
    /// Archetype enum identity.
    pub archetype: CharacterRigArchetype,
    /// Unconditionally `true` for imported third-party PMX reference models.
    pub non_commercial_only: bool,
    /// Mandatory non-empty clean-room replacement prompt key.
    pub replacement_prompt_key: &'static str,
    /// Typed optical and physics rig capabilities.
    pub rig_capabilities: RigCapabilityFlags,
}

/// Returns the canonical preset descriptor for `archetype`.
#[must_use]
pub const fn archetype_preset(archetype: CharacterRigArchetype) -> PmxArchetypePreset {
    PmxArchetypePreset {
        archetype,
        non_commercial_only: true,
        replacement_prompt_key: archetype.replacement_prompt_key(),
        rig_capabilities: archetype.rig_capabilities(),
    }
}

/// Pure scalar PMX Commercial licensing decision used by zero-escape Kani proofs.
#[must_use]
pub const fn pmx_allows_selection(
    profile: PmxDistributionProfile,
    is_third_party_pmx: bool,
    explicit_non_commercial_only: bool,
    clean_room_swapped: bool,
) -> bool {
    let effective_nc = is_third_party_pmx || explicit_non_commercial_only;
    match profile {
        PmxDistributionProfile::NonCommercial => true,
        PmxDistributionProfile::Commercial => !effective_nc && clean_room_swapped,
    }
}

/// Resolution result for evaluating a PMX archetype entry under a distribution profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxLicenseResolution {
    /// Evaluated archetype.
    pub archetype: CharacterRigArchetype,
    /// Distribution profile checked.
    pub profile: PmxDistributionProfile,
    /// Effective `non_commercial_only` flag (always `true` for imported PMX).
    pub non_commercial_only: bool,
    /// True when the PMX model itself is permitted to ship in this profile.
    pub pmx_allowed: bool,
    /// True when Commercial gating blocked the PMX model pending clean-room swap.
    pub blocked_awaiting_swap: bool,
    /// Clean-room replacement prompt key required to unblock Commercial builds.
    pub replacement_prompt_key: String,
    /// Typed rig capability flags carried forward to the replacement asset.
    pub rig_capabilities: RigCapabilityFlags,
    /// Deterministic 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64`.
    pub resolution_digest_hex: String,
}

/// Resolves whether an imported third-party PMX archetype may load under `profile`.
#[must_use]
pub fn resolve_pmx_archetype_license(
    archetype: CharacterRigArchetype,
    profile: PmxDistributionProfile,
    clean_room_swapped: bool,
) -> PmxLicenseResolution {
    let preset = archetype_preset(archetype);
    let pmx_allowed = pmx_allows_selection(
        profile,
        true,
        preset.non_commercial_only,
        clean_room_swapped,
    );
    let blocked_awaiting_swap =
        matches!(profile, PmxDistributionProfile::Commercial) && !pmx_allowed;
    let payload = format!(
        "PMX-LIC:{}:{:?}:{}:{}:{:04x}:{}",
        archetype.slug(),
        profile,
        u8::from(pmx_allowed),
        u8::from(blocked_awaiting_swap),
        preset.rig_capabilities.0,
        preset.replacement_prompt_key
    );
    let resolution_digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));

    PmxLicenseResolution {
        archetype,
        profile,
        non_commercial_only: preset.non_commercial_only,
        pmx_allowed,
        blocked_awaiting_swap,
        replacement_prompt_key: preset.replacement_prompt_key.to_owned(),
        rig_capabilities: preset.rig_capabilities,
        resolution_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: Commercial profile never selects a `non_commercial_only` PMX model.
    #[kani::proof]
    fn proof_commercial_never_selects_non_commercial_pmx() {
        let is_third_party: bool = kani::any();
        let explicit_nc: bool = kani::any();
        let swapped: bool = kani::any();
        if pmx_allows_selection(
            PmxDistributionProfile::Commercial,
            is_third_party,
            explicit_nc,
            swapped,
        ) {
            assert!(!is_third_party && !explicit_nc && swapped);
        }
    }

    /// Zero-escape proof: every archetype preset carries a non-empty replacement prompt key.
    #[kani::proof]
    fn proof_every_archetype_preset_has_non_empty_replacement_key() {
        let mut i = 0;
        while i < CharacterRigArchetype::ALL.len() {
            let preset = archetype_preset(CharacterRigArchetype::ALL[i]);
            assert!(!preset.replacement_prompt_key.is_empty());
            assert!(preset.non_commercial_only);
            assert!(preset.rig_capabilities.count() > 0);
            i += 1;
        }
    }
}
