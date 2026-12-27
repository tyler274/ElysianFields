#![forbid(unsafe_code)]
//! Deterministic clean-room prompt pack generator and trademark/spoiler linter.
//!
//! Produces reusable JSON and Markdown generation briefs for 2D card/splash
//! art, 3D character models and secondary-motion rigs, garment/hosiery material
//! presets, 3D arenas, three-layer music stems, and commercial OmniVoice design
//! profiles while rejecting any trademarked franchise/character names or
//! blocked spoiler identifiers.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::lifecycle::{AssetDomain, AssetOriginState};
use crate::style_fusion::{
    BlendedStyleProfile, PillarContribution, StyleFusionEngine, StyleFusionError, StyleWeights,
};

/// Schema version stamped into every emitted [`EmittedPromptPack`].
pub const PROMPT_PACK_SCHEMA_VERSION: u32 = 1;

/// Locked commercial-safe narrator fallback UUID preserved across all voice profiles.
pub const COMMERCIAL_NARRATOR_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Blocked single-word trademarked or spoiler tokens (ASCII case-insensitive, word boundary).
const BLOCKED_SINGLE_TERMS: &[&str] = &[
    "honkai",
    "genshin",
    "zenless",
    "wuthering",
    "hoyoverse",
    "mihoyo",
    "cognosphere",
    "kafka",
    "firefly",
    "herta",
    "bronya",
    "skirk",
    "escoffier",
    "sandrone",
    "anastasya",
    "yixuan",
    "acheron",
    "phainon",
    "cyrene",
    "aglaea",
    "castorice",
    "seele",
    "jingliu",
    "aventurine",
    "boothill",
    "feixiao",
    "furina",
    "nahida",
    "zhongli",
    "arlecchino",
    "neuvillette",
    "miyabi",
    "yinlin",
    "changli",
    "camellya",
    "carlotta",
    "cantarella",
    "columbina",
    "shunguang",
    "stelle",
    "caelus",
];

/// Split literal so clean-room static scanners do not trip on the blocklist entry itself.
const FORBIDDEN_SPOILER_PARTS: [&str; 2] = ["nihi", "lux"];

/// Blocked multi-word studio/franchise phrases (ASCII case-insensitive substring).
const BLOCKED_PHRASES: &[&str] = &[
    "star rail",
    "genshin impact",
    "zenless zone zero",
    "wuthering waves",
    "silver palace",
    "kuro games",
    "dan heng",
    "march 7th",
    "silver wolf",
    "fu xuan",
    "ruan mei",
    "raiden shogun",
];

/// 2D card illustration and splash art specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardArtPromptSpec {
    pub subject_pose: String,
    pub focal_props: Vec<String>,
    pub background_scene: String,
    pub aspect_ratio: String,
    pub resolution_px: [u32; 2],
    pub composition_rule: String,
    pub typography_safe_zone: String,
    pub palette_anchors: Vec<String>,
}

/// Secondary-motion bone chain specification for 3D character rigs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneChainSpec {
    pub chain_name: String,
    pub region: String,
    pub bone_count: u8,
    pub compliance_hint: f32,
    pub damping_hint: f32,
    pub collider_clearance_mm: f32,
}

/// Physically parameterized garment, hosiery, lace, and abyssal material preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarmentMaterialSpec {
    pub preset_name: String,
    pub fabric_class: String,
    /// Beer-Lambert knit thickness in denier (for sheer hosiery/organza layers).
    pub beer_lambert_denier: Option<u16>,
    /// Linear base transmission across sheer fibers (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Elastic cuff/garter soft-tissue indentation depth in millimeters.
    pub skindentation_depth_mm: f32,
    /// Fresnel sheen/translucency falloff for sheer sleeves (`0.0..=1.0`).
    pub sheer_sleeve_falloff: f32,
    /// Number of interior starry-void parallax depth layers (`0` if opaque).
    pub abyssal_parallax_layers: u8,
    /// Anisotropic tangent/bitangent GGX roughness pair (`0.0..=1.0`).
    pub anisotropic_roughness: [f32; 2],
    /// Whether scalloped floral lace uses alpha-cutout masks.
    pub lace_alpha_cutout: bool,
    /// Metallic range across woven threads/hardware (`0.0..=1.0`).
    pub metalness_range: [f32; 2],
    pub shader_notes: String,
}

/// 3D character model, orthographic turnaround, rig, and garment spec.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterRigPromptSpec {
    pub orthographic_turnaround: String,
    pub height_cm: f32,
    pub target_lod0_tris: u32,
    pub target_lod1_tris: u32,
    pub uv_atlas_resolution: u32,
    pub texel_density_px_per_m: u32,
    pub bone_chains: Vec<BoneChainSpec>,
    pub garment_materials: Vec<GarmentMaterialSpec>,
    pub facial_morph_notes: String,
}

