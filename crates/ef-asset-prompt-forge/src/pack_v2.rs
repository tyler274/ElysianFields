#![forbid(unsafe_code)]
//! Clean-room Asset Prompt Pack V2 covering four high-craft production categories:
//!
//! 1. **AnyHair Groom Card & Atlas Prompts** (8 distinct hairstyle silhouettes)
//! 2. **Peak Intaglio & Essex Crystal Relief Prompts** (6 arcane/character bust
//!    motifs + 6 signet crest reliefs)
//! 3. **Kinetic Menu UI Plate Prompts** (`PunkCutout`, `PainterlySerif`, and
//!    `StickerOrbit` archetypes, 3 plates each)
//! 4. **Adaptive Stereo Audio & SFX Mood Briefs** (Lapidary Bench foley, Ante
//!    wager gavel/seal tension, Decklist Visibility reveal sting, kinetic menu
//!    swooshes/slashes, and 3-tier combat intensity stems)
//!
//! Every entry is pure ASCII, trademark-free, spoiler-safe, offline-deterministic,
//! and verified by [`validate_prompt_pack_v2`].

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::generator::{COMMERCIAL_NARRATOR_FALLBACK_UUID, lint_text_clean_room, sha256_hex};
use crate::lifecycle::AssetOriginState;
use crate::style_fusion::{PillarContribution, StyleFusionEngine, StyleFusionError, StyleWeights};

/// Canonical identifier for Asset Prompt Pack V2.
pub const PACK_V2_ID: &str = "asset-prompt-pack-v2";

/// Schema version stamped into every emitted [`PromptPackV2`].
pub const PACK_V2_SCHEMA_VERSION: u32 = 2;

/// Expected AnyHair groom card and atlas prompt count.
pub const PACK_V2_HAIR_COUNT: usize = 8;

/// Expected Peak Intaglio and Essex Crystal arcane/character bust motif count.
pub const PACK_V2_INTAGLIO_BUST_COUNT: usize = 6;

/// Expected Peak Intaglio and Essex Crystal signet crest relief count.
pub const PACK_V2_INTAGLIO_CREST_COUNT: usize = 6;

/// Expected combined Intaglio relief prompt count (`6 + 6 = 12`).
pub const PACK_V2_INTAGLIO_COUNT: usize =
    PACK_V2_INTAGLIO_BUST_COUNT + PACK_V2_INTAGLIO_CREST_COUNT;

/// Expected Kinetic Menu UI plate prompt count (`3` themes x `3` Z-layers).
pub const PACK_V2_UI_PLATE_COUNT: usize = 9;

/// Expected Adaptive Stereo Audio & SFX mood brief count (`4` SFX/foley + `3` stems).
pub const PACK_V2_AUDIO_BRIEF_COUNT: usize = 7;

/// Expected total entry count across all four categories (`8 + 12 + 9 + 7 = 36`).
pub const PACK_V2_TOTAL_COUNT: usize = PACK_V2_HAIR_COUNT
    + PACK_V2_INTAGLIO_COUNT
    + PACK_V2_UI_PLATE_COUNT
    + PACK_V2_AUDIO_BRIEF_COUNT;

/// Additional V2 clean-room single-word tokens rejected by [`validate_prompt_pack_v2`]
/// on ASCII word boundaries (supplementing `generator::lint_text_clean_room`).
const EXTRA_BLOCKED_SINGLE_TERMS: &[&str] = &[
    "atlus",
    "metaphor",
    "refantazio",
    "arknights",
    "endfield",
    "hypergryph",
    "sandfall",
    "kuro",
];

/// Additional V2 clean-room multi-word phrases rejected by [`validate_prompt_pack_v2`]
/// (ASCII case-insensitive substring check).
const EXTRA_BLOCKED_PHRASES: &[&str] = &[
    "clair obscur",
    "expedition 33",
    "persona 5",
    "persona 4",
    "persona 3",
    concat!("co-authored", "-by:"),
    concat!("generated ", "by "),
];

/// Production category inside [`PromptPackV2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptV2Category {
    AnyHairGroomAtlas,
    IntaglioCrystalRelief,
    KineticMenuUiPlate,
    AdaptiveAudioSfx,
}

impl PromptV2Category {
    /// Canonical ordered list of all four Pack V2 categories.
    pub const ALL: [Self; 4] = [
        Self::AnyHairGroomAtlas,
        Self::IntaglioCrystalRelief,
        Self::KineticMenuUiPlate,
        Self::AdaptiveAudioSfx,
    ];

    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AnyHairGroomAtlas => "any_hair_groom_atlas",
            Self::IntaglioCrystalRelief => "intaglio_crystal_relief",
            Self::KineticMenuUiPlate => "kinetic_menu_ui_plate",
            Self::AdaptiveAudioSfx => "adaptive_audio_sfx",
        }
    }
}

impl fmt::Display for PromptV2Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Expected per-category counts for [`PromptPackV2`].
pub const PACK_V2_EXPECTED_COUNTS: [(PromptV2Category, usize); 4] = [
    (PromptV2Category::AnyHairGroomAtlas, PACK_V2_HAIR_COUNT),
    (
        PromptV2Category::IntaglioCrystalRelief,
        PACK_V2_INTAGLIO_COUNT,
    ),
    (PromptV2Category::KineticMenuUiPlate, PACK_V2_UI_PLATE_COUNT),
    (
        PromptV2Category::AdaptiveAudioSfx,
        PACK_V2_AUDIO_BRIEF_COUNT,
    ),
];

/// Sub-category distinguishing arcane/character busts from signet crests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioMotifKind {
    ArcaneCharacterBust,
    SignetCrestRelief,
}

impl IntaglioMotifKind {
    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ArcaneCharacterBust => "arcane_character_bust",
            Self::SignetCrestRelief => "signet_crest_relief",
        }
    }
}

impl fmt::Display for IntaglioMotifKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Clean-room kinetic menu visual archetype matching `bevy-kinetic-ui` presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticThemeArchetype {
    PunkCutout,
    PainterlySerif,
    StickerOrbit,
}

impl KineticThemeArchetype {
    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PunkCutout => "punk_cutout",
            Self::PainterlySerif => "painterly_serif",
            Self::StickerOrbit => "sticker_orbit",
        }
    }
}

impl fmt::Display for KineticThemeArchetype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Audio/SFX brief classification covering foley, UI stings, and adaptive stems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBriefKind {
    LapidaryFoley,
    AnteTension,
    DecklistRevealSting,
    KineticMenuSfx,
    CombatStemTier1,
    CombatStemTier2,
    CombatStemTier3,
}

impl AudioBriefKind {
    /// Stable machine-readable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LapidaryFoley => "lapidary_foley",
            Self::AnteTension => "ante_tension",
            Self::DecklistRevealSting => "decklist_reveal_sting",
            Self::KineticMenuSfx => "kinetic_menu_sfx",
            Self::CombatStemTier1 => "combat_stem_tier_1",
            Self::CombatStemTier2 => "combat_stem_tier_2",
            Self::CombatStemTier3 => "combat_stem_tier_3",
        }
    }
}

impl fmt::Display for AudioBriefKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// AnyHair groom card and multi-plane strand atlas generation prompt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairGroomAtlasPrompt {
    pub id: String,
    pub title: String,
    pub silhouette: String,
    pub atlas_resolution_px: [u32; 2],
    pub multi_plane_columns: u8,
    pub master_guide_count: u16,
    pub flow_map_direction: String,
    pub strand_clump_density: String,
    pub angel_ring_specular_breakup: String,
    pub support_zones: Vec<String>,
    pub style_pillars: Vec<PillarContribution>,
    pub positive_prompt: String,
    pub negative_prompt: String,
    pub license_tag: String,
    pub origin_state: AssetOriginState,
    pub commercial_swap_ready: bool,
}

/// Peak Intaglio and Essex Crystal reverse-carved relief prompt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntaglioReliefPrompt {
    pub id: String,
    pub title: String,
    pub motif_kind: IntaglioMotifKind,
    pub carving_mode: String,
    pub recommended_mineral: String,
    pub recommended_cut: String,
    pub max_depth_mm: f32,
    pub heightfield_resolution: [u32; 2],
    pub depth_strata_spec: String,
    pub finish_contrast_spec: String,
    pub dispersion_rim_lighting: String,
    pub backing_spec: String,
    pub style_pillars: Vec<PillarContribution>,
    pub positive_prompt: String,
    pub negative_prompt: String,
    pub license_tag: String,
    pub origin_state: AssetOriginState,
}

/// Kinetic menu UI plate prompt aligned to `PunkCutout`, `PainterlySerif`, or `StickerOrbit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KineticMenuUiPlatePrompt {
    pub id: String,
    pub title: String,
    pub theme: KineticThemeArchetype,
    pub z_layer: u8,
    pub plate_role: String,
    pub resolution_px: [u32; 2],
    pub alpha_cutout: bool,
    pub angle_deg: f32,
    pub visual_elements: Vec<String>,
    pub palette_anchors: Vec<String>,
    pub style_pillars: Vec<PillarContribution>,
    pub positive_prompt: String,
    pub negative_prompt: String,
    pub license_tag: String,
    pub origin_state: AssetOriginState,
}

/// Adaptive stereo audio, foley, sting, or combat stem mood brief.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveAudioSfxBrief {
    pub id: String,
    pub title: String,
    pub kind: AudioBriefKind,
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub bpm: Option<u16>,
    pub target_lufs: f32,
    pub duration_sec: f32,
    pub looping: bool,
    pub stereo_imaging: String,
    pub instrumentation_and_foley: Vec<String>,
    pub dynamic_transition_cue: String,
    pub commercial_narrator_fallback_uuid: String,
    pub non_commercial_clone_allowed: bool,
    pub mood_prompt: String,
    pub negative_prompt: String,
    pub license_tag: String,
    pub origin_state: AssetOriginState,
}

