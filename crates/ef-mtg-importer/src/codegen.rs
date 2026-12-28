//! Clean, deterministic Rust module and test-scaffold code generation from [`SetImportReport`].

use std::fmt::Write as _;

use ef_mtg_cards::{EffectNode, RampEntry, TargetFilter};
use ef_mtg_rules::{Color, CounterKind};
use serde::{Deserialize, Serialize};

use crate::hash::Fnv1a64;
use crate::swarm_assist::slugify_ident;
use crate::synthesizer::{SetImportReport, SynthesisTier, SynthesizedCardRule};

/// Generated Rust source module and unit test suite for an imported MTG set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedRustBundle {
    /// Canonical set code.
    pub set_code: String,
    /// Emitted Rust module source code.
    pub module_code: String,
    /// Emitted Rust unit test scaffold source code.
    pub test_code: String,
    /// Number of cards emitted with complete typed `EffectNode` builders.
    pub auto_complete_count: usize,
    /// Number of cards emitted with `// SWARM_TODO` completion stubs.
    pub stub_count: usize,
    /// Deterministic FNV-1a 64-bit hash over `module_code` and `test_code`.
    pub code_hash: u64,
}

#[derive(Default)]
struct ImportFlags {
    bits: u8,
}

impl ImportFlags {
    const TARGET_FILTER: u8 = 1 << 0;
    const RAMP_ENTRY: u8 = 1 << 1;
    const COLOR: u8 = 1 << 2;
    const COUNTER_KIND: u8 = 1 << 3;

    const fn has(&self, flag: u8) -> bool {
        (self.bits & flag) != 0
    }

    fn scan_effect(&mut self, node: &EffectNode) {
        match node {
            EffectNode::DestroyTarget { .. }
            | EffectNode::DestroyAll { .. }
            | EffectNode::ExileTarget { .. } => self.bits |= Self::TARGET_FILTER,
            EffectNode::RampBasicLand { .. } => self.bits |= Self::RAMP_ENTRY,
            EffectNode::CreateToken { colors, .. } | EffectNode::AddMana { colors } => {
                if !colors.is_empty() {
                    self.bits |= Self::COLOR;
                }
            }
            EffectNode::AddCounters { .. } => self.bits |= Self::COUNTER_KIND,
            EffectNode::ModalChoice { options, .. } | EffectNode::Sequence(options) => {
                for opt in options {
                    self.scan_effect(opt);
                }
            }
            EffectNode::TaxOrTrigger {
                fallback_effect, ..
            } => self.scan_effect(fallback_effect),
            EffectNode::DealDamage { .. }
            | EffectNode::DrawCards { .. }
            | EffectNode::GainLife { .. }
            | EffectNode::LoseLife { .. }
            | EffectNode::AddColorlessMana { .. }
            | EffectNode::ModifyPtUntilEot { .. }
            | EffectNode::CounterSpell => {}
        }
    }
}

