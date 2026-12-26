use crate::normalize::{strip_bom, zone_from_label};
use crate::parsers::text_common::parse_rich_card_line;
use crate::types::{DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist};

/// Parses TappedOut / Apprentice / MWS text (`.txt` / `.dec`).
///
/// Supports `1x Card Name *CMDR*`, `SB: 1 Card`, `//` comments (including section hints
/// like `// Commander` or `// Sideboard`), `[SET]` tags, and `*F*`/`*E*` foil markers.
pub fn parse_tappedout_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::TappedOutText, 0);
    let mut current_section = DeckSection::Mainboard;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(comment) = line.strip_prefix("//") {
            let text = comment.trim();
            if let Some(name) = text
                .strip_prefix("NAME:")
                .or_else(|| text.strip_prefix("Name:"))
            {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    deck.deck_name = Some(trimmed.to_string());
                }
            } else if let Some(zone) = zone_from_label(text.trim_end_matches(':')) {
                current_section = zone;
            }
            continue;
        }

        if let Some(zone) = zone_from_label(line.trim_end_matches(':'))
            && !line.contains(' ')
        {
            current_section = zone;
            continue;
        }

        if let Some(parsed) = parse_rich_card_line(line, line_no) {
            let target = parsed.section_override.unwrap_or(current_section);
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                "unrecognized TappedOut/MWS line skipped",
                Some(line),
            ));
        }
    }

    Ok(deck)
}
