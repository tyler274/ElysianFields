use serde::{Deserialize, Serialize};

use crate::collection::{OwnershipGapReport, ShoppingListFormat};
use crate::goldfish::{GoldfishStats, MulliganPolicy};
use crate::manager::DeckCollectionManager;
use crate::types::{CardRole, Color, DeckCard, DeckDraft, DeckFilter};

/// Bracket evaluation row emitted in [`ShowcaseReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseBracketRow {
    pub deck_id: String,
    pub deck_name: String,
    pub bracket: u8,
    pub label: String,
    pub score: u32,
}

/// Complete deterministic demo report for `ef-deck-collection-manager`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseReport {
    pub vault_revision: u64,
    pub deck_count: usize,
    pub pinned_first_id: Option<String>,
    pub json_roundtrip_ok: bool,
    pub vault_digest: u64,
    pub brackets: Vec<ShowcaseBracketRow>,
    pub goldfish: GoldfishStats,
    pub gap_report: OwnershipGapReport,
    pub shopping_list_markdown: String,
}

fn build_exhibition_draft() -> DeckDraft {
    let mut draft = DeckDraft::commander("Stag Tribal Exhibition");
    draft.description = "Pure theme-first green stompy list".to_string();
    draft.tags.insert("casual".to_string());
    draft
        .commanders
        .push(DeckCard::new("Goreclaw, Terror of Qal Sisma", 1, 4).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 38, [Color::G], true));
    draft
        .mainboard
        .push(DeckCard::new("Colossal Dreadmaw", 1, 6).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Great Sable Stag", 1, 3).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Giant Growth", 1, 1).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Harmonize", 1, 4).with_colors([Color::G]));
    draft
}

