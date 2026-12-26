//! Comprehensive unit tests for `ef-commander-synergy-graph`.

use ef_commander_synergy_graph::{
    BPS_SCALE, BracketFlagKind, CardRole, CardSynergyProfile, ComboKind, ComboLine, ManaColor,
    RoleRatioStatus, SynergyDiagnosticReport, SynergyError, analyze_commander_synergy, fnv1a_64,
    showcase_commander_synergy_graph, showcase_commander_synergy_graph_json, verify_report_digest,
};

fn base_commander() -> CardSynergyProfile {
    CardSynergyProfile::new("cmd-alpha", "Alpha Archon", 3)
        .with_color(ManaColor::Blue)
        .with_color(ManaColor::Black)
        .with_roles([CardRole::Draw])
        .with_tags(["artifacts", "draw"])
}

fn minimal_card(id: &str, name: &str) -> CardSynergyProfile {
    CardSynergyProfile::new(id, name, 2)
}

#[test]
fn rejects_empty_deck_name() {
    let err = analyze_commander_synergy("   ", &base_commander(), &[], &[])
        .expect_err("empty deck name should fail");
    assert_eq!(err, SynergyError::EmptyDeckName);
}

#[test]
fn rejects_empty_commander_id() {
    let cmd = CardSynergyProfile::new("", "Nameless", 1);
    let err = analyze_commander_synergy("Test Deck", &cmd, &[], &[])
        .expect_err("empty card id should fail");
    assert_eq!(err, SynergyError::EmptyCardId);
}

#[test]
fn rejects_empty_card_name() {
    let cmd = CardSynergyProfile::new("cmd-1", "   ", 1);
    let err = analyze_commander_synergy("Test Deck", &cmd, &[], &[])
        .expect_err("empty card name should fail");
    assert_eq!(
        err,
        SynergyError::EmptyCardName {
            card_id: "cmd-1".to_owned()
        }
    );
}

#[test]
fn rejects_duplicate_card_id_with_commander() {
    let cmd = base_commander();
    let dup = CardSynergyProfile::new("cmd-alpha", "Duplicate Alpha", 3);
    let err = analyze_commander_synergy("Test Deck", &cmd, &[dup], &[])
        .expect_err("duplicate commander id should fail");
    assert_eq!(
        err,
        SynergyError::DuplicateCardId {
            card_id: "cmd-alpha".to_owned()
        }
    );
}

#[test]
fn rejects_duplicate_combo_id() {
    let catalog = vec![
        ComboLine::new("c-1", "First", ["a", "b"], ComboKind::InfiniteMana, 3, "d1"),
        ComboLine::new("c-1", "Second", ["c", "d"], ComboKind::Lock, 4, "d2"),
    ];
    let err = analyze_commander_synergy("Test", &base_commander(), &[], &catalog)
        .expect_err("duplicate combo id should fail");
    assert_eq!(
        err,
        SynergyError::DuplicateComboId {
            combo_id: "c-1".to_owned()
        }
    );
}

#[test]
fn rejects_combo_with_invalid_piece_count() {
    let one_piece = vec![ComboLine::new(
        "c-1",
        "Solo",
        ["a"],
        ComboKind::InstantWin,
        3,
        "invalid",
    )];
    let err = analyze_commander_synergy("Test", &base_commander(), &[], &one_piece)
        .expect_err("1-piece combo should fail");
    assert_eq!(
        err,
        SynergyError::InvalidComboPieceCount {
            combo_id: "c-1".to_owned(),
            count: 1
        }
    );

    let four_pieces = vec![ComboLine::new(
        "c-4",
        "Quad",
        ["a", "b", "c", "d"],
        ComboKind::InfiniteDamage,
        2,
        "invalid",
    )];
    let err4 = analyze_commander_synergy("Test", &base_commander(), &[], &four_pieces)
        .expect_err("4-piece combo should fail");
    assert_eq!(
        err4,
        SynergyError::InvalidComboPieceCount {
            combo_id: "c-4".to_owned(),
            count: 4
        }
    );
}

