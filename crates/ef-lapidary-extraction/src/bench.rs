//! Lapidary Bench bridge running real `bevy-gemcut-core` geometry, spectral
//! raytracing, and Snell-refracted intaglio relief evaluation to mint
//! `ForgedVariantCard` instances inside a `PlayerVault`.
//!
//! Safety guarantees:
//! - Only secured rough minerals from `ExtractionSatchel::secured_stash` may be
//!   consumed; unsecured raid-satchel and safe-pocket lots fail closed.
//! - Permanently learned designs in `LapidaryGrimoire` are never removed.
//! - Requesting `IntaglioMode::EssexDomeReverseIntaglio` fails closed unless
//!   an Essex-capable `MasterIntaglioSchematicRecord` is present in the
//!   player's grimoire.
//! - All raytraced floating-point metrics are converted deterministically to
//!   clamped fixed-point BPS (`0..=10_000`) via `OpticalMetricsBps::from_unit_f64`.

use bevy_gemcut_core::{
    CarvingFinish, GemDesign, GemFormatError, GemGeometryError, IntaglioMode, IntaglioRayConfig,
    MineralKind, MineralProfile, OpticalMetrics, PresetCut, RaytraceConfig, ReliefArchetype,
    ReliefError, build_gem_mesh, parse_asc, procedural_silhouette_relief, trace_gem_optics,
    trace_intaglio_ray,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ascendancy::{ForgedVariantCard, IntaglioTier, OpticalMetricsBps};
use crate::collection::{ForgeError, PlayerVault};
use crate::model::{
    LearnedDesignId, MasterIntaglioSchematicId, MineralSpecies, RoughMineralLot, SatchelError,
};

/// Default relief heightfield dimension evaluated during intaglio carving.
const DEFAULT_INTAGLIO_RELIEF_DIM: usize = 32;

/// Maps an extraction [`MineralSpecies`] to its exact optical twin in
/// `bevy-gemcut-core`.
#[must_use]
pub const fn mineral_species_to_gemcut(species: MineralSpecies) -> MineralKind {
    match species {
        MineralSpecies::Diamond => MineralKind::Diamond,
        MineralSpecies::Corundum => MineralKind::Corundum,
        MineralSpecies::Quartz => MineralKind::Quartz,
        MineralSpecies::Emerald => MineralKind::Emerald,
        MineralSpecies::Garnet => MineralKind::Garnet,
        MineralSpecies::Zircon => MineralKind::Zircon,
        MineralSpecies::Sphene => MineralKind::Sphene,
        MineralSpecies::Moissanite => MineralKind::Moissanite,
        MineralSpecies::Yag => MineralKind::Yag,
        MineralSpecies::CubicZirconia => MineralKind::CubicZirconia,
        MineralSpecies::Tourmaline => MineralKind::Tourmaline,
        MineralSpecies::Tanzanite => MineralKind::Tanzanite,
    }
}

/// Converts unit-interval `bevy-gemcut-core` [`OpticalMetrics`] into clamped
/// fixed-point basis points (`0..=10_000`).
#[must_use]
pub fn optical_metrics_to_bps(metrics: OpticalMetrics) -> OpticalMetricsBps {
    OpticalMetricsBps::from_unit_f64(
        metrics.iso_brightness,
        metrics.cos_brightness,
        metrics.fire,
        metrics.scintillation,
        metrics.windowing,
    )
}

/// Source geometry diagram supplied to the Lapidary Bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchCutSource {
    /// One of the twelve built-in procedural reference cuts.
    Preset(PresetCut),
    /// Custom GemCAD `.asc` source text parsed strictly before tracing.
    AscDiagram(String),
}

impl BenchCutSource {
    /// Parses this cut source into a validated `GemDesign`.
    pub fn to_design(&self) -> Result<GemDesign, GemFormatError> {
        match self {
            Self::Preset(preset) => preset.to_design(),
            Self::AscDiagram(asc) => parse_asc(asc),
        }
    }
}

