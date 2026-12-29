//! Offline decklist import/export across all 13 interchange formats plus live Rule-0 compilation.

#![forbid(unsafe_code)]

use ef_commander_deck_compiler::{
    CardCatalogResolver, CompiledPlayableDeck, CompilerDeckInput, CompilerOptions, DeckCardInput,
    UnknownCardPolicy, compile_commander_deck,
};
use ef_decklist_import::{DecklistFormat, ImportedDecklist, export_decklist, import_decklist};
use ef_format_ruleset_engine::{
    CommanderMode, EffectiveRuleset, FormatId, LobbyRulesetOverride, all_builtin_rulesets,
    apply_ruleset_override, builtin_ruleset,
};

use crate::protocol::{
    DeckExportResult, DeckFormatOption, DeckbuilderSnapshot, FormatRuleOption, Rule0Summary,
    WasmError,
};

/// Returns metadata descriptors for all 13 supported internet decklist interchange formats.
#[must_use]
pub fn all_deck_format_options() -> Vec<DeckFormatOption> {
    DecklistFormat::ALL
        .iter()
        .copied()
        .map(|fmt| DeckFormatOption {
            id: fmt.as_str().to_owned(),
            label: deck_format_label(fmt).to_owned(),
            is_json: fmt.is_json(),
            is_xml: fmt.is_xml(),
            is_csv: fmt.is_csv(),
        })
        .collect()
}

/// Human-readable label for a [`DecklistFormat`].
#[must_use]
pub const fn deck_format_label(format: DecklistFormat) -> &'static str {
    match format {
        DecklistFormat::MoxfieldText => "Moxfield (.txt)",
        DecklistFormat::MoxfieldJson => "Moxfield (.json)",
        DecklistFormat::ArchidektText => "Archidekt (.txt)",
        DecklistFormat::ArchidektCsv => "Archidekt (.csv)",
        DecklistFormat::ArchidektJson => "Archidekt (.json)",
        DecklistFormat::MtgaText => "MTG Arena (.txt)",
        DecklistFormat::MtgoDek => "MTGO (.dek XML)",
        DecklistFormat::MtgoText => "MTGO (.txt)",
        DecklistFormat::EdhrecText => "EDHREC (.txt)",
        DecklistFormat::TappedOutText => "TappedOut / MWS (.dec)",
        DecklistFormat::CockatriceCod => "Cockatrice (.cod XML)",
        DecklistFormat::CsvGeneric => "CSV (ManaBox / Deckbox / Scryfall)",
        DecklistFormat::ScryfallJson => "Scryfall (.json)",
    }
}

/// Parses a decklist interchange format slug (accepting common aliases).
#[must_use]
pub fn parse_decklist_format(raw: &str) -> Option<DecklistFormat> {
    let key = raw.trim().to_ascii_lowercase().replace('-', "_");
    match key.as_str() {
        "auto" | "" => None,
        "moxfield" | "moxfield_text" | "moxfield_txt" => Some(DecklistFormat::MoxfieldText),
        "moxfield_json" => Some(DecklistFormat::MoxfieldJson),
        "archidekt" | "archidekt_text" | "archidekt_txt" => Some(DecklistFormat::ArchidektText),
        "archidekt_csv" => Some(DecklistFormat::ArchidektCsv),
        "archidekt_json" => Some(DecklistFormat::ArchidektJson),
        "mtga" | "arena" | "mtga_text" | "mtga_txt" => Some(DecklistFormat::MtgaText),
        "mtgo_dek" | "dek" => Some(DecklistFormat::MtgoDek),
        "mtgo" | "mtgo_text" | "mtgo_txt" => Some(DecklistFormat::MtgoText),
        "edhrec" | "edhrec_text" | "edhrec_txt" => Some(DecklistFormat::EdhrecText),
        "tappedout" | "tappedout_text" | "dec" => Some(DecklistFormat::TappedOutText),
        "cockatrice" | "cockatrice_cod" | "cod" => Some(DecklistFormat::CockatriceCod),
        "csv" | "csv_generic" | "manabox" | "deckbox" => Some(DecklistFormat::CsvGeneric),
        "scryfall" | "scryfall_json" => Some(DecklistFormat::ScryfallJson),
        _ => None,
    }
}

