//! Integration tests for `ef-mtg-importer`.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_hsr_sets::hss_set;
use ef_mtg_cards::{EffectNode, TargetFilter};
use ef_mtg_importer::{
    ImportFormat, LfsAuditReport, SetImportReport, SwarmTaskPriority, SwarmWorklist, SynthesisTier,
    audit_lfs_directory, audit_lfs_directory_with_prefix, build_swarm_worklist,
    canonical_gitattributes, generate_rust_set_module, parse_auto_detect, parse_set_import,
    sha256_hex, synthesize_set_rules,
};

fn classics_mtgjson_set() -> &'static str {
    r#"{
  "meta": { "version": "5.2.2" },
  "data": {
    "code": "CLS",
    "name": "Classic Staples",
    "cards": [
      {
        "name": "Lightning Bolt",
        "number": "001",
        "manaCost": "{R}",
        "colorIdentity": ["R"],
        "typeLine": "Instant",
        "text": "Lightning Bolt deals 3 damage to any target."
      },
      {
        "name": "Counterspell",
        "number": "002",
        "manaCost": "{U}{U}",
        "colorIdentity": ["U"],
        "typeLine": "Instant",
        "text": "Counter target spell."
      },
      {
        "name": "Divination",
        "number": "003",
        "manaCost": "{2}{U}",
        "colorIdentity": ["U"],
        "typeLine": "Sorcery",
        "text": "Draw two cards."
      },
      {
        "name": "Sol Ring",
        "number": "004",
        "manaCost": "{1}",
        "colorIdentity": [],
        "typeLine": "Artifact",
        "text": "{T}: Add {C}{C}."
      },
      {
        "name": "Wrath of God",
        "number": "005",
        "manaCost": "{2}{W}{W}",
        "colorIdentity": ["W"],
        "typeLine": "Sorcery",
        "text": "Destroy all creatures. They can't be regenerated."
      }
    ]
  }
}"#
}

fn wild_cards_atomic_json() -> &'static str {
    r#"{
  "meta": { "version": "5.2.2" },
  "data": {
    "Shahrazad": [
      {
        "name": "Shahrazad",
        "layout": "normal",
        "manaCost": "{W}{W}",
        "type": "Sorcery",
        "colorIdentity": ["W"],
        "text": "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up."
      }
    ],
    "Humility": [
      {
        "name": "Humility",
        "layout": "normal",
        "manaCost": "{2}{W}{W}",
        "type": "Enchantment",
        "colorIdentity": ["W"],
        "text": "All creatures lose all abilities and have base power and toughness 1/1."
      }
    ],
    "Trinisphere": [
      {
        "name": "Trinisphere",
        "layout": "normal",
        "manaCost": "{3}",
        "type": "Artifact",
        "colorIdentity": [],
        "text": "As long as Trinisphere is untapped, each spell that would cost less than three mana to cast costs three mana to cast."
      }
    ],
    "Doubling Season": [
      {
        "name": "Doubling Season",
        "layout": "normal",
        "manaCost": "{4}{G}",
        "type": "Enchantment",
        "colorIdentity": ["G"],
        "text": "If an effect would create one or more tokens under your control, it creates twice that many of those tokens instead.\nIf an effect would put one or more counters on a permanent you control, it puts twice that many of those counters on that permanent instead."
      }
    ],
    "Panglacial Wurm": [
      {
        "name": "Panglacial Wurm",
        "layout": "normal",
        "manaCost": "{5}{G}{G}",
        "type": "Creature — Wurm",
        "colorIdentity": ["G"],
        "power": "9",
        "toughness": "5",
        "keywords": ["Trample"],
        "text": "Trample\nWhile you're searching your library, you may cast Panglacial Wurm from your library."
      }
    ]
  }
}"#
}

