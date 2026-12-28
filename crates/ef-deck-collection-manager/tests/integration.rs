use ef_deck_collection_manager::{
    Bracket, CardRole, Collection, Color, DeckCard, DeckCollectionManager, DeckDraft, DeckFilter,
    ManagerError, MulliganPolicy, ShoppingListFormat, SplitMix64, SplitMixGenRangeExt,
    check_ownership_gap, estimate_bracket, export_shopping_list, fisher_yates_shuffle,
    fnv1a_deck_digest, goldfish_opening_hand, normalize_card_name,
    showcase_deck_collection_manager, showcase_deck_collection_manager_json, simulate_mulligans,
};

fn sample_commander_draft(name: &str) -> DeckDraft {
    let mut draft = DeckDraft::commander(name);
    draft.description = "Midrange value list".to_string();
    draft
        .commanders
        .push(DeckCard::new("Atraxa, Praetors' Voice", 1, 4).with_colors([
            Color::W,
            Color::U,
            Color::B,
            Color::G,
        ]));
    draft
        .mainboard
        .push(DeckCard::land("Plains", 9, [Color::W], true));
    draft
        .mainboard
        .push(DeckCard::land("Island", 9, [Color::U], true));
    draft
        .mainboard
        .push(DeckCard::land("Swamp", 9, [Color::B], true));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 9, [Color::G], true));
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    draft.mainboard.push(DeckCard::new("Arcane Signet", 1, 2));
    draft
        .mainboard
        .push(DeckCard::new("Swords to Plowshares", 1, 1).with_colors([Color::W]));
    draft
        .mainboard
        .push(DeckCard::new("Cultivate", 1, 3).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Counterspell", 1, 2).with_colors([Color::U]));
    draft
        .mainboard
        .push(DeckCard::new("Phyrexian Arena", 1, 3).with_colors([Color::B]));
    draft
}

#[test]
fn test_vault_create_get_update_delete_lifecycle() {
    let mut mgr = DeckCollectionManager::new();
    assert_eq!(mgr.revision(), 0);
    assert_eq!(mgr.deck_count(), 0);

    let id = mgr
        .create_deck(sample_commander_draft("Alpha"))
        .expect("create succeeds")
        .id
        .clone();
    assert_eq!(mgr.revision(), 1);
    assert_eq!(mgr.deck_count(), 1);
    assert_eq!(mgr.get_deck(&id).expect("exists").revision, 1);

    let mut updated = sample_commander_draft("Alpha Revised");
    updated.tags.insert("Updated".to_string());
    let deck = mgr.update_deck(&id, updated).expect("update succeeds");
    assert_eq!(deck.name, "Alpha Revised");
    assert!(deck.tags.contains("updated"));
    assert_eq!(deck.revision, 2);
    assert_eq!(mgr.revision(), 2);

    let removed = mgr.delete_deck(&id).expect("delete succeeds");
    assert_eq!(removed.id, id);
    assert_eq!(mgr.deck_count(), 0);
    assert_eq!(mgr.revision(), 3);
    assert!(mgr.get_deck(&id).is_none());
}

#[test]
fn test_vault_validation_errors() {
    let mut mgr = DeckCollectionManager::new();
    let mut bad_name = DeckDraft::commander("   ");
    assert_eq!(
        mgr.create_deck(bad_name.clone()),
        Err(ManagerError::EmptyDeckName)
    );

    bad_name.name = "Valid".to_string();
    bad_name.format = " ".to_string();
    assert_eq!(mgr.create_deck(bad_name), Err(ManagerError::EmptyFormat));

    let mut bad_qty = DeckDraft::commander("Zero Card");
    bad_qty.mainboard.push(DeckCard::new("Sol Ring", 0, 1));
    assert!(matches!(
        mgr.create_deck(bad_qty),
        Err(ManagerError::InvalidCardQuantity { .. })
    ));

    assert_eq!(
        mgr.delete_deck("missing"),
        Err(ManagerError::DeckNotFound("missing".to_string()))
    );
}

