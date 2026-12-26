//! Curated showcase deck and combo catalog for `ef-commander-synergy-graph`.

use crate::analyzer::analyze_commander_synergy;
use crate::error::SynergyError;
use crate::types::{
    CardRole, CardSynergyProfile, ComboKind, ComboLine, ManaColor, SynergyDiagnosticReport,
};

/// Builds a deterministic showcase report demonstrating synergy edges, combo detection,
/// a near-miss hint, a dead-card alert, and Bracket 1-5 diagnostics.
pub fn showcase_commander_synergy_graph() -> Result<SynergyDiagnosticReport, SynergyError> {
    let commander = CardSynergyProfile::new("cmd-astral-archivist", "Astral Archivist", 3)
        .with_color(ManaColor::Blue)
        .with_color(ManaColor::Black)
        .with_roles([CardRole::Draw, CardRole::GraveyardEnabler])
        .with_tags(["artifacts", "graveyard", "draw"]);

    let cards = vec![
        CardSynergyProfile::new("clockwork-dynamo", "Clockwork Dynamo", 2)
            .with_roles([CardRole::Ramp, CardRole::ComboPiece])
            .with_tags(["artifacts", "mana-sink"]),
        CardSynergyProfile::new("mirror-pendulum", "Mirror Pendulum", 3)
            .with_color(ManaColor::Blue)
            .with_roles([CardRole::ComboPiece])
            .with_tags(["artifacts", "untap", "mana-sink"]),
        CardSynergyProfile::new("vault-tutor", "Vault Tutor", 1)
            .with_color(ManaColor::Black)
            .with_roles([CardRole::Tutor])
            .with_tags(["artifacts", "draw"])
            .with_game_changer(),
        CardSynergyProfile::new("ether-drain", "Ether Drain", 2)
            .with_color(ManaColor::Blue)
            .with_roles([CardRole::Removal, CardRole::Protection])
            .with_tags(["stack", "draw"]),
        CardSynergyProfile::new("ashen-ledger", "Ashen Ledger", 2)
            .with_color(ManaColor::Black)
            .with_roles([CardRole::GraveyardEnabler, CardRole::Draw])
            .with_tags(["graveyard", "draw"]),
        CardSynergyProfile::new("chrome-signet", "Chrome Signet", 0)
            .with_roles([CardRole::Ramp])
            .with_tags(["artifacts"])
            .with_fast_mana(),
        CardSynergyProfile::new("shatter-wave", "Shatter Wave", 4)
            .with_color(ManaColor::Black)
            .with_roles([CardRole::BoardWipe])
            .with_tags(["graveyard"]),
        CardSynergyProfile::new("wanderer-charm", "Wanderer's Charm", 5)
            .with_color(ManaColor::Blue)
            .with_tags(["vanilla-flavor"]),
        CardSynergyProfile::new("relic-foundry", "Relic Foundry", 0)
            .with_roles([CardRole::Land])
            .with_tags(["artifacts"]),
        CardSynergyProfile::new("sunken-archive", "Sunken Archive", 0)
            .with_roles([CardRole::Land])
            .with_tags(["graveyard"]),
    ];

    let catalog = vec![
        ComboLine::new(
            "combo-dynamo-pendulum",
            "Infinite Clockwork Loop",
            ["clockwork-dynamo", "mirror-pendulum"],
            ComboKind::InfiniteMana,
            3,
            "Untapping Clockwork Dynamo with Mirror Pendulum produces unbounded colorless mana.",
        ),
        ComboLine::new(
            "combo-archivist-reloop",
            "Archive Mill Lock",
            ["cmd-astral-archivist", "ashen-ledger", "echo-reliquary"],
            ComboKind::Lock,
            4,
            "Missing Echo Reliquary to complete the recurring archive lock.",
        ),
    ];

    analyze_commander_synergy("Astral Archive Showcase", &commander, &cards, &catalog)
}

/// Renders the showcase synergy diagnostic report as pretty-printed JSON.
pub fn showcase_commander_synergy_graph_json() -> Result<String, SynergyError> {
    let report = showcase_commander_synergy_graph()?;
    serde_json::to_string_pretty(&report).map_err(|err| SynergyError::JsonCodec {
        message: err.to_string(),
    })
}