fn temp_test_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "ef_mtg_importer_{label}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn parses_all_four_formats_and_auto_detects() {
    // 1. MTGJSON v5 Set
    let set_imp = parse_auto_detect(classics_mtgjson_set()).expect("auto-detect mtgjson set");
    assert_eq!(set_imp.source_format, ImportFormat::MtgJsonSet);
    assert_eq!(set_imp.set_code, "CLS");
    assert_eq!(set_imp.cards.len(), 5);

    // 2. MTGJSON v5 AtomicCards
    let atomic_imp = parse_auto_detect(wild_cards_atomic_json()).expect("auto-detect atomic");
    assert_eq!(atomic_imp.source_format, ImportFormat::MtgJsonAtomic);
    assert_eq!(atomic_imp.cards.len(), 5);

    // 3. Scryfall list envelope + bare array
    let scryfall_env = r#"{
      "object": "list",
      "data": [
        {
          "name": "Opt",
          "set": "dom",
          "set_name": "Dominaria",
          "collector_number": "60",
          "mana_cost": "{U}",
          "type_line": "Instant",
          "oracle_text": "Scry 1.\nDraw a card.",
          "color_identity": ["U"]
        }
      ]
    }"#;
    let scry_imp = parse_auto_detect(scryfall_env).expect("auto-detect scryfall envelope");
    assert_eq!(scry_imp.source_format, ImportFormat::ScryfallList);
    assert_eq!(scry_imp.set_code, "DOM");
    assert_eq!(scry_imp.cards[0].name, "Opt");

    let scryfall_array = r#"[
      {
        "name": "Shock",
        "set": "m21",
        "collector_number": "159",
        "type_line": "Instant",
        "oracle_text": "Shock deals 2 damage to any target.",
        "color_identity": ["R"]
      }
    ]"#;
    let scry_arr_imp = parse_auto_detect(scryfall_array).expect("auto-detect scryfall array");
    assert_eq!(scry_arr_imp.source_format, ImportFormat::ScryfallList);
    assert_eq!(scry_arr_imp.cards[0].name, "Shock");

    // 4. Custom HSR set envelope + bare array of HsrCardSpec
    let hss = hss_set();
    let hsr_envelope = serde_json::json!({
        "set_code": "HSS",
        "set_name": "Herta Space Station",
        "cards": hss,
    });
    let hsr_env_json = serde_json::to_string(&hsr_envelope).expect("serialize hsr envelope");
    let hsr_imp = parse_auto_detect(&hsr_env_json).expect("auto-detect hsr envelope");
    assert_eq!(hsr_imp.source_format, ImportFormat::CustomHsrSet);
    assert_eq!(hsr_imp.set_code, "HSS");
    assert_eq!(hsr_imp.cards.len(), 16);

    let hsr_arr_json = serde_json::to_string(&hss_set()).expect("serialize hsr array");
    let hsr_arr_imp = parse_auto_detect(&hsr_arr_json).expect("auto-detect hsr array");
    assert_eq!(hsr_arr_imp.source_format, ImportFormat::CustomHsrSet);
    assert_eq!(hsr_arr_imp.cards.len(), 16);

    // Explicit dispatch agrees with auto-detect.
    let explicit =
        parse_set_import(ImportFormat::MtgJsonSet, classics_mtgjson_set()).expect("explicit");
    assert_eq!(explicit, set_imp);
}

#[test]
fn synthesizes_classic_staples_as_auto_complete() {
    let import = parse_auto_detect(classics_mtgjson_set()).expect("parse classics");
    let report = synthesize_set_rules(&import, None);

    assert_eq!(report.total_cards, 5);
    assert_eq!(report.auto_complete_count, 5);
    assert_eq!(report.partial_assist_count, 0);
    assert_eq!(report.manual_swarm_count, 0);
    assert!((report.auto_synthesis_pct - 100.0).abs() < f32::EPSILON);

    let bolt = report
        .cards
        .iter()
        .find(|c| c.card_name == "Lightning Bolt")
        .expect("bolt");
    assert_eq!(bolt.tier, SynthesisTier::AutoComplete);
    assert_eq!(bolt.effects, vec![EffectNode::DealDamage { amount: 3 }]);

    let counter = report
        .cards
        .iter()
        .find(|c| c.card_name == "Counterspell")
        .expect("counterspell");
    assert_eq!(counter.effects, vec![EffectNode::CounterSpell]);

    let div = report
        .cards
        .iter()
        .find(|c| c.card_name == "Divination")
        .expect("divination");
    assert_eq!(div.effects, vec![EffectNode::DrawCards { count: 2 }]);

    let ring = report
        .cards
        .iter()
        .find(|c| c.card_name == "Sol Ring")
        .expect("sol ring");
    assert_eq!(
        ring.effects,
        vec![EffectNode::AddColorlessMana { amount: 2 }]
    );

    let wrath = report
        .cards
        .iter()
        .find(|c| c.card_name == "Wrath of God")
        .expect("wrath");
    assert_eq!(
        wrath.effects,
        vec![EffectNode::DestroyAll {
            filter: TargetFilter::Creature,
        }]
    );

    // Report hash is strictly deterministic.
    let report_again = synthesize_set_rules(&import, None);
    assert_eq!(report.import_hash, report_again.import_hash);
}

