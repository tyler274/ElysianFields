use std::collections::BTreeSet;

use ef_cosmetics_playmats::{
    BoardPetPhase, BoardPetStateMachine, CardStyleTreatment, ComplianceTag, CosmeticRarity,
    CosmeticsCatalog, CosmeticsError, DEFAULT_AVATAR_ID, DEFAULT_BOARD_PET_ID, DEFAULT_PLAYMAT_ID,
    DEFAULT_SLEEVE_ID, DEFAULT_TITLE_ID, DeckCosmeticOverride, DistributionProfile,
    LOADOUT_SCHEMA_VERSION, PersistedLoadoutEnvelope, PlayerLoadoutStore, SLEEVE_COUNT,
    SleeveDefinition, SleeveMotif, contains_external_url, extract_svg_defs_ids, fnv1a_64,
    render_playmat_svg, render_sleeve_svg, render_style_overlay_svg, resolve_effective_style,
    showcase_cosmetics_playmats, validate_unique_defs_prefixes,
};

#[test]
fn canonical_catalog_meets_minimum_counts() {
    let catalog = CosmeticsCatalog::canonical();
    assert_eq!(catalog.sleeves.len(), SLEEVE_COUNT);
    assert_eq!(catalog.sleeves.len(), 12);
    assert!(catalog.playmats.len() >= 6);
    assert_eq!(catalog.card_styles.len(), 6);
    assert_eq!(catalog.avatars.len(), 6);
    assert_eq!(catalog.titles.len(), 6);
    assert_eq!(catalog.board_pets.len(), catalog.playmats.len());
    assert!(catalog.validate_unique_prefixes().is_ok());
    assert!(catalog.validate_commercial_fallbacks().is_ok());
}

#[test]
fn all_twelve_sleeves_have_unique_defs_prefixes_and_scoped_ids() {
    let catalog = CosmeticsCatalog::canonical();
    let mut global_ids = BTreeSet::new();
    for sleeve in &catalog.sleeves {
        let svg = render_sleeve_svg(sleeve, 250, 350);
        let ids = extract_svg_defs_ids(&svg);
        assert!(
            !ids.is_empty(),
            "sleeve {} must declare <defs> IDs",
            sleeve.id
        );
        for id in ids {
            assert!(
                id.starts_with(&format!("{}-", sleeve.defs_prefix)),
                "defs id `{id}` does not start with prefix `{}`",
                sleeve.defs_prefix
            );
            assert!(
                global_ids.insert(id.clone()),
                "duplicate SVG defs id `{id}` across sleeves"
            );
        }
    }
}

#[test]
fn all_sleeves_render_self_contained_svg_without_external_urls() {
    let catalog = CosmeticsCatalog::canonical();
    for sleeve in &catalog.sleeves {
        let svg = render_sleeve_svg(sleeve, 300, 420);
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(
            !contains_external_url(&svg),
            "external URL in {}",
            sleeve.id
        );
    }
}

#[test]
fn validate_unique_defs_prefixes_rejects_duplicates_and_empty() {
    assert!(validate_unique_defs_prefixes(&["a", "b", "c"]).is_ok());
    assert_eq!(
        validate_unique_defs_prefixes(&["dup", "ok", "dup"]),
        Err(CosmeticsError::DuplicateDefsPrefix("dup".to_string()))
    );
    assert_eq!(
        validate_unique_defs_prefixes(&["", "ok"]),
        Err(CosmeticsError::DuplicateDefsPrefix(String::new()))
    );
}

#[test]
fn sleeve_svg_clamps_dimensions_and_escapes_xml() {
    let sleeve = SleeveDefinition {
        id: "sleeve.test_xml&\"<>".to_string(),
        name: "A < B & C > \"D\" 'E'".to_string(),
        description: "Test".to_string(),
        defs_prefix: "slv-xml".to_string(),
        primary_hex: "#112233".to_string(),
        secondary_hex: "#445566".to_string(),
        accent_hex: "#abcdef".to_string(),
        motif: SleeveMotif::AstralCompass,
        rarity: CosmeticRarity::Common,
        compliance: ComplianceTag::commercial(DEFAULT_SLEEVE_ID),
        unlocked_by_default: true,
    };
    let svg = render_sleeve_svg(&sleeve, 10, 10);
    assert!(svg.contains("viewBox=\"0 0 100 140\""));
    assert!(svg.contains("&lt;"));
    assert!(svg.contains("&gt;"));
    assert!(svg.contains("&amp;"));
    assert!(svg.contains("&quot;"));
    assert!(svg.contains("&apos;"));
}

