//! Deterministic manifest and strict SVG hygiene validator for the 12-asset
//! clean-room kinetic menu and GUI vector art pack under `assets/ui/kinetic/`.
//!
//! Zero floating-point math, zero `unsafe`, zero `HashMap`/`HashSet`, zero
//! wall-clock/RNG access, `wasm32`-clean, and strictly pure ASCII. Reuses
//! `crate::fnv1a_64` (`ef_core::digest::fnv1a_64`).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;

/// Relative directory containing the 12 checked-in kinetic menu SVG assets.
pub const KINETIC_MENU_ART_DIR: &str = "assets/ui/kinetic";

/// Expected asset count in the kinetic menu vector art pack.
pub const KINETIC_MENU_ASSET_COUNT: usize = 12;

/// Maximum permitted byte size per checked-in kinetic menu SVG file.
pub const MAX_KINETIC_SVG_BYTES: usize = 16_384;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const KINETIC_MENU_ART_KANI_HARNESS_COUNT: usize = 2;

/// Visual archetype family for each kinetic GUI vector asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticArtStyle {
    /// Sharp crimson/obsidian/ivory/gold diagonal slash geometry.
    KineticSlash,
    /// Symmetric gilded filigree framing.
    OrnamentalFiligree,
    /// Tilted multi-layer die-cut sticker-burst geometry.
    StickerBurst,
}

/// Stable identifier for each of the 12 kinetic menu SVG assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticMenuAssetId {
    P5StarburstBackdrop,
    P5SlashDivider,
    P5CalloutBadge,
    P5CommanderCrest,
    P5DeckbuilderEmblem,
    P5LapidaryGemCrest,
    P5RoguelikeSkullCrown,
    P5SettingsGearShard,
    P5AutopassBolt,
    P5ManaWheelPentagon,
    MetaphorFiligreeFrame,
    ZzzStickerBurstTag,
}

impl KineticMenuAssetId {
    /// Canonical list of all 12 kinetic menu SVG assets.
    pub const ALL: [Self; KINETIC_MENU_ASSET_COUNT] = [
        Self::P5StarburstBackdrop,
        Self::P5SlashDivider,
        Self::P5CalloutBadge,
        Self::P5CommanderCrest,
        Self::P5DeckbuilderEmblem,
        Self::P5LapidaryGemCrest,
        Self::P5RoguelikeSkullCrown,
        Self::P5SettingsGearShard,
        Self::P5AutopassBolt,
        Self::P5ManaWheelPentagon,
        Self::MetaphorFiligreeFrame,
        Self::ZzzStickerBurstTag,
    ];

    /// Filename under [`KINETIC_MENU_ART_DIR`].
    #[must_use]
    pub const fn filename(self) -> &'static str {
        match self {
            Self::P5StarburstBackdrop => "p5_starburst_backdrop.svg",
            Self::P5SlashDivider => "p5_slash_divider.svg",
            Self::P5CalloutBadge => "p5_callout_badge.svg",
            Self::P5CommanderCrest => "p5_commander_crest.svg",
            Self::P5DeckbuilderEmblem => "p5_deckbuilder_emblem.svg",
            Self::P5LapidaryGemCrest => "p5_lapidary_gem_crest.svg",
            Self::P5RoguelikeSkullCrown => "p5_roguelike_skull_crown.svg",
            Self::P5SettingsGearShard => "p5_settings_gear_shard.svg",
            Self::P5AutopassBolt => "p5_autopass_bolt.svg",
            Self::P5ManaWheelPentagon => "p5_mana_wheel_pentagon.svg",
            Self::MetaphorFiligreeFrame => "metaphor_filigree_frame.svg",
            Self::ZzzStickerBurstTag => "zzz_sticker_burst_tag.svg",
        }
    }

    /// Style archetype family for this asset.
    #[must_use]
    pub const fn style(self) -> KineticArtStyle {
        match self {
            Self::MetaphorFiligreeFrame => KineticArtStyle::OrnamentalFiligree,
            Self::ZzzStickerBurstTag => KineticArtStyle::StickerBurst,
            Self::P5StarburstBackdrop
            | Self::P5SlashDivider
            | Self::P5CalloutBadge
            | Self::P5CommanderCrest
            | Self::P5DeckbuilderEmblem
            | Self::P5LapidaryGemCrest
            | Self::P5RoguelikeSkullCrown
            | Self::P5SettingsGearShard
            | Self::P5AutopassBolt
            | Self::P5ManaWheelPentagon => KineticArtStyle::KineticSlash,
        }
    }

    /// Expected `viewBox` `(width, height)` for this asset.
    #[must_use]
    pub const fn expected_viewbox(self) -> (u32, u32) {
        match self {
            Self::P5StarburstBackdrop => (800, 450),
            Self::P5SlashDivider => (640, 80),
            Self::P5CalloutBadge => (280, 96),
            Self::MetaphorFiligreeFrame => (400, 260),
            Self::ZzzStickerBurstTag => (240, 120),
            Self::P5CommanderCrest
            | Self::P5DeckbuilderEmblem
            | Self::P5LapidaryGemCrest
            | Self::P5RoguelikeSkullCrown
            | Self::P5SettingsGearShard
            | Self::P5AutopassBolt
            | Self::P5ManaWheelPentagon => (200, 200),
        }
    }
}

