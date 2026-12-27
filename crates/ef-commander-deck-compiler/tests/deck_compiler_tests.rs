//! Integration tests for `ef-commander-deck-compiler`.

use ef_commander_deck_compiler::{
    CardCatalogResolver, CardEffectTag, CompilerDeckInput, CompilerError, CompilerOptions,
    DeckCardInput, PartnerCompatibility, ResolutionTier, UnknownCardPolicy, compile_commander_deck,
    levenshtein_distance, load_payload_into_session, mana_source_colors, normalize_lookup_name,
    parse_basic_lines, parse_mana_cost_str, showcase_deck_compiler, showcase_deck_compiler_json,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_format_ruleset_engine::{CardIssue, FormatId, LobbyRulesetOverride};
use ef_mtg_rules::{
    CardKind, Color, ColorIdentity, KeywordAbility, ManaSymbol, PlayerId, validate_commander_deck,
};

fn build_atraxa_100_input() -> CompilerDeckInput {
    let text = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Rhystic Study
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Cyclonic Rift
1 Cultivate
1 Kodama's Reach
1 Beast Within
1 Lightning Greaves
1 Swiftfoot Boots
1 Demonic Tutor
1 Vampiric Tutor
1 Wrath of God
1 Smothering Tithe
1 Mystic Remora
1 Sylvan Library
1 Nature's Lore
1 Three Visits
1 Farseek
1 Rampant Growth
1 Assassin's Trophy
1 Anguished Unmaking
1 Dovin's Veto
1 Swan Song
1 Fierce Guardianship
1 Brainstorm
1 Ponder
1 Esper Sentinel
1 Birds of Paradise
1 Llanowar Elves
1 Eternal Witness
1 Baleful Strix
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Godless Shrine
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
1 Windswept Heath
1 Marsh Flats
1 Verdant Catacombs
1 Misty Rainforest
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
14 Plains
12 Island
11 Swamp
11 Forest
";
    parse_basic_lines("Atraxa Midrange", text).expect("valid atraxa decklist")
}

#[test]
fn default_catalog_contains_at_least_120_popular_commander_staples() {
    let resolver = CardCatalogResolver::default_offline();
    assert!(
        resolver.staple_count() >= 120,
        "expected >= 120 staples, got {}",
        resolver.staple_count()
    );
    assert!(resolver.len() >= resolver.staple_count());

    let required = [
        "Sol Ring",
        "Arcane Signet",
        "Command Tower",
        "Rhystic Study",
        "Swords to Plowshares",
        "Path to Exile",
        "Counterspell",
        "Cyclonic Rift",
        "Cultivate",
        "Kodama's Reach",
        "Beast Within",
        "Chaos Warp",
        "Lightning Greaves",
        "Swiftfoot Boots",
        "Demonic Tutor",
        "Vampiric Tutor",
        "Wrath of God",
        "Blasphemous Act",
        "Mana Crypt",
        "Dockside Extortionist",
        "Jeweled Lotus",
        "Nadu, Winged Wisdom",
        "Golos, Tireless Pilgrim",
        "Atraxa, Praetors' Voice",
        "The Ur-Dragon",
        "Yuriko, the Tiger's Shadow",
        "Kenrith, the Returned King",
        "Krenko, Mob Boss",
        "Edgar Markov",
        "Tymna the Weaver",
        "Thrasios, Triton Hero",
    ];
    for name in required {
        assert!(
            resolver.resolve(name).is_some(),
            "missing required staple `{name}`"
        );
    }
}

#[test]
fn exact_and_case_insensitive_tier1_resolution() {
    let resolver = CardCatalogResolver::default_offline();
    let exact = resolver.resolve("Sol Ring").expect("resolve Sol Ring");
    assert_eq!(exact.tier, ResolutionTier::Exact);
    assert_eq!(exact.record.catalog_entry.name, "Sol Ring");

    let lower = resolver.resolve("  rhystic study ").expect("resolve lower");
    assert_eq!(lower.tier, ResolutionTier::Exact);
    assert_eq!(lower.record.catalog_entry.name, "Rhystic Study");
}

#[test]
fn accent_and_unicode_quote_normalization_resolution() {
    let resolver = CardCatalogResolver::default_offline();
    assert_eq!(
        normalize_lookup_name("  Lim-Dûl’s   Vault "),
        "lim-dul's vault"
    );

    let jotun = resolver
        .resolve("Jotun Grunt")
        .expect("accent-folded Jotun Grunt");
    assert_eq!(jotun.record.catalog_entry.name, "Jötun Grunt");
    assert_eq!(jotun.tier, ResolutionTier::Normalized);

    let lorien = resolver
        .resolve("Lorien Revealed")
        .expect("accent-folded Lorien Revealed");
    assert_eq!(lorien.record.catalog_entry.name, "Lórien Revealed");

    let seance = resolver.resolve("Seance").expect("accent-folded Seance");
    assert_eq!(seance.record.catalog_entry.name, "Séance");

    let vault = resolver
        .resolve("Lim-Dul’s Vault")
        .expect("accent + curly quote");
    assert_eq!(vault.record.catalog_entry.name, "Lim-Dûl's Vault");
}

#[test]
fn dfc_full_front_back_and_single_slash_resolution() {
    let resolver = CardCatalogResolver::default_offline();
    let full = resolver
        .resolve("Esika, God of the Tree // The Prismatic Bridge")
        .expect("full DFC");
    assert_eq!(full.tier, ResolutionTier::Exact);

    let front = resolver
        .resolve("Esika, God of the Tree")
        .expect("front face DFC");
    assert_eq!(front.tier, ResolutionTier::Normalized);
    assert_eq!(
        front.record.catalog_entry.name,
        "Esika, God of the Tree // The Prismatic Bridge"
    );

    let back = resolver
        .resolve("The Prismatic Bridge")
        .expect("back face DFC");
    assert_eq!(
        back.record.catalog_entry.name,
        "Esika, God of the Tree // The Prismatic Bridge"
    );

    let single_slash = resolver
        .resolve("Agadeem's Awakening / Agadeem, the Undercrypt")
        .expect("single slash DFC");
    assert_eq!(
        single_slash.record.catalog_entry.name,
        "Agadeem's Awakening // Agadeem, the Undercrypt"
    );
}

#[test]
fn split_card_double_and_single_slash_resolution() {
    let resolver = CardCatalogResolver::default_offline();
    let fire_ice = resolver.resolve("Fire / Ice").expect("single slash split");
    assert_eq!(fire_ice.record.catalog_entry.name, "Fire // Ice");
    assert_eq!(fire_ice.tier, ResolutionTier::Normalized);

    let wear_tear = resolver.resolve("Wear // Tear").expect("exact split");
    assert_eq!(wear_tear.tier, ResolutionTier::Exact);

    let dusk = resolver.resolve("Dusk").expect("split half lookup");
    assert_eq!(dusk.record.catalog_entry.name, "Dusk // Dawn");
}

#[test]
fn snow_basics_triomes_shocklands_and_fetchlands_resolve() {
    let resolver = CardCatalogResolver::default_offline();
    for name in [
        "Snow-Covered Plains",
        "Snow-Covered Island",
        "Snow-Covered Swamp",
        "Snow-Covered Mountain",
        "Snow-Covered Forest",
        "Hallowed Fountain",
        "Watery Grave",
        "Blood Crypt",
        "Stomping Ground",
        "Temple Garden",
        "Godless Shrine",
        "Steam Vents",
        "Overgrown Tomb",
        "Sacred Foundry",
        "Breeding Pool",
        "Flooded Strand",
        "Polluted Delta",
        "Bloodstained Mire",
        "Wooded Foothills",
        "Windswept Heath",
        "Marsh Flats",
        "Scalding Tarn",
        "Verdant Catacombs",
        "Arid Mesa",
        "Misty Rainforest",
        "Spara's Headquarters",
        "Raffine's Tower",
        "Xander's Lounge",
        "Ziatora's Proving Ground",
        "Jetmir's Garden",
        "Indatha Triome",
        "Ketria Triome",
        "Raugrin Triome",
        "Savai Triome",
        "Zagoth Triome",
    ] {
        assert!(resolver.resolve(name).is_some(), "missing land `{name}`");
    }
    let snow_forest = resolver
        .resolve("Snow-Covered Forest")
        .expect("snow forest");
    assert!(snow_forest.record.catalog_entry.is_basic_land());
}

#[test]
fn hsr_planetary_cards_remain_resolvable_from_extended_catalog() {
    let resolver = CardCatalogResolver::default_offline();
    assert!(
        resolver
            .resolve("Stelle, Trailblazer of Destruction")
            .is_some()
    );
    // Also retains iconic Power Nine entries from ef-format-ruleset-engine.
    assert!(resolver.resolve("Black Lotus").is_some());
    assert!(resolver.resolve("Ancestral Recall").is_some());
}

#[test]
fn parse_mana_cost_str_handles_generic_colored_hybrid_phyrexian_and_x() {
    let (cost, mv, pips) = parse_mana_cost_str("{X}{2}{W}{U/B}{G/P}");
    assert_eq!(mv, 5);
    assert_eq!(cost.symbols[0], ManaSymbol::VariableX);
    assert_eq!(cost.symbols[1], ManaSymbol::Generic(2));
    assert_eq!(cost.symbols[2], ManaSymbol::Colored(Color::White));
    assert_eq!(
        cost.symbols[3],
        ManaSymbol::Hybrid(Color::Blue, Color::Black)
    );
    assert_eq!(cost.symbols[4], ManaSymbol::Phyrexian(Color::Green));
    assert_eq!(pips.get(&Color::White).copied(), Some(1));
    assert_eq!(pips.get(&Color::Blue).copied(), Some(1));
    assert_eq!(pips.get(&Color::Black).copied(), Some(1));
    assert_eq!(pips.get(&Color::Green).copied(), Some(1));
}

#[test]
fn fuzzy_levenshtein_did_you_mean_ranks_close_typos() {
    let resolver = CardCatalogResolver::default_offline();
    assert_eq!(levenshtein_distance("kitten", "sitting"), 3);

    let hits = resolver.did_you_mean("Rhystik Stdy", 3);
    assert!(
        hits.iter().any(|h| h == "Rhystic Study"),
        "expected Rhystic Study in {hits:?}"
    );

    let cmd_hits = resolver.did_you_mean("Comand Towr", 3);
    assert_eq!(cmd_hits.first().map(String::as_str), Some("Command Tower"));

    let sol_hits = resolver.did_you_mean("Sol Rng", 3);
    assert_eq!(sol_hits.first().map(String::as_str), Some("Sol Ring"));
}

#[test]
fn strict_mode_rejects_unknown_cards_with_actionable_suggestions() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = build_atraxa_100_input();
    input.mainboard[0] = DeckCardInput::new(1, "Sol Rng");

    let err = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect_err("strict mode must reject typo");
    match err {
        CompilerError::UnknownCards {
            unknown_cards,
            diagnostics,
        } => {
            assert_eq!(unknown_cards, vec!["Sol Rng"]);
            assert!(diagnostics[0].did_you_mean.iter().any(|s| s == "Sol Ring"));
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn synthesize_unknown_cards_policy_builds_playable_placeholders() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = build_atraxa_100_input();
    input.commanders = vec![DeckCardInput::new(1, "Homebrew Aeon, Test Sovereign")];
    input.mainboard[0] = DeckCardInput::new(1, "Clockwork Biscuit Maker");
    input.format = Some(FormatId::Sandbox);

    let opts = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::SynthesizeUnknownCards,
        ..CompilerOptions::default()
    };
    let compiled = compile_commander_deck(&input, &resolver, &opts)
        .expect("synthesize policy should compile homebrew cards");
    assert_eq!(compiled.synthesized_cards.len(), 2);
    assert!(
        compiled.commanders[0]
            .effect_tags
            .contains(&CardEffectTag::Synthesized)
    );
    assert_eq!(compiled.commanders[0].power_toughness, Some((3, 3)));
    assert_eq!(compiled.mainboard[0].power_toughness, Some((2, 2)));
}

#[test]
fn compile_legal_100_card_solo_commander_deck_and_analytics() {
    let resolver = CardCatalogResolver::default_offline();
    let input = build_atraxa_100_input();
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("legal 100-card Atraxa deck must compile");

    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 100);
    assert_eq!(compiled.commanders.len(), 1);
    assert_eq!(compiled.mainboard.len(), 99);
    assert_eq!(
        compiled.partner_compatibility,
        PartnerCompatibility::SingleCommander
    );
    assert_eq!(compiled.analytics.land_count, 65);
    assert_eq!(compiled.analytics.nonland_count, 35);
    assert!(compiled.analytics.average_mana_value > 1.0);
    assert!(compiled.analytics.color_pip_breakdown.contains_key("U"));
    assert!(
        compiled
            .analytics
            .effect_tag_breakdown
            .contains_key("Removal")
    );
    assert!(compiled.analytics.effect_tag_breakdown.contains_key("Ramp"));

    let colors = mana_source_colors(&compiled);
    for c in ["W", "U", "B", "G"] {
        assert!(
            colors.get(c).copied().unwrap_or(0) > 0,
            "missing {c} source"
        );
    }
}

