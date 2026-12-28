//! Deterministic 3-tier `OracleIr` to `EffectNode` synthesizer with CR rule citations.

use std::str::FromStr;

use ef_mtg_cards::{EffectNode, RampEntry, TargetFilter};
use ef_mtg_cr::{ComprehensiveRules, RuleNumber};
use ef_mtg_oracle::{CardLayout, OracleIr, compile_oracle_text};
use ef_mtg_rules::{Color, CounterKind};
use serde::{Deserialize, Serialize};

use crate::formats::{ImportFormat, NormalizedSetImport, RawImportCard};
use crate::hash::Fnv1a64;

/// Automation tier assigned to an imported card after clause lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SynthesisTier {
    /// Every clause lowered cleanly into typed `EffectNode`s or evergreen keywords.
    AutoComplete,
    /// At least one clause lowered, while one or more complex clauses need swarm completion.
    PartialAssist,
    /// No clauses lowered automatically; full swarm/manual rule authoring is required.
    ManualSwarmRequired,
}

impl SynthesisTier {
    /// Canonical snake_case label for this synthesis tier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AutoComplete => "auto_complete",
            Self::PartialAssist => "partial_assist",
            Self::ManualSwarmRequired => "manual_swarm_required",
        }
    }
}

/// Concise Comprehensive Rules reference attached to an unresolved clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrRuleExcerpt {
    /// Official CR identifier (for example, `"613.8"`, `"614"`, `"727"`).
    pub rule_id: String,
    /// Short summary extracted from `ef-mtg-cr` or the built-in CR citation catalog.
    pub summary: String,
}

/// Detailed diagnostic for an oracle clause that could not be fully auto-synthesized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedClause {
    /// Verbatim clause text preserved for swarm authoring.
    pub clause_text: String,
    /// Explanation of why deterministic lowering stopped here.
    pub reason: String,
    /// Relevant Comprehensive Rules excerpts.
    pub cr_citations: Vec<CrRuleExcerpt>,
    /// Recommended workspace crates to consult or extend when completing this rule.
    pub suggested_crates: Vec<String>,
}

/// Per-card synthesis output combining `OracleIr`, typed `EffectNode`s, and diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SynthesizedCardRule {
    /// Canonical card display name.
    pub card_name: String,
    /// Set code containing this card.
    pub set_code: String,
    /// Collector number or stable card identifier.
    pub collector_number: String,
    /// Universal card layout variant.
    pub layout: CardLayout,
    /// Assigned 3-tier automation classification.
    pub tier: SynthesisTier,
    /// Compiled `OracleIr` clauses from `ef-mtg-oracle`.
    pub oracle_ir: Vec<OracleIr>,
    /// Deterministically lowered typed `EffectNode` sequence.
    pub effects: Vec<EffectNode>,
    /// Remaining clauses requiring swarm/manual completion.
    pub unresolved: Vec<UnresolvedClause>,
    /// Honest percentage of clauses resolved automatically (`0.0..=100.0`).
    pub coverage_pct: f32,
}

/// Aggregate import and automated rule-synthesis report for an entire set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetImportReport {
    /// Canonical set code.
    pub set_code: String,
    /// Human-readable set name.
    pub set_name: String,
    /// Input JSON format that produced this report.
    pub source_format: ImportFormat,
    /// Total number of cards evaluated.
    pub total_cards: usize,
    /// Count of cards classified as [`SynthesisTier::AutoComplete`].
    pub auto_complete_count: usize,
    /// Count of cards classified as [`SynthesisTier::PartialAssist`].
    pub partial_assist_count: usize,
    /// Count of cards classified as [`SynthesisTier::ManualSwarmRequired`].
    pub manual_swarm_count: usize,
    /// Percentage of cards reaching [`SynthesisTier::AutoComplete`] (`0.0..=100.0`).
    pub auto_synthesis_pct: f32,
    /// Per-card synthesis reports in deterministic order.
    pub cards: Vec<SynthesizedCardRule>,
    /// Deterministic FNV-1a 64-bit fingerprint over the report contents.
    pub import_hash: u64,
}

