//! Original clean-room replacement asset prompt pack for
//! `DistributionProfile::Commercial` releases spanning 3D character silhouettes,
//! hosiery/garter/skindentation/rain-wetness shader specs, original orchestral/electronic
//! music themes, and GemCAD/Intaglio/Reverse-Intaglio optical card art.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, deterministic, zero
//! trademarked or infringing names, and strictly pure ASCII.

use ef_core::digest::fnv1a_64;
use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, contains_gated_spoiler};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::generator::{COMMERCIAL_NARRATOR_FALLBACK_UUID, lint_text_clean_room};

/// Strict maximum character length permitted for each replacement prompt string.
pub const MAX_REPLACEMENT_PROMPT_CHARS: usize = 360;

/// Domains covered by the commercial clean-room replacement asset prompt pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementAssetCategory {
    /// Original 3D character silhouette and rig brief.
    CharacterSilhouette3d,
    /// Physically based surface shader reference (hosiery, garter, skindentation, wetness).
    MaterialShaderSpec,
    /// Original orchestral and electronic hybrid music theme stem brief.
    OriginalMusicTheme,
    /// Optical GemCAD, Intaglio, Reverse-Intaglio, and Essex-Crystal card art brief.
    GemCadIntaglioCardArt,
}

/// Commercial clearance flags shared between runtime verification and Kani proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialReplacementFlags {
    pub commercial_safe: bool,
    pub non_commercial_only: bool,
}

impl CommercialReplacementFlags {
    /// Canonical cleared commercial flags (`commercial_safe = true, non_commercial_only = false`).
    #[must_use]
    pub const fn cleared() -> Self {
        Self {
            commercial_safe: true,
            non_commercial_only: false,
        }
    }
}

/// Pure fail-closed commercial permission predicate shared with Kani proofs.
#[must_use]
pub const fn is_entry_commercial_permitted(
    commercial_safe: bool,
    non_commercial_only: bool,
) -> bool {
    commercial_safe && !non_commercial_only
}

/// Pure prompt character-length ceiling kernel shared with Kani proofs.
#[must_use]
pub const fn bounded_char_len(len_in: usize, cap: usize) -> usize {
    if len_in > cap { cap } else { len_in }
}

/// Single clean-room replacement prompt entry eligible for commercial shipping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialReplacementEntry {
    pub prompt_id: String,
    pub category: ReplacementAssetCategory,
    pub title: String,
    pub prompt_text: String,
    pub flags: CommercialReplacementFlags,
    pub narrator_fallback_uuid: String,
}

/// Complete deterministic commercial replacement prompt pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialReplacementPack {
    pub pack_id: String,
    pub max_prompt_chars: usize,
    pub entries: Vec<CommercialReplacementEntry>,
    pub all_commercial_safe: bool,
    pub pack_digest_hex: String,
}

/// Validation errors emitted by [`verify_commercial_replacement_pack`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReplacementPackError {
    /// An entry failed commercial clearance flags.
    #[error("entry '{prompt_id}' is not commercially cleared")]
    NotCommercialSafe { prompt_id: String },
    /// An entry prompt was empty or exceeded [`MAX_REPLACEMENT_PROMPT_CHARS`].
    #[error("entry '{prompt_id}' prompt length {len} outside 1..={max}")]
    InvalidPromptLength {
        prompt_id: String,
        len: usize,
        max: usize,
    },
    /// An entry triggered the trademark/clean-room linter.
    #[error("entry '{prompt_id}' failed clean-room lint ({count} violation(s))")]
    CleanRoomViolation { prompt_id: String, count: usize },
    /// An entry leaked a pre-Book-5A gated spoiler token.
    #[error("entry '{prompt_id}' triggered pre-Book-5A spoiler firewall")]
    SpoilerViolation { prompt_id: String },
    /// An entry lacked the canonical commercial fallback narrator UUID.
    #[error("entry '{prompt_id}' missing canonical narrator fallback UUID")]
    MissingFallbackUuid { prompt_id: String },
    /// An entry title or prompt contained non-ASCII or control characters.
    #[error("entry '{prompt_id}' must contain strictly printable ASCII bytes")]
    InvalidAscii { prompt_id: String },
}

fn entry(
    prompt_id: &str,
    category: ReplacementAssetCategory,
    title: &str,
    prompt_text: &str,
) -> CommercialReplacementEntry {
    CommercialReplacementEntry {
        prompt_id: prompt_id.to_owned(),
        category,
        title: title.to_owned(),
        prompt_text: prompt_text.to_owned(),
        flags: CommercialReplacementFlags::cleared(),
        narrator_fallback_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
    }
}