/// Returns metadata descriptors for all built-in constructed and Commander format rulesets.
#[must_use]
pub fn all_format_rule_options() -> Vec<FormatRuleOption> {
    all_builtin_rulesets()
        .into_iter()
        .map(|rs| FormatRuleOption {
            id: rs.format_id.slug().to_owned(),
            label: rs.display_name,
            starting_life: rs.starting_life,
            min_deck_size: rs.deck_size.min_deck_size,
            uses_commander: !matches!(rs.commander.mode, CommanderMode::None),
        })
        .collect()
}

/// Parses a built-in format ruleset slug.
#[must_use]
pub fn parse_format_id(raw: &str) -> Option<FormatId> {
    FormatId::parse_slug(raw)
}

/// Computes the effective ruleset summary for the UI Rule-0 editor panel.
pub fn build_rule0_summary(
    format_id: FormatId,
    override_cfg: &LobbyRulesetOverride,
) -> Result<(EffectiveRuleset, Rule0Summary), WasmError> {
    let base = builtin_ruleset(format_id);
    let effective = apply_ruleset_override(&base, override_cfg, 0, 0)
        .map_err(|err| WasmError::Rejected(err.to_string()))?;
    let summary = Rule0Summary {
        format_id,
        format_slug: format_id.slug().to_owned(),
        format_label: format_id.display_name().to_owned(),
        effective_ruleset_hash: effective.effective_ruleset_hash,
        active_override: override_cfg.clone(),
        has_overrides: effective.has_rule0_overrides(),
        diffs: effective.rule0_diffs.clone(),
    };
    Ok((effective, summary))
}

/// Imports raw decklist text using `ef-decklist-import` with optional explicit format hint.
pub fn import_raw_decklist(
    raw_text: &str,
    format_hint: Option<&str>,
) -> Result<ImportedDecklist, WasmError> {
    let hint = match format_hint {
        Some(raw) if !raw.trim().is_empty() && !raw.trim().eq_ignore_ascii_case("auto") => Some(
            parse_decklist_format(raw)
                .ok_or_else(|| WasmError::UnknownDecklistFormat(raw.to_owned()))?,
        ),
        _ => None,
    };

    import_decklist(raw_text, hint).map_err(|err| WasmError::ImportFailed(err.to_string()))
}

/// Exports an imported decklist into the requested target interchange format.
pub fn export_imported_decklist(
    deck: &ImportedDecklist,
    target_slug: &str,
) -> Result<DeckExportResult, WasmError> {
    let target = parse_decklist_format(target_slug)
        .ok_or_else(|| WasmError::UnknownDecklistFormat(target_slug.to_owned()))?;
    Ok(DeckExportResult {
        format: target,
        format_slug: target.as_str().to_owned(),
        text: export_decklist(deck, target),
    })
}