#[test]
fn compile_legal_partner_pair_100_card_deck() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Tymna Thrasios Partner");
    input.commanders = vec![
        DeckCardInput::new(1, "Tymna the Weaver"),
        DeckCardInput::new(1, "Thrasios, Triton Hero"),
    ];
    input.mainboard = vec![
        DeckCardInput::new(1, "Sol Ring"),
        DeckCardInput::new(1, "Arcane Signet"),
        DeckCardInput::new(1, "Command Tower"),
        DeckCardInput::new(1, "Rhystic Study"),
        DeckCardInput::new(1, "Swords to Plowshares"),
        DeckCardInput::new(1, "Counterspell"),
        DeckCardInput::new(1, "Demonic Tutor"),
        DeckCardInput::new(1, "Vampiric Tutor"),
        DeckCardInput::new(25, "Plains"),
        DeckCardInput::new(25, "Island"),
        DeckCardInput::new(20, "Swamp"),
        DeckCardInput::new(20, "Forest"),
    ];
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("partner pair deck must compile");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 100);
    assert_eq!(compiled.commanders.len(), 2);
    assert!(matches!(
        compiled.partner_compatibility,
        PartnerCompatibility::CompatiblePartnerPair { .. }
    ));
    let expected_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Blue))
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Green));
    assert_eq!(compiled.color_identity, expected_ci);
}

