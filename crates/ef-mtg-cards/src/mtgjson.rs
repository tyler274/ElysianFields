//! Offline MTGJSON v5 subset importer yielding typed blueprints and diagnostics.

use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ManaCost, ManaSymbol};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ast::{CardBlueprint, CardType, CardTypeLine, EffectNode, Supertype, TargetFilter};

/// Maximum byte length allowed for a single `{...}` mana symbol token.
const MAX_MANA_TOKEN_BYTES: usize = 32;
/// Maximum number of mana symbols allowed in a single mana cost string.
const MAX_MANA_SYMBOLS: usize = 64;

/// Subset of an MTGJSON v5 set payload accepted offline by the card compiler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MtgJsonSet {
    /// Human-readable set name.
    pub name: String,
    /// Short set code (for example, `CMM` or `LTC`).
    pub code: String,
    /// Card entries present in the set payload.
    #[serde(default)]
    pub cards: Vec<MtgJsonCard>,
}

/// Subset of an MTGJSON v5 card entry.
///
/// Deserializes both camelCase MTGJSON v5 keys (`manaCost`, `colorIdentity`,
/// `typeLine`) and snake_case equivalents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MtgJsonCard {
    /// Card name.
    pub name: String,
    /// Optional mana cost string such as `"{2}{U}{U}"`.
    #[serde(default, alias = "mana_cost")]
    pub mana_cost: Option<String>,
    /// Single-letter color identity codes (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    #[serde(default, alias = "color_identity")]
    pub color_identity: Vec<String>,
    /// Printed type line such as `"Legendary Creature - Elf Druid"`.
    #[serde(alias = "type_line")]
    pub type_line: String,
    /// Optional oracle rules text.
    #[serde(default)]
    pub text: Option<String>,
    /// Optional printed power string.
    #[serde(default)]
    pub power: Option<String>,
    /// Optional printed toughness string.
    #[serde(default)]
    pub toughness: Option<String>,
    /// Optional list of keyword ability names.
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// Explicit diagnostic emitted for any oracle clause or field not compiled into AST nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportDiagnostic {
    /// Name of the card producing the diagnostic.
    pub card_name: String,
    /// Unparsed oracle clause or raw field text.
    pub clause: String,
    /// Human-readable explanation of why it was not compiled.
    pub reason: String,
}

/// Result bundle produced by [`parse_mtgjson_set_json`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    /// Set code copied from the source payload.
    pub set_code: String,
    /// Compiled card blueprints (no cards are silently dropped).
    pub blueprints: Vec<CardBlueprint>,
    /// Explicit diagnostics for unparsed oracle clauses or non-numeric stats.
    pub diagnostics: Vec<ImportDiagnostic>,
}

