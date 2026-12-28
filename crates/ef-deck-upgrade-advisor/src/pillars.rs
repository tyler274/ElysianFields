//! Commander deck-template pillar categorization, ratio audit, and legal staple recommender.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_deck_compiler::{
    CardCatalogResolver, CardEffectTag, StapleCardRecord, normalize_lookup_name,
};
use ef_decklist_import::ImportedDecklist;
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, is_card_legal_in_ruleset,
};
use ef_mtg_deckbuilder::CardCatalogSnapshot;
use ef_mtg_rules::{CardKind, ColorIdentity};

use crate::diff::{
    deck_label, effective_color_identity, entry_name, existing_deck_keys, is_known_basic_land_name,
};
use crate::digest::Fnv1a64;
use crate::types::{
    DeckPillar, PillarAudit, RatioAuditReport, RatioFinding, Severity, UpgradeRecommendation,
};

const MAX_RECS_PER_PILLAR: usize = 5;
const MAX_LISTED_COPIES_PER_PILLAR_ENTRY: u32 = 256;

fn is_land_record(rec: &StapleCardRecord) -> bool {
    rec.kind == CardKind::Land
        || rec
            .catalog_entry
            .type_line
            .to_ascii_lowercase()
            .contains("land")
}

/// Classifies a resolved offline catalog record into zero or more Commander deckbuilding pillars.
#[must_use]
pub fn classify_card_pillars(record: &StapleCardRecord) -> Vec<DeckPillar> {
    let mut pillars = Vec::new();
    let oracle_lower = record.catalog_entry.oracle_text.to_ascii_lowercase();
    let tags = &record.effect_tags;
    let is_land = is_land_record(record);

    if is_land {
        pillars.push(DeckPillar::Lands);
        return pillars;
    }

    // Ramp: mana rocks, mana dorks, land search/put, treasure makers.
    if tags.contains(&CardEffectTag::ManaRock)
        || tags.contains(&CardEffectTag::Ramp)
        || !record.mana_production.is_empty()
        || oracle_lower.contains("search your library for a basic land")
        || oracle_lower.contains("search library for a basic land")
        || oracle_lower.contains("search your library for a forest")
        || oracle_lower.contains("search your library for a plains")
        || oracle_lower.contains("put a land card")
        || oracle_lower.contains("add {")
        || oracle_lower.contains("treasure token")
    {
        pillars.push(DeckPillar::Ramp);
    }

    // Card Draw: draw engines, cantrips/burst draw, rhystic triggers.
    if tags.contains(&CardEffectTag::Draw)
        || oracle_lower.contains("draw a card")
        || oracle_lower.contains("draw two")
        || oracle_lower.contains("draw three")
        || oracle_lower.contains("draw x cards")
        || oracle_lower.contains("draws a card")
        || oracle_lower.contains("draw cards")
        || (oracle_lower.contains("whenever an opponent") && oracle_lower.contains("draw"))
    {
        pillars.push(DeckPillar::CardDraw);
    }

    // Board Wipes: mass destruction, mass exile, overloaded bounce, sweeping damage.
    let is_wipe = tags.contains(&CardEffectTag::BoardWipe)
        || oracle_lower.contains("destroy all")
        || oracle_lower.contains("exile all")
        || oracle_lower.contains("return all nonland")
        || oracle_lower.contains("return all creatures")
        || oracle_lower.contains("all creatures get -")
        || oracle_lower.contains("damage to each creature")
        || oracle_lower.contains("overload");
    if is_wipe {
        pillars.push(DeckPillar::BoardWipes);
    }

    // Single-Target Removal: spot destroy/exile/bounce/fight.
    if tags.contains(&CardEffectTag::Removal)
        || oracle_lower.contains("destroy target")
        || oracle_lower.contains("exile target")
        || (oracle_lower.contains("return target") && oracle_lower.contains("to hand"))
        || (oracle_lower.contains("return target") && oracle_lower.contains("owner's hand"))
        || oracle_lower.contains("target creature gets -")
        || oracle_lower.contains("fight target")
    {
        pillars.push(DeckPillar::SingleTargetRemoval);
    }

    // Protection / Counter: stack interaction, redirects, hexproof/shroud/indestructible/phase out.
    if tags.contains(&CardEffectTag::Protection)
        || tags.contains(&CardEffectTag::Counterspell)
        || oracle_lower.contains("counter target")
        || oracle_lower.contains("hexproof")
        || oracle_lower.contains("shroud")
        || oracle_lower.contains("indestructible")
        || oracle_lower.contains("phase out")
        || oracle_lower.contains("protection from")
        || oracle_lower.contains("new targets for target spell")
    {
        pillars.push(DeckPillar::ProtectionOrCounter);
    }

    // Wincons / Finishers: alternate wins, extra turns, heavy damage/overruns, high-power threats.
    let mv = record.catalog_entry.mana_value;
    let big_body = record.kind == CardKind::Creature
        && (mv >= 6 || record.power_toughness.is_some_and(|(p, _)| p >= 6));
    let finisher_text = oracle_lower.contains("you win the game")
        || oracle_lower.contains("extra turn")
        || oracle_lower.contains("loses half")
        || oracle_lower.contains("each opponent loses")
        || (oracle_lower.contains("deals") && oracle_lower.contains("to each opponent"))
        || (oracle_lower.contains("trample") && oracle_lower.contains("+"))
        || (tags.contains(&CardEffectTag::Burn) && mv >= 5)
        || (tags.contains(&CardEffectTag::Tokens) && mv >= 5);
    if big_body || finisher_text {
        pillars.push(DeckPillar::WinconsOrFinishers);
    }

    pillars
}

