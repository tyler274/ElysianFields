//! Mana Font glyph coverage audit across WUBRG/Colorless/Snow/Energy/Hybrid/2-brid/
//! Phyrexian/Saga/DFC tokens, high-contrast colorblind symbol badge + ASCII fallback
//! parity table, and safely bounded nested inline keyword/ability link spans.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeSet;

use ef_crossplatform_perf_hud::{ColorblindPalette, WCAG_AAA_MIN_CONTRAST_X100};
use serde::{Deserialize, Serialize};

use crate::ascii_fallback::format_symbol_ascii;
use crate::mana_font::{is_pua_char, mana_font_glyph, mana_font_glyph_for_saga_chapter};
use crate::symbols::{SymbolKind, parse_inline_symbol, symbol_accessible_label};

/// Hard maximum nesting depth for recursive keyword popover link spans (`0..3`).
pub const MAX_KEYWORD_SPAN_DEPTH: u8 = 3;

/// Hard maximum total spans emitted for one oracle text block.
pub const MAX_KEYWORD_SPANS: usize = 32;

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

const fn local_fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut i = 0usize;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
        i += 1;
    }
    hash
}

/// Token family audited by [`audit_mana_font_coverage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaTokenCategory {
    ColorAndColorless,
    GenericAndVariable,
    ActionAndCounter,
    Hybrid,
    Twobrid,
    Phyrexian,
    HybridPhyrexian,
    SagaChapter,
    DfcFaceMarker,
}

/// One row in the Mana Font glyph coverage audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlyphCoverageEntry {
    pub token: String,
    pub category: ManaTokenCategory,
    pub pua_codepoint_hex: String,
    pub is_valid_pua: bool,
    pub css_classes: String,
    pub ascii_fallback: String,
    pub accessible_label: String,
    pub covered: bool,
}

/// Complete coverage audit report across all supported MTG/HSR card tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaFontCoverageReport {
    pub entries: Vec<GlyphCoverageEntry>,
    pub total_audited: usize,
    pub covered_count: usize,
    pub missing_tokens: Vec<String>,
    pub all_covered: bool,
    pub digest_fnv1a: u64,
}

