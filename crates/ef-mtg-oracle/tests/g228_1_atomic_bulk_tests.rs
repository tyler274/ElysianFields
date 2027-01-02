//! Wave G228.1 integration tests for streaming bulk MTGJSON v5 `AtomicCards` ingestion:
//! multi-face layouts (`split`, `fuse`, `aftermath`, `modal_dfc`, `transform`, `adventure`,
//! `saga`, `class`, `prototype`), real v5 fields (`leadershipSkills`, `manaValue`, `side`,
//! `supertypes`, `types`, `subtypes`, `colors`), bounded exotic-layout skipping, byte-cap
//! enforcement, and optional offline full-file dry run via `EF_ATOMIC_CARDS_PATH`.

#![forbid(unsafe_code)]

use std::io::Cursor;

use ef_mtg_oracle::{
    CardLayout, MAX_ATOMIC_CARDS_JSON_BYTES, MAX_ATOMIC_SKIP_SAMPLES, OracleError,
    ingest_atomic_cards_json_with_limit, ingest_atomic_cards_reader,
    ingest_atomic_cards_reader_with_limit,
};
use ef_mtg_rules::CommanderLegality;

#[test]
fn streaming_ingests_multiface_and_modern_layouts_with_v5_fields() {
    let payload = r#"{
        "meta": { "date": "2027-01-01", "version": "5.3.0+20270101" },
        "ignoredTopField": { "nested": [1, 2, 3] },
        "data": {
            "Alive // Well": [
                {
                    "name": "Alive // Well",
                    "faceName": "Alive",
                    "layout": "split",
                    "manaCost": "{3}{G}",
                    "manaValue": 5.0,
                    "type": "Sorcery",
                    "supertypes": [],
                    "types": ["Sorcery"],
                    "subtypes": [],
                    "text": "Create a 3/3 green Centaur creature token.\nFuse",
                    "colors": ["G"],
                    "colorIdentity": ["G", "W"],
                    "keywords": ["Fuse"],
                    "side": "a"
                },
                {
                    "name": "Alive // Well",
                    "faceName": "Well",
                    "layout": "split",
                    "manaCost": "{W}",
                    "manaValue": 5.0,
                    "type": "Sorcery",
                    "types": ["Sorcery"],
                    "text": "You gain 2 life for each creature you control.",
                    "colors": ["W"],
                    "colorIdentity": ["G", "W"],
                    "keywords": ["Fuse"],
                    "side": "b"
                }
            ],
            "Cut // Ribbons": [
                {
                    "name": "Cut // Ribbons",
                    "faceName": "Cut",
                    "layout": "aftermath",
                    "manaCost": "{1}{R}",
                    "manaValue": 2.0,
                    "type": "Sorcery",
                    "text": "Cut deals 4 damage to target creature.",
                    "colorIdentity": ["B", "R"],
                    "side": "a"
                },
                {
                    "name": "Cut // Ribbons",
                    "faceName": "Ribbons",
                    "layout": "aftermath",
                    "manaCost": "{X}{B}{B}",
                    "manaValue": 2.0,
                    "type": "Sorcery",
                    "text": "Aftermath\nEach opponent loses X life.",
                    "colorIdentity": ["B", "R"],
                    "side": "b"
                }
            ],
            "Agadeem's Awakening // Agadeem, the Undercrypt": [
                {
                    "name": "Agadeem's Awakening // Agadeem, the Undercrypt",
                    "faceName": "Agadeem's Awakening",
                    "layout": "modal_dfc",
                    "manaCost": "{X}{B}{B}{B}",
                    "manaValue": 3.0,
                    "type": "Sorcery",
                    "text": "Return from your graveyard to the battlefield any number of creature cards.",
                    "colorIdentity": ["B"],
                    "side": "a"
                },
                {
                    "name": "Agadeem's Awakening // Agadeem, the Undercrypt",
                    "faceName": "Agadeem, the Undercrypt",
                    "layout": "modal_dfc",
                    "type": "Land",
                    "text": "As Agadeem, the Undercrypt enters, you may pay 3 life.",
                    "colorIdentity": ["B"],
                    "side": "b"
                }
            ],
            "Delver of Secrets // Insectile Aberration": [
                {
                    "name": "Delver of Secrets // Insectile Aberration",
                    "faceName": "Delver of Secrets",
                    "layout": "transform",
                    "manaCost": "{U}",
                    "manaValue": 1.0,
                    "type": "Creature - Human Wizard",
                    "power": "1",
                    "toughness": "1",
                    "colorIdentity": ["U"],
                    "side": "a"
                },
                {
                    "name": "Delver of Secrets // Insectile Aberration",
                    "faceName": "Insectile Aberration",
                    "layout": "transform",
                    "type": "Creature - Human Insect",
                    "power": "3",
                    "toughness": "2",
                    "keywords": ["Flying"],
                    "colorIdentity": ["U"],
                    "side": "b"
                }
            ],
            "Bonecrusher Giant // Stomp": [
                {
                    "name": "Bonecrusher Giant // Stomp",
                    "faceName": "Bonecrusher Giant",
                    "layout": "adventure",
                    "manaCost": "{2}{R}",
                    "type": "Creature - Giant",
                    "power": "4",
                    "toughness": "3",
                    "colorIdentity": ["R"],
                    "side": "a"
                },
                {
                    "name": "Bonecrusher Giant // Stomp",
                    "faceName": "Stomp",
                    "layout": "adventure",
                    "manaCost": "{1}{R}",
                    "type": "Instant - Adventure",
                    "text": "Damage can't be prevented this turn. Stomp deals 2 damage to any target.",
                    "colorIdentity": ["R"],
                    "side": "b"
                }
            ],
            "The Eldest Reborn": [
                {
                    "name": "The Eldest Reborn",
                    "layout": "saga",
                    "manaCost": "{4}{B}",
                    "type": "Enchantment - Saga",
                    "text": "I - Each opponent sacrifices a creature or planeswalker.",
                    "colorIdentity": ["B"]
                }
            ],
            "Wizard Class": [
                {
                    "name": "Wizard Class",
                    "layout": "class",
                    "manaCost": "{U}",
                    "type": "Enchantment - Class",
                    "text": "You have no maximum hand size.",
                    "colorIdentity": ["U"]
                }
            ],
            "Arcane Proxy": [
                {
                    "name": "Arcane Proxy",
                    "layout": "prototype",
                    "manaCost": "{7}",
                    "type": "Artifact Creature - Wizard",
                    "power": "4",
                    "toughness": "3",
                    "colorIdentity": ["U"],
                    "keywords": ["Prototype"]
                }
            ],
            "Shorikai, Genesis Engine": [
                {
                    "name": "Shorikai, Genesis Engine",
                    "layout": "normal",
                    "manaCost": "{2}{W}{U}",
                    "type": "Legendary Artifact - Vehicle",
                    "supertypes": ["Legendary"],
                    "types": ["Artifact"],
                    "subtypes": ["Vehicle"],
                    "text": "Shorikai, Genesis Engine can be your commander.",
                    "colorIdentity": ["W", "U"],
                    "power": "8",
                    "toughness": "8",
                    "leadershipSkills": {
                        "brawl": true,
                        "commander": true,
                        "oathbreaker": false,
                        "pauper_commander": false,
                        "predh": false
                    }
                }
            ]
        }
    }"#;

    let report = ingest_atomic_cards_reader(Cursor::new(payload.as_bytes())).expect("stream ok");
    assert_eq!(report.total_seen, 9);
    assert_eq!(report.ingested_count, 9);
    assert_eq!(report.skipped_count, 0);
    assert!(report.skipped_layouts.is_empty());
    assert!(report.meta.is_some());
    assert!(report.bytes_read > 0);

    let find = |nm: &str| report.cards.iter().find(|c| c.card.name == nm).expect(nm);
    assert_eq!(find("Alive // Well").card.layout, CardLayout::Fuse);
    assert_eq!(find("Cut // Ribbons").card.layout, CardLayout::Split);
    assert_eq!(
        find("Agadeem's Awakening // Agadeem, the Undercrypt")
            .card
            .layout,
        CardLayout::ModalDfc
    );
    assert_eq!(
        find("Delver of Secrets // Insectile Aberration")
            .card
            .layout,
        CardLayout::TransformDfc
    );
    assert_eq!(
        find("Bonecrusher Giant // Stomp").card.layout,
        CardLayout::Adventure
    );
    assert_eq!(find("The Eldest Reborn").card.layout, CardLayout::Saga);
    assert_eq!(find("Wizard Class").card.layout, CardLayout::Class);
    assert_eq!(find("Arcane Proxy").card.layout, CardLayout::Prototype);
    assert_eq!(
        find("Shorikai, Genesis Engine").card.is_commander_eligible,
        CommanderLegality::Single
    );
}