#[test]
fn compile_legal_choose_a_background_pair_100_card_deck() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Jaheira Folk Hero");
    input.commanders = vec![
        DeckCardInput::new(1, "Jaheira, Friend of the Forest"),
        DeckCardInput::new(1, "Folk Hero"),
    ];
    input.mainboard = vec![
        DeckCardInput::new(1, "Sol Ring"),
        DeckCardInput::new(1, "Arcane Signet"),
        DeckCardInput::new(1, "Command Tower"),
        DeckCardInput::new(1, "Swords to Plowshares"),
        DeckCardInput::new(1, "Cultivate"),
        DeckCardInput::new(1, "Beast Within"),
        DeckCardInput::new(46, "Forest"),
        DeckCardInput::new(46, "Plains"),
    ];
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("background pair deck must compile");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 100);
    assert!(matches!(
        compiled.partner_compatibility,
        PartnerCompatibility::CompatibleBackgroundPair { .. }
    ));
}

#[test]
fn rejects_incompatible_commander_pairs_and_solo_background() {
    let resolver = CardCatalogResolver::default_offline();

    // Non-partner + Partner
    let mut bad_pair = CompilerDeckInput::new("Bad Pair");
    bad_pair.commanders = vec![
        DeckCardInput::new(1, "Atraxa, Praetors' Voice"),
        DeckCardInput::new(1, "Thrasios, Triton Hero"),
    ];
    bad_pair.mainboard = vec![DeckCardInput::new(98, "Forest")];
    let opts = CompilerOptions {
        allow_illegal_output: true,
        ..CompilerOptions::default()
    };
    let res = compile_commander_deck(&bad_pair, &resolver, &opts).expect("preview compile");
    assert!(!res.partner_compatibility.is_compatible());
    assert!(matches!(
        res.partner_compatibility,
        PartnerCompatibility::Incompatible { .. }
    ));

    // Solo Background without Choose a Background commander
    let mut solo_bg = CompilerDeckInput::new("Solo Background");
    solo_bg.commanders = vec![DeckCardInput::new(1, "Folk Hero")];
    solo_bg.mainboard = vec![DeckCardInput::new(99, "Plains")];
    let bg_res = compile_commander_deck(&solo_bg, &resolver, &opts).expect("preview compile");
    assert!(matches!(
        bg_res.partner_compatibility,
        PartnerCompatibility::InvalidBackgroundSolo { .. }
    ));
}

