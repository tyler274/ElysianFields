#![forbid(unsafe_code)]
//! Pure-ASCII fallback helpers and deterministic tooltip snapshots for Bevy's embedded
//! ASCII `default_font` (zero non-ASCII tofu boxes).
//!
//! Existing SVG rendering ([`crate::svg`]) and raw basis-point layout scenes ([`crate::layout`])
//! are preserved unchanged. Use [`sanitize_scene_for_ascii`] or [`build_tooltip_card_snapshot`]
//! whenever mounting card text or icons with Bevy's default embedded font.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::layout::{CardLayoutScene, IconKind, compute_scene_digest};
use crate::model::{CardRenderModel, ManaPip, SagaChapterRow, parse_mana_cost};
use crate::{CardRenderError, fnv1a_64};

/// Returns `true` when `input` contains zero non-ASCII bytes.
#[must_use]
pub const fn is_pure_ascii(input: &str) -> bool {
    input.is_ascii()
}

/// Normalizes arbitrary card text into pure ASCII safe for Bevy's embedded ASCII `default_font`.
///
/// Preserves `\n`, `\r`, `\t`, and printable ASCII while translating em-dashes, en-dashes,
/// minus signs, bullets, middle dots, multiplication signs, section signs, smart quotes,
/// ellipses, non-breaking spaces, arrows, and common accented letters. Unknown non-ASCII
/// characters (including PUA glyphs) become `'?'`.
#[must_use]
pub fn sanitize_card_text_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii() {
            let b = ch as u8;
            if matches!(b, b'\n' | b'\r' | b'\t') || (0x20..=0x7E).contains(&b) {
                out.push(ch);
            }
            continue;
        }
        match ch {
            '\u{2014}' => out.push_str("--"),
            '\u{2013}' | '\u{2012}' | '\u{2010}' | '\u{2011}' | '\u{2212}' => out.push('-'),
            '\u{2022}' | '\u{25CF}' | '\u{25E6}' | '\u{2023}' => out.push('*'),
            '\u{00B7}' | '\u{22C5}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{00A7}' => {
                if chars.peek().is_some_and(|c| c.is_whitespace()) {
                    out.push_str("Sec.");
                } else {
                    out.push_str("Sec. ");
                }
            }
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => {
                out.push(' ');
            }
            ch if ef_core::spoiler_norm::is_invisible_format_char(ch) => {}
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2194}' => out.push_str("<->"),
            '\u{2264}' => out.push_str("<="),
            '\u{2265}' => out.push_str(">="),
            '\u{2260}' => out.push_str("!="),
            '\u{00B1}' => out.push_str("+/-"),
            '\u{00B0}' => out.push_str(" deg"),
            '\u{00C0}'..='\u{00C5}' => out.push('A'),
            '\u{00E0}'..='\u{00E5}' => out.push('a'),
            '\u{00C6}' => out.push_str("AE"),
            '\u{00E6}' => out.push_str("ae"),
            '\u{00C7}' => out.push('C'),
            '\u{00E7}' => out.push('c'),
            '\u{00C8}'..='\u{00CB}' => out.push('E'),
            '\u{00E8}'..='\u{00EB}' => out.push('e'),
            '\u{00CC}'..='\u{00CF}' => out.push('I'),
            '\u{00EC}'..='\u{00EF}' => out.push('i'),
            '\u{00D1}' => out.push('N'),
            '\u{00F1}' => out.push('n'),
            '\u{00D2}'..='\u{00D6}' | '\u{00D8}' => out.push('O'),
            '\u{00F2}'..='\u{00F6}' | '\u{00F8}' => out.push('o'),
            '\u{00D9}'..='\u{00DC}' => out.push('U'),
            '\u{00F9}'..='\u{00FC}' => out.push('u'),
            '\u{00DD}' => out.push('Y'),
            '\u{00FD}' | '\u{00FF}' => out.push('y'),
            _ => out.push('?'),
        }
    }
    out
}

/// Formats a single [`ManaPip`] as a bracketed pure-ASCII badge (e.g. `"[W]"`, `"[2]"`, `"[W/U]"`).
#[must_use]
pub fn format_mana_pip_ascii(pip: &ManaPip) -> String {
    format!("[{}]", sanitize_card_text_ascii(&pip.symbol()))
}

