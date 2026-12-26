//! Deterministic showcase demonstrating share code round-trip and import diff reporting.

use serde::{Deserialize, Serialize};

use crate::codec::{decode_share_code, encode_share_code};
use crate::diff::{diff_decks, render_diff_text};
use crate::error::ShareDiffError;
use crate::types::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, ColorPips, DeckCard, DeckDiffReport, DeckFormat,
    DeckSection, DeckSnapshot,
};

/// Bundle emitted by [`showcase_deck_share_diff`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseDeckShareDiff {
    pub before_share_code: String,
    pub after_share_code: String,
    pub report: DeckDiffReport,
    pub rendered_text: String,
}

/// Builds a deterministic Dimir Commander upgrade scenario, round-trips both lists
/// through `EFDECK1:` share codes, diffs them, and returns the structured report.
pub fn showcase_deck_share_diff() -> Result<ShowcaseDeckShareDiff, ShareDiffError> {
    let before = DeckSnapshot::new("Dimir Echoes v1", DeckFormat::Commander)
        .with_declared_bracket(2)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "Echo Archivist", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(0, 1, 1, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Sol Ring", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Cancel", 1)
                .with_mana_value(3)
                .with_pips(ColorPips::new(0, 2, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Diabolic Tutor", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(0, 0, 2, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Arcane Signet", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Island", 48).with_basic_land(),
            DeckCard::new(DeckSection::Main, "Swamp", 47).with_basic_land(),
        ]);

    let after = DeckSnapshot::new("Dimir Echoes v2", DeckFormat::Commander)
        .with_declared_bracket(2)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "Echo Archivist", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(0, 1, 1, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Sol Ring", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Counterspell", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 2, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Demonic Tutor", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 0, 1, 0, 0, 0))
                .with_game_changer(),
            DeckCard::new(DeckSection::Maybeboard, "Arcane Signet", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Island", 49).with_basic_land(),
            DeckCard::new(DeckSection::Main, "Swamp", 46).with_basic_land(),
        ]);

    let before_share_code = encode_share_code(&before)?;
    let after_share_code = encode_share_code(&after)?;
    let decoded_before = decode_share_code(&before_share_code)?;
    let decoded_after = decode_share_code(&after_share_code)?;

    let report = diff_decks(&decoded_before, &decoded_after)?;
    let rendered_text = render_diff_text(&report);

    Ok(ShowcaseDeckShareDiff {
        before_share_code,
        after_share_code,
        report,
        rendered_text,
    })
}

/// Serializes [`showcase_deck_share_diff`] to pretty JSON.
pub fn showcase_deck_share_diff_json() -> Result<String, ShareDiffError> {
    let showcase = showcase_deck_share_diff()?;
    serde_json::to_string_pretty(&showcase).map_err(|err| ShareDiffError::JsonCodec {
        message: err.to_string(),
    })
}