#[test]
fn test_vault_clone_preserves_cards_and_clears_favorite() {
    let mut mgr = DeckCollectionManager::new();
    let mut draft = sample_commander_draft("Original");
    draft.favorite = true;
    draft.tags.insert("blink".to_string());
    let id = mgr.create_deck(draft).expect("create").id.clone();

    let clone_id = mgr.clone_deck(&id, None).expect("clone default");
    let cloned = mgr.get_deck(&clone_id).expect("cloned exists");
    assert_eq!(cloned.name, "Original (Copy)");
    assert!(!cloned.favorite);
    assert!(cloned.tags.contains("blink"));
    assert_eq!(
        cloned.mainboard.len(),
        mgr.get_deck(&id).unwrap().mainboard.len()
    );

    let named_clone = mgr
        .clone_deck(&id, Some("Budget Variant"))
        .expect("clone named");
    assert_eq!(mgr.get_deck(&named_clone).unwrap().name, "Budget Variant");
}

#[test]
fn test_vault_tags_and_favorite_toggling() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Tagged"))
        .expect("create")
        .id
        .clone();

    assert_eq!(mgr.add_tag(&id, "  "), Err(ManagerError::EmptyTag));
    mgr.add_tag(&id, "Ramp").expect("add tag");
    mgr.add_tag(&id, "ramp").expect("idempotent add");
    assert!(mgr.get_deck(&id).unwrap().tags.contains("ramp"));

    assert!(mgr.remove_tag(&id, "RAMP").expect("remove tag"));
    assert!(!mgr.remove_tag(&id, "ramp").expect("remove missing"));

    assert!(mgr.toggle_favorite(&id).expect("toggle on"));
    assert!(mgr.get_deck(&id).unwrap().favorite);
    assert!(!mgr.toggle_favorite(&id).expect("toggle off"));
    assert!(!mgr.get_deck(&id).unwrap().favorite);
}

#[test]
fn test_vault_filter_pins_favorites_first_and_matches_criteria() {
    let mut mgr = DeckCollectionManager::new();
    let mut d1 = sample_commander_draft("Azorius Control");
    d1.commanders = vec![DeckCard::new("Grand Arbiter", 1, 4).with_colors([Color::W, Color::U])];
    d1.mainboard = vec![
        DeckCard::land("Plains", 18, [Color::W], true),
        DeckCard::land("Island", 18, [Color::U], true),
    ];
    d1.tags.insert("control".to_string());
    let id1 = mgr.create_deck(d1).unwrap().id.clone();

    let mut d2 = sample_commander_draft("Mono Green Stompy");
    d2.commanders = vec![DeckCard::new("Goreclaw", 1, 4).with_colors([Color::G])];
    d2.mainboard = vec![DeckCard::land("Forest", 36, [Color::G], true)];
    d2.tags.insert("aggro".to_string());
    let id2 = mgr.create_deck(d2).unwrap().id.clone();

    let mut d3 = sample_commander_draft("Standard Gruul");
    d3.format = "standard".to_string();
    d3.commanders.clear();
    d3.mainboard = vec![
        DeckCard::land("Mountain", 12, [Color::R], true),
        DeckCard::land("Forest", 12, [Color::G], true),
    ];
    let _id3 = mgr.create_deck(d3).unwrap().id.clone();

    mgr.set_favorite(&id1, true).unwrap();

    let all = mgr.filter_decks(&DeckFilter::default());
    assert_eq!(all[0].id, id1);

    let favs = mgr.filter_decks(&DeckFilter {
        favorite_only: true,
        ..DeckFilter::default()
    });
    assert_eq!(favs.len(), 1);
    assert_eq!(favs[0].id, id1);

    let by_color = mgr.filter_decks(&DeckFilter {
        color: Some(Color::R),
        ..DeckFilter::default()
    });
    assert_eq!(by_color.len(), 1);
    assert_eq!(by_color[0].format, "standard");

    let by_tag = mgr.filter_decks(&DeckFilter {
        tag: Some("aggro".to_string()),
        ..DeckFilter::default()
    });
    assert_eq!(by_tag.len(), 1);
    assert_eq!(by_tag[0].id, id2);

    let by_query = mgr.filter_decks(&DeckFilter {
        query: Some("arbiter".to_string()),
        ..DeckFilter::default()
    });
    assert_eq!(by_query.len(), 1);
    assert_eq!(by_query[0].id, id1);

    let summaries = mgr.list_summaries(&DeckFilter {
        format: Some("commander".to_string()),
        ..DeckFilter::default()
    });
    assert_eq!(summaries.len(), 2);
    assert!(summaries[0].favorite);
}