#[test]
fn all_playmats_render_self_contained_svg_with_unique_defs() {
    let catalog = CosmeticsCatalog::canonical();
    let mut global_ids = BTreeSet::new();
    for playmat in &catalog.playmats {
        let svg = render_playmat_svg(playmat, 1280, 720, false);
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(!contains_external_url(&svg));
        let ids = extract_svg_defs_ids(&svg);
        assert!(!ids.is_empty());
        for id in ids {
            assert!(id.starts_with(&format!("{}-", playmat.defs_prefix)));
            assert!(global_ids.insert(id));
        }
    }
}

#[test]
fn playmat_palette_tokens_are_valid_hex_colors() {
    let catalog = CosmeticsCatalog::canonical();
    for playmat in &catalog.playmats {
        let p = &playmat.palette;
        for hex in [
            &p.surface_hex,
            &p.border_hex,
            &p.grid_hex,
            &p.accent_primary_hex,
            &p.accent_secondary_hex,
            &p.text_hex,
            &p.ambient_glow_hex,
            &p.zone_highlight_hex,
        ] {
            assert!(hex.starts_with('#') && hex.len() == 7, "bad hex `{hex}`");
        }
    }
}

#[test]
fn playmat_svg_honors_reduced_motion_flag() {
    let catalog = CosmeticsCatalog::canonical();
    let playmat = &catalog.playmats[0];
    let animated = render_playmat_svg(playmat, 1280, 720, false);
    let reduced = render_playmat_svg(playmat, 1280, 720, true);
    assert!(animated.contains("<animateTransform"));
    assert!(animated.contains("data-motion=\"full\""));
    assert!(!reduced.contains("<animateTransform"));
    assert!(reduced.contains("data-motion=\"reduced\""));
}

#[test]
fn every_playmat_links_to_existing_board_pet() {
    let catalog = CosmeticsCatalog::canonical();
    for playmat in &catalog.playmats {
        assert!(
            catalog.board_pet(&playmat.linked_board_pet_id).is_some(),
            "playmat {} links missing pet {}",
            playmat.id,
            playmat.linked_board_pet_id
        );
    }
}

#[test]
fn card_style_treatments_round_trip_ids_and_are_distinct() {
    let catalog = CosmeticsCatalog::canonical();
    let mut tags = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for treatment in CardStyleTreatment::ALL {
        assert_eq!(CardStyleTreatment::from_id(treatment.id()), Some(treatment));
        let spec = catalog.card_style(treatment).expect("style present");
        assert!(tags.insert(spec.shader_tag.clone()));
        assert!(prefixes.insert(spec.defs_prefix.clone()));
    }
    assert_eq!(tags.len(), 6);
    assert_eq!(prefixes.len(), 6);
    assert_eq!(CardStyleTreatment::from_id("style.unknown"), None);
}

#[test]
fn reduced_motion_disables_animation_and_caps_parallax_and_foil() {
    for treatment in CardStyleTreatment::ALL {
        let normal = resolve_effective_style(treatment, false);
        let reduced = resolve_effective_style(treatment, true);
        assert!(!normal.reduced_motion_applied);
        assert!(reduced.reduced_motion_applied);
        assert!(!reduced.animation_enabled);
        assert_eq!(reduced.parallax_depth_bps, 0);
        assert!(reduced.foil_intensity_bps <= normal.foil_intensity_bps);
    }
    let holo_full = resolve_effective_style(CardStyleTreatment::HologramStellaron, false);
    let holo_red = resolve_effective_style(CardStyleTreatment::HologramStellaron, true);
    assert!(holo_full.animation_enabled);
    assert!(holo_full.parallax_depth_bps > 0);
    assert!(holo_red.shader_tag.ends_with("_static"));
}