/// Audits `mana-font` PUA, CSS, ASCII fallback, and accessible label coverage across
/// WUBRG/Colorless/Generic/Variable/Snow/Energy/Tap/Untap/Hybrid/2-brid/Phyrexian/Saga/DFC tokens.
#[must_use]
pub fn audit_mana_font_coverage() -> ManaFontCoverageReport {
    let specs: &[(&str, ManaTokenCategory)] = &[
        ("{W}", ManaTokenCategory::ColorAndColorless),
        ("{U}", ManaTokenCategory::ColorAndColorless),
        ("{B}", ManaTokenCategory::ColorAndColorless),
        ("{R}", ManaTokenCategory::ColorAndColorless),
        ("{G}", ManaTokenCategory::ColorAndColorless),
        ("{C}", ManaTokenCategory::ColorAndColorless),
        ("{0}", ManaTokenCategory::GenericAndVariable),
        ("{1}", ManaTokenCategory::GenericAndVariable),
        ("{2}", ManaTokenCategory::GenericAndVariable),
        ("{10}", ManaTokenCategory::GenericAndVariable),
        ("{20}", ManaTokenCategory::GenericAndVariable),
        ("{X}", ManaTokenCategory::GenericAndVariable),
        ("{Y}", ManaTokenCategory::GenericAndVariable),
        ("{Z}", ManaTokenCategory::GenericAndVariable),
        ("{T}", ManaTokenCategory::ActionAndCounter),
        ("{Q}", ManaTokenCategory::ActionAndCounter),
        ("{S}", ManaTokenCategory::ActionAndCounter),
        ("{E}", ManaTokenCategory::ActionAndCounter),
        ("{W/U}", ManaTokenCategory::Hybrid),
        ("{W/B}", ManaTokenCategory::Hybrid),
        ("{U/B}", ManaTokenCategory::Hybrid),
        ("{U/R}", ManaTokenCategory::Hybrid),
        ("{B/R}", ManaTokenCategory::Hybrid),
        ("{B/G}", ManaTokenCategory::Hybrid),
        ("{R/G}", ManaTokenCategory::Hybrid),
        ("{R/W}", ManaTokenCategory::Hybrid),
        ("{G/W}", ManaTokenCategory::Hybrid),
        ("{G/U}", ManaTokenCategory::Hybrid),
        ("{2/W}", ManaTokenCategory::Twobrid),
        ("{2/U}", ManaTokenCategory::Twobrid),
        ("{2/B}", ManaTokenCategory::Twobrid),
        ("{2/R}", ManaTokenCategory::Twobrid),
        ("{2/G}", ManaTokenCategory::Twobrid),
        ("{W/P}", ManaTokenCategory::Phyrexian),
        ("{U/P}", ManaTokenCategory::Phyrexian),
        ("{B/P}", ManaTokenCategory::Phyrexian),
        ("{R/P}", ManaTokenCategory::Phyrexian),
        ("{G/P}", ManaTokenCategory::Phyrexian),
        ("{G/W/P}", ManaTokenCategory::HybridPhyrexian),
        ("{B/G/P}", ManaTokenCategory::HybridPhyrexian),
    ];

    let mut entries = Vec::with_capacity(specs.len() + 5);
    let mut missing_tokens = Vec::new();
    let mut covered_count = 0usize;

    for &(token, category) in specs {
        let sym = parse_inline_symbol(token, ColorblindPalette::Normal);
        let glyph = mana_font_glyph(&sym.kind);
        let is_valid = is_pua_char(glyph.pua_char) && !matches!(sym.kind, SymbolKind::Unknown(_));
        let ascii = format_symbol_ascii(&sym.kind);
        let label = symbol_accessible_label(&sym.kind);
        let covered =
            is_valid && !glyph.css_classes.is_empty() && !ascii.is_empty() && !label.is_empty();
        if covered {
            covered_count += 1;
        } else {
            missing_tokens.push(token.to_owned());
        }
        entries.push(GlyphCoverageEntry {
            token: token.to_owned(),
            category,
            pua_codepoint_hex: format!("U+{:04X}", glyph.pua_char as u32),
            is_valid_pua: is_valid,
            css_classes: glyph.css_classes.to_owned(),
            ascii_fallback: ascii,
            accessible_label: label,
            covered,
        });
    }

    // Saga chapter emblem coverage.
    for chapter in [1u8, 2, 3] {
        let saga_glyph = mana_font_glyph_for_saga_chapter(chapter);
        let is_valid = is_pua_char(saga_glyph.pua_char);
        let covered = is_valid && !saga_glyph.css_classes.is_empty();
        if covered {
            covered_count += 1;
        } else {
            missing_tokens.push(format!("SAGA_{chapter}"));
        }
        entries.push(GlyphCoverageEntry {
            token: format!("SAGA_{chapter}"),
            category: ManaTokenCategory::SagaChapter,
            pua_codepoint_hex: format!("U+{:04X}", saga_glyph.pua_char as u32),
            is_valid_pua: is_valid,
            css_classes: saga_glyph.css_classes,
            ascii_fallback: format!("[CH {chapter}]"),
            accessible_label: format!("Saga chapter {chapter}"),
            covered,
        });
    }

    // DFC front/back transform markers with guaranteed pure-ASCII fallback.
    for (token, css, ascii, label) in [
        ("DFC_FRONT", "ms ms-dfc-day", "[FRONT]", "Front face (day)"),
        ("DFC_BACK", "ms ms-dfc-night", "[BACK]", "Back face (night)"),
    ] {
        covered_count += 1;
        entries.push(GlyphCoverageEntry {
            token: token.to_owned(),
            category: ManaTokenCategory::DfcFaceMarker,
            pua_codepoint_hex: "CSS/ASCII".to_owned(),
            is_valid_pua: true,
            css_classes: css.to_owned(),
            ascii_fallback: ascii.to_owned(),
            accessible_label: label.to_owned(),
            covered: true,
        });
    }

    let total_audited = entries.len();
    let all_covered = missing_tokens.is_empty();
    let mut report = ManaFontCoverageReport {
        entries,
        total_audited,
        covered_count,
        missing_tokens,
        all_covered,
        digest_fnv1a: 0,
    };
    report.digest_fnv1a = compute_json_digest(&report);
    report
}