/// Formats a mana cost string such as `"{W}{U}{B}{R}{G}"` into pure-ASCII `"[W][U][B][R][G]"`.
#[must_use]
pub fn format_mana_cost_ascii(cost: &str) -> String {
    let pips = parse_mana_cost(cost);
    let mut out = String::with_capacity(pips.len() * 4);
    for pip in &pips {
        out.push_str(&format_mana_pip_ascii(pip));
    }
    out
}

/// Converts inline `{TOKEN}` mana/action symbols inside oracle text to `[TOKEN]` and
/// sanitizes all surrounding punctuation to pure ASCII.
#[must_use]
pub fn format_oracle_text_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0;
    let mut plain_start = 0;

    while idx < text.len() {
        let slice = &text[idx..];
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            let inner = &slice[1..rel_close];
            if !inner.is_empty() && !inner.contains('{') && !inner.contains('\n') {
                if idx > plain_start {
                    out.push_str(&sanitize_card_text_ascii(&text[plain_start..idx]));
                }
                let upper = sanitize_card_text_ascii(inner.trim()).to_ascii_uppercase();
                let _ = write!(out, "[{upper}]");
                idx += rel_close + 1;
                plain_start = idx;
                continue;
            }
        }
        if let Some(ch) = slice.chars().next() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    if plain_start < text.len() {
        out.push_str(&sanitize_card_text_ascii(&text[plain_start..]));
    }
    out
}

/// Formats a planeswalker loyalty activation cost as a bracketed pure-ASCII badge (`"[+2]"`, `"[0]"`, `"[-6]"`).
#[must_use]
pub fn format_loyalty_cost_ascii(cost: i32) -> String {
    if cost > 0 {
        format!("[+{cost}]")
    } else {
        format!("[{cost}]")
    }
}

/// Formats a Saga chapter row as pure ASCII (e.g. `"II -- Draw two cards."`).
#[must_use]
pub fn format_saga_row_ascii(row: &SagaChapterRow) -> String {
    let marker = if row.active { "*" } else { "" };
    format!(
        "{marker}{} -- {}",
        sanitize_card_text_ascii(&row.numeral),
        format_oracle_text_ascii(&row.text)
    )
}

/// Returns a cloned [`CardLayoutScene`] where every text call and icon label is pure ASCII
/// and `digest_fnv1a` is recomputed deterministically.
///
/// Use this before drawing a scene with Bevy's embedded ASCII `default_font` so em-dashes,
/// middle dots, bullets, and mana pip labels never render as tofu boxes.
#[must_use]
pub fn sanitize_scene_for_ascii(scene: &CardLayoutScene) -> CardLayoutScene {
    let mut sanitized = scene.clone();
    for text in &mut sanitized.texts {
        text.text = format_oracle_text_ascii(&text.text);
    }
    for icon in &mut sanitized.icons {
        icon.label = match icon.kind {
            IconKind::ManaPip => format!("[{}]", sanitize_card_text_ascii(&icon.label)),
            _ => sanitize_card_text_ascii(&icon.label),
        };
    }
    sanitized.digest_fnv1a = compute_scene_digest(&sanitized);
    sanitized
}

/// Deterministic, pure-ASCII card tooltip snapshot ready for `ef-arena-bevy-gui` mounting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TooltipCardSnapshot {
    pub title: String,
    pub mana_cost_ascii: String,
    pub typeline: String,
    pub frame_key: String,
    pub rarity_code: String,
    pub hsr_path_label: Option<String>,
    pub oracle_text_ascii: String,
    pub flavor_text_ascii: Option<String>,
    pub stat_line_ascii: Option<String>,
    pub loyalty_abilities_ascii: Vec<String>,
    pub saga_chapters_ascii: Vec<String>,
    pub keywords_ascii: Vec<String>,
    pub counters_ascii: Vec<String>,
    pub status_badges_ascii: Vec<String>,
    pub collector_line_ascii: String,
    pub digest_fnv1a: u64,
}