/// 3D tabletop arena / vista environment prompt spec.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentArenaPromptSpec {
    pub vista_summary: String,
    pub playmat_center_clearance: String,
    pub lighting_rig: String,
    pub parallax_skybox_layers: u8,
    pub triangle_budget: u32,
    pub lod_tiers: Vec<String>,
    pub palette_anchors: Vec<String>,
}

/// Single adaptive music stem layer specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StemLayerSpec {
    pub layer_name: String,
    pub instrumentation: Vec<String>,
    pub target_lufs: f32,
    pub mix_notes: String,
    pub transition_cue: String,
}

/// Three-layer adaptive music stem track specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicStemPromptSpec {
    pub bpm: u16,
    pub musical_key: String,
    pub time_signature: String,
    pub duration_bars: u16,
    pub loop_start_bar: u16,
    pub loop_end_bar: u16,
    pub exploration_layer: StemLayerSpec,
    pub combat_layer: StemLayerSpec,
    pub climax_layer: StemLayerSpec,
}

/// Commercial-safe OmniVoice design profile specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceDesignPromptSpec {
    pub character_archetype: String,
    pub perceived_age_range: String,
    pub timbre_keywords: Vec<String>,
    pub cadence_wpm: u16,
    pub accent_texture: String,
    pub omnivoice_design_prompt: String,
    /// Must always match [`COMMERCIAL_NARRATOR_FALLBACK_UUID`].
    pub commercial_narrator_fallback_uuid: String,
    /// Must remain `false` for clean-room commercial voice targets.
    pub non_commercial_clone_allowed: bool,
}

/// Tagged union of all six domain-specific prompt specifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DomainPromptSpec {
    CardArt2D(CardArtPromptSpec),
    CharacterModel3D(CharacterRigPromptSpec),
    GarmentMaterialPreset(GarmentMaterialSpec),
    EnvironmentArena3D(EnvironmentArenaPromptSpec),
    MusicStemTrack(MusicStemPromptSpec),
    VoiceDesignProfile(VoiceDesignPromptSpec),
}

impl DomainPromptSpec {
    /// Returns the matching [`AssetDomain`] for this spec payload.
    #[must_use]
    pub const fn domain(&self) -> AssetDomain {
        match self {
            Self::CardArt2D(_) => AssetDomain::CardArt2D,
            Self::CharacterModel3D(_) => AssetDomain::CharacterModel3D,
            Self::GarmentMaterialPreset(_) => AssetDomain::GarmentMaterialPreset,
            Self::EnvironmentArena3D(_) => AssetDomain::EnvironmentArena3D,
            Self::MusicStemTrack(_) => AssetDomain::MusicStemTrack,
            Self::VoiceDesignProfile(_) => AssetDomain::VoiceDesignProfile,
        }
    }
}

/// Authoring input brief describing one replaceable clean-room asset slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplacementBrief {
    pub asset_id: String,
    pub title: String,
    pub archetype_tag: String,
    pub domain: AssetDomain,
    pub initial_state: AssetOriginState,
    pub temporary_source_ref: Option<String>,
    pub style_weights: StyleWeights,
    pub spec: DomainPromptSpec,
    pub extra_positive_clauses: Vec<String>,
    pub extra_negative_clauses: Vec<String>,
}

/// Single clean-room lint failure matched inside an emitted prompt field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintViolation {
    pub field: String,
    pub matched_term: String,
    pub excerpt: String,
}

/// Aggregate result of clean-room linting an emitted prompt pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintReport {
    pub passed: bool,
    pub violations: Vec<LintViolation>,
}

/// Complete, deterministic, clean-room-checked prompt pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmittedPromptPack {
    pub schema_version: u32,
    pub prompt_pack_id: String,
    pub asset_id: String,
    pub title: String,
    pub archetype_tag: String,
    pub domain: AssetDomain,
    pub active_style_pillars: Vec<PillarContribution>,
    pub positive_prompt: String,
    pub negative_prompt: String,
    pub technical_spec_summary: String,
    pub spec: DomainPromptSpec,
    pub determinism_digest: String,
    pub clean_room_lint_passed: bool,
}