#[test]
fn wild_cards_route_to_swarm_worklist_with_cr_citations() {
    let mini_cr = "\
These rules are effective as of November 6, 2026.

7. Additional Rules
727. Taking Shortcuts or Subgames: Custom live CR excerpt for subgame execution.
614. Replacement Effects: Custom live CR excerpt for replacement chains.
";
    let import = parse_auto_detect(wild_cards_atomic_json()).expect("parse wild cards");
    let report = synthesize_set_rules(&import, Some(mini_cr));

    assert_eq!(report.total_cards, 5);
    assert_eq!(report.auto_complete_count, 0);
    assert_eq!(report.manual_swarm_count, 5);

    let shahrazad = report
        .cards
        .iter()
        .find(|c| c.card_name == "Shahrazad")
        .expect("shahrazad");
    assert!(
        shahrazad.unresolved.iter().any(|u| {
            u.cr_citations
                .iter()
                .any(|c| c.rule_id == "727" && c.summary.contains("Custom live CR excerpt"))
        }),
        "expected live ef-mtg-cr excerpt for CR 727"
    );

    let doubling = report
        .cards
        .iter()
        .find(|c| c.card_name == "Doubling Season")
        .expect("doubling");
    assert!(
        doubling.unresolved.iter().any(|u| {
            u.cr_citations
                .iter()
                .any(|c| c.rule_id == "614" && c.summary.contains("Custom live CR excerpt"))
        }),
        "expected live ef-mtg-cr excerpt for CR 614"
    );

    let humility = report
        .cards
        .iter()
        .find(|c| c.card_name == "Humility")
        .expect("humility");
    assert!(
        humility
            .unresolved
            .iter()
            .any(|u| u.cr_citations.iter().any(|c| c.rule_id == "613.8")),
        "expected CR 613.8 citation for Humility"
    );

    let trinisphere = report
        .cards
        .iter()
        .find(|c| c.card_name == "Trinisphere")
        .expect("trinisphere");
    assert!(
        trinisphere
            .unresolved
            .iter()
            .any(|u| u.cr_citations.iter().any(|c| c.rule_id == "601.2f")),
        "expected CR 601.2f citation for Trinisphere"
    );

    let panglacial = report
        .cards
        .iter()
        .find(|c| c.card_name == "Panglacial Wurm")
        .expect("panglacial");
    assert!(
        panglacial
            .unresolved
            .iter()
            .any(|u| u.cr_citations.iter().any(|c| c.rule_id == "701.19")),
        "expected CR 701.19 citation for Panglacial Wurm"
    );

    let worklist = build_swarm_worklist(&report, 3);
    let worklist_again = build_swarm_worklist(&report, 3);
    assert_eq!(worklist.total_tasks, 5);
    assert_eq!(worklist.lane_count, 3);
    assert_eq!(worklist.worklist_hash, worklist_again.worklist_hash);
    assert_eq!(worklist, worklist_again);

    let total_assigned: usize = worklist.lanes.iter().map(|l| l.task_count).sum();
    assert_eq!(total_assigned, 5);
    for lane in &worklist.lanes {
        for task in &lane.tasks {
            assert_eq!(task.priority, SwarmTaskPriority::EnginePrimitive);
            assert!(task.rust_stub.contains("SWARM_TODO"));
            assert!(!task.worker_brief.is_empty());
        }
    }

    // Round-trip via serde_json.
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let report_rt: SetImportReport = serde_json::from_str(&report_json).expect("deserialize");
    assert_eq!(report_rt.import_hash, report.import_hash);

    let wl_json = serde_json::to_string(&worklist).expect("serialize worklist");
    let wl_rt: SwarmWorklist = serde_json::from_str(&wl_json).expect("deserialize worklist");
    assert_eq!(wl_rt, worklist);
}

#[test]
fn partial_assist_combines_lowered_effects_and_swarm_stub() {
    let payload = r#"{
      "object": "list",
      "data": [
        {
          "name": "Opt",
          "set": "tst",
          "collector_number": "1",
          "type_line": "Instant",
          "oracle_text": "Scry 1.\nDraw a card.",
          "color_identity": ["U"]
        }
      ]
    }"#;
    let import = parse_auto_detect(payload).expect("parse opt");
    let report = synthesize_set_rules(&import, None);
    let opt = &report.cards[0];
    assert_eq!(opt.tier, SynthesisTier::PartialAssist);
    assert_eq!(opt.effects, vec![EffectNode::DrawCards { count: 1 }]);
    assert_eq!(opt.unresolved.len(), 1);
    assert!((opt.coverage_pct - 50.0).abs() < f32::EPSILON);

    let bundle = generate_rust_set_module(&report);
    assert_eq!(bundle.auto_complete_count, 0);
    assert_eq!(bundle.stub_count, 1);
    assert!(bundle.module_code.contains("SWARM_TODO(partial_assist)"));
    assert!(
        bundle
            .module_code
            .contains("EffectNode::DrawCards { count: 1 }")
    );
}