/// Optional incised intaglio or reverse-intaglio carving request executed at
/// the Lapidary Bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct IntaglioRequest {
    /// Geometric placement (`FrontTableIntaglio`, `ReversePavilionIntaglio`, or
    /// `EssexDomeReverseIntaglio`).
    pub mode: IntaglioMode,
    /// Optical surface finish inside recessed walls.
    pub finish: CarvingFinish,
    /// Procedural relief archetype evaluated by the relief-march raytracer.
    pub archetype: ReliefArchetype,
    /// Permanently learned Master Intaglio Schematic required for Essex crystal
    /// masterworks (and verified if supplied for any mode).
    pub master_schematic_id: Option<MasterIntaglioSchematicId>,
}

/// Complete request to cut a secured rough mineral and mint a forged card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchMintRequest {
    /// Target base card identifier stamped onto the forged variant.
    pub base_card_id: String,
    /// Unique card instance ID allocated for the minted card.
    pub forged_instance_id: u64,
    /// Permanently learned design ID verified in `PlayerVault::grimoire`.
    pub design_id: LearnedDesignId,
    /// Secured mineral lot ID inside `ExtractionSatchel::secured_stash`.
    pub secured_lot_id: u64,
    /// GemCAD `.asc` diagram or built-in preset cut to raytrace.
    pub cut: BenchCutSource,
    /// Optional raytracer settings; defaults to `RaytraceConfig::default()`.
    pub raytrace_config: Option<RaytraceConfig>,
    /// Optional front/reverse/Essex intaglio carving request.
    pub intaglio: Option<IntaglioRequest>,
}

/// Deterministic summary produced by tracing a carved intaglio ray through
/// `bevy-gemcut-core::trace_intaglio_ray`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntaglioEvaluation {
    pub mode: IntaglioMode,
    pub finish: CarvingFinish,
    pub archetype: ReliefArchetype,
    pub master_schematic_id: Option<MasterIntaglioSchematicId>,
    pub hit_relief: bool,
    pub tir_framed: bool,
    pub parallax_x_bps: i32,
    pub parallax_y_bps: i32,
    pub sample_rgb_bps: [u16; 3],
}

/// Read-only preview emitted by [`evaluate_cut_optics`] without consuming a
/// mineral lot or mutating player state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CutOpticsPreview {
    pub species: MineralSpecies,
    pub raw_optics: OpticalMetrics,
    pub optics_bps: OpticalMetricsBps,
    pub rays_traced: usize,
    pub facet_count: usize,
    pub mesh_volume_mm3: f64,
}

/// Receipt emitted after successfully minting a forged card at the bench.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchMintReceipt {
    pub card: ForgedVariantCard,
    pub intaglio_tier: IntaglioTier,
    pub raw_optics: OpticalMetrics,
    pub optics_bps: OpticalMetricsBps,
    pub rays_traced: usize,
    pub facet_count: usize,
    pub mesh_volume_mm3: f64,
    pub intaglio_evaluation: Option<IntaglioEvaluation>,
    pub design_preserved: bool,
    pub mineral_consumed: bool,
}

