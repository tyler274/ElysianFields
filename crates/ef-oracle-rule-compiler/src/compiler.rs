//! Deterministic Oracle-text tokenizer, self-name normalizer, and template compiler.

use std::collections::BTreeSet;

use ef_mtg_card_factory::{CardBlueprintInput, compile_universal_card_batch};
use ef_mtg_catalog_scale::BPS_SCALE;
use ef_mtg_cr::{RuleNumber, RuleSection};
use ef_mtg_mechanics::{
    RULE_ADVENTURE, RULE_AURA_SBA, RULE_BATTLE_DEFEAT, RULE_EQUIPMENT_SBA, RULE_ESCAPE,
    RULE_FLASHBACK, RULE_FORETELL, RULE_FORTIFICATION_SBA, RULE_KICKER, RULE_LEGEND_RULE,
    RULE_PLANESWALKER_ZERO_LOYALTY, RULE_SAGA_SACRIFICE,
};
use ef_mtg_oracle::{CardLayout, CompiledOracleCard, OracleIr, compile_oracle_text};
use serde::{Deserialize, Serialize};

use crate::ast::{
    ActivatedCost, ActivatedCostKind, CompilationStatus, CompiledCardRules, CompiledEffectSummary,
    CompiledRule, ControllerScope, CrCitation, DurationKind, ManaSymbolIr, ModalChoice, ModalMode,
    ReplacementKind, ReplacementTemplate, StaticLayerEffect, TapCostKind, TargetCount, TargetKind,
    TargetSelector, TriggerCondition, TriggerKind, UnsupportedClause, UnsupportedReason, XCostSpec,
};
use crate::error::OracleCompilerError;

/// Canonical self-reference placeholder emitted during Oracle text normalization.
pub const CARDNAME_TOKEN: &str = "CARDNAME";

const KNOWN_KEYWORDS: &[&str] = &[
    "flying",
    "trample",
    "flash",
    "reach",
    "deathtouch",
    "haste",
    "vigilance",
    "lifelink",
    "hexproof",
    "indestructible",
    "ward",
    "protection",
    "defender",
    "first strike",
    "double strike",
    "menace",
    "phasing",
    "daybound",
    "nightbound",
    "fuse",
    "cascade",
    "storm",
    "dredge",
    "prowess",
    "convoke",
    "delve",
    "affinity",
    "rebound",
    "overload",
    "shroud",
    "skulk",
    "fear",
    "intimidate",
    "shadow",
    "horsemanship",
    "landwalk",
    "flashback",
    "foretell",
    "escape",
    "kicker",
    "equip",
    "enchant",
    "transform",
];

/// Token produced by the deterministic Oracle-text lexer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleToken {
    /// Brace-delimited symbol such as `{T}`, `{2}`, or `{R}`.
    Symbol(String),
    /// Power/toughness modifier or pair such as `+2/+1`, `-1/-1`, or `+X/+X`.
    PtModifier {
        /// Power component.
        power: String,
        /// Toughness component.
        toughness: String,
    },
    /// Bare numeric literal.
    Number(String),
    /// Alphabetic or apostrophe-joined word token.
    Word(String),
    /// `:` separator.
    Colon,
    /// `,` separator.
    Comma,
    /// `.` terminator.
    Period,
    /// `;` separator.
    Semicolon,
    /// Em-dash/en-dash or `-` dash token.
    Dash,
    /// Modal bullet token (`U+2022`).
    Bullet,
    /// `/` slash separator.
    Slash,
    /// `+` sign.
    Plus,
    /// `-` or Unicode minus (`U+2212`) sign.
    Minus,
}

/// Tokenizes an Oracle text line tolerantly, preserving unbalanced braces as plain words.
#[must_use]
pub fn tokenize_oracle_line(line: &str) -> Vec<OracleToken> {
    tokenize_internal(line, false).unwrap_or_default()
}

/// Tokenizes an Oracle text line strictly, returning [`OracleCompilerError`] on unbalanced `{` or `}`.
pub fn tokenize_oracle_line_strict(line: &str) -> Result<Vec<OracleToken>, OracleCompilerError> {
    tokenize_internal(line, true)
}

fn tokenize_internal(line: &str, strict: bool) -> Result<Vec<OracleToken>, OracleCompilerError> {
    let bytes = line.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut no_more_close_brace = false;

    while i < bytes.len() {
        let ch = line[i..].chars().next().unwrap_or(' ');
        let ch_len = ch.len_utf8();

        if ch.is_whitespace() {
            i += ch_len;
            continue;
        }

        if ch == '{' {
            if !no_more_close_brace {
                if let Some(rel_end) = line[i + 1..].find('}') {
                    let inner = &line[i + 1..i + 1 + rel_end];
                    if inner.contains('{') && strict {
                        return Err(OracleCompilerError::MalformedSymbolBrace {
                            clause: line.to_owned(),
                            offset: i,
                        });
                    }
                    tokens.push(OracleToken::Symbol(strip_invisible_and_control(
                        inner.trim(),
                    )));
                    i += rel_end + 2;
                    continue;
                }
                no_more_close_brace = true;
            }
            if strict {
                return Err(OracleCompilerError::MalformedSymbolBrace {
                    clause: line.to_owned(),
                    offset: i,
                });
            }
            tokens.push(OracleToken::Word("{".to_owned()));
            i += 1;
            continue;
        }

        if ch == '}' {
            if strict {
                return Err(OracleCompilerError::UnexpectedClosingBrace {
                    clause: line.to_owned(),
                    offset: i,
                });
            }
            tokens.push(OracleToken::Word("}".to_owned()));
            i += 1;
            continue;
        }

        // Attempt P/T pair match like `+2/+1`, `-1/-1`, `+X/+X`, `1/1`.
        if let Some(((p, t), consumed)) = try_consume_pt_pair(&line[i..]) {
            tokens.push(OracleToken::PtModifier {
                power: p,
                toughness: t,
            });
            i += consumed;
            continue;
        }

        match ch {
            ':' => {
                tokens.push(OracleToken::Colon);
                i += ch_len;
            }
            ',' => {
                tokens.push(OracleToken::Comma);
                i += ch_len;
            }
            '.' => {
                tokens.push(OracleToken::Period);
                i += ch_len;
            }
            ';' => {
                tokens.push(OracleToken::Semicolon);
                i += ch_len;
            }
            '\u{2014}' | '\u{2013}' => {
                tokens.push(OracleToken::Dash);
                i += ch_len;
            }
            '\u{2022}' => {
                tokens.push(OracleToken::Bullet);
                i += ch_len;
            }
            '/' => {
                tokens.push(OracleToken::Slash);
                i += ch_len;
            }
            '+' => {
                tokens.push(OracleToken::Plus);
                i += ch_len;
            }
            '-' | '\u{2212}' => {
                tokens.push(OracleToken::Minus);
                i += ch_len;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                tokens.push(OracleToken::Number(line[start..i].to_owned()));
            }
            _ if ch.is_alphanumeric() => {
                let start = i;
                i += ch_len;
                while i < bytes.len() {
                    let next = line[i..].chars().next().unwrap_or(' ');
                    if next.is_alphanumeric() || next == '\'' || next == '\u{2019}' {
                        i += next.len_utf8();
                    } else {
                        break;
                    }
                }
                tokens.push(OracleToken::Word(line[start..i].to_owned()));
            }
            _ => {
                i += ch_len;
            }
        }
    }

    Ok(tokens)
}