/// Compiles and deterministically synthesizes typed rules for every card in `import`.
///
/// When `cr_rules_text` is provided and parses via `ef-mtg-cr`, unresolved clause citations
/// pull live rule excerpts directly from the parsed Comprehensive Rules document before
/// falling back to the built-in CR summary table.
#[must_use]
pub fn synthesize_set_rules(
    import: &NormalizedSetImport,
    cr_rules_text: Option<&str>,
) -> SetImportReport {
    let parsed_cr = cr_rules_text.and_then(|text| ComprehensiveRules::parse(text).ok());
    let mut cards = Vec::with_capacity(import.cards.len());
    let mut auto_complete_count = 0usize;
    let mut partial_assist_count = 0usize;
    let mut manual_swarm_count = 0usize;

    for card in &import.cards {
        let synthesized = synthesize_single_card(card, parsed_cr.as_ref());
        match synthesized.tier {
            SynthesisTier::AutoComplete => auto_complete_count += 1,
            SynthesisTier::PartialAssist => partial_assist_count += 1,
            SynthesisTier::ManualSwarmRequired => manual_swarm_count += 1,
        }
        cards.push(synthesized);
    }

    let total_cards = cards.len();
    let auto_synthesis_pct = if total_cards == 0 {
        100.0
    } else {
        (auto_complete_count as f32 / total_cards as f32) * 100.0
    };

    let import_hash = compute_report_hash(import, &cards);

    SetImportReport {
        set_code: import.set_code.clone(),
        set_name: import.set_name.clone(),
        source_format: import.source_format,
        total_cards,
        auto_complete_count,
        partial_assist_count,
        manual_swarm_count,
        auto_synthesis_pct,
        cards,
        import_hash,
    }
}