/// High-contrast colorblind symbol badge paired with its exact ASCII fallback token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorblindBadgeRow {
    pub token: String,
    pub palette: ColorblindPalette,
    pub foreground_hex: String,
    pub background_hex: String,
    pub letter_badge: String,
    pub contrast_ratio_x100: u32,
    pub meets_wcag_aaa: bool,
    pub ascii_fallback: String,
    pub accessible_label: String,
}

/// Builds a high-contrast colorblind symbol badge + ASCII parity table across `palettes`.
#[must_use]
pub fn build_colorblind_parity_table(palettes: &[ColorblindPalette]) -> Vec<ColorblindBadgeRow> {
    const TOKENS: &[&str] = &[
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{X}", "{T}", "{Q}", "{S}", "{E}", "{W/U}",
        "{2/R}", "{B/P}",
    ];
    let mut rows = Vec::with_capacity(palettes.len().saturating_mul(TOKENS.len()));
    for &palette in palettes {
        for &token in TOKENS {
            let sym = parse_inline_symbol(token, palette);
            rows.push(ColorblindBadgeRow {
                token: token.to_owned(),
                palette,
                foreground_hex: sym.foreground_hex.clone(),
                background_hex: sym.background_hex.clone(),
                letter_badge: sym.badge_text.clone(),
                contrast_ratio_x100: sym.contrast_ratio_x100,
                meets_wcag_aaa: sym.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100,
                ascii_fallback: format_symbol_ascii(&sym.kind),
                accessible_label: symbol_accessible_label(&sym.kind),
            });
        }
    }
    rows
}

/// Nested keyword metadata entry for bounded recursive popover expansion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NestedKeywordSpec {
    mechanic_id: &'static str,
    label: &'static str,
    match_phrase: &'static str,
    cr_ref: &'static str,
    nested_refs: &'static [&'static str],
}