/// Builds the 12-entry clean-room commercial replacement prompt pack spanning
/// 3D silhouettes, hosiery/garter/wetness shaders, original music, and Intaglio card art.
#[must_use]
pub fn build_commercial_replacement_pack() -> CommercialReplacementPack {
    let entries = vec![
        // 3D Character Silhouettes
        entry(
            "repl.3d.frost_warden",
            ReplacementAssetCategory::CharacterSilhouette3d,
            "Icebound Citadel Warden",
            "Original stylized sci-fantasy commander bust and full silhouette, tailored winter-slate greatcoat with brushed brass clasps, geometric crest cape, crisp cel-shaded folds, neutral A-pose rig, clean PBR roughness separation, zero third-party logos.",
        ),
        entry(
            "repl.3d.clockwork_artificer",
            ReplacementAssetCategory::CharacterSilhouette3d,
            "Velvet Clockwork Artificer",
            "Original high-contrast salon inventor silhouette, asymmetrical burgundy coat with articulated filigree cufflinks, pleated skirt panels for secondary cloth solver, hair cards with anisotropic highlight ribbon, neutral studio T-pose, clean topology.",
        ),
        entry(
            "repl.3d.void_duelist",
            ReplacementAssetCategory::CharacterSilhouette3d,
            "Void-Tide Astral Duelist",
            "Original cosmic fencer silhouette, midnight-indigo lamellar bodice with silver piping, tapered sash ribbon for spring-bone dynamics, sculptural faceted gauntlet holding an energy saber, balanced stylized proportions, clean quad UV layout.",
        ),
        // Material Shader Specs
        entry(
            "repl.shader.hosiery_bsdf",
            ReplacementAssetCategory::MaterialShaderSpec,
            "Micro-Weave Sheer & Opaque Hosiery BSDF",
            "Dual-lobe anisotropic knit shader supporting sheer denier gradient, fishnet alpha cutout, and opaque velvet tiers; grazing-angle Fresnel tint shift driven by weave tension UV, subtle skin subsurface bleed-through, deterministic tileable micro-normal map.",
        ),
        entry(
            "repl.shader.garter_skindentation",
            ReplacementAssetCategory::MaterialShaderSpec,
            "Garter Tension & Skindentation Pressure Ring Shader",
            "Parametric strap contact solver outputting smooth inward vertex displacement ring and ambient occlusion crease beneath elastic garter bands, zero self-intersection clamps, clamped elastic normal tilt, subtle satin specular highlight along hardware clasps.",
        ),
        entry(
            "repl.shader.rain_wetness_rivulet",
            ReplacementAssetCategory::MaterialShaderSpec,
            "Rain Rivulet Normal-Flow & Cobblestone Wetness Shader",
            "Physical wetness ODE roughness darkening and clearcoat specular boost coupled to slope-aligned gravity rivulet normal-flow map, dynamic puddle masking in recessed seams, clamped dielectric IOR 1.33, reduced-motion safe lightning flash response.",
        ),
        // Original Music Themes
        entry(
            "repl.music.starlit_overture",
            ReplacementAssetCategory::OriginalMusicTheme,
            "Starlit Overture",
            "Original 96 BPM hybrid orchestral and analog-synth overture, sparse felt piano ostinato opening into wide soaring strings and warm brass swells, loop-safe 32-bar stems for calm duel and deckbuilder screens, clean stereo master at -14 LUFS.",
        ),
        entry(
            "repl.music.storm_gambit",
            ReplacementAssetCategory::OriginalMusicTheme,
            "Storm-Lit Gambit",
            "Original 132 BPM combat escalation cue, taut spiccato cellos, syncopated frame drums, subtle metallic synth pulses, seamless 4-bar stack-tension stinger stems and triumphant resolution cadence, commercially cleared original composition.",
        ),
        entry(
            "repl.music.quiet_sanctuary",
            ReplacementAssetCategory::OriginalMusicTheme,
            "Quiet Sanctuary",
            "Original 74 BPM ambient chamber piece for workshop and collection screens, intimate solo cello melody over soft harp harmonics and subtle glass-chime beds, gentle dynamic range avoiding ear fatigue during long sessions.",
        ),
        // GemCAD / Intaglio Card Art
        entry(
            "repl.art.round_brilliant_relic",
            ReplacementAssetCategory::GemCadIntaglioCardArt,
            "Round-Brilliant Faceted Relic",
            "Original high-contrast tabletop relic illustration framed inside a 57-facet round brilliant gemstone aperture, crisp internal fire and dispersion beams across ivory-gold starfield, clean geometric filigree border, zero copied iconography.",
        ),
        entry(
            "repl.art.reverse_pavilion_sovereign",
            ReplacementAssetCategory::GemCadIntaglioCardArt,
            "Reverse-Pavilion Engraved Sovereign",
            "Original luxury card plate featuring a reverse-intaglio cameo carved into the rear pavilion of a smoky-quartz cabochon, razor-sharp optical parallax rim lighting, matte obsidian ink framing with brushed champagne-foil accents.",
        ),
        entry(
            "repl.art.essex_crystal_crest",
            ReplacementAssetCategory::GemCadIntaglioCardArt,
            "Essex-Crystal Domed Astral Crest",
            "Original collector crest rendered inside a domed rock-crystal cabochon over layered silver enamel guilloche, deep internal shadow relief beneath an abstract compass-rose emblem, clean symmetrical heraldry ready for foil micro-mask printing.",
        ),
    ];

    let all_commercial_safe = entries.iter().all(|e| {
        is_entry_commercial_permitted(e.flags.commercial_safe, e.flags.non_commercial_only)
    });

    let mut payload = String::new();
    payload.push_str("commercial_replacement_pack_v1");
    for e in &entries {
        payload.push('|');
        payload.push_str(&e.prompt_id);
        payload.push(':');
        payload.push_str(&e.prompt_text);
    }
    let pack_digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));

    CommercialReplacementPack {
        pack_id: "commercial_replacement_pack_v1".to_owned(),
        max_prompt_chars: MAX_REPLACEMENT_PROMPT_CHARS,
        entries,
        all_commercial_safe,
        pack_digest_hex,
    }
}

