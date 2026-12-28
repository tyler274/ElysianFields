//! Integration tests for `ef-card-search-filter`.

use ef_card_search_filter::{
    CardLayout, ColorSet, QueryAst, QuerySyntaxErrorKind, Rarity, SearchCard, SearchSnapshot,
    SortOrder, fnv1a_64, parse_query, sample_catalog, search_cards, showcase_card_search_filter,
    showcase_card_search_filter_json,
};

fn names(query: &str) -> Vec<String> {
    let catalog = sample_catalog();
    search_cards(&catalog, query, SortOrder::Name)
        .unwrap_or_else(|err| panic!("query `{query}` failed unexpectedly: {err}"))
        .matches
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[test]
fn empty_and_whitespace_queries_match_all() {
    let catalog = sample_catalog();
    for query in ["", "   ", "\t\n"] {
        let ast = parse_query(query).expect("empty query should parse");
        assert_eq!(ast, QueryAst::MatchAll);
        let res = search_cards(&catalog, query, SortOrder::Name).expect("search should succeed");
        assert_eq!(res.matches.len(), catalog.len());
    }
}

#[test]
fn color_predicate_default_superset_and_exact_and_subset() {
    // Default `c:` is superset (includes).
    assert_eq!(
        names("c:u"),
        vec![
            "Counterspell",
            "Nicol Bolas, the Ravager",
            "Teferi, Hero of Dominaria"
        ]
    );
    assert_eq!(names("color:wu"), vec!["Teferi, Hero of Dominaria"]);
    // Exact `c=`.
    assert_eq!(names("c=u"), vec!["Counterspell"]);
    assert_eq!(
        names("c=r"),
        vec![
            "Alesha, Who Smiles at Death",
            "Fable of the Mirror-Breaker",
            "Lightning Bolt"
        ]
    );
    // Subset `c<=`.
    assert_eq!(
        names("c<=u"),
        vec![
            "Command Tower",
            "Counterspell",
            "Sol Ring",
            "Ugin, the Spirit Dragon"
        ]
    );
    // Strict subset `c<`.
    assert_eq!(
        names("c<wu"),
        vec![
            "Command Tower",
            "Counterspell",
            "Sol Ring",
            "Ugin, the Spirit Dragon",
            "Wrath of God"
        ]
    );
    assert_eq!(
        names("c<u"),
        vec!["Command Tower", "Sol Ring", "Ugin, the Spirit Dragon"]
    );
    // Strict superset `c>`.
    assert_eq!(names("c>r"), vec!["Nicol Bolas, the Ravager"]);
    // Not equal `c!=`.
    assert!(!names("c!=r").contains(&"Lightning Bolt".to_owned()));
}

#[test]
fn color_colorless_and_multicolor_and_named_guilds() {
    assert_eq!(
        names("c:colorless"),
        vec!["Command Tower", "Sol Ring", "Ugin, the Spirit Dragon"]
    );
    assert_eq!(names("c:c"), names("c:colorless"));
    assert_eq!(
        names("c:m"),
        vec!["Nicol Bolas, the Ravager", "Teferi, Hero of Dominaria"]
    );
    assert_eq!(names("c:multicolor"), names("c:m"));
    assert_eq!(names("c:azorius"), vec!["Teferi, Hero of Dominaria"]);
    assert_eq!(names("c:grixis"), vec!["Nicol Bolas, the Ravager"]);
    assert_eq!(names("c>=blue"), names("c:u"));
}

#[test]
fn color_identity_subset_default_and_exact() {
    // Alesha is mono-R card with WBR color identity.
    assert!(names("c=r").contains(&"Alesha, Who Smiles at Death".to_owned()));
    assert!(!names("id:r").contains(&"Alesha, Who Smiles at Death".to_owned()));
    assert!(names("id:wbr").contains(&"Alesha, Who Smiles at Death".to_owned()));
    assert!(names("ci:mardu").contains(&"Alesha, Who Smiles at Death".to_owned()));
    assert_eq!(names("id=wbr"), vec!["Alesha, Who Smiles at Death"]);
    assert_eq!(names("id>=wb"), vec!["Alesha, Who Smiles at Death"]);
    assert!(names("id:c").contains(&"Sol Ring".to_owned()));
    assert!(names("id:m").contains(&"Alesha, Who Smiles at Death".to_owned()));
}

#[test]
fn type_and_oracle_predicates_case_insensitive() {
    assert_eq!(names("t:instant"), vec!["Counterspell", "Lightning Bolt"]);
    assert_eq!(names("TYPE:ELDER"), vec!["Nicol Bolas, the Ravager"]);
    assert_eq!(
        names("o:damage"),
        vec!["Lightning Bolt", "Ugin, the Spirit Dragon"]
    );
    assert_eq!(
        names("oracle:\"draw a card\""),
        vec!["Teferi, Hero of Dominaria"]
    );
    assert_eq!(
        names("t:\"legendary creature\""),
        vec!["Alesha, Who Smiles at Death", "Nicol Bolas, the Ravager"]
    );
}

#[test]
fn mana_value_all_comparison_operators() {
    assert_eq!(names("mv:0"), vec!["Command Tower"]);
    assert_eq!(names("cmc=0"), vec!["Command Tower"]);
    assert_eq!(names("mv!=0").len(), 11);
    assert_eq!(
        names("mv<2"),
        vec![
            "Command Tower",
            "Lightning Bolt",
            "Llanowar Elves",
            "Sol Ring"
        ]
    );
    assert_eq!(names("mv<=2").len(), 6);
    assert_eq!(
        names("mv>4"),
        vec!["Teferi, Hero of Dominaria", "Ugin, the Spirit Dragon"]
    );
    assert_eq!(
        names("cmc>=5"),
        vec!["Teferi, Hero of Dominaria", "Ugin, the Spirit Dragon"]
    );
}

#[test]
fn power_and_toughness_numeric_and_non_numeric_stats() {
    // Tarmogoyf has `*` / `1+*` and must not match numeric comparisons.
    assert_eq!(names("pow=1"), vec!["Llanowar Elves"]);
    assert_eq!(
        names("pow>=3"),
        vec!["Alesha, Who Smiles at Death", "Nicol Bolas, the Ravager"]
    );
    assert_eq!(
        names("pow<4"),
        vec!["Alesha, Who Smiles at Death", "Llanowar Elves"]
    );
    assert_eq!(
        names("pow!=3"),
        vec!["Llanowar Elves", "Nicol Bolas, the Ravager"]
    );
    assert_eq!(names("tou=4"), vec!["Nicol Bolas, the Ravager"]);
    assert_eq!(
        names("tou<=2"),
        vec!["Alesha, Who Smiles at Death", "Llanowar Elves"]
    );
    assert_eq!(names("tou>2"), vec!["Nicol Bolas, the Ravager"]);
    assert!(!names("pow>=0").contains(&"Tarmogoyf".to_owned()));
}

#[test]
fn negative_power_comparison_works() {
    let cards = vec![
        SearchCard::new(
            "n1",
            "Char-Rumbler",
            "{2}{R}{R}",
            4,
            ColorSet::RED,
            "Creature — Elemental",
        )
        .with_printing("FUT", Rarity::Uncommon)
        .with_pt("-1", "3"),
        SearchCard::new(
            "n2",
            "Grizzly Bears",
            "{1}{G}",
            2,
            ColorSet::GREEN,
            "Creature — Bear",
        )
        .with_printing("10E", Rarity::Common)
        .with_pt("2", "2"),
    ];
    let res = search_cards(&cards, "pow<0", SortOrder::Name).expect("negative comparison parses");
    assert_eq!(res.matched_ids, vec!["n1"]);
    let exact = search_cards(&cards, "pow=-1", SortOrder::Name).expect("negative eq parses");
    assert_eq!(exact.matched_ids, vec!["n1"]);
}

#[test]
fn set_and_rarity_predicates_and_ordering() {
    assert_eq!(names("set:cmd"), vec!["Command Tower", "Sol Ring"]);
    assert_eq!(
        names("set:DOM"),
        vec!["Llanowar Elves", "Teferi, Hero of Dominaria"]
    );
    assert_eq!(
        names("r:c"),
        vec!["Command Tower", "Lightning Bolt", "Llanowar Elves"]
    );
    assert_eq!(names("rarity:uncommon"), vec!["Counterspell", "Sol Ring"]);
    assert_eq!(names("r>=r").len(), 7);
    assert_eq!(names("r>rare").len(), 4);
    assert_eq!(
        names("r<uncommon"),
        vec!["Command Tower", "Lightning Bolt", "Llanowar Elves"]
    );
    assert_eq!(names("r<=u").len(), 5);
    assert_eq!(names("r!=m").len(), 8);
}

#[test]
fn is_flags_all_eleven_supported() {
    assert_eq!(
        names("is:commander"),
        vec![
            "Alesha, Who Smiles at Death",
            "Nicol Bolas, the Ravager",
            "Ugin, the Spirit Dragon"
        ]
    );
    assert_eq!(
        names("is:legendary"),
        vec![
            "Alesha, Who Smiles at Death",
            "Nicol Bolas, the Ravager",
            "Teferi, Hero of Dominaria",
            "Ugin, the Spirit Dragon"
        ]
    );
    assert_eq!(
        names("is:dfc"),
        vec!["Fable of the Mirror-Breaker", "Nicol Bolas, the Ravager"]
    );
    assert_eq!(names("is:land"), vec!["Command Tower"]);
    assert_eq!(names("is:instant"), vec!["Counterspell", "Lightning Bolt"]);
    assert_eq!(names("is:sorcery"), vec!["Wrath of God"]);
    assert_eq!(
        names("is:creature"),
        vec![
            "Alesha, Who Smiles at Death",
            "Llanowar Elves",
            "Nicol Bolas, the Ravager",
            "Tarmogoyf"
        ]
    );
    assert_eq!(names("is:artifact"), vec!["Sol Ring"]);
    assert_eq!(names("is:enchantment"), vec!["Fable of the Mirror-Breaker"]);
    assert_eq!(
        names("is:planeswalker"),
        vec!["Teferi, Hero of Dominaria", "Ugin, the Spirit Dragon"]
    );
    assert_eq!(names("is:saga"), vec!["Fable of the Mirror-Breaker"]);
}

#[test]
fn is_commander_recognizes_oracle_text_and_modal_dfc() {
    let cards = vec![
        SearchCard::new(
            "p1",
            "Freyalise, Llanowar's Fury",
            "{3}{G}{G}",
            5,
            ColorSet::GREEN,
            "Legendary Planeswalker — Freyalise",
        )
        .with_printing("C14", Rarity::Mythic)
        .with_oracle("Freyalise, Llanowar's Fury can be your commander."),
        SearchCard::new(
            "p2",
            "Valki, God of Lies",
            "{1}{B}",
            2,
            ColorSet::BLACK,
            "Legendary Creature — God",
        )
        .with_printing("KHM", Rarity::Mythic)
        .with_layout(CardLayout::ModalDfc),
    ];
    let cmd = search_cards(&cards, "is:commander", SortOrder::Name).expect("ok");
    assert_eq!(cmd.matched_ids, vec!["p1", "p2"]);
    let dfc = search_cards(&cards, "is:dfc", SortOrder::Name).expect("ok");
    assert_eq!(dfc.matched_ids, vec!["p2"]);
}

#[test]
fn bare_and_quoted_phrases_match_name_type_and_oracle() {
    assert_eq!(names("bolt"), vec!["Lightning Bolt"]);
    assert_eq!(names("elf"), vec!["Llanowar Elves"]);
    assert_eq!(
        names("\"any target\""),
        vec!["Lightning Bolt", "Ugin, the Spirit Dragon"]
    );
    assert_eq!(
        names("dragon"),
        vec!["Nicol Bolas, the Ravager", "Ugin, the Spirit Dragon"]
    );
}

#[test]
fn quoted_literal_and_or_keywords_and_escapes() {
    let cards = vec![
        SearchCard::new("e1", "War and Peace", "{3}", 3, ColorSet::EMPTY, "Artifact")
            .with_printing("NPH", Rarity::Mythic)
            .with_oracle("Say \"hello\\world\" or bust."),
        SearchCard::new("e2", "Quiet Stone", "{1}", 1, ColorSet::EMPTY, "Artifact")
            .with_printing("TST", Rarity::Common),
    ];
    assert_eq!(
        search_cards(&cards, "\"and\"", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["e1"]
    );
    assert_eq!(
        search_cards(&cards, "\"or\"", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["e1"]
    );
    assert_eq!(
        search_cards(&cards, "o:\"\\\"hello\\\\world\\\"\"", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["e1"]
    );
}

#[test]
fn negation_single_double_and_grouped() {
    assert_eq!(names("-t:land").len(), 11);
    assert_eq!(names("--is:land"), vec!["Command Tower"]);
    assert_eq!(
        names("-(c:u OR c:g OR c:w OR c:b) -is:land -is:artifact -is:planeswalker"),
        vec![
            "Alesha, Who Smiles at Death",
            "Fable of the Mirror-Breaker",
            "Lightning Bolt"
        ]
    );
    assert!(!names("-\"3 damage\"").contains(&"Lightning Bolt".to_owned()));
}

#[test]
fn implicit_and_explicit_and_or_precedence() {
    // `a OR b c` must parse as `a OR (b AND c)`.
    assert_eq!(
        names("is:land OR is:instant mv=1"),
        vec!["Command Tower", "Lightning Bolt"]
    );
    assert_eq!(
        names("is:land or (is:instant and mv=1)"),
        names("is:land OR is:instant mv=1")
    );
    assert_eq!(
        names("(is:land OR is:instant) mv=1"),
        vec!["Lightning Bolt"]
    );
}

#[test]
fn deeply_nested_parentheses() {
    assert_eq!(
        names("(((is:creature OR is:saga) AND (c:r OR c:g)) AND -(mv>=3 AND -is:dfc))"),
        vec![
            "Fable of the Mirror-Breaker",
            "Llanowar Elves",
            "Nicol Bolas, the Ravager",
            "Tarmogoyf"
        ]
    );
}

#[test]
fn sort_name_and_mana_value_asc_and_desc() {
    let catalog = sample_catalog();
    let asc = search_cards(&catalog, "mv<=2", SortOrder::ManaValueAsc).expect("ok");
    let asc_names: Vec<&str> = asc.matches.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        asc_names,
        vec![
            "Command Tower",
            "Lightning Bolt",
            "Llanowar Elves",
            "Sol Ring",
            "Counterspell",
            "Tarmogoyf"
        ]
    );
    let desc = search_cards(&catalog, "mv<=2", SortOrder::ManaValueDesc).expect("ok");
    let desc_names: Vec<&str> = desc.matches.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        desc_names,
        vec![
            "Counterspell",
            "Tarmogoyf",
            "Lightning Bolt",
            "Llanowar Elves",
            "Sol Ring",
            "Command Tower"
        ]
    );
}

#[test]
fn sort_color_rarity_and_set_with_deterministic_tiebreak() {
    let catalog = sample_catalog();
    let by_color = search_cards(&catalog, "mv<=2", SortOrder::Color).expect("ok");
    assert_eq!(by_color.matches[0].name, "Command Tower");
    assert_eq!(by_color.matches[1].name, "Sol Ring");
    assert_eq!(by_color.matches[5].name, "Tarmogoyf");

    let by_rarity = search_cards(&catalog, "set:dom OR set:frf", SortOrder::Rarity).expect("ok");
    let rarity_seq: Vec<Rarity> = by_rarity.matches.iter().map(|c| c.rarity).collect();
    assert_eq!(
        rarity_seq,
        vec![Rarity::Common, Rarity::Rare, Rarity::Mythic, Rarity::Mythic]
    );
    assert_eq!(by_rarity.matches[2].name, "Teferi, Hero of Dominaria");
    assert_eq!(by_rarity.matches[3].name, "Ugin, the Spirit Dragon");

    let by_set = search_cards(&catalog, "set:cmd OR set:m11", SortOrder::Set).expect("ok");
    let set_names: Vec<&str> = by_set.matches.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        set_names,
        vec![
            "Command Tower",
            "Sol Ring",
            "Lightning Bolt",
            "Wrath of God"
        ]
    );
}

#[test]
fn facet_histograms_computed_accurately() {
    let catalog = sample_catalog();
    let res = search_cards(&catalog, "", SortOrder::Name).expect("ok");
    let f = &res.facets;
    assert_eq!(f.total_matches, 12);

    // Colors: W(2), U(3), B(1), R(4), G(2), colorless(3), multicolor(2)
    assert_eq!(f.by_color.white, 2);
    assert_eq!(f.by_color.blue, 3);
    assert_eq!(f.by_color.black, 1);
    assert_eq!(f.by_color.red, 4);
    assert_eq!(f.by_color.green, 2);
    assert_eq!(f.by_color.colorless, 3);
    assert_eq!(f.by_color.multicolor, 2);

    // Types
    assert_eq!(f.by_type.land, 1);
    assert_eq!(f.by_type.creature, 4);
    assert_eq!(f.by_type.artifact, 1);
    assert_eq!(f.by_type.enchantment, 1);
    assert_eq!(f.by_type.instant, 2);
    assert_eq!(f.by_type.sorcery, 1);
    assert_eq!(f.by_type.planeswalker, 2);
    assert_eq!(f.by_type.saga, 1);

    // MV buckets: 0(1), 1(3), 2(2), 3(2), 4(2), 5(1), 6(0), 7+(1)
    assert_eq!(f.by_mana_value, [1, 3, 2, 2, 2, 1, 0, 1]);

    // Rarity: common(3), uncommon(2), rare(3), mythic(4)
    assert_eq!(f.by_rarity.common, 3);
    assert_eq!(f.by_rarity.uncommon, 2);
    assert_eq!(f.by_rarity.rare, 3);
    assert_eq!(f.by_rarity.mythic, 4);
}

#[test]
fn error_unterminated_quote() {
    let err = parse_query("o:\"unclosed").expect_err("must fail");
    assert_eq!(err.kind, QuerySyntaxErrorKind::UnterminatedQuote);
}

#[test]
fn error_invalid_escape_in_quote() {
    let err = parse_query("\"bad\\x\"").expect_err("must fail");
    assert_eq!(err.kind, QuerySyntaxErrorKind::InvalidEscape { ch: 'x' });
}

#[test]
fn error_unclosed_and_unexpected_parens() {
    assert_eq!(
        parse_query("(is:land").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnclosedOpenParen
    );
    assert_eq!(
        parse_query("is:land)").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnexpectedCloseParen
    );
    assert_eq!(
        parse_query("()").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnexpectedCloseParen
    );
    assert_eq!(
        parse_query("(").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnclosedOpenParen
    );
}

#[test]
fn error_dangling_boolean_and_negation_operators() {
    assert_eq!(
        parse_query("is:land OR").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "OR".to_owned()
        }
    );
    assert_eq!(
        parse_query("AND is:land").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "AND".to_owned()
        }
    );
    assert_eq!(
        parse_query("is:land AND").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "AND".to_owned()
        }
    );
    assert_eq!(
        parse_query("-").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "-".to_owned()
        }
    );
    assert_eq!(
        parse_query("(- OR is:land)").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "-".to_owned()
        }
    );
}

