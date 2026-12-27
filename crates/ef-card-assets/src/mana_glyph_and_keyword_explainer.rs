#![forbid(unsafe_code)]
//! Deterministic MTG mana-font glyph mapping with accessible ARIA text and
//! colorblind-safe shape labels, plus a bounded Commander/MTG/HSR keyword
//! reminder-text glossary.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `crate::fnv1a_64`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::fnv1a_64;

/// Maximum supported generic mana cost glyph (`{0}`..`{20}`).
pub const MAX_GENERIC_MANA_GLYPH: u8 = 20;

/// Hard ceiling on keyword reminder cards returned per card lookup.
pub const MAX_EXPLAINED_KEYWORDS: usize = 8;

/// Total entries inside [`KEYWORD_GLOSSARY`].
pub const KEYWORD_GLOSSARY_COUNT: usize = 16;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MANA_GLYPH_KANI_HARNESS_COUNT: usize = 2;

/// Pure cap kernel shared with Kani proofs.
#[must_use]
pub const fn capped_keyword_count_pure(found: usize, requested_max: usize) -> usize {
    let eff_max = if requested_max > MAX_EXPLAINED_KEYWORDS {
        MAX_EXPLAINED_KEYWORDS
    } else {
        requested_max
    };
    if found > eff_max { eff_max } else { found }
}

/// Pure generic mana glyph bound check and PUA mapping shared with Kani proofs.
///
/// Maps `0..=15` to `0xE605..=0xE614` and `16..=20` to `0xE62A..=0xE62E`,
/// keeping every symbol distinct from `X` (`0xE615`), `P` (`0xE618`),
/// `S` (`0xE619`), `T` (`0xE61A`), and `Q` (`0xE61B`).
#[must_use]
pub const fn generic_mana_pua_pure(amount: u8) -> Option<u32> {
    if amount > MAX_GENERIC_MANA_GLYPH {
        None
    } else if amount <= 15 {
        Some(0xE605 + amount as u32)
    } else {
        Some(0xE62A + (amount - 16) as u32)
    }
}

/// Supported MTG mana and cost symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSymbolKind {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
    VariableX,
    Tap,
    Untap,
    Snow,
    Phyrexian,
    Generic(u8),
}

/// Accessible mana-font descriptor pairing PUA codepoint, ARIA text, and shape cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaGlyphDescriptor {
    pub token: String,
    pub css_class: String,
    pub pua_codepoint: u32,
    pub aria_label: String,
    pub colorblind_shape: String,
}

/// Parses a single braced or unbraced mana token (e.g. `{W}`, `T`, `{12}`).
#[must_use]
pub fn parse_mana_token(raw: &str) -> Option<ManaSymbolKind> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(trimmed);
    if inner.is_empty() || !inner.is_ascii() {
        return None;
    }
    match inner.to_ascii_uppercase().as_str() {
        "W" => Some(ManaSymbolKind::White),
        "U" => Some(ManaSymbolKind::Blue),
        "B" => Some(ManaSymbolKind::Black),
        "R" => Some(ManaSymbolKind::Red),
        "G" => Some(ManaSymbolKind::Green),
        "C" => Some(ManaSymbolKind::Colorless),
        "X" => Some(ManaSymbolKind::VariableX),
        "T" => Some(ManaSymbolKind::Tap),
        "Q" => Some(ManaSymbolKind::Untap),
        "S" => Some(ManaSymbolKind::Snow),
        "P" => Some(ManaSymbolKind::Phyrexian),
        digits => {
            if !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let val: u8 = digits.parse().ok()?;
            (val <= MAX_GENERIC_MANA_GLYPH).then_some(ManaSymbolKind::Generic(val))
        }
    }
}

