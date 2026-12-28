//! Mana-base color balance audit comparing W/U/B/R/G spell pip share against mana-source share.

use std::collections::BTreeMap;

use ef_commander_deck_compiler::CardCatalogResolver;
use ef_decklist_import::ImportedDecklist;
use ef_mtg_rules::{CardKind, Color, ManaSymbol};

use crate::diff::{deck_label, effective_color_identity, entry_name, is_known_basic_land_name};
use crate::digest::Fnv1a64;
use crate::types::{ColorBalanceEntry, ManaBaseAuditReport, ManaBaseFinding, Severity};

/// Audits W/U/B/R/G pip demand vs. mana-source supply using the default offline catalog resolver.
#[must_use]
pub fn audit_mana_base(deck: &ImportedDecklist) -> ManaBaseAuditReport {
    let resolver = CardCatalogResolver::default_offline();
    audit_mana_base_with_resolver(deck, &resolver)
}

/// Audits W/U/B/R/G pip demand vs. mana-source supply using a caller-supplied catalog resolver.
#[must_use]
pub fn audit_mana_base_with_resolver(
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
) -> ManaBaseAuditReport {
    let deck_name = deck_label(deck);
    let commander_identity = effective_color_identity(deck, resolver);
    let color_identity_str = commander_identity.to_string();

    let mut spell_pips: BTreeMap<Color, u32> = BTreeMap::new();
    let mut land_sources: BTreeMap<Color, u32> = BTreeMap::new();
    let mut nonland_sources: BTreeMap<Color, u32> = BTreeMap::new();
    let mut land_count = 0u32;
    let mut mana_rock_and_dork_count = 0u32;
    let mut colorless_only_lands = 0u32;

    for entry in deck.commanders.iter().chain(deck.mainboard.iter()) {
        if entry.quantity == 0 {
            continue;
        }
        let qty = entry.quantity;
        let name = entry_name(entry);

        if let Some(resolved) = resolver.resolve(name) {
            let rec = &resolved.record;
            let is_land = rec.kind == CardKind::Land
                || rec
                    .catalog_entry
                    .type_line
                    .to_ascii_lowercase()
                    .contains("land");

            if is_land {
                land_count = land_count.saturating_add(qty);
                let produced = effective_produced_colors(&rec.mana_production, commander_identity);
                if produced.is_empty() {
                    colorless_only_lands = colorless_only_lands.saturating_add(qty);
                } else {
                    for c in produced {
                        let slot: &mut u32 = land_sources.entry(c).or_insert(0);
                        *slot = slot.saturating_add(qty);
                    }
                }
            } else {
                // Count colored mana pips in the spell's cost.
                if !rec.catalog_entry.color_pips.is_empty() {
                    for (&color, &count) in &rec.catalog_entry.color_pips {
                        let slot: &mut u32 = spell_pips.entry(color).or_insert(0);
                        *slot = slot.saturating_add(count.saturating_mul(qty));
                    }
                } else {
                    for &sym in &rec.mana_cost.symbols {
                        match sym {
                            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                                let slot: &mut u32 = spell_pips.entry(c).or_insert(0);
                                *slot = slot.saturating_add(qty);
                            }
                            ManaSymbol::Hybrid(a, b) => {
                                let slot_a: &mut u32 = spell_pips.entry(a).or_insert(0);
                                *slot_a = slot_a.saturating_add(qty);
                                let slot_b: &mut u32 = spell_pips.entry(b).or_insert(0);
                                *slot_b = slot_b.saturating_add(qty);
                            }
                            ManaSymbol::Generic(_)
                            | ManaSymbol::Colorless
                            | ManaSymbol::VariableX => {}
                        }
                    }
                }

                // Count non-land colored mana producers (rocks, dorks, mana artifacts).
                if !rec.mana_production.is_empty() {
                    mana_rock_and_dork_count = mana_rock_and_dork_count.saturating_add(qty);
                    let produced =
                        effective_produced_colors(&rec.mana_production, commander_identity);
                    for c in produced {
                        let slot: &mut u32 = nonland_sources.entry(c).or_insert(0);
                        *slot = slot.saturating_add(qty);
                    }
                }
            }
        } else if is_known_basic_land_name(name) {
            land_count = land_count.saturating_add(qty);
            if let Some(c) = basic_land_color(name) {
                let slot: &mut u32 = land_sources.entry(c).or_insert(0);
                *slot = slot.saturating_add(qty);
            } else {
                colorless_only_lands = colorless_only_lands.saturating_add(qty);
            }
        }
    }

    let total_colored_pips: u32 = Color::ALL
        .iter()
        .map(|c| spell_pips.get(c).copied().unwrap_or(0))
        .fold(0u32, u32::saturating_add);
    let total_colored_source_slots: u32 = Color::ALL
        .iter()
        .map(|c| {
            land_sources
                .get(c)
                .copied()
                .unwrap_or(0)
                .saturating_add(nonland_sources.get(c).copied().unwrap_or(0))
        })
        .fold(0u32, u32::saturating_add);

    let mut balances = Vec::with_capacity(Color::ALL.len());
    let mut findings = Vec::new();

    for color in Color::ALL {
        let in_ci = commander_identity.contains(color);
        let pips = spell_pips.get(&color).copied().unwrap_or(0);
        let land_src = land_sources.get(&color).copied().unwrap_or(0);
        let nonland_src = nonland_sources.get(&color).copied().unwrap_or(0);
        let total_src = land_src.saturating_add(nonland_src);

        let pip_share_bps = share_bps(pips, total_colored_pips);
        let source_share_bps = share_bps(total_src, total_colored_source_slots);
        let delta_bps = i32::try_from(source_share_bps)
            .unwrap_or(i32::MAX)
            .saturating_sub(i32::try_from(pip_share_bps).unwrap_or(i32::MAX));

        let color_code = color.to_string();
        let finding = if !in_ci && pips == 0 {
            None
        } else if pips > 0 && total_src == 0 {
            Some(ManaBaseFinding {
                color: color_code.clone(),
                severity: Severity::Critical,
                code: "missing_color_source".to_owned(),
                delta_bps,
                message: format!(
                    "Spells demand {pips} {color_code} pip(s) ({}.{:02}%), but deck has 0 {color_code} mana sources.",
                    pip_share_bps / 100,
                    pip_share_bps % 100
                ),
            })
        } else if delta_bps <= -1500 {
            Some(ManaBaseFinding {
                color: color_code.clone(),
                severity: Severity::Critical,
                code: "mana_skew_under".to_owned(),
                delta_bps,
                message: format!(
                    "{color_code} is severely under-supported: {}.{:02}% pip demand vs. {}.{:02}% source share ({delta_bps:+} bps).",
                    pip_share_bps / 100,
                    pip_share_bps % 100,
                    source_share_bps / 100,
                    source_share_bps % 100
                ),
            })
        } else if delta_bps <= -800 {
            Some(ManaBaseFinding {
                color: color_code.clone(),
                severity: Severity::Warning,
                code: "mana_skew_under".to_owned(),
                delta_bps,
                message: format!(
                    "{color_code} is under-supported: {}.{:02}% pip demand vs. {}.{:02}% source share ({delta_bps:+} bps).",
                    pip_share_bps / 100,
                    pip_share_bps % 100,
                    source_share_bps / 100,
                    source_share_bps % 100
                ),
            })
        } else if delta_bps >= 1500 {
            Some(ManaBaseFinding {
                color: color_code.clone(),
                severity: Severity::Warning,
                code: "mana_skew_over".to_owned(),
                delta_bps,
                message: format!(
                    "{color_code} is over-supported: {}.{:02}% pip demand vs. {}.{:02}% source share ({delta_bps:+} bps).",
                    pip_share_bps / 100,
                    pip_share_bps % 100,
                    source_share_bps / 100,
                    source_share_bps % 100
                ),
            })
        } else if delta_bps >= 1000 {
            Some(ManaBaseFinding {
                color: color_code.clone(),
                severity: Severity::Suggestion,
                code: "mana_skew_over".to_owned(),
                delta_bps,
                message: format!(
                    "{color_code} has surplus mana fixing: {}.{:02}% pip demand vs. {}.{:02}% source share ({delta_bps:+} bps).",
                    pip_share_bps / 100,
                    pip_share_bps % 100,
                    source_share_bps / 100,
                    source_share_bps % 100
                ),
            })
        } else {
            None
        };

        let severity = finding.as_ref().map(|f| f.severity);
        if let Some(f) = finding {
            findings.push(f);
        }

        balances.push(ColorBalanceEntry {
            color: color_code,
            in_color_identity: in_ci,
            spell_pips: pips,
            pip_share_bps,
            mana_sources: total_src,
            land_sources: land_src,
            nonland_sources: nonland_src,
            source_share_bps,
            delta_bps,
            severity,
        });
    }

    let ci_count = commander_identity.colors().count();
    if ci_count >= 2 && land_count > 0 && colorless_only_lands.saturating_mul(4) > land_count {
        findings.push(ManaBaseFinding {
            color: "C".to_owned(),
            severity: Severity::Suggestion,
            code: "high_colorless_lands".to_owned(),
            delta_bps: 0,
            message: format!(
                "{colorless_only_lands} of {land_count} lands produce only colorless mana (>25%) in a {ci_count}-color deck."
            ),
        });
    }

    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.color.cmp(&b.color))
    });

    let digest = compute_mana_digest(
        &deck_name,
        &color_identity_str,
        total_colored_pips,
        total_colored_source_slots,
        land_count,
        colorless_only_lands,
        &balances,
    );

    ManaBaseAuditReport {
        deck_name,
        color_identity: color_identity_str,
        total_colored_pips,
        total_colored_source_slots,
        land_count,
        mana_rock_and_dork_count,
        colorless_only_lands,
        balances,
        findings,
        digest,
    }
}