#[test]
fn rejects_combo_with_duplicate_piece() {
    let catalog = vec![ComboLine::new(
        "c-dup",
        "Mirror",
        ["a", "a"],
        ComboKind::InfiniteTurns,
        3,
        "dup",
    )];
    let err = analyze_commander_synergy("Test", &base_commander(), &[], &catalog)
        .expect_err("duplicate combo piece should fail");
    assert_eq!(
        err,
        SynergyError::DuplicateComboPiece {
            combo_id: "c-dup".to_owned(),
            piece_id: "a".to_owned()
        }
    );
}

#[test]
fn rejects_combo_with_out_of_range_bracket_impact() {
    let catalog = vec![ComboLine::new(
        "c-bad",
        "Bad Impact",
        ["a", "b"],
        ComboKind::InstantWin,
        6,
        "too high",
    )];
    let err = analyze_commander_synergy("Test", &base_commander(), &[], &catalog)
        .expect_err("impact 6 should fail");
    assert_eq!(
        err,
        SynergyError::InvalidBracketImpact {
            combo_id: "c-bad".to_owned(),
            impact: 6
        }
    );
}

#[test]
fn detects_present_two_card_combo() {
    let cards = vec![
        minimal_card("piece-a", "Piece A").with_role(CardRole::ComboPiece),
        minimal_card("piece-b", "Piece B").with_role(CardRole::ComboPiece),
    ];
    let catalog = vec![ComboLine::new(
        "combo-ab",
        "AB Infinite",
        ["piece-a", "piece-b"],
        ComboKind::InfiniteMana,
        3,
        "Makes infinite mana.",
    )];

    let report =
        analyze_commander_synergy("Combo Test", &base_commander(), &cards, &catalog).unwrap();
    assert_eq!(report.present_combos.len(), 1);
    assert_eq!(report.present_combos[0].combo_id, "combo-ab");
    assert_eq!(report.present_combos[0].piece_count, 2);
    assert_eq!(report.present_combos[0].kind, ComboKind::InfiniteMana);
    assert!(report.near_miss_combos.is_empty());
    assert!(report.bracket.recommended_bracket >= 3);
    assert_eq!(report.bracket.two_card_combo_count, 1);
}

#[test]
fn detects_present_three_card_combo_including_commander() {
    let cards = vec![
        minimal_card("piece-x", "Piece X").with_role(CardRole::ComboPiece),
        minimal_card("piece-y", "Piece Y").with_role(CardRole::ComboPiece),
    ];
    let catalog = vec![ComboLine::new(
        "combo-cxy",
        "Commander Triad",
        ["cmd-alpha", "piece-x", "piece-y"],
        ComboKind::InfiniteTokens,
        2,
        "Three-card token loop with commander.",
    )];

    let report =
        analyze_commander_synergy("Triad Test", &base_commander(), &cards, &catalog).unwrap();
    assert_eq!(report.present_combos.len(), 1);
    assert_eq!(report.present_combos[0].piece_count, 3);
    assert_eq!(report.present_combos[0].present_pieces.len(), 3);
    assert_eq!(report.bracket.three_card_combo_count, 1);
    assert_eq!(report.bracket.recommended_bracket, 2);
}

#[test]
fn detects_near_miss_two_and_three_card_combos() {
    let cards = vec![
        minimal_card("p1", "Piece One"),
        minimal_card("p2", "Piece Two"),
    ];
    let catalog = vec![
        ComboLine::new(
            "near-2",
            "Near Two",
            ["p1", "missing-2"],
            ComboKind::InstantWin,
            4,
            "One card away.",
        ),
        ComboLine::new(
            "near-3",
            "Near Three",
            ["p1", "p2", "missing-3"],
            ComboKind::InfiniteDamage,
            3,
            "One card away.",
        ),
        ComboLine::new(
            "far-3",
            "Far Three",
            ["p1", "m-a", "m-b"],
            ComboKind::Lock,
            4,
            "Two cards away should not be a near miss.",
        ),
    ];

    let report =
        analyze_commander_synergy("Near Miss", &base_commander(), &cards, &catalog).unwrap();
    assert!(report.present_combos.is_empty());
    assert_eq!(report.near_miss_combos.len(), 2);
    assert_eq!(report.near_miss_combos[0].combo_id, "near-2");
    assert_eq!(report.near_miss_combos[0].missing_piece, "missing-2");
    assert_eq!(report.near_miss_combos[1].combo_id, "near-3");
    assert_eq!(report.near_miss_combos[1].missing_piece, "missing-3");
    assert!(report.near_miss_combos[0].hint.contains("missing-2"));
}