#[test]
fn test_vault_json_roundtrip_preserves_state_and_digest() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Persisted Vault"))
        .unwrap()
        .id
        .clone();
    mgr.set_favorite(&id, true).unwrap();
    mgr.add_tag(&id, "paper").unwrap();
    mgr.set_collection_card("Sol Ring", 2, Some(175));
    mgr.set_collection_card("Island", 20, Some(25));

    let json = mgr.to_json().expect("serialize");
    let restored = DeckCollectionManager::from_json(&json).expect("deserialize");
    assert_eq!(mgr, restored);
    assert_eq!(mgr.digest(), restored.digest());
    assert_eq!(mgr.revision(), restored.revision());
}

#[test]
fn test_vault_json_invalid_input_returns_error() {
    let err = DeckCollectionManager::from_json("{not json").expect_err("must fail");
    assert!(matches!(err, ManagerError::DeserializeError(_)));
}

#[test]
fn test_bracket_exhibition_1() {
    let mut draft = DeckDraft::commander("Chair Tribal");
    draft
        .commanders
        .push(DeckCard::new("Trostani, Selesnya's Voice", 1, 4).with_colors([Color::W, Color::G]));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 38, [Color::G], true));
    draft
        .mainboard
        .push(DeckCard::new("Colossal Dreadmaw", 1, 6).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Harmonize", 1, 4).with_colors([Color::G]));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert_eq!(est.bracket, Bracket::Exhibition1);
    assert_eq!(est.bracket.as_u8(), 1);
    assert_eq!(est.factors.fast_mana, 0);
    assert_eq!(est.factors.game_changers, 0);
    assert!(!est.reasons.is_empty());
}

#[test]
fn test_bracket_core_2() {
    let mut draft = DeckDraft::commander("Precon Baseline");
    draft
        .commanders
        .push(DeckCard::new("Lathril", 1, 4).with_colors([Color::B, Color::G]));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 36, [Color::G], true));
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    draft
        .mainboard
        .push(DeckCard::new("Cultivate", 1, 3).with_colors([Color::G]));
    draft
        .mainboard
        .push(DeckCard::new("Beast Within", 1, 3).with_colors([Color::G]));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert_eq!(est.bracket, Bracket::Core2);
    assert_eq!(est.factors.fast_mana, 1);
}

#[test]
fn test_bracket_upgraded_3_with_game_changer() {
    let mut draft = DeckDraft::commander("Upgraded Midrange");
    draft
        .commanders
        .push(DeckCard::new("Talrand", 1, 4).with_colors([Color::U]));
    draft
        .mainboard
        .push(DeckCard::land("Island", 36, [Color::U], true));
    draft
        .mainboard
        .push(DeckCard::new("Rhystic Study", 1, 3).with_colors([Color::U]));
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert_eq!(est.bracket, Bracket::Upgraded3);
    assert_eq!(est.factors.game_changers, 1);
    assert!(est.reasons.iter().any(|r| r.factor == "game_changers"));
}

#[test]
fn test_bracket_upgraded_floor_from_mass_land_denial() {
    let mut draft = DeckDraft::commander("Armageddon Angels");
    draft
        .commanders
        .push(DeckCard::new("Giada", 1, 2).with_colors([Color::W]));
    draft
        .mainboard
        .push(DeckCard::land("Plains", 36, [Color::W], true));
    draft
        .mainboard
        .push(DeckCard::new("Armageddon", 1, 4).with_colors([Color::W]));
    draft
        .mainboard
        .push(DeckCard::new("Serra Angel", 1, 5).with_colors([Color::W]));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert!(est.bracket >= Bracket::Upgraded3);
    assert_eq!(est.factors.mass_land_denial, 1);
}