/// Typed errors returned by the offline MTGJSON subset importer.
#[derive(Debug, Error)]
pub enum CardImportError {
    /// Input JSON failed structural deserialization.
    #[error("invalid MTGJSON set payload: {0}")]
    InvalidJson(#[from] serde_json::Error),
    /// A card mana cost string contained invalid syntax or unknown symbols.
    #[error("invalid mana cost `{raw}` for card `{card_name}`: {reason}")]
    InvalidManaCost {
        /// Card carrying the invalid mana cost.
        card_name: String,
        /// Raw mana cost text.
        raw: String,
        /// Failure detail.
        reason: String,
    },
    /// A card color identity entry was not a recognized WUBRG code.
    #[error("invalid color identity symbol `{symbol}` for card `{card_name}`")]
    InvalidColorIdentity {
        /// Card carrying the invalid color identity.
        card_name: String,
        /// Offending symbol string.
        symbol: String,
    },
    /// A card type line contained no recognizable card types.
    #[error("invalid type line `{raw}` for card `{card_name}`: no recognized card type")]
    InvalidTypeLine {
        /// Card carrying the invalid type line.
        card_name: String,
        /// Raw type line text.
        raw: String,
    },
}

/// Parses an offline MTGJSON v5 subset JSON document into compiled [`CardBlueprint`]s.
///
/// Unrecognized oracle clauses are preserved in [`CardBlueprint::oracle_text`] and
/// reported through [`ImportReport::diagnostics`] rather than panicking or dropping cards.
pub fn parse_mtgjson_set_json(raw: &str) -> Result<ImportReport, CardImportError> {
    let set: MtgJsonSet = serde_json::from_str(raw)?;
    let set_slug = slugify(&set.code);
    let mut blueprints = Vec::with_capacity(set.cards.len());
    let mut diagnostics = Vec::new();

    for card in set.cards {
        let mana_cost = match card.mana_cost.as_deref() {
            Some(cost_text) if !cost_text.trim().is_empty() => {
                parse_mana_cost(&card.name, cost_text)?
            }
            _ => ManaCost::default(),
        };

        let color_identity = parse_color_identity(&card.name, &card.color_identity)?;
        let type_line = parse_type_line(&card.name, &card.type_line)?;
        let power_toughness = parse_power_toughness(
            &card.name,
            card.power.as_deref(),
            card.toughness.as_deref(),
            &mut diagnostics,
        );

        let oracle_text = card.text.clone().unwrap_or_default();
        let effects =
            parse_oracle_clauses(&card.name, &oracle_text, &card.keywords, &mut diagnostics);

        let card_id = CardDefId::new(format!("{set_slug}-{}", slugify(&card.name)));
        blueprints.push(CardBlueprint {
            id: card_id,
            name: card.name,
            mana_cost,
            color_identity,
            type_line,
            power_toughness,
            oracle_text,
            keywords: card.keywords,
            effects,
            activated: Vec::new(),
            triggered: Vec::new(),
        });
    }

    Ok(ImportReport {
        set_code: set.code,
        blueprints,
        diagnostics,
    })
}

/// Parses a brace-delimited MTG mana cost string such as `"{2}{U}{U}"`.
pub fn parse_mana_cost(card_name: &str, raw: &str) -> Result<ManaCost, CardImportError> {
    let mut symbols = Vec::new();
    let mut chars = raw.trim().chars().peekable();

    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch != '{' {
            return Err(CardImportError::InvalidManaCost {
                card_name: card_name.to_owned(),
                raw: raw.to_owned(),
                reason: format!("expected '{{', found '{ch}'"),
            });
        }

        if symbols.len() >= MAX_MANA_SYMBOLS {
            return Err(CardImportError::InvalidManaCost {
                card_name: card_name.to_owned(),
                raw: raw.to_owned(),
                reason: format!("exceeds maximum of {MAX_MANA_SYMBOLS} mana symbols"),
            });
        }

        let mut token = String::new();
        let mut closed = false;
        for inner in chars.by_ref() {
            if inner == '}' {
                closed = true;
                break;
            }
            if token.len().saturating_add(inner.len_utf8()) > MAX_MANA_TOKEN_BYTES {
                return Err(CardImportError::InvalidManaCost {
                    card_name: card_name.to_owned(),
                    raw: raw.to_owned(),
                    reason: format!("mana symbol exceeds {MAX_MANA_TOKEN_BYTES} bytes"),
                });
            }
            token.push(inner);
        }

        if !closed || token.is_empty() {
            return Err(CardImportError::InvalidManaCost {
                card_name: card_name.to_owned(),
                raw: raw.to_owned(),
                reason: "unclosed or empty mana symbol".to_owned(),
            });
        }

        symbols.push(parse_mana_symbol(card_name, raw, &token)?);
    }

    Ok(ManaCost::new(symbols))
}

