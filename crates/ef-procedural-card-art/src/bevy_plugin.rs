//! Opt-in Bevy `0.20.1` plugin exposing a bounded, deterministic `Assets<Image>` cache
//! for procedural RGBA8 card face albedo (`Rgba8UnormSrgb`) and foil metallic/roughness
//! (`Rgba8Unorm`) textures.

use std::collections::{BTreeMap, VecDeque};

use bevy::app::{App, Plugin, TaskPoolPlugin, Update};
use bevy::asset::{AssetApp, AssetPlugin, Assets, Handle, RenderAssetUsages};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::ResMut;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::raster::{
    CardFaceRasterInput, Rgba8Buffer, render_card_face_rgba8, render_card_foil_mr_rgba8,
};

/// Default maximum number of card faces retained in [`CardArtImageCache`].
pub const DEFAULT_CARD_ART_CACHE_CAPACITY: usize = 128;

/// Ordered [`Update`] stages registered by [`ProceduralCardArtBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardArtSystemSet {
    /// Drain queued [`CardArtRenderRequest`] messages and populate `Assets<Image>`.
    ProcessRequests,
}

/// Converts a pure-Rust [`Rgba8Buffer`] into a Bevy `0.20.1` [`Image`] asset.
#[must_use]
pub fn rgba8_buffer_to_bevy_image(buf: Rgba8Buffer, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width: buf.width,
            height: buf.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buf.pixels,
        format,
        RenderAssetUsages::default(),
    )
}

/// Cached Bevy `Image` handles paired with their deterministic FNV-1a pixel digests.
#[derive(Debug, Clone)]
pub struct CachedCardArtHandles {
    /// sRGB albedo card-face texture (`TextureFormat::Rgba8UnormSrgb`).
    pub face_image: Handle<Image>,
    /// Linear foil metallic/roughness texture (`TextureFormat::Rgba8Unorm`, G=roughness, B=metallic).
    pub foil_mr_image: Handle<Image>,
    /// Deterministic FNV-1a 64-bit digest of the card face RGBA8 buffer.
    pub face_digest: u64,
    /// Deterministic FNV-1a 64-bit digest of the foil metallic/roughness RGBA8 buffer.
    pub foil_digest: u64,
}

/// Read-only hit/miss/eviction counters for [`CardArtImageCache`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CardArtCacheStats {
    /// Total requests served from an existing cached handle pair.
    pub cache_hits: u64,
    /// Total requests that rasterized fresh face + foil `Image` assets.
    pub cache_misses: u64,
    /// Current number of cached card-face entries.
    pub entries_cached: usize,
    /// Total entries evicted to stay within `max_entries`.
    pub entries_evicted: u64,
}

/// Request message queued to pre-warm or retrieve cached RGBA8 card-face `Assets<Image>`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CardArtRenderRequest {
    /// Card visual metadata driving deterministic rasterization and cache keying.
    pub input: CardFaceRasterInput,
}

/// Bounded FIFO-evicting `Assets<Image>` cache keyed by [`CardFaceRasterInput::cache_digest`].
#[derive(Resource, Debug)]
pub struct CardArtImageCache {
    max_entries: usize,
    entries: BTreeMap<u64, CachedCardArtHandles>,
    insertion_order: VecDeque<u64>,
    cache_hits: u64,
    cache_misses: u64,
    entries_evicted: u64,
    last_digest: Option<u64>,
}

impl Default for CardArtImageCache {
    fn default() -> Self {
        Self::new(DEFAULT_CARD_ART_CACHE_CAPACITY)
    }
}