impl TooltipCardSnapshot {
    /// Returns `true` when every rendered string field in this snapshot is pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        self.title.is_ascii()
            && self.mana_cost_ascii.is_ascii()
            && self.typeline.is_ascii()
            && self.frame_key.is_ascii()
            && self.rarity_code.is_ascii()
            && self.hsr_path_label.as_deref().is_none_or(str::is_ascii)
            && self.oracle_text_ascii.is_ascii()
            && self.flavor_text_ascii.as_deref().is_none_or(str::is_ascii)
            && self.stat_line_ascii.as_deref().is_none_or(str::is_ascii)
            && self.loyalty_abilities_ascii.iter().all(|s| s.is_ascii())
            && self.saga_chapters_ascii.iter().all(|s| s.is_ascii())
            && self.keywords_ascii.iter().all(|s| s.is_ascii())
            && self.counters_ascii.iter().all(|s| s.is_ascii())
            && self.status_badges_ascii.iter().all(|s| s.is_ascii())
            && self.collector_line_ascii.is_ascii()
    }

    /// Renders a compact, deterministic multi-line pure-ASCII tooltip card preview.
    #[must_use]
    pub fn render_plain_text(&self) -> String {
        let mut out = String::new();
        if self.mana_cost_ascii.is_empty() {
            let _ = writeln!(out, "{}", self.title);
        } else {
            let _ = writeln!(out, "{}  {}", self.title, self.mana_cost_ascii);
        }
        let _ = writeln!(out, "{}", self.typeline);
        if let Some(path) = &self.hsr_path_label {
            let _ = writeln!(out, "Path: {path}");
        }
        if !self.oracle_text_ascii.is_empty() {
            let _ = writeln!(out, "{}", self.oracle_text_ascii);
        }
        for row in &self.loyalty_abilities_ascii {
            let _ = writeln!(out, "{row}");
        }
        for row in &self.saga_chapters_ascii {
            let _ = writeln!(out, "{row}");
        }
        if let Some(flavor) = &self.flavor_text_ascii {
            out.push_str("---\n");
            let _ = writeln!(out, "{flavor}");
        }
        if !self.counters_ascii.is_empty() {
            let _ = writeln!(out, "Counters: {}", self.counters_ascii.join(", "));
        }
        if !self.status_badges_ascii.is_empty() {
            let _ = writeln!(out, "Status: {}", self.status_badges_ascii.join(", "));
        }
        if let Some(stat) = &self.stat_line_ascii {
            let _ = writeln!(out, "[{stat}]");
        }
        let _ = write!(out, "{}", self.collector_line_ascii);
        out
    }

    /// Serializes this snapshot as pretty JSON.
    ///
    /// # Errors
    /// Returns [`CardRenderError::Serialization`] only if `serde_json` fails.
    pub fn to_json_pretty(&self) -> Result<String, CardRenderError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| CardRenderError::Serialization(err.to_string()))
    }
}