#[test]
fn computes_weighted_edges_and_caps_at_bps_scale() {
    let cmd = CardSynergyProfile::new("a", "A", 1)
        .with_tags(["t1", "t2", "t3", "t4", "t5", "t6"])
        .with_role(CardRole::GraveyardEnabler);
    let cards = vec![
        CardSynergyProfile::new("b", "B", 2)
            .with_tags(["T1", "t2", "t3", "t4", "t5", "t6"])
            .with_role(CardRole::ComboPiece),
    ];

    let report = analyze_commander_synergy("Cap Test", &cmd, &cards, &[]).unwrap();
    assert_eq!(report.edges.len(), 1);
    assert_eq!(report.edges[0].from, "a");
    assert_eq!(report.edges[0].to, "b");
    assert_eq!(report.edges[0].shared_tags.len(), 6);
    assert_eq!(report.edges[0].weight_bps, BPS_SCALE);
    assert_eq!(report.average_edge_weight_bps, BPS_SCALE);
    assert_eq!(report.synergy_density_bps, BPS_SCALE);
}

#[test]
fn complementary_roles_create_edge_even_without_shared_tags() {
    let cmd = CardSynergyProfile::new("gy", "Graveyard Card", 2)
        .with_role(CardRole::GraveyardEnabler)
        .with_tag("mill");
    let cards = vec![
        CardSynergyProfile::new("payoff", "Payoff Card", 3)
            .with_role(CardRole::WinCon)
            .with_tag("reanimate"),
    ];

    let report = analyze_commander_synergy("Comp Test", &cmd, &cards, &[]).unwrap();
    assert_eq!(report.edges.len(), 1);
    assert!(report.edges[0].shared_tags.is_empty());
    assert_eq!(report.edges[0].weight_bps, 1_000);
}

#[test]
fn token_gen_pair_creates_complementary_edge() {
    let cmd = CardSynergyProfile::new("tok-a", "Token A", 2).with_role(CardRole::TokenGen);
    let cards = vec![CardSynergyProfile::new("tok-b", "Token B", 3).with_role(CardRole::TokenGen)];

    let report = analyze_commander_synergy("Token Pair", &cmd, &cards, &[]).unwrap();
    assert_eq!(report.edges.len(), 1);
    assert_eq!(report.edges[0].weight_bps, 1_000);
}

#[test]
fn dead_card_detector_flags_isolated_non_staple_only() {
    let cards = vec![
        minimal_card("orphan", "Orphan Vanilla").with_tag("obscure"),
        minimal_card("staple-ramp", "Sol Ring Equivalent").with_role(CardRole::Ramp),
        minimal_card("connected", "Connected Engine").with_tag("artifacts"),
    ];

    let report = analyze_commander_synergy("Dead Cards", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.dead_cards.len(), 1);
    assert_eq!(report.dead_cards[0].card_id, "orphan");
}

#[test]
fn commander_is_never_flagged_as_dead_card() {
    let cmd = CardSynergyProfile::new("lonely-cmd", "Lonely Commander", 4);
    let cards = vec![minimal_card("staple", "Staple").with_role(CardRole::Land)];
    let report = analyze_commander_synergy("Lonely", &cmd, &cards, &[]).unwrap();
    assert!(report.dead_cards.is_empty());
}

#[test]
fn bracket_one_for_minimal_casual_deck() {
    let cards = vec![
        minimal_card("land-1", "Plains").with_role(CardRole::Land),
        minimal_card("vanilla-1", "Bear").with_tag("beasts"),
    ];
    let report = analyze_commander_synergy("Exhibition", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 1);
    assert!(report.bracket.flags.is_empty());
    assert!(report.bracket.reason.contains("Bracket 1"));
}

