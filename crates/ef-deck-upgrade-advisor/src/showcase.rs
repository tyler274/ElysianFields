//! Deterministic showcase summary helper for CLI and MCP integration.

use ef_decklist_import::{DecklistFormat, import_decklist};

use crate::DeckUpgradeAdvisor;
use crate::digest::Fnv1a64;
use crate::types::UpgradeAdvisorShowcase;

const SHOWCASE_V1: &str = "\
Commander
1 Yorion, Sky Nomad

Deck
1 Sol Ring
1 Arcane Signet
1 Rhystic Study
1 Mystic Remora
1 Brainstorm
1 Ponder
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Swan Song
1 Fierce Guardianship
1 Cyclonic Rift
1 Dovin's Veto
1 Lightning Greaves
1 Swiftfoot Boots
1 Smothering Tithe
1 Esper Sentinel
1 Command Tower
1 Hallowed Fountain
1 Flooded Strand
14 Plains
8 Island
";

const SHOWCASE_V2: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Rhystic Study
1 Mystic Remora
1 Brainstorm
1 Ponder
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Swan Song
1 Fierce Guardianship
1 Cyclonic Rift
1 Dovin's Veto
1 Lightning Greaves
1 Swiftfoot Boots
1 Smothering Tithe
1 Esper Sentinel
1 Cultivate
1 Kodama's Reach
1 Farseek
1 Assassin's Trophy
1 Beast Within
1 Demonic Tutor
1 Wrath of God
1 Command Tower
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
10 Plains
8 Island
5 Swamp
5 Forest
";

/// Runs a deterministic end-to-end showcase comparing an Azorius v1 draft against an upgraded
/// 4-color Atraxa v2 list, auditing pillar ratios, legal staple suggestions, and mana balance.
#[must_use]
pub fn showcase_deck_upgrade_advisor() -> UpgradeAdvisorShowcase {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let mut old =
        import_decklist(SHOWCASE_V1, Some(DecklistFormat::MtgaText)).expect("v1 showcase parses");
    old.deck_name = Some("Azorius Control v1".to_owned());

    let mut new =
        import_decklist(SHOWCASE_V2, Some(DecklistFormat::MtgaText)).expect("v2 showcase parses");
    new.deck_name = Some("Atraxa Midrange v2".to_owned());

    let report = advisor.compare_and_advise(&old, &new);
    let sample_recommendations: Vec<String> = report
        .new_deck_advice
        .ratio_audit
        .recommendations
        .iter()
        .take(5)
        .map(|r| r.card_name.clone())
        .collect();
    let markdown_preview: String = report
        .diff
        .to_markdown()
        .lines()
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");

    let mut hasher = Fnv1a64::new();
    hasher.write_str("advisor-showcase-v1");
    hasher.write_u64(report.digest);

    UpgradeAdvisorShowcase {
        catalog_size: advisor.resolver().len(),
        old_deck_name: report.diff.old_deck_name,
        new_deck_name: report.diff.new_deck_name,
        added_count: report.diff.added.len(),
        removed_count: report.diff.removed.len(),
        quantity_changed_count: report.diff.quantity_changed.len(),
        commander_changed: report.diff.commander_changed,
        land_count_delta: report.diff.land_count_delta,
        avg_mv_delta_x100: report.diff.avg_mv_delta_x100,
        color_identity_added: report.diff.color_identity_delta.added_colors,
        ratio_findings_count: report.new_deck_advice.ratio_audit.findings.len(),
        recommendation_count: report.new_deck_advice.ratio_audit.recommendations.len(),
        sample_recommendations,
        mana_findings_count: report.new_deck_advice.mana_base_audit.findings.len(),
        markdown_preview,
        digest: hasher.finish(),
    }
}

/// Returns [`showcase_deck_upgrade_advisor`] serialized as pretty-printed JSON.
#[must_use]
pub fn showcase_deck_upgrade_advisor_json() -> String {
    serde_json::to_string_pretty(&showcase_deck_upgrade_advisor())
        .unwrap_or_else(|_| "{}".to_owned())
}