fn synthesize_single_card(
    card: &RawImportCard,
    parsed_cr: Option<&ComprehensiveRules>,
) -> SynthesizedCardRule {
    let oracle_text = card.combined_oracle_text();
    let (oracle_ir, _ir_metrics) = compile_oracle_text(&oracle_text);

    let mut effects = Vec::new();
    let mut unresolved = Vec::new();
    let mut total_clauses = 0usize;
    let mut resolved_clauses = 0usize;

    for clause in &oracle_ir {
        total_clauses += 1;
        match clause {
            OracleIr::SpellEffect(text) => {
                if let Some(lowered) = lower_effect_text(text) {
                    effects.extend(lowered);
                    resolved_clauses += 1;
                } else {
                    unresolved.push(build_unresolved(
                        text,
                        "spell effect requires custom rule lowering",
                        infer_cr_ids(text, None),
                        infer_suggested_crates(text, None),
                        parsed_cr,
                    ));
                }
            }
            OracleIr::ActivatedAbility { cost, effect } => {
                if is_simple_activation_cost(cost)
                    && let Some(lowered) = lower_effect_text(effect)
                {
                    effects.extend(lowered);
                    resolved_clauses += 1;
                } else {
                    let combined = format!("{cost}: {effect}");
                    let mut ids = infer_cr_ids(&combined, Some("602"));
                    if !is_simple_activation_cost(cost) {
                        push_unique(&mut ids, "601.2f");
                    }
                    unresolved.push(build_unresolved(
                        &combined,
                        "activated ability cost or effect exceeds deterministic lowering",
                        ids,
                        infer_suggested_crates(&combined, Some("ef-mtg-cards")),
                        parsed_cr,
                    ));
                }
            }
            OracleIr::TriggeredAbility { trigger, effect } => {
                let combined = format!("{trigger}, {effect}");
                if !is_complex_trigger(trigger)
                    && let Some(lowered) = lower_effect_text(effect)
                {
                    effects.extend(lowered);
                    resolved_clauses += 1;
                } else {
                    let mut ids = infer_cr_ids(&combined, Some("603"));
                    push_unique(&mut ids, "603");
                    unresolved.push(build_unresolved(
                        &combined,
                        "triggered ability condition or effect requires swarm authoring",
                        ids,
                        infer_suggested_crates(&combined, Some("ef-mtg-rules")),
                        parsed_cr,
                    ));
                }
            }
            OracleIr::ModalSpec { options } => {
                let mut lowered_options = Vec::with_capacity(options.len());
                let mut all_ok = !options.is_empty();
                for opt in options {
                    match lower_effect_text(opt) {
                        Some(mut nodes) if nodes.len() == 1 => {
                            if let Some(node) = nodes.pop() {
                                lowered_options.push(node);
                            }
                        }
                        Some(nodes) if !nodes.is_empty() => {
                            lowered_options.push(EffectNode::Sequence(nodes));
                        }
                        _ => {
                            all_ok = false;
                            break;
                        }
                    }
                }
                if all_ok {
                    effects.push(EffectNode::ModalChoice {
                        choose_count: 1,
                        options: lowered_options,
                    });
                    resolved_clauses += 1;
                } else {
                    let joined = options.join("; ");
                    unresolved.push(build_unresolved(
                        &format!("Choose one \u{2014} {joined}"),
                        "one or more modal choices require manual lowering",
                        infer_cr_ids(&joined, Some("700.2")),
                        infer_suggested_crates(&joined, Some("ef-mtg-cards")),
                        parsed_cr,
                    ));
                }
            }
            OracleIr::KeywordAction(kw) => {
                if is_evergreen_keyword_line(kw) {
                    resolved_clauses += 1;
                } else {
                    unresolved.push(build_unresolved(
                        kw,
                        "non-evergreen keyword requires dedicated rules hook",
                        infer_cr_ids(kw, Some("702")),
                        infer_suggested_crates(kw, Some("ef-mtg-oracle")),
                        parsed_cr,
                    ));
                }
            }
            OracleIr::SubgameSpec {
                starting_life_rule,
                penalty_rule,
            } => {
                let text = format!("{starting_life_rule} {penalty_rule}");
                unresolved.push(build_unresolved(
                    &text,
                    "recursive subgame must bind into ef-mtg-subgames",
                    vec!["727", "730"],
                    vec!["ef-mtg-subgames".to_owned(), "ef-mtg-rules".to_owned()],
                    parsed_cr,
                ));
            }
            OracleIr::ContinuousLayerEffect { layer, rule } => {
                let mut ids = vec![layer_cr_id(*layer), "613.8"];
                if *layer == 6
                    && rule
                        .to_ascii_lowercase()
                        .contains("base power and toughness")
                {
                    push_unique(&mut ids, "613.1g");
                }
                unresolved.push(build_unresolved(
                    rule,
                    "continuous layer interaction requires CR 613.8 dependency evaluation",
                    ids,
                    vec!["ef-mtg-rules".to_owned(), "ef-mtg-subgames".to_owned()],
                    parsed_cr,
                ));
            }
            OracleIr::ReplacementSpec(text) => {
                let mut ids = infer_cr_ids(text, Some("614"));
                push_unique(&mut ids, "614");
                push_unique(&mut ids, "616");
                unresolved.push(build_unresolved(
                    text,
                    "replacement or prevention effect requires CR 614/616 DAG integration",
                    ids,
                    vec!["ef-mtg-rules".to_owned(), "ef-mtg-subgames".to_owned()],
                    parsed_cr,
                ));
            }
            OracleIr::CostSpec(text) => {
                let mut ids = infer_cr_ids(text, Some("601.2f"));
                push_unique(&mut ids, "601.2f");
                unresolved.push(build_unresolved(
                    text,
                    "cost modification, floor, or alternative payment requires casting pipeline hook",
                    ids,
                    vec!["ef-mtg-subgames".to_owned(), "ef-mtg-oracle".to_owned()],
                    parsed_cr,
                ));
            }
            OracleIr::DelayedTrigger { when, effect } => {
                let combined = format!("{when}, {effect}");
                unresolved.push(build_unresolved(
                    &combined,
                    "delayed triggered ability requires CR 603.7 scheduler registration",
                    infer_cr_ids(&combined, Some("603.7")),
                    vec!["ef-mtg-rules".to_owned(), "ef-mtg-cards".to_owned()],
                    parsed_cr,
                ));
            }
            OracleIr::StaticAbility(text) => {
                unresolved.push(build_unresolved(
                    text,
                    "static ability requires continuous state or permission hook",
                    infer_cr_ids(text, Some("604")),
                    infer_suggested_crates(text, Some("ef-mtg-rules")),
                    parsed_cr,
                ));
            }
            OracleIr::FallbackClause(text) => {
                if let Some(lowered) = lower_effect_text(text) {
                    effects.extend(lowered);
                    resolved_clauses += 1;
                } else {
                    unresolved.push(build_unresolved(
                        text,
                        "unclassified oracle clause preserved for swarm rule completion",
                        infer_cr_ids(text, None),
                        infer_suggested_crates(text, Some("ef-mtg-oracle")),
                        parsed_cr,
                    ));
                }
            }
        }
    }

    let tier = if unresolved.is_empty() {
        SynthesisTier::AutoComplete
    } else if !effects.is_empty() {
        SynthesisTier::PartialAssist
    } else {
        SynthesisTier::ManualSwarmRequired
    };

    let coverage_pct = if total_clauses == 0 {
        100.0
    } else {
        (resolved_clauses as f32 / total_clauses as f32) * 100.0
    };

    SynthesizedCardRule {
        card_name: card.name.clone(),
        set_code: card.set_code.clone(),
        collector_number: card.collector_number.clone(),
        layout: card.layout,
        tier,
        oracle_ir,
        effects,
        unresolved,
        coverage_pct,
    }
}

