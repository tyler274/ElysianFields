use serde::{Deserialize, Serialize};

use crate::export::export_decklist;
use crate::import_decklist;
use crate::types::DecklistFormat;

/// Per-format demo summary entry produced by `showcase_import_report()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseFormatSummary {
    pub detected_format: DecklistFormat,
    pub confidence: u8,
    pub commander_count: u32,
    pub mainboard_count: u32,
    pub total_cards: u32,
    pub digest: u64,
    pub roundtrip_ok: bool,
}

/// Complete multi-format verification report suitable for CLI/MCP demos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseReport {
    pub formats_tested: usize,
    pub all_roundtrips_ok: bool,
    pub summaries: Vec<ShowcaseFormatSummary>,
}

/// Runs canonical sample Commander snippets through detection, import, and round-trip export.
#[must_use]
pub fn showcase_import_report() -> ShowcaseReport {
    let sample_moxfield = "\
Name: Atraxa Showcase
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 #Ramp
1 Arcane Signet (C21) 234 #Ramp
1 Command Tower (C21) 284

SIDEBOARD:
1 Swan Song (THS) 65
";

    let sample_archidekt = "\
1x Atraxa, Praetors' Voice (2XM) 190 [Commander{top}] #Superfriends ^Have,#37d67a^
1x Sol Ring (C21) 263 [Ramp] *F*
1x Command Tower (C21) 284 [Land]
1x Swan Song (THS) 65 [Sideboard]
";

    let sample_mtga = "\
About
Name Atraxa Arena

Commander
1 Atraxa, Praetors' Voice (MUL) 33

Deck
1 Sol Ring (C21) 263
1 Command Tower (C21) 284
";

    let sample_edhrec = "\
Commander
1x Atraxa, Praetors' Voice

Artifacts (2)
1x Sol Ring
1x Arcane Signet

Lands (1)
1x Command Tower
";

    let sample_tappedout = "\
// Commander
1x Atraxa, Praetors' Voice [2XM] *CMDR*
// Mainboard
1x Sol Ring [C21] *F*
SB: 1 Swan Song [THS]
";

    let sample_cockatrice = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<cockatrice_deck version=\"1\">
  <deckname>Atraxa Pod</deckname>
  <zone name=\"commander\">
    <card number=\"1\" name=\"Atraxa, Praetors&apos; Voice\"/>
  </zone>
  <zone name=\"main\">
    <card number=\"1\" name=\"Sol Ring\"/>
    <card number=\"1\" name=\"Command Tower\"/>
  </zone>
</cockatrice_deck>
";

    let samples: &[(&str, DecklistFormat)] = &[
        (sample_moxfield, DecklistFormat::MoxfieldText),
        (sample_archidekt, DecklistFormat::ArchidektText),
        (sample_mtga, DecklistFormat::MtgaText),
        (sample_edhrec, DecklistFormat::EdhrecText),
        (sample_tappedout, DecklistFormat::TappedOutText),
        (sample_cockatrice, DecklistFormat::CockatriceCod),
    ];

    let mut summaries = Vec::with_capacity(samples.len());
    for &(input, expected) in samples {
        let Ok(deck) = import_decklist(input, None) else {
            continue;
        };
        let exported = export_decklist(&deck, expected);
        let roundtrip_ok = import_decklist(&exported, Some(expected)).is_ok_and(|rt| {
            rt.total_cards() == deck.total_cards() && rt.commanders.len() == deck.commanders.len()
        });
        summaries.push(ShowcaseFormatSummary {
            detected_format: deck.source_format,
            confidence: deck.detected_confidence,
            commander_count: deck.section_count(crate::types::DeckSection::Commander),
            mainboard_count: deck.section_count(crate::types::DeckSection::Mainboard),
            total_cards: deck.total_cards(),
            digest: deck.digest,
            roundtrip_ok,
        });
    }

    let all_roundtrips_ok = !summaries.is_empty() && summaries.iter().all(|s| s.roundtrip_ok);
    ShowcaseReport {
        formats_tested: summaries.len(),
        all_roundtrips_ok,
        summaries,
    }
}