/// Builds a deterministic pure-ASCII [`TooltipCardSnapshot`] from a [`CardRenderModel`].
#[must_use]
pub fn build_tooltip_card_snapshot(model: &CardRenderModel) -> TooltipCardSnapshot {
    let title = sanitize_card_text_ascii(&model.title);
    let mana_cost_ascii = format_mana_cost_ascii(&model.mana_cost);
    let typeline = sanitize_card_text_ascii(&model.typeline);
    let frame_key = sanitize_card_text_ascii(&model.frame_style.key());
    let rarity_code = sanitize_card_text_ascii(model.rarity.code());
    let hsr_path_label = model
        .hsr_path_accent
        .map(|p| sanitize_card_text_ascii(p.label()));
    let oracle_text_ascii = format_oracle_text_ascii(&model.oracle_text);
    let flavor_text_ascii = model
        .flavor_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_card_text_ascii);

    let stat_line_ascii = if let Some(pt) = model.power_toughness {
        Some(sanitize_card_text_ascii(&pt.label()))
    } else {
        model
            .planeswalker
            .as_ref()
            .map(|pw| format!("Loyalty: {}", pw.loyalty))
    };

    let loyalty_abilities_ascii = model
        .planeswalker
        .as_ref()
        .map(|pw| {
            pw.abilities
                .iter()
                .map(|ab| {
                    format!(
                        "{}: {}",
                        format_loyalty_cost_ascii(ab.cost),
                        format_oracle_text_ascii(&ab.text)
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let saga_chapters_ascii = model
        .saga_chapters
        .iter()
        .map(format_saga_row_ascii)
        .collect();

    let keywords_ascii: Vec<String> = model
        .keywords
        .iter()
        .map(|k| sanitize_card_text_ascii(k))
        .collect();

    let counters_ascii: Vec<String> = model
        .counters
        .iter()
        .map(|c| sanitize_card_text_ascii(&c.display_text()))
        .collect();

    let mut status_badges_ascii = Vec::new();
    if model.tapped {
        status_badges_ascii.push("TAPPED".to_string());
    }
    if model.summoning_sick {
        status_badges_ascii.push("SUMMONING SICK".to_string());
    }
    if model.foil_sheen {
        status_badges_ascii.push("FOIL".to_string());
    }
    if let Some(tag) = model.frame_style.badge_tag() {
        status_badges_ascii.push(tag.to_string());
    }
    if model.token_cluster_count > 1 {
        status_badges_ascii.push(format!("TOKEN x{}", model.token_cluster_count));
    }
    if model.attachment_stack_count > 0 {
        status_badges_ascii.push(format!("ATTACHED +{}", model.attachment_stack_count));
    }
    if let Some(tag) = model
        .target_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        status_badges_ascii.push(format!("TARGET: {}", sanitize_card_text_ascii(tag)));
    }

    let collector_line_ascii = sanitize_card_text_ascii(&format!(
        "{} #{} | {} | {}",
        model.set_code,
        model.collector_number,
        model.rarity.code(),
        model.color_identity_code()
    ));

    let mut snapshot = TooltipCardSnapshot {
        title,
        mana_cost_ascii,
        typeline,
        frame_key,
        rarity_code,
        hsr_path_label,
        oracle_text_ascii,
        flavor_text_ascii,
        stat_line_ascii,
        loyalty_abilities_ascii,
        saga_chapters_ascii,
        keywords_ascii,
        counters_ascii,
        status_badges_ascii,
        collector_line_ascii,
        digest_fnv1a: 0,
    };
    snapshot.digest_fnv1a = compute_tooltip_digest(&snapshot);
    snapshot
}

fn compute_tooltip_digest(s: &TooltipCardSnapshot) -> u64 {
    let mut buf = String::with_capacity(512);
    let _ = writeln!(buf, "TITLE:{}", s.title);
    let _ = writeln!(buf, "COST:{}", s.mana_cost_ascii);
    let _ = writeln!(buf, "TYPE:{}", s.typeline);
    let _ = writeln!(buf, "FRAME:{}", s.frame_key);
    let _ = writeln!(buf, "RARITY:{}", s.rarity_code);
    if let Some(path) = &s.hsr_path_label {
        let _ = writeln!(buf, "PATH:{path}");
    }
    let _ = writeln!(buf, "ORACLE:{}", s.oracle_text_ascii);
    if let Some(flavor) = &s.flavor_text_ascii {
        let _ = writeln!(buf, "FLAVOR:{flavor}");
    }
    if let Some(stat) = &s.stat_line_ascii {
        let _ = writeln!(buf, "STAT:{stat}");
    }
    for item in &s.loyalty_abilities_ascii {
        let _ = writeln!(buf, "LOY:{item}");
    }
    for item in &s.saga_chapters_ascii {
        let _ = writeln!(buf, "SAGA:{item}");
    }
    for item in &s.keywords_ascii {
        let _ = writeln!(buf, "KW:{item}");
    }
    for item in &s.counters_ascii {
        let _ = writeln!(buf, "CTR:{item}");
    }
    for item in &s.status_badges_ascii {
        let _ = writeln!(buf, "STATUS:{item}");
    }
    let _ = writeln!(buf, "COLLECTOR:{}", s.collector_line_ascii);
    fnv1a_64(buf.as_bytes())
}