/// Resolves a [`ManaSymbolKind`] into its Mana Font PUA codepoint, CSS class,
/// ARIA label, and colorblind-safe shape cue.
#[must_use]
pub fn resolve_mana_glyph(symbol: ManaSymbolKind) -> Option<ManaGlyphDescriptor> {
    let (token, css_class, pua, aria, shape) = match symbol {
        ManaSymbolKind::White => (
            "{W}".to_owned(),
            "ms ms-w ms-cost".to_owned(),
            0xE600_u32,
            "White mana".to_owned(),
            "sunburst",
        ),
        ManaSymbolKind::Blue => (
            "{U}".to_owned(),
            "ms ms-u ms-cost".to_owned(),
            0xE601_u32,
            "Blue mana".to_owned(),
            "droplet",
        ),
        ManaSymbolKind::Black => (
            "{B}".to_owned(),
            "ms ms-b ms-cost".to_owned(),
            0xE602_u32,
            "Black mana".to_owned(),
            "skull_crater",
        ),
        ManaSymbolKind::Red => (
            "{R}".to_owned(),
            "ms ms-r ms-cost".to_owned(),
            0xE603_u32,
            "Red mana".to_owned(),
            "flame",
        ),
        ManaSymbolKind::Green => (
            "{G}".to_owned(),
            "ms ms-g ms-cost".to_owned(),
            0xE604_u32,
            "Green mana".to_owned(),
            "tree_canopy",
        ),
        ManaSymbolKind::Colorless => (
            "{C}".to_owned(),
            "ms ms-c ms-cost".to_owned(),
            0xE904_u32,
            "Colorless mana".to_owned(),
            "diamond_star",
        ),
        ManaSymbolKind::VariableX => (
            "{X}".to_owned(),
            "ms ms-x ms-cost".to_owned(),
            0xE615_u32,
            "X generic mana".to_owned(),
            "cross_mark",
        ),
        ManaSymbolKind::Tap => (
            "{T}".to_owned(),
            "ms ms-tap ms-cost".to_owned(),
            0xE61A_u32,
            "Tap symbol".to_owned(),
            "clockwise_arrow",
        ),
        ManaSymbolKind::Untap => (
            "{Q}".to_owned(),
            "ms ms-untap ms-cost".to_owned(),
            0xE61B_u32,
            "Untap symbol".to_owned(),
            "counterclockwise_arrow",
        ),
        ManaSymbolKind::Snow => (
            "{S}".to_owned(),
            "ms ms-s ms-cost".to_owned(),
            0xE619_u32,
            "Snow mana".to_owned(),
            "snowflake",
        ),
        ManaSymbolKind::Phyrexian => (
            "{P}".to_owned(),
            "ms ms-p ms-cost".to_owned(),
            0xE618_u32,
            "Phyrexian mana or 2 life".to_owned(),
            "slashed_ring",
        ),
        ManaSymbolKind::Generic(amount) => {
            let pua = generic_mana_pua_pure(amount)?;
            (
                format!("{{{amount}}}"),
                format!("ms ms-{amount} ms-cost"),
                pua,
                format!("{amount} generic mana"),
                "numeral_circle",
            )
        }
    };
    Some(ManaGlyphDescriptor {
        token,
        css_class,
        pua_codepoint: pua,
        aria_label: aria,
        colorblind_shape: shape.to_owned(),
    })
}

/// Tokenizes a brace-delimited mana cost strip (e.g. `"{2}{W}{U}{T}"`) into
/// accessible glyph descriptors plus a deterministic 16-hex digest.
#[must_use]
pub fn tokenize_mana_strip(input: &str) -> (Vec<ManaGlyphDescriptor>, String) {
    let mut glyphs = Vec::new();
    let mut digest_buf = String::from("MANA-STRIP-V1|");
    let mut pos = 0usize;

    while let Some(rel_open) = input[pos..].find('{') {
        let open = pos + rel_open;
        let Some(rel_close) = input[open + 1..].find('}') else {
            break;
        };
        let close = open + 1 + rel_close;
        let raw = &input[open..=close];
        if let Some(kind) = parse_mana_token(raw)
            && let Some(desc) = resolve_mana_glyph(kind)
        {
            let _ = write!(
                digest_buf,
                "{}:{:04x}:{};",
                desc.token, desc.pua_codepoint, desc.colorblind_shape
            );
            glyphs.push(desc);
        }
        pos = close + 1;
    }

    let digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));
    (glyphs, digest_hex)
}