/// Converts an [`ImportedDecklist`] into a [`CompilerDeckInput`] and runs offline compilation
/// with `allow_illegal_output: true` and `SynthesizeUnknownCards` so the Deckbuilder UI always
/// displays live legality diagnostics, Rule-0 hits, and mana curve analytics.
pub fn compile_imported_for_ui(
    imported: &ImportedDecklist,
    format_id: FormatId,
    ruleset_override: &LobbyRulesetOverride,
    resolver: &CardCatalogResolver,
) -> Result<CompiledPlayableDeck, WasmError> {
    let input = CompilerDeckInput {
        deck_name: imported
            .deck_name
            .clone()
            .unwrap_or_else(|| "Imported Commander Deck".to_owned()),
        commanders: imported
            .commanders
            .iter()
            .map(|e| {
                DeckCardInput::new(e.quantity, e.export_name())
                    .with_printing(e.set_code.clone(), e.collector_number.clone())
            })
            .collect(),
        companions: imported
            .companions
            .iter()
            .map(|e| {
                DeckCardInput::new(e.quantity, e.export_name())
                    .with_printing(e.set_code.clone(), e.collector_number.clone())
            })
            .collect(),
        mainboard: imported
            .mainboard
            .iter()
            .map(|e| {
                DeckCardInput::new(e.quantity, e.export_name())
                    .with_printing(e.set_code.clone(), e.collector_number.clone())
            })
            .collect(),
        sideboard: imported
            .sideboard
            .iter()
            .map(|e| {
                DeckCardInput::new(e.quantity, e.export_name())
                    .with_printing(e.set_code.clone(), e.collector_number.clone())
            })
            .collect(),
        format: Some(format_id),
        ruleset_override: Some(ruleset_override.clone()),
    };

    let options = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::SynthesizeUnknownCards,
        max_suggestions: 3,
        admin_seat: 0,
        actor_seat: 0,
        allow_illegal_output: true,
        archetype_override: None,
    };

    compile_commander_deck(&input, resolver, &options)
        .map_err(|err| WasmError::Rejected(err.to_string()))
}

/// Projects an [`ImportedDecklist`] + optional [`CompiledPlayableDeck`] into a UI snapshot.
#[must_use]
pub fn build_deckbuilder_snapshot(
    imported: Option<&ImportedDecklist>,
    compiled: Option<&CompiledPlayableDeck>,
    last_export: Option<&DeckExportResult>,
    last_import_text: Option<&str>,
) -> DeckbuilderSnapshot {
    let Some(deck) = imported else {
        return DeckbuilderSnapshot {
            last_export: last_export.cloned(),
            last_import_text: last_import_text.map(str::to_owned),
            ..DeckbuilderSnapshot::default()
        };
    };

    let commander_count: u32 = deck
        .commanders
        .iter()
        .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
    let companion_count: u32 = deck
        .companions
        .iter()
        .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
    let mainboard_count: u32 = deck
        .mainboard
        .iter()
        .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
    let sideboard_count: u32 = deck
        .sideboard
        .iter()
        .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
    let total_cards = commander_count
        .saturating_add(companion_count)
        .saturating_add(mainboard_count)
        .saturating_add(sideboard_count);

    let commanders = deck
        .commanders
        .iter()
        .map(|e| format!("{}x {}", e.quantity, e.export_name()))
        .collect();
    let mainboard_preview = deck
        .mainboard
        .iter()
        .take(24)
        .map(|e| format!("{}x {}", e.quantity, e.export_name()))
        .collect();

    let (
        is_legal,
        legality_issues,
        rule0_unbanned_hits,
        rule0_house_banned_hits,
        rule0_relaxed_hits,
        diagnostics,
        analytics,
    ) = if let Some(comp) = compiled {
        let mut issues = Vec::new();
        for issue in &comp.legality.deck_issues {
            issues.push(format!("{issue:?}"));
        }
        for issue in &comp.legality.card_issues {
            issues.push(format!("{issue:?}"));
        }
        (
            comp.legality.is_legal,
            issues,
            comp.legality.rule0_unbanned_hits.clone(),
            comp.legality.rule0_house_banned_hits.clone(),
            comp.legality.rule0_relaxed_hits.clone(),
            comp.diagnostics.clone(),
            Some(comp.analytics.clone()),
        )
    } else {
        (
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
        )
    };

    DeckbuilderSnapshot {
        deck_name: deck.deck_name.clone(),
        detected_format: Some(deck.source_format),
        detected_format_slug: Some(deck.source_format.as_str().to_owned()),
        confidence: deck.detected_confidence,
        commander_count,
        companion_count,
        mainboard_count,
        sideboard_count,
        total_cards,
        commanders,
        mainboard_preview,
        deck_digest: deck.digest,
        is_legal,
        issue_count: legality_issues.len(),
        legality_issues,
        rule0_unbanned_hits,
        rule0_house_banned_hits,
        rule0_relaxed_hits,
        diagnostics,
        warnings: deck.warnings.clone(),
        analytics,
        last_export: last_export.cloned(),
        last_import_text: last_import_text.map(str::to_owned),
    }
}

