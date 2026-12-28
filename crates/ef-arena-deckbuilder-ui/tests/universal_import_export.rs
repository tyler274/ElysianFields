//! Integration tests for universal 13-format decklist import/export in `ef-arena-deckbuilder-ui`.

use ef_arena_deckbuilder_ui::{
    DeckbuilderAction, DeckbuilderInput, DeckbuilderState, DecklistFormat, FormatId, LobbyRole,
    sample_deckbuilder_catalog,
};

fn make_state() -> DeckbuilderState {
    DeckbuilderState::new(
        sample_deckbuilder_catalog(),
        FormatId::Commander,
        "universal-import-lobby",
        LobbyRole::Admin,
    )
}

const MOXFIELD_SAMPLE: &str = "\
Name: Atraxa Moxfield Test

COMMANDER:
1 Atraxa, Praetors' Voice (CMM) 723 *E* #Commander

DECK:
1 Sol Ring (CMM) 933 #Ramp
1 Counterspell (CMM) 81 #Interaction
1 Rhystic Study (WOT) 25 #Draw
47 Plains (FDN) 272 #Land
49 Island (FDN) 274 #Land
";

const ARCHIDEKT_SAMPLE: &str = "\
1x Atraxa, Praetors' Voice (CMM) 723 [Commander{top}]
1x Sol Ring (CMM) 933 [Ramp]
1x Swords to Plowshares (CMM) 63 [Removal]
47x Plains (FDN) 272 [Land]
50x Island (FDN) 274 [Land]
";

const EDHREC_SAMPLE: &str = "\
Commander
1 Atraxa, Praetors' Voice

Artifacts (1)
1 Sol Ring

Instants (1)
1 Counterspell

Lands (97)
48 Plains
49 Island
";

const MTGA_SAMPLE: &str = "\
Commander
1 Sunday, Harmonious Choir

Deck
1 Sol Ring
1 Swords to Plowshares
1 Counterspell
47 Plains
49 Island
";

#[test]
fn universal_import_auto_detects_formats_and_populates_view() {
    for (raw, expected_fmt, expected_cmdr) in [
        (
            MOXFIELD_SAMPLE,
            DecklistFormat::MoxfieldText,
            "Atraxa, Praetors' Voice",
        ),
        (
            ARCHIDEKT_SAMPLE,
            DecklistFormat::ArchidektText,
            "Atraxa, Praetors' Voice",
        ),
        (
            EDHREC_SAMPLE,
            DecklistFormat::EdhrecText,
            "Atraxa, Praetors' Voice",
        ),
        (
            MTGA_SAMPLE,
            DecklistFormat::MtgaText,
            "Sunday, Harmonious Choir",
        ),
    ] {
        let mut state = make_state();
        let actions = state.apply(DeckbuilderInput::ImportUniversalDecklist {
            text: raw.to_owned(),
            format_hint: None,
        });
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, DeckbuilderAction::DeckImported { .. })),
            "expected DeckImported for {expected_fmt:?}, got {actions:?}"
        );
        let view = state.view();
        assert_eq!(view.detected_import_format, Some(expected_fmt));
        assert_eq!(
            view.active_deck.commander.as_ref().map(|c| c.name.as_str()),
            Some(expected_cmdr)
        );
        assert_eq!(view.analytics.total_cards, 100);
    }
}

#[test]
fn universal_export_format_switch_round_trips_all_gui_formats() {
    let mut state = make_state();
    let _ = state.apply(DeckbuilderInput::ImportUniversalDecklist {
        text: MOXFIELD_SAMPLE.to_owned(),
        format_hint: None,
    });

    for target in [
        DecklistFormat::MoxfieldText,
        DecklistFormat::ArchidektText,
        DecklistFormat::MtgaText,
        DecklistFormat::MtgoDek,
        DecklistFormat::EdhrecText,
        DecklistFormat::CockatriceCod,
        DecklistFormat::CsvGeneric,
        DecklistFormat::MoxfieldJson,
    ] {
        let actions = state.apply(DeckbuilderInput::SetExportFormat { format: target });
        assert_eq!(
            actions,
            vec![DeckbuilderAction::ExportFormatChanged { format: target }]
        );
        assert_eq!(state.view().export_format, target);

        let exported_actions = state.apply(DeckbuilderInput::ExportCurrentFormat);
        let text = exported_actions
            .iter()
            .find_map(|a| match a {
                DeckbuilderAction::DeckExported { text } => Some(text.clone()),
                _ => None,
            })
            .expect("expected DeckExported");
        assert!(!text.trim().is_empty(), "empty export for {target:?}");

        let mut reimported = make_state();
        let re_actions = reimported.apply(DeckbuilderInput::ImportUniversalDecklist {
            text,
            format_hint: Some(target),
        });
        assert!(
            re_actions
                .iter()
                .any(|a| matches!(a, DeckbuilderAction::DeckImported { .. })),
            "round-trip reimport failed for {target:?}: {re_actions:?}"
        );
        assert_eq!(
            reimported.analytics.total_cards, 100,
            "round-trip card count mismatch for {target:?}"
        );
    }
}

#[test]
fn universal_import_surfaces_warnings_and_preserves_deck_on_error() {
    let mut state = make_state();
    let _ = state.apply(DeckbuilderInput::ImportUniversalDecklist {
        text: MTGA_SAMPLE.to_owned(),
        format_hint: None,
    });
    assert_eq!(state.analytics.total_cards, 100);

    // Malformed lines in a Moxfield list trigger non-fatal warnings.
    let with_warning = "\
COMMANDER:
1 Atraxa, Praetors' Voice

DECK:
??? not a card line
1 Sol Ring
98 Plains
";
    let _ = state.apply(DeckbuilderInput::ImportUniversalDecklist {
        text: with_warning.to_owned(),
        format_hint: Some(DecklistFormat::MoxfieldText),
    });
    assert_eq!(
        state.view().detected_import_format,
        Some(DecklistFormat::MoxfieldText)
    );
    assert!(
        !state.view().import_warnings.is_empty(),
        "expected malformed line warning to surface"
    );

    let prev_total = state.analytics.total_cards;
    let prev_cmdr = state.commander.clone();
    let err_actions = state.apply(DeckbuilderInput::ImportUniversalDecklist {
        text: "   \n  ".to_owned(),
        format_hint: None,
    });
    assert!(
        err_actions
            .iter()
            .any(|a| matches!(a, DeckbuilderAction::ImportFailed { .. }))
    );
    assert_eq!(state.analytics.total_cards, prev_total);
    assert_eq!(state.commander, prev_cmdr);
    assert!(state.last_error.is_some());
}

#[test]
fn new_deckbuilder_inputs_round_trip_through_serde_json() {
    let inputs = [
        DeckbuilderInput::ImportUniversalDecklist {
            text: MOXFIELD_SAMPLE.to_owned(),
            format_hint: Some(DecklistFormat::MoxfieldText),
        },
        DeckbuilderInput::SetExportFormat {
            format: DecklistFormat::CockatriceCod,
        },
        DeckbuilderInput::ExportCurrentFormat,
    ];
    for input in inputs {
        let json = serde_json::to_string(&input).expect("serialize input");
        let back: DeckbuilderInput = serde_json::from_str(&json).expect("deserialize input");
        assert_eq!(back, input);
    }
}