#[test]
fn hologram_overlay_svg_omits_animate_under_reduced_motion() {
    let full =
        render_style_overlay_svg(CardStyleTreatment::HologramStellaron, "c1", 250, 350, false);
    let reduced =
        render_style_overlay_svg(CardStyleTreatment::HologramStellaron, "c1", 250, 350, true);
    assert!(full.contains("<animate "));
    assert!(!reduced.contains("<animate "));
    assert!(reduced.contains("data-reduced-motion=\"true\""));
}

#[test]
fn all_style_overlay_svgs_are_offline_and_uniquely_prefixed() {
    let mut ids = BTreeSet::new();
    for treatment in CardStyleTreatment::ALL {
        let svg = render_style_overlay_svg(treatment, "card42", 250, 350, false);
        assert!(!contains_external_url(&svg));
        for id in extract_svg_defs_ids(&svg) {
            assert!(ids.insert(id));
        }
    }
}

#[test]
fn board_pet_fidget_lifecycle_idle_fidgeting_cooldown_idle() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let tap = &pet.fidget_triggers[0];
    let mut sm = BoardPetStateMachine::new(&pet.id);
    assert_eq!(sm.phase, BoardPetPhase::Idle);

    let outcome = sm
        .trigger_fidget(pet, &tap.id, 1_000, false)
        .expect("fidget ok");
    assert_eq!(sm.phase, BoardPetPhase::Fidgeting);
    assert_eq!(outcome.total_fidgets, 1);
    assert_eq!(outcome.active_until_ms, 1_000 + tap.active_duration_ms);
    assert_eq!(outcome.cooldown_until_ms, 1_000 + tap.cooldown_ms);

    let mid = sm.tick(1_000 + tap.active_duration_ms).expect("tick ok");
    assert_eq!(mid, BoardPetPhase::CoolingDown);
    assert!(sm.remaining_cooldown_ms(&tap.id, 1_000 + tap.active_duration_ms) > 0);

    let idle = sm.tick(1_000 + tap.cooldown_ms).expect("tick ok");
    assert_eq!(idle, BoardPetPhase::Idle);
    assert_eq!(
        sm.remaining_cooldown_ms(&tap.id, 1_000 + tap.cooldown_ms),
        0
    );
}

#[test]
fn board_pet_fidget_rejects_trigger_during_cooldown() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let tap = &pet.fidget_triggers[0];
    let mut sm = BoardPetStateMachine::new(&pet.id);
    sm.trigger_fidget(pet, &tap.id, 500, false)
        .expect("first ok");
    let err = sm
        .trigger_fidget(pet, &tap.id, 1_200, false)
        .expect_err("should be on cooldown");
    assert_eq!(
        err,
        CosmeticsError::FidgetOnCooldown {
            trigger_id: tap.id.clone(),
            remaining_ms: (500 + tap.cooldown_ms) - 1_200,
        }
    );
}

#[test]
fn board_pet_tracks_per_trigger_cooldowns_independently() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let tap = &pet.fidget_triggers[0];
    let cheer = &pet.fidget_triggers[1];
    let mut sm = BoardPetStateMachine::new(&pet.id);
    sm.trigger_fidget(pet, &tap.id, 1_000, false)
        .expect("tap ok");
    let outcome = sm
        .trigger_fidget(pet, &cheer.id, 1_100, false)
        .expect("cheer ok");
    assert_eq!(outcome.total_fidgets, 2);
    assert!(sm.remaining_cooldown_ms(&tap.id, 1_100) > 0);
    assert!(sm.remaining_cooldown_ms(&cheer.id, 1_100) > 0);
}

#[test]
fn board_pet_rejects_unknown_trigger_id() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let mut sm = BoardPetStateMachine::new(&pet.id);
    let err = sm
        .trigger_fidget(pet, "conductor.backflip", 1_000, false)
        .expect_err("unknown trigger");
    assert_eq!(
        err,
        CosmeticsError::UnknownFidgetTrigger {
            pet_id: pet.id.clone(),
            trigger_id: "conductor.backflip".to_string(),
        }
    );
}

