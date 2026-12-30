#![forbid(unsafe_code)]
//! Clean-room astral/celestial card-art regeneration prompt planner.
//!
//! Converts locally cached reference card entries (metadata, color identity,
//! type line, oracle keywords, reference SHA-256 digest, and composition notes)
//! into deterministic img2img / style-transfer briefs aligned with cosmic path
//! visual archetypes while strictly passing [`lint_text_clean_room`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::generator::lint_text_clean_room;
use crate::lifecycle::is_valid_sha256_hex;

/// Schema version for [`HsrCardArtBatchPlan`].
pub const HSR_CARD_ART_PLAN_SCHEMA_VERSION: u32 = 1;

/// Origin tag stamped on every planned clean-room regeneration output key.
pub const HSR_AI_GENERATED_ORIGIN_TAG: &str = "hsr_ai_generated";

/// Default img2img composition preservation strength (`0.68`).
pub const DEFAULT_COMPOSITION_PRESERVATION_STRENGTH: f32 = 0.68;

/// Errors returned while validating inputs or linting generated card-art prompts.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HsrCardArtForgeError {
    /// Required identifier or metadata field was empty.
    #[error("field '{field}' must not be empty")]
    EmptyField {
        /// Name of the missing field.
        field: &'static str,
    },
    /// Reference SHA-256 digest failed lowercase 64-hex validation.
    #[error("invalid reference SHA-256 digest '{value}'")]
    InvalidReferenceSha256 {
        /// Rejected digest string.
        value: String,
    },
    /// Field contained non-ASCII characters.
    #[error("field '{field}' must contain pure ASCII only")]
    NonAsciiField {
        /// Name of the offending field.
        field: &'static str,
    },
    /// Generated prompt failed clean-room trademark/spoiler linting.
    #[error("clean-room lint violation in job '{job_id}': {detail}")]
    CleanRoomLintFailed {
        /// Job identifier that triggered the violation.
        job_id: String,
        /// Lint failure summary.
        detail: String,
    },
}

/// Five-color plus colorless identity tags mapped to celestial path archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColorTag {
    /// White -> Preservation / Bastion Citadel motif.
    W,
    /// Blue -> Erudition / Astral Observatory motif.
    U,
    /// Black -> Nihility / Event Horizon motif.
    B,
    /// Red -> Destruction / Solar Forge motif.
    R,
    /// Green -> Abundance / Celestial Arbor motif.
    G,
    /// Colorless -> Trailblaze / Starlight Rail motif.
    C,
}

impl ManaColorTag {
    /// Stable lowercase single-letter code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::W => "w",
            Self::U => "u",
            Self::B => "b",
            Self::R => "r",
            Self::G => "g",
            Self::C => "c",
        }
    }
}

/// Trademark-free cosmic visual motif mapped from a [`ManaColorTag`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmicPathMotif {
    /// Source mana color tag.
    pub color: ManaColorTag,
    /// Clean-room path visual archetype label.
    pub path_archetype: String,
    /// Clean-room cosmic symbol motif.
    pub cosmic_symbol: String,
    /// World environment setting descriptor.
    pub world_setting: String,
    /// Primary palette hex accents.
    pub palette_hex: Vec<String>,
    /// Lighting atmosphere cue.
    pub lighting_mood: String,
    /// Tactile material rendering cues.
    pub material_cues: String,
}