fn lower_effect_text(text: &str) -> Option<Vec<EffectNode>> {
    let mut nodes = Vec::new();
    let mut matched_any = false;

    for raw_sentence in text.split('.') {
        let sentence = raw_sentence.trim();
        if sentence.is_empty() {
            continue;
        }
        let lower = sentence.to_ascii_lowercase();
        // Headless rules kernel does not implement regeneration shields, so
        // `"They can't be regenerated"` after a board wipe is already satisfied.
        if lower == "they can't be regenerated" || lower == "it can't be regenerated" {
            if matched_any {
                continue;
            }
            return None;
        }
        let node = lower_single_sentence(sentence, &lower)?;
        nodes.push(node);
        matched_any = true;
    }

    if matched_any { Some(nodes) } else { None }
}

fn lower_single_sentence(sentence: &str, lower: &str) -> Option<EffectNode> {
    if lower == "counter target spell" {
        return Some(EffectNode::CounterSpell);
    }

    if let Some(tax_node) = parse_tax_or_trigger(lower) {
        return Some(tax_node);
    }

    // Damage.
    if let Some(amount) = parse_damage_amount(lower) {
        return Some(EffectNode::DealDamage { amount });
    }

    // Card draw.
    if let Some(count) = parse_draw_count(lower) {
        return Some(EffectNode::DrawCards { count });
    }

    // Life gain / loss.
    if let Some(amount) = parse_life_amount(lower, &["gain ", "gains "]) {
        return Some(EffectNode::GainLife { amount });
    }
    if let Some(amount) = parse_life_amount(lower, &["lose ", "loses "]) {
        return Some(EffectNode::LoseLife { amount });
    }

    // Mana production.
    if let Some(mana_node) = parse_add_mana(sentence, lower) {
        return Some(mana_node);
    }

    // Destroy / Exile.
    if lower == "destroy all creatures" {
        return Some(EffectNode::DestroyAll {
            filter: TargetFilter::Creature,
        });
    }
    if lower == "destroy all artifacts and enchantments" {
        return Some(EffectNode::DestroyAll {
            filter: TargetFilter::ArtifactOrEnchantment,
        });
    }
    if lower == "destroy all nonland permanents" {
        return Some(EffectNode::DestroyAll {
            filter: TargetFilter::NonlandPermanent,
        });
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
    if lower == "exile target artifact or enchantment" {
        return Some(EffectNode::ExileTarget {
            filter: TargetFilter::ArtifactOrEnchantment,
        });
    }
    if lower == "exile target nonland permanent" {
        return Some(EffectNode::ExileTarget {
            filter: TargetFilter::NonlandPermanent,
        });
    }

    // Basic land ramp.
    if lower.contains("search your library for a basic land")
        && lower.contains("onto the battlefield")
    {
        let tapped = if lower.contains("tapped") {
            RampEntry::Tapped
        } else {
            RampEntry::Untapped
        };
        return Some(EffectNode::RampBasicLand { tapped });
    }

    // Counters.
    if let Some(node) = parse_add_counters(lower) {
        return Some(node);
    }

    // P/T modification until end of turn.
    if let Some(node) = parse_pt_mod(lower) {
        return Some(node);
    }

    // Token creation.
    if let Some(node) = parse_create_token(sentence, lower) {
        return Some(node);
    }

    None
}

fn parse_damage_amount(lower: &str) -> Option<u32> {
    if !(lower.contains("deals ") || lower.contains("deal ")) || !lower.contains(" damage") {
        return None;
    }
    // Reject dynamic or multi-target conditional damage clauses that need custom evaluation.
    if lower.contains(" x ")
        || lower.contains("divided")
        || lower.contains("equal to")
        || lower.contains("for each")
    {
        return None;
    }
    extract_word_or_number_between(lower, "deals ", " damage")
        .or_else(|| extract_word_or_number_between(lower, "deal ", " damage"))
}

fn parse_draw_count(lower: &str) -> Option<u32> {
    if lower == "draw a card" || lower == "you draw a card" {
        return Some(1);
    }
    if lower.contains(" x ") || lower.contains("equal to") || lower.contains("for each") {
        return None;
    }
    extract_word_or_number_between(lower, "draw ", " card")
}

fn parse_life_amount(lower: &str, verbs: &[&str]) -> Option<u32> {
    if lower.contains("half") || lower.contains("equal to") || lower.contains("for each") {
        return None;
    }
    for verb in verbs {
        if let Some(amount) = extract_word_or_number_between(lower, verb, " life") {
            return Some(amount);
        }
    }
    None
}

fn parse_add_mana(sentence: &str, lower: &str) -> Option<EffectNode> {
    let idx = lower.find("add ")?;
    // Ignore complex conditional mana clauses (`spend this mana only`, `for each`, etc.).
    if lower.contains("for each") || lower.contains("spend this mana") {
        return None;
    }
    let rest = sentence[idx + 4..].trim();
    let rest_lower = rest.to_ascii_lowercase();

    if rest_lower.starts_with("one mana of any color") {
        return Some(EffectNode::AddMana {
            colors: Color::ALL.to_vec(),
        });
    }

    let mut colorless = 0u32;
    let mut colors = Vec::new();
    let mut chars = rest.chars().peekable();
    let mut saw_symbol = false;

    while let Some(ch) = chars.next() {
        if ch == '{' {
            let mut token = String::new();
            let mut closed = false;
            for inner in chars.by_ref() {
                if inner == '}' {
                    closed = true;
                    break;
                }
                token.push(inner);
            }
            if !closed {
                return None;
            }
            saw_symbol = true;
            match token.as_str() {
                "C" => colorless += 1,
                "W" => colors.push(Color::White),
                "U" => colors.push(Color::Blue),
                "B" => colors.push(Color::Black),
                "R" => colors.push(Color::Red),
                "G" => colors.push(Color::Green),
                _ => return None,
            }
        }
    }

    if !saw_symbol {
        return None;
    }
    if colorless > 0 && colors.is_empty() {
        Some(EffectNode::AddColorlessMana { amount: colorless })
    } else if !colors.is_empty() && colorless == 0 {
        Some(EffectNode::AddMana { colors })
    } else {
        Some(EffectNode::Sequence(vec![
            EffectNode::AddColorlessMana { amount: colorless },
            EffectNode::AddMana { colors },
        ]))
    }
}

fn parse_add_counters(lower: &str) -> Option<EffectNode> {
    if !lower.starts_with("put ") || !lower.contains(" counter") {
        return None;
    }
    if lower.contains("twice") || lower.contains("instead") {
        return None;
    }
    let (kind, needle) = if lower.contains("+1/+1 counter") {
        (CounterKind::PlusOnePlusOne, "+1/+1 counter")
    } else if lower.contains("-1/-1 counter") {
        (CounterKind::MinusOneMinusOne, "-1/-1 counter")
    } else if lower.contains("loyalty counter") {
        (CounterKind::Loyalty, "loyalty counter")
    } else if lower.contains("charge counter") {
        (CounterKind::Charge, "charge counter")
    } else if lower.contains("lore counter") {
        (CounterKind::Lore, "lore counter")
    } else if lower.contains("stun counter") {
        (CounterKind::Stun, "stun counter")
    } else if lower.contains("poison counter") {
        (CounterKind::Poison, "poison counter")
    } else {
        return None;
    };
    let count = extract_word_or_number_between(lower, "put ", needle)?;
    Some(EffectNode::AddCounters { kind, count })
}

fn parse_pt_mod(lower: &str) -> Option<EffectNode> {
    if !lower.contains("until end of turn") {
        return None;
    }
    let marker = if let Some(idx) = lower.find("gets ") {
        idx + 5
    } else {
        let idx = lower.find("get ")?;
        idx + 4
    };
    let token = lower[marker..].split_whitespace().next()?;
    let (p_str, t_str) = token.split_once('/')?;
    let power_delta = p_str.parse::<i32>().ok()?;
    let toughness_delta = t_str.parse::<i32>().ok()?;
    Some(EffectNode::ModifyPtUntilEot {
        power_delta,
        toughness_delta,
    })
}

fn parse_create_token(sentence: &str, lower: &str) -> Option<EffectNode> {
    if !lower.starts_with("create ") || !lower.contains(" creature token") {
        return None;
    }
    let after_create = sentence[7..].trim();
    let mut words = after_create.split_whitespace();
    let count_word = words.next()?;
    let count = parse_count_word(count_word)?;
    let pt_token = words.next()?;
    let (p_str, t_str) = pt_token.split_once('/')?;
    let power = p_str.parse::<i32>().ok()?;
    let toughness = t_str.parse::<i32>().ok()?;

    let mut colors = Vec::new();
    let mut name_parts = Vec::new();
    for word in words {
        let w_lower = word.to_ascii_lowercase();
        if w_lower == "creature" {
            break;
        }
        match w_lower.as_str() {
            "white" => colors.push(Color::White),
            "blue" => colors.push(Color::Blue),
            "black" => colors.push(Color::Black),
            "red" => colors.push(Color::Red),
            "green" => colors.push(Color::Green),
            "colorless" => {}
            _ => name_parts.push(word),
        }
    }
    let name = if name_parts.is_empty() {
        "Token".to_owned()
    } else {
        name_parts.join(" ")
    };

    if count == 0 || count > MAX_INLINE_TOKENS {
        return None;
    }
    let token_node = EffectNode::CreateToken {
        name,
        power,
        toughness,
        colors,
    };
    if count == 1 {
        Some(token_node)
    } else {
        Some(EffectNode::Sequence(vec![token_node; count as usize]))
    }
}

/// Upper bound on inline repeated `CreateToken` nodes synthesized from a single sentence.
const MAX_INLINE_TOKENS: u32 = 100;

fn parse_tax_or_trigger(lower: &str) -> Option<EffectNode> {
    let (effect_part, rest) = lower.split_once(" unless ")?;
    let tax_start = rest.find('{')? + 1;
    let tax_end = rest[tax_start..].find('}')? + tax_start;
    let tax_str = &rest[tax_start..tax_end];
    if tax_str.is_empty() || !tax_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let generic_tax = tax_str.parse::<u32>().ok()?;
    let fallback = lower_single_sentence(effect_part.trim(), effect_part.trim())?;
    Some(EffectNode::TaxOrTrigger {
        generic_tax,
        fallback_effect: Box::new(fallback),
    })
}

fn extract_word_or_number_between(haystack: &str, prefix: &str, suffix: &str) -> Option<u32> {
    let start = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start..];
    let end = rest.find(suffix)?;
    parse_count_word(rest[..end].trim())
}