#[test]
fn catches_banned_cards_under_default_commander_ruleset() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = build_atraxa_100_input();
    input.mainboard.pop();
    input.mainboard.push(DeckCardInput::new(1, "Mana Crypt"));
    input.mainboard.push(DeckCardInput::new(1, "Jeweled Lotus"));
    input.mainboard.push(DeckCardInput::new(8, "Forest"));

    let err = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect_err("banned cards must fail default Commander");
    match err {
        CompilerError::LegalityFailed { report, .. } => {
            assert!(report.card_issues.iter().any(|i| matches!(
                i,
                CardIssue::Banned { card_name } if card_name == "Mana Crypt"
            )));
            assert!(report.card_issues.iter().any(|i| matches!(
                i,
                CardIssue::Banned { card_name } if card_name == "Jeweled Lotus"
            )));
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn catches_color_identity_violation_under_default_commander() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = build_atraxa_100_input();
    input.mainboard.pop();
    input
        .mainboard
        .push(DeckCardInput::new(1, "Lightning Bolt"));
    input.mainboard.push(DeckCardInput::new(10, "Forest"));

    let err = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect_err("off-color card must fail default Commander");
    match err {
        CompilerError::LegalityFailed { report, .. } => {
            assert!(report.card_issues.iter().any(|i| matches!(
                i,
                CardIssue::ColorIdentityViolation { card_name, .. } if card_name == "Lightning Bolt"
            )));
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn rule0_override_unbans_mana_crypt_dockside_and_golos() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Golos Unchained");
    input.commanders = vec![DeckCardInput::new(1, "Golos, Tireless Pilgrim")];
    input.mainboard = vec![
        DeckCardInput::new(1, "Mana Crypt"),
        DeckCardInput::new(1, "Dockside Extortionist"),
        DeckCardInput::new(1, "Jeweled Lotus"),
        DeckCardInput::new(1, "Sol Ring"),
        DeckCardInput::new(95, "Plains"),
    ];
    let mut ov = LobbyRulesetOverride::default();
    ov.unbanned_cards.insert("Mana Crypt".to_owned());
    ov.unbanned_cards.insert("Dockside Extortionist".to_owned());
    ov.unbanned_cards
        .insert("Golos, Tireless Pilgrim".to_owned());
    ov.unbanned_cards.insert("Jeweled Lotus".to_owned());
    input.ruleset_override = Some(ov);

    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("Rule-0 unbans must make deck compile legally");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.legality.rule0_unbanned_hits.len(), 4);
}

#[test]
fn rule0_override_disables_color_identity_for_off_color_splashes() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Krenko Blue Splash");
    input.commanders = vec![DeckCardInput::new(1, "Krenko, Mob Boss")];
    input.mainboard = vec![
        DeckCardInput::new(1, "Rhystic Study"),
        DeckCardInput::new(1, "Counterspell"),
        DeckCardInput::new(1, "Sol Ring"),
        DeckCardInput::new(96, "Mountain"),
    ];
    let ov = LobbyRulesetOverride {
        enforce_color_identity: Some(false),
        ..LobbyRulesetOverride::default()
    };
    input.ruleset_override = Some(ov);

    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("Rule-0 color identity OFF must allow splash");
    assert!(compiled.legality.is_legal);
    assert!(
        compiled
            .legality
            .rule0_relaxed_hits
            .iter()
            .any(|n| n == "Rhystic Study")
    );
    assert!(
        compiled
            .legality
            .rule0_relaxed_hits
            .iter()
            .any(|n| n == "Counterspell")
    );
}

#[test]
fn rule0_override_allows_custom_deck_size_and_duplicates() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Tiny Sol Ring Party");
    input.commanders = vec![DeckCardInput::new(1, "Krenko, Mob Boss")];
    input.mainboard = vec![
        DeckCardInput::new(4, "Sol Ring"),
        DeckCardInput::new(4, "Lightning Bolt"),
        DeckCardInput::new(31, "Mountain"),
    ];
    let ov = LobbyRulesetOverride {
        min_deck_size_override: Some(40),
        max_deck_size_override: Some(40),
        copy_limit_override: Some(4),
        ..LobbyRulesetOverride::default()
    };
    input.ruleset_override = Some(ov);

    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("Rule-0 custom size + copy limit must pass");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 40);
}