/// Generates a deterministic Rust module and matching test file from `report`.
#[must_use]
pub fn generate_rust_set_module(report: &SetImportReport) -> GeneratedRustBundle {
    let mut sorted_cards: Vec<&SynthesizedCardRule> = report.cards.iter().collect();
    sorted_cards.sort_by(|a, b| {
        (a.collector_number.as_str(), a.card_name.as_str())
            .cmp(&(b.collector_number.as_str(), b.card_name.as_str()))
    });

    let mut flags = ImportFlags::default();
    for card in &sorted_cards {
        for effect in &card.effects {
            flags.scan_effect(effect);
        }
    }

    let safe_set_code = sanitize_comment(&report.set_code);
    let safe_set_name = sanitize_comment(&report.set_name);
    let mut module_code = String::new();
    let _ = writeln!(
        module_code,
        "//! Generated rule builders for set `{safe_set_code}` ({safe_set_name}).",
    );
    let _ = writeln!(
        module_code,
        "//! Auto-complete: {} / {} ({:.1}%). Import hash: {:#018x}.",
        report.auto_complete_count,
        report.total_cards,
        report.auto_synthesis_pct,
        report.import_hash
    );
    let _ = writeln!(module_code);

    let mut card_imports = vec!["EffectNode"];
    if flags.has(ImportFlags::RAMP_ENTRY) {
        card_imports.push("RampEntry");
    }
    if flags.has(ImportFlags::TARGET_FILTER) {
        card_imports.push("TargetFilter");
    }
    let _ = writeln!(
        module_code,
        "use ef_mtg_cards::{{{}}};",
        card_imports.join(", ")
    );

    let mut rule_imports = Vec::new();
    if flags.has(ImportFlags::COLOR) {
        rule_imports.push("Color");
    }
    if flags.has(ImportFlags::COUNTER_KIND) {
        rule_imports.push("CounterKind");
    }
    if !rule_imports.is_empty() {
        let _ = writeln!(
            module_code,
            "use ef_mtg_rules::{{{}}};",
            rule_imports.join(", ")
        );
    }
    let _ = writeln!(module_code);

    let mut auto_complete_count = 0usize;
    let mut stub_count = 0usize;
    let mut test_code = String::new();
    let _ = writeln!(
        test_code,
        "//! Generated unit test scaffolds for set `{safe_set_code}` ({safe_set_name}).",
    );
    let _ = writeln!(test_code);

    let mut manifest_names = Vec::with_capacity(sorted_cards.len());

    for card in &sorted_cards {
        let slug = slugify_ident(&card.card_name);
        manifest_names.push(format!("{:?}", card.card_name));

        let safe_card_name = sanitize_comment(&card.card_name);
        let _ = writeln!(
            module_code,
            "/// Synthesized rule builder for `{safe_card_name}` (tier: `{}`).",
            card.tier.as_str()
        );
        let _ = writeln!(module_code, "#[must_use]");
        let _ = writeln!(
            module_code,
            "pub fn card_{slug}_effects() -> Vec<EffectNode> {{"
        );

        if card.tier == SynthesisTier::AutoComplete {
            auto_complete_count += 1;
            if card.effects.is_empty() {
                let _ = writeln!(module_code, "    Vec::new()");
            } else {
                let _ = writeln!(module_code, "    vec![");
                for effect in &card.effects {
                    let _ = writeln!(module_code, "        {},", format_effect_node(effect));
                }
                let _ = writeln!(module_code, "    ]");
            }

            let _ = writeln!(test_code, "#[test]");
            let _ = writeln!(test_code, "fn card_{slug}_auto_complete() {{");
            let _ = writeln!(test_code, "    let effects = card_{slug}_effects();");
            if card.effects.is_empty() {
                let _ = writeln!(test_code, "    assert!(effects.is_empty());");
            } else {
                let _ = writeln!(
                    test_code,
                    "    assert_eq!(effects.len(), {});",
                    card.effects.len()
                );
            }
            let _ = writeln!(test_code, "}}");
            let _ = writeln!(test_code);
        } else {
            stub_count += 1;
            for clause in &card.unresolved {
                let _ = writeln!(
                    module_code,
                    "    // SWARM_TODO({}): {}",
                    card.tier.as_str(),
                    sanitize_comment(&clause.clause_text)
                );
                for cite in &clause.cr_citations {
                    let _ = writeln!(
                        module_code,
                        "    // CR {}: {}",
                        sanitize_comment(&cite.rule_id),
                        sanitize_comment(&cite.summary)
                    );
                }
                if !clause.suggested_crates.is_empty() {
                    let _ = writeln!(
                        module_code,
                        "    // Suggested crates: {}",
                        sanitize_comment(&clause.suggested_crates.join(", "))
                    );
                }
            }
            if card.effects.is_empty() {
                let _ = writeln!(module_code, "    Vec::new()");
            } else {
                let _ = writeln!(module_code, "    vec![");
                for effect in &card.effects {
                    let _ = writeln!(module_code, "        {},", format_effect_node(effect));
                }
                let _ = writeln!(module_code, "    ]");
            }

            let _ = writeln!(test_code, "#[test]");
            let _ = writeln!(
                test_code,
                "#[ignore = \"SWARM_TODO: complete {}\"]",
                sanitize_comment(&card.card_name)
            );
            let _ = writeln!(test_code, "fn card_{slug}_swarm_stub() {{");
            let _ = writeln!(test_code, "    let _effects = card_{slug}_effects();");
            let _ = writeln!(test_code, "}}");
            let _ = writeln!(test_code);
        }

        let _ = writeln!(module_code, "}}");
        let _ = writeln!(module_code);
    }

    let _ = writeln!(
        module_code,
        "/// Ordered card names included in this generated set module."
    );
    let _ = writeln!(module_code, "#[must_use]");
    let _ = writeln!(
        module_code,
        "pub const fn synthesized_card_names() -> &'static [&'static str] {{"
    );
    let _ = writeln!(module_code, "    &[");
    for name in manifest_names {
        let _ = writeln!(module_code, "        {name},");
    }
    let _ = writeln!(module_code, "    ]");
    let _ = writeln!(module_code, "}}");

    let mut hasher = Fnv1a64::new();
    hasher.write_str(&report.set_code);
    hasher.write_str(&module_code);
    hasher.write_str(&test_code);

    GeneratedRustBundle {
        set_code: report.set_code.clone(),
        module_code,
        test_code,
        auto_complete_count,
        stub_count,
        code_hash: hasher.finish(),
    }
}