fn parse_count_word(raw: &str) -> Option<u32> {
    let cleaned = raw.trim().to_ascii_lowercase();
    if !cleaned.is_empty()
        && cleaned.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = cleaned.parse::<u32>()
    {
        return Some(n);
    }
    match cleaned.as_str() {
        "a" | "an" | "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        _ => None,
    }
}

fn is_simple_activation_cost(cost: &str) -> bool {
    let trimmed = cost.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Accept pure brace symbols like `{T}`, `{1}{R}`, `{2}, {T}`.
    let stripped = trimmed.replace([',', ' '], "");
    let mut chars = stripped.chars();
    let mut count = 0usize;
    while let Some(ch) = chars.next() {
        if ch != '{' {
            return false;
        }
        let mut closed = false;
        let mut inner_len = 0usize;
        for inner in chars.by_ref() {
            if inner == '}' {
                closed = true;
                break;
            }
            inner_len += 1;
        }
        if !closed || inner_len == 0 {
            return false;
        }
        count += 1;
    }
    count > 0
}

fn is_complex_trigger(trigger: &str) -> bool {
    let lower = trigger.to_ascii_lowercase();
    lower.contains("instead")
        || lower.contains("searching your library")
        || lower.contains("subgame")
        || lower.contains("phased")
        || lower.contains("mutates")
        || lower.contains("becomes night")
        || lower.contains("becomes day")
        || lower.contains("copy of")
}