#[test]
fn bracket_two_for_focused_staple_deck_without_flags() {
    let mut cards = Vec::new();
    for i in 0..10 {
        cards.push(minimal_card(&format!("land-{i}"), "Land").with_role(CardRole::Land));
    }
    for i in 0..6 {
        cards.push(minimal_card(&format!("ramp-{i}"), "Ramp").with_role(CardRole::Ramp));
    }
    for i in 0..6 {
        cards.push(minimal_card(&format!("draw-{i}"), "Draw").with_role(CardRole::Draw));
    }
    let report = analyze_commander_synergy("Core", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 2);
    assert!(report.bracket.flags.is_empty());
    assert!(report.bracket.reason.contains("Bracket 2"));
}

#[test]
fn bracket_three_for_single_game_changer() {
    let cards = vec![minimal_card("gc-1", "Game Changer").with_game_changer()];
    let report = analyze_commander_synergy("GC3", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 3);
    assert_eq!(report.bracket.game_changer_count, 1);
    assert!(
        report
            .bracket
            .flags
            .iter()
            .any(|f| f.kind == BracketFlagKind::GameChangers && f.min_bracket == 3)
    );
}

#[test]
fn bracket_four_for_mass_land_denial() {
    let cards = vec![minimal_card("mld-1", "Armageddon Variant").with_mass_land_denial()];
    let report = analyze_commander_synergy("MLD", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 4);
    assert_eq!(report.bracket.mass_land_denial_count, 1);
    assert!(
        report
            .bracket
            .flags
            .iter()
            .any(|f| f.kind == BracketFlagKind::MassLandDenial && f.min_bracket == 4)
    );
}

#[test]
fn bracket_four_for_chaining_extra_turns() {
    let cards = vec![
        minimal_card("et-1", "Turn One").with_extra_turn(),
        minimal_card("et-2", "Turn Two").with_extra_turn(),
        minimal_card("et-3", "Turn Three").with_extra_turn(),
    ];
    let report = analyze_commander_synergy("Turns", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 4);
    assert_eq!(report.bracket.extra_turn_count, 3);
    assert!(
        report
            .bracket
            .flags
            .iter()
            .any(|f| f.kind == BracketFlagKind::ExtraTurns && f.min_bracket == 4)
    );
}

#[test]
fn bracket_five_for_cedh_profile() {
    let cards = vec![
        minimal_card("gc-1", "GC 1")
            .with_game_changer()
            .with_fast_mana(),
        minimal_card("gc-2", "GC 2")
            .with_game_changer()
            .with_fast_mana(),
        minimal_card("gc-3", "GC 3")
            .with_game_changer()
            .with_role(CardRole::Tutor),
        minimal_card("gc-4", "GC 4")
            .with_game_changer()
            .with_role(CardRole::Tutor),
        minimal_card("t-3", "Tutor 3").with_role(CardRole::Tutor),
        minimal_card("t-4", "Tutor 4").with_role(CardRole::Tutor),
        minimal_card("c-1", "Combo 1").with_role(CardRole::ComboPiece),
        minimal_card("c-2", "Combo 2").with_role(CardRole::ComboPiece),
        minimal_card("c-3", "Combo 3").with_role(CardRole::ComboPiece),
        minimal_card("c-4", "Combo 4").with_role(CardRole::ComboPiece),
    ];
    let catalog = vec![
        ComboLine::new(
            "k-1",
            "Line 1",
            ["c-1", "c-2"],
            ComboKind::InstantWin,
            4,
            "Win",
        ),
        ComboLine::new(
            "k-2",
            "Line 2",
            ["c-3", "c-4"],
            ComboKind::InfiniteMana,
            4,
            "Mana",
        ),
    ];

    let report = analyze_commander_synergy("cEDH", &base_commander(), &cards, &catalog).unwrap();
    assert_eq!(report.bracket.recommended_bracket, 5);
    assert_eq!(report.bracket.game_changer_count, 4);
    assert_eq!(report.bracket.fast_mana_count, 2);
    assert_eq!(report.bracket.tutor_count, 4);
    assert_eq!(report.bracket.two_card_combo_count, 2);
}