fn strip_invisible_and_control(raw: &str) -> String {
    raw.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect()
}

fn try_consume_pt_pair(slice: &str) -> Option<((String, String), usize)> {
    let slash_pos = slice.find('/')?;
    let lhs = &slice[..slash_pos];
    if lhs.is_empty() || lhs.chars().count() > 4 || !is_pt_atom(lhs) {
        return None;
    }
    let after = &slice[slash_pos + 1..];
    let rhs_len = after
        .char_indices()
        .take_while(|(idx, c)| {
            if *idx == 0 && matches!(c, '+' | '-' | '\u{2212}') {
                return true;
            }
            c.is_ascii_digit() || matches!(c, 'X' | 'x' | '*')
        })
        .map(|(idx, c)| idx + c.len_utf8())
        .last()?;
    let rhs = &after[..rhs_len];
    if !is_pt_atom(rhs) {
        return None;
    }
    let next_ch = after[rhs_len..].chars().next();
    if let Some(c) = next_ch
        && (c.is_alphanumeric() || c == '/')
    {
        return None;
    }
    let normalized_lhs = lhs.replace('\u{2212}', "-");
    let normalized_rhs = rhs.replace('\u{2212}', "-");
    Some(((normalized_lhs, normalized_rhs), slash_pos + 1 + rhs_len))
}

fn is_pt_atom(s: &str) -> bool {
    let body = s
        .strip_prefix('+')
        .or_else(|| s.strip_prefix('-'))
        .or_else(|| s.strip_prefix('\u{2212}'))
        .unwrap_or(s);
    !body.is_empty()
        && (body.eq_ignore_ascii_case("x")
            || body == "*"
            || body.bytes().all(|b| b.is_ascii_digit()))
}

/// Replaces occurrences of `card_name` (including split faces, legendary short names before `,`,
/// and literal `~`) with [`CARDNAME_TOKEN`].
#[must_use]
pub fn normalize_self_name(card_name: &str, oracle_text: &str) -> String {
    let trimmed = card_name.trim();
    if trimmed.is_empty() || oracle_text.is_empty() {
        return oracle_text.to_owned();
    }

    let mut result = oracle_text.replace('~', CARDNAME_TOKEN);

    let mut candidates: Vec<String> = Vec::new();
    // Full card name first.
    candidates.push(trimmed.to_owned());
    // Split multi-face names ("Face A // Face B").
    for face in trimmed.split("//").map(str::trim) {
        if !face.is_empty() && face != trimmed {
            candidates.push(face.to_owned());
        }
        // Short legendary prefix before comma ("Jace, the Mind Sculptor" -> "Jace").
        if let Some((prefix, _)) = face.split_once(',') {
            let short = prefix.trim();
            if short.len() >= 3 && !is_generic_short_name(short) {
                candidates.push(short.to_owned());
            }
        }
        // Also handle numbered synthetic catalog names ("Astral Relay Beacon #00123").
        if let Some((base, suffix)) = face.rsplit_once(" #")
            && suffix.bytes().all(|b| b.is_ascii_digit())
            && base.trim().len() >= 3
        {
            candidates.push(base.trim().to_owned());
        }
    }

    // Longest first to avoid partial shadowing.
    candidates.sort_by_key(|c| std::cmp::Reverse(c.len()));
    candidates.dedup();

    for candidate in candidates {
        result = replace_word_boundary_ci(&result, &candidate, CARDNAME_TOKEN);
    }

    result
}

fn is_generic_short_name(short: &str) -> bool {
    matches!(
        short.to_ascii_lowercase().as_str(),
        "the" | "one" | "two" | "all" | "any" | "you" | "his" | "her" | "its" | "our"
    )
}

fn replace_word_boundary_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || haystack.len() < needle.len() {
        return haystack.to_owned();
    }
    let needle_lower = needle.to_ascii_lowercase();
    let hay_lower = haystack.to_ascii_lowercase();
    if !hay_lower.contains(&needle_lower) {
        return haystack.to_owned();
    }
    if hay_lower.len() != haystack.len() {
        // Non-ASCII case folding length mismatch: fall back safely to exact match.
        return haystack.replace(needle, replacement);
    }

    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0;
    while let Some(rel) = hay_lower[cursor..].find(&needle_lower) {
        let start = cursor + rel;
        let end = start + needle_lower.len();
        let left_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let right_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if left_ok && right_ok {
            out.push_str(&haystack[cursor..start]);
            out.push_str(replacement);
            cursor = end;
        } else {
            out.push_str(&haystack[cursor..end]);
            cursor = end;
        }
    }
    out.push_str(&haystack[cursor..]);
    out
}

/// Compiles an `ef-mtg-oracle` [`CompiledOracleCard`] into typed [`CompiledCardRules`].
pub fn compile_oracle_card(
    card: &CompiledOracleCard,
    set_code: &str,
) -> Result<CompiledCardRules, OracleCompilerError> {
    let blueprint = CardBlueprintInput::from_compiled_oracle(card, set_code);
    compile_card_rules(&blueprint)
}

/// Compiles a [`CardBlueprintInput`] deterministically into typed [`CompiledCardRules`].
pub fn compile_card_rules(
    input: &CardBlueprintInput,
) -> Result<CompiledCardRules, OracleCompilerError> {
    let card_name = input.card_name.trim();
    if card_name.is_empty() {
        return Err(OracleCompilerError::EmptyCardName);
    }

    let normalized_oracle_text = normalize_self_name(card_name, &input.oracle_text);
    let (oracle_ir, oracle_metrics) = compile_oracle_text(&normalized_oracle_text);
    let factory_report = compile_universal_card_batch(std::slice::from_ref(input));
    let factory_bindings = factory_report
        .specs
        .first()
        .map(|s| s.bindings.clone())
        .unwrap_or_default();

    let raw_lines: Vec<&str> = input
        .oracle_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let norm_lines: Vec<String> = raw_lines
        .iter()
        .map(|l| normalize_self_name(card_name, l))
        .collect();

    let mut rules = Vec::new();
    let mut unsupported_clauses = Vec::new();
    let mut idx = 0usize;
    let mut clause_index = 0usize;

    while idx < norm_lines.len() {
        let raw_line = raw_lines[idx];
        let norm_line = &norm_lines[idx];

        // Multi-line modal block (`Choose one -` followed by bulleted options).
        if is_modal_header(norm_line) {
            let mut mode_texts = Vec::new();
            let mut next = idx + 1;
            while next < norm_lines.len() && is_bullet_line(&norm_lines[next]) {
                mode_texts.push(strip_bullet_prefix(&norm_lines[next]).to_owned());
                next += 1;
            }
            if !mode_texts.is_empty() {
                rules.push(build_modal_rule(norm_line, mode_texts));
                idx = next;
                clause_index += 1;
                continue;
            }
            let has_inline_options = split_dash(norm_line)
                .is_some_and(|(_, rest)| rest.split(';').any(|seg| !seg.trim().is_empty()));
            if !has_inline_options {
                return Err(OracleCompilerError::EmptyModalOptions {
                    header: norm_line.clone(),
                });
            }
        }

        let rule = compile_single_clause(clause_index, raw_line, norm_line, input);
        if let CompiledRule::Unsupported(ref diag) = rule {
            unsupported_clauses.push(diag.clone());
        }
        rules.push(rule);
        idx += 1;
        clause_index += 1;
    }

    // Collect deduplicated citations including layout/mechanics citations from `ef-mtg-mechanics`.
    let mut citation_set: BTreeSet<CrCitation> = BTreeSet::new();
    for rule in &rules {
        for c in rule.citations() {
            let _ = citation_set.insert(c.clone());
        }
    }
    for c in layout_and_mechanics_citations(input) {
        let _ = citation_set.insert(c);
    }

    let x_cost = extract_x_cost_spec(input.mana_cost.as_deref(), &rules, &normalized_oracle_text);

    let compiled_count = rules.iter().filter(|r| r.is_compiled()).count();
    let status = if rules.is_empty() || unsupported_clauses.is_empty() {
        CompilationStatus::Compiled
    } else if compiled_count > 0 {
        CompilationStatus::Partial
    } else {
        CompilationStatus::Fallback
    };

    let confidence_bps = if rules.is_empty() {
        BPS_SCALE
    } else {
        let total: u64 = rules.iter().map(|r| u64::from(r.confidence_bps())).sum();
        (total / rules.len() as u64).min(u64::from(BPS_SCALE)) as u32
    };

    Ok(CompiledCardRules {
        card_name: card_name.to_owned(),
        set_code: input.set_code.clone(),
        layout: input.layout,
        status,
        normalized_oracle_text,
        x_cost,
        rules,
        unsupported_clauses,
        citations: citation_set.into_iter().collect(),
        oracle_ir_clause_count: oracle_ir.len(),
        oracle_ir_fallback_count: oracle_metrics.fallback_clauses,
        card_factory_bindings: factory_bindings,
        confidence_bps,
    })
}