/// Returns a rich sample decklist string for quick testing in the browser UI and tests.
#[must_use]
pub fn sample_decklist_for(format: DecklistFormat) -> &'static str {
    match format {
        DecklistFormat::MoxfieldText => SAMPLE_MOXFIELD_TEXT,
        DecklistFormat::ArchidektText => SAMPLE_ARCHIDEKT_TEXT,
        DecklistFormat::MtgaText => SAMPLE_MTGA_TEXT,
        DecklistFormat::EdhrecText => SAMPLE_EDHREC_TEXT,
        DecklistFormat::TappedOutText => SAMPLE_TAPPEDOUT_TEXT,
        DecklistFormat::MtgoDek => SAMPLE_MTGO_DEK,
        DecklistFormat::CockatriceCod => SAMPLE_COCKATRICE_COD,
        DecklistFormat::ScryfallJson => SAMPLE_SCRYFALL_JSON,
        DecklistFormat::MoxfieldJson => SAMPLE_MOXFIELD_JSON,
        DecklistFormat::ArchidektJson => SAMPLE_ARCHIDEKT_JSON,
        DecklistFormat::ArchidektCsv => SAMPLE_ARCHIDEKT_CSV,
        DecklistFormat::CsvGeneric => SAMPLE_GENERIC_CSV,
        DecklistFormat::MtgoText => SAMPLE_MTGO_TEXT,
    }
}

const SAMPLE_MOXFIELD_TEXT: &str = "\
Name: Atraxa Rule-0 Demo
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 #Ramp
1 Arcane Signet (C21) 234 #Ramp
1 Command Tower (C21) 284 #Land
1 Swords to Plowshares (C21) 106 #Removal
1 Counterspell (MH2) 267 #Interaction
1 Cultivate (C21) 188 #Ramp
1 Mana Crypt (2XM) 270 #FastMana
1 Lightning Bolt (2X2) 117 #OffColor

SIDEBOARD:
1 Swan Song (THS) 65
";

const SAMPLE_ARCHIDEKT_TEXT: &str = "\
1x Atraxa, Praetors' Voice (2XM) 190 [Commander{top}] #Superfriends ^Have,#37d67a^
1x Sol Ring (C21) 263 [Ramp] *F*
1x Arcane Signet (C21) 234 [Ramp]
1x Command Tower (C21) 284 [Land]
1x Swords to Plowshares (C21) 106 [Removal]
1x Counterspell (MH2) 267 [Interaction]
1x Swan Song (THS) 65 [Sideboard]
";

const SAMPLE_MTGA_TEXT: &str = "\
About
Name Atraxa Arena Sample

Commander
1 Atraxa, Praetors' Voice (MUL) 33

Deck
1 Sol Ring (C21) 263
1 Arcane Signet (C21) 234
1 Command Tower (C21) 284
1 Swords to Plowshares (C21) 106
1 Counterspell (MH2) 267
1 Cultivate (C21) 188
";

const SAMPLE_EDHREC_TEXT: &str = "\
Commander
1x Atraxa, Praetors' Voice

Artifacts (2)
1x Sol Ring
1x Arcane Signet

Instants (2)
1x Swords to Plowshares
1x Counterspell

Lands (1)
1x Command Tower
";

const SAMPLE_TAPPEDOUT_TEXT: &str = "\
// Commander
1x Atraxa, Praetors' Voice [2XM] *CMDR*
// Mainboard
1x Sol Ring [C21] *F*
1x Arcane Signet [C21]
1x Command Tower [C21]
SB: 1 Swan Song [THS]
";