/// Complete deterministic Asset Prompt Pack V2 manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromptPackV2 {
    pub schema_version: u32,
    pub pack_id: String,
    pub commercial_narrator_fallback_uuid: String,
    pub hair_groom_prompts: Vec<HairGroomAtlasPrompt>,
    pub intaglio_relief_prompts: Vec<IntaglioReliefPrompt>,
    pub kinetic_ui_plate_prompts: Vec<KineticMenuUiPlatePrompt>,
    pub audio_sfx_briefs: Vec<AdaptiveAudioSfxBrief>,
    pub fnv1a_64_digest: String,
    pub sha256_digest: String,
}

/// Single validation failure reported by [`validate_prompt_pack_v2`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackV2ValidationViolation {
    pub category: String,
    pub item_id: String,
    pub field: String,
    pub reason: String,
}

/// Category count summary returned inside [`PackV2ValidationReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackV2Counts {
    pub any_hair_groom_atlas: usize,
    pub intaglio_bust_motifs: usize,
    pub intaglio_signet_crests: usize,
    pub kinetic_menu_ui_plates: usize,
    pub adaptive_audio_sfx: usize,
    pub total: usize,
}

/// Outcome of running [`validate_prompt_pack_v2`] against a [`PromptPackV2`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackV2ValidationReport {
    pub passed: bool,
    pub total_items: usize,
    pub counts: PackV2Counts,
    pub violations: Vec<PackV2ValidationViolation>,
}

/// Errors returned by Pack V2 construction or export helpers.
#[derive(Debug, Error)]
pub enum PackV2Error {
    #[error("style fusion failed: {0}")]
    StyleFusion(#[from] StyleFusionError),
    #[error("prompt pack v2 validation failed with {count} violation(s): {summary}")]
    ValidationFailed { count: usize, summary: String },
    #[error("JSON serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Canonical 64-bit FNV-1a hex digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64_hex;

/// Computes canonical `(fnv1a_64_hex, sha256_hex)` digests over a [`PromptPackV2`]
/// with digest fields cleared for determinism.
pub fn compute_prompt_pack_v2_digests(
    pack: &PromptPackV2,
) -> Result<(String, String), PackV2Error> {
    let mut canonical = pack.clone();
    canonical.fnv1a_64_digest.clear();
    canonical.sha256_digest.clear();
    let bytes = serde_json::to_vec(&canonical)?;
    Ok((fnv1a_64_hex(&bytes), sha256_hex(&bytes)))
}

/// Builds, validates, and digests the complete clean-room Asset Prompt Pack V2.
pub fn build_prompt_pack_v2() -> Result<PromptPackV2, PackV2Error> {
    let engine = StyleFusionEngine::default();
    let hair_groom_prompts = build_hair_groom_prompts(&engine)?;
    let intaglio_relief_prompts = build_intaglio_relief_prompts(&engine)?;
    let kinetic_ui_plate_prompts = build_kinetic_ui_plate_prompts(&engine)?;
    let audio_sfx_briefs = build_audio_sfx_briefs();

    let mut pack = PromptPackV2 {
        schema_version: PACK_V2_SCHEMA_VERSION,
        pack_id: PACK_V2_ID.to_owned(),
        commercial_narrator_fallback_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
        hair_groom_prompts,
        intaglio_relief_prompts,
        kinetic_ui_plate_prompts,
        audio_sfx_briefs,
        fnv1a_64_digest: String::new(),
        sha256_digest: String::new(),
    };

    let (fnv1a, sha256) = compute_prompt_pack_v2_digests(&pack)?;
    pack.fnv1a_64_digest = fnv1a;
    pack.sha256_digest = sha256;

    let report = validate_prompt_pack_v2(&pack);
    if !report.passed {
        let summary = report
            .violations
            .iter()
            .take(5)
            .map(|v| format!("{}:{}[{}] {}", v.category, v.item_id, v.field, v.reason))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PackV2Error::ValidationFailed {
            count: report.violations.len(),
            summary,
        });
    }

    Ok(pack)
}

/// Serializes a [`PromptPackV2`] to deterministic pretty-printed JSON.
pub fn render_prompt_pack_v2_json(pack: &PromptPackV2) -> Result<String, PackV2Error> {
    Ok(serde_json::to_string_pretty(pack)?)
}

/// Renders a concise, pure-ASCII Markdown catalog summary for [`PromptPackV2`].
#[must_use]
pub fn render_prompt_pack_v2_markdown(pack: &PromptPackV2) -> String {
    let mut out = String::new();
    let bust_count = pack
        .intaglio_relief_prompts
        .iter()
        .filter(|item| item.motif_kind == IntaglioMotifKind::ArcaneCharacterBust)
        .count();
    let crest_count = pack
        .intaglio_relief_prompts
        .iter()
        .filter(|item| item.motif_kind == IntaglioMotifKind::SignetCrestRelief)
        .count();
    let total = pack.hair_groom_prompts.len()
        + pack.intaglio_relief_prompts.len()
        + pack.kinetic_ui_plate_prompts.len()
        + pack.audio_sfx_briefs.len();

    let _ = writeln!(out, "# Asset Prompt Pack V2");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Clean-room replacement prompt catalog emitted by `ef-asset-prompt-forge` (`src/pack_v2.rs`)."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## Pack Metadata");
    let _ = writeln!(out);
    let _ = writeln!(out, "- **Pack ID**: `{}`", pack.pack_id);
    let _ = writeln!(out, "- **Schema Version**: `{}`", pack.schema_version);
    let _ = writeln!(out, "- **Total Entries**: `{total}`");
    let _ = writeln!(
        out,
        "- **FNV-1a 64-bit Digest**: `{}`",
        pack.fnv1a_64_digest
    );
    let _ = writeln!(out, "- **SHA-256 Digest**: `{}`", pack.sha256_digest);
    let _ = writeln!(
        out,
        "- **Commercial Narrator Fallback UUID**: `{}`",
        pack.commercial_narrator_fallback_uuid
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## Category Summary");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Category | Count |");
    let _ = writeln!(out, "| --- | ---: |");
    let _ = writeln!(
        out,
        "| AnyHair Groom Card & Atlas | {} |",
        pack.hair_groom_prompts.len()
    );
    let _ = writeln!(
        out,
        "| Peak Intaglio & Essex Crystal Relief ({bust_count} busts + {crest_count} crests) | {} |",
        pack.intaglio_relief_prompts.len()
    );
    let _ = writeln!(
        out,
        "| Kinetic Menu UI Plates | {} |",
        pack.kinetic_ui_plate_prompts.len()
    );
    let _ = writeln!(
        out,
        "| Adaptive Stereo Audio & SFX Mood Briefs | {} |",
        pack.audio_sfx_briefs.len()
    );
    let _ = writeln!(out, "| **Total** | **{total}** |");
    let _ = writeln!(out);

    let _ = writeln!(out, "## 1. AnyHair Groom Card & Atlas Prompts");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| ID | Silhouette | Atlas | Planes | Guides | Support Zones |"
    );
    let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | --- |");
    for item in &pack.hair_groom_prompts {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}x{}` | {} | {} | {} |",
            item.id,
            item.silhouette,
            item.atlas_resolution_px[0],
            item.atlas_resolution_px[1],
            item.multi_plane_columns,
            item.master_guide_count,
            item.support_zones.join(", ")
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## 2. Peak Intaglio & Essex Crystal Relief Prompts");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| ID | Motif Kind | Mode | Mineral | Cut | Depth (mm) |"
    );
    let _ = writeln!(out, "| --- | --- | --- | --- | --- | ---: |");
    for item in &pack.intaglio_relief_prompts {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {} | {} | {:.2} |",
            item.id,
            item.motif_kind,
            item.carving_mode,
            item.recommended_mineral,
            item.recommended_cut,
            item.max_depth_mm
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## 3. Kinetic Menu UI Plate Prompts");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| ID | Theme | Z | Role | Resolution | Angle (deg) | Alpha |"
    );
    let _ = writeln!(out, "| --- | --- | ---: | --- | --- | ---: | --- |");
    for item in &pack.kinetic_ui_plate_prompts {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} | `{}` | `{}x{}` | {:.1} | `{}` |",
            item.id,
            item.theme,
            item.z_layer,
            item.plate_role,
            item.resolution_px[0],
            item.resolution_px[1],
            item.angle_deg,
            item.alpha_cutout
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## 4. Adaptive Stereo Audio & SFX Mood Briefs");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| ID | Kind | Format | BPM | LUFS | Duration (s) | Loop |"
    );
    let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | ---: | --- |");
    for item in &pack.audio_sfx_briefs {
        let bpm = item.bpm.map_or_else(|| "n/a".to_owned(), |v| v.to_string());
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}Hz/{}ch` | {} | {:.1} | {:.1} | `{}` |",
            item.id,
            item.kind,
            item.sample_rate_hz,
            item.channels,
            bpm,
            item.target_lufs,
            item.duration_sec,
            item.looping
        );
    }

    out
}