fn compile_single_clause(
    clause_index: usize,
    raw_line: &str,
    norm_line: &str,
    input: &CardBlueprintInput,
) -> CompiledRule {
    // 1. Validate symbol brace balance before template matching.
    if let Err(err) = tokenize_oracle_line_strict(norm_line) {
        return CompiledRule::Unsupported(UnsupportedClause {
            clause_index,
            reason: UnsupportedReason::MalformedSymbolBrace,
            confidence_bps: 1_500,
            raw_text: raw_line.to_owned(),
            normalized_text: norm_line.to_owned(),
            diagnostic: err.to_string(),
            suggested_cr_section: Some(RuleSection::PartsOfACard),
        });
    }

    let stripped = strip_reminder_text(norm_line);
    let clean = stripped.trim();
    if clean.is_empty() {
        return CompiledRule::Unsupported(UnsupportedClause {
            clause_index,
            reason: UnsupportedReason::EmptyAfterNormalization,
            confidence_bps: 2_000,
            raw_text: raw_line.to_owned(),
            normalized_text: norm_line.to_owned(),
            diagnostic: "clause contains only reminder text or whitespace".to_owned(),
            suggested_cr_section: Some(RuleSection::PartsOfACard),
        });
    }

    let lower = clean.to_ascii_lowercase();

    // 2. Single-line modal (`Choose one - ...; ...`).
    if is_modal_header(clean)
        && let Some((header, rest)) = split_dash(clean)
    {
        let options: Vec<String> = rest
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !options.is_empty() {
            return build_modal_rule(header, options);
        }
    }

    // 3. Exotic / subgame clauses (CR 730).
    if lower.contains("subgame") {
        let (ir, _) = compile_oracle_text(clean);
        if let Some(OracleIr::SubgameSpec {
            starting_life_rule,
            penalty_rule,
        }) = ir.into_iter().next()
        {
            return CompiledRule::Subgame {
                starting_life_rule,
                penalty_rule,
                citations: vec![CrCitation::from_rule(RuleNumber::major(730))],
                confidence_bps: 7_000,
            };
        }
    }

    // 4. Exotic meta/outside-engine rules reported honestly as Unsupported.
    if lower.contains("flip a coin") || contains_word(&lower, "ante") {
        return CompiledRule::Unsupported(UnsupportedClause {
            clause_index,
            reason: UnsupportedReason::ExternalOrMetaRule,
            confidence_bps: 3_500,
            raw_text: raw_line.to_owned(),
            normalized_text: clean.to_owned(),
            diagnostic: "clause requires external randomness or meta-game primitive".to_owned(),
            suggested_cr_section: Some(RuleSection::AdditionalRules),
        });
    }

    // 5. Delayed triggered abilities (CR 603.7).
    if let Some(rule) = try_compile_triggered_ability(clean, &lower, true) {
        return rule;
    }

    // 6. Activated abilities (`cost: effect`) and loyalty abilities.
    if let Some(rule) = try_compile_activated_ability(clean) {
        return rule;
    }

    // 7. Standalone Equip ability (`Equip {2}` without a colon).
    if let Some(rule) = try_compile_equip_keyword_ability(clean, &lower) {
        return rule;
    }

    // 8. Triggered abilities (`When`, `Whenever`, `At the beginning of`, Saga chapters).
    if let Some(rule) = try_compile_triggered_ability(clean, &lower, false) {
        return rule;
    }

    // 9. Alternative or additional casting costs (CR 118.9 / CR 702.34 / CR 702.143).
    if let Some(rule) = try_compile_alt_cost(clean, &lower, input) {
        return rule;
    }

    // 10. Replacement and prevention templates (CR 614-616).
    if let Some(rule) = try_compile_replacement(clean, &lower) {
        return rule;
    }

    // 11. Continuous static layer effects (CR 613).
    if let Some(rule) = try_compile_static_layer(clean, &lower) {
        return rule;
    }

    // 12. Standalone keyword lines.
    if let Some(rule) = try_compile_keyword_line(clean, &lower) {
        return rule;
    }

    // 13. One-shot spell resolution effects.
    if let Some(rule) = try_compile_spell_effect(clean, &lower) {
        return rule;
    }

    // 14. Cross-check with `ef-mtg-oracle` for honest diagnostic classification.
    let (oracle_ir, _) = compile_oracle_text(clean);
    match oracle_ir.first() {
        Some(OracleIr::StaticAbility(_)) => CompiledRule::Unsupported(UnsupportedClause {
            clause_index,
            reason: UnsupportedReason::PartialTemplateMatch,
            confidence_bps: 5_000,
            raw_text: raw_line.to_owned(),
            normalized_text: clean.to_owned(),
            diagnostic:
                "recognized as static ability by ef-mtg-oracle but no CR 613 layer template matched"
                    .to_owned(),
            suggested_cr_section: Some(RuleSection::SpellsAbilitiesAndEffects),
        }),
        _ => CompiledRule::Unsupported(UnsupportedClause {
            clause_index,
            reason: UnsupportedReason::UnrecognizedClause,
            confidence_bps: 2_500,
            raw_text: raw_line.to_owned(),
            normalized_text: clean.to_owned(),
            diagnostic: "no deterministic rule template matched this clause".to_owned(),
            suggested_cr_section: Some(RuleSection::SpellsAbilitiesAndEffects),
        }),
    }
}