const SAMPLE_MTGO_DEK: &str = "\
<?xml version=\"1.0\" encoding=\"utf-8\"?>
<Deck xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">
  <NetDeckID>0</NetDeckID>
  <PreConstructedID>0</PreConstructedID>
  <Cards CatID=\"62000\" Quantity=\"1\" Sideboard=\"false\" Name=\"Sol Ring\"/>
  <Cards CatID=\"62001\" Quantity=\"1\" Sideboard=\"false\" Name=\"Arcane Signet\"/>
  <Cards CatID=\"62002\" Quantity=\"1\" Sideboard=\"false\" Name=\"Command Tower\"/>
  <Cards CatID=\"62003\" Quantity=\"1\" Sideboard=\"true\" Name=\"Swan Song\"/>
</Deck>
";

const SAMPLE_MTGO_TEXT: &str = "\
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Swords to Plowshares

1 Swan Song
";

const SAMPLE_COCKATRICE_COD: &str = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<cockatrice_deck version=\"1\">
  <deckname>Atraxa Cockatrice</deckname>
  <zone name=\"main\">
    <card number=\"1\" name=\"Sol Ring\"/>
    <card number=\"1\" name=\"Arcane Signet\"/>
    <card number=\"1\" name=\"Command Tower\"/>
  </zone>
  <zone name=\"side\">
    <card number=\"1\" name=\"Atraxa, Praetors' Voice\"/>
  </zone>
</cockatrice_deck>
";

const SAMPLE_SCRYFALL_JSON: &str = r#"{
  "object": "deck",
  "name": "Atraxa Scryfall",
  "entries": {
    "commanders": [{"count": 1, "card_digest": {"name": "Atraxa, Praetors' Voice"}}],
    "mainboard": [
      {"count": 1, "card_digest": {"name": "Sol Ring"}},
      {"count": 1, "card_digest": {"name": "Command Tower"}}
    ],
    "sideboard": [{"count": 1, "card_digest": {"name": "Swan Song"}}],
    "outside": []
  }
}"#;

const SAMPLE_MOXFIELD_JSON: &str = r#"{
  "name": "Atraxa Moxfield JSON",
  "boards": {
    "commanders": {
      "cards": {
        "a": {"quantity": 1, "card": {"name": "Atraxa, Praetors' Voice", "set": "2xm", "cn": "190"}}
      }
    },
    "mainboard": {
      "cards": {
        "b": {"quantity": 1, "card": {"name": "Sol Ring", "set": "c21", "cn": "263"}},
        "c": {"quantity": 1, "card": {"name": "Command Tower", "set": "c21", "cn": "284"}}
      }
    }
  }
}"#;

const SAMPLE_ARCHIDEKT_JSON: &str = r#"{
  "name": "Atraxa Archidekt JSON",
  "cards": [
    {"quantity": 1, "categories": ["Commander"], "card": {"edition": {"editioncode": "2xm"}, "collectorNumber": "190", "oracleCard": {"name": "Atraxa, Praetors' Voice"}}},
    {"quantity": 1, "categories": ["Ramp"], "card": {"edition": {"editioncode": "c21"}, "collectorNumber": "263", "oracleCard": {"name": "Sol Ring"}}},
    {"quantity": 1, "categories": ["Land"], "card": {"edition": {"editioncode": "c21"}, "collectorNumber": "284", "oracleCard": {"name": "Command Tower"}}}
  ]
}"#;

const SAMPLE_ARCHIDEKT_CSV: &str = "\
Quantity,Name,Edition,Collector Number,Categories,Foil
1,Atraxa Praetors' Voice,2XM,190,Commander,false
1,Sol Ring,C21,263,Ramp,true
1,Command Tower,C21,284,Land,false
";

const SAMPLE_GENERIC_CSV: &str = "\
Count,Name,Edition,Collector Number,Foil
1,Sol Ring,C21,263,normal
1,Arcane Signet,C21,234,foil
1,Command Tower,C21,284,normal
";