#[test]
fn rule0_override_rejects_non_admin_seat() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = build_atraxa_100_input();
    input.ruleset_override = Some(LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    });
    let opts = CompilerOptions {
        admin_seat: 0,
        actor_seat: 2,
        ..CompilerOptions::default()
    };
    let err = compile_commander_deck(&input, &resolver, &opts)
        .expect_err("non-admin override must fail closed");
    assert!(matches!(err, CompilerError::Ruleset(_)));
}

#[test]
fn sandbox_format_allows_banned_off_color_duplicates_and_homebrew() {
    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Kitchen Table Chaos");
    input.format = Some(FormatId::Sandbox);
    input.commanders = vec![DeckCardInput::new(1, "Krenko, Mob Boss")];
    input.mainboard = vec![
        DeckCardInput::new(4, "Mana Crypt"),
        DeckCardInput::new(4, "Rhystic Study"),
        DeckCardInput::new(2, "Custom Homebrew Dragon"),
        DeckCardInput::new(10, "Mountain"),
    ];
    let opts = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::SynthesizeUnknownCards,
        ..CompilerOptions::default()
    };
    let compiled = compile_commander_deck(&input, &resolver, &opts)
        .expect("Sandbox format should accept wild decks");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.synthesized_cards, vec!["Custom Homebrew Dragon"]);
}

