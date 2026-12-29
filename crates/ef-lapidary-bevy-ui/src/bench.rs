//! Lapidary Bench 3D state bridge connecting `bevy-gemcut-core` optical
//! raytracing, `bevy-wesl-gemstone` shader descriptors/permutations, and
//! `ef-lapidary-extraction::bench` forged-card minting.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::resource::Resource;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy_gemcut_core::{
    CarvingFinish, IntaglioMode, PresetCut, RaytraceConfig, ReliefArchetype, build_gem_mesh,
};
use bevy_wesl_gemstone::{
    GemstoneMaterialDescriptor, GemstoneOpticalPreset, GemstonePermutation, IntaglioShaderMode,
};
use ef_lapidary_extraction::{
    AscendancyGrade, BenchCutSource, BenchMintError, BenchMintReceipt, BenchMintRequest,
    IntaglioRequest, IntaglioTier, LearnedDesignId, MasterIntaglioSchematicId, MineralGrade,
    MineralSpecies, PlayerVault, compute_ascendancy_score, evaluate_cut_optics,
    mint_forged_card_from_gemcut,
};
use serde::{Deserialize, Serialize};

/// Canonical ordered list of all twelve minerals spanning `Quartz`..=`Diamond`.
pub const ALL_MINERALS: [MineralSpecies; 12] = [
    MineralSpecies::Quartz,
    MineralSpecies::Emerald,
    MineralSpecies::Tourmaline,
    MineralSpecies::Tanzanite,
    MineralSpecies::Garnet,
    MineralSpecies::Corundum,
    MineralSpecies::Yag,
    MineralSpecies::Zircon,
    MineralSpecies::Sphene,
    MineralSpecies::CubicZirconia,
    MineralSpecies::Moissanite,
    MineralSpecies::Diamond,
];

/// Complete ordered list of all twelve built-in `bevy-gemcut-core` facet cuts.
pub const ALL_CUTS: [PresetCut; 12] = PresetCut::ALL;

/// UI preview selector for incised intaglio carving tiers.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum IntaglioTierPreview {
    /// No incised intaglio relief (`Raw`..=`Radiant`).
    #[default]
    None,
    /// Front-table incised signet emblem (`Prismatic`).
    FrontSignet,
    /// Reverse-pavilion character bust or emblem (`Flawless`).
    ReverseCharacter,
    /// Reverse-carved relief behind a magnifying convex cabochon dome (`Flawless` + schematic).
    EssexCrystalMasterwork,
}