#[test]
fn streaming_skips_exotic_and_malformed_entries_with_bounded_samples() {
    let mut entries = vec![
        r#""Sol Ring": [{"name":"Sol Ring","layout":"normal","manaCost":"{1}","type":"Artifact","colorIdentity":[]}]"#.to_owned(),
        r#""Bat-": [{"name":"Bat-","layout":"augment","type":"Creature - Bat","colorIdentity":["B"]}]"#.to_owned(),
        r#""Adorable Kitten": [{"name":"Adorable Kitten","layout":"host","type":"Host Creature - Cat","colorIdentity":["W"]}]"#.to_owned(),
        r#""Prep Card": [{"name":"Prep Card","layout":"prepare","type":"Creature","colorIdentity":["R"]}]"#.to_owned(),
        r#""Rev Card": [{"name":"Rev Card","layout":"reversible_card","type":"Instant","colorIdentity":["U"]}]"#.to_owned(),
        r#""Bad Color": [{"name":"Bad Color","layout":"normal","type":"Artifact","colorIdentity":["Z"]}]"#.to_owned(),
        r#""No Faces": []"#.to_owned(),
    ];
    for i in 0..(MAX_ATOMIC_SKIP_SAMPLES + 10) {
        entries.push(format!(
            r#""Exotic {i}": [{{"name":"Exotic {i}","layout":"hex_octa","type":"Artifact"}}]"#
        ));
    }
    let payload = format!(r#"{{"data":{{{}}}}}"#, entries.join(","));

    let report = ingest_atomic_cards_reader(Cursor::new(payload.as_bytes())).expect("stream ok");
    assert_eq!(report.ingested_count, 1);
    assert_eq!(report.skipped_count, 6 + MAX_ATOMIC_SKIP_SAMPLES + 10);
    assert_eq!(report.sample_skips.len(), MAX_ATOMIC_SKIP_SAMPLES);
    assert_eq!(report.skipped_layouts.get("augment").copied(), Some(1));
    assert_eq!(report.skipped_layouts.get("host").copied(), Some(1));
    assert_eq!(report.skipped_layouts.get("prepare").copied(), Some(1));
    assert_eq!(
        report.skipped_layouts.get("reversible_card").copied(),
        Some(1)
    );
    assert_eq!(
        report.skipped_layouts.get("hex_octa").copied(),
        Some(MAX_ATOMIC_SKIP_SAMPLES + 10)
    );
}

#[test]
fn payload_limits_fail_closed_for_both_json_and_reader() {
    assert_eq!(MAX_ATOMIC_CARDS_JSON_BYTES, 256 * 1024 * 1024);
    let sample = r#"{"data":{"Sol Ring":[{"name":"Sol Ring","type":"Artifact"}]}}"#;
    assert!(matches!(
        ingest_atomic_cards_json_with_limit(sample, 16),
        Err(OracleError::PayloadTooLarge { max: 16, .. })
    ));
    assert!(matches!(
        ingest_atomic_cards_reader_with_limit(Cursor::new(sample.as_bytes()), 16),
        Err(OracleError::PayloadTooLarge { max: 16, .. })
    ));
    assert!(ingest_atomic_cards_json_with_limit(sample, sample.len()).is_ok());
    assert!(
        ingest_atomic_cards_reader_with_limit(Cursor::new(sample.as_bytes()), sample.len()).is_ok()
    );
}

#[test]
#[ignore]
fn live_dry_run_ingest_real_atomic_cards_file() {
    let path = std::env::var_os("EF_ATOMIC_CARDS_PATH")
        .expect("set EF_ATOMIC_CARDS_PATH to run live dry-run ingestion");
    let file = std::fs::File::open(&path).expect("open AtomicCards.json");
    let start = std::time::Instant::now();
    let report = ingest_atomic_cards_reader(file).expect("live AtomicCards stream ingest");
    let elapsed = start.elapsed();
    println!(
        "LIVE_ATOMIC_INGEST: total_seen={} ingested={} skipped={} bytes={} elapsed_ms={} skipped_layouts={:?}",
        report.total_seen,
        report.ingested_count,
        report.skipped_count,
        report.bytes_read,
        elapsed.as_millis(),
        report.skipped_layouts
    );
    assert!(report.total_seen >= 30_000);
    assert_eq!(
        report.ingested_count + report.skipped_count,
        report.total_seen
    );
}