#[test]
fn error_invalid_predicate_values_and_operators() {
    assert_eq!(
        parse_query("t:").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingPredicateValue {
            predicate: "t".to_owned()
        }
    );
    assert_eq!(
        parse_query("foo:bar").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnknownPredicate {
            predicate: "foo".to_owned()
        }
    );
    assert_eq!(
        parse_query("c:z").expect_err("must fail").kind,
        QuerySyntaxErrorKind::InvalidColorValue {
            value: "z".to_owned()
        }
    );
    assert_eq!(
        parse_query("c>=m").expect_err("must fail").kind,
        QuerySyntaxErrorKind::InvalidOperator {
            predicate: "c".to_owned(),
            operator: ">=".to_owned()
        }
    );
    assert_eq!(
        parse_query("mv:abc").expect_err("must fail").kind,
        QuerySyntaxErrorKind::InvalidIntegerValue {
            predicate: "mv".to_owned(),
            value: "abc".to_owned()
        }
    );
    assert_eq!(
        parse_query("r:legendary").expect_err("must fail").kind,
        QuerySyntaxErrorKind::InvalidRarityValue {
            value: "legendary".to_owned()
        }
    );
    assert_eq!(
        parse_query("is:bogus").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnknownIsFlag {
            value: "bogus".to_owned()
        }
    );
    assert_eq!(
        parse_query("t>=creature").expect_err("must fail").kind,
        QuerySyntaxErrorKind::InvalidOperator {
            predicate: "t".to_owned(),
            operator: ">=".to_owned()
        }
    );
}