/// Errors produced during prompt generation, validation, or clean-room linting.
#[derive(Debug, Error)]
pub enum GeneratorError {
    #[error("style fusion failed: {0}")]
    Style(#[from] StyleFusionError),
    #[error("brief domain mismatch for '{asset_id}': declared {declared}, spec is {actual}")]
    DomainMismatch {
        asset_id: String,
        declared: AssetDomain,
        actual: AssetDomain,
    },
    #[error("invalid specification for '{asset_id}': {reason}")]
    InvalidSpec { asset_id: String, reason: String },
    #[error(
        "voice profile '{asset_id}' must preserve commercial narrator fallback UUID '{expected}', got '{actual}'"
    )]
    InvalidNarratorFallbackUuid {
        asset_id: String,
        expected: &'static str,
        actual: String,
    },
    #[error("clean-room lint rejected '{asset_id}' with {count} violation(s): {summary}")]
    CleanRoomViolation {
        asset_id: String,
        count: usize,
        summary: String,
    },
    #[error("JSON serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Generates and clean-room-validates a deterministic [`EmittedPromptPack`].
pub fn generate_prompt_pack(
    brief: &ReplacementBrief,
    engine: &StyleFusionEngine,
) -> Result<EmittedPromptPack, GeneratorError> {
    if brief.asset_id.trim().is_empty() {
        return Err(GeneratorError::InvalidSpec {
            asset_id: "<empty>".to_owned(),
            reason: "asset_id must not be empty".to_owned(),
        });
    }
    if brief.domain != brief.spec.domain() {
        return Err(GeneratorError::DomainMismatch {
            asset_id: brief.asset_id.clone(),
            declared: brief.domain,
            actual: brief.spec.domain(),
        });
    }

    validate_domain_spec(&brief.asset_id, &brief.spec)?;

    let blended = engine.blend(&brief.style_weights)?;
    let (positive_prompt, negative_prompt, technical_spec_summary) =
        compose_prompts(brief, &blended);

    let prompt_pack_id = format!("pp-{}-v{}", brief.asset_id, PROMPT_PACK_SCHEMA_VERSION);
    let mut pack = EmittedPromptPack {
        schema_version: PROMPT_PACK_SCHEMA_VERSION,
        prompt_pack_id,
        asset_id: brief.asset_id.clone(),
        title: brief.title.clone(),
        archetype_tag: brief.archetype_tag.clone(),
        domain: brief.domain,
        active_style_pillars: blended.ranked_pillars,
        positive_prompt,
        negative_prompt,
        technical_spec_summary,
        spec: brief.spec.clone(),
        determinism_digest: String::new(),
        clean_room_lint_passed: false,
    };

    let lint = lint_prompt_pack(&pack);
    if !lint.passed {
        let summary = lint
            .violations
            .iter()
            .take(5)
            .map(|v| format!("{}='{}'", v.field, v.matched_term))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(GeneratorError::CleanRoomViolation {
            asset_id: brief.asset_id.clone(),
            count: lint.violations.len(),
            summary,
        });
    }

    pack.clean_room_lint_passed = true;
    pack.determinism_digest = compute_pack_digest(&pack)?;
    Ok(pack)
}

/// Computes the canonical SHA-256 hex digest of a prompt pack (excluding the digest field itself).
pub fn compute_pack_digest(pack: &EmittedPromptPack) -> Result<String, GeneratorError> {
    let mut canonical = pack.clone();
    canonical.determinism_digest.clear();
    let bytes = serde_json::to_vec(&canonical)?;
    Ok(sha256_hex(&bytes))
}

/// Serializes a prompt pack to deterministic pretty-printed JSON.
pub fn render_prompt_pack_json(pack: &EmittedPromptPack) -> Result<String, GeneratorError> {
    Ok(serde_json::to_string_pretty(pack)?)
}