fn layout_and_mechanics_citations(input: &CardBlueprintInput) -> Vec<CrCitation> {
    let mut out = Vec::new();
    match input.layout {
        CardLayout::Planeswalker => {
            if let Some(c) = CrCitation::from_mechanics_const(RULE_PLANESWALKER_ZERO_LOYALTY) {
                out.push(c);
            }
            out.push(CrCitation::from_rule(RuleNumber::sub(306, 5)));
        }
        CardLayout::Saga => {
            if let Some(c) = CrCitation::from_mechanics_const(RULE_SAGA_SACRIFICE) {
                out.push(c);
            }
            out.push(CrCitation::from_rule(RuleNumber::major(714)));
        }
        CardLayout::Battle => {
            if let Some(c) = CrCitation::from_mechanics_const(RULE_BATTLE_DEFEAT) {
                out.push(c);
            }
            out.push(CrCitation::from_rule(RuleNumber::major(310)));
        }
        CardLayout::TransformDfc | CardLayout::ModalDfc => {
            out.push(CrCitation::from_rule(RuleNumber::major(712)));
        }
        CardLayout::Adventure => {
            if let Some(c) = CrCitation::from_mechanics_const(RULE_ADVENTURE) {
                out.push(c);
            }
        }
        _ => {}
    }

    let type_lower = input.type_line.to_ascii_lowercase();
    if type_lower.contains("legendary")
        && let Some(c) = CrCitation::from_mechanics_const(RULE_LEGEND_RULE)
    {
        out.push(c);
    }
    if type_lower.contains("aura")
        && let Some(c) = CrCitation::from_mechanics_const(RULE_AURA_SBA)
    {
        out.push(c);
    }
    if type_lower.contains("equipment")
        && let Some(c) = CrCitation::from_mechanics_const(RULE_EQUIPMENT_SBA)
    {
        out.push(c);
    }
    if type_lower.contains("fortification")
        && let Some(c) = CrCitation::from_mechanics_const(RULE_FORTIFICATION_SBA)
    {
        out.push(c);
    }
    out
}

fn build_modal_rule(header: &str, mode_texts: Vec<String>) -> CompiledRule {
    let lower = header.to_ascii_lowercase();
    let (pick_rule, min_picks, max_picks) = if lower.starts_with("choose one or both") {
        ("Choose one or both".to_owned(), 1, 2)
    } else if lower.starts_with("choose one or more") {
        (
            "Choose one or more".to_owned(),
            1,
            mode_texts.len().min(u8::MAX as usize) as u8,
        )
    } else if lower.starts_with("choose two") {
        ("Choose two".to_owned(), 2, 2)
    } else if lower.starts_with("choose three") {
        ("Choose three".to_owned(), 3, 3)
    } else if lower.starts_with("choose four") {
        ("Choose four".to_owned(), 4, 4)
    } else {
        ("Choose one".to_owned(), 1, 1)
    };

    let modes = mode_texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let compiled_effect = Box::new(summarize_effect(&text));
            ModalMode {
                index,
                text,
                compiled_effect,
            }
        })
        .collect();

    CompiledRule::Modal {
        modal: ModalChoice {
            pick_rule,
            min_picks,
            max_picks,
            modes,
        },
        citations: vec![CrCitation::from_rule(RuleNumber::sub(700, 2))],
        confidence_bps: 9_400,
    }
}

fn try_compile_triggered_ability(
    clean: &str,
    lower: &str,
    delayed_only: bool,
) -> Option<CompiledRule> {
    if delayed_only {
        let is_delayed = lower.starts_with("at the beginning of the next ")
            || lower.starts_with("at the beginning of your next ")
            || lower.starts_with("at the beginning of that player's next ")
            || lower.starts_with("at the beginning of that turn's ")
            || lower.starts_with("when you next ");
        if !is_delayed {
            return None;
        }
        let (trigger_raw, effect_raw) = clean.split_once(", ").unwrap_or((clean, ""));
        return Some(CompiledRule::Triggered {
            trigger: TriggerCondition {
                kind: TriggerKind::Delayed,
                subject: extract_trigger_subject(trigger_raw),
                delayed: true,
                chapter_spec: None,
                raw_trigger: trigger_raw.trim().to_owned(),
            },
            effect: summarize_effect(effect_raw.trim()),
            citations: vec![
                CrCitation::from_rule(RuleNumber::sub(603, 1)),
                CrCitation::from_rule(RuleNumber::sub(603, 7)),
            ],
            confidence_bps: 9_100,
        });
    }

    // Saga chapter headers (`I - ...`, `II - ...`, `I, II - ...`).
    if let Some((left, right)) = split_dash(clean)
        && is_saga_chapter_prefix(left)
    {
        let mut citations = vec![CrCitation::from_rule(RuleNumber::sub(714, 2))];
        if let Some(c) = CrCitation::from_mechanics_const(RULE_SAGA_SACRIFICE) {
            citations.push(c);
        }
        return Some(CompiledRule::Triggered {
            trigger: TriggerCondition {
                kind: TriggerKind::SagaChapter,
                subject: CARDNAME_TOKEN.to_owned(),
                delayed: false,
                chapter_spec: Some(left.trim().to_owned()),
                raw_trigger: format!("Chapter {}", left.trim()),
            },
            effect: summarize_effect(right),
            citations,
            confidence_bps: 9_500,
        });
    }

    if !(lower.starts_with("when ")
        || lower.starts_with("whenever ")
        || lower.starts_with("at the beginning of ")
        || lower.starts_with("at the end of "))
    {
        return None;
    }

    let (trigger_raw, effect_raw) = clean.split_once(", ").unwrap_or((clean, ""));
    let trig_lower = trigger_raw.to_ascii_lowercase();
    let (kind, extra_rule) = classify_trigger_kind(&trig_lower);
    let mut citations = vec![CrCitation::from_rule(RuleNumber::sub(603, 2))];
    if let Some(rule_num) = extra_rule {
        citations.push(CrCitation::from_rule(rule_num));
    }

    Some(CompiledRule::Triggered {
        trigger: TriggerCondition {
            kind,
            subject: extract_trigger_subject(trigger_raw),
            delayed: false,
            chapter_spec: None,
            raw_trigger: trigger_raw.trim().to_owned(),
        },
        effect: summarize_effect(effect_raw.trim()),
        citations,
        confidence_bps: 9_300,
    })
}