#[test]
fn codegen_is_deterministic_and_emits_clean_rust() {
    let classics = parse_auto_detect(classics_mtgjson_set()).expect("parse classics");
    let report = synthesize_set_rules(&classics, None);
    let bundle_a = generate_rust_set_module(&report);
    let bundle_b = generate_rust_set_module(&report);

    assert_eq!(bundle_a, bundle_b);
    assert_eq!(bundle_a.auto_complete_count, 5);
    assert_eq!(bundle_a.stub_count, 0);
    assert!(
        bundle_a
            .module_code
            .contains("pub fn card_lightning_bolt_effects()")
    );
    assert!(
        bundle_a
            .module_code
            .contains("EffectNode::DealDamage { amount: 3 }")
    );
    assert!(
        bundle_a
            .module_code
            .contains("use ef_mtg_cards::{EffectNode, TargetFilter};")
    );
    assert!(
        bundle_a
            .test_code
            .contains("fn card_wrath_of_god_auto_complete()")
    );
    assert!(!bundle_a.module_code.contains("http://"));
    assert!(!bundle_a.module_code.contains("https://"));
}

#[test]
fn sha256_matches_nist_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn lfs_auditor_passes_canonical_assets_and_rejects_large_untracked_bin() {
    let dir = temp_test_dir("lfs_pass");
    fs::write(dir.join("card.png"), [0x89, b'P', b'N', b'G', 0x0d, 0x0a]).expect("png");
    fs::write(dir.join("mesh.glb"), b"glTF\x02\x00\x00\x00").expect("glb");
    fs::write(dir.join("sfx.wav"), b"RIFF\x24\x00\x00\x00WAVE").expect("wav");
    fs::write(dir.join("icon.svg"), b"<svg></svg>").expect("svg");
    fs::write(dir.join("manifest.json"), b"{}").expect("json");

    let report = audit_lfs_directory_with_prefix(
        &dir,
        "assets/generated_cards/penacony",
        canonical_gitattributes(),
        102_400,
    )
    .expect("audit pass");
    assert!(report.passed);
    assert_eq!(report.total_files, 5);
    assert_eq!(report.lfs_tracked_files, 3);
    assert_eq!(report.plain_text_files, 2);
    assert!(report.untracked_large_binaries.is_empty());

    let png_entry = report
        .entries
        .iter()
        .find(|e| e.relative_path.ends_with("card.png"))
        .expect("png entry");
    assert!(png_entry.tracked_by_lfs);
    assert!(
        png_entry
            .lfs_pointer_text
            .as_deref()
            .is_some_and(|p| p.contains("oid sha256:") && p.contains("size 6"))
    );

    // Round-trip audit report via serde_json.
    let audit_json = serde_json::to_string(&report).expect("serialize audit");
    let audit_rt: LfsAuditReport = serde_json::from_str(&audit_json).expect("deserialize audit");
    assert_eq!(audit_rt, report);

    // Now add an untracked `.bin` exceeding 100 KiB and ensure audit fails closed.
    fs::write(dir.join("rogue.bin"), vec![0x42u8; 105_000]).expect("rogue bin");
    let fail_report = audit_lfs_directory_with_prefix(
        &dir,
        "assets/generated_cards/penacony",
        canonical_gitattributes(),
        102_400,
    )
    .expect("audit fail");
    assert!(!fail_report.passed);
    assert_eq!(
        fail_report.untracked_large_binaries,
        vec!["assets/generated_cards/penacony/rogue.bin".to_owned()]
    );

    // Also verify negation rules (`-filter`) work with direct `audit_lfs_directory`.
    let custom_rules = "*.dat filter=lfs\nkeep.dat -filter text\n";
    let dir2 = temp_test_dir("lfs_negate");
    fs::write(dir2.join("big.dat"), vec![0u8; 105_000]).expect("big dat");
    fs::write(dir2.join("keep.dat"), b"plain text").expect("keep dat");
    let neg_report = audit_lfs_directory(&dir2, custom_rules, 102_400).expect("neg audit");
    assert!(neg_report.passed);
    assert_eq!(neg_report.lfs_tracked_files, 1);
    assert_eq!(neg_report.plain_text_files, 1);

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);
}
