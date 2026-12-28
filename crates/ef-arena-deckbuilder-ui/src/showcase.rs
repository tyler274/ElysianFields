//! Deterministic headless showcase runner and sample catalog for `ef-arena-deckbuilder-ui`.

use std::collections::BTreeMap;

use ef_mtg_deckbuilder::{CardCatalogSnapshot, CatalogCardEntry, LandKind, Rarity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::error::DeckbuilderUiError;
use crate::format::FormatId;
use crate::rule0::{LobbyAdminCommand, LobbyRole, Rule0Preset, Rule0Toggle};
use crate::state::{DeckbuilderAction, DeckbuilderInput, DeckbuilderState};
use crate::view::{CardLegalityBadge, DeckPaneSection};

/// Outcome status for an individual showcase invariant check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowcaseCheckStatus {
    /// Invariant check succeeded.
    Passed,
    /// Invariant check failed.
    Failed,
}

impl ShowcaseCheckStatus {
    /// Converts a boolean result into a typed check status.
    #[must_use]
    pub const fn from_bool(ok: bool) -> Self {
        if ok { Self::Passed } else { Self::Failed }
    }

    /// Returns `true` when the check passed.
    #[must_use]
    pub const fn is_passed(self) -> bool {
        matches!(self, Self::Passed)
    }
}

/// Serializable report emitted by [`run_arena_deckbuilder_ui_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckbuilderShowcaseReport {
    /// Selected target format at the end of the showcase.
    pub final_format: FormatId,
    /// Number of cards in the built-in showcase catalog.
    pub catalog_card_count: usize,
    /// Formatted count indicator label after building a 100-card Commander deck.
    pub deck_count_label: String,
    /// Fixed-point average nonland mana value (`mv * 100`).
    pub avg_mv_x100: u32,
    /// Clickable legality diagnostic jump to a banned card.
    pub diagnostic_jump: ShowcaseCheckStatus,
    /// Non-admin rejection on attempted Rule-0 modification.
    pub non_admin_rejection: ShowcaseCheckStatus,
    /// Rule-0 unban flipped a banned card badge to `Rule0Allowed`.
    pub rule0_unban_teal: ShowcaseCheckStatus,
    /// Typed `LobbyAdminCommand::ApplyRulesetOverride` emission.
    pub lobby_command_emission: ShowcaseCheckStatus,
    /// MTGA export -> import round-trip preserved total cards.
    pub mtga_round_trip: ShowcaseCheckStatus,
    /// Saved custom deck store JSON export/import digest match.
    pub saved_store_digest: ShowcaseCheckStatus,
    /// Deterministic FNV-1a 64-bit digest of the final showcase state.
    pub final_state_digest: u64,
    /// True when every showcase check passed.
    pub all_checks_passed: bool,
}

fn identity_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

struct SampleCardSeed<'a> {
    id: &'a str,
    name: &'a str,
    set_code: &'a str,
    pips: &'a [(Color, u32)],
    mana_value: u32,
    rarity: Rarity,
    type_line: &'a str,
    oracle_text: &'a str,
    land_kind: LandKind,
    commander_legality: CommanderLegality,
}

fn build_card(seed: SampleCardSeed<'_>) -> CatalogCardEntry {
    let mut color_pips = BTreeMap::new();
    let mut colors_vec = Vec::new();
    for &(color, count) in seed.pips {
        color_pips.insert(color, count);
        colors_vec.push(color);
    }
    let cid = identity_of(&colors_vec);
    CatalogCardEntry {
        id: CardDefId::new(seed.id),
        name: seed.name.to_owned(),
        set_code: seed.set_code.to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: cid,
        colors: cid,
        mana_value: seed.mana_value,
        color_pips,
        rarity: seed.rarity,
        type_line: seed.type_line.to_owned(),
        oracle_text: seed.oracle_text.to_owned(),
        path_tag: None,
        land_kind: seed.land_kind,
        is_legendary: seed.type_line.contains("Legendary"),
        commander_legality: seed.commander_legality,
    }
}