/// Errors emitted when Lapidary Bench validation, parsing, geometry building,
/// or minting fails closed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BenchMintError {
    #[error("lapidary design {design_id:?} has not been learned yet")]
    DesignNotLearned { design_id: LearnedDesignId },
    #[error("forged card instance {card_instance_id} already exists in vault")]
    DuplicateCardInstance { card_instance_id: u64 },
    #[error("mineral lot {lot_id} is still unsecured and must be extracted before forging")]
    MineralUnsecured { lot_id: u64 },
    #[error("essex crystal intaglio requires a permanently learned master schematic")]
    MasterSchematicRequired,
    #[error("master intaglio schematic {schematic_id:?} has not been learned yet")]
    MasterSchematicNotLearned {
        schematic_id: MasterIntaglioSchematicId,
    },
    #[error("master intaglio schematic {schematic_id:?} is not essex-capable")]
    SchematicNotEssexCapable {
        schematic_id: MasterIntaglioSchematicId,
    },
    #[error("invalid gemcut .asc diagram: {0}")]
    GemFormat(#[from] GemFormatError),
    #[error("gem geometry build failed: {0}")]
    GemGeometry(#[from] GemGeometryError),
    #[error("intaglio relief construction failed: {0}")]
    Relief(#[from] ReliefError),
    #[error("bench forge failed: {0}")]
    Forge(#[from] ForgeError),
}

/// Evaluates a cut diagram against a mineral species using the real
/// `bevy-gemcut-core` half-space mesh builder and spectral raytracer without
/// mutating any player vault state.
pub fn evaluate_cut_optics(
    cut: &BenchCutSource,
    species: MineralSpecies,
    raytrace_config: Option<&RaytraceConfig>,
) -> Result<CutOpticsPreview, BenchMintError> {
    let design = cut.to_design()?;
    let mesh = build_gem_mesh(&design)?;
    let profile = MineralProfile::from_kind(mineral_species_to_gemcut(species));
    let owned_default;
    let config = match raytrace_config {
        Some(cfg) => cfg,
        None => {
            owned_default = RaytraceConfig::default();
            &owned_default
        }
    };
    let raw_optics = trace_gem_optics(&mesh, &profile, config);
    let optics_bps = optical_metrics_to_bps(raw_optics);

    Ok(CutOpticsPreview {
        species,
        raw_optics,
        optics_bps,
        rays_traced: raw_optics.rays_traced,
        facet_count: mesh.metrics.face_count,
        mesh_volume_mm3: mesh.metrics.volume_mm3,
    })
}

/// Executes the real `bevy-gemcut-core` cut-to-card minting pipeline against a
/// [`PlayerVault`].
///
/// Guarantees:
/// - Fails closed before consuming any mineral if the card ID already exists,
///   the design is unlearned, the mineral lot is still in `raid_satchel` or
///   `safe_pocket`, or an `EssexDomeReverseIntaglio` request lacks an
///   Essex-capable master schematic in the player's grimoire.
/// - Consumes ONLY the secured mineral lot.
/// - Preserves the learned design and master schematic in the grimoire.
pub fn mint_forged_card_from_gemcut(
    vault: &mut PlayerVault,
    request: &BenchMintRequest,
) -> Result<BenchMintReceipt, BenchMintError> {
    if vault
        .owned_cards()
        .contains_key(&request.forged_instance_id)
    {
        return Err(BenchMintError::DuplicateCardInstance {
            card_instance_id: request.forged_instance_id,
        });
    }
    if !vault.grimoire().contains(request.design_id) {
        return Err(BenchMintError::DesignNotLearned {
            design_id: request.design_id,
        });
    }

    let lot_species = locate_secured_mineral(vault, request.secured_lot_id)?.species;
    let has_verified_essex_schematic =
        validate_intaglio_authorization(vault, request.intaglio.as_ref())?;

    let preview = evaluate_cut_optics(&request.cut, lot_species, request.raytrace_config.as_ref())?;
    let intaglio_evaluation = match request.intaglio.as_ref() {
        Some(ireq) => Some(evaluate_intaglio(ireq, lot_species)?),
        None => None,
    };

    let card = vault.forge_from_secured_mineral(
        request.base_card_id.clone(),
        request.forged_instance_id,
        request.design_id,
        request.secured_lot_id,
        preview.optics_bps,
    )?;

    let intaglio_tier = resolve_bench_intaglio_tier(
        &card,
        request.intaglio.as_ref(),
        has_verified_essex_schematic,
    );
    let design_preserved = vault.grimoire().contains(request.design_id);
    let mineral_consumed = !vault
        .satchel
        .secured_stash()
        .iter()
        .any(|lot| lot.id == request.secured_lot_id);

    Ok(BenchMintReceipt {
        card,
        intaglio_tier,
        raw_optics: preview.raw_optics,
        optics_bps: preview.optics_bps,
        rays_traced: preview.rays_traced,
        facet_count: preview.facet_count,
        mesh_volume_mm3: preview.mesh_volume_mm3,
        intaglio_evaluation,
        design_preserved,
        mineral_consumed,
    })
}

fn locate_secured_mineral(
    vault: &PlayerVault,
    lot_id: u64,
) -> Result<&RoughMineralLot, BenchMintError> {
    if let Some(lot) = vault
        .satchel
        .secured_stash()
        .iter()
        .find(|lot| lot.id == lot_id)
    {
        return Ok(lot);
    }
    let in_unsecured = vault
        .satchel
        .raid_satchel()
        .iter()
        .any(|lot| lot.id == lot_id)
        || vault
            .satchel
            .safe_pocket()
            .iter()
            .any(|lot| lot.id == lot_id);
    if in_unsecured {
        return Err(BenchMintError::MineralUnsecured { lot_id });
    }
    Err(BenchMintError::Forge(ForgeError::MineralUnavailable(
        SatchelError::LotNotFound { lot_id },
    )))
}

fn validate_intaglio_authorization(
    vault: &PlayerVault,
    intaglio: Option<&IntaglioRequest>,
) -> Result<bool, BenchMintError> {
    let Some(req) = intaglio else {
        return Ok(false);
    };
    if let Some(sid) = req.master_schematic_id {
        let Some(rec) = vault.grimoire().get_intaglio_schematic(sid) else {
            return Err(BenchMintError::MasterSchematicNotLearned { schematic_id: sid });
        };
        if req.mode == IntaglioMode::EssexDomeReverseIntaglio && !rec.essex_capable {
            return Err(BenchMintError::SchematicNotEssexCapable { schematic_id: sid });
        }
        return Ok(rec.essex_capable && req.mode == IntaglioMode::EssexDomeReverseIntaglio);
    }
    if req.mode == IntaglioMode::EssexDomeReverseIntaglio {
        return Err(BenchMintError::MasterSchematicRequired);
    }
    Ok(false)
}

fn evaluate_intaglio(
    req: &IntaglioRequest,
    species: MineralSpecies,
) -> Result<IntaglioEvaluation, ReliefError> {
    let relief = procedural_silhouette_relief(
        DEFAULT_INTAGLIO_RELIEF_DIM,
        DEFAULT_INTAGLIO_RELIEF_DIM,
        req.archetype,
    )?;
    let profile = MineralProfile::from_kind(mineral_species_to_gemcut(species));
    let config = IntaglioRayConfig {
        mode: req.mode,
        finish: req.finish,
        ior: clamp_f64_to_f32(profile.refractive_index, 1.544),
        ..IntaglioRayConfig::default()
    };
    let sample = trace_intaglio_ray(&relief, [0.5, 0.5], [0.22, -0.10, -0.97], &config);
    Ok(IntaglioEvaluation {
        mode: req.mode,
        finish: req.finish,
        archetype: req.archetype,
        master_schematic_id: req.master_schematic_id,
        hit_relief: sample.hit_relief,
        tir_framed: sample.tir_framed,
        parallax_x_bps: signed_unit_f32_to_bps(sample.parallax_offset[0]),
        parallax_y_bps: signed_unit_f32_to_bps(sample.parallax_offset[1]),
        sample_rgb_bps: [
            unit_f32_to_bps(sample.rgb[0]),
            unit_f32_to_bps(sample.rgb[1]),
            unit_f32_to_bps(sample.rgb[2]),
        ],
    })
}

const fn resolve_bench_intaglio_tier(
    card: &ForgedVariantCard,
    intaglio: Option<&IntaglioRequest>,
    has_verified_essex_schematic: bool,
) -> IntaglioTier {
    let Some(req) = intaglio else {
        return IntaglioTier::None;
    };
    let derived = card.intaglio_tier(has_verified_essex_schematic);
    match req.mode {
        IntaglioMode::FrontTableIntaglio => match derived {
            IntaglioTier::None => IntaglioTier::None,
            IntaglioTier::FrontSignetIntaglio
            | IntaglioTier::ReverseCharacterIntaglio
            | IntaglioTier::EssexCrystalMasterwork => IntaglioTier::FrontSignetIntaglio,
        },
        IntaglioMode::ReversePavilionIntaglio => match derived {
            IntaglioTier::EssexCrystalMasterwork => IntaglioTier::ReverseCharacterIntaglio,
            other => other,
        },
        IntaglioMode::EssexDomeReverseIntaglio => derived,
    }
}

fn clamp_f64_to_f32(value: f64, fallback: f64) -> f32 {
    if value.is_finite() {
        value.clamp(1.0, 4.0) as f32
    } else {
        fallback as f32
    }
}

fn unit_f32_to_bps(value: f32) -> u16 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(0.0, 1.0);
    (f64::from(clamped) * 10_000.0).round().clamp(0.0, 10_000.0) as u16
}

fn signed_unit_f32_to_bps(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(-1.0, 1.0);
    (f64::from(clamped) * 10_000.0)
        .round()
        .clamp(-10_000.0, 10_000.0) as i32
}