/// Returns the deterministic clean-room celestial visual motif for `color`.
#[must_use]
pub fn cosmic_motif_for_color(color: ManaColorTag) -> CosmicPathMotif {
    match color {
        ManaColorTag::W => CosmicPathMotif {
            color,
            path_archetype: "Preservation Bastion".to_owned(),
            cosmic_symbol: "Amber Aegis Crest".to_owned(),
            world_setting: "frosted granite citadel ringed by brass lantern arches".to_owned(),
            palette_hex: vec![
                "#F2E6C9".to_owned(),
                "#D4A857".to_owned(),
                "#8FA8C8".to_owned(),
            ],
            lighting_mood: "crisp dawn rim-light through falling snowdust".to_owned(),
            material_cues: "brushed gilded steel, frosted marble relief, wool cloak trim"
                .to_owned(),
        },
        ManaColorTag::U => CosmicPathMotif {
            color,
            path_archetype: "Erudition Observatory".to_owned(),
            cosmic_symbol: "Celestial Astrolabe Eye".to_owned(),
            world_setting: "orbital brass library suspended inside a cerulean nebula".to_owned(),
            palette_hex: vec![
                "#2D6CB4".to_owned(),
                "#7AD0F5".to_owned(),
                "#E0C070".to_owned(),
            ],
            lighting_mood: "cool volumetric starlight refracted through crystal prisms".to_owned(),
            material_cues: "anodized sapphire glass, clockwork brass gears, holographic glyphs"
                .to_owned(),
        },
        ManaColorTag::B => CosmicPathMotif {
            color,
            path_archetype: "Nihility Horizon".to_owned(),
            cosmic_symbol: "Abyssal Eclipse Ring".to_owned(),
            world_setting: "quiet obsidian atrium overlooking a violet gravitational void"
                .to_owned(),
            palette_hex: vec![
                "#1B1528".to_owned(),
                "#7B4BB7".to_owned(),
                "#C78BF0".to_owned(),
            ],
            lighting_mood: "high-contrast lunar backlight with magenta caustic haze".to_owned(),
            material_cues: "velvet brocade, smoked obsidian facets, sheer dark silk weave"
                .to_owned(),
        },
        ManaColorTag::R => CosmicPathMotif {
            color,
            path_archetype: "Destruction Forge".to_owned(),
            cosmic_symbol: "Shattered Solar Anvil".to_owned(),
            world_setting: "industrial molten foundry beneath fractured iron sky-bridges"
                .to_owned(),
            palette_hex: vec![
                "#9E1F2A".to_owned(),
                "#F06A32".to_owned(),
                "#FFD37A".to_owned(),
            ],
            lighting_mood: "incandescent ember uplight cutting through drifting ash".to_owned(),
            material_cues: "scorched titanium plates, glowing plasma seams, matte soot cloth"
                .to_owned(),
        },
        ManaColorTag::G => CosmicPathMotif {
            color,
            path_archetype: "Abundance Arbor".to_owned(),
            cosmic_symbol: "Jade Blossom Seal".to_owned(),
            world_setting: "terraced porcelain garden wrapped in bioluminescent canopy roots"
                .to_owned(),
            palette_hex: vec![
                "#1E6B52".to_owned(),
                "#62D1A0".to_owned(),
                "#F6DC9C".to_owned(),
            ],
            lighting_mood: "warm dappled sunlight filtered through floating pollen motes"
                .to_owned(),
            material_cues: "translucent nephrite jade, lacquered cedar wood, embroidered silk"
                .to_owned(),
        },
        ManaColorTag::C => CosmicPathMotif {
            color,
            path_archetype: "Wayfarer Rail".to_owned(),
            cosmic_symbol: "Silver Compass Arc".to_owned(),
            world_setting: "sleeper-car observation deck gliding above sunlit silver tracks"
                .to_owned(),
            palette_hex: vec![
                "#C9D2DC".to_owned(),
                "#8C98A8".to_owned(),
                "#E8BE68".to_owned(),
            ],
            lighting_mood: "clean atmospheric twilight with subtle prism lens flare".to_owned(),
            material_cues: "riveted chrome trim, bevelled clear quartz, polished slate".to_owned(),
        },
    }
}

/// Reference card metadata exported from a local card-art database cache entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtReferenceInput {
    /// Normalized lowercase ASCII card name (matches `CardArtCacheKey::card_name_norm`).
    pub card_name_norm: String,
    /// Lowercase set code.
    pub set_code: String,
    /// Collector number string.
    pub collector_number: String,
    /// Card face index (`0` front, `1` back).
    pub face_idx: u8,
    /// Resolution tier slug (`small`, `normal`, `large`, `art_crop`).
    pub resolution: String,
    /// Verified lowercase 64-char SHA-256 hex digest of the cached reference image.
    pub reference_sha256: String,
    /// Display card title used for visual archetype framing.
    pub display_name: String,
    /// Color identity tags (empty defaults to `ManaColorTag::C`).
    pub color_identity: Vec<ManaColorTag>,
    /// Card type line (e.g. `"Legendary Creature - Knight"`).
    pub type_line: String,
    /// Concise oracle keywords informing action/pose cues.
    pub oracle_keywords: Vec<String>,
    /// Optional silhouette/camera composition notes extracted from the reference.
    pub composition_notes: String,
}