/// Builds a compact, deterministic offline catalog covering commanders, partners,
/// planeswalkers, banned cards, restricted cards, and basic lands.
#[must_use]
pub fn sample_deckbuilder_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        build_card(SampleCardSeed {
            id: "cmd-sunday",
            name: "Sunday, Harmonious Choir",
            set_code: "PEN",
            pips: &[(Color::White, 1), (Color::Blue, 1)],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Halovian Conductor",
            oracle_text: "Creatures you control have vigilance and ward {1}.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::Single,
        }),
        build_card(SampleCardSeed {
            id: "partner-topaz",
            name: "Topaz, Debt Collector",
            set_code: "PEN",
            pips: &[(Color::Red, 1)],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Merchant",
            oracle_text: "Partner. Create a Treasure token on attack.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::Partner,
        }),
        build_card(SampleCardSeed {
            id: "partner-numby",
            name: "Numby, Star Trotter",
            set_code: "PEN",
            pips: &[(Color::White, 1)],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Trotter",
            oracle_text: "Partner. Whenever a Treasure is sacrificed, gain 1 life.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::Partner,
        }),
        build_card(SampleCardSeed {
            id: "pw-jace",
            name: "Aether Sculptor",
            set_code: "STR",
            pips: &[(Color::Blue, 2)],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Planeswalker - Sculptor",
            oracle_text: "+1: Scry 2. -2: Draw two cards.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "nonleg-bear",
            name: "Silvermane Recruit",
            set_code: "BEL",
            pips: &[(Color::White, 1)],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature - Human Soldier",
            oracle_text: "First strike.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "sol-ring",
            name: "Sol Ring",
            set_code: "CMM",
            pips: &[],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Artifact",
            oracle_text: "{T}: Add {C}{C}.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "black-lotus",
            name: "Black Lotus",
            set_code: "VMA",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Mythic,
            type_line: "Artifact",
            oracle_text: "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "mana-crypt",
            name: "Mana Crypt",
            set_code: "CMM",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Mythic,
            type_line: "Artifact",
            oracle_text: "{T}: Add {C}{C}.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "bolt",
            name: "Lightning Bolt",
            set_code: "STA",
            pips: &[(Color::Red, 1)],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Instant",
            oracle_text: "Lightning Bolt deals 3 damage to any target.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "counter",
            name: "Dream Cancel",
            set_code: "PEN",
            pips: &[(Color::Blue, 2)],
            mana_value: 3,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Counter target spell in the dreamscape.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "wrath",
            name: "Astral Decree",
            set_code: "PEN",
            pips: &[(Color::White, 2)],
            mana_value: 4,
            rarity: Rarity::Rare,
            type_line: "Sorcery",
            oracle_text: "Destroy all creatures.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "enchant",
            name: "Harmony Field",
            set_code: "PEN",
            pips: &[(Color::White, 1), (Color::Blue, 1)],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "Whenever you draw your second card each turn, create a 1/1 Spirit.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "titan",
            name: "Stellaron Colossus",
            set_code: "PEN",
            pips: &[],
            mana_value: 8,
            rarity: Rarity::Mythic,
            type_line: "Artifact Creature - Construct",
            oracle_text: "Trample, indestructible.",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "plains",
            name: "Plains",
            set_code: "JMP",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Plains",
            oracle_text: "{T}: Add {W}.",
            land_kind: LandKind::BasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "island",
            name: "Island",
            set_code: "JMP",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Island",
            oracle_text: "{T}: Add {U}.",
            land_kind: LandKind::BasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "mountain",
            name: "Mountain",
            set_code: "JMP",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Mountain",
            oracle_text: "{T}: Add {R}.",
            land_kind: LandKind::BasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "forest",
            name: "Forest",
            set_code: "JMP",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Forest",
            oracle_text: "{T}: Add {G}.",
            land_kind: LandKind::BasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        build_card(SampleCardSeed {
            id: "swamp",
            name: "Swamp",
            set_code: "JMP",
            pips: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Swamp",
            oracle_text: "{T}: Add {B}.",
            land_kind: LandKind::BasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
    ])
}

/// Runs a deterministic end-to-end showcase exercising Deckbuilder, Diagnostics,
/// MTGA Import/Export, Saved Deck Store, and Lobby Admin Rule-0 Editor workflows.
#[must_use]
pub fn run_arena_deckbuilder_ui_showcase() -> DeckbuilderShowcaseReport {
    let catalog = sample_deckbuilder_catalog();
    let catalog_card_count = catalog.cards().len();

    // 1. Verify non-admin rejection.
    let mut player_state = DeckbuilderState::new(
        catalog.clone(),
        FormatId::Commander,
        "pod-alpha",
        LobbyRole::Player,
    );
    let reject_actions = player_state.apply(DeckbuilderInput::SetRule0Toggle {
        toggle: Rule0Toggle::DisableBanlist,
        enabled: true,
    });
    let non_admin_rejected = reject_actions
        .iter()
        .any(|a| matches!(a, DeckbuilderAction::RejectedNonAdmin { .. }));

    // 2. Build a 100-card Commander deck as Lobby Admin with one banned card (Mana Crypt).
    let mut admin_state =
        DeckbuilderState::new(catalog, FormatId::Commander, "pod-alpha", LobbyRole::Admin);
    admin_state.apply(DeckbuilderInput::SetDeckName {
        name: "Sunday Harmony Showcase".to_owned(),
    });
    admin_state.apply(DeckbuilderInput::SetCommander {
        card_name: "Sunday, Harmonious Choir".to_owned(),
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Sol Ring".to_owned(),
        quantity: 1,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Dream Cancel".to_owned(),
        quantity: 1,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Astral Decree".to_owned(),
        quantity: 1,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Harmony Field".to_owned(),
        quantity: 1,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Mana Crypt".to_owned(),
        quantity: 1,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Plains".to_owned(),
        quantity: 47,
    });
    admin_state.apply(DeckbuilderInput::AddCard {
        section: DeckPaneSection::Mainboard,
        card_name: "Island".to_owned(),
        quantity: 47,
    });

    // 3. Click the Mana Crypt diagnostic issue and verify jump.
    let mana_crypt_issue_id = admin_state
        .legality
        .issues
        .iter()
        .find(|i| i.card_name.as_deref() == Some("Mana Crypt"))
        .map(|i| i.id);
    let diagnostic_jump_verified = if let Some(issue_id) = mana_crypt_issue_id {
        let jump_actions = admin_state.apply(DeckbuilderInput::ClickDiagnosticIssue { issue_id });
        jump_actions.iter().any(|a| {
            matches!(
                a,
                DeckbuilderAction::JumpedToDiagnostic {
                    card_name: Some(name),
                    ..
                } if name == "Mana Crypt"
            )
        }) && admin_state.focused_card.as_deref() == Some("Mana Crypt")
    } else {
        false
    };

    // 4. Unban Mana Crypt via Rule-0 and verify badge turns Teal (`Rule0Allowed`) and deck is legal.
    admin_state.apply(DeckbuilderInput::Rule0AddUnbanned {
        card_name: "Mana Crypt".to_owned(),
    });
    let rule0_unban_teal_verified = admin_state.legality.badge_for("Mana Crypt")
        == CardLegalityBadge::Rule0Allowed
        && admin_state.legality.is_legal;

    // 5. Commit Lobby Admin command.
    let commit_actions = admin_state.apply(DeckbuilderInput::CommitRule0Override);
    let lobby_command_emitted = commit_actions.iter().any(|a| {
        matches!(
            a,
            DeckbuilderAction::EmitLobbyCommand(LobbyAdminCommand::ApplyRulesetOverride { .. })
        )
    });

    // 6. Verify MTGA text round-trip.
    let exported_mtga = admin_state.export_mtga_text();
    let count_before = admin_state.count_indicator().current;
    admin_state.apply(DeckbuilderInput::ImportMtgaText {
        text: exported_mtga,
    });
    let mtga_round_trip_verified =
        admin_state.count_indicator().current == count_before && admin_state.legality.is_legal;

    // 7. Save custom deck and verify JSON export/import digest match.
    admin_state.apply(DeckbuilderInput::SaveCurrentDeck);
    let store_digest_before = admin_state.saved_decks.digest();
    let export_actions = admin_state.apply(DeckbuilderInput::ExportSavedDecksJson);
    let saved_store_digest_verified = export_actions.iter().any(|a| match a {
        DeckbuilderAction::SavedDecksJsonExported { json, digest } => {
            *digest == store_digest_before
                && admin_state
                    .apply(DeckbuilderInput::ImportSavedDecksJson { json: json.clone() })
                    .iter()
                    .any(|res| {
                        matches!(
                            res,
                            DeckbuilderAction::SavedDecksJsonImported {
                                deck_count: 1,
                                digest: imported_digest,
                            } if *imported_digest == store_digest_before
                        )
                    })
        }
        _ => false,
    });

    // Ensure preset enum path stays exercised as well.
    let _preset_check = Rule0Preset::ALL.len();

    let deck_count_label = admin_state.count_indicator().label;
    let avg_mv_x100 = admin_state.analytics.avg_mv_x100;
    let final_state_digest = admin_state.digest();
    let all_checks_passed = diagnostic_jump_verified
        && non_admin_rejected
        && rule0_unban_teal_verified
        && lobby_command_emitted
        && mtga_round_trip_verified
        && saved_store_digest_verified;

    DeckbuilderShowcaseReport {
        final_format: admin_state.format,
        catalog_card_count,
        deck_count_label,
        avg_mv_x100,
        diagnostic_jump: ShowcaseCheckStatus::from_bool(diagnostic_jump_verified),
        non_admin_rejection: ShowcaseCheckStatus::from_bool(non_admin_rejected),
        rule0_unban_teal: ShowcaseCheckStatus::from_bool(rule0_unban_teal_verified),
        lobby_command_emission: ShowcaseCheckStatus::from_bool(lobby_command_emitted),
        mtga_round_trip: ShowcaseCheckStatus::from_bool(mtga_round_trip_verified),
        saved_store_digest: ShowcaseCheckStatus::from_bool(saved_store_digest_verified),
        final_state_digest,
        all_checks_passed,
    }
}

/// Serializes [`run_arena_deckbuilder_ui_showcase`] to pretty-printed JSON.
pub fn run_arena_deckbuilder_ui_showcase_json() -> Result<String, DeckbuilderUiError> {
    let report = run_arena_deckbuilder_ui_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}
