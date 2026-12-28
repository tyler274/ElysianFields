#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-mtg-importer`.

use ef_mtg_importer::{
    ImportFormat, NormalizedSetImport, RawImportCard, RawImportFace, build_swarm_worklist,
    generate_rust_set_module, is_path_lfs_tracked, parse_gitattributes,
    swarm_assist::MAX_SWARM_LANES, synthesize_set_rules,
};
use ef_mtg_oracle::CardLayout;

fn single_card_import(name: &str, oracle_text: &str) -> NormalizedSetImport {
    NormalizedSetImport {
        set_code: "AUD\n// injected".to_owned(),
        set_name: "Audit\u{202E}Set\\".to_owned(),
        source_format: ImportFormat::MtgJsonSet,
        cards: vec![RawImportCard {
            name: name.to_owned(),
            set_code: "AUD".to_owned(),
            collector_number: "1".to_owned(),
            layout: CardLayout::Normal,
            color_identity: Vec::new(),
            keywords: Vec::new(),
            faces: vec![RawImportFace {
                name: name.to_owned(),
                mana_cost: Some("{1}".to_owned()),
                type_line: "Sorcery".to_owned(),
                oracle_text: oracle_text.to_owned(),
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: Vec::new(),
                color_identity: Vec::new(),
            }],
        }],
    }
}

#[test]
fn swarm_worklist_clamps_lane_count_and_sanitizes_stubs() {
    let import = single_card_import("Evil\nCard\"\\", "Exile the universe in a novel way.");
    let report = synthesize_set_rules(&import, None);
    let worklist = build_swarm_worklist(&report, usize::MAX);
    assert_eq!(worklist.lane_count, MAX_SWARM_LANES);
    assert_eq!(worklist.lanes.len(), MAX_SWARM_LANES);
    let task = &worklist.lanes[0].tasks[0];
    assert!(!task.test_stub.contains('\u{202E}'));
    assert!(
        task.test_stub
            .contains("#[ignore = \"SWARM_TODO: complete Evil Card'/\"]")
    );

    let bundle = generate_rust_set_module(&report);
    assert!(!bundle.module_code.contains("\n// injected"));
    assert!(!bundle.module_code.contains('\u{202E}'));
    assert!(!bundle.test_code.contains('\u{202E}'));
    assert!(
        bundle
            .test_code
            .contains("#[ignore = \"SWARM_TODO: complete Evil Card'/\"]")
    );
}

#[test]
fn synthesizer_caps_huge_token_counts_and_rejects_signed_digits() {
    let import_huge = single_card_import(
        "Token Flood",
        "Create 999999999 1/1 green Saproling creature tokens.",
    );
    let report_huge = synthesize_set_rules(&import_huge, None);
    assert_eq!(report_huge.cards.len(), 1);
    assert!(report_huge.cards[0].effects.is_empty());
    assert_eq!(report_huge.cards[0].unresolved.len(), 1);

    let import_signed = single_card_import(
        "Signed Tax",
        "Draw +2 cards. Counter target spell unless its controller pays {+1}.",
    );
    let report_signed = synthesize_set_rules(&import_signed, None);
    assert!(report_signed.cards[0].effects.is_empty());
}

#[test]
fn lfs_glob_matcher_handles_repeated_doublestars_without_backtracking() {
    let rules = parse_gitattributes("**/**/**/**/**/**/**/**/target.png filter=lfs\n");
    let deep_miss = format!(
        "{}/other.png",
        (0..40).map(|_| "a").collect::<Vec<_>>().join("/")
    );
    assert!(!is_path_lfs_tracked(&deep_miss, &rules));

    let deep_hit = format!(
        "{}/target.png",
        (0..12).map(|_| "d").collect::<Vec<_>>().join("/")
    );
    assert!(is_path_lfs_tracked(&deep_hit, &rules));
}