impl IntaglioTierPreview {
    /// All four intaglio preview tiers in ascending rank order.
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::FrontSignet,
        Self::ReverseCharacter,
        Self::EssexCrystalMasterwork,
    ];

    /// Maps a domain [`IntaglioTier`] to its UI preview variant.
    #[must_use]
    pub const fn from_tier(tier: IntaglioTier) -> Self {
        match tier {
            IntaglioTier::None => Self::None,
            IntaglioTier::FrontSignetIntaglio => Self::FrontSignet,
            IntaglioTier::ReverseCharacterIntaglio => Self::ReverseCharacter,
            IntaglioTier::EssexCrystalMasterwork => Self::EssexCrystalMasterwork,
        }
    }

    /// Maps this preview variant to the domain [`IntaglioTier`].
    #[must_use]
    pub const fn to_tier(self) -> IntaglioTier {
        match self {
            Self::None => IntaglioTier::None,
            Self::FrontSignet => IntaglioTier::FrontSignetIntaglio,
            Self::ReverseCharacter => IntaglioTier::ReverseCharacterIntaglio,
            Self::EssexCrystalMasterwork => IntaglioTier::EssexCrystalMasterwork,
        }
    }

    /// Concise ASCII badge label rendered on the bench inspector card.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::None => "STANDARD FACETED",
            Self::FrontSignet => "FRONT SIGNET INTAGLIO",
            Self::ReverseCharacter => "REVERSE CHARACTER INTAGLIO",
            Self::EssexCrystalMasterwork => "ESSEX CRYSTAL MASTERWORK",
        }
    }

    /// Short plain-ASCII description explaining carving optics and unlock gating.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::None => "Clean faceted table without incised relief.",
            Self::FrontSignet => "Front-table incised signet relief unlocked at Prismatic.",
            Self::ReverseCharacter => {
                "Reverse-pavilion silhouette viewed through the table at Flawless."
            }
            Self::EssexCrystalMasterwork => {
                "Cabochon dome magnifying a reverse relief; requires Master Intaglio Schematic."
            }
        }
    }

    /// Maps to the matching `bevy-gemcut-core` relief ray-march mode, if carved.
    #[must_use]
    pub const fn to_gemcut_mode(self) -> Option<IntaglioMode> {
        match self {
            Self::None => None,
            Self::FrontSignet => Some(IntaglioMode::FrontTableIntaglio),
            Self::ReverseCharacter => Some(IntaglioMode::ReversePavilionIntaglio),
            Self::EssexCrystalMasterwork => Some(IntaglioMode::EssexDomeReverseIntaglio),
        }
    }

    /// Maps to the matching `bevy-wesl-gemstone` shader feature flag mode.
    #[must_use]
    pub const fn to_shader_mode(self) -> IntaglioShaderMode {
        match self {
            Self::None => IntaglioShaderMode::None,
            Self::FrontSignet => IntaglioShaderMode::Front,
            Self::ReverseCharacter => IntaglioShaderMode::Reverse,
            Self::EssexCrystalMasterwork => IntaglioShaderMode::EssexCrystal,
        }
    }

    /// Maps to the canonical desktop HDR `bevy-wesl-gemstone` permutation.
    #[must_use]
    pub const fn to_wesl_permutation(self) -> GemstonePermutation {
        match self {
            Self::None => GemstonePermutation::DesktopHdr,
            Self::FrontSignet => GemstonePermutation::IntaglioFront,
            Self::ReverseCharacter => GemstonePermutation::ReverseIntaglioHdr,
            Self::EssexCrystalMasterwork => GemstonePermutation::EssexCrystalFull,
        }
    }

    /// Returns `true` when unlocking this preview requires a permanent master schematic.
    #[must_use]
    pub const fn requires_master_schematic(self) -> bool {
        matches!(self, Self::EssexCrystalMasterwork)
    }

    /// Returns `true` when the relief is carved onto the rear pavilion face.
    #[must_use]
    pub const fn is_reverse_carved(self) -> bool {
        matches!(self, Self::ReverseCharacter | Self::EssexCrystalMasterwork)
    }
}

/// Maps any of the 12 [`MineralSpecies`] values to its closest built-in
/// `bevy-wesl-gemstone` optical preset descriptor.
#[must_use]
pub const fn mineral_to_wesl_preset(species: MineralSpecies) -> GemstoneOpticalPreset {
    match species {
        MineralSpecies::Diamond => GemstoneOpticalPreset::Diamond,
        MineralSpecies::Corundum => GemstoneOpticalPreset::Sapphire,
        MineralSpecies::Emerald => GemstoneOpticalPreset::Emerald,
        MineralSpecies::Quartz => GemstoneOpticalPreset::Quartz,
        MineralSpecies::Zircon => GemstoneOpticalPreset::Zircon,
        MineralSpecies::Tanzanite => GemstoneOpticalPreset::Tanzanite,
        MineralSpecies::Moissanite => GemstoneOpticalPreset::Moissanite,
        // Nearest physical optical analogs among the 8 bundled WESL presets.
        MineralSpecies::Garnet => GemstoneOpticalPreset::Ruby,
        MineralSpecies::Sphene => GemstoneOpticalPreset::Zircon,
        MineralSpecies::Yag => GemstoneOpticalPreset::Zircon,
        MineralSpecies::CubicZirconia => GemstoneOpticalPreset::Diamond,
        MineralSpecies::Tourmaline => GemstoneOpticalPreset::Emerald,
    }
}