/// Rules domain owning a glossary keyword entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywordDomain {
    CoreMtg,
    Commander,
    HsrSet,
}

/// Concise pure-ASCII reminder-text entry for a keyword or mechanic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeywordReminderEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub domain: KeywordDomain,
    pub rules_ref: &'static str,
    pub reminder_text: &'static str,
}

/// Canonical 16-entry glossary spanning core MTG, Commander, and HSR mechanics.
pub const KEYWORD_GLOSSARY: [KeywordReminderEntry; KEYWORD_GLOSSARY_COUNT] = [
    KeywordReminderEntry {
        id: "flying",
        title: "Flying",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.9",
        reminder_text: "This creature can only be blocked by creatures with flying or reach.",
    },
    KeywordReminderEntry {
        id: "vigilance",
        title: "Vigilance",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.20",
        reminder_text: "Attacking does not cause this creature to tap.",
    },
    KeywordReminderEntry {
        id: "lifelink",
        title: "Lifelink",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.15",
        reminder_text: "Damage dealt by this permanent also causes its controller to gain that much life.",
    },
    KeywordReminderEntry {
        id: "deathtouch",
        title: "Deathtouch",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.2",
        reminder_text: "Any amount of damage this deals to a creature is enough to destroy it.",
    },
    KeywordReminderEntry {
        id: "trample",
        title: "Trample",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.19",
        reminder_text: "This creature can deal excess combat damage to the defending player or planeswalker.",
    },
    KeywordReminderEntry {
        id: "haste",
        title: "Haste",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.10",
        reminder_text: "This creature can attack and tap as soon as it comes under your control.",
    },
    KeywordReminderEntry {
        id: "hexproof",
        title: "Hexproof",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.11",
        reminder_text: "This permanent cannot be the target of spells or abilities your opponents control.",
    },
    KeywordReminderEntry {
        id: "ward",
        title: "Ward",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.21",
        reminder_text: "Whenever this permanent becomes the target of an opponent's spell or ability, counter it unless they pay the ward cost.",
    },
    KeywordReminderEntry {
        id: "flash",
        title: "Flash",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.8",
        reminder_text: "You may cast this spell any time you could cast an instant.",
    },
    KeywordReminderEntry {
        id: "first_strike",
        title: "First Strike",
        domain: KeywordDomain::CoreMtg,
        rules_ref: "CR 702.7",
        reminder_text: "This creature deals combat damage before creatures without first strike.",
    },
    KeywordReminderEntry {
        id: "commander_tax",
        title: "Commander Tax",
        domain: KeywordDomain::Commander,
        rules_ref: "CR 903.8",
        reminder_text: "Each time you cast your commander from the command zone after the first, it costs {2} more.",
    },
    KeywordReminderEntry {
        id: "goad",
        title: "Goad",
        domain: KeywordDomain::Commander,
        rules_ref: "CR 701.38",
        reminder_text: "A goaded creature attacks each combat if able and attacks a player other than you if able.",
    },
    KeywordReminderEntry {
        id: "monarch",
        title: "Monarch",
        domain: KeywordDomain::Commander,
        rules_ref: "CR 722",
        reminder_text: "The monarch draws a card at the beginning of their end step. Dealing combat damage to them steals the crown.",
    },
    KeywordReminderEntry {
        id: "break",
        title: "Break",
        domain: KeywordDomain::HsrSet,
        rules_ref: "HSR-SET Break",
        reminder_text: "Removes the last toughness counter on a target, triggering bonus Break effects and delaying its next action.",
    },
    KeywordReminderEntry {
        id: "follow_up",
        title: "Follow-Up",
        domain: KeywordDomain::HsrSet,
        rules_ref: "HSR-SET Follow-Up",
        reminder_text: "Triggers an immediate bonus strike or ability once the declared condition resolves.",
    },
    KeywordReminderEntry {
        id: "elation",
        title: "Elation",
        domain: KeywordDomain::HsrSet,
        rules_ref: "HSR-SET Elation",
        reminder_text: "Rewards chaotic follow-up chains, unexpected flips, and multi-target spectacle plays.",
    },
];