/// Runs a Commander deck-template ratio audit using the default offline catalog and standard
/// Commander banlist/color-identity rules.
#[must_use]
pub fn audit_commander_ratios(deck: &ImportedDecklist) -> RatioAuditReport {
    let resolver = CardCatalogResolver::default_offline();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    audit_commander_ratios_with_context(deck, &resolver, &ruleset)
}

/// Runs a Commander deck-template ratio audit against caller-supplied `resolver` and `ruleset`.
///
/// Every emitted recommendation is verified to be legal under `ruleset` and inside the
/// deck's commander color identity (when `enforce_color_identity` is enabled).
#[must_use]
pub fn audit_commander_ratios_with_context(
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
    ruleset: &EffectiveRuleset,
) -> RatioAuditReport {
    let deck_name = deck_label(deck);
    let commander_identity = effective_color_identity(deck, resolver);
    let commander_names: Vec<String> = deck
        .commanders
        .iter()
        .map(|entry| {
            let name = entry_name(entry);
            resolver
                .resolve(name)
                .map_or_else(|| name.to_owned(), |r| r.record.catalog_entry.name)
        })
        .collect();

    let mut counts: BTreeMap<DeckPillar, u32> = BTreeMap::new();
    let mut card_lists: BTreeMap<DeckPillar, Vec<String>> = BTreeMap::new();
    let mut unresolved_set: BTreeSet<String> = BTreeSet::new();
    let mut total_cards = 0u32;

    for entry in deck.commanders.iter().chain(deck.mainboard.iter()) {
        if entry.quantity == 0 {
            continue;
        }
        total_cards = total_cards.saturating_add(entry.quantity);
        let raw = entry_name(entry);
        if let Some(resolved) = resolver.resolve(raw) {
            let display = resolved.record.catalog_entry.name.clone();
            for pillar in classify_card_pillars(&resolved.record) {
                let slot: &mut u32 = counts.entry(pillar).or_insert(0);
                *slot = slot.saturating_add(entry.quantity);
                let list = card_lists.entry(pillar).or_default();
                let listed = entry.quantity.min(MAX_LISTED_COPIES_PER_PILLAR_ENTRY);
                for _ in 0..listed {
                    list.push(display.clone());
                }
            }
        } else if is_known_basic_land_name(raw) {
            let slot: &mut u32 = counts.entry(DeckPillar::Lands).or_insert(0);
            *slot = slot.saturating_add(entry.quantity);
            let list = card_lists.entry(DeckPillar::Lands).or_default();
            let listed = entry.quantity.min(MAX_LISTED_COPIES_PER_PILLAR_ENTRY);
            for _ in 0..listed {
                list.push(raw.to_owned());
            }
        } else if !raw.is_empty() {
            unresolved_set.insert(raw.to_owned());
        }
    }

    let existing = existing_deck_keys(deck, resolver);
    let catalog_snapshot = resolver.snapshot_with_extra(&[]);

    let mut pillars = Vec::with_capacity(DeckPillar::ALL.len());
    let mut findings = Vec::new();
    let mut recommendations = Vec::new();

    for &pillar in DeckPillar::ALL {
        let count = counts.get(&pillar).copied().unwrap_or(0);
        let band = pillar.target_band();
        let delta_from_band = compute_band_delta(count, band.target_min, band.target_max);
        let mut cards = card_lists.remove(&pillar).unwrap_or_default();
        cards.sort();

        let finding = build_ratio_finding(
            pillar,
            count,
            band.target_min,
            band.target_max,
            delta_from_band,
        );
        if let Some(ref f) = finding {
            findings.push(f.clone());
            if delta_from_band < 0 {
                let needed = usize::try_from(delta_from_band.unsigned_abs())
                    .unwrap_or(MAX_RECS_PER_PILLAR)
                    .min(MAX_RECS_PER_PILLAR);
                let pillar_recs = recommend_upgrades_for_pillar(
                    pillar,
                    f.severity,
                    needed,
                    commander_identity,
                    &existing,
                    resolver,
                    ruleset,
                    &catalog_snapshot,
                );
                recommendations.extend(pillar_recs);
            }
        }

        pillars.push(PillarAudit {
            pillar,
            count,
            target_min: band.target_min,
            target_max: band.target_max,
            delta_from_band,
            cards,
            finding,
        });
    }

    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.pillar.cmp(&b.pillar))
    });
    recommendations.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.pillar.cmp(&b.pillar))
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| a.card_name.cmp(&b.card_name))
    });

    let unresolved_cards: Vec<String> = unresolved_set.into_iter().collect();
    let color_identity = commander_identity.to_string();
    let digest = compute_ratio_digest(
        &deck_name,
        &color_identity,
        total_cards,
        &pillars,
        &recommendations,
    );

    RatioAuditReport {
        deck_name,
        commander_names,
        color_identity,
        total_cards,
        unresolved_cards,
        pillars,
        findings,
        recommendations,
        digest,
    }
}