fn classify_trigger_kind(trig_lower: &str) -> (TriggerKind, Option<RuleNumber>) {
    if trig_lower.contains("enters") || trig_lower.contains("enter the battlefield") {
        (
            TriggerKind::EntersTheBattlefield,
            Some(RuleNumber::letter(603, 6, 'a')),
        )
    } else if trig_lower.contains("leaves the battlefield") {
        (
            TriggerKind::LeavesTheBattlefield,
            Some(RuleNumber::letter(603, 6, 'c')),
        )
    } else if trig_lower.contains("dies")
        || trig_lower.contains("is put into a graveyard from the battlefield")
    {
        (TriggerKind::Dies, Some(RuleNumber::sub(700, 4)))
    } else if trig_lower.contains("deals combat damage") {
        (
            TriggerKind::DealsCombatDamage,
            Some(RuleNumber::sub(510, 2)),
        )
    } else if trig_lower.contains("attacks") {
        (TriggerKind::Attacks, Some(RuleNumber::letter(508, 1, 'm')))
    } else if trig_lower.contains("blocks") {
        (TriggerKind::Blocks, Some(RuleNumber::letter(509, 1, 'h')))
    } else if trig_lower.contains("beginning of") && trig_lower.contains("upkeep") {
        (
            TriggerKind::BeginningOfUpkeep,
            Some(RuleNumber::sub(503, 1)),
        )
    } else if trig_lower.contains("beginning of combat") {
        (
            TriggerKind::BeginningOfCombat,
            Some(RuleNumber::sub(507, 1)),
        )
    } else if trig_lower.contains("beginning of") && trig_lower.contains("precombat main") {
        (
            TriggerKind::BeginningOfPrecombatMain,
            Some(RuleNumber::sub(505, 1)),
        )
    } else if trig_lower.contains("beginning of") && trig_lower.contains("end step") {
        (
            TriggerKind::BeginningOfEndStep,
            Some(RuleNumber::sub(513, 1)),
        )
    } else if trig_lower.contains("at the end of") {
        (TriggerKind::EndOfTurn, Some(RuleNumber::sub(513, 1)))
    } else if trig_lower.contains("draw") {
        (TriggerKind::YouDraw, Some(RuleNumber::sub(121, 1)))
    } else if trig_lower.contains("cast") {
        (TriggerKind::YouCastSpell, Some(RuleNumber::sub(601, 2)))
    } else {
        (TriggerKind::OtherEvent, None)
    }
}

