#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetPlugin, Assets};
use bevy::image::Image;
use bevy::render::render_resource::TextureFormat;
use ef_procedural_card_art::{
    CARD_FACE_HEIGHT, CARD_FACE_WIDTH, CardArtImageCache, CardArtRenderRequest,
    CardFaceRasterInput, ProceduralCardArtBevyPlugin, render_card_face_rgba8,
    render_card_foil_mr_rgba8, rgba8_buffer_to_bevy_image,
};

#[test]
fn plugin_caches_card_face_and_foil_assets_deterministically() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.add_plugins(ProceduralCardArtBevyPlugin::default());

    let mut card = CardFaceRasterInput::new(
        "Gepard, Shield of Belobog",
        "Legendary Creature - Guard",
        "W",
    );
    card.mana_cost = "{2}{W}{W}".to_owned();
    card.hsr_path = Some("Preservation".to_owned());
    card.power_toughness = Some((2, 6));
    card.is_legendary = true;

    app.world_mut().write_message(CardArtRenderRequest {
        input: card.clone(),
    });
    app.update();

    app.world_mut().write_message(CardArtRenderRequest {
        input: card.clone(),
    });
    app.update();

    let cache = app.world().resource::<CardArtImageCache>();
    let stats = cache.stats();
    assert_eq!(stats.entries_cached, 1);
    assert_eq!(stats.cache_misses, 1);
    assert_eq!(stats.cache_hits, 1);
    assert_eq!(stats.entries_evicted, 0);

    let handles = cache
        .get(card.cache_digest())
        .expect("cached handles present");
    let images = app.world().resource::<Assets<Image>>();
    let face_img = images
        .get(&handles.face_image)
        .expect("face image inserted");
    let foil_img = images
        .get(&handles.foil_mr_image)
        .expect("foil image inserted");

    assert_eq!(face_img.texture_descriptor.size.width, CARD_FACE_WIDTH);
    assert_eq!(face_img.texture_descriptor.size.height, CARD_FACE_HEIGHT);
    assert_eq!(
        face_img.texture_descriptor.format,
        TextureFormat::Rgba8UnormSrgb
    );
    assert_eq!(
        foil_img.texture_descriptor.format,
        TextureFormat::Rgba8Unorm
    );
    assert_eq!(
        handles.face_digest,
        render_card_face_rgba8(&card).digest_fnv1a()
    );
    assert_eq!(
        handles.foil_digest,
        render_card_foil_mr_rgba8(&card).digest_fnv1a()
    );
}

#[test]
fn cache_evicts_oldest_entries_when_capacity_exceeded_and_works_bare() {
    let mut app = App::new();
    app.add_plugins(ProceduralCardArtBevyPlugin::with_capacity(2));

    let plains = CardFaceRasterInput::new("Plains", "Basic Land - Plains", "W");
    let island = CardFaceRasterInput::new("Island", "Basic Land - Island", "U");
    let swamp = CardFaceRasterInput::new("Swamp", "Basic Land - Swamp", "B");

    for card in [&plains, &island, &swamp] {
        app.world_mut().write_message(CardArtRenderRequest {
            input: card.clone(),
        });
        app.update();
    }

    let cache = app.world().resource::<CardArtImageCache>();
    let stats = cache.stats();
    assert_eq!(stats.entries_cached, 2);
    assert_eq!(stats.entries_evicted, 1);
    assert!(cache.get(plains.cache_digest()).is_none());
    assert!(cache.get(island.cache_digest()).is_some());
    assert!(cache.get(swamp.cache_digest()).is_some());

    let buf = render_card_face_rgba8(&swamp);
    let img = rgba8_buffer_to_bevy_image(buf, TextureFormat::Rgba8UnormSrgb);
    assert_eq!(img.texture_descriptor.size.width, CARD_FACE_WIDTH);
    assert_eq!(img.texture_descriptor.size.height, CARD_FACE_HEIGHT);
}