fn compute_band_delta(count: u32, min: u32, max: u32) -> i32 {
    if count < min {
        -i32::try_from(min - count).unwrap_or(i32::MAX)
    } else if count > max {
        i32::try_from(count - max).unwrap_or(i32::MAX)
    } else {
        0
    }
}

fn build_ratio_finding(
    pillar: DeckPillar,
    count: u32,
    min: u32,
    max: u32,
    delta: i32,
) -> Option<RatioFinding> {
    if delta == 0 {
        return None;
    }
    let severity = match (pillar, delta < 0) {
        (DeckPillar::Lands, true) if count < 32 => Severity::Critical,
        (DeckPillar::Lands, true) => Severity::Warning,
        (DeckPillar::Lands, false) if count > 42 => Severity::Warning,
        (DeckPillar::Lands, false) => Severity::Suggestion,

        (DeckPillar::Ramp, true) if count < 6 => Severity::Critical,
        (DeckPillar::Ramp, true) => Severity::Warning,
        (DeckPillar::Ramp, false) if count > 18 => Severity::Warning,
        (DeckPillar::Ramp, false) => Severity::Suggestion,

        (DeckPillar::CardDraw, true) if count < 6 => Severity::Critical,
        (DeckPillar::CardDraw, true) => Severity::Warning,
        (DeckPillar::CardDraw, false) => Severity::Suggestion,

        (DeckPillar::SingleTargetRemoval, true) if count < 4 => Severity::Critical,
        (DeckPillar::SingleTargetRemoval, true) => Severity::Warning,
        (DeckPillar::SingleTargetRemoval, false) => Severity::Suggestion,

        (DeckPillar::BoardWipes, true) if count == 0 => Severity::Critical,
        (DeckPillar::BoardWipes, true) => Severity::Warning,
        (DeckPillar::BoardWipes, false) if count > 6 => Severity::Warning,
        (DeckPillar::BoardWipes, false) => Severity::Suggestion,

        (DeckPillar::ProtectionOrCounter, _) => Severity::Suggestion,

        (DeckPillar::WinconsOrFinishers, true) if count == 0 => Severity::Warning,
        (DeckPillar::WinconsOrFinishers, _) => Severity::Suggestion,
    };

    let (code, message) = if delta < 0 {
        (
            format!("shortfall_{}", pillar.as_str()),
            format!(
                "{} count ({count}) is below target range {min}-{max} (short by {}).",
                pillar.label(),
                delta.unsigned_abs()
            ),
        )
    } else {
        (
            format!("excess_{}", pillar.as_str()),
            format!(
                "{} count ({count}) exceeds target range {min}-{max} (over by {delta}).",
                pillar.label()
            ),
        )
    };

    Some(RatioFinding {
        pillar,
        severity,
        code,
        message,
    })
}