#[test]
fn test_bracket_optimized_4() {
    let mut draft = DeckDraft::commander("High Power Control");
    draft
        .commanders
        .push(DeckCard::new("Tivit", 1, 6).with_colors([Color::W, Color::U, Color::B]));
    draft
        .mainboard
        .push(DeckCard::land("Island", 32, [Color::U], true));
    for name in ["Sol Ring", "Mana Crypt", "Chrome Mox"] {
        draft.mainboard.push(DeckCard::new(name, 1, 0));
    }
    for name in [
        "Demonic Tutor",
        "Vampiric Tutor",
        "Enlightened Tutor",
        "Mystical Tutor",
    ] {
        draft.mainboard.push(DeckCard::new(name, 1, 1));
    }
    draft
        .mainboard
        .push(DeckCard::new("Smothering Tithe", 1, 4).with_colors([Color::W]));
    draft
        .mainboard
        .push(DeckCard::new("Rhystic Study", 1, 3).with_colors([Color::U]));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert_eq!(est.bracket, Bracket::Optimized4);
    assert!(est.factors.tutors >= 4);
    assert!(est.factors.game_changers >= 4);
}

#[test]
fn test_bracket_cedh_5_profile() {
    let mut draft = DeckDraft::commander("Turbo Ad Naus");
    draft
        .commanders
        .push(DeckCard::new("Kraum", 1, 5).with_colors([Color::U, Color::R]));
    draft
        .mainboard
        .push(DeckCard::land("Island", 28, [Color::U], true));
    for name in [
        "Mana Crypt",
        "Chrome Mox",
        "Mox Diamond",
        "Lotus Petal",
        "Ancient Tomb",
        "Dark Ritual",
    ] {
        draft.mainboard.push(DeckCard::new(name, 1, 0));
    }
    for name in [
        "Demonic Tutor",
        "Vampiric Tutor",
        "Imperial Seal",
        "Mystical Tutor",
        "Demonic Consultation",
    ] {
        draft.mainboard.push(DeckCard::new(name, 1, 1));
    }
    for name in [
        "Force of Will",
        "Force of Negation",
        "Fierce Guardianship",
        "Pact of Negation",
        "Flusterstorm",
    ] {
        draft.mainboard.push(DeckCard::new(name, 1, 1));
    }
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    assert_eq!(est.bracket, Bracket::Cedh5);
    assert!(est.reasons.iter().any(|r| r.factor == "cedh_profile"));
}

#[test]
fn test_bracket_explicit_roles_recognized_for_custom_cards() {
    let mut draft = DeckDraft::commander("Custom Brew");
    draft
        .mainboard
        .push(DeckCard::land("Custom Basic", 36, [Color::U], true));
    draft
        .mainboard
        .push(DeckCard::new("Custom Orb", 1, 2).with_roles([CardRole::MassLandDenial]));
    draft
        .mainboard
        .push(DeckCard::new("Custom Time Walk", 1, 3).with_roles([CardRole::ExtraTurn]));
    draft
        .mainboard
        .push(DeckCard::new("Custom Time Walk 2", 1, 3).with_roles([CardRole::ExtraTurn]));
    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();
    let est = estimate_bracket(mgr.get_deck(&id).unwrap());
    assert_eq!(est.factors.mass_land_denial, 1);
    assert_eq!(est.factors.extra_turns, 2);
    assert!(est.bracket >= Bracket::Upgraded3);
}

#[test]
fn test_splitmix64_determinism_and_range_bounds() {
    let mut a = SplitMix64::new(42);
    let mut b = SplitMix64::new(42);
    for _ in 0..32 {
        assert_eq!(a.next_u64(), b.next_u64());
    }
    let mut c = SplitMix64::new(999);
    for upper in [1, 2, 7, 60, 99] {
        let v = c.gen_range(upper);
        assert!(v < upper);
    }
}

#[test]
fn test_fisher_yates_shuffle_is_deterministic_permutation() {
    let base: Vec<u32> = (0..40).collect();
    let mut a = base.clone();
    let mut b = base.clone();
    fisher_yates_shuffle(&mut a, &mut SplitMix64::new(12345));
    fisher_yates_shuffle(&mut b, &mut SplitMix64::new(12345));
    assert_eq!(a, b);
    assert_ne!(a, base);
    a.sort_unstable();
    assert_eq!(a, base);
}

#[test]
fn test_goldfish_opening_hand_london_mulligan_bottoming() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("London Test"))
        .unwrap()
        .id
        .clone();
    let deck = mgr.get_deck(&id).unwrap();

    for mulls in 0u8..=3u8 {
        let hand = goldfish_opening_hand(deck, 0xCAFE_BABE, mulls);
        assert_eq!(hand.opening_drawn.len(), 7);
        assert_eq!(hand.bottomed.len(), usize::from(mulls));
        assert_eq!(hand.kept_hand.len(), 7 - usize::from(mulls));
        assert_eq!(hand.mulligans_taken, mulls);
    }

    let h1 = goldfish_opening_hand(deck, 777, 1);
    let h2 = goldfish_opening_hand(deck, 777, 1);
    assert_eq!(h1, h2);
}

