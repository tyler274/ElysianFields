pub mod archidekt;
pub mod cockatrice;
pub mod csv_common;
pub mod csv_generic;
pub mod edhrec;
pub mod moxfield;
pub mod mtga;
pub mod mtggoldfish;
pub mod mtgo;
pub mod scryfall;
pub mod tappedout;
pub mod text_common;

use crate::types::{DecklistFormat, ImportError, ImportedDecklist};

/// Dispatches parsing for the given resolved `DecklistFormat`.
pub fn parse_with_format(
    input: &str,
    format: DecklistFormat,
    confidence: u8,
) -> Result<ImportedDecklist, ImportError> {
    let mut deck = match format {
        DecklistFormat::MoxfieldText => moxfield::parse_moxfield_text(input)?,
        DecklistFormat::MoxfieldJson => moxfield::parse_moxfield_json(input)?,
        DecklistFormat::ArchidektText => archidekt::parse_archidekt_text(input)?,
        DecklistFormat::ArchidektCsv => archidekt::parse_archidekt_csv(input)?,
        DecklistFormat::ArchidektJson => archidekt::parse_archidekt_json(input)?,
        DecklistFormat::MtgaText => mtga::parse_mtga_text(input)?,
        DecklistFormat::MtgoDek => mtgo::parse_mtgo_dek(input)?,
        DecklistFormat::MtgoText => mtgo::parse_mtgo_text(input)?,
        DecklistFormat::EdhrecText => edhrec::parse_edhrec_text(input)?,
        DecklistFormat::TappedOutText => tappedout::parse_tappedout_text(input)?,
        DecklistFormat::CockatriceCod => cockatrice::parse_cockatrice_cod(input)?,
        DecklistFormat::CsvGeneric => csv_generic::parse_csv_generic(input)?,
        DecklistFormat::ScryfallJson => scryfall::parse_scryfall_json(input)?,
    };
    deck.source_format = format;
    deck.detected_confidence = confidence;
    if deck.total_cards() == 0 {
        return Err(ImportError::NoCardsFound);
    }
    deck.recompute_digest();
    Ok(deck)
}