/// Deterministic img2img / style-transfer regeneration job targeting `hsr_ai_generated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrCardArtRegenJob {
    /// Stable job identifier.
    pub job_id: String,
    /// Source cache key referencing the local `reference_downloaded` entry.
    pub source_cache_key: String,
    /// Source reference SHA-256 digest used for traceability.
    pub reference_sha256: String,
    /// Deterministic output cache key registered under `ArtOrigin::HsrAiGenerated`.
    pub output_cache_key: String,
    /// Output origin slug (always `"hsr_ai_generated"`).
    pub output_origin: String,
    /// Positive style-transfer prompt (verified clean-room).
    pub positive_prompt: String,
    /// Negative prompt forbidding text watermarks, frames, and low-quality artifacts.
    pub negative_prompt: String,
    /// Composition preservation strength in `[0.2, 0.95]`.
    pub composition_preservation_strength: f32,
    /// Transfer mode identifier (`"img2img_composition_lock"`).
    pub style_transfer_mode: String,
    /// Mapped clean-room cosmic path motifs derived from `color_identity`.
    pub path_motifs: Vec<CosmicPathMotif>,
    /// Deterministic 64-bit generation seed derived via FNV-1a.
    pub recommended_seed: u64,
    /// Verified clean-room lint pass flag.
    pub clean_room_lint_ok: bool,
}

/// Registration record linking a planned output key to `ArtOrigin::HsrAiGenerated`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredHsrArtRecord {
    /// Planned output storage key.
    pub output_cache_key: String,
    /// Origin tag (`"hsr_ai_generated"`).
    pub origin_tag: String,
    /// Source reference SHA-256 digest.
    pub reference_sha256: String,
    /// Job identifier producing this asset.
    pub job_id: String,
}

/// Batch plan grouping multiple clean-room HSR card-art regeneration jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrCardArtBatchPlan {
    /// Schema version (`HSR_CARD_ART_PLAN_SCHEMA_VERSION == 1`).
    pub schema_version: u32,
    /// Caller-supplied batch identifier.
    pub batch_id: String,
    /// Total planned jobs.
    pub total_jobs: usize,
    /// Count of jobs that passed `lint_text_clean_room`.
    pub clean_room_pass_count: usize,
    /// Ordered regeneration jobs sorted by `output_cache_key`.
    pub jobs: Vec<HsrCardArtRegenJob>,
    /// Deterministic output key registry stubs tagged `hsr_ai_generated`.
    pub registered_outputs: Vec<RegisteredHsrArtRecord>,
}