fn normalize_keyword_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '-' | '_') && !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Looks up a single glossary entry by normalized keyword name or ID.
#[must_use]
pub fn lookup_keyword_reminder(query: &str) -> Option<&'static KeywordReminderEntry> {
    let key = normalize_keyword_key(query);
    KEYWORD_GLOSSARY.iter().find(|entry| entry.id == key)
}

/// Extracts bounded, deduplicated keyword reminder entries from oracle text.
#[must_use]
pub fn collect_bounded_keyword_reminders(
    rules_text: &str,
    requested_max: usize,
) -> Vec<&'static KeywordReminderEntry> {
    let cap = requested_max.min(MAX_EXPLAINED_KEYWORDS);
    if cap == 0 {
        return Vec::new();
    }
    let normalized = rules_text.to_ascii_lowercase();
    let mut seen: BTreeSet<&'static str> = BTreeSet::new();
    let mut out = Vec::new();

    for entry in &KEYWORD_GLOSSARY {
        if out.len() >= cap {
            break;
        }
        let needle = entry.title.to_ascii_lowercase();
        if normalized.contains(&needle) && seen.insert(entry.id) {
            out.push(entry);
        }
    }
    out
}

/// Combined accessible mana-glyph and bounded keyword explainer bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardExplainerBundle {
    pub glyphs: Vec<ManaGlyphDescriptor>,
    pub keyword_ids: Vec<String>,
    pub digest_hex: String,
}

/// Builds a deterministic combined explainer bundle reusing `crate::fnv1a_64`.
#[must_use]
pub fn build_card_explainer_bundle(
    mana_cost: &str,
    rules_text: &str,
    max_keywords: usize,
) -> CardExplainerBundle {
    let (glyphs, strip_digest) = tokenize_mana_strip(mana_cost);
    let reminders = collect_bounded_keyword_reminders(rules_text, max_keywords);
    let keyword_ids: Vec<String> = reminders.iter().map(|e| e.id.to_owned()).collect();
    let combined = format!("EXPL-V1|{strip_digest}|{}", keyword_ids.join(","));
    let digest_hex = format!("{:016x}", fnv1a_64(combined.as_bytes()));
    CardExplainerBundle {
        glyphs,
        keyword_ids,
        digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// generic mana glyphs accept strictly `0..=20` with contiguous unique PUA codepoints.
    #[kani::proof]
    fn proof_generic_mana_glyph_bounded_and_exact_pua() {
        let amount: u8 = kani::any();
        match generic_mana_pua_pure(amount) {
            Some(pua) => {
                assert!(amount <= MAX_GENERIC_MANA_GLYPH);
                if amount <= 15 {
                    assert!(pua == 0xE605 + u32::from(amount));
                } else {
                    assert!(pua == 0xE62A + u32::from(amount - 16));
                }
                assert!(
                    pua != 0xE615
                        && pua != 0xE618
                        && pua != 0xE619
                        && pua != 0xE61A
                        && pua != 0xE61B
                        && pua != 0xE904
                );
            }
            None => {
                assert!(amount > MAX_GENERIC_MANA_GLYPH);
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// bounded keyword extraction count never exceeds `MAX_EXPLAINED_KEYWORDS`,
    /// the caller's requested ceiling, or the number of matched entries.
    #[kani::proof]
    fn proof_bounded_keyword_cap_never_exceeds_max() {
        let found: usize = kani::any();
        let requested_max: usize = kani::any();
        let capped = capped_keyword_count_pure(found, requested_max);
        assert!(capped <= MAX_EXPLAINED_KEYWORDS);
        assert!(capped <= requested_max);
        assert!(capped <= found);
    }
}