/// Live optical and ascendancy readout emitted by the Lapidary Bench preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchOpticsReadout {
    /// Selected mineral species.
    pub species: MineralSpecies,
    /// Selected facet cut preset.
    pub cut: PresetCut,
    /// Unit-interval ISO brightness from `bevy-gemcut-core`.
    pub iso_unit: f64,
    /// Unit-interval COS brightness from `bevy-gemcut-core`.
    pub cos_unit: f64,
    /// Unit-interval dispersion fire from `bevy-gemcut-core`.
    pub fire_unit: f64,
    /// Unit-interval scintillation from `bevy-gemcut-core`.
    pub scintillation_unit: f64,
    /// Unit-interval windowing loss from `bevy-gemcut-core`.
    pub windowing_unit: f64,
    /// Fixed-point ISO brightness (`0..=10_000`).
    pub iso_bps: u16,
    /// Fixed-point COS brightness (`0..=10_000`).
    pub cos_bps: u16,
    /// Fixed-point dispersion fire (`0..=10_000`).
    pub fire_bps: u16,
    /// Fixed-point scintillation (`0..=10_000`).
    pub scintillation_bps: u16,
    /// Fixed-point windowing penalty (`0..=10_000`).
    pub windowing_penalty_bps: u16,
    /// Final fixed-point optical ascendancy score (`0..=10_000`).
    pub score_bps: u16,
    /// Derived ascendancy grade band.
    pub grade: AscendancyGrade,
    /// Derived WESL shader shimmer tier (`0..=5`).
    pub shimmer_tier: u8,
    /// Derived domain intaglio tier for the previewed grade and schematic availability.
    pub intaglio_tier: IntaglioTier,
    /// Matching UI intaglio preview tier badge.
    pub intaglio_preview: IntaglioTierPreview,
    /// Total spectral rays traced during preview evaluation.
    pub rays_traced: usize,
    /// Facet polygon count of the built half-space gem mesh.
    pub facet_count: usize,
    /// Enclosed gem volume in cubic millimeters.
    pub mesh_volume_mm3: f64,
    /// Selected WESL shader permutation matching the active intaglio mode.
    pub wesl_permutation: GemstonePermutation,
    /// Selected WESL intaglio shader mode.
    pub shader_mode: IntaglioShaderMode,
}

/// Headless-safe ECS resource backing the Lapidary Bench 3D UI and minting bridge.
#[derive(Resource, Debug, Clone)]
pub struct LapidaryBenchState {
    /// Currently selected mineral species (`Quartz`..=`Diamond`).
    pub selected_mineral: MineralSpecies,
    /// Currently selected facet cut (one of all 12 `PresetCut` variants).
    pub selected_cut: PresetCut,
    /// Currently previewed intaglio carving tier.
    pub selected_intaglio_preview: IntaglioTierPreview,
    /// Recessed carving surface finish when intaglio carving is enabled.
    pub selected_finish: CarvingFinish,
    /// Procedural relief archetype used during bench intaglio evaluation.
    pub selected_archetype: ReliefArchetype,
    /// Selected permanently learned lapidary design ID for minting.
    pub selected_design_id: Option<LearnedDesignId>,
    /// Selected mineral lot ID (must be in `secured_stash` to mint).
    pub selected_lot_id: Option<u64>,
    /// Selected permanently learned Master Intaglio Schematic ID, if any.
    pub selected_schematic_id: Option<MasterIntaglioSchematicId>,
    /// Base card identifier stamped onto the next minted variant card.
    pub target_base_card_id: String,
    /// Monotonically incremented card instance ID allocated on mint.
    pub next_forged_instance_id: u64,
    /// Material grade used for read-only preview scoring when no lot is selected.
    pub preview_material_grade: MineralGrade,
    /// Carat weight in centi-carats used for read-only preview scoring.
    pub preview_carat_centi: u32,
    /// Spectral raytracer configuration shared by live preview and minting.
    pub raytrace_config: RaytraceConfig,
    /// Most recently computed live `bevy-gemcut-core` optical readout.
    pub live_readout: Option<BenchOpticsReadout>,
    /// Packed `bevy-wesl-gemstone` material descriptor synchronized with selection.
    pub material_descriptor: GemstoneMaterialDescriptor,
    /// Receipt from the most recent successful bench mint.
    pub last_receipt: Option<BenchMintReceipt>,
    /// Typed error from the most recent failed-closed mint attempt.
    pub last_error: Option<BenchMintError>,
    /// User-facing plain-ASCII error banner corresponding to `last_error`.
    pub last_error_banner: Option<String>,
    /// Whether the preview mesh needs rebuilding in `Assets<Mesh>`.
    pub mesh_dirty: bool,
}