#[allow(clippy::too_many_arguments)]
fn recommend_upgrades_for_pillar(
    pillar: DeckPillar,
    priority: Severity,
    limit: usize,
    commander_identity: ColorIdentity,
    existing_keys: &BTreeSet<String>,
    resolver: &CardCatalogResolver,
    ruleset: &EffectiveRuleset,
    catalog_snapshot: &CardCatalogSnapshot,
) -> Vec<UpgradeRecommendation> {
    if limit == 0 {
        return Vec::new();
    }

    let enforce_ci = ruleset
        .ruleset
        .commander
        .color_identity
        .enforce_color_identity;

    let mut candidates: Vec<(u8, u32, usize, String, &StapleCardRecord)> = Vec::new();
    let mut seen_names: BTreeSet<String> = BTreeSet::new();

    for rec in resolver.records() {
        if rec.effect_tags.contains(&CardEffectTag::Synthesized) {
            continue;
        }
        let name = &rec.catalog_entry.name;
        let norm_key = normalize_lookup_name(name);
        if existing_keys.contains(&norm_key) || !seen_names.insert(norm_key) {
            continue;
        }
        // Check color identity explicitly in addition to full ruleset legality.
        if enforce_ci
            && !rec
                .catalog_entry
                .color_identity
                .is_subset_of(commander_identity)
        {
            continue;
        }
        if !classify_card_pillars(rec).contains(&pillar) {
            continue;
        }
        let legality =
            is_card_legal_in_ruleset(name, commander_identity, ruleset, catalog_snapshot);
        if !legality.is_legal {
            continue;
        }

        let is_basic = rec.catalog_entry.is_basic_land();
        let is_snow = name.starts_with("Snow-Covered ");
        // For lands, prefer non-basic fixing over plain basics and avoid snow basics by default.
        let tier = if pillar == DeckPillar::Lands {
            if is_snow {
                2
            } else if is_basic {
                1
            } else {
                0
            }
        } else if is_basic {
            continue;
        } else {
            0
        };

        let mv_score = if pillar == DeckPillar::WinconsOrFinishers {
            // For finishers, don't penalize moderate casting costs unduly.
            rec.catalog_entry.mana_value.min(7)
        } else {
            rec.catalog_entry.mana_value
        };

        // Prefer multi-color staples matching commander identity or universal colorless staples.
        let matching_colors = rec
            .catalog_entry
            .color_identity
            .colors()
            .filter(|&c| commander_identity.contains(c))
            .count();
        let reverse_color_fit = 5usize.saturating_sub(matching_colors);

        candidates.push((tier, mv_score, reverse_color_fit, name.clone(), rec));
    }

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });

    candidates
        .into_iter()
        .take(limit)
        .map(|(_, _, _, _, rec)| UpgradeRecommendation {
            pillar,
            card_name: rec.catalog_entry.name.clone(),
            mana_value: rec.catalog_entry.mana_value,
            color_identity: rec.catalog_entry.color_identity.to_string(),
            type_line: rec.catalog_entry.type_line.clone(),
            priority,
            reason: format!(
                "Legal {} staple reinforcing {} (MV {}).",
                commander_identity,
                pillar.label(),
                rec.catalog_entry.mana_value
            ),
        })
        .collect()
}

fn compute_ratio_digest(
    deck_name: &str,
    color_identity: &str,
    total_cards: u32,
    pillars: &[PillarAudit],
    recommendations: &[UpgradeRecommendation],
) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str("ratio-audit-v1");
    hasher.write_str(deck_name);
    hasher.write_str(color_identity);
    hasher.write_u32(total_cards);
    for p in pillars {
        hasher.write_str(p.pillar.as_str());
        hasher.write_u32(p.count);
        hasher.write_i32(p.delta_from_band);
    }
    hasher.write_u32(u32::try_from(recommendations.len()).unwrap_or(u32::MAX));
    for r in recommendations {
        hasher.write_str(r.pillar.as_str());
        hasher.write_str(&r.card_name);
    }
    hasher.finish()
}