#[test]
fn test_simulate_mulligans_determinism_and_bps_invariants() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Sim Deck"))
        .unwrap()
        .id
        .clone();
    let deck = mgr.get_deck(&id).unwrap();
    let policy = MulliganPolicy::default();

    let s1 = simulate_mulligans(deck, 2026, 250, &policy);
    let s2 = simulate_mulligans(deck, 2026, 250, &policy);
    assert_eq!(s1, s2);
    assert_eq!(s1.digest, s2.digest);

    let s_other = simulate_mulligans(deck, 2027, 250, &policy);
    assert_ne!(s1.digest, s_other.digest);

    let keep_sum =
        s1.keep_at_7_bps + s1.keep_at_6_bps + s1.keep_at_5_bps + s1.keep_at_4_or_less_bps;
    assert_eq!(keep_sum, 10_000);
    assert!(s1.t1_play_bps <= s1.t2_play_bps);
    assert!(s1.t2_play_bps <= s1.t3_play_bps);
    assert!(s1.t3_play_bps <= s1.t4_play_bps);
}

#[test]
fn test_simulate_mulligans_detects_land_screw_and_flood() {
    let mut low_lands = DeckDraft::commander("Oops No Lands");
    low_lands
        .mainboard
        .push(DeckCard::new("Spell", 38, 2).with_colors([Color::U]));
    low_lands
        .mainboard
        .push(DeckCard::land("Island", 2, [Color::U], true));

    let mut high_lands = DeckDraft::commander("All Lands");
    high_lands
        .mainboard
        .push(DeckCard::land("Forest", 38, [Color::G], true));
    high_lands
        .mainboard
        .push(DeckCard::new("Big Bear", 2, 4).with_colors([Color::G]));

    let mut mgr = DeckCollectionManager::new();
    let low_id = mgr.create_deck(low_lands).unwrap().id.clone();
    let high_id = mgr.create_deck(high_lands).unwrap().id.clone();
    let policy = MulliganPolicy {
        max_mulligans: 0,
        ..MulliganPolicy::default()
    };

    let low_stats = mgr.goldfish_deck(&low_id, 55, 200, &policy).unwrap();
    let high_stats = mgr.goldfish_deck(&high_id, 55, 200, &policy).unwrap();

    assert!(low_stats.land_screw_bps > 7_500);
    assert_eq!(low_stats.land_flood_bps, 0);
    assert!(high_stats.land_flood_bps > 7_500);
    assert_eq!(high_stats.land_screw_bps, 0);
}

#[test]
fn test_simulate_mulligans_detects_color_screw() {
    let mut draft = DeckDraft::commander("Wrong Colors");
    draft
        .mainboard
        .push(DeckCard::land("Mountain", 20, [Color::R], true));
    draft
        .mainboard
        .push(DeckCard::new("Blue Spell", 20, 2).with_colors([Color::U]));

    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();
    let stats = mgr
        .goldfish_deck(
            &id,
            101,
            150,
            &MulliganPolicy {
                min_lands: 1,
                max_lands: 6,
                max_mulligans: 0,
                require_playable_color: false,
            },
        )
        .unwrap();
    assert!(stats.color_screw_bps > 8_000);
    assert_eq!(stats.t2_play_bps, 0);
}

#[test]
fn test_collection_tracking_and_normalization() {
    let mut col = Collection::new();
    col.set_owned("  Sol   Ring ", 1, Some(150));
    col.add_copies("sol ring", 2);
    assert_eq!(col.owned_qty("SOL RING"), 3);
    assert_eq!(col.unit_price_cents("sol ring"), Some(150));
    assert_eq!(col.total_unique(), 1);
    assert_eq!(col.total_copies(), 3);

    col.set_owned("Sol Ring", 0, None);
    // Still has price metadata, so retained with 0 copies.
    assert_eq!(col.owned_qty("Sol Ring"), 0);
    assert_eq!(col.total_unique(), 0);
}