/// Static manifest entry describing one checked-in kinetic menu SVG asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticMenuAssetSpec {
    pub asset_id: KineticMenuAssetId,
    pub filename: &'static str,
    pub style: KineticArtStyle,
    pub viewbox_w: u32,
    pub viewbox_h: u32,
}

/// Returns the deterministic static manifest for all 12 kinetic menu assets.
#[must_use]
pub const fn kinetic_menu_asset_manifest() -> [KineticMenuAssetSpec; KINETIC_MENU_ASSET_COUNT] {
    let mut out = [KineticMenuAssetSpec {
        asset_id: KineticMenuAssetId::P5StarburstBackdrop,
        filename: "",
        style: KineticArtStyle::KineticSlash,
        viewbox_w: 0,
        viewbox_h: 0,
    }; KINETIC_MENU_ASSET_COUNT];
    let mut i = 0;
    while i < KINETIC_MENU_ASSET_COUNT {
        let id = KineticMenuAssetId::ALL[i];
        let (w, h) = id.expected_viewbox();
        out[i] = KineticMenuAssetSpec {
            asset_id: id,
            filename: id.filename(),
            style: id.style(),
            viewbox_w: w,
            viewbox_h: h,
        };
        i += 1;
    }
    out
}

/// Validation result for a single SVG asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticSvgAudit {
    pub byte_len: usize,
    pub element_count: usize,
    pub has_viewbox: bool,
    pub digest_hex: String,
}

/// Validation result for the full 12-asset kinetic menu SVG pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticMenuPackReport {
    pub asset_count: usize,
    pub total_bytes: usize,
    pub combined_digest_hex: String,
}

