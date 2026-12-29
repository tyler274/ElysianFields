#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_cosmetics_playmats::{
    CardStyleTreatment, CosmeticsCatalog, PlayerLoadoutStore, render_playmat_svg,
    render_sleeve_svg, render_style_overlay_svg, showcase_cosmetics_playmats,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

#[test]
fn catalog_user_facing_fields_and_avatar_glyphs_are_pure_ascii() {
    let catalog = CosmeticsCatalog::canonical();
    let mut seen_glyphs = BTreeSet::new();

    for avatar in &catalog.avatars {
        assert_ascii_safe("avatar.id", &avatar.id);
        assert_ascii_safe("avatar.name", &avatar.name);
        assert_ascii_safe("avatar.silhouette_glyph", &avatar.silhouette_glyph);
        assert_ascii_safe("avatar.frame_hex", &avatar.frame_hex);
        assert_ascii_safe("avatar.accent_hex", &avatar.accent_hex);
        assert_ascii_safe("avatar.compliance.rationale", &avatar.compliance.rationale);
        assert!(!avatar.silhouette_glyph.is_empty());
        assert!(
            seen_glyphs.insert(avatar.silhouette_glyph.clone()),
            "duplicate avatar glyph {:?}",
            avatar.silhouette_glyph
        );
    }

    for title in &catalog.titles {
        assert_ascii_safe("title.id", &title.id);
        assert_ascii_safe("title.name", &title.name);
        assert_ascii_safe("title.display_text", &title.display_text);
        assert_ascii_safe("title.badge_hex", &title.badge_hex);
        assert_ascii_safe("title.compliance.rationale", &title.compliance.rationale);
    }

    for sleeve in &catalog.sleeves {
        assert_ascii_safe("sleeve.id", &sleeve.id);
        assert_ascii_safe("sleeve.name", &sleeve.name);
        assert_ascii_safe("sleeve.description", &sleeve.description);
        assert_ascii_safe("sleeve.defs_prefix", &sleeve.defs_prefix);
        assert_ascii_safe("sleeve.compliance.rationale", &sleeve.compliance.rationale);
        let svg = render_sleeve_svg(sleeve, 250, 350);
        assert_ascii_safe("sleeve.svg", &svg);
    }

    for playmat in &catalog.playmats {
        assert_ascii_safe("playmat.id", &playmat.id);
        assert_ascii_safe("playmat.name", &playmat.name);
        assert_ascii_safe("playmat.world_label", &playmat.world_label);
        assert_ascii_safe("playmat.description", &playmat.description);
        assert_ascii_safe(
            "playmat.compliance.rationale",
            &playmat.compliance.rationale,
        );
        let svg = render_playmat_svg(playmat, 1280, 720, false);
        assert_ascii_safe("playmat.svg", &svg);
    }

    for style in &catalog.card_styles {
        assert_ascii_safe("style.id", &style.id);
        assert_ascii_safe("style.name", &style.name);
        assert_ascii_safe("style.description", &style.description);
        assert_ascii_safe("style.treatment", style.treatment.display_name());
        assert_ascii_safe("style.compliance.rationale", &style.compliance.rationale);
        let svg = render_style_overlay_svg(style.treatment, "ascii-check", 250, 350, true);
        assert_ascii_safe("style.overlay_svg", &svg);
    }

    for pet in &catalog.board_pets {
        assert_ascii_safe("pet.id", &pet.id);
        assert_ascii_safe("pet.name", &pet.name);
        assert_ascii_safe("pet.species", &pet.species);
        assert_ascii_safe("pet.compliance.rationale", &pet.compliance.rationale);
        for trigger in &pet.fidget_triggers {
            assert_ascii_safe("trigger.id", &trigger.id);
            assert_ascii_safe("trigger.label", &trigger.label);
            assert_ascii_safe("trigger.animation_tag", &trigger.animation_tag);
            assert_ascii_safe("trigger.reduced_motion_tag", &trigger.reduced_motion_tag);
        }
    }

    for treatment in CardStyleTreatment::ALL {
        assert_ascii_safe("CardStyleTreatment::display_name", treatment.display_name());
    }
}

#[test]
fn cosmetics_showcase_and_loadout_snapshot_are_deterministic_and_ascii() {
    let a = showcase_cosmetics_playmats();
    let b = showcase_cosmetics_playmats();
    assert_eq!(a, b);
    let json = serde_json::to_string_pretty(&a).expect("serialize showcase");
    assert_ascii_safe("CosmeticsPlaymatsShowcase json", &json);

    let catalog = CosmeticsCatalog::canonical();
    let store = PlayerLoadoutStore::new_default(&catalog);
    let store_json = store.to_json_lossless().expect("store json");
    assert_ascii_safe("PlayerLoadoutStore json", &store_json);
    let reloaded = PlayerLoadoutStore::from_json_lossless(&store_json).expect("reload");
    assert_eq!(reloaded.digest_fnv1a(), store.digest_fnv1a());
    assert_eq!(reloaded.to_json_lossless().expect("re-json"), store_json);
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn bevy_plugin_resolved_markers_are_ascii_and_deterministic() {
    use bevy::app::App;
    use bevy::asset::Assets;
    use bevy::pbr::StandardMaterial;
    use ef_cosmetics_playmats::{
        BoardPetAnchorMarker, CosmeticsLoadoutResource, CosmeticsPlaymatsBevyPlugin,
        DEFAULT_BOARD_PET_ID, EquipCosmeticEvent, PlaymatSurfaceMarker, SleeveMaterialMarker,
        TriggerBoardPetFidgetEvent,
    };

    let run = || {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>();
        app.add_plugins(CosmeticsPlaymatsBevyPlugin);
        app.update();

        let trigger_id = app
            .world()
            .resource::<CosmeticsLoadoutResource>()
            .catalog
            .board_pet(DEFAULT_BOARD_PET_ID)
            .expect("default pet")
            .fidget_triggers[0]
            .id
            .clone();
        app.world_mut()
            .write_message(EquipCosmeticEvent::SetReducedMotion(true));
        app.world_mut().write_message(TriggerBoardPetFidgetEvent {
            pet_id: DEFAULT_BOARD_PET_ID.to_string(),
            trigger_id,
        });
        app.update();

        let playmat = app
            .world_mut()
            .query::<&PlaymatSurfaceMarker>()
            .single(app.world())
            .expect("playmat")
            .clone();
        let sleeve = app
            .world_mut()
            .query::<&SleeveMaterialMarker>()
            .single(app.world())
            .expect("sleeve")
            .clone();
        let pet = app
            .world_mut()
            .query::<&BoardPetAnchorMarker>()
            .single(app.world())
            .expect("pet")
            .clone();
        let res = app.world().resource::<CosmeticsLoadoutResource>().clone();

        assert_ascii_safe("playmat_id", &playmat.playmat_id);
        assert_ascii_safe("sleeve_id", &sleeve.sleeve_id);
        assert_ascii_safe("pet_id", &pet.pet_id);
        assert!(res.last_error.is_none());
        let fidget = res.last_fidget.expect("fidget");
        assert_ascii_safe(
            "fidget.effective_animation_tag",
            &fidget.effective_animation_tag,
        );
        assert_ascii_safe("fidget.sound_cue_id", &fidget.sound_cue_id);

        (playmat, sleeve.sleeve_id, pet, fidget)
    };

    assert_eq!(run(), run());
}