#[test]
fn test_ownership_gap_check_and_commander_sorting() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Gap Check"))
        .unwrap()
        .id
        .clone();
    mgr.set_collection_card("Plains", 9, Some(20));
    mgr.set_collection_card("Island", 9, Some(20));
    mgr.set_collection_card("Swamp", 5, Some(20));
    mgr.set_collection_card("Forest", 9, Some(20));
    mgr.set_collection_card("Sol Ring", 1, Some(150));
    mgr.set_collection_card("Atraxa, Praetors' Voice", 0, Some(2500));

    let report = mgr.check_deck_ownership(&id).unwrap();
    assert_eq!(report.total_required, 43);
    assert_eq!(report.total_owned, 33);
    assert_eq!(report.total_missing, 10);
    assert!(report.completion_bps > 7_000 && report.completion_bps < 8_000);
    // Commander should be sorted first in missing items.
    assert!(report.missing_items[0].is_commander);
    assert_eq!(report.missing_items[0].card_name, "Atraxa, Praetors' Voice");
    // Pricing: Atraxa ($25.00) + 4 Swamps ($0.80) = 2580 cents.
    assert_eq!(report.estimated_missing_cents, Some(2580));
    assert_eq!(report.unpriced_missing_count, 5);
}

#[test]
fn test_ownership_gap_100_percent_owned() {
    let mut draft = DeckDraft::commander("Owned Deck");
    draft.commanders.push(DeckCard::new("Goreclaw", 1, 4));
    draft
        .mainboard
        .push(DeckCard::land("Forest", 4, [Color::G], true));
    let mut col = Collection::new();
    col.set_owned("Goreclaw", 2, None);
    col.set_owned("Forest", 10, None);

    let mut mgr = DeckCollectionManager::new();
    let id = mgr.create_deck(draft).unwrap().id.clone();
    let report = check_ownership_gap(mgr.get_deck(&id).unwrap(), &col);
    assert_eq!(report.total_missing, 0);
    assert_eq!(report.completion_bps, 10_000);
    assert!(report.missing_items.is_empty());

    let md = export_shopping_list(&report, ShoppingListFormat::Markdown);
    assert!(md.contains("100% owned"));
}

#[test]
fn test_shopping_list_exports_all_formats() {
    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Export Test"))
        .unwrap()
        .id
        .clone();
    mgr.set_collection_card("Atraxa, Praetors' Voice", 0, Some(2499));
    let report = mgr.check_deck_ownership(&id).unwrap();

    let plain = mgr
        .export_deck_shopping_list(&id, ShoppingListFormat::PlainText)
        .unwrap();
    assert!(plain.contains("1 Atraxa, Praetors' Voice [Commander] ($24.99)"));
    assert!(plain.contains("# Estimated Total: $24.99"));

    let csv = mgr
        .export_deck_shopping_list(&id, ShoppingListFormat::Csv)
        .unwrap();
    assert!(csv.starts_with("missing_qty,card_name,is_commander"));
    assert!(csv.contains("\"Atraxa, Praetors' Voice\""));

    let md = mgr
        .export_deck_shopping_list(&id, ShoppingListFormat::Markdown)
        .unwrap();
    assert!(md.contains("| Qty | Card | Role | Subtotal |"));
    assert!(md.contains("$24.99"));

    let json = mgr
        .export_deck_shopping_list(&id, ShoppingListFormat::Json)
        .unwrap();
    let parsed: ef_deck_collection_manager::OwnershipGapReport =
        serde_json::from_str(&json).expect("valid report json");
    assert_eq!(parsed, report);
}

#[test]
fn test_fnv1a_deck_digest_is_order_independent_and_change_sensitive() {
    let d1 = sample_commander_draft("Order A");
    let mut d2 = sample_commander_draft("Order A");
    d2.mainboard.reverse();

    let mut m1 = DeckCollectionManager::new();
    let mut m2 = DeckCollectionManager::new();
    let id1 = m1.create_deck(d1).unwrap().id.clone();
    let id2 = m2.create_deck(d2).unwrap().id.clone();

    let digest1 = fnv1a_deck_digest(m1.get_deck(&id1).unwrap());
    let digest2 = fnv1a_deck_digest(m2.get_deck(&id2).unwrap());
    assert_eq!(digest1, digest2);

    m2.set_favorite(&id2, true).unwrap();
    let digest3 = fnv1a_deck_digest(m2.get_deck(&id2).unwrap());
    assert_ne!(digest1, digest3);

    d1_dummy_check();
}