fn is_evergreen_keyword_line(line: &str) -> bool {
    const EVERGREEN: &[&str] = &[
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
        "defender",
        "first strike",
        "double strike",
        "menace",
        "shroud",
        "skulk",
        "fear",
        "intimidate",
        "shadow",
        "horsemanship",
    ];
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    !parts.is_empty()
        && parts.iter().all(|part| {
            let clean = part.trim_end_matches('.').to_ascii_lowercase();
            EVERGREEN.contains(&clean.as_str())
        })
}

fn layer_cr_id(layer: u8) -> &'static str {
    match layer {
        1 => "613.1a",
        2 => "613.1b",
        3 => "613.1c",
        4 => "613.1d",
        5 => "613.1e",
        6 => "613.1f",
        7 => "613.1g",
        _ => "613",
    }
}

fn infer_cr_ids(text: &str, default_id: Option<&'static str>) -> Vec<&'static str> {
    let lower = text.to_ascii_lowercase();
    let mut ids = Vec::new();
    if lower.contains("subgame") {
        push_unique(&mut ids, "727");
        push_unique(&mut ids, "730");
    }
    if lower.contains("searching your library") && lower.contains("may cast") {
        push_unique(&mut ids, "601.2");
        push_unique(&mut ids, "701.19");
    }
    if lower.contains("lose all abilities") || lower.contains("base power and toughness") {
        push_unique(&mut ids, "613.1f");
        push_unique(&mut ids, "613.1g");
        push_unique(&mut ids, "613.8");
    }
    if lower.contains("instead") || lower.contains("twice that many") {
        push_unique(&mut ids, "614");
        push_unique(&mut ids, "616");
    }
    if lower.contains("cost less than") || lower.contains("costs three mana") {
        push_unique(&mut ids, "601.2f");
    }
    if lower.contains("morph") || lower.contains("disguise") || lower.contains("face down") {
        push_unique(&mut ids, "708");
    }
    if lower.contains("phasing") || lower.contains("phases out") {
        push_unique(&mut ids, "702.26");
    }
    if lower.contains("daybound") || lower.contains("nightbound") || lower.contains("becomes night")
    {
        push_unique(&mut ids, "732");
    }
    if lower.contains("mutate") {
        push_unique(&mut ids, "731");
    }
    if lower.contains("copy of") {
        push_unique(&mut ids, "707");
    }
    if lower.contains("toughness break")
        || lower.contains("ultimate")
        || lower.contains("boss saga")
    {
        push_unique(&mut ids, "714");
    }
    if ids.is_empty()
        && let Some(fallback) = default_id
    {
        ids.push(fallback);
    }
    if ids.is_empty() {
        ids.push("608");
    }
    ids
}

fn infer_suggested_crates(text: &str, default_crate: Option<&'static str>) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut crates: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !crates.iter().any(|existing| existing == name) {
            crates.push(name.to_owned());
        }
    };

    if lower.contains("subgame")
        || lower.contains("instead")
        || lower.contains("twice that many")
        || lower.contains("lose all abilities")
        || lower.contains("cost less than")
        || lower.contains("costs three mana")
        || (lower.contains("searching your library") && lower.contains("may cast"))
    {
        add("ef-mtg-subgames");
    }
    if lower.contains("morph")
        || lower.contains("disguise")
        || lower.contains("face down")
        || lower.contains("phasing")
        || lower.contains("daybound")
        || lower.contains("nightbound")
        || lower.contains("mutate")
        || lower.contains("copy of")
    {
        add("ef-mtg-oracle");
    }
    if lower.contains("ultimate")
        || lower.contains("toughness break")
        || lower.contains("weakness")
        || lower.contains("boss saga")
    {
        add("ef-hsr-sets");
    }
    if let Some(def) = default_crate {
        add(def);
    }
    add("ef-mtg-cards");
    crates
}