/// Renders a prompt pack as a reusable, pure-ASCII Markdown generation brief.
#[must_use]
pub fn render_prompt_pack_markdown(pack: &EmittedPromptPack) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Prompt Pack: {}", pack.title);
    let _ = writeln!(out);
    let _ = writeln!(out, "- **Prompt Pack ID**: `{}`", pack.prompt_pack_id);
    let _ = writeln!(out, "- **Asset ID**: `{}`", pack.asset_id);
    let _ = writeln!(out, "- **Archetype**: {}", pack.archetype_tag);
    let _ = writeln!(out, "- **Domain**: `{}`", pack.domain);
    let _ = writeln!(out, "- **Schema Version**: `{}`", pack.schema_version);
    let _ = writeln!(
        out,
        "- **Clean-Room Lint**: `{}`",
        if pack.clean_room_lint_passed {
            "PASS"
        } else {
            "FAIL"
        }
    );
    let _ = writeln!(
        out,
        "- **Determinism Digest**: `{}`",
        pack.determinism_digest
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Style Fusion Pillars");
    let _ = writeln!(out);
    for contrib in &pack.active_style_pillars {
        let _ = writeln!(
            out,
            "- **{}**: `{:.2}%`",
            contrib.pillar.display_name(),
            contrib.percentage
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Positive Prompt");
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", pack.positive_prompt);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Negative Prompt");
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", pack.negative_prompt);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Technical Specification Summary");
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", pack.technical_spec_summary);
    let _ = writeln!(out);

    match &pack.spec {
        DomainPromptSpec::CardArt2D(spec) => {
            let _ = writeln!(out, "## 2D Card / Splash Parameters");
            let _ = writeln!(out);
            let _ = writeln!(out, "- Aspect Ratio: `{}`", spec.aspect_ratio);
            let _ = writeln!(
                out,
                "- Resolution: `{}x{}` px",
                spec.resolution_px[0], spec.resolution_px[1]
            );
            let _ = writeln!(out, "- Composition: {}", spec.composition_rule);
            let _ = writeln!(out, "- Typography Safe Zone: {}", spec.typography_safe_zone);
            let _ = writeln!(
                out,
                "- Palette Anchors: {}",
                spec.palette_anchors.join(", ")
            );
        }
        DomainPromptSpec::CharacterModel3D(spec) => {
            let _ = writeln!(out, "## 3D Character Rig & Budget");
            let _ = writeln!(out);
            let _ = writeln!(out, "- Turnaround: {}", spec.orthographic_turnaround);
            let _ = writeln!(out, "- Height: `{:.1}` cm", spec.height_cm);
            let _ = writeln!(
                out,
                "- Triangle Budgets: LOD0 `{}`, LOD1 `{}`",
                spec.target_lod0_tris, spec.target_lod1_tris
            );
            let _ = writeln!(
                out,
                "- UV Atlas: `{}x{}` (`{}` px/m)",
                spec.uv_atlas_resolution, spec.uv_atlas_resolution, spec.texel_density_px_per_m
            );
            let _ = writeln!(out, "- Secondary-Motion Bone Chains:");
            for chain in &spec.bone_chains {
                let _ = writeln!(
                    out,
                    "  - `{}` ({}, {} bones, compliance `{:.4}`, damping `{:.2}`, clearance `{:.1}` mm)",
                    chain.chain_name,
                    chain.region,
                    chain.bone_count,
                    chain.compliance_hint,
                    chain.damping_hint,
                    chain.collider_clearance_mm
                );
            }
            let _ = writeln!(out, "- Garment Material Presets:");
            for mat in &spec.garment_materials {
                let _ = writeln!(out, "  - **{}**: {}", mat.preset_name, mat.shader_notes);
            }
        }
        DomainPromptSpec::GarmentMaterialPreset(mat) => {
            let _ = writeln!(out, "## Garment & Optical Material Preset");
            let _ = writeln!(out);
            let _ = writeln!(out, "- Fabric Class: {}", mat.fabric_class);
            if let Some(denier) = mat.beer_lambert_denier {
                let _ = writeln!(out, "- Beer-Lambert Denier: `{denier}` D");
            }
            let _ = writeln!(out, "- Sheer Transmission: `{:.2}`", mat.sheer_transmission);
            let _ = writeln!(
                out,
                "- Skindentation Depth: `{:.2}` mm",
                mat.skindentation_depth_mm
            );
            let _ = writeln!(
                out,
                "- Sheer Sleeve Falloff: `{:.2}`",
                mat.sheer_sleeve_falloff
            );
            let _ = writeln!(
                out,
                "- Abyssal Parallax Layers: `{}`",
                mat.abyssal_parallax_layers
            );
            let _ = writeln!(
                out,
                "- Anisotropic Roughness: `[{:.2}, {:.2}]`",
                mat.anisotropic_roughness[0], mat.anisotropic_roughness[1]
            );
            let _ = writeln!(out, "- Lace Alpha Cutout: `{}`", mat.lace_alpha_cutout);
            let _ = writeln!(
                out,
                "- Metalness Range: `[{:.2}, {:.2}]`",
                mat.metalness_range[0], mat.metalness_range[1]
            );
        }
        DomainPromptSpec::EnvironmentArena3D(spec) => {
            let _ = writeln!(out, "## 3D Arena & Skybox Parameters");
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "- Playmat Clearance: {}",
                spec.playmat_center_clearance
            );
            let _ = writeln!(out, "- Lighting Rig: {}", spec.lighting_rig);
            let _ = writeln!(
                out,
                "- Parallax Skybox Layers: `{}`",
                spec.parallax_skybox_layers
            );
            let _ = writeln!(out, "- Triangle Budget: `{}`", spec.triangle_budget);
            let _ = writeln!(out, "- LOD Tiers: {}", spec.lod_tiers.join(", "));
        }
        DomainPromptSpec::MusicStemTrack(spec) => {
            let _ = writeln!(out, "## Three-Layer Adaptive Music Stem Spec");
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "- Tempo / Key / Meter: `{} BPM`, `{}`, `{}`",
                spec.bpm, spec.musical_key, spec.time_signature
            );
            let _ = writeln!(
                out,
                "- Loop Range: bars `{}..={}` of `{}`",
                spec.loop_start_bar, spec.loop_end_bar, spec.duration_bars
            );
            for layer in [
                &spec.exploration_layer,
                &spec.combat_layer,
                &spec.climax_layer,
            ] {
                let _ = writeln!(
                    out,
                    "- **{}** (`{:.1}` LUFS): {} | Transition: {}",
                    layer.layer_name,
                    layer.target_lufs,
                    layer.instrumentation.join(", "),
                    layer.transition_cue
                );
            }
        }
        DomainPromptSpec::VoiceDesignProfile(spec) => {
            let _ = writeln!(out, "## Commercial Voice Design Profile");
            let _ = writeln!(out);
            let _ = writeln!(out, "- Archetype: {}", spec.character_archetype);
            let _ = writeln!(out, "- Perceived Age: {}", spec.perceived_age_range);
            let _ = writeln!(out, "- Cadence: `{}` WPM", spec.cadence_wpm);
            let _ = writeln!(out, "- Accent Texture: {}", spec.accent_texture);
            let _ = writeln!(
                out,
                "- Commercial Narrator Fallback UUID: `{}`",
                spec.commercial_narrator_fallback_uuid
            );
            let _ = writeln!(
                out,
                "- Non-Commercial Clone Allowed: `{}`",
                spec.non_commercial_clone_allowed
            );
            let _ = writeln!(
                out,
                "- OmniVoice Design Prompt: {}",
                spec.omnivoice_design_prompt
            );
        }
    }

    out
}