impl Default for LapidaryBenchState {
    fn default() -> Self {
        let selected_mineral = MineralSpecies::Quartz;
        let selected_cut = PresetCut::RoundBrilliant;
        let selected_intaglio_preview = IntaglioTierPreview::None;
        let material_descriptor = GemstoneMaterialDescriptor::from_preset(
            mineral_to_wesl_preset(selected_mineral),
            selected_intaglio_preview.to_wesl_permutation(),
        );
        Self {
            selected_mineral,
            selected_cut,
            selected_intaglio_preview,
            selected_finish: CarvingFinish::FrostedMatte,
            selected_archetype: ReliefArchetype::StarbornCrest,
            selected_design_id: None,
            selected_lot_id: None,
            selected_schematic_id: None,
            target_base_card_id: "card:lapidary:variant".to_owned(),
            next_forged_instance_id: 10_000,
            preview_material_grade: MineralGrade::Fine,
            preview_carat_centi: 250,
            raytrace_config: default_preview_raytrace_config(),
            live_readout: None,
            material_descriptor,
            last_receipt: None,
            last_error: None,
            last_error_banner: None,
            mesh_dirty: true,
        }
    }
}

/// Responsive deterministic raytracer config for interactive bench previews and tests.
#[must_use]
pub fn default_preview_raytrace_config() -> RaytraceConfig {
    RaytraceConfig {
        grid_res: 14,
        max_bounces: 12,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    }
}

impl LapidaryBenchState {
    /// Updates the selected mineral species and refreshes the WESL material descriptor.
    pub fn select_mineral(&mut self, species: MineralSpecies) {
        self.selected_mineral = species;
        self.sync_material_descriptor();
        self.mesh_dirty = true;
    }

    /// Updates the selected facet cut preset and marks the preview mesh dirty.
    pub fn select_cut(&mut self, cut: PresetCut) {
        self.selected_cut = cut;
        self.mesh_dirty = true;
    }

    /// Updates the selected intaglio tier preview and refreshes the WESL descriptor.
    pub fn select_intaglio_preview(&mut self, preview: IntaglioTierPreview) {
        self.selected_intaglio_preview = preview;
        self.sync_material_descriptor();
    }

    /// Rebuilds `material_descriptor` from the current mineral and intaglio selection.
    pub fn sync_material_descriptor(&mut self) {
        self.material_descriptor = GemstoneMaterialDescriptor::from_preset(
            mineral_to_wesl_preset(self.selected_mineral),
            self.selected_intaglio_preview.to_wesl_permutation(),
        );
    }

    /// Clears the last bench error banner.
    pub fn clear_error(&mut self) {
        self.last_error = None;
        self.last_error_banner = None;
    }

    /// Recomputes `live_readout` using real `bevy-gemcut-core` optics via
    /// `ef_lapidary_extraction::evaluate_cut_optics`.
    pub fn refresh_live_readout(
        &mut self,
        has_master_schematic: bool,
    ) -> Result<BenchOpticsReadout, BenchMintError> {
        let preview = evaluate_cut_optics(
            &BenchCutSource::Preset(self.selected_cut),
            self.selected_mineral,
            Some(&self.raytrace_config),
        )?;
        let score = compute_ascendancy_score(
            self.preview_material_grade.material_tier(),
            self.preview_carat_centi,
            preview.optics_bps,
        );
        let derived_intaglio =
            IntaglioTier::from_ascendancy(score.grade, has_master_schematic, preview.optics_bps);
        let readout = BenchOpticsReadout {
            species: self.selected_mineral,
            cut: self.selected_cut,
            iso_unit: preview.raw_optics.iso_brightness,
            cos_unit: preview.raw_optics.cos_brightness,
            fire_unit: preview.raw_optics.fire,
            scintillation_unit: preview.raw_optics.scintillation,
            windowing_unit: preview.raw_optics.windowing,
            iso_bps: preview.optics_bps.iso_bps,
            cos_bps: preview.optics_bps.cos_bps,
            fire_bps: preview.optics_bps.fire_bps,
            scintillation_bps: preview.optics_bps.scintillation_bps,
            windowing_penalty_bps: preview.optics_bps.windowing_penalty_bps,
            score_bps: score.final_bps,
            grade: score.grade,
            shimmer_tier: score.bonuses.shimmer_tier,
            intaglio_tier: derived_intaglio,
            intaglio_preview: IntaglioTierPreview::from_tier(derived_intaglio),
            rays_traced: preview.rays_traced,
            facet_count: preview.facet_count,
            mesh_volume_mm3: preview.mesh_volume_mm3,
            wesl_permutation: self.selected_intaglio_preview.to_wesl_permutation(),
            shader_mode: self.selected_intaglio_preview.to_shader_mode(),
        };
        self.live_readout = Some(readout.clone());
        self.clear_error();
        Ok(readout)
    }
}