#[test]
fn board_pet_rejects_timestamp_regression() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let mut sm = BoardPetStateMachine::new(&pet.id);
    let _ = sm.tick(5_000).expect("initial tick");
    let err = sm.tick(4_999).expect_err("regression");
    assert_eq!(
        err,
        CosmeticsError::TimestampRegression {
            now_ms: 4_999,
            last_ms: 5_000,
        }
    );
}

#[test]
fn board_pet_fidget_honors_reduced_motion_tag() {
    let catalog = CosmeticsCatalog::canonical();
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default pet");
    let tap = &pet.fidget_triggers[0];
    let mut sm = BoardPetStateMachine::new(&pet.id);
    let outcome = sm.trigger_fidget(pet, &tap.id, 1_000, true).expect("ok");
    assert!(outcome.motion_suppressed);
    assert_eq!(outcome.effective_animation_tag, tap.reduced_motion_tag);
}

#[test]
fn loadout_store_blocks_equipping_locked_items() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    assert_eq!(
        store.equip_sleeve(&catalog, "sleeve.obsidian_lattice"),
        Err(CosmeticsError::ItemLocked(
            "sleeve.obsidian_lattice".to_string()
        ))
    );
    assert_eq!(
        store.equip_card_style(&catalog, CardStyleTreatment::HologramStellaron),
        Err(CosmeticsError::ItemLocked(
            "style.hologram_stellaron".to_string()
        ))
    );
    assert_eq!(
        store.equip_avatar(&catalog, "avatar.guardian"),
        Err(CosmeticsError::ItemLocked("avatar.guardian".to_string()))
    );
    assert_eq!(
        store.equip_title(&catalog, "title.cloud_duelist"),
        Err(CosmeticsError::ItemLocked(
            "title.cloud_duelist".to_string()
        ))
    );
}

#[test]
fn loadout_store_unlocks_and_equips_all_slots() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    assert!(store.unlock(&catalog, "sleeve.jade_cartouche").unwrap());
    assert!(!store.unlock(&catalog, "sleeve.jade_cartouche").unwrap());
    store
        .unlock(&catalog, "playmat.penacony_dreamscape")
        .unwrap();
    store.unlock(&catalog, "style.etched_brass").unwrap();
    store.unlock(&catalog, "avatar.dreamweaver").unwrap();
    store.unlock(&catalog, "title.clockwork_virtuoso").unwrap();
    store.unlock(&catalog, "pet.clockie_sprite").unwrap();

    store
        .equip_sleeve(&catalog, "sleeve.jade_cartouche")
        .unwrap();
    store
        .equip_playmat(&catalog, "playmat.penacony_dreamscape")
        .unwrap();
    store
        .equip_card_style(&catalog, CardStyleTreatment::EtchedBrass)
        .unwrap();
    store.equip_avatar(&catalog, "avatar.dreamweaver").unwrap();
    store
        .equip_title(&catalog, "title.clockwork_virtuoso")
        .unwrap();
    store
        .equip_board_pet(&catalog, "pet.clockie_sprite")
        .unwrap();

    let resolved = store.resolve_active_loadout(&catalog).unwrap();
    assert_eq!(resolved.sleeve_id, "sleeve.jade_cartouche");
    assert_eq!(resolved.playmat_id, "playmat.penacony_dreamscape");
    assert_eq!(
        resolved.card_style.treatment,
        CardStyleTreatment::EtchedBrass
    );
    assert_eq!(resolved.avatar_id, "avatar.dreamweaver");
    assert_eq!(resolved.title_id, "title.clockwork_virtuoso");
    assert_eq!(resolved.board_pet_id, "pet.clockie_sprite");
    assert!(!resolved.any_fallback_applied());
}