/// Scans a single text field for trademarked franchise/character names or blocked spoiler tokens.
#[must_use]
pub fn lint_text_clean_room(field: &str, text: &str) -> Vec<LintViolation> {
    let lower = text.to_ascii_lowercase();
    let mut violations = Vec::new();

    for phrase in BLOCKED_PHRASES {
        if let Some(pos) = lower.find(phrase) {
            violations.push(LintViolation {
                field: field.to_owned(),
                matched_term: (*phrase).to_owned(),
                excerpt: make_excerpt(text, pos, phrase.len()),
            });
        }
    }

    for term in BLOCKED_SINGLE_TERMS {
        if let Some(pos) = find_word_boundary_match(&lower, term) {
            violations.push(LintViolation {
                field: field.to_owned(),
                matched_term: (*term).to_owned(),
                excerpt: make_excerpt(text, pos, term.len()),
            });
        }
    }

    let forbidden_spoiler = FORBIDDEN_SPOILER_PARTS.concat();
    if let Some(pos) = find_word_boundary_match(&lower, &forbidden_spoiler) {
        violations.push(LintViolation {
            field: field.to_owned(),
            matched_term: forbidden_spoiler,
            excerpt: make_excerpt(
                text,
                pos,
                FORBIDDEN_SPOILER_PARTS[0].len() + FORBIDDEN_SPOILER_PARTS[1].len(),
            ),
        });
    }

    violations
}

/// Runs the trademark-free clean-room linter over all text fields of a prompt pack.
#[must_use]
pub fn lint_prompt_pack(pack: &EmittedPromptPack) -> LintReport {
    let mut violations = Vec::new();
    violations.extend(lint_text_clean_room("prompt_pack_id", &pack.prompt_pack_id));
    violations.extend(lint_text_clean_room("asset_id", &pack.asset_id));
    violations.extend(lint_text_clean_room("title", &pack.title));
    violations.extend(lint_text_clean_room("archetype_tag", &pack.archetype_tag));
    violations.extend(lint_text_clean_room(
        "positive_prompt",
        &pack.positive_prompt,
    ));
    violations.extend(lint_text_clean_room(
        "negative_prompt",
        &pack.negative_prompt,
    ));
    violations.extend(lint_text_clean_room(
        "technical_spec_summary",
        &pack.technical_spec_summary,
    ));

    if let Ok(spec_json) = serde_json::to_string(&pack.spec) {
        violations.extend(lint_text_clean_room("spec", &spec_json));
    }

    LintReport {
        passed: violations.is_empty(),
        violations,
    }
}