fn fnv1a_seed(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn check_non_empty_ascii(field: &'static str, value: &str) -> Result<(), HsrCardArtForgeError> {
    if value.trim().is_empty() {
        return Err(HsrCardArtForgeError::EmptyField { field });
    }
    if !value.is_ascii() {
        return Err(HsrCardArtForgeError::NonAsciiField { field });
    }
    Ok(())
}

/// Builds a single clean-room HSR-styled card-art regeneration prompt job.
pub fn plan_hsr_card_art_regen_job(
    input: &CardArtReferenceInput,
) -> Result<HsrCardArtRegenJob, HsrCardArtForgeError> {
    check_non_empty_ascii("card_name_norm", &input.card_name_norm)?;
    check_non_empty_ascii("set_code", &input.set_code)?;
    check_non_empty_ascii("collector_number", &input.collector_number)?;
    check_non_empty_ascii("resolution", &input.resolution)?;
    check_non_empty_ascii("display_name", &input.display_name)?;
    check_non_empty_ascii("type_line", &input.type_line)?;

    if !is_valid_sha256_hex(&input.reference_sha256) {
        return Err(HsrCardArtForgeError::InvalidReferenceSha256 {
            value: input.reference_sha256.clone(),
        });
    }
    if !input.composition_notes.is_ascii() {
        return Err(HsrCardArtForgeError::NonAsciiField {
            field: "composition_notes",
        });
    }

    let mut colors = if input.color_identity.is_empty() {
        vec![ManaColorTag::C]
    } else {
        input.color_identity.clone()
    };
    colors.sort();
    colors.dedup();

    let path_motifs: Vec<CosmicPathMotif> =
        colors.into_iter().map(cosmic_motif_for_color).collect();

    let primary = &path_motifs[0];
    let motif_names: Vec<&str> = path_motifs
        .iter()
        .map(|m| m.path_archetype.as_str())
        .collect();
    let keyword_cues = if input.oracle_keywords.is_empty() {
        "balanced heroic stance".to_owned()
    } else {
        input.oracle_keywords.join(", ")
    };
    let composition_clause = if input.composition_notes.trim().is_empty() {
        "preserve original focal silhouette, camera elevation, and rule-of-thirds balance"
            .to_owned()
    } else {
        format!("preserve composition: {}", input.composition_notes.trim())
    };

    let source_cache_key = format!(
        "{}|{}|{}|f{}|{}",
        input.card_name_norm.trim().to_ascii_lowercase(),
        input.set_code.trim().to_ascii_lowercase(),
        input.collector_number.trim().to_ascii_lowercase(),
        input.face_idx,
        input.resolution.trim().to_ascii_lowercase()
    );
    let output_cache_key = format!("{source_cache_key}|{HSR_AI_GENERATED_ORIGIN_TAG}");
    let job_id = format!(
        "regen-{}-{}-f{}-{}",
        input.set_code.trim().to_ascii_lowercase(),
        input.collector_number.trim().to_ascii_lowercase(),
        input.face_idx,
        &input.reference_sha256[..12]
    );

    let positive_prompt = format!(
        "Clean-room sci-fantasy digital painting, cosmic anime-painterly brushwork, subject: {} ({}), action cues: {}, path motifs: [{}], setting: {}, symbol accent: {}, lighting: {}, materials: {}, palette: {}, {}; crisp focal readability for tabletop card frame.",
        input.display_name.trim(),
        input.type_line.trim(),
        keyword_cues,
        motif_names.join(" + "),
        primary.world_setting,
        primary.cosmic_symbol,
        primary.lighting_mood,
        primary.material_cues,
        primary.palette_hex.join(", "),
        composition_clause,
    );
    let negative_prompt = "text overlay, watermark, signature, card border, mana symbols, low-resolution blur, extra limbs, cropped focal head, photorealistic stock collage".to_owned();

    let mut violations = lint_text_clean_room("positive_prompt", &positive_prompt);
    violations.extend(lint_text_clean_room("negative_prompt", &negative_prompt));
    if !violations.is_empty() {
        let first = &violations[0];
        return Err(HsrCardArtForgeError::CleanRoomLintFailed {
            job_id,
            detail: format!("blocked term '{}' in {}", first.matched_term, first.field),
        });
    }

    let seed_material = format!("{output_cache_key}:{}", input.reference_sha256);
    let recommended_seed = fnv1a_seed(&seed_material);

    Ok(HsrCardArtRegenJob {
        job_id,
        source_cache_key,
        reference_sha256: input.reference_sha256.clone(),
        output_cache_key,
        output_origin: HSR_AI_GENERATED_ORIGIN_TAG.to_owned(),
        positive_prompt,
        negative_prompt,
        composition_preservation_strength: DEFAULT_COMPOSITION_PRESERVATION_STRENGTH,
        style_transfer_mode: "img2img_composition_lock".to_owned(),
        path_motifs,
        recommended_seed,
        clean_room_lint_ok: true,
    })
}

/// Plans a deterministically sorted batch of clean-room HSR card-art regeneration jobs.
pub fn plan_hsr_card_art_batch(
    inputs: &[CardArtReferenceInput],
    batch_id: &str,
) -> Result<HsrCardArtBatchPlan, HsrCardArtForgeError> {
    check_non_empty_ascii("batch_id", batch_id)?;

    let mut jobs = Vec::with_capacity(inputs.len());
    for input in inputs {
        jobs.push(plan_hsr_card_art_regen_job(input)?);
    }
    jobs.sort_by(|a, b| a.output_cache_key.cmp(&b.output_cache_key));

    let clean_room_pass_count = jobs.iter().filter(|job| job.clean_room_lint_ok).count();
    let registered_outputs = jobs
        .iter()
        .map(|job| RegisteredHsrArtRecord {
            output_cache_key: job.output_cache_key.clone(),
            origin_tag: job.output_origin.clone(),
            reference_sha256: job.reference_sha256.clone(),
            job_id: job.job_id.clone(),
        })
        .collect();

    Ok(HsrCardArtBatchPlan {
        schema_version: HSR_CARD_ART_PLAN_SCHEMA_VERSION,
        batch_id: batch_id.trim().to_owned(),
        total_jobs: jobs.len(),
        clean_room_pass_count,
        jobs,
        registered_outputs,
    })
}