#[test]
fn loadout_store_applies_and_clears_per_deck_overrides() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    store.unlock(&catalog, "sleeve.ember_chevron").unwrap();
    store.unlock(&catalog, "playmat.jarilo_belobog").unwrap();
    store.unlock(&catalog, "style.borderless").unwrap();
    store
        .set_deck_override(
            &catalog,
            "deck.mono_red",
            DeckCosmeticOverride {
                sleeve_id: Some("sleeve.ember_chevron".to_string()),
                playmat_id: Some("playmat.jarilo_belobog".to_string()),
                card_style: Some(CardStyleTreatment::Borderless),
                board_pet_id: None,
            },
        )
        .unwrap();

    let overridden = store.resolve_for_deck(&catalog, "deck.mono_red").unwrap();
    assert_eq!(overridden.sleeve_id, "sleeve.ember_chevron");
    assert_eq!(overridden.playmat_id, "playmat.jarilo_belobog");
    assert_eq!(
        overridden.card_style.treatment,
        CardStyleTreatment::Borderless
    );

    let default_deck = store.resolve_for_deck(&catalog, "deck.other").unwrap();
    assert_eq!(default_deck.sleeve_id, DEFAULT_SLEEVE_ID);

    assert!(store.clear_deck_override("deck.mono_red"));
    assert!(!store.clear_deck_override("deck.mono_red"));
    let cleared = store.resolve_for_deck(&catalog, "deck.mono_red").unwrap();
    assert_eq!(cleared.sleeve_id, DEFAULT_SLEEVE_ID);
}

#[test]
fn commercial_profile_fails_closed_for_all_non_commercial_slots() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    for id in [
        "sleeve.astral_promo_nc",
        "playmat.stellar_preview_nc",
        "avatar.community_nc",
        "title.preview_patron_nc",
        "pet.star_trotter",
    ] {
        store.unlock(&catalog, id).unwrap();
    }
    store
        .equip_sleeve(&catalog, "sleeve.astral_promo_nc")
        .unwrap();
    store
        .equip_playmat(&catalog, "playmat.stellar_preview_nc")
        .unwrap();
    store.equip_avatar(&catalog, "avatar.community_nc").unwrap();
    store
        .equip_title(&catalog, "title.preview_patron_nc")
        .unwrap();
    store.equip_board_pet(&catalog, "pet.star_trotter").unwrap();
    store.set_distribution_profile(DistributionProfile::Commercial);

    let resolved = store.resolve_active_loadout(&catalog).unwrap();
    assert_eq!(resolved.sleeve_id, DEFAULT_SLEEVE_ID);
    assert_eq!(resolved.playmat_id, DEFAULT_PLAYMAT_ID);
    assert_eq!(resolved.avatar_id, DEFAULT_AVATAR_ID);
    assert_eq!(resolved.title_id, DEFAULT_TITLE_ID);
    assert_eq!(resolved.board_pet_id, DEFAULT_BOARD_PET_ID);
    assert_eq!(resolved.fallback_slots.len(), 5);
}

#[test]
fn non_commercial_profile_keeps_preview_items_without_fallback() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    for id in [
        "sleeve.astral_promo_nc",
        "playmat.stellar_preview_nc",
        "avatar.community_nc",
        "title.preview_patron_nc",
        "pet.star_trotter",
    ] {
        store.unlock(&catalog, id).unwrap();
    }
    store
        .equip_sleeve(&catalog, "sleeve.astral_promo_nc")
        .unwrap();
    store
        .equip_playmat(&catalog, "playmat.stellar_preview_nc")
        .unwrap();
    store.equip_avatar(&catalog, "avatar.community_nc").unwrap();
    store
        .equip_title(&catalog, "title.preview_patron_nc")
        .unwrap();
    store.equip_board_pet(&catalog, "pet.star_trotter").unwrap();
    store.set_distribution_profile(DistributionProfile::NonCommercial);

    let resolved = store.resolve_active_loadout(&catalog).unwrap();
    assert_eq!(resolved.sleeve_id, "sleeve.astral_promo_nc");
    assert_eq!(resolved.playmat_id, "playmat.stellar_preview_nc");
    assert_eq!(resolved.avatar_id, "avatar.community_nc");
    assert_eq!(resolved.title_id, "title.preview_patron_nc");
    assert_eq!(resolved.board_pet_id, "pet.star_trotter");
    assert!(!resolved.any_fallback_applied());
}