fn d1_dummy_check() {
    assert_eq!(
        normalize_card_name("  Sol\t  \u{2019}s   Ring  "),
        "sol 's ring"
    );
    assert_eq!(normalize_card_name("  Sol\u{2019}s   Ring  "), "sol's ring");
}

#[test]
fn test_filter_by_bracket_tier() {
    let mut mgr = DeckCollectionManager::new();
    let mut exhibition = DeckDraft::commander("Casual");
    exhibition
        .mainboard
        .push(DeckCard::land("Forest", 38, [Color::G], true));
    exhibition
        .mainboard
        .push(DeckCard::new("Wurm", 1, 6).with_colors([Color::G]));
    let ex_id = mgr.create_deck(exhibition).unwrap().id.clone();

    let mut upgraded = DeckDraft::commander("Upgraded");
    upgraded
        .mainboard
        .push(DeckCard::land("Island", 36, [Color::U], true));
    upgraded
        .mainboard
        .push(DeckCard::new("Rhystic Study", 1, 3).with_colors([Color::U]));
    let up_id = mgr.create_deck(upgraded).unwrap().id.clone();

    let only_1 = mgr.filter_decks(&DeckFilter {
        bracket: Some(1),
        ..DeckFilter::default()
    });
    assert_eq!(only_1.len(), 1);
    assert_eq!(only_1[0].id, ex_id);

    let only_3 = mgr.filter_decks(&DeckFilter {
        bracket: Some(3),
        ..DeckFilter::default()
    });
    assert_eq!(only_3.len(), 1);
    assert_eq!(only_3[0].id, up_id);
}

#[test]
fn test_showcase_deck_collection_manager_report_and_json() {
    let report = showcase_deck_collection_manager();
    assert_eq!(report.deck_count, 3);
    assert!(report.json_roundtrip_ok);
    assert!(report.vault_digest != 0);
    assert_eq!(report.brackets.len(), 3);
    assert_eq!(report.brackets[0].bracket, Bracket::Exhibition1.as_u8());
    assert_eq!(report.brackets[1].bracket, Bracket::Upgraded3.as_u8());
    assert_eq!(report.brackets[2].bracket, Bracket::Cedh5.as_u8());
    assert_eq!(report.pinned_first_id.as_deref(), Some("deck-0002"));
    assert_eq!(report.goldfish.iterations, 500);
    assert!(report.gap_report.total_missing > 0);
    assert!(report.shopping_list_markdown.contains("Shopping List:"));

    let json = showcase_deck_collection_manager_json();
    let rt: ef_deck_collection_manager::ShowcaseReport =
        serde_json::from_str(&json).expect("showcase json valid");
    assert_eq!(rt, report);
}

#[test]
fn test_collection_digest_changes_on_mutation() {
    let mut mgr = DeckCollectionManager::new();
    let d0 = mgr.digest();
    mgr.add_collection_copies("Sol Ring", 1);
    let d1 = mgr.digest();
    assert_ne!(d0, d1);
    mgr.add_collection_copies("Sol Ring", 0);
    assert_eq!(d1, mgr.digest());
}