/// Validates a [`PromptPackV2`] fail-closed across cleanliness, ASCII hygiene,
/// IP/spoiler walls, duplicate IDs, non-empty prompts, and domain bounds.
#[must_use]
pub fn validate_prompt_pack_v2(pack: &PromptPackV2) -> PackV2ValidationReport {
    let mut violations = Vec::new();
    let mut seen_ids = BTreeSet::new();

    check_text_field(
        &mut violations,
        "pack",
        &pack.pack_id,
        "pack_id",
        &pack.pack_id,
        true,
    );
    if pack.schema_version != PACK_V2_SCHEMA_VERSION {
        violations.push(PackV2ValidationViolation {
            category: "pack".to_owned(),
            item_id: pack.pack_id.clone(),
            field: "schema_version".to_owned(),
            reason: format!(
                "expected schema_version {PACK_V2_SCHEMA_VERSION}, got {}",
                pack.schema_version
            ),
        });
    }
    if pack.commercial_narrator_fallback_uuid != COMMERCIAL_NARRATOR_FALLBACK_UUID {
        violations.push(PackV2ValidationViolation {
            category: "pack".to_owned(),
            item_id: pack.pack_id.clone(),
            field: "commercial_narrator_fallback_uuid".to_owned(),
            reason: "must match locked commercial narrator fallback UUID".to_owned(),
        });
    }
    check_text_field(
        &mut violations,
        "pack",
        &pack.pack_id,
        "fnv1a_64_digest",
        &pack.fnv1a_64_digest,
        true,
    );
    check_text_field(
        &mut violations,
        "pack",
        &pack.pack_id,
        "sha256_digest",
        &pack.sha256_digest,
        true,
    );
    match compute_prompt_pack_v2_digests(pack) {
        Ok((expected_fnv, expected_sha)) => {
            if pack.fnv1a_64_digest != expected_fnv {
                violations.push(PackV2ValidationViolation {
                    category: "pack".to_owned(),
                    item_id: pack.pack_id.clone(),
                    field: "fnv1a_64_digest".to_owned(),
                    reason: format!(
                        "digest mismatch: expected {expected_fnv}, got {}",
                        pack.fnv1a_64_digest
                    ),
                });
            }
            if pack.sha256_digest != expected_sha {
                violations.push(PackV2ValidationViolation {
                    category: "pack".to_owned(),
                    item_id: pack.pack_id.clone(),
                    field: "sha256_digest".to_owned(),
                    reason: format!(
                        "digest mismatch: expected {expected_sha}, got {}",
                        pack.sha256_digest
                    ),
                });
            }
        }
        Err(err) => {
            violations.push(PackV2ValidationViolation {
                category: "pack".to_owned(),
                item_id: pack.pack_id.clone(),
                field: "sha256_digest".to_owned(),
                reason: format!("failed to compute canonical digests: {err}"),
            });
        }
    }

    for item in &pack.hair_groom_prompts {
        let cat = PromptV2Category::AnyHairGroomAtlas.as_str();
        check_unique_id(&mut violations, &mut seen_ids, cat, &item.id);
        check_text_field(&mut violations, cat, &item.id, "id", &item.id, true);
        check_text_field(&mut violations, cat, &item.id, "title", &item.title, true);
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "silhouette",
            &item.silhouette,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "flow_map_direction",
            &item.flow_map_direction,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "strand_clump_density",
            &item.strand_clump_density,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "angel_ring_specular_breakup",
            &item.angel_ring_specular_breakup,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "positive_prompt",
            &item.positive_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "negative_prompt",
            &item.negative_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "license_tag",
            &item.license_tag,
            true,
        );
        for (idx, zone) in item.support_zones.iter().enumerate() {
            let field = format!("support_zones[{idx}]");
            check_text_field(&mut violations, cat, &item.id, &field, zone, true);
        }
        if item.support_zones.is_empty() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "support_zones",
                "must not be empty",
            );
        }
        if item.atlas_resolution_px[0] == 0 || item.atlas_resolution_px[1] == 0 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "atlas_resolution_px",
                "atlas dimensions must be positive",
            );
        }
        if !(1..=8).contains(&item.multi_plane_columns) {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "multi_plane_columns",
                "multi-plane columns must be in 1..=8",
            );
        }
        if !(580..=605).contains(&item.master_guide_count) {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "master_guide_count",
                "master guide count must be in 580..=605",
            );
        }
    }

    let mut bust_count = 0usize;
    let mut crest_count = 0usize;
    for item in &pack.intaglio_relief_prompts {
        match item.motif_kind {
            IntaglioMotifKind::ArcaneCharacterBust => bust_count += 1,
            IntaglioMotifKind::SignetCrestRelief => crest_count += 1,
        }
        let cat = PromptV2Category::IntaglioCrystalRelief.as_str();
        check_unique_id(&mut violations, &mut seen_ids, cat, &item.id);
        check_text_field(&mut violations, cat, &item.id, "id", &item.id, true);
        check_text_field(&mut violations, cat, &item.id, "title", &item.title, true);
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "carving_mode",
            &item.carving_mode,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "recommended_mineral",
            &item.recommended_mineral,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "recommended_cut",
            &item.recommended_cut,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "depth_strata_spec",
            &item.depth_strata_spec,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "finish_contrast_spec",
            &item.finish_contrast_spec,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "dispersion_rim_lighting",
            &item.dispersion_rim_lighting,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "backing_spec",
            &item.backing_spec,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "positive_prompt",
            &item.positive_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "negative_prompt",
            &item.negative_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "license_tag",
            &item.license_tag,
            true,
        );
        if !item.max_depth_mm.is_finite() || item.max_depth_mm <= 0.0 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "max_depth_mm",
                "max_depth_mm must be finite and positive",
            );
        }
        if item.heightfield_resolution[0] == 0
            || item.heightfield_resolution[1] == 0
            || item.heightfield_resolution[0] > 256
            || item.heightfield_resolution[1] > 256
        {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "heightfield_resolution",
                "heightfield resolution must be within 1..=256 per axis",
            );
        }
    }

    for item in &pack.kinetic_ui_plate_prompts {
        let cat = PromptV2Category::KineticMenuUiPlate.as_str();
        check_unique_id(&mut violations, &mut seen_ids, cat, &item.id);
        check_text_field(&mut violations, cat, &item.id, "id", &item.id, true);
        check_text_field(&mut violations, cat, &item.id, "title", &item.title, true);
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "plate_role",
            &item.plate_role,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "positive_prompt",
            &item.positive_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "negative_prompt",
            &item.negative_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "license_tag",
            &item.license_tag,
            true,
        );
        if item.visual_elements.is_empty() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "visual_elements",
                "must not be empty",
            );
        }
        for (idx, elem) in item.visual_elements.iter().enumerate() {
            let field = format!("visual_elements[{idx}]");
            check_text_field(&mut violations, cat, &item.id, &field, elem, true);
        }
        if item.palette_anchors.is_empty() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "palette_anchors",
                "must not be empty",
            );
        }
        for (idx, color) in item.palette_anchors.iter().enumerate() {
            let field = format!("palette_anchors[{idx}]");
            check_text_field(&mut violations, cat, &item.id, &field, color, true);
        }
        if item.resolution_px[0] == 0 || item.resolution_px[1] == 0 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "resolution_px",
                "resolution dimensions must be positive",
            );
        }
        if !item.angle_deg.is_finite() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "angle_deg",
                "angle_deg must be finite",
            );
        }
    }

    for item in &pack.audio_sfx_briefs {
        let cat = PromptV2Category::AdaptiveAudioSfx.as_str();
        check_unique_id(&mut violations, &mut seen_ids, cat, &item.id);
        check_text_field(&mut violations, cat, &item.id, "id", &item.id, true);
        check_text_field(&mut violations, cat, &item.id, "title", &item.title, true);
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "stereo_imaging",
            &item.stereo_imaging,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "dynamic_transition_cue",
            &item.dynamic_transition_cue,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "mood_prompt",
            &item.mood_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "negative_prompt",
            &item.negative_prompt,
            true,
        );
        check_text_field(
            &mut violations,
            cat,
            &item.id,
            "license_tag",
            &item.license_tag,
            true,
        );
        if item.instrumentation_and_foley.is_empty() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "instrumentation_and_foley",
                "must not be empty",
            );
        }
        for (idx, cue) in item.instrumentation_and_foley.iter().enumerate() {
            let field = format!("instrumentation_and_foley[{idx}]");
            check_text_field(&mut violations, cat, &item.id, &field, cue, true);
        }
        if item.sample_rate_hz == 0 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "sample_rate_hz",
                "sample_rate_hz must be positive",
            );
        }
        if item.channels != 2 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "channels",
                "adaptive stereo audio briefs must specify 2 channels",
            );
        }
        if !item.duration_sec.is_finite() || item.duration_sec <= 0.0 {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "duration_sec",
                "duration_sec must be finite and positive",
            );
        }
        if !item.target_lufs.is_finite() {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "target_lufs",
                "target_lufs must be finite",
            );
        }
        if item.commercial_narrator_fallback_uuid != COMMERCIAL_NARRATOR_FALLBACK_UUID {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "commercial_narrator_fallback_uuid",
                "must match locked commercial narrator fallback UUID",
            );
        }
        if item.non_commercial_clone_allowed {
            push_violation(
                &mut violations,
                cat,
                &item.id,
                "non_commercial_clone_allowed",
                "clean-room commercial audio briefs must set non_commercial_clone_allowed=false",
            );
        }
    }

    let counts = PackV2Counts {
        any_hair_groom_atlas: pack.hair_groom_prompts.len(),
        intaglio_bust_motifs: bust_count,
        intaglio_signet_crests: crest_count,
        kinetic_menu_ui_plates: pack.kinetic_ui_plate_prompts.len(),
        adaptive_audio_sfx: pack.audio_sfx_briefs.len(),
        total: pack.hair_groom_prompts.len()
            + pack.intaglio_relief_prompts.len()
            + pack.kinetic_ui_plate_prompts.len()
            + pack.audio_sfx_briefs.len(),
    };

    PackV2ValidationReport {
        passed: violations.is_empty(),
        total_items: counts.total,
        counts,
        violations,
    }
}