fn parse_mana_symbol(
    card_name: &str,
    raw: &str,
    token: &str,
) -> Result<ManaSymbol, CardImportError> {
    if !token.is_empty()
        && token.bytes().all(|b| b.is_ascii_digit())
        && let Ok(generic) = token.parse::<u32>()
    {
        return Ok(ManaSymbol::Generic(generic));
    }

    if token == "C" {
        return Ok(ManaSymbol::Colorless);
    }
    if token == "X" {
        return Ok(ManaSymbol::VariableX);
    }

    if let Some(color) = parse_color_code(token) {
        return Ok(ManaSymbol::Colored(color));
    }

    if let Some((lhs, rhs)) = token.split_once('/') {
        if rhs == "P"
            && let Some(color) = parse_color_code(lhs)
        {
            return Ok(ManaSymbol::Phyrexian(color));
        }
        if let (Some(a), Some(b)) = (parse_color_code(lhs), parse_color_code(rhs)) {
            return Ok(ManaSymbol::Hybrid(a, b));
        }
    }

    Err(CardImportError::InvalidManaCost {
        card_name: card_name.to_owned(),
        raw: raw.to_owned(),
        reason: format!("unsupported mana symbol '{{{token}}}'"),
    })
}

fn parse_color_identity(
    card_name: &str,
    codes: &[String],
) -> Result<ColorIdentity, CardImportError> {
    let mut identity = ColorIdentity::EMPTY;
    for code in codes {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }
        let color =
            parse_color_code(trimmed).ok_or_else(|| CardImportError::InvalidColorIdentity {
                card_name: card_name.to_owned(),
                symbol: trimmed.to_owned(),
            })?;
        identity = identity.union(ColorIdentity::from_color(color));
    }
    Ok(identity)
}

fn parse_color_code(code: &str) -> Option<Color> {
    match code {
        "W" => Some(Color::White),
        "U" => Some(Color::Blue),
        "B" => Some(Color::Black),
        "R" => Some(Color::Red),
        "G" => Some(Color::Green),
        _ => None,
    }
}