#[test]
fn utf8_multibyte_queries_and_errors_never_panic() {
    let weird_inputs = [
        "🔥",
        "日本語:テスト",
        "\"café résumé",
        "(🐉 OR 🦄",
        "c:赤",
        "o:\"éàü\\\"\"",
        "-🔥 (a OR",
        "mv:٣",
        "====:::",
        "(((())))",
        "\"\\",
        "\\\"",
        "a!b",
        "set:日本",
        "is:✨",
    ];
    for q in weird_inputs {
        let _ = parse_query(q);
    }

    let cards = vec![
        SearchCard::new(
            "u1",
            "Éminence of 炎",
            "{R}",
            1,
            ColorSet::RED,
            "Creature — Spirit",
        )
        .with_printing("TST", Rarity::Rare)
        .with_oracle("Deals 🔥 damage."),
    ];
    assert_eq!(
        search_cards(&cards, "éminence", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["u1"]
    );
    assert_eq!(
        search_cards(&cards, "炎", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["u1"]
    );
    assert_eq!(
        search_cards(&cards, "o:🔥", SortOrder::Name)
            .expect("ok")
            .matched_ids,
        vec!["u1"]
    );
}

#[test]
fn json_snapshot_round_trip_and_digest_integrity() {
    let catalog = sample_catalog();
    let result = search_cards(&catalog, "(c:r OR c:u) mv<=3", SortOrder::ManaValueAsc).expect("ok");
    let snapshot = result.to_snapshot();
    let json = snapshot.to_json().expect("serialize");
    let restored = SearchSnapshot::from_json(&json).expect("deserialize");
    assert_eq!(snapshot, restored);
    assert_eq!(snapshot.digest.len(), 16);

    // Tampering must be detected.
    let tampered = json.replace("Lightning Bolt", "Shock");
    assert!(SearchSnapshot::from_json(&tampered).is_err());
}

#[test]
fn fnv1a_64_matches_known_reference_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn showcase_card_search_filter_is_deterministic() {
    let a = showcase_card_search_filter();
    let b = showcase_card_search_filter();
    assert_eq!(a, b);
    assert_eq!(a.catalog_size, 12);
    assert_eq!(
        a.matched_names,
        vec![
            "Alesha, Who Smiles at Death",
            "Fable of the Mirror-Breaker",
            "Nicol Bolas, the Ravager"
        ]
    );
    assert_eq!(a.digest.len(), 16);
    let json = showcase_card_search_filter_json();
    assert!(json.contains(&a.digest));
}

#[test]
fn ast_and_colorset_json_round_trip() {
    let ast = parse_query("(c:wu OR id<=bg) mv>=2 -is:land o:\"draw a card\"").expect("ok");
    let json = serde_json::to_string(&ast).expect("serialize ast");
    let restored: QueryAst = serde_json::from_str(&json).expect("deserialize ast");
    assert_eq!(ast, restored);

    let set = ColorSet::from_letters("grw").expect("valid letters");
    let set_json = serde_json::to_string(&set).expect("serialize colorset");
    assert_eq!(set_json, "\"WRG\"");
    let set_back: ColorSet = serde_json::from_str(&set_json).expect("deserialize colorset");
    assert_eq!(set, set_back);
    let empty_back: ColorSet = serde_json::from_str("\"C\"").expect("deserialize C");
    assert_eq!(empty_back, ColorSet::EMPTY);
}

#[test]
fn safe_snippet_clamps_mid_utf8_boundaries() {
    let text = "🔥炎café";
    // Byte 1 is strictly inside the 4-byte emoji; byte 5 is inside the 3-byte kanji.
    let snippet =
        ef_card_search_filter::safe_snippet(text, ef_card_search_filter::QuerySpan::new(1, 5));
    assert_eq!(snippet, "🔥炎");
    assert!(
        ef_card_search_filter::safe_snippet("", ef_card_search_filter::QuerySpan::new(0, 10))
            .is_empty()
    );
}

#[test]
fn type_line_separator_variants_parse_subtypes() {
    let en_dash = SearchCard::new("t1", "A", "{1}", 1, ColorSet::EMPTY, "Enchantment – Saga")
        .with_printing("TST", Rarity::Uncommon);
    let spaced_hyphen = SearchCard::new(
        "t2",
        "B",
        "{1}",
        1,
        ColorSet::EMPTY,
        "Legendary Creature - Elf",
    )
    .with_printing("TST", Rarity::Rare);
    let double_hyphen = SearchCard::new(
        "t3",
        "C",
        "{1}",
        1,
        ColorSet::EMPTY,
        "Artifact Creature -- Construct",
    )
    .with_printing("TST", Rarity::Common);
    assert!(en_dash.is_saga());
    assert!(spaced_hyphen.is_commander());
    assert!(double_hyphen.has_subtype("construct"));
}

#[test]
fn filtered_search_reports_total_scanned_and_subset_facets() {
    let catalog = sample_catalog();
    let res = search_cards(&catalog, "is:instant OR is:sorcery", SortOrder::Name).expect("ok");
    assert_eq!(res.total_scanned, 12);
    assert_eq!(res.facets.total_matches, 3);
    assert_eq!(res.facets.by_type.instant, 2);
    assert_eq!(res.facets.by_type.sorcery, 1);
    assert_eq!(res.facets.by_mana_value, [0, 1, 1, 0, 1, 0, 0, 0]);
    assert_eq!(res.facets.by_rarity.common, 1);
    assert_eq!(res.facets.by_rarity.uncommon, 1);
    assert_eq!(res.facets.by_rarity.rare, 1);
    assert_eq!(res.facets.by_rarity.mythic, 0);
}

#[test]
fn chained_or_and_mixed_case_keywords() {
    assert_eq!(
        names("set:m11 Or set:neo oR set:m19"),
        vec![
            "Fable of the Mirror-Breaker",
            "Lightning Bolt",
            "Nicol Bolas, the Ravager",
            "Wrath of God"
        ]
    );
    assert_eq!(names("is:artifact aNd mv=1"), vec!["Sol Ring"]);
}

#[test]
fn error_leading_operator_and_stray_colon() {
    assert_eq!(
        parse_query(":foo").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnexpectedToken {
            token: ":".to_owned()
        }
    );
    assert_eq!(
        parse_query("OR is:land").expect_err("must fail").kind,
        QuerySyntaxErrorKind::MissingOperand {
            operator: "OR".to_owned()
        }
    );
    assert_eq!(
        parse_query("a b)").expect_err("must fail").kind,
        QuerySyntaxErrorKind::UnexpectedCloseParen
    );
}

#[test]
fn color_operator_colorless_edge_cases() {
    // `c>c` matches all colored cards (strict superset of empty).
    assert_eq!(names("c>c").len(), 9);
    // `c>=c` matches every card.
    assert_eq!(names("c>=c").len(), 12);
    // `c<c` matches nothing.
    assert!(names("c<c").is_empty());
    // `c<=c` matches colorless only.
    assert_eq!(names("c<=c").len(), 3);
    // `c!=m` matches non-multicolor cards (10 out of 12).
    assert_eq!(names("c!=m").len(), 10);
}

#[test]
fn showcase_catalog_and_snapshot_are_ascii_safe_and_deterministic() {
    let catalog = sample_catalog();
    assert_eq!(catalog.len(), 12);
    for card in &catalog {
        assert!(card.name.is_ascii(), "non-ASCII card name: {:?}", card.name);
        assert!(
            card.type_line.is_ascii(),
            "non-ASCII type_line: {:?}",
            card.type_line
        );
        assert!(
            card.oracle_text.is_ascii(),
            "non-ASCII oracle_text: {:?}",
            card.oracle_text
        );
        assert!(
            card.mana_cost.is_ascii(),
            "non-ASCII mana_cost: {:?}",
            card.mana_cost
        );
    }

    let first = showcase_card_search_filter();
    let second = showcase_card_search_filter();
    assert_eq!(first, second);

    let first_json = showcase_card_search_filter_json();
    let second_json = showcase_card_search_filter_json();
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "showcase JSON contains non-ASCII chars"
    );

    let res = search_cards(&catalog, &first.sample_query, SortOrder::ManaValueAsc)
        .expect("showcase query runs cleanly");
    let snap = res.to_snapshot();
    let snap_json = snap.to_json().expect("serialize snapshot");
    assert!(
        snap_json.is_ascii(),
        "snapshot JSON contains non-ASCII chars"
    );
    let restored = SearchSnapshot::from_json(&snap_json).expect("snapshot round-trips");
    assert_eq!(restored, snap);
    assert_eq!(restored.digest, first.digest);
}