fn push_violation(
    violations: &mut Vec<PackV2ValidationViolation>,
    category: &str,
    item_id: &str,
    field: &str,
    reason: &str,
) {
    violations.push(PackV2ValidationViolation {
        category: category.to_owned(),
        item_id: item_id.to_owned(),
        field: field.to_owned(),
        reason: reason.to_owned(),
    });
}

fn check_unique_id(
    violations: &mut Vec<PackV2ValidationViolation>,
    seen: &mut BTreeSet<String>,
    category: &str,
    id: &str,
) {
    if !seen.insert(id.to_owned()) {
        push_violation(violations, category, id, "id", "duplicate item id in pack");
    }
}

fn check_text_field(
    violations: &mut Vec<PackV2ValidationViolation>,
    category: &str,
    item_id: &str,
    field: &str,
    text: &str,
    required: bool,
) {
    if required && text.trim().is_empty() {
        push_violation(violations, category, item_id, field, "must not be empty");
        return;
    }

    if !text.is_ascii() {
        push_violation(
            violations,
            category,
            item_id,
            field,
            "contains non-ASCII characters",
        );
    }

    let lower = text.to_ascii_lowercase();
    if lower.contains(concat!("/", "home", "/")) {
        push_violation(
            violations,
            category,
            item_id,
            field,
            "contains absolute local home path",
        );
    }

    if contains_issue_key(text) {
        push_violation(
            violations,
            category,
            item_id,
            field,
            "contains forbidden issue-tracker key prefix",
        );
    }

    for hit in lint_text_clean_room(field, text) {
        push_violation(
            violations,
            category,
            item_id,
            field,
            &format!("clean-room blocked token '{}'", hit.matched_term),
        );
    }

    for phrase in EXTRA_BLOCKED_PHRASES {
        if lower.contains(phrase) {
            push_violation(
                violations,
                category,
                item_id,
                field,
                &format!("blocked phrase '{phrase}'"),
            );
        }
    }

    for term in EXTRA_BLOCKED_SINGLE_TERMS {
        if find_word_boundary(&lower, term) {
            push_violation(
                violations,
                category,
                item_id,
                field,
                &format!("blocked token '{term}'"),
            );
        }
    }
}

fn contains_issue_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    for (idx, window) in bytes.windows(4).enumerate() {
        if &window[..2] == b"DA" && &window[2..] == b"B-" {
            let preceded_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
            let preceded_pdab = idx >= 2 && bytes[idx - 2] == b'P' && bytes[idx - 1] == b'-';
            if preceded_ok || preceded_pdab {
                return true;
            }
        }
    }
    false
}

fn find_word_boundary(haystack_lower: &str, needle: &str) -> bool {
    let hb = haystack_lower.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    let mut start = 0usize;
    while let Some(rel) = haystack_lower[start..].find(needle) {
        let pos = start + rel;
        let before_ok = pos == 0 || !is_word_byte(hb[pos - 1]);
        let end = pos + nb.len();
        let after_ok = end == hb.len() || !is_word_byte(hb[end]);
        if before_ok && after_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn build_hair_groom_prompts(
    engine: &StyleFusionEngine,
) -> Result<Vec<HairGroomAtlasPrompt>, StyleFusionError> {
    struct HairSeed<'a> {
        id: &'a str,
        title: &'a str,
        silhouette: &'a str,
        planes: u8,
        guides: u16,
        weights: StyleWeights,
        flow_map: &'a str,
        clump_density: &'a str,
        angel_ring: &'a str,
        zones: &'a [&'a str],
        extra_pos: &'a str,
        extra_neg: &'a str,
    }

    let seeds = [
        HairSeed {
            id: "v2-hair-layered-hime",
            title: "Layered Hime Straight Cut",
            silhouette: "layered_hime",
            planes: 6,
            guides: 592,
            weights: StyleWeights::astral_opera(),
            flow_map: "strict downward -V root-to-tip tangent flow across cheek-stepped side locks and blunt eyebrow bangs with crisp horizontal parting transition at the crown",
            clump_density: "broad silk sheet clumps (18-24 strands per ribbon) splitting cleanly at cheek shelf and mid-back hem, tight 2px inter-clump alpha gaps",
            angel_ring: "clean horizontal satin angel-ring band broken into staggered dual-offset arcs along layered shelf edges and soft feather ends",
            zones: &["Head", "Temple", "Chest", "Back"],
            extra_pos: "2D multi-plane hair card atlas texture sheet, crisp root-to-tip AO gradient, tangent-space flow map green-up encoding, paired alpha coverage mask",
            extra_neg: "frizzy tangled ends, corkscrew curls, uneven noisy transparency, fused scalp seams",
        },
        HairSeed {
            id: "v2-hair-twin-drill",
            title: "Spiral Twin-Drill Tail Set",
            silhouette: "twin_drill",
            planes: 8,
            guides: 604,
            weights: StyleWeights::noir_baroque(),
            flow_map: "radial parting outward to twin collar gather ties at temple height, then continuous helical corkscrew tangent rotation descending 3.5 turns per tail",
            clump_density: "tight cylindrical helix ribbons (12-16 dense core strands) with subtle tapering wispy edge strands outlining the outer coil silhouette",
            angel_ring: "stepped diagonal specular notches wrapping along each helical ridge, crisp secondary glint offset by 18 degrees for dual-lobe silk sheen",
            zones: &["Head", "Temple", "Chest", "Back"],
            extra_pos: "paired albedo/alpha, tangent normal/flow, and strand depth/ID planes arranged across 8 clean UV columns with generous gutter padding",
            extra_neg: "flattened straight ribbons, erratic broken curl flow, muddy smeared highlights, clipped coil bottoms",
        },
        HairSeed {
            id: "v2-hair-asymmetric-bob",
            title: "Asymmetric Sharp Bob",
            silhouette: "asymmetric_bob",
            planes: 4,
            guides: 584,
            weights: StyleWeights::urban_oracle(),
            flow_map: "diagonal crown sweep pushing left fringe 25 degrees across the brow while right temple tucks straight behind the ear toward a tapered nape",
            clump_density: "crisp razor-cut wedge clumps (14-20 parallel strands) with narrow tapered V-tips and minimal loose flyaways around jaw clearance",
            angel_ring: "offset diagonal specular ribbon higher on the longer swept side, interrupted by subtle micro-strand grooves and sharp darker root shadow",
            zones: &["Head", "Temple"],
            extra_pos: "production-ready 2D hair card atlas with crisp silhouette alpha cutouts and clean vertical gutter spacing for LOD0/LOD1/LOD2 ribbon slicing",
            extra_neg: "symmetric helmet silhouette, blocky flat alpha cards, heavy frizz halo, melted ear tuck",
        },
        HairSeed {
            id: "v2-hair-astral-cascade",
            title: "Flowing Astral Cascade",
            silhouette: "flowing_astral_cascade",
            planes: 8,
            guides: 600,
            weights: StyleWeights::abyssal_elegy(),
            flow_map: "gentle S-curve wave tangent field descending from an off-center crown whorl past shoulder blades into fanned low-gravity drifting tips",
            clump_density: "tiered wide outer veil clumps layered over finer translucent inner wisps (10-28 strands graded by depth plane) for rich backlit depth",
            angel_ring: "softly undulating double-band angel-ring sheen shifting phase across adjacent depth planes so rim light catches staggered ribbon crests",
            zones: &["Head", "Temple", "Chest", "Back"],
            extra_pos: "hair card atlas baked with distinct root-to-tip ramp, per-strand random ID green channel, and front-to-back plane depth blue channel",
            extra_neg: "rigid straight broom bristles, uniform plastic sheen band, clipped bottom margin, murky low-contrast strand gaps",
        },
        HairSeed {
            id: "v2-hair-braided-updo",
            title: "Sculpted Braided Updo",
            silhouette: "braided_updo",
            planes: 6,
            guides: 588,
            weights: StyleWeights::noir_baroque(),
            flow_map: "upward converging parietal flow feeding alternating +/-42 degree diagonal plait weave seams wrapping into a rear crown knot with loose temple tendrils",
            clump_density: "compressed interwoven plait bundles (16-22 packed strands per segment) paired with sparse single-wisp temple framing locks",
            angel_ring: "segmented chevron specular pulses aligning with each braid crossover fold, dimmed inside tucked weave valleys for crisp self-occlusion",
            zones: &["Head", "Temple"],
            extra_pos: "clean orthogonal hair card atlas dedicating separate columns to woven plait segments, scalp base sweeps, and delicate curl tendrils",
            extra_neg: "flat painted rope texture without strand separation, frayed chaotic halo, reversed normal flow across weave seams",
        },
        HairSeed {
            id: "v2-hair-spiky-battle-crop",
            title: "Spiky Battle Crop",
            silhouette: "spiky_battle_crop",
            planes: 5,
            guides: 580,
            weights: StyleWeights::kinetic_vanguard(),
            flow_map: "starburst radial crown whorl pushing sharp forward brow spikes and swept rear occipital fins with strong directional taper toward acute tips",
            clump_density: "high-contrast sculptural spike wedges (12-18 tightly bound tapered strands) separating into sharp triangular alpha silhouettes at distal 35%",
            angel_ring: "crisp zig-zag broken specular ticks hugging peak convex ridges with sharp matte crevices separating each sculpted lock",
            zones: &["Head", "Temple"],
            extra_pos: "stylized cel-PBR hair card atlas with bold tapered alpha points, clean flow vectors converging to each spike apex, zero overlapping gutters",
            extra_neg: "limp drooping strands, blunt square card ends, washed-out soft focus, tangled dreadlock knots",
        },
        HairSeed {
            id: "v2-hair-swept-wolf-cut",
            title: "Swept Layered Wolf-Cut",
            silhouette: "swept_wolf_cut",
            planes: 6,
            guides: 596,
            weights: StyleWeights::urban_oracle(),
            flow_map: "shaggy crown kick-out fanning backward from parted curtain bangs while lower neck layers flick outward at 18-30 degrees along shoulder contours",
            clump_density: "irregular feathered mid-width clumps (8-16 varied strands) blending dense inner root coverage with airy razor-thinned flipped outer ends",
            angel_ring: "staggered broken specular dashes distributed across uneven layer heights, avoiding continuous artificial stripe across the head volume",
            zones: &["Head", "Temple", "Back"],
            extra_pos: "clean multi-plane strand atlas balancing dense under-layers and feathered flip cards, consistent root-to-tip linear value ramp",
            extra_neg: "uniform bowl-cut hem, overly glossy wet look, noisy salt-and-pepper alpha speckles, smeared directional normals",
        },
        HairSeed {
            id: "v2-hair-ribboned-ponytail",
            title: "High Ribboned Ponytail",
            silhouette: "ribboned_ponytail",
            planes: 6,
            guides: 594,
            weights: StyleWeights::kinetic_vanguard(),
            flow_map: "strong upward radial pull converging into a high occipital collar tie group, then arcing cleanly outward before cascading downward with wind lift",
            clump_density: "taut parallel crown pull-back clumps (16 strands) expanding into airy split tail plumes (10-20 strands) with fine trailing ribbon-edge wisps",
            angel_ring: "dual angel-ring specular arcs: one tight crown ring curving toward the collar tie and one elongated sweeping highlight cascading down the tail crest",
            zones: &["Head", "Temple", "Back"],
            extra_pos: "modular 2D hair card atlas separating scalp pull-back sweeps, gathered collar wrap strands, and cascading tail plume ribbons",
            extra_neg: "sagging loose collar seam, fused cloth ribbon pixels inside hair alpha, clipped tail tips, flat ungrouped brush blobs",
        },
    ];

    let mut out = Vec::with_capacity(seeds.len());
    for seed in seeds {
        let blended = engine.blend(&seed.weights)?;
        let positive_prompt = format!(
            "Clean-room AnyHair multi-plane hair card and strand atlas for '{}' (silhouette: {}). Resolution 2048x2048 across {} UV columns ({} master guide density). Flow-map direction: {}. Strand clump density: {}. Angel-ring specular breakup: {}. {}. Style synthesis: {}. Materials: {}.",
            seed.title,
            seed.silhouette,
            seed.planes,
            seed.guides,
            seed.flow_map,
            seed.clump_density,
            seed.angel_ring,
            seed.extra_pos,
            blended.visual_clause,
            blended.material_clause
        );
        let negative_prompt = format!(
            "low-resolution blurred strands, baked scene shadows, watermark, text labels, trademarked silhouette copy, {}",
            seed.extra_neg
        );
        out.push(HairGroomAtlasPrompt {
            id: seed.id.to_owned(),
            title: seed.title.to_owned(),
            silhouette: seed.silhouette.to_owned(),
            atlas_resolution_px: [2048, 2048],
            multi_plane_columns: seed.planes,
            master_guide_count: seed.guides,
            flow_map_direction: seed.flow_map.to_owned(),
            strand_clump_density: seed.clump_density.to_owned(),
            angel_ring_specular_breakup: seed.angel_ring.to_owned(),
            support_zones: seed.zones.iter().map(|z| (*z).to_owned()).collect(),
            style_pillars: blended.ranked_pillars,
            positive_prompt,
            negative_prompt,
            license_tag: "CC0-clean-room-original".to_owned(),
            origin_state: AssetOriginState::GeneratedCandidate,
            commercial_swap_ready: true,
        });
    }
    Ok(out)
}

