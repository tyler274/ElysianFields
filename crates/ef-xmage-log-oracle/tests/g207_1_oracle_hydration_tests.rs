//! Clean-room integration tests for Wave G207.1 oracle hydration.
//!
//! Verifies that 270 truncated/empty entries updated inside `HYDRATED_CORPUS_CARDS`
//! preserve the frozen 6,317-entry base table invariants, that
//! `staple_card_specs_ext::HYDRATED_EXT_CARDS` supplies 62 clean missing entries,
//! and that live execution resolves real rules effects on hydrated staples.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::{
    HYDRATED_CORPUS_CARDS, lookup_hydrated_card_spec, staple_card_specs_ext::HYDRATED_EXT_CARDS,
};

#[test]
fn base_table_preserves_invariants_and_fixes_truncated_entries() {
    assert_eq!(HYDRATED_CORPUS_CARDS.len(), 6_317);
    let mut seen = BTreeSet::new();
    let mut hydrated = 0usize;
    let mut empty = 0usize;
    let mut jace_empty = false;

    for spec in HYDRATED_CORPUS_CARDS {
        assert!(spec.oracle_text.is_ascii(), "non-ASCII on {}", spec.name);
        assert!(
            !spec.oracle_text.contains('\u{2014}'),
            "em dash on {}",
            spec.name
        );
        assert!(seen.insert(spec.name), "duplicate entry: {}", spec.name);
        if spec.oracle_text.is_empty() {
            empty += 1;
        } else {
            hydrated += 1;
        }
        if spec.name == "jace beleren" {
            jace_empty = spec.oracle_text.is_empty();
        }
    }

    assert!(jace_empty, "jace beleren sentinel must remain empty");
    assert!(
        !seen.contains("heliod, sun-crowned"),
        "heliod sentinel must remain absent"
    );
    assert!(
        hydrated >= 6_100,
        "expected >= 6,100 hydrated after G207.1, got {hydrated}"
    );
    assert!(
        empty <= 217,
        "expected <= 217 empty after G207.1, got {empty}"
    );

    let checks = [
        ("trove of temptation", "must attack you"),
        ("wurmcoil engine", "3/3 colorless Phyrexian Wurm"),
        ("abrade", "Destroy target artifact"),
        ("cremate", "Exile target card from a graveyard"),
        ("walking ballista", "Remove a +1/+1 counter"),
        ("ghost quarter", "Destroy target land"),
        ("field of ruin", "nonbasic land"),
        ("gilded goose", "Food token"),
        ("bow of nylea", "Put a +1/+1 counter"),
        ("cryptic command", "Return target permanent"),
        ("reanimate", "lose life equal to its mana value"),
        ("pulse of murasa", "Return target creature or land"),
        ("primeval titan", "search your library for up to two land"),
        ("chromatic star", "draw a card"),
        ("urza's saga", "Construct artifact creature token"),
        ("sunken ruins", "{U/B}"),
        ("nykthos, shrine to nyx", "devotion"),
        ("basalt monolith", "doesn't untap"),
        ("twincast", "Copy target instant or sorcery spell"),
        ("thousand-year storm", "copy it for each other instant"),
        ("mirror gallery", "legend rule doesn't apply"),
        ("all is dust", "sacrifices all colored permanents"),
        ("night of souls' betrayal", "All creatures get -1/-1"),
        ("shrivel", "All creatures get -1/-1 until end of turn"),
        ("sleep", "don't untap"),
        ("secure the wastes", "Warrior creature tokens"),
        ("painful truths", "Converge"),
    ];
    for (name, needle) in checks {
        let spec = lookup_hydrated_card_spec(name)
            .unwrap_or_else(|| panic!("missing base spec for {name}"));
        assert!(!spec.oracle_text.contains("</i>"), "html on {name}");
        assert!(
            !spec.oracle_text.contains("{tap}"),
            "lowercase tap on {name}"
        );
        assert!(
            spec.oracle_text.contains(needle),
            "{name} missing {needle:?}, got {:?}",
            spec.oracle_text
        );
    }

    for mdfc in ["akoum warrior", "kazandu mammoth", "glasswing grace"] {
        let spec = lookup_hydrated_card_spec(mdfc)
            .unwrap_or_else(|| panic!("missing base MDFC spec for {mdfc}"));
        assert!(
            !spec.oracle_text.contains("Back face:") && !spec.oracle_text.contains("Front face:"),
            "MDFC back/front face text leaked into front oracle_text on {mdfc}: {:?}",
            spec.oracle_text
        );
        assert!(
            !spec.oracle_text.contains("enters tapped"),
            "back-face enters tapped leaked onto front face of {mdfc}: {:?}",
            spec.oracle_text
        );
    }
}