#[test]
fn role_ratio_checks_detect_healthy_deficient_and_excess() {
    let mut cards = Vec::new();
    // Total cards = 100 (1 commander + 99 cards)
    for i in 0..36 {
        cards.push(minimal_card(&format!("land-{i}"), "Land").with_role(CardRole::Land));
    }
    for i in 0..10 {
        cards.push(minimal_card(&format!("ramp-{i}"), "Ramp").with_role(CardRole::Ramp));
    }
    for i in 0..3 {
        cards.push(minimal_card(&format!("draw-{i}"), "Draw").with_role(CardRole::Draw));
    }
    for i in 0..18 {
        cards.push(minimal_card(&format!("rem-{i}"), "Removal").with_role(CardRole::Removal));
    }
    for i in 0..3 {
        cards.push(minimal_card(&format!("wipe-{i}"), "Wipe").with_role(CardRole::BoardWipe));
    }
    for i in 0..29 {
        cards.push(minimal_card(&format!("flex-{i}"), "Flex"));
    }

    let report = analyze_commander_synergy("Ratios", &base_commander(), &cards, &[]).unwrap();
    assert_eq!(report.card_count, 100);

    let find = |role: CardRole| report.role_checks.iter().find(|c| c.role == role).unwrap();
    assert_eq!(find(CardRole::Land).status, RoleRatioStatus::Healthy);
    assert_eq!(find(CardRole::Land).actual_bps, 3_600);
    assert_eq!(find(CardRole::Ramp).status, RoleRatioStatus::Healthy);
    assert_eq!(find(CardRole::Ramp).actual_bps, 1_000);
    // Commander also has Draw, so 1 + 3 = 4 -> 400 bps (deficient)
    assert_eq!(find(CardRole::Draw).status, RoleRatioStatus::Deficient);
    assert_eq!(find(CardRole::Draw).actual_bps, 400);
    assert_eq!(find(CardRole::Removal).status, RoleRatioStatus::Excess);
    assert_eq!(find(CardRole::Removal).actual_bps, 1_800);
    assert_eq!(find(CardRole::BoardWipe).status, RoleRatioStatus::Healthy);
    assert_eq!(find(CardRole::BoardWipe).actual_bps, 300);
}

#[test]
fn report_is_deterministic_across_input_card_order() {
    let cards_a = vec![
        minimal_card("z", "Z").with_tags(["artifacts"]),
        minimal_card("m", "M").with_tags(["artifacts", "draw"]),
        minimal_card("a", "A").with_tags(["draw"]),
    ];
    let cards_b = vec![cards_a[2].clone(), cards_a[0].clone(), cards_a[1].clone()];

    let r1 = analyze_commander_synergy("Det", &base_commander(), &cards_a, &[]).unwrap();
    let r2 = analyze_commander_synergy("Det", &base_commander(), &cards_b, &[]).unwrap();
    assert_eq!(r1, r2);
    assert_eq!(r1.digest_fnv1a64, r2.digest_fnv1a64);
    assert!(verify_report_digest(&r1).unwrap());
}

#[test]
fn fnv1a_64_matches_known_test_vector() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn digest_verification_catches_tampering() {
    let mut report = showcase_commander_synergy_graph().unwrap();
    assert!(verify_report_digest(&report).unwrap());
    report.card_count = report.card_count.saturating_add(1);
    assert!(!verify_report_digest(&report).unwrap());
}

#[test]
fn json_round_trip_is_lossless() {
    let original = showcase_commander_synergy_graph().unwrap();
    let json = showcase_commander_synergy_graph_json().unwrap();
    let decoded: SynergyDiagnosticReport = serde_json::from_str(&json).unwrap();
    assert_eq!(original, decoded);
    assert!(verify_report_digest(&decoded).unwrap());
}

#[test]
fn showcase_exercises_combos_near_miss_dead_card_and_bracket() {
    let report = showcase_commander_synergy_graph().unwrap();
    assert_eq!(report.present_combos.len(), 1);
    assert_eq!(report.near_miss_combos.len(), 1);
    assert_eq!(report.dead_cards.len(), 1);
    assert_eq!(report.dead_cards[0].card_id, "wanderer-charm");
    assert!(!report.edges.is_empty());
    assert!(report.bracket.recommended_bracket >= 3);
    assert!(verify_report_digest(&report).unwrap());
}
