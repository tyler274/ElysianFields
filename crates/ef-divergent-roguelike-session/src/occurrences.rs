//! Branching risk-reward Occurrence events for Divergent Universe runs.

use serde::{Deserialize, Serialize};

use crate::blessings::HsrPath;

/// One selectable risk/reward branch inside an [`OccurrenceDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceChoice {
    /// Choice ID unique within the occurrence.
    pub id: String,
    /// Short button label.
    pub label: String,
    /// Outcome description.
    pub summary: String,
    /// Cosmic Fragment delta (positive mints, negative levies clamped tax).
    pub fragment_delta: i64,
    /// Party/player HP delta.
    pub hp_delta: i32,
    /// Optional Path from which a random Blessing is granted.
    pub grants_blessing_path: Option<HsrPath>,
    /// Optional specific Curio ID granted.
    pub grants_curio_id: Option<String>,
    /// Whether this risky option attaches a random chaotic/negative curio.
    pub grants_negative_curio: bool,
    /// Whether this option upgrades the player's first un-upgraded card.
    pub upgrades_card: bool,
    /// Whether this option removes the player's weakest/last card (if deck allows).
    pub removes_card: bool,
}

/// A branching narrative Occurrence event placed on `Occurrence` star-map nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceDef {
    /// Stable catalog identifier.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Narrative flavor prompt.
    pub flavor: String,
    /// Branching choices (2-3 options).
    pub choices: Vec<OccurrenceChoice>,
}