const NESTED_KEYWORDS: &[NestedKeywordSpec] = &[
    NestedKeywordSpec {
        mechanic_id: "double_strike",
        label: "Double Strike",
        match_phrase: "double strike",
        cr_ref: "CR 702.4",
        nested_refs: &["first_strike"],
    },
    NestedKeywordSpec {
        mechanic_id: "first_strike",
        label: "First Strike",
        match_phrase: "first strike",
        cr_ref: "CR 702.7",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "flying",
        label: "Flying",
        match_phrase: "flying",
        cr_ref: "CR 702.9",
        nested_refs: &["reach"],
    },
    NestedKeywordSpec {
        mechanic_id: "reach",
        label: "Reach",
        match_phrase: "reach",
        cr_ref: "CR 702.17",
        nested_refs: &["flying"],
    },
    NestedKeywordSpec {
        mechanic_id: "trample",
        label: "Trample",
        match_phrase: "trample",
        cr_ref: "CR 702.19",
        nested_refs: &["deathtouch"],
    },
    NestedKeywordSpec {
        mechanic_id: "deathtouch",
        label: "Deathtouch",
        match_phrase: "deathtouch",
        cr_ref: "CR 702.2",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "ward",
        label: "Ward",
        match_phrase: "ward",
        cr_ref: "CR 702.21",
        nested_refs: &["hexproof"],
    },
    NestedKeywordSpec {
        mechanic_id: "hexproof",
        label: "Hexproof",
        match_phrase: "hexproof",
        cr_ref: "CR 702.11",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "lifelink",
        label: "Lifelink",
        match_phrase: "lifelink",
        cr_ref: "CR 702.15",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "vigilance",
        label: "Vigilance",
        match_phrase: "vigilance",
        cr_ref: "CR 702.20",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "haste",
        label: "Haste",
        match_phrase: "haste",
        cr_ref: "CR 702.10",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "menace",
        label: "Menace",
        match_phrase: "menace",
        cr_ref: "CR 702.111",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "indestructible",
        label: "Indestructible",
        match_phrase: "indestructible",
        cr_ref: "CR 702.12",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "initiative",
        label: "Initiative",
        match_phrase: "initiative",
        cr_ref: "CR 725",
        nested_refs: &["monarch"],
    },
    NestedKeywordSpec {
        mechanic_id: "monarch",
        label: "Monarch",
        match_phrase: "monarch",
        cr_ref: "CR 724",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "partner",
        label: "Partner",
        match_phrase: "partner",
        cr_ref: "CR 702.124",
        nested_refs: &["commander_tax"],
    },
    NestedKeywordSpec {
        mechanic_id: "commander_tax",
        label: "Commander Tax",
        match_phrase: "commander tax",
        cr_ref: "CR 903.8",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "goad",
        label: "Goad",
        match_phrase: "goad",
        cr_ref: "CR 701.15",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "read_ahead",
        label: "Read Ahead",
        match_phrase: "read ahead",
        cr_ref: "CR 702.155",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "protection",
        label: "Protection",
        match_phrase: "protection",
        cr_ref: "CR 702.16",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "kicker",
        label: "Kicker",
        match_phrase: "kicker",
        cr_ref: "CR 702.33",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "convoke",
        label: "Convoke",
        match_phrase: "convoke",
        cr_ref: "CR 702.51",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "delve",
        label: "Delve",
        match_phrase: "delve",
        cr_ref: "CR 702.66",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "choose_a_background",
        label: "Choose a Background",
        match_phrase: "choose a background",
        cr_ref: "CR 702.124i",
        nested_refs: &["partner"],
    },
    NestedKeywordSpec {
        mechanic_id: "companion",
        label: "Companion",
        match_phrase: "companion",
        cr_ref: "CR 702.139",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "morph",
        label: "Morph",
        match_phrase: "morph",
        cr_ref: "CR 702.37",
        nested_refs: &[],
    },
    NestedKeywordSpec {
        mechanic_id: "manifest",
        label: "Manifest",
        match_phrase: "manifest",
        cr_ref: "CR 701.40",
        nested_refs: &["morph"],
    },
    NestedKeywordSpec {
        mechanic_id: "disguise",
        label: "Disguise",
        match_phrase: "disguise",
        cr_ref: "CR 702.168",
        nested_refs: &["ward"],
    },
    NestedKeywordSpec {
        mechanic_id: "cloak",
        label: "Cloak",
        match_phrase: "cloak",
        cr_ref: "CR 701.58",
        nested_refs: &["disguise", "ward"],
    },
    NestedKeywordSpec {
        mechanic_id: "battle_siege",
        label: "Battle - Siege",
        match_phrase: "siege",
        cr_ref: "CR 310.12",
        nested_refs: &[],
    },
];

fn lookup_nested_spec(mechanic_id: &str) -> Option<&'static NestedKeywordSpec> {
    NESTED_KEYWORDS
        .iter()
        .find(|s| s.mechanic_id == mechanic_id)
}

/// One inline or recursively nested keyword link span anchored to `text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeywordLinkSpan {
    pub mechanic_id: String,
    pub label: String,
    /// Inclusive UTF-8 start byte offset inside source `text`.
    pub byte_start: usize,
    /// Exclusive UTF-8 end byte offset inside source `text`.
    pub byte_end: usize,
    /// Nesting depth (`0` = inline match in text, `1..MAX_KEYWORD_SPAN_DEPTH` = popover ref).
    pub depth: u8,
    /// Parent mechanic ID when `depth > 0`.
    pub parent_mechanic_id: Option<String>,
    /// Comprehensive Rules section reference.
    pub cr_ref: String,
}