/// Filters rainbow/any-color mana producers to the commander's color identity so 2- and 3-color
/// decks do not report spurious mana sources outside their identity.
fn effective_produced_colors(
    raw_production: &[Color],
    commander_identity: ef_mtg_rules::ColorIdentity,
) -> Vec<Color> {
    let mut out = Vec::new();
    let filter_to_ci = !commander_identity.is_empty();
    for &c in raw_production {
        if filter_to_ci && !commander_identity.contains(c) {
            continue;
        }
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn share_bps(part: u32, total: u32) -> u32 {
    u64::from(part)
        .saturating_mul(10_000)
        .saturating_add(u64::from(total) / 2)
        .checked_div(u64::from(total))
        .map_or(0, |scaled| u32::try_from(scaled).unwrap_or(10_000))
}

fn basic_land_color(name: &str) -> Option<Color> {
    match name.trim().to_ascii_lowercase().as_str() {
        "plains" | "snow-covered plains" => Some(Color::White),
        "island" | "snow-covered island" => Some(Color::Blue),
        "swamp" | "snow-covered swamp" => Some(Color::Black),
        "mountain" | "snow-covered mountain" => Some(Color::Red),
        "forest" | "snow-covered forest" => Some(Color::Green),
        _ => None,
    }
}

fn compute_mana_digest(
    deck_name: &str,
    color_identity: &str,
    total_pips: u32,
    total_sources: u32,
    land_count: u32,
    colorless_lands: u32,
    balances: &[ColorBalanceEntry],
) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str("mana-audit-v1");
    hasher.write_str(deck_name);
    hasher.write_str(color_identity);
    hasher.write_u32(total_pips);
    hasher.write_u32(total_sources);
    hasher.write_u32(land_count);
    hasher.write_u32(colorless_lands);
    for b in balances {
        hasher.write_str(&b.color);
        hasher.write_u32(b.spell_pips);
        hasher.write_u32(b.pip_share_bps);
        hasher.write_u32(b.mana_sources);
        hasher.write_u32(b.source_share_bps);
    }
    hasher.finish()
}