#[test]
fn invalid_commercial_fallback_fails_closed_with_error() {
    let mut catalog = CosmeticsCatalog::canonical();
    let target = catalog
        .sleeves
        .iter_mut()
        .find(|s| s.id == "sleeve.astral_promo_nc")
        .unwrap();
    target.compliance.fallback_id = "sleeve.missing".to_string();
    let err = catalog
        .resolve_sleeve_id("sleeve.astral_promo_nc", DistributionProfile::Commercial)
        .expect_err("missing fallback must error");
    assert_eq!(
        err,
        CosmeticsError::InvalidCommercialFallback {
            item_id: "sleeve.astral_promo_nc".to_string(),
            fallback_id: "sleeve.missing".to_string(),
        }
    );
}

#[test]
fn lossless_json_persistence_round_trips_store_and_pet_state() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    store.unlock(&catalog, "sleeve.prism_mosaic").unwrap();
    store.equip_sleeve(&catalog, "sleeve.prism_mosaic").unwrap();
    store.set_reduced_motion(true);
    let _ = store
        .trigger_board_pet_fidget(&catalog, DEFAULT_BOARD_PET_ID, "conductor.tap", 2_000, true)
        .unwrap();

    let json = store.to_json_lossless().unwrap();
    let restored = PlayerLoadoutStore::from_json_lossless(&json).unwrap();
    assert_eq!(store, restored);
    assert_eq!(store.digest_fnv1a(), restored.digest_fnv1a());
    assert_eq!(
        restored
            .pet_state(DEFAULT_BOARD_PET_ID)
            .unwrap()
            .total_fidgets,
        1
    );
}

#[test]
fn from_json_lossless_rejects_tampered_digest_and_bad_schema() {
    let catalog = CosmeticsCatalog::canonical();
    let store = PlayerLoadoutStore::new_default(&catalog);
    let mut envelope = PersistedLoadoutEnvelope {
        schema_version: LOADOUT_SCHEMA_VERSION,
        digest_fnv1a: store.digest_fnv1a(),
        payload: store.clone(),
    };
    envelope.payload.revision = 999;
    let bad_digest_json = serde_json::to_string(&envelope).unwrap();
    assert!(matches!(
        PlayerLoadoutStore::from_json_lossless(&bad_digest_json),
        Err(CosmeticsError::DigestMismatch { .. })
    ));

    envelope.schema_version = 42;
    envelope.digest_fnv1a = envelope.payload.digest_fnv1a();
    let bad_schema_json = serde_json::to_string(&envelope).unwrap();
    assert_eq!(
        PlayerLoadoutStore::from_json_lossless(&bad_schema_json),
        Err(CosmeticsError::UnsupportedSchemaVersion {
            found: 42,
            expected: LOADOUT_SCHEMA_VERSION,
        })
    );
}

#[test]
fn showcase_cosmetics_playmats_is_deterministic_and_green() {
    let a = showcase_cosmetics_playmats();
    let b = showcase_cosmetics_playmats();
    assert_eq!(a, b);
    assert_eq!(a.sleeve_count, 12);
    assert!(a.playmat_count >= 6);
    assert_eq!(a.card_style_count, 6);
    assert!(a.svg_checks.unique_defs_prefixes_ok);
    assert!(a.svg_checks.zero_external_urls_ok);
    assert!(a.runtime_checks.commercial_fallback_active);
    assert!(a.runtime_checks.reduced_motion_suppresses_animation);
    assert_eq!(a.sample_fidget_count, 1);
    assert!(a.runtime_checks.json_roundtrip_digest_match);
    assert_ne!(a.combined_digest_fnv1a, 0);
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
}

#[test]
fn contains_external_url_allows_svg_xmlns_and_blocks_network_refs() {
    assert!(!contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>"
    ));
    assert!(contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><image href=\"https://example.com/a.png\"/></svg>"
    ));
    assert!(contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>@import url(http://evil/x.css);</style></svg>"
    ));
    assert!(contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><image xlink:href=\"//cdn.example/a.png\"/></svg>"
    ));
}