fn build_unresolved(
    clause_text: &str,
    reason: &str,
    rule_ids: Vec<&'static str>,
    suggested_crates: Vec<String>,
    parsed_cr: Option<&ComprehensiveRules>,
) -> UnresolvedClause {
    let cr_citations = rule_ids
        .into_iter()
        .map(|id| lookup_cr_excerpt(id, parsed_cr))
        .collect();
    UnresolvedClause {
        clause_text: clause_text.to_owned(),
        reason: reason.to_owned(),
        cr_citations,
        suggested_crates,
    }
}

fn lookup_cr_excerpt(rule_id: &str, parsed_cr: Option<&ComprehensiveRules>) -> CrRuleExcerpt {
    if let Some(cr) = parsed_cr
        && let Ok(num) = RuleNumber::from_str(rule_id)
        && let Some(entry) = cr.get_rule(num)
    {
        let summary = entry
            .text
            .lines()
            .next()
            .unwrap_or(entry.text.as_str())
            .trim()
            .to_owned();
        return CrRuleExcerpt {
            rule_id: rule_id.to_owned(),
            summary,
        };
    }

    CrRuleExcerpt {
        rule_id: rule_id.to_owned(),
        summary: builtin_cr_summary(rule_id).to_owned(),
    }
}

fn builtin_cr_summary(rule_id: &str) -> &'static str {
    match rule_id {
        "601.2" => "Casting spells: steps from proposing a spell through paying total costs.",
        "601.2f" => "Total cost determination: increases, reductions, and minimum cost floors.",
        "602" => "Activated abilities: cost payment, mana abilities, and stack placement.",
        "603" => "Triggered abilities: event detection, APNAP ordering, and resolution.",
        "603.7" => "Delayed triggered abilities fire once at a specified future event or step.",
        "604" => "Static abilities generate continuous effects while the source is in play.",
        "608" => "Resolving spells and abilities: execute instructions in printed order.",
        "613" => "Interaction of continuous effects across ordered layers 1 through 7.",
        "613.1a" => "Layer 1: Copy effects modifying copiable values.",
        "613.1b" => "Layer 2: Control-changing effects.",
        "613.1c" => "Layer 3: Text-changing effects.",
        "613.1d" => "Layer 4: Type-changing effects.",
        "613.1e" => "Layer 5: Color-changing effects.",
        "613.1f" => "Layer 6: Ability-adding and ability-removing effects.",
        "613.1g" => "Layer 7: Power- and toughness-changing effects and sublayers.",
        "613.8" => "Dependency ordering between continuous effects in the same layer.",
        "614" => "Replacement and prevention effects modifying events as they happen.",
        "616" => "Interaction of multiple replacement or prevention effects on one event.",
        "700.2" => "Modal spells and abilities requiring selection of modes on cast/activation.",
        "701.19" => "Searching a library: deck ordering, hidden zones, and post-search shuffle.",
        "702" => "Keyword abilities requiring dedicated engine semantics.",
        "702.26" => "Phasing: phased-out permanents are treated as though they do not exist.",
        "707" => "Copying objects and applying copy-effect exceptions.",
        "708" => "Face-down spells and permanents (2/2 colorless nameless characteristics).",
        "714" => "Saga enchantments and sequential chapter progression.",
        "727" => "Subgames: nested game instances using remaining libraries as decks.",
        "730" => "Subgame/alternate state tracking (legacy/modern CR edition cross-reference).",
        "731" => "Mutate / merged permanents combining abilities under the top component.",
        "732" => "Day and night global designation transitions based on spells cast.",
        _ => "Comprehensive Rules section requiring manual review during rule completion.",
    }
}

fn push_unique<'a>(target: &mut Vec<&'a str>, value: &'a str) {
    if !target.contains(&value) {
        target.push(value);
    }
}

fn compute_report_hash(import: &NormalizedSetImport, cards: &[SynthesizedCardRule]) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str(&import.set_code);
    hasher.write_str(&import.set_name);
    hasher.write_str(import.source_format.as_str());
    hasher.write_usize(cards.len());
    for card in cards {
        hasher.write_str(&card.card_name);
        hasher.write_str(&card.collector_number);
        hasher.write_str(card.layout.as_str());
        hasher.write_str(card.tier.as_str());
        let effects_json = serde_json::to_string(&card.effects).unwrap_or_default();
        hasher.write_str(&effects_json);
        hasher.write_usize(card.unresolved.len());
        for clause in &card.unresolved {
            hasher.write_str(&clause.clause_text);
            for cite in &clause.cr_citations {
                hasher.write_str(&cite.rule_id);
            }
        }
    }
    hasher.finish()
}