fn extract_trigger_subject(trigger_raw: &str) -> String {
    let trimmed = trigger_raw.trim();
    if trimmed.contains(CARDNAME_TOKEN) {
        return CARDNAME_TOKEN.to_owned();
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() >= 2 && matches!(words[0].to_ascii_lowercase().as_str(), "when" | "whenever") {
        return words[1..words.len().min(4)].join(" ");
    }
    if words.len() >= 5 && words[0].eq_ignore_ascii_case("at") {
        return words[4..words.len().min(7)].join(" ");
    }
    trimmed.to_owned()
}

fn try_compile_activated_ability(clean: &str) -> Option<CompiledRule> {
    let (cost_raw, effect_raw) = clean.split_once(':')?;
    let cost_trimmed = cost_raw.trim();
    let effect_trimmed = effect_raw.trim();
    if cost_trimmed.is_empty() || effect_trimmed.is_empty() {
        return None;
    }

    let cost_lower = cost_trimmed.to_ascii_lowercase();
    let is_loyalty = is_loyalty_cost(cost_trimmed);
    let looks_like_cost = is_loyalty
        || cost_trimmed.contains('{')
        || cost_lower.starts_with("tap ")
        || cost_lower.starts_with("sacrifice ")
        || cost_lower.starts_with("discard ")
        || cost_lower.starts_with("pay ")
        || cost_lower.starts_with("exile ")
        || cost_lower.starts_with("remove ")
        || cost_lower.starts_with("equip");
    if !looks_like_cost {
        return None;
    }

    let mana_symbols = extract_mana_symbols(cost_trimmed);
    let tap_action = if mana_symbols.contains(&ManaSymbolIr::Tap) || cost_lower.starts_with("tap ")
    {
        TapCostKind::Tap
    } else if mana_symbols.contains(&ManaSymbolIr::Untap) {
        TapCostKind::Untap
    } else {
        TapCostKind::None
    };

    let has_x = mana_symbols.contains(&ManaSymbolIr::VariableX)
        || cost_trimmed.contains("-X")
        || cost_trimmed.contains("+X");

    let sacrifice = extract_cost_segment(cost_trimmed, "sacrifice ");
    let discard = extract_cost_segment(cost_trimmed, "discard ");
    let exile = extract_cost_segment(cost_trimmed, "exile ");
    let remove_counters = extract_cost_segment(cost_trimmed, "remove ");
    let pay_life = extract_pay_life(cost_trimmed);

    let effect = summarize_effect(effect_trimmed);
    let effect_lower = effect_trimmed.to_ascii_lowercase();
    let is_mana_ability = !is_loyalty
        && !effect_lower.contains("target")
        && (effect_lower.starts_with("add ") && !effect.mana_added.is_empty());

    let kind = if is_loyalty {
        ActivatedCostKind::Loyalty
    } else if cost_lower.starts_with("equip") {
        ActivatedCostKind::Equip
    } else if is_mana_ability {
        ActivatedCostKind::ManaAbility
    } else {
        ActivatedCostKind::Standard
    };

    let mut citations = Vec::new();
    match kind {
        ActivatedCostKind::Loyalty => {
            citations.push(CrCitation::from_rule(RuleNumber::sub(306, 5)));
            if let Some(c) = CrCitation::from_mechanics_const(RULE_PLANESWALKER_ZERO_LOYALTY) {
                citations.push(c);
            }
        }
        ActivatedCostKind::ManaAbility => {
            citations.push(CrCitation::from_rule(RuleNumber::sub(605, 1)));
        }
        ActivatedCostKind::Equip => {
            citations.push(CrCitation::from_rule(RuleNumber::sub(702, 6)));
            if let Some(c) = CrCitation::from_mechanics_const(RULE_EQUIPMENT_SBA) {
                citations.push(c);
            }
        }
        ActivatedCostKind::Standard => {
            citations.push(CrCitation::from_rule(RuleNumber::sub(602, 2)));
        }
    }

    Some(CompiledRule::Activated {
        cost: ActivatedCost {
            kind,
            tap_action,
            mana_symbols,
            has_x,
            sacrifice,
            discard,
            exile,
            pay_life,
            remove_counters,
            loyalty_delta: is_loyalty.then(|| cost_trimmed.replace('\u{2212}', "-")),
            raw_cost: cost_trimmed.to_owned(),
        },
        effect,
        is_mana_ability,
        citations,
        confidence_bps: 9_600,
    })
}

fn try_compile_equip_keyword_ability(clean: &str, lower: &str) -> Option<CompiledRule> {
    if !lower.starts_with("equip ") || clean.contains(':') {
        return None;
    }
    let mana_symbols = extract_mana_symbols(clean);
    let has_x = mana_symbols.contains(&ManaSymbolIr::VariableX);
    let mut citations = vec![CrCitation::from_rule(RuleNumber::sub(702, 6))];
    if let Some(c) = CrCitation::from_mechanics_const(RULE_EQUIPMENT_SBA) {
        citations.push(c);
    }
    Some(CompiledRule::Activated {
        cost: ActivatedCost {
            kind: ActivatedCostKind::Equip,
            tap_action: TapCostKind::None,
            mana_symbols,
            has_x,
            sacrifice: None,
            discard: None,
            exile: None,
            pay_life: None,
            remove_counters: None,
            loyalty_delta: None,
            raw_cost: clean.to_owned(),
        },
        effect: summarize_effect("Attach CARDNAME to target creature you control."),
        is_mana_ability: false,
        citations,
        confidence_bps: 9_500,
    })
}

fn try_compile_alt_cost(
    clean: &str,
    lower: &str,
    _input: &CardBlueprintInput,
) -> Option<CompiledRule> {
    let (kind, rule_const) = if lower.starts_with("flashback ") {
        ("flashback", Some(RULE_FLASHBACK))
    } else if lower.starts_with("foretell ") {
        ("foretell", Some(RULE_FORETELL))
    } else if lower.starts_with("escape") && (lower.contains('{') || lower.contains("exile")) {
        ("escape", Some(RULE_ESCAPE))
    } else if lower.starts_with("kicker ") {
        ("kicker", Some(RULE_KICKER))
    } else if lower.starts_with("as an additional cost") {
        ("additional_cost", None)
    } else if lower.starts_with("this spell costs")
        || lower.contains("costs {")
        || lower.contains("rather than pay this spell's mana cost")
    {
        ("cost_modification", None)
    } else if lower.starts_with("mutate ") {
        ("mutate", None)
    } else if lower.starts_with("morph ") {
        ("morph", None)
    } else if lower.starts_with("disguise ") {
        ("disguise", None)
    } else {
        return None;
    };

    let mut citations = vec![CrCitation::from_rule(RuleNumber::sub(118, 9))];
    if let Some(rc) = rule_const
        && let Some(c) = CrCitation::from_mechanics_const(rc)
    {
        citations.push(c);
    }

    Some(CompiledRule::AltOrAdditionalCost {
        kind: kind.to_owned(),
        cost_symbols: extract_mana_symbols(clean),
        raw_rule: clean.to_owned(),
        citations,
        confidence_bps: 9_200,
    })
}

fn try_compile_replacement(clean: &str, lower: &str) -> Option<CompiledRule> {
    let is_prevention = lower.contains("prevent ") || lower.contains("damage that would be dealt");
    let kind = if is_prevention && (lower.contains("would be dealt") || lower.contains("instead")) {
        ReplacementKind::PreventDamage
    } else if lower.contains("enters tapped") {
        ReplacementKind::EntersTapped
    } else if lower.contains("enters with ") && lower.contains("counter") {
        ReplacementKind::EntersWithCounters
    } else if lower.contains("would be put into a graveyard") && lower.contains("instead") {
        ReplacementKind::ZoneChangeRedirect
    } else if lower.contains("would draw") && lower.contains("instead") {
        ReplacementKind::DrawReplacement
    } else if lower.contains("twice that many")
        || (lower.contains("if one or more") && lower.contains("instead"))
    {
        ReplacementKind::TokenOrCounterMultiplier
    } else if lower.starts_with("skip your ") {
        ReplacementKind::SkipStepOrPhase
    } else if lower.contains("can't be countered") {
        ReplacementKind::CantBeCountered
    } else if lower.starts_with("as ") && lower.contains(" enters") {
        ReplacementKind::AsEntersChoice
    } else if lower.contains("would be dealt") && lower.contains("instead") {
        ReplacementKind::ReplaceDamage
    } else if lower.contains(" instead") && lower.contains("would ") {
        ReplacementKind::GenericInstead
    } else {
        return None;
    };

    let (event_pattern, replacement_action) = if let Some((ev, act)) = clean.split_once(", ") {
        (ev.trim().to_owned(), act.trim().to_owned())
    } else {
        (clean.to_owned(), clean.to_owned())
    };

    let mut citations = vec![CrCitation::from_rule(RuleNumber::sub(614, 1))];
    if is_prevention {
        citations.push(CrCitation::from_rule(RuleNumber::sub(615, 1)));
    }
    citations.push(CrCitation::from_rule(RuleNumber::sub(616, 1)));

    let target = extract_targets(clean).into_iter().next();

    Some(CompiledRule::Replacement {
        template: ReplacementTemplate {
            kind,
            event_pattern,
            replacement_action,
            target,
            is_prevention,
            raw_rule: clean.to_owned(),
        },
        citations,
        confidence_bps: 9_100,
    })
}

fn try_compile_static_layer(clean: &str, lower: &str) -> Option<CompiledRule> {
    let pt_delta = extract_pt_delta(clean);
    let base_pt = extract_base_pt(lower);
    let granted_keywords = extract_granted_keywords(lower);
    let removes_all_abilities =
        lower.contains("lose all abilities") || lower.contains("loses all abilities");

    let (layer, sublayer, layer_rule) = if lower.contains("enters as a copy")
        || lower.contains("enter as a copy")
        || lower.contains("becomes a copy")
        || lower.contains("is a copy")
    {
        (1, None, RuleNumber::letter(613, 1, 'a'))
    } else if lower.contains("gain control of")
        || lower.contains("gains control of")
        || lower.contains("you control enchanted")
        || lower.contains("you control all")
    {
        (2, None, RuleNumber::letter(613, 1, 'b'))
    } else if lower.contains("change the text")
        || lower.contains("change all instances")
        || lower.contains("becomes the chosen creature type")
    {
        (3, None, RuleNumber::letter(613, 1, 'c'))
    } else if lower.contains("nonbasic lands are mountains")
        || lower.contains("in addition to its other types")
        || lower.contains("in addition to its other land types")
        || lower.contains("loses all other card types")
        || lower.contains("non-aura enchantment is a creature")
        || (lower.contains("is a creature with") && lower.contains("power and toughness"))
    {
        (4, None, RuleNumber::letter(613, 1, 'd'))
    } else if lower.contains("in addition to their other colors")
        || lower.contains("are the chosen color")
        || lower.contains("is the chosen color")
        || lower.contains("becomes the chosen color")
    {
        (5, None, RuleNumber::letter(613, 1, 'e'))
    } else if pt_delta.is_some()
        || base_pt.is_some()
        || lower.contains("power and toughness are switched")
    {
        let sub = if lower.contains("power and toughness are switched") {
            ("7d", RuleNumber::letter(613, 4, 'd'))
        } else if base_pt.is_some() {
            ("7b", RuleNumber::letter(613, 4, 'b'))
        } else {
            ("7c", RuleNumber::letter(613, 4, 'c'))
        };
        (7, Some(sub.0.to_owned()), sub.1)
    } else if removes_all_abilities
        || !granted_keywords.is_empty()
        || lower.contains("can't be blocked")
    {
        (6, None, RuleNumber::letter(613, 1, 'f'))
    } else {
        return None;
    };

    let mut citations = vec![
        CrCitation::from_rule(RuleNumber::major(613)),
        CrCitation::from_rule(layer_rule),
    ];
    if layer == 7 && (!granted_keywords.is_empty() || removes_all_abilities) {
        citations.push(CrCitation::from_rule(RuleNumber::letter(613, 1, 'f')));
    }

    let duration = detect_duration(lower, true);
    let target = extract_targets(clean)
        .into_iter()
        .next()
        .unwrap_or_else(|| TargetSelector {
            kind: TargetKind::SelfCard,
            controller_scope: ControllerScope::You,
            count: TargetCount::Exact(1),
            qualifiers: Vec::new(),
            raw_phrase: CARDNAME_TOKEN.to_owned(),
        });

    Some(CompiledRule::StaticLayer {
        effect: StaticLayerEffect {
            layer,
            sublayer,
            pt_delta,
            base_pt,
            granted_keywords,
            removes_all_abilities,
            target,
            duration,
            raw_rule: clean.to_owned(),
        },
        citations,
        confidence_bps: 9_400,
    })
}

fn try_compile_keyword_line(clean: &str, lower: &str) -> Option<CompiledRule> {
    let trimmed = lower.trim_end_matches('.');
    let clean_trimmed = clean.trim_end_matches('.');
    for &kw in KNOWN_KEYWORDS {
        if trimmed == kw {
            return Some(CompiledRule::Keyword {
                keyword: kw.to_owned(),
                parameter: None,
                citations: vec![CrCitation::from_rule(RuleNumber::major(702))],
                confidence_bps: 9_700,
            });
        }
        let kw_bytes = kw.as_bytes();
        let ct_bytes = clean_trimmed.as_bytes();
        if ct_bytes.len() > kw_bytes.len()
            && ct_bytes[..kw_bytes.len()].eq_ignore_ascii_case(kw_bytes)
            && ct_bytes[kw_bytes.len()] == b' '
        {
            let parameter = clean_trimmed[kw_bytes.len() + 1..].trim().to_owned();
            return Some(CompiledRule::Keyword {
                keyword: kw.to_owned(),
                parameter: (!parameter.is_empty()).then_some(parameter),
                citations: vec![CrCitation::from_rule(RuleNumber::major(702))],
                confidence_bps: 9_500,
            });
        }
    }
    None
}

fn try_compile_spell_effect(clean: &str, lower: &str) -> Option<CompiledRule> {
    const PREFIXES: &[&str] = &[
        "deal ",
        "deals ",
        "draw ",
        "destroy ",
        "exile ",
        "return ",
        "search your library",
        "shuffle ",
        "create ",
        "target ",
        "each player ",
        "you gain ",
        "you lose ",
        "counter target ",
        "put ",
        "reveal ",
        "choose ",
        "look at ",
        "tap ",
        "untap ",
        "move ",
        "add ",
        "copy ",
        "sacrifice ",
        "discard ",
        "scry ",
        "surveil ",
        "mill ",
        "proliferate",
        "investigate",
        "restart the game",
        "you may cast ",
        CARDNAME_TOKEN,
    ];
    let matches_prefix = PREFIXES
        .iter()
        .any(|p| lower.starts_with(p) || clean.starts_with(p));
    if !matches_prefix && !lower.contains("deals ") && !lower.contains("damage to ") {
        return None;
    }

    let cr_rule = if lower.contains("restart the game") {
        RuleNumber::major(728)
    } else {
        RuleNumber::sub(608, 2)
    };

    Some(CompiledRule::SpellEffect {
        effect: summarize_effect(clean),
        citations: vec![CrCitation::from_rule(cr_rule)],
        confidence_bps: if lower.contains("restart the game") {
            7_500
        } else {
            9_000
        },
    })
}

fn summarize_effect(effect_raw: &str) -> CompiledEffectSummary {
    let lower = effect_raw.to_ascii_lowercase();
    let deal_damage = (lower.contains("damage")).then(|| effect_raw.to_owned());
    let draw_cards = (lower.contains("draw ")).then(|| effect_raw.to_owned());
    let destroy_or_exile =
        (lower.contains("destroy ") || lower.contains("exile ")).then(|| effect_raw.to_owned());
    let create_token =
        (lower.contains("create ") && lower.contains("token")).then(|| effect_raw.to_owned());
    let counters = (lower.contains("counter")).then(|| effect_raw.to_owned());
    let mana_added = if lower.contains("add ") {
        extract_mana_symbols(effect_raw)
    } else {
        Vec::new()
    };
    let targets = extract_targets(effect_raw);
    let duration = detect_duration(&lower, false);
    let uses_x = contains_standalone_x(effect_raw);

    CompiledEffectSummary {
        deal_damage,
        draw_cards,
        destroy_or_exile,
        create_token,
        counters,
        mana_added,
        targets,
        duration,
        uses_x,
        raw_effect: effect_raw.to_owned(),
    }
}

fn extract_mana_symbols(text: &str) -> Vec<ManaSymbolIr> {
    tokenize_oracle_line(text)
        .into_iter()
        .filter_map(|tok| match tok {
            OracleToken::Symbol(sym) => Some(parse_mana_symbol(&sym)),
            _ => None,
        })
        .collect()
}

fn parse_mana_symbol(raw: &str) -> ManaSymbolIr {
    let upper = raw.trim().to_ascii_uppercase();
    if upper == "X" {
        return ManaSymbolIr::VariableX;
    }
    if upper == "T" {
        return ManaSymbolIr::Tap;
    }
    if upper == "Q" {
        return ManaSymbolIr::Untap;
    }
    if upper == "C" {
        return ManaSymbolIr::Colorless;
    }
    if upper == "E" {
        return ManaSymbolIr::Energy;
    }
    if upper == "S" {
        return ManaSymbolIr::Snow;
    }
    if let Ok(n) = upper.parse::<u16>() {
        return ManaSymbolIr::Generic(n);
    }
    if upper.len() == 1
        && let Some(ch) = upper.chars().next()
        && matches!(ch, 'W' | 'U' | 'B' | 'R' | 'G')
    {
        return ManaSymbolIr::Colored(ch);
    }
    if upper.contains("/P") {
        return ManaSymbolIr::Phyrexian(upper);
    }
    if upper.contains('/') {
        return ManaSymbolIr::Hybrid(upper);
    }
    ManaSymbolIr::Raw(raw.to_owned())
}

fn extract_pt_delta(clean: &str) -> Option<(i32, i32)> {
    let mut tokens = tokenize_oracle_line(clean).into_iter().peekable();
    while let Some(tok) = tokens.next() {
        if let OracleToken::PtModifier { power, toughness } = tok {
            let is_counter = matches!(
                tokens.peek(),
                Some(OracleToken::Word(w))
                    if w.eq_ignore_ascii_case("counter") || w.eq_ignore_ascii_case("counters")
            );
            if !is_counter
                && (power.starts_with('+') || power.starts_with('-'))
                && let (Ok(p), Ok(t)) = (power.parse::<i32>(), toughness.parse::<i32>())
            {
                return Some((p, t));
            }
        }
    }
    None
}

fn extract_base_pt(lower: &str) -> Option<(i32, i32)> {
    let idx = lower.find("base power and toughness ")?;
    let after = &lower[idx + "base power and toughness ".len()..];
    for tok in tokenize_oracle_line(after) {
        if let OracleToken::PtModifier { power, toughness } = tok
            && let (Ok(p), Ok(t)) = (power.parse::<i32>(), toughness.parse::<i32>())
        {
            return Some((p, t));
        }
    }
    None
}

fn extract_granted_keywords(lower: &str) -> Vec<String> {
    let grant_markers = [" has ", " have ", " gain ", " gains "];
    let mut found = Vec::new();
    for marker in grant_markers {
        if let Some(pos) = lower.find(marker) {
            let tail = &lower[pos + marker.len()..];
            let clause = tail.split('.').next().unwrap_or(tail);
            for &kw in KNOWN_KEYWORDS {
                if kw == "enchant" || kw == "equip" || kw == "transform" {
                    continue;
                }
                if contains_word(clause, kw) && !found.iter().any(|k: &String| k == kw) {
                    found.push(kw.to_owned());
                }
            }
        }
    }
    found
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    let mut offset = 0;
    while let Some(rel) = haystack[offset..].find(needle) {
        let start = offset + rel;
        let end = start + needle.len();
        let left_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let right_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if left_ok && right_ok {
            return true;
        }
        offset = end;
    }
    false
}

fn extract_targets(text: &str) -> Vec<TargetSelector> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();

    let patterns: &[(&str, TargetKind, ControllerScope, TargetCount)] = &[
        (
            "any target",
            TargetKind::AnyTarget,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "equipped creature",
            TargetKind::AttachedCreature,
            ControllerScope::You,
            TargetCount::Exact(1),
        ),
        (
            "enchanted creature",
            TargetKind::AttachedCreature,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "creatures you control",
            TargetKind::Creature,
            ControllerScope::You,
            TargetCount::All,
        ),
        (
            "target creature you control",
            TargetKind::Creature,
            ControllerScope::You,
            TargetCount::Exact(1),
        ),
        (
            "target creature",
            TargetKind::Creature,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target nonland permanent",
            TargetKind::NonlandPermanent,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target permanent",
            TargetKind::Permanent,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target opponent",
            TargetKind::Opponent,
            ControllerScope::Opponent,
            TargetCount::Exact(1),
        ),
        (
            "target player",
            TargetKind::Player,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target spell",
            TargetKind::Spell,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target artifact",
            TargetKind::Artifact,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target enchantment",
            TargetKind::Enchantment,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target planeswalker",
            TargetKind::Planeswalker,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target battle",
            TargetKind::Battle,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "target land",
            TargetKind::Land,
            ControllerScope::Any,
            TargetCount::Exact(1),
        ),
        (
            "each player",
            TargetKind::EachPlayer,
            ControllerScope::Each,
            TargetCount::All,
        ),
    ];

    let mut remaining = lower.clone();
    for &(phrase, kind, controller_scope, count) in patterns {
        if remaining.contains(phrase) {
            let mut qualifiers = Vec::new();
            if lower.contains("non-aura") {
                qualifiers.push("non-Aura".to_owned());
            }
            if lower.contains("tapped") {
                qualifiers.push("tapped".to_owned());
            }
            if lower.contains("attacking") {
                qualifiers.push("attacking".to_owned());
            }
            let effective_count = if lower.contains("up to ") && count == TargetCount::Exact(1) {
                TargetCount::UpTo(1)
            } else {
                count
            };
            out.push(TargetSelector {
                kind,
                controller_scope,
                count: effective_count,
                qualifiers,
                raw_phrase: phrase.to_owned(),
            });
            remaining = remaining.replace(phrase, &" ".repeat(phrase.len()));
        }
    }

    if out.is_empty() && lower.contains("card") && lower.contains("graveyard") {
        out.push(TargetSelector {
            kind: TargetKind::CardInGraveyard,
            controller_scope: ControllerScope::Any,
            count: TargetCount::Exact(1),
            qualifiers: Vec::new(),
            raw_phrase: "card in a graveyard".to_owned(),
        });
    }

    out
}