fn format_effect_node(node: &EffectNode) -> String {
    match node {
        EffectNode::DealDamage { amount } => {
            format!("EffectNode::DealDamage {{ amount: {amount} }}")
        }
        EffectNode::DrawCards { count } => format!("EffectNode::DrawCards {{ count: {count} }}"),
        EffectNode::GainLife { amount } => format!("EffectNode::GainLife {{ amount: {amount} }}"),
        EffectNode::LoseLife { amount } => format!("EffectNode::LoseLife {{ amount: {amount} }}"),
        EffectNode::CreateToken {
            name,
            power,
            toughness,
            colors,
        } => {
            let color_expr = format_color_vec(colors);
            format!(
                "EffectNode::CreateToken {{ name: {name:?}.to_owned(), power: {power}, toughness: {toughness}, colors: {color_expr} }}"
            )
        }
        EffectNode::AddMana { colors } => {
            let color_expr = format_color_vec(colors);
            format!("EffectNode::AddMana {{ colors: {color_expr} }}")
        }
        EffectNode::AddColorlessMana { amount } => {
            format!("EffectNode::AddColorlessMana {{ amount: {amount} }}")
        }
        EffectNode::ModifyPtUntilEot {
            power_delta,
            toughness_delta,
        } => format!(
            "EffectNode::ModifyPtUntilEot {{ power_delta: {power_delta}, toughness_delta: {toughness_delta} }}"
        ),
        EffectNode::AddCounters { kind, count } => {
            let kind_expr = format_counter_kind(*kind);
            format!("EffectNode::AddCounters {{ kind: {kind_expr}, count: {count} }}")
        }
        EffectNode::DestroyTarget { filter } => {
            format!(
                "EffectNode::DestroyTarget {{ filter: {} }}",
                format_target_filter(*filter)
            )
        }
        EffectNode::DestroyAll { filter } => {
            format!(
                "EffectNode::DestroyAll {{ filter: {} }}",
                format_target_filter(*filter)
            )
        }
        EffectNode::ExileTarget { filter } => {
            format!(
                "EffectNode::ExileTarget {{ filter: {} }}",
                format_target_filter(*filter)
            )
        }
        EffectNode::CounterSpell => "EffectNode::CounterSpell".to_owned(),
        EffectNode::RampBasicLand { tapped } => {
            let entry = match tapped {
                RampEntry::Untapped => "RampEntry::Untapped",
                RampEntry::Tapped => "RampEntry::Tapped",
            };
            format!("EffectNode::RampBasicLand {{ tapped: {entry} }}")
        }
        EffectNode::ModalChoice {
            choose_count,
            options,
        } => {
            let inner = options
                .iter()
                .map(format_effect_node)
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "EffectNode::ModalChoice {{ choose_count: {choose_count}, options: vec![{inner}] }}"
            )
        }
        EffectNode::Sequence(items) => {
            let inner = items
                .iter()
                .map(format_effect_node)
                .collect::<Vec<_>>()
                .join(", ");
            format!("EffectNode::Sequence(vec![{inner}])")
        }
        EffectNode::TaxOrTrigger {
            generic_tax,
            fallback_effect,
        } => format!(
            "EffectNode::TaxOrTrigger {{ generic_tax: {generic_tax}, fallback_effect: Box::new({}) }}",
            format_effect_node(fallback_effect)
        ),
    }
}

fn format_color_vec(colors: &[Color]) -> String {
    if colors.is_empty() {
        return "Vec::new()".to_owned();
    }
    let items = colors
        .iter()
        .map(|c| match c {
            Color::White => "Color::White",
            Color::Blue => "Color::Blue",
            Color::Black => "Color::Black",
            Color::Red => "Color::Red",
            Color::Green => "Color::Green",
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("vec![{items}]")
}

fn format_counter_kind(kind: CounterKind) -> &'static str {
    match kind {
        CounterKind::PlusOnePlusOne => "CounterKind::PlusOnePlusOne",
        CounterKind::MinusOneMinusOne => "CounterKind::MinusOneMinusOne",
        CounterKind::Loyalty => "CounterKind::Loyalty",
        CounterKind::Charge => "CounterKind::Charge",
        CounterKind::Lore => "CounterKind::Lore",
        CounterKind::Stun => "CounterKind::Stun",
        CounterKind::Poison => "CounterKind::Poison",
    }
}

fn format_target_filter(filter: TargetFilter) -> &'static str {
    match filter {
        TargetFilter::AnyTarget => "TargetFilter::AnyTarget",
        TargetFilter::Creature => "TargetFilter::Creature",
        TargetFilter::ArtifactOrEnchantment => "TargetFilter::ArtifactOrEnchantment",
        TargetFilter::NonlandPermanent => "TargetFilter::NonlandPermanent",
        TargetFilter::Spell => "TargetFilter::Spell",
        TargetFilter::Player => "TargetFilter::Player",
        TargetFilter::BasicLandInLibrary => "TargetFilter::BasicLandInLibrary",
    }
}

fn sanitize_comment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            out.push(' ');
        } else if ch.is_control()
            || matches!(
                ch,
                '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        } else if ch == '"' {
            out.push('\'');
        } else if ch == '\\' {
            out.push('/');
        } else {
            out.push(ch);
        }
    }
    out
}