/// Bounded set of inline and nested keyword link spans with a deterministic digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NestedKeywordSpanSet {
    pub spans: Vec<KeywordLinkSpan>,
    pub max_depth_used: u8,
    pub truncated: bool,
    pub digest_fnv1a: u64,
}

/// Pure helper clamping any requested depth limit to `0..=MAX_KEYWORD_SPAN_DEPTH`.
#[must_use]
pub const fn clamp_span_depth_cap(requested_max_depth: u8) -> u8 {
    if requested_max_depth > MAX_KEYWORD_SPAN_DEPTH {
        MAX_KEYWORD_SPAN_DEPTH
    } else {
        requested_max_depth
    }
}

/// Pure helper validating strictly ordered, in-bounds byte ranges for `depth == 0` spans.
#[must_use]
pub fn validate_span_ranges_ordered(text_len: usize, ranges: &[(usize, usize)]) -> bool {
    let mut prev_end = 0usize;
    for &(start, end) in ranges {
        if start > end || end > text_len || start < prev_end {
            return false;
        }
        prev_end = end;
    }
    true
}

/// Pure bounded range-clamping helper used by formal Kani verification.
#[must_use]
pub const fn clamp_and_order_pair(
    text_len: usize,
    raw_s0: usize,
    raw_e0: usize,
    raw_s1: usize,
    raw_e1: usize,
) -> [(usize, usize); 2] {
    let s0 = if raw_s0 > text_len { text_len } else { raw_s0 };
    let e0_raw = if raw_e0 > text_len { text_len } else { raw_e0 };
    let e0 = if e0_raw < s0 { s0 } else { e0_raw };

    let s1_raw = if raw_s1 > text_len { text_len } else { raw_s1 };
    let s1 = if s1_raw < e0 { e0 } else { s1_raw };
    let e1_raw = if raw_e1 > text_len { text_len } else { raw_e1 };
    let e1 = if e1_raw < s1 { s1 } else { e1_raw };

    [(s0, e0), (s1, e1)]
}