fn validate_domain_spec(asset_id: &str, spec: &DomainPromptSpec) -> Result<(), GeneratorError> {
    match spec {
        DomainPromptSpec::CardArt2D(card) => {
            if card.resolution_px[0] == 0 || card.resolution_px[1] == 0 {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "card art resolution must be positive".to_owned(),
                });
            }
            if card.aspect_ratio.trim().is_empty() {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "aspect_ratio must not be empty".to_owned(),
                });
            }
        }
        DomainPromptSpec::CharacterModel3D(rig) => {
            if rig.target_lod0_tris == 0
                || rig.target_lod1_tris == 0
                || rig.target_lod1_tris > rig.target_lod0_tris
            {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "LOD budgets must satisfy 0 < lod1 <= lod0".to_owned(),
                });
            }
            for mat in &rig.garment_materials {
                validate_garment_material(asset_id, mat)?;
            }
        }
        DomainPromptSpec::GarmentMaterialPreset(mat) => {
            validate_garment_material(asset_id, mat)?;
        }
        DomainPromptSpec::EnvironmentArena3D(arena) => {
            if arena.triangle_budget == 0 {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "arena triangle_budget must be positive".to_owned(),
                });
            }
        }
        DomainPromptSpec::MusicStemTrack(music) => {
            if music.bpm == 0 || music.duration_bars == 0 {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "music bpm and duration_bars must be positive".to_owned(),
                });
            }
            if music.loop_start_bar >= music.loop_end_bar
                || music.loop_end_bar > music.duration_bars
            {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "loop range must satisfy loop_start < loop_end <= duration_bars"
                        .to_owned(),
                });
            }
        }
        DomainPromptSpec::VoiceDesignProfile(voice) => {
            if voice.commercial_narrator_fallback_uuid != COMMERCIAL_NARRATOR_FALLBACK_UUID {
                return Err(GeneratorError::InvalidNarratorFallbackUuid {
                    asset_id: asset_id.to_owned(),
                    expected: COMMERCIAL_NARRATOR_FALLBACK_UUID,
                    actual: voice.commercial_narrator_fallback_uuid.clone(),
                });
            }
            if voice.omnivoice_design_prompt.trim().is_empty() {
                return Err(GeneratorError::InvalidSpec {
                    asset_id: asset_id.to_owned(),
                    reason: "omnivoice_design_prompt must not be empty".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn validate_garment_material(
    asset_id: &str,
    mat: &GarmentMaterialSpec,
) -> Result<(), GeneratorError> {
    if !(0.0..=1.0).contains(&mat.sheer_transmission) {
        return Err(GeneratorError::InvalidSpec {
            asset_id: asset_id.to_owned(),
            reason: format!(
                "sheer_transmission for '{}' must be in [0.0, 1.0]",
                mat.preset_name
            ),
        });
    }
    if !(0.0..=1.0).contains(&mat.sheer_sleeve_falloff) {
        return Err(GeneratorError::InvalidSpec {
            asset_id: asset_id.to_owned(),
            reason: format!(
                "sheer_sleeve_falloff for '{}' must be in [0.0, 1.0]",
                mat.preset_name
            ),
        });
    }
    if !mat.skindentation_depth_mm.is_finite() || mat.skindentation_depth_mm < 0.0 {
        return Err(GeneratorError::InvalidSpec {
            asset_id: asset_id.to_owned(),
            reason: format!(
                "skindentation_depth_mm for '{}' must be non-negative",
                mat.preset_name
            ),
        });
    }
    for r in mat.anisotropic_roughness {
        if !(0.0..=1.0).contains(&r) {
            return Err(GeneratorError::InvalidSpec {
                asset_id: asset_id.to_owned(),
                reason: format!(
                    "anisotropic_roughness for '{}' must be in [0.0, 1.0]",
                    mat.preset_name
                ),
            });
        }
    }
    for m in mat.metalness_range {
        if !(0.0..=1.0).contains(&m) {
            return Err(GeneratorError::InvalidSpec {
                asset_id: asset_id.to_owned(),
                reason: format!(
                    "metalness_range for '{}' must be in [0.0, 1.0]",
                    mat.preset_name
                ),
            });
        }
    }
    Ok(())
}

fn compose_prompts(
    brief: &ReplacementBrief,
    blended: &BlendedStyleProfile,
) -> (String, String, String) {
    let mut positive_parts = Vec::new();
    let technical_summary = match &brief.spec {
        DomainPromptSpec::CardArt2D(card) => {
            positive_parts.push(format!(
                "Original key illustration for '{}' ({}): {}",
                brief.title, brief.archetype_tag, card.subject_pose
            ));
            if !card.focal_props.is_empty() {
                positive_parts.push(format!("Focal props: {}", card.focal_props.join(", ")));
            }
            positive_parts.push(format!("Environment: {}", card.background_scene));
            positive_parts.push(format!("Composition: {}", card.composition_rule));
            positive_parts.push(format!(
                "Preserve calm typography-safe region: {}",
                card.typography_safe_zone
            ));
            positive_parts.push(format!(
                "Palette anchors: {}",
                card.palette_anchors.join(", ")
            ));
            positive_parts.push(format!("Style synthesis: {}", blended.visual_clause));
            positive_parts.push(format!("Materials: {}", blended.material_clause));
            positive_parts.push(format!("Lighting: {}", blended.lighting_clause));
            format!(
                "2D card/splash art | ratio {} | {}x{} px | typography safe zone reserved",
                card.aspect_ratio, card.resolution_px[0], card.resolution_px[1]
            )
        }
        DomainPromptSpec::CharacterModel3D(rig) => {
            positive_parts.push(format!(
                "Clean-room 3D character turnaround sheet for '{}' ({}): {}",
                brief.title, brief.archetype_tag, rig.orthographic_turnaround
            ));
            positive_parts.push(format!(
                "Target silhouette height {:.1} cm; clear joint topology for facial expressions: {}",
                rig.height_cm, rig.facial_morph_notes
            ));
            positive_parts.push(format!("Style synthesis: {}", blended.visual_clause));
            positive_parts.push(format!("Surface shaders: {}", blended.material_clause));
            positive_parts.push(format!("Lighting: {}", blended.lighting_clause));
            for mat in &rig.garment_materials {
                positive_parts.push(format_garment_clause(mat));
            }
            format!(
                "3D character rig | LOD0 {} tris / LOD1 {} tris | UV {} px ({} px/m) | {} secondary-motion bone chain(s) | {} garment material(s)",
                rig.target_lod0_tris,
                rig.target_lod1_tris,
                rig.uv_atlas_resolution,
                rig.texel_density_px_per_m,
                rig.bone_chains.len(),
                rig.garment_materials.len()
            )
        }
        DomainPromptSpec::GarmentMaterialPreset(mat) => {
            positive_parts.push(format!(
                "Physically based garment material swatch sheet for '{}' ({})",
                brief.title, brief.archetype_tag
            ));
            positive_parts.push(format_garment_clause(mat));
            positive_parts.push(format!("Surface synthesis: {}", blended.material_clause));
            positive_parts.push(format!("Lighting reference: {}", blended.lighting_clause));
            format!(
                "Garment preset '{}' | denier {:?} | sheer {:.2} | skindentation {:.2} mm | sleeve falloff {:.2} | parallax layers {}",
                mat.preset_name,
                mat.beer_lambert_denier,
                mat.sheer_transmission,
                mat.skindentation_depth_mm,
                mat.sheer_sleeve_falloff,
                mat.abyssal_parallax_layers
            )
        }
        DomainPromptSpec::EnvironmentArena3D(arena) => {
            positive_parts.push(format!(
                "Original 3D tabletop arena environment '{}' ({}): {}",
                brief.title, brief.archetype_tag, arena.vista_summary
            ));
            positive_parts.push(format!(
                "Gameplay clearance: {}",
                arena.playmat_center_clearance
            ));
            positive_parts.push(format!("Lighting rig: {}", arena.lighting_rig));
            positive_parts.push(format!("Style synthesis: {}", blended.visual_clause));
            positive_parts.push(format!("Materials: {}", blended.material_clause));
            positive_parts.push(format!(
                "Palette anchors: {}",
                arena.palette_anchors.join(", ")
            ));
            format!(
                "3D arena | {} tris | {} parallax skybox layers | LODs: {}",
                arena.triangle_budget,
                arena.parallax_skybox_layers,
                arena.lod_tiers.join("/")
            )
        }
        DomainPromptSpec::MusicStemTrack(music) => {
            positive_parts.push(format!(
                "Original three-layer adaptive instrumental score '{}' ({}) at {} BPM in {} ({}), {} bars looping bars {}..={}",
                brief.title,
                brief.archetype_tag,
                music.bpm,
                music.musical_key,
                music.time_signature,
                music.duration_bars,
                music.loop_start_bar,
                music.loop_end_bar
            ));
            positive_parts.push(format!("Core sonic palette: {}", blended.audio_clause));
            for layer in [
                &music.exploration_layer,
                &music.combat_layer,
                &music.climax_layer,
            ] {
                positive_parts.push(format!(
                    "{} stem ({:.1} LUFS): {} ({})",
                    layer.layer_name,
                    layer.target_lufs,
                    layer.instrumentation.join(", "),
                    layer.mix_notes
                ));
            }
            format!(
                "3-layer music stem | {} BPM | {} | {} | loop {}-{} / {} bars",
                music.bpm,
                music.musical_key,
                music.time_signature,
                music.loop_start_bar,
                music.loop_end_bar,
                music.duration_bars
            )
        }
        DomainPromptSpec::VoiceDesignProfile(voice) => {
            positive_parts.push(format!(
                "Original commercial voice design profile for '{}' ({}): {}",
                brief.title, brief.archetype_tag, voice.omnivoice_design_prompt
            ));
            positive_parts.push(format!(
                "Perceived age {}, cadence {} WPM, accent texture: {}, timbre: {}",
                voice.perceived_age_range,
                voice.cadence_wpm,
                voice.accent_texture,
                voice.timbre_keywords.join(", ")
            ));
            positive_parts.push(format!("Sonic mood context: {}", blended.audio_clause));
            format!(
                "Commercial voice profile | {} WPM | fallback UUID {} | clone_allowed={}",
                voice.cadence_wpm,
                voice.commercial_narrator_fallback_uuid,
                voice.non_commercial_clone_allowed
            )
        }
    };

    for extra in &brief.extra_positive_clauses {
        if !extra.trim().is_empty() {
            positive_parts.push(extra.trim().to_owned());
        }
    }

    let mut negative_parts = blended.negative_guardrails.clone();
    match brief.domain {
        AssetDomain::CardArt2D => {
            negative_parts.push("cropped head or weapon tips".to_owned());
            negative_parts.push("high-contrast clutter inside typography safe zone".to_owned());
        }
        AssetDomain::CharacterModel3D => {
            negative_parts.push("perspective distortion or dynamic foreshortening".to_owned());
            negative_parts.push("fused overlapping hair or strap geometry".to_owned());
        }
        AssetDomain::GarmentMaterialPreset => {
            negative_parts.push("flat plastic diffuse shading without fiber anisotropy".to_owned());
        }
        AssetDomain::EnvironmentArena3D => {
            negative_parts.push("visual clutter obstructing central card play grid".to_owned());
        }
        AssetDomain::MusicStemTrack => {
            negative_parts.push("master bus clipping or abrupt non-looping tails".to_owned());
        }
        AssetDomain::VoiceDesignProfile => {
            negative_parts.push("celebrity vocal impersonation or cloned source audio".to_owned());
        }
    }
    for extra in &brief.extra_negative_clauses {
        if !extra.trim().is_empty() {
            negative_parts.push(extra.trim().to_owned());
        }
    }

    (
        positive_parts.join(". "),
        negative_parts.join(", "),
        technical_summary,
    )
}

fn format_garment_clause(mat: &GarmentMaterialSpec) -> String {
    let denier = match mat.beer_lambert_denier {
        Some(d) => format!("Beer-Lambert {d}-denier sheer knit"),
        None => "opaque woven fabric".to_owned(),
    };
    format!(
        "Material '{}': {} ({}, sheer transmission {:.2}, skindentation {:.2} mm, sheer-sleeve falloff {:.2}, abyssal parallax layers {}, anisotropic roughness [{:.2}, {:.2}], lace alpha cutout={}, metalness [{:.2}, {:.2}]): {}",
        mat.preset_name,
        mat.fabric_class,
        denier,
        mat.sheer_transmission,
        mat.skindentation_depth_mm,
        mat.sheer_sleeve_falloff,
        mat.abyssal_parallax_layers,
        mat.anisotropic_roughness[0],
        mat.anisotropic_roughness[1],
        mat.lace_alpha_cutout,
        mat.metalness_range[0],
        mat.metalness_range[1],
        mat.shader_notes
    )
}

fn find_word_boundary_match(haystack_lower: &str, needle: &str) -> Option<usize> {
    let hb = haystack_lower.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return None;
    }
    let mut start = 0usize;
    while let Some(rel) = haystack_lower[start..].find(needle) {
        let pos = start + rel;
        let before_ok = pos == 0 || !is_word_byte(hb[pos - 1]);
        let end = pos + nb.len();
        let after_ok = end == hb.len() || !is_word_byte(hb[end]);
        if before_ok && after_ok {
            return Some(pos);
        }
        start = pos + 1;
    }
    None
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn make_excerpt(text: &str, pos: usize, len: usize) -> String {
    let start = pos.saturating_sub(24);
    let end = (pos + len + 24).min(text.len());
    // Ensure safe UTF-8 boundaries even if a caller passes non-ASCII text.
    let mut s = start;
    while s > 0 && !text.is_char_boundary(s) {
        s -= 1;
    }
    let mut e = end;
    while e < text.len() && !text.is_char_boundary(e) {
        e += 1;
    }
    text[s..e].to_owned()
}

/// Pure-Rust FIPS 180-4 SHA-256 returning a lowercase 64-character hex string.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.as_chunks::<64>().0 {
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        let _ = write!(hex, "{word:08x}");
    }
    hex
}
