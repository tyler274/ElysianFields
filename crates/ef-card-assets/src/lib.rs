//! Pure-Rust headless 2D (`SVG`/`PNG`/PoT atlas), 3D (glTF 2.0 `.glb` card slabs and
//! 5-bone humanoid summon proxies + hosiery sidecars), and Audio (16-bit PCM `.wav`
//! SFX/stingers + validated stem graph) card asset generator for Elysian Fields.

#![forbid(unsafe_code)]

pub mod commercial_and_intaglio_manifest;
pub mod error;
pub mod gen_2d;
pub mod gen_3d;
pub mod gen_audio;
pub mod mana_glyph_and_keyword_explainer;
pub mod penacony_bridge;
pub mod pipeline;
pub mod types;

pub use commercial_and_intaglio_manifest::{
    AssetDistributionMode, AssetManifestBuildReport, CANONICAL_FALLBACK_NARRATOR_UUID,
    CardAssetPromptEntry, ManifestPolicyError, OpticalPromptTier, ValidatedCardAssetEntry,
    is_commercial_asset_allowed, resolve_fallback_voice_len, resolve_fallback_voice_ref,
    validate_and_scrub_manifest, validate_optical_prompt_tags,
};

pub use error::CardAssetError;
pub use gen_2d::{
    SVG_HEIGHT, SVG_WIDTH, adler32, build_card_craft_plans, crc32_ieee, encode_rgba_png,
    pack_card_atlas, render_card_svg, render_card_thumbnail_png, render_foil_mask_png,
};
pub use gen_3d::{
    GLB_CHUNK_BIN, GLB_CHUNK_JSON, GLB_MAGIC, GLB_VERSION, VfxBindingMeta, build_hosiery_sidecar,
    build_material_manifest, build_vfx_binding, generate_card_slab_glb, generate_summon_rig_glb,
};
pub use gen_audio::{
    MAX_SAFE_PEAK_LINEAR, build_audio_graph, cues_for_card, generate_card_sfx_wav,
    measure_wav_peak_dbtp,
};
pub use mana_glyph_and_keyword_explainer::{
    CardExplainerBundle, KEYWORD_GLOSSARY, KEYWORD_GLOSSARY_COUNT, KeywordDomain,
    KeywordReminderEntry, MANA_GLYPH_KANI_HARNESS_COUNT, MAX_EXPLAINED_KEYWORDS,
    MAX_GENERIC_MANA_GLYPH, ManaGlyphDescriptor, ManaSymbolKind, build_card_explainer_bundle,
    capped_keyword_count_pure, collect_bounded_keyword_reminders, generic_mana_pua_pure,
    lookup_keyword_reminder, parse_mana_token, resolve_mana_glyph, tokenize_mana_strip,
};
pub use penacony_bridge::{
    DEFAULT_FALLBACK_VOICE_ID, map_summon_archetype, penacony_asset_inputs,
    penacony_mythic_asset_inputs, penacony_record_to_asset_input,
};
pub use pipeline::{
    CardSidecarDocument, GeneratedCardBundle, SetAssetBuildReport, generate_card_assets_for_inputs,
};
pub use types::{
    CardAssetBuildConfig, CardAssetInput, CardAudioCueKind, MAX_AUDIO_SAMPLE_RATE_HZ,
    MAX_CARD_IMAGE_DIM, MAX_SFX_DURATION_MS, SummonProxyKind, fnv1a_64, resolve_hosiery_preset,
    sanitize_card_id,
};