/// Validates every entry in `pack` fail-closed against commercial clearance,
/// length caps, clean-room trademark lint, pre-Book-5A spoilers, and narrator fallback UUID.
pub fn verify_commercial_replacement_pack(
    pack: &CommercialReplacementPack,
) -> Result<(), ReplacementPackError> {
    let max_chars = pack.max_prompt_chars.min(MAX_REPLACEMENT_PROMPT_CHARS);
    for e in &pack.entries {
        if !is_entry_commercial_permitted(e.flags.commercial_safe, e.flags.non_commercial_only) {
            return Err(ReplacementPackError::NotCommercialSafe {
                prompt_id: e.prompt_id.clone(),
            });
        }
        let len = e.prompt_text.chars().count();
        if len == 0 || len > max_chars {
            return Err(ReplacementPackError::InvalidPromptLength {
                prompt_id: e.prompt_id.clone(),
                len,
                max: max_chars,
            });
        }
        if !e.prompt_text.bytes().all(|b| (0x20..=0x7e).contains(&b))
            || !e.title.bytes().all(|b| (0x20..=0x7e).contains(&b))
        {
            return Err(ReplacementPackError::InvalidAscii {
                prompt_id: e.prompt_id.clone(),
            });
        }
        let violations = lint_text_clean_room(&e.prompt_id, &e.prompt_text);
        if !violations.is_empty() {
            return Err(ReplacementPackError::CleanRoomViolation {
                prompt_id: e.prompt_id.clone(),
                count: violations.len(),
            });
        }
        if contains_gated_spoiler(&e.prompt_text, SPOILER_BOOK_5A_INDEX - 1)
            || contains_gated_spoiler(&e.title, SPOILER_BOOK_5A_INDEX - 1)
        {
            return Err(ReplacementPackError::SpoilerViolation {
                prompt_id: e.prompt_id.clone(),
            });
        }
        if e.narrator_fallback_uuid != COMMERCIAL_NARRATOR_FALLBACK_UUID {
            return Err(ReplacementPackError::MissingFallbackUuid {
                prompt_id: e.prompt_id.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): commercial permission holds iff
    /// `commercial_safe == true && non_commercial_only == false`, and cleared
    /// replacement flags always satisfy commercial permission.
    #[kani::proof]
    fn prove_commercial_entry_never_non_commercial() {
        let commercial_safe: bool = kani::any();
        let non_commercial_only: bool = kani::any();

        let permitted = is_entry_commercial_permitted(commercial_safe, non_commercial_only);
        assert!(permitted == (commercial_safe && !non_commercial_only));
        if non_commercial_only {
            assert!(!permitted);
        }

        let cleared = CommercialReplacementFlags::cleared();
        assert!(is_entry_commercial_permitted(
            cleared.commercial_safe,
            cleared.non_commercial_only
        ));
    }

    /// Harness 2 (zero-escape): bounded prompt character length never exceeds
    /// either `cap` or `len_in`.
    #[kani::proof]
    fn prove_prompt_length_clamped_within_cap() {
        let len_in: usize = kani::any();
        let cap: usize = kani::any();

        let clamped = bounded_char_len(len_in, cap);
        assert!(clamped <= cap);
        assert!(clamped <= len_in);
    }
}