fn detect_duration(lower: &str, default_permanent: bool) -> DurationKind {
    if lower.contains("until end of turn") {
        DurationKind::UntilEndOfTurn
    } else if lower.contains("until your next turn") {
        DurationKind::UntilYourNextTurn
    } else if lower.contains("until end of combat") {
        DurationKind::UntilEndOfCombat
    } else if lower.contains("for as long as") && lower.contains("exiled") {
        DurationKind::ForAsLongAsExiled
    } else if lower.contains("as long as you control") {
        DurationKind::AsLongAsControlled
    } else if lower.contains("this turn") {
        DurationKind::ThisTurn
    } else if default_permanent {
        DurationKind::Permanent
    } else {
        DurationKind::OneShot
    }
}

fn extract_x_cost_spec(
    mana_cost: Option<&str>,
    rules: &[CompiledRule],
    normalized_text: &str,
) -> Option<XCostSpec> {
    let in_mana_cost = mana_cost
        .map(extract_mana_symbols)
        .is_some_and(|syms| syms.contains(&ManaSymbolIr::VariableX));
    let in_activated_cost = rules
        .iter()
        .any(|r| matches!(r, CompiledRule::Activated { cost, .. } if cost.has_x));
    let effect_x_references = rules
        .iter()
        .filter(|r| match r {
            CompiledRule::Triggered { effect, .. }
            | CompiledRule::Activated { effect, .. }
            | CompiledRule::SpellEffect { effect, .. } => effect.uses_x,
            CompiledRule::Modal { modal, .. } => {
                modal.modes.iter().any(|m| m.compiled_effect.uses_x)
            }
            _ => false,
        })
        .count();

    if !in_mana_cost && !in_activated_cost && effect_x_references == 0 {
        return None;
    }

    let lower = normalized_text.to_ascii_lowercase();
    let constraint = lower
        .contains("x can't be 0")
        .then(|| "X can't be 0".to_owned());

    Some(XCostSpec {
        in_mana_cost,
        in_activated_cost,
        effect_x_references,
        constraint,
    })
}