impl CardArtImageCache {
    /// Creates an empty cache bounded to at least one entry.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: BTreeMap::new(),
            insertion_order: VecDeque::new(),
            cache_hits: 0,
            cache_misses: 0,
            entries_evicted: 0,
            last_digest: None,
        }
    }

    /// Configured maximum number of cached card entries.
    #[must_use]
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Returns the number of currently cached card entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no card faces are cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the cache digest processed most recently, if any.
    #[must_use]
    pub const fn last_digest(&self) -> Option<u64> {
        self.last_digest
    }

    /// Looks up cached handles by `cache_digest` without mutating stats.
    #[must_use]
    pub fn get(&self, cache_digest: u64) -> Option<&CachedCardArtHandles> {
        self.entries.get(&cache_digest)
    }

    /// Returns cumulative hit, miss, occupancy, and eviction counters.
    #[must_use]
    pub fn stats(&self) -> CardArtCacheStats {
        CardArtCacheStats {
            cache_hits: self.cache_hits,
            cache_misses: self.cache_misses,
            entries_cached: self.entries.len(),
            entries_evicted: self.entries_evicted,
        }
    }

    /// Returns cached RGBA8 face and foil handles for `input`, rasterizing and inserting
    /// fresh Bevy [`Image`] assets on a cache miss (evicting oldest entries past `max_entries`).
    pub fn get_or_insert(
        &mut self,
        images: &mut Assets<Image>,
        input: &CardFaceRasterInput,
    ) -> CachedCardArtHandles {
        let key = input.cache_digest();
        self.last_digest = Some(key);
        if let Some(existing) = self.entries.get(&key) {
            self.cache_hits = self.cache_hits.saturating_add(1);
            return existing.clone();
        }

        while self.entries.len() >= self.max_entries {
            if let Some(oldest_key) = self.insertion_order.pop_front() {
                if let Some(evicted) = self.entries.remove(&oldest_key) {
                    let _ = images.remove(&evicted.face_image);
                    let _ = images.remove(&evicted.foil_mr_image);
                    self.entries_evicted = self.entries_evicted.saturating_add(1);
                }
            } else {
                break;
            }
        }

        let face_buf = render_card_face_rgba8(input);
        let foil_buf = render_card_foil_mr_rgba8(input);
        let face_digest = face_buf.digest_fnv1a();
        let foil_digest = foil_buf.digest_fnv1a();
        let face_image = images.add(rgba8_buffer_to_bevy_image(
            face_buf,
            TextureFormat::Rgba8UnormSrgb,
        ));
        let foil_mr_image = images.add(rgba8_buffer_to_bevy_image(
            foil_buf,
            TextureFormat::Rgba8Unorm,
        ));

        let handles = CachedCardArtHandles {
            face_image,
            foil_mr_image,
            face_digest,
            foil_digest,
        };
        self.entries.insert(key, handles.clone());
        self.insertion_order.push_back(key);
        self.cache_misses = self.cache_misses.saturating_add(1);
        handles
    }

    /// Clears all cached handle entries and removes their backing assets from `images`.
    pub fn clear(&mut self, images: &mut Assets<Image>) {
        for handles in self.entries.values() {
            let _ = images.remove(&handles.face_image);
            let _ = images.remove(&handles.foil_mr_image);
        }
        self.entries.clear();
        self.insertion_order.clear();
        self.last_digest = None;
    }
}

/// Opt-in Bevy `0.20.1` plugin registering [`CardArtImageCache`], `Assets<Image>`, and
/// [`CardArtRenderRequest`] processing for deterministic procedural card face textures.
#[derive(Debug, Clone, Copy)]
pub struct ProceduralCardArtBevyPlugin {
    /// Maximum cached card faces before FIFO eviction triggers.
    pub max_entries: usize,
}

impl Default for ProceduralCardArtBevyPlugin {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_CARD_ART_CACHE_CAPACITY,
        }
    }
}

impl ProceduralCardArtBevyPlugin {
    /// Constructs a plugin configured with a custom cache capacity.
    #[must_use]
    pub const fn with_capacity(max_entries: usize) -> Self {
        Self { max_entries }
    }
}

impl Plugin for ProceduralCardArtBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<CardArtImageCache>() {
            app.insert_resource(CardArtImageCache::new(self.max_entries));
        }

        ensure_image_assets(app);

        app.add_message::<CardArtRenderRequest>().add_systems(
            Update,
            process_card_art_requests.in_set(CardArtSystemSet::ProcessRequests),
        );
    }
}

fn ensure_image_assets(app: &mut App) {
    if app.world().contains_resource::<Assets<Image>>() {
        return;
    }
    if !app.is_plugin_added::<AssetPlugin>() && app.is_plugin_added::<TaskPoolPlugin>() {
        app.add_plugins(AssetPlugin::default());
    }
    if app.is_plugin_added::<AssetPlugin>() {
        app.init_asset::<Image>();
    } else {
        app.init_resource::<Assets<Image>>();
    }
}

fn process_card_art_requests(
    mut requests: MessageReader<CardArtRenderRequest>,
    mut cache: ResMut<CardArtImageCache>,
    mut images: ResMut<Assets<Image>>,
) {
    for req in requests.read() {
        let _ = cache.get_or_insert(&mut images, &req.input);
    }
}