#[test]
fn compiled_deck_digest_is_deterministic_and_sensitive_to_ruleset() {
    let resolver = CardCatalogResolver::default_offline();
    let input = build_atraxa_100_input();
    let a = compile_commander_deck(&input, &resolver, &CompilerOptions::default()).expect("a");
    let b = compile_commander_deck(&input, &resolver, &CompilerOptions::default()).expect("b");
    assert_eq!(a.digest, b.digest);

    let mut alt = input;
    alt.ruleset_override = Some(LobbyRulesetOverride {
        starting_life_override: Some(60),
        ..LobbyRulesetOverride::default()
    });
    let c = compile_commander_deck(&alt, &resolver, &CompilerOptions::default()).expect("c");
    assert_ne!(a.digest, c.digest);
}

#[test]
fn compiled_card_specs_carry_effect_tags_keywords_and_mana_production() {
    let resolver = CardCatalogResolver::default_offline();
    let compiled = compile_commander_deck(
        &build_atraxa_100_input(),
        &resolver,
        &CompilerOptions::default(),
    )
    .expect("compile");

    let atraxa = &compiled.commanders[0];
    assert_eq!(atraxa.power_toughness, Some((4, 4)));
    assert!(atraxa.keywords.contains(&KeywordAbility::Flying));
    assert!(atraxa.keywords.contains(&KeywordAbility::Vigilance));
    assert!(atraxa.keywords.contains(&KeywordAbility::Deathtouch));
    assert!(atraxa.keywords.contains(&KeywordAbility::Lifelink));

    let sol_ring = compiled
        .mainboard
        .iter()
        .find(|c| c.name == "Sol Ring")
        .expect("Sol Ring");
    assert_eq!(sol_ring.kind, CardKind::Artifact);
    assert!(sol_ring.effect_tags.contains(&CardEffectTag::ManaRock));

    let counter = compiled
        .mainboard
        .iter()
        .find(|c| c.name == "Counterspell")
        .expect("Counterspell");
    assert!(counter.effect_tags.contains(&CardEffectTag::Counterspell));

    let wrath = compiled
        .mainboard
        .iter()
        .find(|c| c.name == "Wrath of God")
        .expect("Wrath of God");
    assert!(wrath.effect_tags.contains(&CardEffectTag::BoardWipe));

    let tower = compiled
        .mainboard
        .iter()
        .find(|c| c.name == "Command Tower")
        .expect("Command Tower");
    assert_eq!(tower.mana_production.len(), 5);
}