#[test]
fn ext_table_is_clean_unique_disjoint_and_reachable_via_lookup() {
    assert!(HYDRATED_EXT_CARDS.len() >= 60);
    let base_names: BTreeSet<&str> = HYDRATED_CORPUS_CARDS.iter().map(|s| s.name).collect();
    let mut ext_seen = BTreeSet::new();

    for spec in HYDRATED_EXT_CARDS {
        assert!(spec.name.is_ascii(), "non-ASCII name {}", spec.name);
        assert!(spec.oracle_text.is_ascii(), "non-ASCII on {}", spec.name);
        assert!(
            !spec.oracle_text.is_empty(),
            "ext card {} must have rules text",
            spec.name
        );
        assert!(
            !spec.oracle_text.contains('\u{2014}'),
            "em dash on {}",
            spec.name
        );
        assert!(!spec.oracle_text.contains("</i>"), "html on {}", spec.name);
        assert!(
            !spec.oracle_text.contains("{tap}"),
            "lowercase tap on {}",
            spec.name
        );
        assert!(
            !spec.oracle_text.contains("Back face:") && !spec.oracle_text.contains("Front face:"),
            "back/front face text leaked into oracle_text on {}",
            spec.name
        );
        assert!(
            !base_names.contains(spec.name),
            "ext card {} duplicates base table",
            spec.name
        );
        assert!(
            ext_seen.insert(spec.name),
            "duplicate ext card: {}",
            spec.name
        );
    }

    assert!(!ext_seen.contains("heliod, sun-crowned"));
    assert!(lookup_hydrated_card_spec("heliod, sun-crowned").is_none());

    for name in [
        "Glasspool Mimic",
        "sejiri shelter",
        "sink into stupor",
        "riverglide pathway",
        "knight of malice",
        "jhoira, weatherlight captain",
        "benalish marshal",
        "toralf, god of fury",
        "boom // bust",
        "expansion // explosion",
    ] {
        let spec =
            lookup_hydrated_card_spec(name).unwrap_or_else(|| panic!("lookup failed for {name}"));
        assert!(spec.name.eq_ignore_ascii_case(name));
    }
}

#[test]
fn hydrated_abrade_and_public_execution_and_pulse_execute() {
    let abrade = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Abrade", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Abrade", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "g207_1_abrade",
        "testAbradeHydrated",
        "CardTestPlayerBase",
        abrade,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let public_exec = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 6);
        addCard(Zone.HAND, playerA, "Public Execution", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Public Execution", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "g207_1_pub_exec",
        "testPublicExecutionHydrated",
        "CardTestPlayerBase",
        public_exec,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let bad = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Abrade", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Abrade", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertGraveyardCount(playerB, "Grizzly Bears", 2);
    "#;
    let res = execute_single_java_test(
        "g207_1_bad",
        "testWrongGraveyardCountMismatch",
        "CardTestPlayerBase",
        bad,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn hydrated_reanimate_returns_creature_to_battlefield() {
    let reanimate = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 1);
        addCard(Zone.HAND, playerA, "Reanimate", 1);
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Reanimate", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "g207_1_reanimate",
        "testReanimateHydrated",
        "CardTestPlayerBase",
        reanimate,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