fn parse_type_line(card_name: &str, raw: &str) -> Result<CardTypeLine, CardImportError> {
    let (left, right) = split_type_line(raw);
    let mut supertypes = Vec::new();
    let mut types = Vec::new();

    for word in left.split_whitespace() {
        match word {
            "Basic" => supertypes.push(Supertype::Basic),
            "Legendary" => supertypes.push(Supertype::Legendary),
            "Snow" => supertypes.push(Supertype::Snow),
            "Land" => types.push(CardType::Land),
            "Creature" => types.push(CardType::Creature),
            "Artifact" => types.push(CardType::Artifact),
            "Enchantment" => types.push(CardType::Enchantment),
            "Instant" => types.push(CardType::Instant),
            "Sorcery" => types.push(CardType::Sorcery),
            "Planeswalker" => types.push(CardType::Planeswalker),
            "Battle" => types.push(CardType::Battle),
            _ => {}
        }
    }

    if types.is_empty() {
        return Err(CardImportError::InvalidTypeLine {
            card_name: card_name.to_owned(),
            raw: raw.to_owned(),
        });
    }

    let subtypes = right
        .map(|s| s.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();

    Ok(CardTypeLine::new(supertypes, types, subtypes))
}

fn split_type_line(raw: &str) -> (&str, Option<&str>) {
    if let Some((left, right)) = raw.split_once('\u{2014}') {
        return (left.trim(), Some(right.trim()));
    }
    if let Some((left, right)) = raw.split_once('\u{2013}') {
        return (left.trim(), Some(right.trim()));
    }
    if let Some((left, right)) = raw.split_once(" - ") {
        return (left.trim(), Some(right.trim()));
    }
    (raw.trim(), None)
}

fn parse_power_toughness(
    card_name: &str,
    power: Option<&str>,
    toughness: Option<&str>,
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> Option<(i32, i32)> {
    let (Some(p_str), Some(t_str)) = (power, toughness) else {
        return None;
    };
    let p_trimmed = p_str.trim();
    let t_trimmed = t_str.trim();
    if p_trimmed.is_empty() || t_trimmed.is_empty() {
        return None;
    }
    match (p_trimmed.parse::<i32>(), t_trimmed.parse::<i32>()) {
        (Ok(p), Ok(t)) => Some((p, t)),
        (Err(_), _) | (_, Err(_)) => {
            diagnostics.push(ImportDiagnostic {
                card_name: card_name.to_owned(),
                clause: format!("{p_trimmed}/{t_trimmed}"),
                reason: "non-numeric power/toughness requires characteristic-defining rules"
                    .to_owned(),
            });
            None
        }
    }
}

fn parse_oracle_clauses(
    card_name: &str,
    text: &str,
    keywords: &[String],
    diagnostics: &mut Vec<ImportDiagnostic>,
) -> Vec<EffectNode> {
    let mut effects = Vec::new();
    for line in text.lines() {
        for raw_clause in line.split('.') {
            let clause = raw_clause.trim();
            if clause.is_empty() {
                continue;
            }
            if is_keyword_only_clause(clause, keywords) {
                continue;
            }
            if let Some(effect) = compile_single_clause(clause) {
                effects.push(effect);
            } else {
                diagnostics.push(ImportDiagnostic {
                    card_name: card_name.to_owned(),
                    clause: clause.to_owned(),
                    reason: "unsupported oracle clause for subset AST compiler".to_owned(),
                });
            }
        }
    }
    effects
}

fn is_keyword_only_clause(clause: &str, keywords: &[String]) -> bool {
    if keywords.is_empty() {
        return false;
    }
    clause.split(',').all(|part| {
        let trimmed = part.trim();
        !trimmed.is_empty() && keywords.iter().any(|kw| kw.eq_ignore_ascii_case(trimmed))
    })
}

fn compile_single_clause(clause: &str) -> Option<EffectNode> {
    let lower = clause.to_ascii_lowercase();

    if lower == "draw a card" {
        return Some(EffectNode::DrawCards { count: 1 });
    }
    if let Some(count) = extract_number_between(&lower, "draw ", " card") {
        return Some(EffectNode::DrawCards { count });
    }
    if let Some(amount) = extract_number_between(&lower, "deals ", " damage") {
        return Some(EffectNode::DealDamage { amount });
    }
    if lower == "destroy target creature" {
        return Some(EffectNode::DestroyTarget {
            filter: TargetFilter::Creature,
        });
    }
    if lower == "destroy target artifact or enchantment" {
        return Some(EffectNode::DestroyTarget {
            filter: TargetFilter::ArtifactOrEnchantment,
        });
    }
    if lower == "destroy target nonland permanent" {
        return Some(EffectNode::DestroyTarget {
            filter: TargetFilter::NonlandPermanent,
        });
    }
    if lower == "exile target creature" {
        return Some(EffectNode::ExileTarget {
            filter: TargetFilter::Creature,
        });
    }
    if lower == "exile target nonland permanent" {
        return Some(EffectNode::ExileTarget {
            filter: TargetFilter::NonlandPermanent,
        });
    }
    if lower == "counter target spell" {
        return Some(EffectNode::CounterSpell);
    }
    if let Some(amount) = extract_number_between(&lower, "gain ", " life") {
        return Some(EffectNode::GainLife { amount });
    }
    if let Some(amount) = extract_number_between(&lower, "loses ", " life")
        .or_else(|| extract_number_between(&lower, "lose ", " life"))
    {
        return Some(EffectNode::LoseLife { amount });
    }

    None
}

fn extract_number_between(haystack: &str, prefix: &str, suffix: &str) -> Option<u32> {
    let start = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start..];
    let end = rest.find(suffix)?;
    let num_str = rest[..end].trim();
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    num_str.parse::<u32>().ok()
}

fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    if out.ends_with('-') {
        let _ = out.pop();
    }
    out
}