#[test]
fn parse_basic_lines_supports_sections_comments_and_x_suffix() {
    let raw = "\
# Sample comment
// Second comment
Commander:
1x Atraxa, Praetors' Voice
Companion
1 Yorion, Sky Nomad
Mainboard
2x Sol Ring
Sideboard
1 Counterspell
";
    let parsed = parse_basic_lines("Parsed Test", raw).expect("parse");
    assert_eq!(parsed.commanders.len(), 1);
    assert_eq!(parsed.companions.len(), 1);
    assert_eq!(parsed.mainboard.len(), 1);
    assert_eq!(parsed.mainboard[0].quantity, 2);
    assert_eq!(parsed.sideboard.len(), 1);
}

#[test]
fn parse_basic_lines_rejects_zero_and_malformed_lines() {
    assert!(matches!(
        parse_basic_lines("Bad", "0 Sol Ring"),
        Err(CompilerError::InvalidDeckLine { line_number: 1, .. })
    ));
    assert!(matches!(
        parse_basic_lines("Bad", "SolRingNoQty"),
        Err(CompilerError::InvalidDeckLine { line_number: 1, .. })
    ));
}

#[test]
fn compiled_payload_validates_against_ef_mtg_rules_commander_spec() {
    let resolver = CardCatalogResolver::default_offline();
    let compiled = compile_commander_deck(
        &build_atraxa_100_input(),
        &resolver,
        &CompilerOptions::default(),
    )
    .expect("compile");

    let payload = compiled.to_deck_payload();
    let spec = payload.to_commander_deck_spec();
    validate_commander_deck(&spec).expect("CR 903 validation must succeed");

    let blueprint = compiled
        .to_commander_deck_blueprint(DeckId::AstralExpress)
        .expect("single-commander blueprint conversion");
    assert_eq!(blueprint.total_cards(), 100);
    validate_commander_deck(&blueprint.to_commander_deck_spec())
        .expect("blueprint CR 903 validation must succeed");
}