fn build_intaglio_relief_prompts(
    engine: &StyleFusionEngine,
) -> Result<Vec<IntaglioReliefPrompt>, StyleFusionError> {
    struct ReliefSeed<'a> {
        id: &'a str,
        title: &'a str,
        kind: IntaglioMotifKind,
        mode: &'a str,
        mineral: &'a str,
        cut: &'a str,
        depth_mm: f32,
        weights: StyleWeights,
        motif_desc: &'a str,
        strata: &'a str,
        contrast: &'a str,
        rim: &'a str,
        backing: &'a str,
    }

    let seeds = [
        // 6 original clean-room arcane/character bust motifs
        ReliefSeed {
            id: "v2-intaglio-bust-astrolabe-sage",
            title: "Astrolabe Sage Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Sapphire",
            cut: "OvalBrilliant",
            depth_mm: 3.4,
            weights: StyleWeights::astral_opera(),
            motif_desc: "original hooded astronomer bust turned in serene three-quarter profile holding a delicate miniature armillary ring beneath a magnifying crystal cabochon",
            strata: "reverse-carved 5-strata depth stack: outer armillary bezel 0.15-0.30, cloak folds 0.30-0.55, brow/cheekbone planes 0.55-0.80, nose bridge and hood recess 0.80-1.00",
            contrast: "micro-abraded frosted matte engraving across carved drapery and profile planes contrasted sharply against mirror-polished flat crystal table and pavilion crown",
            rim: "spectral royal-blue and ice-cyan refractive dispersion rim halo bending across convex dome edge TIR boundary",
            backing: "deep obsidian-indigo velvet backing absorbing stray rear light to maximize luminous ghosted silhouette relief",
        },
        ReliefSeed {
            id: "v2-intaglio-bust-clockwork-warden",
            title: "Clockwork Warden Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "reverse_pavilion_intaglio",
            mineral: "Topaz",
            cut: "EmeraldStep",
            depth_mm: 3.0,
            weights: StyleWeights::kinetic_vanguard(),
            motif_desc: "original armored sentinel bust with high filigree gorget collar, twin escapement gear epaulets, and poised visor crest incised from behind a step-cut stone",
            strata: "reverse-carved 4-strata depth stack: step-cut border 0.10-0.25, filigree collar plates 0.25-0.50, cheek guards and visor ridge 0.50-0.78, crest crown apex 0.78-1.00",
            contrast: "frosted satin matte engraving on incised steel-like collar motifs with crisp polished specular step facets framing the portrait window",
            rim: "warm amber-gold and honey-champagne refractive dispersion fire catching beveled emerald-cut corner facets",
            backing: "rich espresso-charcoal velvet backing giving warm sculptural depth under oblique museum key lighting",
        },
        ReliefSeed {
            id: "v2-intaglio-bust-sylvan-cantor",
            title: "Sylvan Cantor Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Emerald",
            cut: "CushionAntique",
            depth_mm: 3.2,
            weights: StyleWeights::noir_baroque(),
            motif_desc: "original botanical singer bust crowned with interwoven fern fronds and tiny bell blossoms drifting upward in calm side-profile silhouette",
            strata: "reverse-carved 5-strata depth stack: outer fern tips 0.12-0.28, flowing veil drapery 0.28-0.52, cheekbone and jaw arc 0.52-0.76, crown wreath and ear curl 0.76-1.00",
            contrast: "velvety frosted matte petal and face relief contrasting cleanly against glassy polished emerald crown table and crisp inner bubble-free slab",
            rim: "vivid viridian-to-chartreuse chromatic dispersion rim tracing convex dome edge reflections",
            backing: "deep forest-black velvet backing isolating delicate incised botanical stems with high tonal separation",
        },
        ReliefSeed {
            id: "v2-intaglio-bust-crimson-duelist",
            title: "Crimson Duelist Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "reverse_pavilion_intaglio",
            mineral: "Ruby",
            cut: "PearTeardrop",
            depth_mm: 3.1,
            weights: StyleWeights::noir_baroque(),
            motif_desc: "original fencer bust with swept collared cloak, pinned rose-cut brooch, and tilted tricorn brim incised inside a deep teardrop gem pavilion",
            strata: "reverse-carved 4-strata depth stack: cloak hem swirl 0.18-0.38, lapel and brooch petals 0.38-0.62, chin and jawline 0.62-0.84, brim ridge and eye socket 0.84-1.00",
            contrast: "frosted matte carved crimson planes emerging ghostlike beneath a wet mirror-polished front bezel table",
            rim: "intense scarlet-magenta and amber internal reflection rim hugging tapered pear point TIR facets",
            backing: "dark oxblood-black velvet backing amplifying bright red internal fire around the engraved figure",
        },
        ReliefSeed {
            id: "v2-intaglio-bust-void-cartographer",
            title: "Void Cartographer Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Amethyst",
            cut: "MarquiseNavette",
            depth_mm: 3.6,
            weights: StyleWeights::abyssal_elegy(),
            motif_desc: "original navigator bust framed by sweeping comet arcs, brass compass calipers, and layered drifting mantle suspended beneath an Essex crystal dome",
            strata: "reverse-carved 5-strata depth stack: outer star tracks 0.10-0.25, mantle folds 0.25-0.50, brow/cheek sculpture 0.50-0.78, caliper hinge and comet core 0.78-1.00",
            contrast: "chalky frosted matte constellation lines and bust contours set against crystal-clear polished navette crown glass",
            rim: "violet-to-cyan pleochroic refractive dispersion rim flaring along twin pointed marquise tips",
            backing: "midnight plum-black velvet backing producing deep floating three-dimensional parallax tilt illusion",
        },
        ReliefSeed {
            id: "v2-intaglio-bust-quartz-alchemist",
            title: "Quartz Alchemist Bust Intaglio",
            kind: IntaglioMotifKind::ArcaneCharacterBust,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Diamond",
            cut: "RoundBrilliant",
            depth_mm: 3.5,
            weights: StyleWeights::astral_opera(),
            motif_desc: "original scholar bust with perched round spectacles, braided scarf clasp, and hovering faceted alembic vessel carved into clear high-dispersion crystal",
            strata: "reverse-carved 5-strata depth stack: hovering alembic wisps 0.12-0.30, scarf folds 0.30-0.54, spectacles rim and cheek planes 0.54-0.80, nose bridge and brow 0.80-1.00",
            contrast: "crisp frosted matte porcelain-white intaglio relief floating inside dazzling mirror-polished water-clear pavilion table",
            rim: "rainbow prismatic dispersion sparks dancing around circular crown bezel facets under pinpoint spotlighting",
            backing: "jet-black matte velvet backing creating high-contrast silver-white reverse cameo depth",
        },
        // 6 original clean-room signet crest reliefs
        ReliefSeed {
            id: "v2-intaglio-crest-solar-scales",
            title: "Solar Scales Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "reverse_pavilion_intaglio",
            mineral: "Citrine",
            cut: "OctagonStep",
            depth_mm: 2.2,
            weights: StyleWeights::astral_opera(),
            motif_desc: "heraldic wax-seal signet crest featuring balanced twin apothecary scales suspended below a twelve-ray geometric sun disk within an octagonal border",
            strata: "reverse-carved 3-strata depth stack: outer fillet ring 0.15-0.35, sun rays and chains 0.35-0.68, scale pans and fulcrum boss 0.68-1.00",
            contrast: "uniform frosted matte incised heraldry sharply separated from mirror-polished flat citrine signet face",
            rim: "warm golden-yellow refractive edge glow reflecting symmetrically across crisp step-cut shoulders",
            backing: "charcoal-slate velvet backing grounding the heraldic balance emblem for crisp legibility at thumbnail scale",
        },
        ReliefSeed {
            id: "v2-intaglio-crest-eclipse-key",
            title: "Eclipse Key Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "reverse_pavilion_intaglio",
            mineral: "Aquamarine",
            cut: "ShieldKite",
            depth_mm: 2.4,
            weights: StyleWeights::abyssal_elegy(),
            motif_desc: "clean-room guild signet featuring an ornate vertical vault key whose bow encloses a crisp crescent-and-dot eclipse motif flanked by delicate laurel ticks",
            strata: "reverse-carved 3-strata depth stack: laurel sprigs 0.18-0.40, key bit and shaft flutes 0.40-0.72, crescent bow cavity 0.72-1.00",
            contrast: "frosted seafoam matte engraving emerging cleanly through polished icy-clear shield table glass",
            rim: "crisp glacial-cyan and silver refractive dispersion rim accenting sharp kite-cut corners",
            backing: "abyssal navy velvet backing highlighting negative-space crescent silhouette cleanly",
        },
        ReliefSeed {
            id: "v2-intaglio-crest-thorned-compass",
            title: "Thorned Compass Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Garnet",
            cut: "OvalCabochon",
            depth_mm: 2.5,
            weights: StyleWeights::noir_baroque(),
            motif_desc: "eight-point mariner compass rose encircled by stylized interlocking thorny briar loops carved inside a smooth oval cabochon seal",
            strata: "reverse-carved 4-strata depth stack: outer briar loop 0.15-0.38, secondary compass ticks 0.38-0.62, cardinal needle bevels 0.62-0.88, central pin boss 0.88-1.00",
            contrast: "frosted matte incised needles and briar thorns contrasted with glossy deep wine-red cabochon dome skin",
            rim: "ember-garnet internal reflection rim curling around the thick oval bezel skirt",
            backing: "deep soot-black velvet backing giving museum-grade heirloom ring presentation",
        },
        ReliefSeed {
            id: "v2-intaglio-crest-quill-anvil",
            title: "Quill and Anvil Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "reverse_pavilion_intaglio",
            mineral: "SmokyQuartz",
            cut: "CushionStep",
            depth_mm: 2.3,
            weights: StyleWeights::urban_oracle(),
            motif_desc: "crossed artisan feather quill over a compact geometric jeweler anvil encircled by clean bead-and-dash border milling",
            strata: "reverse-carved 3-strata depth stack: beaded rim border 0.15-0.34, feather barbs 0.34-0.68, anvil horn and face 0.68-1.00",
            contrast: "frosted pale-grey engraved strokes floating behind sleek mirror-polished translucent bronze-smoke quartz",
            rim: "subtle warm tungsten and pale straw refractive rim along rounded cushion corners",
            backing: "matte obsidian velvet backing for crisp artisan-guild contrast",
        },
        ReliefSeed {
            id: "v2-intaglio-crest-twin-lanterns",
            title: "Twin Lanterns Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Peridot",
            cut: "HexagonBrilliant",
            depth_mm: 2.4,
            weights: StyleWeights::kinetic_vanguard(),
            motif_desc: "symmetrical heraldic emblem pairing twin hanging faceted ship lanterns bridged by a taut braided arch and four-point beacon star",
            strata: "reverse-carved 4-strata depth stack: braided arch 0.16-0.36, lantern cages 0.36-0.64, flame cores 0.64-0.86, beacon star recess 0.86-1.00",
            contrast: "frosted olive-ivory matte carved flames and metalwork framed under high-polish chartreuse crystal table",
            rim: "luminous lime-gold spectral rim bouncing around six crisp hexagonal bevel walls",
            backing: "dark charcoal-olive velvet backing anchoring warm glowing central flame recesses",
        },
        ReliefSeed {
            id: "v2-intaglio-crest-starwheel-crown",
            title: "Starwheel Crown Signet Crest",
            kind: IntaglioMotifKind::SignetCrestRelief,
            mode: "essex_dome_reverse_intaglio",
            mineral: "Spinel",
            cut: "RadiantCut",
            depth_mm: 2.6,
            weights: StyleWeights::abyssal_elegy(),
            motif_desc: "sovereign geometric crown formed from five graduated diamond-shaped spires orbiting an engraved six-spoke celestial wheel",
            strata: "reverse-carved 4-strata depth stack: outer bezel arc 0.14-0.34, spoke wheel rim 0.34-0.62, crown band molding 0.62-0.86, spire tips 0.86-1.00",
            contrast: "matte satin frosted silver-tone engraving paired against high-polish clear-blue spinel viewing window",
            rim: "crisp sapphire-violet and icy white dispersion glint across clipped radiant corners",
            backing: "midnight velvet backing maximizing razor-sharp crown silhouette readability",
        },
    ];

    let mut out = Vec::with_capacity(seeds.len());
    for seed in seeds {
        let blended = engine.blend(&seed.weights)?;
        let positive_prompt = format!(
            "Clean-room museum macro product photograph of a {} gemstone carving titled '{}': {}. Depth strata: {}. Finish contrast: {}. Lighting: {}. Backing: {}. Style synthesis: {}.",
            seed.mode,
            seed.title,
            seed.motif_desc,
            seed.strata,
            seed.contrast,
            seed.rim,
            seed.backing,
            blended.visual_clause
        );
        let negative_prompt = "positive cameo protrusion, painted surface decal, plastic resin bubbles, modern logos, trademarked emblem, text watermark, blown-out glare hiding relief".to_owned();
        out.push(IntaglioReliefPrompt {
            id: seed.id.to_owned(),
            title: seed.title.to_owned(),
            motif_kind: seed.kind,
            carving_mode: seed.mode.to_owned(),
            recommended_mineral: seed.mineral.to_owned(),
            recommended_cut: seed.cut.to_owned(),
            max_depth_mm: seed.depth_mm,
            heightfield_resolution: [256, 256],
            depth_strata_spec: seed.strata.to_owned(),
            finish_contrast_spec: seed.contrast.to_owned(),
            dispersion_rim_lighting: seed.rim.to_owned(),
            backing_spec: seed.backing.to_owned(),
            style_pillars: blended.ranked_pillars,
            positive_prompt,
            negative_prompt,
            license_tag: "CC0-clean-room-original".to_owned(),
            origin_state: AssetOriginState::GeneratedCandidate,
        });
    }
    Ok(out)
}