/// Executes the real `ef-lapidary-extraction::bench` mint flow against `vault`.
///
/// Fails closed (without consuming minerals or erasing designs) when the
/// mineral is unsecured, the design is unlearned, or an Essex crystal carving
/// lacks a permanently learned master schematic.
pub fn execute_bench_mint(
    vault: &mut PlayerVault,
    state: &mut LapidaryBenchState,
) -> Result<BenchMintReceipt, BenchMintError> {
    let design_id = state.selected_design_id.unwrap_or(LearnedDesignId(0));
    let secured_lot_id = state.selected_lot_id.unwrap_or(0);
    let intaglio = state
        .selected_intaglio_preview
        .to_gemcut_mode()
        .map(|mode| IntaglioRequest {
            mode,
            finish: state.selected_finish,
            archetype: state.selected_archetype,
            master_schematic_id: state.selected_schematic_id,
        });

    let request = BenchMintRequest {
        base_card_id: state.target_base_card_id.clone(),
        forged_instance_id: state.next_forged_instance_id,
        design_id,
        secured_lot_id,
        cut: BenchCutSource::Preset(state.selected_cut),
        raytrace_config: Some(state.raytrace_config.clone()),
        intaglio,
    };

    match mint_forged_card_from_gemcut(vault, &request) {
        Ok(receipt) => {
            state.next_forged_instance_id = state.next_forged_instance_id.saturating_add(1);
            state.last_receipt = Some(receipt.clone());
            state.last_error = None;
            state.last_error_banner = None;
            state.live_readout = Some(BenchOpticsReadout {
                species: receipt.card.species,
                cut: state.selected_cut,
                iso_unit: receipt.raw_optics.iso_brightness,
                cos_unit: receipt.raw_optics.cos_brightness,
                fire_unit: receipt.raw_optics.fire,
                scintillation_unit: receipt.raw_optics.scintillation,
                windowing_unit: receipt.raw_optics.windowing,
                iso_bps: receipt.optics_bps.iso_bps,
                cos_bps: receipt.optics_bps.cos_bps,
                fire_bps: receipt.optics_bps.fire_bps,
                scintillation_bps: receipt.optics_bps.scintillation_bps,
                windowing_penalty_bps: receipt.optics_bps.windowing_penalty_bps,
                score_bps: receipt.card.score.final_bps,
                grade: receipt.card.score.grade,
                shimmer_tier: receipt.card.score.bonuses.shimmer_tier,
                intaglio_tier: receipt.intaglio_tier,
                intaglio_preview: IntaglioTierPreview::from_tier(receipt.intaglio_tier),
                rays_traced: receipt.rays_traced,
                facet_count: receipt.facet_count,
                mesh_volume_mm3: receipt.mesh_volume_mm3,
                wesl_permutation: state.selected_intaglio_preview.to_wesl_permutation(),
                shader_mode: state.selected_intaglio_preview.to_shader_mode(),
            });
            Ok(receipt)
        }
        Err(err) => {
            state.last_error_banner = Some(crate::sanitize_ascii_bounded(&err.to_string()));
            state.last_error = Some(err.clone());
            Err(err)
        }
    }
}

/// Converts a `bevy-gemcut-core` half-space faceted [`PresetCut`] into a Bevy `0.20.1` [`Mesh`].
pub fn build_bevy_gem_mesh(cut: PresetCut) -> Result<Mesh, BenchMintError> {
    let design = cut.to_design()?;
    let gem = build_gem_mesh(&design)?;
    let positions: Vec<[f32; 3]> = gem
        .sharp_vertices
        .iter()
        .map(|v| {
            let x = v.x as f32;
            let y = v.y as f32;
            let z = v.z as f32;
            if x.is_finite() && y.is_finite() && z.is_finite() {
                [x, y, z]
            } else {
                [0.0, 0.0, 0.0]
            }
        })
        .collect();
    let normals: Vec<[f32; 3]> = gem
        .sharp_normals
        .iter()
        .map(|n| {
            let x = n.x as f32;
            let y = n.y as f32;
            let z = n.z as f32;
            if x.is_finite() && y.is_finite() && z.is_finite() {
                [x, y, z]
            } else {
                [0.0, 1.0, 0.0]
            }
        })
        .collect();

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(Indices::U32(gem.indices));
    Ok(mesh)
}