/// Returns the built-in catalog of 8 branching HSR-themed Occurrences.
#[must_use]
pub fn occurrence_catalog() -> Vec<OccurrenceDef> {
    vec![
        OccurrenceDef {
            id: "occ_ruan_mei".to_owned(),
            title: "Ruan Mei (Part I)".to_owned(),
            flavor:
                "A serene projection offers either a rare Curio bundle or pure Path illumination."
                    .to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "take_fragments".to_owned(),
                    label: "Accept the research stipend".to_owned(),
                    summary: "Gain 150 Cosmic Fragments.".to_owned(),
                    fragment_delta: 150,
                    hp_delta: 0,
                    grants_blessing_path: None,
                    grants_curio_id: Some("curio_laurel_crown".to_owned()),
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "take_blessing".to_owned(),
                    label: "Study the Erudition theorem".to_owned(),
                    summary: "Gain an Erudition Blessing and upgrade a card.".to_owned(),
                    fragment_delta: 25,
                    hp_delta: 0,
                    grants_blessing_path: Some(HsrPath::Erudition),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: true,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_mechanical_city".to_owned(),
            title: "Mechanical City".to_owned(),
            flavor: "Brass gears hum behind a locked vault bearing the Rubert crest.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "claim_piston".to_owned(),
                    label: "Pry loose the Rubert Empire Piston".to_owned(),
                    summary:
                        "Gain Rubert Empire Piston (+damage, +tax) and 60 Fragments, lose 6 HP."
                            .to_owned(),
                    fragment_delta: 60,
                    hp_delta: -6,
                    grants_blessing_path: None,
                    grants_curio_id: Some("curio_rubert_empire_piston".to_owned()),
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "salvage_safe".to_owned(),
                    label: "Salvage safe plating".to_owned(),
                    summary: "Gain a Preservation Blessing and 40 Fragments.".to_owned(),
                    fragment_delta: 40,
                    hp_delta: 0,
                    grants_blessing_path: Some(HsrPath::Preservation),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_cuckoo_fanatic".to_owned(),
            title: "The Cuckoo Clock Fanatic".to_owned(),
            flavor: "A ticking merchant trades hefty payouts for a ticking liability.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "accept_clock".to_owned(),
                    label: "Take the ticking loan".to_owned(),
                    summary: "Gain 120 Cosmic Fragments, receive a Cuckoo Clock.".to_owned(),
                    fragment_delta: 120,
                    hp_delta: 0,
                    grants_blessing_path: None,
                    grants_curio_id: Some("curio_cuckoo_clock".to_owned()),
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "decline_politely".to_owned(),
                    label: "Decline and prune baggage".to_owned(),
                    summary: "Remove a card from your deck and heal 5 HP.".to_owned(),
                    fragment_delta: 0,
                    hp_delta: 5,
                    grants_blessing_path: None,
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: true,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_memory_bubble".to_owned(),
            title: "Memory Bubble".to_owned(),
            flavor: "A pearlescent sphere replays a forgotten duel across the stars.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "embrace_fury".to_owned(),
                    label: "Channel the vanguard's fury".to_owned(),
                    summary: "Gain a Destruction Blessing and lose 4 HP.".to_owned(),
                    fragment_delta: 20,
                    hp_delta: -4,
                    grants_blessing_path: Some(HsrPath::Destruction),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "seek_harmony".to_owned(),
                    label: "Harmonize the echo".to_owned(),
                    summary: "Gain a Harmony Blessing and heal 6 HP.".to_owned(),
                    fragment_delta: 0,
                    hp_delta: 6,
                    grants_blessing_path: Some(HsrPath::Harmony),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_bounty_contract".to_owned(),
            title: "Bounty Hunter's Contract".to_owned(),
            flavor: "An encrypted terminal flashes coordinates for a fleeting mark.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "sign_contract".to_owned(),
                    label: "Accept the Hunt contract".to_owned(),
                    summary: "Gain a Hunt Blessing and 70 Fragments.".to_owned(),
                    fragment_delta: 70,
                    hp_delta: -3,
                    grants_blessing_path: Some(HsrPath::Hunt),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "sell_intel".to_owned(),
                    label: "Sell the dossier".to_owned(),
                    summary: "Gain 90 Fragments with a chance of chaotic baggage.".to_owned(),
                    fragment_delta: 90,
                    hp_delta: 0,
                    grants_blessing_path: None,
                    grants_curio_id: None,
                    grants_negative_curio: true,
                    upgrades_card: false,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_wishing_scales".to_owned(),
            title: "Wishing Scales".to_owned(),
            flavor: "Two brass pans measure ambition against endurance.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "weight_gold".to_owned(),
                    label: "Tip toward fortune".to_owned(),
                    summary: "Gain 80 Fragments and an Elation Blessing.".to_owned(),
                    fragment_delta: 80,
                    hp_delta: -5,
                    grants_blessing_path: Some(HsrPath::Elation),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "weight_vitality".to_owned(),
                    label: "Tip toward vitality".to_owned(),
                    summary: "Heal 12 HP and gain an Abundance Blessing.".to_owned(),
                    fragment_delta: 0,
                    hp_delta: 12,
                    grants_blessing_path: Some(HsrPath::Abundance),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_cosmic_stall".to_owned(),
            title: "Cosmic Market Stall".to_owned(),
            flavor: "A velvet-draped kiosk trades upgrades for spare fragments.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "polish_gear".to_owned(),
                    label: "Reforge a card for 30 Fragments".to_owned(),
                    summary: "Pay up to 30 Fragments to upgrade a card.".to_owned(),
                    fragment_delta: -30,
                    hp_delta: 0,
                    grants_blessing_path: None,
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: true,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "walk_away".to_owned(),
                    label: "Claim a free sample".to_owned(),
                    summary: "Gain 35 Cosmic Fragments.".to_owned(),
                    fragment_delta: 35,
                    hp_delta: 0,
                    grants_blessing_path: None,
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: false,
                },
            ],
        },
        OccurrenceDef {
            id: "occ_aeon_shrine".to_owned(),
            title: "Simulated Aeon Shrine".to_owned(),
            flavor: "A flickering glyph murmurs across the Nihility horizon.".to_owned(),
            choices: vec![
                OccurrenceChoice {
                    id: "offer_fragments".to_owned(),
                    label: "Tribute 25 Fragments".to_owned(),
                    summary: "Gain a Nihility Blessing and upgrade a card.".to_owned(),
                    fragment_delta: -25,
                    hp_delta: 0,
                    grants_blessing_path: Some(HsrPath::Nihility),
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: true,
                    removes_card: false,
                },
                OccurrenceChoice {
                    id: "cleanse_deck".to_owned(),
                    label: "Meditate in silence".to_owned(),
                    summary: "Remove a card from your deck and heal 4 HP.".to_owned(),
                    fragment_delta: 0,
                    hp_delta: 4,
                    grants_blessing_path: None,
                    grants_curio_id: None,
                    grants_negative_curio: false,
                    upgrades_card: false,
                    removes_card: true,
                },
            ],
        },
    ]
}

/// Finds an occurrence by ID.
#[must_use]
pub fn occurrence_by_id(id: &str) -> Option<OccurrenceDef> {
    occurrence_catalog().into_iter().find(|o| o.id == id)
}