#[test]
fn load_compiled_custom_100_card_deck_into_live_session_and_run_turns() {
    let resolver = CardCatalogResolver::default_offline();
    let compiled = compile_commander_deck(
        &build_atraxa_100_input(),
        &resolver,
        &CompilerOptions::default(),
    )
    .expect("compile custom deck");
    let payload = compiled.to_deck_payload();

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut session = CommanderLiveSession::new(SessionConfig::new(
        777,
        vec![
            SeatConfig {
                seat: p1,
                display_name: "Custom Atraxa".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: p2,
                display_name: "Opponent".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
        ],
    ))
    .expect("create session");

    let cmd_ids = load_payload_into_session(&payload, &mut session, p1, 4242)
        .expect("load compiled payload into seat 1");
    assert_eq!(cmd_ids.len(), 1);

    let snap_mull = session.snapshot_for(p1).expect("mulligan snapshot");
    let seat1 = snap_mull
        .seats
        .iter()
        .find(|s| s.player == p1)
        .expect("seat 1 view");
    assert_eq!(seat1.command_zone.len(), 1);
    assert_eq!(seat1.command_zone[0].name, "Atraxa, Praetors' Voice");
    assert_eq!(seat1.hand_count, 7);
    assert_eq!(seat1.library_count, 92);

    // Keep opening hands for both seats -> enter Turn 1 ActiveGame.
    session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("p1 keep");
    session
        .submit_command(
            p2,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("p2 keep");
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);

    // If p1 holds a land in opening hand, play it; then advance through two full turns.
    let active_snap = session.snapshot_for(p1).expect("turn 1 snapshot");
    if let Some(land) = active_snap
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
    {
        let _ = session
            .submit_command(
                p1,
                ClientCommand::PlayLand {
                    object_id: land.object_id,
                },
            )
            .expect("play land from custom compiled deck");
    }

    let start_turn = session.turn_number();
    for _ in 0..80 {
        if session.turn_number() >= start_turn + 2 {
            break;
        }
        if let Some(holder) = session.priority_player() {
            session
                .submit_command(holder, ClientCommand::PassPriority)
                .expect("pass priority");
        } else {
            break;
        }
    }
    assert!(
        session.turn_number() > start_turn,
        "expected game to advance turns cleanly, stayed at turn {}",
        session.turn_number()
    );
}

#[test]
fn showcase_deck_compiler_and_json_report_succeed() {
    let report = showcase_deck_compiler();
    assert!(report.is_legal);
    assert_eq!(report.total_cards, 100);
    assert!(report.staple_count >= 120);
    assert!(!report.typo_sample_suggestions.is_empty());
    assert!(report.rule0_unbanned_hits.iter().any(|h| h == "Mana Crypt"));

    let json = showcase_deck_compiler_json();
    assert!(json.contains("Atraxa Midrange Showcase"));
    assert!(json.contains("Mana Crypt"));
}

#[test]
fn serde_round_trip_preserves_compiled_deck_and_payload() {
    let resolver = CardCatalogResolver::default_offline();
    let compiled = compile_commander_deck(
        &build_atraxa_100_input(),
        &resolver,
        &CompilerOptions::default(),
    )
    .expect("compile");

    let json = serde_json::to_string(&compiled).expect("serialize compiled deck");
    let decoded: ef_commander_deck_compiler::CompiledPlayableDeck =
        serde_json::from_str(&json).expect("deserialize compiled deck");
    assert_eq!(decoded.digest, compiled.digest);
    assert_eq!(decoded.total_cards(), 100);
    assert_eq!(decoded.commanders[0].name, "Atraxa, Praetors' Voice");
}

#[test]
fn staples_and_synthesized_cards_use_ascii_safe_labels_and_helpers() {
    let resolver = CardCatalogResolver::default_offline();
    for record in ef_commander_deck_compiler::expanded_commander_staples() {
        assert!(
            record.catalog_entry.type_line.is_ascii(),
            "staple type_line for `{}` must be ASCII-only, got {:?}",
            record.catalog_entry.name,
            record.catalog_entry.type_line
        );
        assert!(
            record.catalog_entry.oracle_text.is_ascii(),
            "staple oracle_text for `{}` must be ASCII-only, got {:?}",
            record.catalog_entry.name,
            record.catalog_entry.oracle_text
        );
    }

    let synth_cmdr = ef_commander_deck_compiler::synthesize_unknown_card("Test Hero", true);
    assert!(synth_cmdr.catalog_entry.type_line.is_ascii());
    assert_eq!(
        synth_cmdr.catalog_entry.type_line,
        "Legendary Creature - Custom Avatar"
    );
    let synth_card = ef_commander_deck_compiler::synthesize_unknown_card("Test Construct", false);
    assert!(synth_card.catalog_entry.type_line.is_ascii());
    assert_eq!(
        synth_card.catalog_entry.type_line,
        "Artifact Creature - Custom Construct"
    );

    let mut input = build_atraxa_100_input();
    input
        .mainboard
        .last_mut()
        .expect("last mainboard entry")
        .quantity -= 1;
    input
        .mainboard
        .push(DeckCardInput::new(1, "Lim-Dul's Vault"));
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("compile with accented canonical card");
    let vault = compiled
        .mainboard
        .iter()
        .find(|c| c.name.contains("Lim-D"))
        .expect("Lim-Dul's Vault must be present");
    assert_eq!(vault.ascii_display_name(), "Lim-Dul's Vault");
    assert!(vault.ascii_display_name().is_ascii());
    assert!(vault.type_line.is_ascii());
    assert!(vault.oracle_text.is_ascii());
}

#[test]
fn showcase_deck_compiler_snapshot_is_deterministic_and_ascii_safe() {
    let first = showcase_deck_compiler();
    let second = showcase_deck_compiler();
    assert_eq!(first, second);

    let json = showcase_deck_compiler_json();
    assert!(
        json.is_ascii(),
        "showcase deck compiler JSON must be ASCII-only"
    );
    assert_eq!(first.deck_name, "Atraxa Midrange Showcase");
    assert_eq!(first.total_cards, 100);
    assert_eq!(first.color_identity, "WUBG");
    assert!(first.is_legal);
    assert_eq!(first.digest, second.digest);
    assert_eq!(first.rule0_unbanned_hits, vec!["Mana Crypt".to_owned()]);
    assert_eq!(
        first.typo_sample_suggestions,
        vec!["Rhystic Study".to_owned()]
    );
}