#[test]
fn test_all_user_facing_strings_are_ascii_safe() {
    let brackets = [
        Bracket::Exhibition1,
        Bracket::Core2,
        Bracket::Upgraded3,
        Bracket::Optimized4,
        Bracket::Cedh5,
    ];
    for bracket in brackets {
        assert!(bracket.label().is_ascii(), "non-ASCII bracket label");
        assert!(
            bracket.description().is_ascii(),
            "non-ASCII bracket description"
        );
        assert!(
            bracket.to_string().is_ascii(),
            "non-ASCII bracket display string"
        );
    }

    for &color in Color::ALL {
        assert!(color.code().is_ascii(), "non-ASCII color code");
    }

    let errors = [
        ManagerError::EmptyDeckName,
        ManagerError::EmptyFormat,
        ManagerError::DeckNotFound("deck-0001".to_string()),
        ManagerError::EmptyTag,
        ManagerError::InvalidCardQuantity {
            name: "Sol Ring".to_string(),
        },
        ManagerError::SerializeError("bad json".to_string()),
        ManagerError::DeserializeError("eof".to_string()),
    ];
    for err in errors {
        assert!(err.to_string().is_ascii(), "non-ASCII error display: {err}");
    }

    // Curly quotes normalize to clean ASCII equivalents.
    assert_eq!(
        normalize_card_name("\u{2018}Urza\u{2019}s\u{2019} \u{201C}Tower\u{201D}"),
        "'urza's' \"tower\""
    );

    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Ascii Check"))
        .unwrap()
        .id
        .clone();
    mgr.set_collection_card("Atraxa, Praetors' Voice", 0, Some(2500));

    let est = mgr.estimate_deck_bracket(&id).unwrap();
    for reason in &est.reasons {
        assert!(reason.factor.is_ascii(), "non-ASCII reason factor");
        assert!(reason.impact.is_ascii(), "non-ASCII reason impact");
    }

    for format in [
        ShoppingListFormat::PlainText,
        ShoppingListFormat::Csv,
        ShoppingListFormat::Markdown,
        ShoppingListFormat::Json,
    ] {
        let exported = mgr.export_deck_shopping_list(&id, format).unwrap();
        assert!(
            exported.is_ascii(),
            "non-ASCII shopping list export for {format:?}"
        );
    }

    let report = showcase_deck_collection_manager();
    for row in &report.brackets {
        assert!(row.deck_id.is_ascii());
        assert!(row.deck_name.is_ascii());
        assert!(row.label.is_ascii());
    }
    assert!(report.shopping_list_markdown.is_ascii());
    assert!(showcase_deck_collection_manager_json().is_ascii());
}

#[test]
fn test_deterministic_bracket_and_goldfish_snapshot_regression() {
    let report = showcase_deck_collection_manager();
    let report_again = showcase_deck_collection_manager();
    assert_eq!(report, report_again);

    let bracket_snapshot: Vec<(&str, u8, &str, u32)> = report
        .brackets
        .iter()
        .map(|b| (b.deck_id.as_str(), b.bracket, b.label.as_str(), b.score))
        .collect();
    assert_eq!(
        bracket_snapshot,
        vec![
            ("deck-0001", 1, "Exhibition (Bracket 1)", 0),
            ("deck-0002", 3, "Upgraded (Bracket 3)", 35),
            ("deck-0003", 5, "cEDH (Bracket 5)", 225),
        ]
    );

    assert_eq!(report.vault_revision, 12);
    assert_eq!(report.vault_digest, 7_133_960_227_159_162_860);
    assert_eq!(report.goldfish.seed, 0xEF67_2026_u64);
    assert_eq!(report.goldfish.iterations, 500);
    assert_eq!(report.goldfish.digest, 2_460_489_057_244_501_917);
    assert_eq!(report.gap_report.digest, 15_845_621_264_267_416_844);
    assert_eq!(report.gap_report.total_required, 45);
    assert_eq!(report.gap_report.total_owned, 38);
    assert_eq!(report.gap_report.total_missing, 7);
    assert_eq!(report.gap_report.completion_bps, 8_444);

    let mut mgr = DeckCollectionManager::new();
    let id = mgr
        .create_deck(sample_commander_draft("Snapshot Deck"))
        .unwrap()
        .id
        .clone();
    let deck = mgr.get_deck(&id).unwrap();
    let hand_keep = goldfish_opening_hand(deck, 0x2026_1226_u64, 0);
    let hand_mull1 = goldfish_opening_hand(deck, 0x2026_1226_u64, 1);
    assert_eq!(hand_keep, goldfish_opening_hand(deck, 0x2026_1226_u64, 0));
    assert_eq!(hand_mull1, goldfish_opening_hand(deck, 0x2026_1226_u64, 1));
    assert_eq!(hand_keep.opening_drawn, hand_mull1.opening_drawn);
    assert_eq!(hand_mull1.kept_hand.len(), 6);
    assert_eq!(hand_mull1.bottomed.len(), 1);
    assert_eq!(
        hand_keep.kept_hand,
        vec![
            "Swamp",
            "Swamp",
            "Island",
            "Forest",
            "Island",
            "Plains",
            "Swords to Plowshares",
        ]
    );
    assert_eq!(hand_mull1.bottomed, vec!["Swamp"]);
}