fn build_upgraded_draft() -> DeckDraft {
    let mut draft = DeckDraft::commander("Sultai Midrange Upgraded");
    draft.description = "Focused graveyard value with light staples".to_string();
    draft.tags.insert("sultai".to_string());
    draft.tags.insert("midrange".to_string());
    draft.commanders.push(
        DeckCard::new("Muldrotha, the Gravetide", 1, 6).with_colors([Color::U, Color::B, Color::G]),
    );
    draft
        .mainboard
        .push(DeckCard::land("Island", 12, [Color::U], true));
    draft
        .mainboard
        .push(DeckCard::land("Swamp", 12, [Color::B], true));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 12, [Color::G], true));
    draft.mainboard.push(
        DeckCard::new("Command Tower", 1, 0)
            .with_produced_colors([Color::U, Color::B, Color::G])
            .with_roles([CardRole::Land]),
    );
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    draft
        .mainboard
        .push(DeckCard::new("Rhystic Study", 1, 3).with_colors([Color::U]));
    draft
        .mainboard
        .push(DeckCard::new("Cultivate", 1, 3).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Counterspell", 1, 2).with_colors([Color::U]));
    draft
        .mainboard
        .push(DeckCard::new("Demonic Tutor", 1, 2).with_colors([Color::B]));
    draft
        .mainboard
        .push(DeckCard::new("Llanowar Elves", 1, 1).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Eternal Witness", 1, 3).with_colors([Color::G]));
    draft
}

fn build_cedh_draft() -> DeckDraft {
    let mut draft = DeckDraft::commander("Blue Farm Turbo");
    draft.description = "Compact fast-mana combo shell".to_string();
    draft.tags.insert("competitive".to_string());
    draft
        .commanders
        .push(DeckCard::new("Kraum, Ludevic's Opus", 1, 5).with_colors([Color::U, Color::R]));
    draft
        .mainboard
        .push(DeckCard::land("Island", 14, [Color::U], true));
    draft
        .mainboard
        .push(DeckCard::land("Swamp", 14, [Color::B], true));
    for name in [
        "Mana Crypt",
        "Chrome Mox",
        "Mox Diamond",
        "Lotus Petal",
        "Sol Ring",
        "Ancient Tomb",
        "Dark Ritual",
    ] {
        let mv = if name == "Sol Ring" || name == "Dark Ritual" {
            1
        } else {
            0
        };
        let mut c = DeckCard::new(name, 1, mv);
        if name == "Ancient Tomb" {
            c = c.with_roles([CardRole::Land, CardRole::FastMana]);
        }
        draft.mainboard.push(c);
    }
    for name in [
        "Demonic Tutor",
        "Vampiric Tutor",
        "Imperial Seal",
        "Mystical Tutor",
        "Demonic Consultation",
    ] {
        draft
            .mainboard
            .push(DeckCard::new(name, 1, 1).with_colors([Color::B]));
    }
    for name in [
        "Force of Will",
        "Force of Negation",
        "Fierce Guardianship",
        "Pact of Negation",
        "Flusterstorm",
    ] {
        draft
            .mainboard
            .push(DeckCard::new(name, 1, 1).with_colors([Color::U]));
    }
    draft.mainboard.push(
        DeckCard::new("Thassa's Oracle", 1, 2)
            .with_colors([Color::U])
            .with_roles([CardRole::ComboPiece]),
    );
    draft
        .mainboard
        .push(DeckCard::new("Rhystic Study", 1, 3).with_colors([Color::U]));
    draft
        .mainboard
        .push(DeckCard::new("Mystic Remora", 1, 1).with_colors([Color::U]));
    draft
}

/// Runs a deterministic end-to-end showcase of vault CRUD, bracket estimation,
/// JSON round-trip, London mulligan simulation, and ownership gap reporting.
#[must_use]
pub fn showcase_deck_collection_manager() -> ShowcaseReport {
    let mut manager = DeckCollectionManager::new();
    let d1 = manager
        .create_deck(build_exhibition_draft())
        .map(|d| d.id.clone())
        .unwrap_or_default();
    let d2 = manager
        .create_deck(build_upgraded_draft())
        .map(|d| d.id.clone())
        .unwrap_or_default();
    let d3 = manager
        .create_deck(build_cedh_draft())
        .map(|d| d.id.clone())
        .unwrap_or_default();

    let _ = manager.set_favorite(&d2, true);
    let _ = manager.add_tag(&d2, "featured");

    manager.set_collection_card("Island", 12, Some(25));
    manager.set_collection_card("Swamp", 12, Some(25));
    manager.set_collection_card("Forest", 12, Some(25));
    manager.set_collection_card("Sol Ring", 1, Some(150));
    manager.set_collection_card("Command Tower", 1, Some(50));
    manager.set_collection_card("Rhystic Study", 0, Some(4500));
    manager.set_collection_card("Demonic Tutor", 0, Some(3800));

    let json_roundtrip_ok = manager
        .to_json()
        .and_then(|s| DeckCollectionManager::from_json(&s))
        .is_ok_and(|restored| restored.digest() == manager.digest());

    let pinned_first_id = manager
        .filter_decks(&DeckFilter::default())
        .first()
        .map(|d| d.id.clone());

    let mut brackets = Vec::new();
    for id in [&d1, &d2, &d3] {
        if let (Some(deck), Ok(est)) = (manager.get_deck(id), manager.estimate_deck_bracket(id)) {
            brackets.push(ShowcaseBracketRow {
                deck_id: deck.id.clone(),
                deck_name: deck.name.clone(),
                bracket: est.bracket.as_u8(),
                label: est.bracket.label().to_string(),
                score: est.score,
            });
        }
    }

    let goldfish = manager
        .goldfish_deck(&d2, 0xEF67_2026_u64, 500, &MulliganPolicy::default())
        .unwrap_or(GoldfishStats {
            seed: 0,
            iterations: 0,
            avg_mulligans_x100: 0,
            keep_at_7_bps: 0,
            keep_at_6_bps: 0,
            keep_at_5_bps: 0,
            keep_at_4_or_less_bps: 0,
            avg_lands_x100: 0,
            land_screw_bps: 0,
            land_flood_bps: 0,
            color_screw_bps: 0,
            t1_play_bps: 0,
            t2_play_bps: 0,
            t3_play_bps: 0,
            t4_play_bps: 0,
            digest: 0,
        });

    let gap_report = manager
        .check_deck_ownership(&d2)
        .unwrap_or(OwnershipGapReport {
            deck_id: d2.clone(),
            deck_name: String::new(),
            total_required: 0,
            total_owned: 0,
            total_missing: 0,
            completion_bps: 0,
            missing_items: Vec::new(),
            estimated_missing_cents: None,
            unpriced_missing_count: 0,
            digest: 0,
        });

    let shopping_list_markdown = manager
        .export_deck_shopping_list(&d2, ShoppingListFormat::Markdown)
        .unwrap_or_default();

    ShowcaseReport {
        vault_revision: manager.revision(),
        deck_count: manager.deck_count(),
        pinned_first_id,
        json_roundtrip_ok,
        vault_digest: manager.digest(),
        brackets,
        goldfish,
        gap_report,
        shopping_list_markdown,
    }
}

/// Serializes [`showcase_deck_collection_manager`] to canonical pretty JSON.
#[must_use]
pub fn showcase_deck_collection_manager_json() -> String {
    serde_json::to_string_pretty(&showcase_deck_collection_manager())
        .unwrap_or_else(|_| "{}".to_string())
}