fn build_kinetic_ui_plate_prompts(
    engine: &StyleFusionEngine,
) -> Result<Vec<KineticMenuUiPlatePrompt>, StyleFusionError> {
    struct UiSeed<'a> {
        id: &'a str,
        title: &'a str,
        theme: KineticThemeArchetype,
        z_layer: u8,
        role: &'a str,
        resolution: [u32; 2],
        alpha_cutout: bool,
        angle_deg: f32,
        weights: StyleWeights,
        elements: &'a [&'a str],
        palette: &'a [&'a str],
        extra_pos: &'a str,
        extra_neg: &'a str,
    }

    let seeds = [
        // PunkCutout (3 plates: Z0 backdrop, Z2 foreground panel, Z3 wipe overlay)
        UiSeed {
            id: "v2-ui-punk-backdrop-halftone",
            title: "PunkCutout Halftone Burst Backdrop",
            theme: KineticThemeArchetype::PunkCutout,
            z_layer: 0,
            role: "backdrop_halftone_ghost",
            resolution: [1920, 1080],
            alpha_cutout: false,
            angle_deg: 21.5,
            weights: StyleWeights::urban_oracle(),
            elements: &[
                "angled halftone comic dot screen",
                "diagonal hard-edge paper tear split",
                "subtle low-opacity geometric chevron ghost shapes",
                "rough ink splatter border accents",
            ],
            palette: &["obsidian ink", "crimson vermilion", "bone paper white"],
            extra_pos: "flat 2D print-inspired game menu backdrop with dramatic diagonal split at 21.5 degrees and uncluttered middle playband for a live 3D focal subject",
            extra_neg: "readable words, copyrighted silhouettes, muddy gradients, photorealistic clutter",
        },
        UiSeed {
            id: "v2-ui-punk-panel-cutout",
            title: "PunkCutout Skewed Collage Panel",
            theme: KineticThemeArchetype::PunkCutout,
            z_layer: 2,
            role: "foreground_skewed_panel",
            resolution: [1024, 512],
            alpha_cutout: true,
            angle_deg: -9.0,
            weights: StyleWeights::urban_oracle(),
            elements: &[
                "sheared -9 degree trapezoid card frame",
                "crisp offset solid drop-backing",
                "torn masking tape corner overlays",
                "angular sumi ink dry-brush highlight edge",
            ],
            palette: &["matte charcoal", "signal crimson", "stark chalk white"],
            extra_pos: "isolated crisp alpha cutout UI plate on transparent background ready for runtime 9-slice framing and clean typography insertion",
            extra_neg: "baked menu text, icons, drop shadow clipping canvas edges, blurry feather alpha",
        },
        UiSeed {
            id: "v2-ui-punk-wipe-speedlines",
            title: "PunkCutout Diagonal Speed-Line Wipe",
            theme: KineticThemeArchetype::PunkCutout,
            z_layer: 3,
            role: "diagonal_wipe_overlay",
            resolution: [1920, 1080],
            alpha_cutout: true,
            angle_deg: 21.5,
            weights: StyleWeights::kinetic_vanguard(),
            elements: &[
                "razor-sharp diagonal speed-line wedge streaks",
                "halftone comic taper tail along trailing edge",
                "angled dry-brush ink fracture seams",
                "crisp high-contrast alpha cutout shards",
            ],
            palette: &["pure ink black", "bone white flash rim", "scarlet accent"],
            extra_pos: "isolated full-frame diagonal transition wipe mask sheet spanning lower-left to upper-right with razor clean edges",
            extra_neg: "soft lens blur, rainbow neon glow, centered text, copyrighted emblems",
        },
        // PainterlySerif (3 plates)
        UiSeed {
            id: "v2-ui-painterly-backdrop-parchment",
            title: "PainterlySerif Chiaroscuro Backdrop",
            theme: KineticThemeArchetype::PainterlySerif,
            z_layer: 0,
            role: "backdrop_halftone_ghost",
            resolution: [1920, 1080],
            alpha_cutout: false,
            angle_deg: 28.0,
            weights: StyleWeights::noir_baroque(),
            elements: &[
                "sweeping angled gouache and oil brushstrokes",
                "aged cotton rag parchment fiber grain",
                "subtle filigree astrolabe ghost watermark arcs",
                "deep vignette shadow framing right 55% focal zone",
            ],
            palette: &[
                "deep oxblood burgundy",
                "burnt charcoal",
                "aged bone parchment",
                "muted chartreuse glint",
            ],
            extra_pos: "refined painterly diorama menu backdrop inspired by classic printmaking and atelier oil washes with calm breathing room for serif typography",
            extra_neg: "neon cyberpunk grids, glossy chrome bevels, literal lettering, franchise emblems",
        },
        UiSeed {
            id: "v2-ui-painterly-panel-waxseal",
            title: "PainterlySerif Parchment Wax-Seal Plate",
            theme: KineticThemeArchetype::PainterlySerif,
            z_layer: 2,
            role: "foreground_skewed_panel",
            resolution: [1024, 512],
            alpha_cutout: true,
            angle_deg: -7.5,
            weights: StyleWeights::noir_baroque(),
            elements: &[
                "ragged hand-painted brushstroke sweep edge",
                "deckled parchment ribbon accent strip",
                "blank embossed burgundy wax-seal corner tab",
                "fine gold-leaf hairline rule dividers",
            ],
            palette: &[
                "velvet burgundy",
                "warm ivory parchment",
                "antique brass gold",
                "espresso ink",
            ],
            extra_pos: "crisp alpha cutout UI container plate isolated cleanly for runtime UI shading with blank center panel ready for dynamic serif text",
            extra_neg: "printed words inside wax seal, copyrighted heraldry, fuzzy semi-transparent halo, plastic beveled borders",
        },
        UiSeed {
            id: "v2-ui-painterly-wipe-brushstroke",
            title: "PainterlySerif Ink Brushstroke Wipe",
            theme: KineticThemeArchetype::PainterlySerif,
            z_layer: 3,
            role: "diagonal_wipe_overlay",
            resolution: [1920, 1080],
            alpha_cutout: true,
            angle_deg: 28.0,
            weights: StyleWeights::abyssal_elegy(),
            elements: &[
                "broad angled bristle ink sweep strokes",
                "scattered gold-dust fleck sparks along leading edge",
                "dry-brush parchment tooth breakup streaks",
                "high-contrast crisp outer alpha mask",
            ],
            palette: &["sumi charcoal", "antique crimson", "warm gilt flecks"],
            extra_pos: "isolated diagonal brushstroke screen wipe overlay plate with unmistakable hand-brushed bristle geometry and zero clutter",
            extra_neg: "digital gaussian fog, lens flares, readable calligraphy characters, game logos",
        },
        // StickerOrbit (3 plates)
        UiSeed {
            id: "v2-ui-sticker-backdrop-orbit",
            title: "StickerOrbit Technical Halftone Backdrop",
            theme: KineticThemeArchetype::StickerOrbit,
            z_layer: 0,
            role: "backdrop_halftone_ghost",
            resolution: [1920, 1080],
            alpha_cutout: false,
            angle_deg: 18.0,
            weights: StyleWeights::kinetic_vanguard(),
            elements: &[
                "precision diagonal halftone dot gradient field",
                "muted technical calibration crosshair hairlines",
                "orbital elliptical arc ghost lines at 18 degrees",
                "matte carbon vignette protecting lower-left UI zone",
            ],
            palette: &[
                "matte obsidian",
                "slate graphite",
                "acid lime accent",
                "cool fog grey",
            ],
            extra_pos: "clean kinetic console menu backdrop combining industrial print textures and spacious orbital perspective depth",
            extra_neg: "busy circuit spam, trademarked symbols, harsh pure white blowouts, embedded text",
        },
        UiSeed {
            id: "v2-ui-sticker-panel-tape",
            title: "StickerOrbit Parallelogram Sticker Plate",
            theme: KineticThemeArchetype::StickerOrbit,
            z_layer: 2,
            role: "foreground_skewed_panel",
            resolution: [1024, 512],
            alpha_cutout: true,
            angle_deg: -16.5,
            weights: StyleWeights::urban_oracle(),
            elements: &[
                "sharp -16.5 degree skewed parallelogram tab pill",
                "die-cut vinyl sticker white outer keyline border",
                "translucent matte packing-tape tab overlay",
                "bold acid-lime active selection accent bar",
            ],
            palette: &[
                "matte obsidian",
                "acid lime",
                "die-cut white",
                "warning amber",
            ],
            extra_pos: "crisp die-cut alpha cutout UI card plate with distinct sticker border thickness and clean flat matte interior for crisp text legibility",
            extra_neg: "baked typography, barcode numbers, copyrighted mascots, noisy photographic glare",
        },
        UiSeed {
            id: "v2-ui-sticker-wipe-shard",
            title: "StickerOrbit Speed-Line Shard Wipe",
            theme: KineticThemeArchetype::StickerOrbit,
            z_layer: 3,
            role: "diagonal_wipe_overlay",
            resolution: [1920, 1080],
            alpha_cutout: true,
            angle_deg: 18.0,
            weights: StyleWeights::kinetic_vanguard(),
            elements: &[
                "parallelogram diagonal speed-line ribbons",
                "crisp die-cut sticker tape corner shards",
                "micro halftone shadow strip behind primary slice",
                "clean solid alpha edge suitable for shader wipe thresholds",
            ],
            palette: &["obsidian black", "acid lime trim", "crisp white keyline"],
            extra_pos: "isolated transparent kinetic wipe transition plate engineered for crisp 175ms diagonal shader reveals",
            extra_neg: "blurry motion smear, text overlays, brand marks, chromatic lens distortion",
        },
    ];

    let mut out = Vec::with_capacity(seeds.len());
    for seed in seeds {
        let blended = engine.blend(&seed.weights)?;
        let positive_prompt = format!(
            "Clean-room kinetic game menu UI plate '{}' (theme: {}, Z-layer {}, role: {}). Angle {:.1} degrees, resolution {}x{} px, alpha cutout={}. Visual elements: {}. Palette anchors: {}. {}. Style synthesis: {}.",
            seed.title,
            seed.theme,
            seed.z_layer,
            seed.role,
            seed.angle_deg,
            seed.resolution[0],
            seed.resolution[1],
            seed.alpha_cutout,
            seed.elements.join(", "),
            seed.palette.join(", "),
            seed.extra_pos,
            blended.visual_clause
        );
        let negative_prompt = format!(
            "copyrighted characters, franchise logos, baked-in readable UI copy, low-res jagged aliasing, {}",
            seed.extra_neg
        );
        out.push(KineticMenuUiPlatePrompt {
            id: seed.id.to_owned(),
            title: seed.title.to_owned(),
            theme: seed.theme,
            z_layer: seed.z_layer,
            plate_role: seed.role.to_owned(),
            resolution_px: seed.resolution,
            alpha_cutout: seed.alpha_cutout,
            angle_deg: seed.angle_deg,
            visual_elements: seed.elements.iter().map(|s| (*s).to_owned()).collect(),
            palette_anchors: seed.palette.iter().map(|s| (*s).to_owned()).collect(),
            style_pillars: blended.ranked_pillars,
            positive_prompt,
            negative_prompt,
            license_tag: "CC0-clean-room-original".to_owned(),
            origin_state: AssetOriginState::GeneratedCandidate,
        });
    }
    Ok(out)
}