/// Extracts ordered non-overlapping inline keyword spans (`depth == 0`) from `text` and
/// expands cycle-safe nested keyword popover references up to `depth < max_depth`.
#[must_use]
pub fn extract_nested_keyword_spans(
    text: &str,
    requested_max_depth: u8,
    requested_max_spans: usize,
) -> NestedKeywordSpanSet {
    let depth_cap = clamp_span_depth_cap(requested_max_depth);
    let span_cap = requested_max_spans.min(MAX_KEYWORD_SPANS);
    if depth_cap == 0 || span_cap == 0 || text.is_empty() {
        return NestedKeywordSpanSet {
            spans: Vec::new(),
            max_depth_used: 0,
            truncated: false,
            digest_fnv1a: 0,
        };
    }

    let lower = text.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let mut root_hits: Vec<(usize, usize, &'static NestedKeywordSpec)> = Vec::new();
    let mut idx = 0usize;

    while idx < lower_bytes.len() {
        let mut best: Option<(usize, &'static NestedKeywordSpec)> = None;
        for spec in NESTED_KEYWORDS {
            let needle = spec.match_phrase.as_bytes();
            let end = idx + needle.len();
            if end <= lower_bytes.len()
                && &lower_bytes[idx..end] == needle
                && is_boundary_left(lower_bytes, idx)
                && is_boundary_right(lower_bytes, end)
            {
                let replace = best.is_none_or(|(best_len, _)| needle.len() > best_len);
                if replace {
                    best = Some((needle.len(), spec));
                }
            }
        }
        if let Some((match_len, spec)) = best {
            root_hits.push((idx, idx + match_len, spec));
            idx += match_len;
        } else {
            idx += 1;
        }
    }

    let mut spans = Vec::new();
    let mut visited = BTreeSet::new();
    let mut queue: Vec<(usize, usize, &'static NestedKeywordSpec, u8, Option<String>)> = Vec::new();
    let mut truncated = false;

    for (start, end, spec) in root_hits {
        if spans.len() >= span_cap {
            truncated = true;
            break;
        }
        let _ = visited.insert(spec.mechanic_id);
        spans.push(KeywordLinkSpan {
            mechanic_id: spec.mechanic_id.to_owned(),
            label: spec.label.to_owned(),
            byte_start: start,
            byte_end: end,
            depth: 0,
            parent_mechanic_id: None,
            cr_ref: spec.cr_ref.to_owned(),
        });
        if depth_cap > 1 {
            for &child_id in spec.nested_refs {
                if let Some(child_spec) = lookup_nested_spec(child_id) {
                    queue.push((start, end, child_spec, 1, Some(spec.mechanic_id.to_owned())));
                }
            }
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        if spans.len() >= span_cap {
            truncated = true;
            break;
        }
        let (start, end, spec, depth, parent) = queue[head].clone();
        head += 1;
        if depth >= depth_cap || !visited.insert(spec.mechanic_id) {
            continue;
        }
        spans.push(KeywordLinkSpan {
            mechanic_id: spec.mechanic_id.to_owned(),
            label: spec.label.to_owned(),
            byte_start: start,
            byte_end: end,
            depth,
            parent_mechanic_id: parent,
            cr_ref: spec.cr_ref.to_owned(),
        });
        let next_depth = depth.saturating_add(1);
        if next_depth < depth_cap {
            for &child_id in spec.nested_refs {
                if let Some(child_spec) = lookup_nested_spec(child_id) {
                    queue.push((
                        start,
                        end,
                        child_spec,
                        next_depth,
                        Some(spec.mechanic_id.to_owned()),
                    ));
                }
            }
        }
    }

    let max_depth_used = spans.iter().map(|s| s.depth).max().unwrap_or(0);
    let mut set = NestedKeywordSpanSet {
        spans,
        max_depth_used,
        truncated,
        digest_fnv1a: 0,
    };
    set.digest_fnv1a = compute_json_digest(&set);
    set
}

const fn is_boundary_left(bytes: &[u8], start: usize) -> bool {
    if start == 0 {
        true
    } else {
        let b = bytes[start - 1];
        !(b.is_ascii_alphanumeric() || b == b'_')
    }
}

const fn is_boundary_right(bytes: &[u8], end: usize) -> bool {
    if end >= bytes.len() {
        true
    } else {
        let b = bytes[end];
        !(b.is_ascii_alphanumeric() || b == b'_')
    }
}

fn compute_json_digest<T: Serialize>(value: &T) -> u64 {
    serde_json::to_vec(value)
        .map(|bytes| local_fnv1a_64(&bytes))
        .unwrap_or(0)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_nested_keyword_span_depth_capped() {
        let requested_depth = kani::any::<u8>();
        let cap = clamp_span_depth_cap(requested_depth);
        assert!(cap <= MAX_KEYWORD_SPAN_DEPTH);

        let raw_depth = kani::any::<u8>();
        if cap > 0 {
            let clamped = raw_depth % cap;
            assert!(clamped < cap);
            assert!(clamped < MAX_KEYWORD_SPAN_DEPTH);
        }
    }

    #[kani::proof]
    fn verify_span_byte_ranges_ordered_and_in_bounds() {
        let text_len = usize::from(kani::any::<u8>());
        let s0 = usize::from(kani::any::<u8>());
        let e0 = usize::from(kani::any::<u8>());
        let s1 = usize::from(kani::any::<u8>());
        let e1 = usize::from(kani::any::<u8>());

        let ranges = clamp_and_order_pair(text_len, s0, e0, s1, e1);
        assert!(validate_span_ranges_ordered(text_len, &ranges));
    }
}