/// Errors returned by [`validate_kinetic_svg`] and [`validate_kinetic_menu_pack`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KineticMenuSvgError {
    #[error("SVG byte length {len} outside 1..={max}")]
    SizeOutOfBounds { len: usize, max: usize },
    #[error("SVG contains non-ASCII or control byte 0x{byte:02x} at offset {offset}")]
    InvalidByte { offset: usize, byte: u8 },
    #[error("SVG missing root <svg> element")]
    MissingSvgRoot,
    #[error("SVG missing required viewBox attribute")]
    MissingViewBox,
    #[error("SVG contains disallowed element <{tag}>")]
    DisallowedElement { tag: String },
    #[error("SVG contains forbidden external or active reference '{pattern}'")]
    ForbiddenReference { pattern: &'static str },
    #[error("SVG has malformed XML syntax: {reason}")]
    MalformedXml { reason: &'static str },
    #[error("SVG pack has unexpected asset count {found}, expected {expected}")]
    InvalidPackCount { found: usize, expected: usize },
    #[error("SVG pack contains duplicate asset id {filename}")]
    DuplicateAsset { filename: &'static str },
    #[error("SVG asset {filename} failed validation: {source_message}")]
    AssetFailed {
        filename: &'static str,
        source_message: String,
    },
}

/// Pure byte-size guard shared with Kani proofs.
#[must_use]
pub const fn is_svg_byte_size_allowed_pure(len: usize, max_bytes: usize) -> bool {
    len > 0 && len <= max_bytes
}

/// Pure allowlist check for safe geometric SVG elements (shared with Kani proofs).
#[must_use]
pub const fn is_allowed_svg_tag_pure(tag: &[u8]) -> bool {
    matches!(
        tag,
        b"svg"
            | b"defs"
            | b"linearGradient"
            | b"radialGradient"
            | b"stop"
            | b"g"
            | b"path"
            | b"polygon"
            | b"polyline"
            | b"rect"
            | b"circle"
            | b"ellipse"
            | b"line"
    )
}

/// Maximum permitted XML element nesting depth inside a kinetic menu SVG.
pub const MAX_SVG_NESTING_DEPTH: usize = 64;

const FORBIDDEN_PATTERNS: [&str; 15] = [
    "xlink:href",
    "href=\"http",
    "href='http",
    "href=\"//",
    "href='//",
    "url(http",
    "url(//",
    "&#",
    "javascript:",
    "data:",
    "onload=",
    "onclick=",
    "onerror=",
    "onmouseover=",
    "onfocus=",
];

/// Validates a single kinetic menu SVG string for byte budget, pure ASCII,
/// safe element allowlist, balanced XML tags, required `viewBox`, and absence
/// of scripts, text nodes, or external URLs.
///
/// # Errors
///
/// Returns [`KineticMenuSvgError`] when any hygiene invariant fails.
pub fn validate_kinetic_svg(svg: &str) -> Result<KineticSvgAudit, KineticMenuSvgError> {
    let bytes = svg.as_bytes();
    if !is_svg_byte_size_allowed_pure(bytes.len(), MAX_KINETIC_SVG_BYTES) {
        return Err(KineticMenuSvgError::SizeOutOfBounds {
            len: bytes.len(),
            max: MAX_KINETIC_SVG_BYTES,
        });
    }
    for (idx, &b) in bytes.iter().enumerate() {
        let allowed = (0x20..=0x7e).contains(&b) || matches!(b, b'\n' | b'\r' | b'\t');
        if !allowed {
            return Err(KineticMenuSvgError::InvalidByte {
                offset: idx,
                byte: b,
            });
        }
    }

    let lower = svg.to_ascii_lowercase();
    for pat in FORBIDDEN_PATTERNS {
        if lower.contains(pat) {
            return Err(KineticMenuSvgError::ForbiddenReference { pattern: pat });
        }
    }

    let mut stack: Vec<&str> = Vec::new();
    let mut element_count = 0usize;
    let mut root_seen = false;
    let mut has_viewbox = false;
    let mut pos = 0usize;

    while let Some(rel_lt) = svg[pos..].find('<') {
        let start = pos + rel_lt;
        if svg[start..].starts_with("<!--") {
            let Some(rel_end) = svg[start + 4..].find("-->") else {
                return Err(KineticMenuSvgError::MalformedXml {
                    reason: "unterminated XML comment",
                });
            };
            pos = start + 4 + rel_end + 3;
            continue;
        }
        let Some(rel_gt) = svg[start + 1..].find('>') else {
            return Err(KineticMenuSvgError::MalformedXml {
                reason: "unterminated XML tag",
            });
        };
        let inner = svg[start + 1..start + 1 + rel_gt].trim();
        pos = start + 1 + rel_gt + 1;

        if inner.is_empty() {
            return Err(KineticMenuSvgError::MalformedXml {
                reason: "empty XML tag",
            });
        }
        if let Some(closing) = inner.strip_prefix('/') {
            let tag = closing.trim();
            if !is_allowed_svg_tag_pure(tag.as_bytes()) {
                return Err(KineticMenuSvgError::DisallowedElement {
                    tag: tag.to_owned(),
                });
            }
            let Some(expected) = stack.pop() else {
                return Err(KineticMenuSvgError::MalformedXml {
                    reason: "unexpected closing tag",
                });
            };
            if expected != tag {
                return Err(KineticMenuSvgError::MalformedXml {
                    reason: "mismatched closing tag",
                });
            }
            continue;
        }

        let self_closing = inner.ends_with('/');
        let body = if self_closing {
            inner[..inner.len() - 1].trim()
        } else {
            inner
        };
        let tag_end = body
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(body.len());
        let tag = &body[..tag_end];
        if !is_allowed_svg_tag_pure(tag.as_bytes()) {
            return Err(KineticMenuSvgError::DisallowedElement {
                tag: tag.to_owned(),
            });
        }

        if !root_seen {
            if tag != "svg" {
                return Err(KineticMenuSvgError::MissingSvgRoot);
            }
            root_seen = true;
            has_viewbox = body.contains("viewBox=\"");
        }
        element_count = element_count.saturating_add(1);
        if !self_closing {
            if stack.len() >= MAX_SVG_NESTING_DEPTH {
                return Err(KineticMenuSvgError::MalformedXml {
                    reason: "XML nesting depth exceeded limit",
                });
            }
            stack.push(tag);
        }
    }

    if !root_seen {
        return Err(KineticMenuSvgError::MissingSvgRoot);
    }
    if !has_viewbox {
        return Err(KineticMenuSvgError::MissingViewBox);
    }
    if !stack.is_empty() {
        return Err(KineticMenuSvgError::MalformedXml {
            reason: "unclosed XML tag remaining",
        });
    }

    let digest_hex = format!("{:016x}", fnv1a_64(bytes));
    Ok(KineticSvgAudit {
        byte_len: bytes.len(),
        element_count,
        has_viewbox,
        digest_hex,
    })
}

/// Validates all 12 kinetic menu SVGs and returns a deterministic pack report.
///
/// # Errors
///
/// Returns [`KineticMenuSvgError`] on missing/duplicate assets or any SVG defect.
pub fn validate_kinetic_menu_pack(
    entries: &[(KineticMenuAssetId, &str)],
) -> Result<KineticMenuPackReport, KineticMenuSvgError> {
    if entries.len() != KINETIC_MENU_ASSET_COUNT {
        return Err(KineticMenuSvgError::InvalidPackCount {
            found: entries.len(),
            expected: KINETIC_MENU_ASSET_COUNT,
        });
    }
    let mut seen = BTreeSet::new();
    let mut total_bytes = 0usize;
    let mut digest_buf = String::from("KINETIC-SVG-PACK-V1|");

    for &(asset_id, svg) in entries {
        if !seen.insert(asset_id) {
            return Err(KineticMenuSvgError::DuplicateAsset {
                filename: asset_id.filename(),
            });
        }
        let audit = validate_kinetic_svg(svg).map_err(|err| KineticMenuSvgError::AssetFailed {
            filename: asset_id.filename(),
            source_message: err.to_string(),
        })?;
        let (w, h) = asset_id.expected_viewbox();
        let expected_vb = format!("viewBox=\"0 0 {w} {h}\"");
        if !svg.contains(&expected_vb) {
            return Err(KineticMenuSvgError::AssetFailed {
                filename: asset_id.filename(),
                source_message: format!("expected {expected_vb}"),
            });
        }
        total_bytes = total_bytes.saturating_add(audit.byte_len);
        let _ = write!(
            digest_buf,
            "{}:{}:{}:{};",
            asset_id.filename(),
            audit.byte_len,
            audit.element_count,
            audit.digest_hex
        );
    }

    Ok(KineticMenuPackReport {
        asset_count: entries.len(),
        total_bytes,
        combined_digest_hex: format!("{:016x}", fnv1a_64(digest_buf.as_bytes())),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// SVG byte-size validation matches `1..=max_bytes` strictly.
    #[kani::proof]
    fn proof_svg_byte_size_guard_exact() {
        let len: usize = kani::any();
        let max_bytes: usize = kani::any();
        let ok = is_svg_byte_size_allowed_pure(len, max_bytes);
        assert!(ok == (len > 0 && len <= max_bytes));
    }

    /// Unconditional proof (zero assumption escapes):
    /// active/text/external SVG tags are unconditionally rejected while safe
    /// geometric tags are allowed.
    #[kani::proof]
    fn proof_svg_tag_allowlist_blocks_script_and_text() {
        assert!(!is_allowed_svg_tag_pure(b"script"));
        assert!(!is_allowed_svg_tag_pure(b"foreignObject"));
        assert!(!is_allowed_svg_tag_pure(b"image"));
        assert!(!is_allowed_svg_tag_pure(b"text"));
        assert!(!is_allowed_svg_tag_pure(b"style"));
        assert!(!is_allowed_svg_tag_pure(b"iframe"));
        assert!(!is_allowed_svg_tag_pure(b"object"));
        assert!(!is_allowed_svg_tag_pure(b"embed"));
        assert!(!is_allowed_svg_tag_pure(b"animate"));
        assert!(is_allowed_svg_tag_pure(b"svg"));
        assert!(is_allowed_svg_tag_pure(b"path"));
        assert!(is_allowed_svg_tag_pure(b"polygon"));
        assert!(is_allowed_svg_tag_pure(b"rect"));
        assert!(is_allowed_svg_tag_pure(b"circle"));
    }
}