fn build_audio_sfx_briefs() -> Vec<AdaptiveAudioSfxBrief> {
    struct AudioSeed<'a> {
        id: &'a str,
        title: &'a str,
        kind: AudioBriefKind,
        bpm: Option<u16>,
        target_lufs: f32,
        duration_sec: f32,
        looping: bool,
        stereo_imaging: &'a str,
        instruments: &'a [&'a str],
        transition_cue: &'a str,
        mood: &'a str,
        neg: &'a str,
    }

    let seeds = [
        AudioSeed {
            id: "v2-audio-lapidary-bench-foley",
            title: "Lapidary Bench Crystal and Wheel Foley",
            kind: AudioBriefKind::LapidaryFoley,
            bpm: None,
            target_lufs: -18.0,
            duration_sec: 12.0,
            looping: true,
            stereo_imaging: "intimate close-mic binaural stereo: wet diamond lap hum gently panned -0.25 left, mineral facet clinks and dop-stick taps balanced +0.20 right, subtle stone workshop room tail",
            instruments: &[
                "wet ceramic polishing wheel sustained soft whirl",
                "high-Q corundum and quartz crystalline facet clinks",
                "gentle brass vernier caliper click and index gear detent",
                "soft water-drip cooling basin micro-transients",
            ],
            transition_cue: "crossfade wheel pitch upward smoothly during mint progress; resolve with single pure harmonic bell clink on Ascendancy grade confirmation",
            mood: "tactile sunlit artisan gem-cutting workshop foley bed conveying precision, calm concentration, and glass-like mineral resonance without ear fatigue",
            neg: "harsh metallic screech, clipping digital bursts, spoken words, heavy reverb wash, copyrighted game sfx",
        },
        AudioSeed {
            id: "v2-audio-ante-wager-tension",
            title: "Ante Wager Gavel and Wax-Seal Tension",
            kind: AudioBriefKind::AnteTension,
            bpm: Some(72),
            target_lufs: -15.5,
            duration_sec: 8.0,
            looping: true,
            stereo_imaging: "focused center-weighted mahogany gavel thud with wide dark cello drone (-0.70 to +0.70), wax-seal press crackle centered forward",
            instruments: &[
                "low mahogany gavel strike with damped woody resonance",
                "soft bubbling hot-wax drip and brass signet seal press thump",
                "muted sul ponticello cello heartbeat pulse",
                "subtle clock-escapement tick bed in dry stereo",
            ],
            transition_cue: "lock consent rows with rising pizzicato semitone steps; resolve unanimous Ante lock via decisive heavy gavel strike and crisp metallic latch",
            mood: "grave high-stakes parlor contract tension emphasizing voluntary solemn agreement, tactile parchment-and-wax ceremony, and poised restraint",
            neg: "melodramatic horror jumpscare, distorted trailer braam, cartoon boings, vocal chants",
        },
        AudioSeed {
            id: "v2-audio-decklist-reveal-sting",
            title: "Decklist Visibility Reveal Sting",
            kind: AudioBriefKind::DecklistRevealSting,
            bpm: None,
            target_lufs: -14.0,
            duration_sec: 2.8,
            looping: false,
            stereo_imaging: "crisp left-to-right card fan whoosh sweeping -0.80 to +0.80 opening into a bright centered glass-harmonica triad and shimmering tail",
            instruments: &[
                "silky linen-finish card fan riffle sweep",
                "clean brass aperture shutter click",
                "suspended celesta and glass-harmonica major-ninth chord",
                "subtle warm sub-bass anchor thump decaying cleanly in 1.2s",
            ],
            transition_cue: "trigger once when Rule-0 Open Decklist inspection completes redaction lift; keep neutral curt parchment rustle if Closed policy denies peek",
            mood: "clarifying transparent reveal sting signaling fair information symmetry, crisp intellectual poise, and immediate readability without overwhelming table voice chat",
            neg: "siren alarm, abrasive glitch static, long muddy orchestral tail exceeding 3 seconds, spoken announcement",
        },
        AudioSeed {
            id: "v2-audio-kinetic-menu-sfx",
            title: "Kinetic Menu Swooshes and Slashes Suite",
            kind: AudioBriefKind::KineticMenuSfx,
            bpm: None,
            target_lufs: -14.5,
            duration_sec: 4.0,
            looping: false,
            stereo_imaging: "dynamic pan-following stereo transients matching UiSfxEvent pan parameter (-1.0..=1.0), razor-tight mono sub-clicks with airy high-frequency brush tails",
            instruments: &[
                "crisp dry ink-brush whip swoosh for diagonal tab wipes",
                "tight katana-like paper-slice transient for ConfirmSlash",
                "snappy tactile micro-switch click for HoverTick",
                "low damped woody thunk for BackCancel and filtered harmonic pop for FlashInvert",
            ],
            transition_cue: "scale pitch slightly (+2% to +6%) on rapid consecutive HoverTicks; soften FlashInvert transient by -6 dB under ReducedMotion mode",
            mood: "hyper-responsive high-craft console menu foley uniting snappy mechanical clicks, stylish ink-on-parchment swishes, and punchy zero-lag confirm hits",
            neg: "sluggish padded attacks, piercing 6kHz hiss, robotic harsh distortion, copyrighted chime melodies",
        },
        AudioSeed {
            id: "v2-audio-combat-stem-tier-1",
            title: "Combat Intensity Stem Tier 1 - Opening Skirmish",
            kind: AudioBriefKind::CombatStemTier1,
            bpm: Some(126),
            target_lufs: -16.0,
            duration_sec: 32.0,
            looping: true,
            stereo_imaging: "open rhythmic stereo bed: plucked harp and dry rimshot groove spread +/-0.55, tight upright bass centered, subtle shaker arc panning gently",
            instruments: &[
                "staccato cello ostinato and dry pizzicato viola",
                "brushed snare and crisp frame-drum rimshot groove",
                "warm acoustic upright bass anchor",
                "sparse antique clavichord rhythmic accents",
            ],
            transition_cue: "bar-synced seamless loop at 126 BPM in D minor; crossfade cleanly up to Tier 2 on first commander cast or major life-total swing",
            mood: "focused tactical opening skirmish stem conveying poised momentum, crisp tabletop deliberation, and simmering arcane readiness",
            neg: "overblown brickwall loudness, lead melody crowding combat callouts, abrupt loop seam, sung lyrics",
        },
        AudioSeed {
            id: "v2-audio-combat-stem-tier-2",
            title: "Combat Intensity Stem Tier 2 - Midgame Escalation",
            kind: AudioBriefKind::CombatStemTier2,
            bpm: Some(126),
            target_lufs: -14.0,
            duration_sec: 32.0,
            looping: true,
            stereo_imaging: "wide energetic stereo staging: dual brass horn stabs +/-0.65, syncopated tom ensemble sweeping +/-0.75, driving low-mid strings hugging +/-0.40",
            instruments: &[
                "propulsive spiccato string ensemble in octaves",
                "tight orchestral concert toms and muted taiko pulses",
                "punchy French horn rhythmic counter-motifs",
                "analog subtle arpeggiated glass-synth harmonic bed",
            ],
            transition_cue: "phase-locked 126 BPM D minor stem layered directly over or replacing Tier 1 on downbeat; trigger Tier 3 riser on stack depth >= 4 or lethal threat",
            mood: "escalating midgame clash radiating sharp tactical urgency, rhythmic drive, and rising crystalline tension while keeping clear speech midrange pocket",
            neg: "muddy sub-bass buildup, fatiguing high-hat wash, mismatched tempo drift, copyrighted leitmotif quotes",
        },
        AudioSeed {
            id: "v2-audio-combat-stem-tier-3",
            title: "Combat Intensity Stem Tier 3 - Apex Climax",
            kind: AudioBriefKind::CombatStemTier3,
            bpm: Some(126),
            target_lufs: -12.0,
            duration_sec: 32.0,
            looping: true,
            stereo_imaging: "panoramic cinematic stereo image: full brass fanfare and wordless breathy pad +/-0.90, thunderous low percussion centered with crisp metallic cymbal shimmer",
            instruments: &[
                "full dramatic brass ensemble playing urgent syncopated chords",
                "soaring high violin and viola tremolo ostinatos",
                "deep concert bass drum, anvil chime accents, and cymbal swells",
                "clean synthetic crystalline bell harmonic doubling top voicings",
            ],
            transition_cue: "phase-locked 126 BPM D minor peak stem; release cleanly into a 1-bar reverberant timpani cadence tail upon victory/match resolution",
            mood: "breathtaking climactic showdown fusing aristocratic chamber precision with kinetic percussive power and triumphant crystalline brilliance",
            neg: "digital clipping distortion, unrecognizable muddy mix, abrupt non-looping cut, copyrighted score phrasing",
        },
    ];

    seeds
        .into_iter()
        .map(|seed| AdaptiveAudioSfxBrief {
            id: seed.id.to_owned(),
            title: seed.title.to_owned(),
            kind: seed.kind,
            sample_rate_hz: 48_000,
            channels: 2,
            bpm: seed.bpm,
            target_lufs: seed.target_lufs,
            duration_sec: seed.duration_sec,
            looping: seed.looping,
            stereo_imaging: seed.stereo_imaging.to_owned(),
            instrumentation_and_foley: seed.instruments.iter().map(|s| (*s).to_owned()).collect(),
            dynamic_transition_cue: seed.transition_cue.to_owned(),
            commercial_narrator_fallback_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
            non_commercial_clone_allowed: false,
            mood_prompt: seed.mood.to_owned(),
            negative_prompt: seed.neg.to_owned(),
            license_tag: "CC0-clean-room-original".to_owned(),
            origin_state: AssetOriginState::GeneratedCandidate,
        })
        .collect()
}