fn contains_standalone_x(text: &str) -> bool {
    tokenize_oracle_line(text).into_iter().any(|tok| match tok {
        OracleToken::Symbol(s) => s.eq_ignore_ascii_case("x"),
        OracleToken::Word(w) => w == "X",
        OracleToken::PtModifier { power, toughness } => {
            power.contains('X') || toughness.contains('X')
        }
        _ => false,
    })
}

fn extract_cost_segment(cost_raw: &str, prefix: &str) -> Option<String> {
    let lower = cost_raw.to_ascii_lowercase();
    let start = lower.find(prefix)?;
    let rest = &cost_raw[start..];
    let seg = rest.split(',').next().unwrap_or(rest).trim();
    Some(seg.to_owned())
}

fn extract_pay_life(cost_raw: &str) -> Option<u32> {
    let lower = cost_raw.to_ascii_lowercase();
    let pos = lower.find("pay ")?;
    let after = &lower[pos + 4..];
    let mut parts = after.split_whitespace();
    let num = parts.next()?.parse::<u32>().ok()?;
    let unit = parts.next()?;
    unit.starts_with("life").then_some(num)
}

fn is_loyalty_cost(cost: &str) -> bool {
    let normalized = cost.replace('\u{2212}', "-");
    let digits = normalized
        .strip_prefix('+')
        .or_else(|| normalized.strip_prefix('-'))
        .unwrap_or(&normalized);
    !digits.is_empty() && (digits == "X" || digits.bytes().all(|b| b.is_ascii_digit()))
}

fn is_modal_header(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("choose one")
        || lower.starts_with("choose two")
        || lower.starts_with("choose three")
        || lower.starts_with("choose four")
        || lower.starts_with("choose one or more")
        || lower.starts_with("choose one or both")
}

fn is_bullet_line(line: &str) -> bool {
    line.starts_with('\u{2022}') || line.starts_with("- ") || line.starts_with("* ")
}

fn strip_bullet_prefix(line: &str) -> &str {
    line.trim_start_matches('\u{2022}')
        .trim_start_matches("- ")
        .trim_start_matches("* ")
        .trim()
}

fn split_dash(text: &str) -> Option<(&str, &str)> {
    text.split_once('\u{2014}')
        .or_else(|| text.split_once(" - "))
        .map(|(l, r)| (l.trim(), r.trim()))
}

fn is_saga_chapter_prefix(prefix: &str) -> bool {
    let parts: Vec<&str> = prefix.split(',').map(str::trim).collect();
    !parts.is_empty()
        && parts
            .iter()
            .all(|p| matches!(*p, "I" | "II" | "III" | "IV" | "V" | "VI"))
}

fn strip_reminder_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0usize;
    for ch in line.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}
