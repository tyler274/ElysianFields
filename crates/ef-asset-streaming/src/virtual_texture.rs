//! GPU-driven virtual texturing: sparse page tables, deterministic feedback
//! buffer decoding, mip residency bitmask tracking, and anisotropic border-pad
//! validation.

use std::collections::BTreeMap;

use ef_gpu_arena_verifier::range_end_checked;
use serde::{Deserialize, Serialize};

use crate::StreamingError;

/// Minimum border padding (in texels per side) required for 8x/16x anisotropic filtering.
pub const MIN_ANISO_BORDER_PX_8X_16X: u16 = 4;

/// Minimum virtual texture tile dimension in texels.
pub const MIN_TILE_SIZE_PX: u16 = 32;

/// Maximum supported mip levels tracked by [`MipResidencyMask`].
pub const MAX_TRACKED_MIPS: u8 = 16;

/// Number of `u32` words per encoded feedback entry:
/// `[texture_id, packed_mip_tx_ty_hi, tile_y_lo_and_reserved, coverage_px]`.
pub const FEEDBACK_RECORD_WORDS: usize = 3;

/// Virtual page address uniquely identifying a tile inside a mip chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PageKey {
    /// Logical virtual texture identifier.
    pub texture_id: u32,
    /// Mip level (`0` is highest detail).
    pub mip: u8,
    /// Tile X coordinate at `mip`.
    pub tile_x: u16,
    /// Tile Y coordinate at `mip`.
    pub tile_y: u16,
}

impl PageKey {
    /// Construct a new virtual page key.
    #[must_use]
    pub const fn new(texture_id: u32, mip: u8, tile_x: u16, tile_y: u16) -> Self {
        Self {
            texture_id,
            mip,
            tile_x,
            tile_y,
        }
    }
}

/// Generation-tagged handle referencing a physical page slot inside the resident tile pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PhysicalSlot {
    /// Zero-based slot index inside the physical tile pool.
    pub slot_index: u32,
    /// Monotonic generation incremented on every eviction/reuse to catch stale references.
    pub generation: u32,
}

impl PhysicalSlot {
    /// Construct a physical slot handle.
    #[must_use]
    pub const fn new(slot_index: u32, generation: u32) -> Self {
        Self {
            slot_index,
            generation,
        }
    }
}

/// Metadata describing a single virtual texture mip pyramid and tile layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualTextureDesc {
    /// Unique virtual texture identifier.
    pub texture_id: u32,
    /// Base mip-0 width in texels.
    pub width_px: u32,
    /// Base mip-0 height in texels.
    pub height_px: u32,
    /// Total mip count (`1..=MAX_TRACKED_MIPS`).
    pub mip_count: u8,
    /// Unpadded logical tile size in texels (power of two, `>= MIN_TILE_SIZE_PX`).
    pub tile_size_px: u16,
    /// Border padding texels replicated on every side of each physical tile.
    pub border_px: u16,
    /// Bytes per texel in the compressed or uncompressed runtime format.
    pub bytes_per_texel: u16,
    /// Target maximum anisotropic filtering ratio (`1`, `2`, `4`, `8`, or `16`).
    pub max_anisotropy: u8,
}

impl VirtualTextureDesc {
    /// Validate texture geometry, mip count, tile size, and anisotropic border padding.
    pub fn validate(&self) -> Result<(), StreamingError> {
        if self.width_px == 0 || self.height_px == 0 {
            return Err(StreamingError::InvalidTextureConfig {
                reason: "texture dimensions must be non-zero".to_owned(),
            });
        }
        if self.mip_count == 0 || self.mip_count > MAX_TRACKED_MIPS {
            return Err(StreamingError::InvalidTextureConfig {
                reason: format!(
                    "mip_count {} out of supported range 1..={MAX_TRACKED_MIPS}",
                    self.mip_count
                ),
            });
        }
        if self.tile_size_px < MIN_TILE_SIZE_PX || !self.tile_size_px.is_power_of_two() {
            return Err(StreamingError::InvalidTextureConfig {
                reason: format!(
                    "tile_size_px {} must be power of two >= {MIN_TILE_SIZE_PX}",
                    self.tile_size_px
                ),
            });
        }
        if self.bytes_per_texel == 0 {
            return Err(StreamingError::InvalidTextureConfig {
                reason: "bytes_per_texel must be non-zero".to_owned(),
            });
        }
        validate_anisotropic_border(self.max_anisotropy, self.border_px)?;
        let _ = self.padded_tile_bytes()?;
        Ok(())
    }

    /// Physical tile width/height including symmetric border padding on both sides.
    pub fn padded_tile_dim_px(&self) -> Result<u32, StreamingError> {
        let double_border = u32::from(self.border_px).checked_mul(2).ok_or_else(|| {
            StreamingError::ArithmeticOverflow {
                context: "double border padding".to_owned(),
            }
        })?;
        u32::from(self.tile_size_px)
            .checked_add(double_border)
            .ok_or_else(|| StreamingError::ArithmeticOverflow {
                context: "padded tile dimension".to_owned(),
            })
    }

    /// Physical byte size of one padded tile using checked arithmetic.
    pub fn padded_tile_bytes(&self) -> Result<u64, StreamingError> {
        let dim = u64::from(self.padded_tile_dim_px()?);
        let texels = dim
            .checked_mul(dim)
            .ok_or_else(|| StreamingError::ArithmeticOverflow {
                context: "padded tile texel count".to_owned(),
            })?;
        let bytes = texels
            .checked_mul(u64::from(self.bytes_per_texel))
            .ok_or_else(|| StreamingError::ArithmeticOverflow {
                context: "padded tile byte size".to_owned(),
            })?;
        let _ = range_end_checked(0, bytes).ok_or_else(|| StreamingError::ArithmeticOverflow {
            context: "padded tile byte range".to_owned(),
        })?;
        Ok(bytes)
    }

    /// Number of tiles along X and Y at a specific mip level.
    pub fn tiles_at_mip(&self, mip: u8) -> Result<(u16, u16), StreamingError> {
        if self.tile_size_px == 0 {
            return Err(StreamingError::InvalidTextureConfig {
                reason: "tile_size_px must be non-zero".to_owned(),
            });
        }
        if mip >= self.mip_count || mip >= MAX_TRACKED_MIPS {
            return Err(StreamingError::InvalidMipLevel {
                texture_id: self.texture_id,
                mip,
                mip_count: self.mip_count,
            });
        }
        let mip_w = (self.width_px >> mip).max(1);
        let mip_h = (self.height_px >> mip).max(1);
        let tile = u32::from(self.tile_size_px);
        let tiles_x = mip_w.div_ceil(tile);
        let tiles_y = mip_h.div_ceil(tile);
        let tx = u16::try_from(tiles_x).map_err(|_err| StreamingError::ArithmeticOverflow {
            context: "tiles_x exceeds u16".to_owned(),
        })?;
        let ty = u16::try_from(tiles_y).map_err(|_err| StreamingError::ArithmeticOverflow {
            context: "tiles_y exceeds u16".to_owned(),
        })?;
        Ok((tx, ty))
    }

    /// Verify that a [`PageKey`] targets this texture and lies within its mip tile bounds.
    pub fn validate_page(&self, key: PageKey) -> Result<(), StreamingError> {
        if key.texture_id != self.texture_id {
            return Err(StreamingError::InvalidTextureConfig {
                reason: format!(
                    "page texture_id {} does not match descriptor {}",
                    key.texture_id, self.texture_id
                ),
            });
        }
        let (tiles_x, tiles_y) = self.tiles_at_mip(key.mip)?;
        if key.tile_x >= tiles_x || key.tile_y >= tiles_y {
            return Err(StreamingError::TileOutOfBounds {
                texture_id: key.texture_id,
                mip: key.mip,
                tile_x: key.tile_x,
                tile_y: key.tile_y,
                tiles_x,
                tiles_y,
            });
        }
        Ok(())
    }
}

/// Validate anisotropic filtering border padding safety.
///
/// For 8x and 16x anisotropy, hardware taps can reach up to 4 texels past the
/// logical tile boundary, so `border_px >= 4` is strictly enforced.
pub fn validate_anisotropic_border(
    max_anisotropy: u8,
    border_px: u16,
) -> Result<(), StreamingError> {
    if max_anisotropy == 0 || max_anisotropy > 16 || !max_anisotropy.is_power_of_two() {
        return Err(StreamingError::InvalidAnisotropy { max_anisotropy });
    }
    let required_border_px = required_anisotropic_border_px(max_anisotropy);
    if border_px < required_border_px {
        return Err(StreamingError::InsufficientAnisoBorder {
            max_anisotropy,
            border_px,
            required_border_px,
        });
    }
    Ok(())
}

/// Minimum safe border padding in texels per side for a valid anisotropy factor.
#[must_use]
pub const fn required_anisotropic_border_px(max_anisotropy: u8) -> u16 {
    if max_anisotropy >= 8 {
        MIN_ANISO_BORDER_PX_8X_16X
    } else if max_anisotropy >= 4 {
        2
    } else if max_anisotropy >= 2 {
        1
    } else {
        0
    }
}

/// Per-texture mip residency bitmask tracking which mip levels have at least one
/// resident tile (bit `m` corresponds to mip level `m`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MipResidencyMask(u16);

impl MipResidencyMask {
    /// Empty bitmask with no resident mips.
    pub const EMPTY: Self = Self(0);

    /// Construct from a raw `u16` bitmask.
    #[must_use]
    pub const fn from_raw(bits: u16) -> Self {
        Self(bits)
    }

    /// Raw `u16` representation of resident mip bits.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Mark `mip` as resident if within `0..MAX_TRACKED_MIPS`.
    pub fn set(&mut self, mip: u8) {
        if mip < MAX_TRACKED_MIPS {
            self.0 |= 1_u16 << mip;
        }
    }

    /// Clear the residency bit for `mip` if within `0..MAX_TRACKED_MIPS`.
    pub fn clear(&mut self, mip: u8) {
        if mip < MAX_TRACKED_MIPS {
            self.0 &= !(1_u16 << mip);
        }
    }

    /// Return whether `mip` is currently marked resident.
    #[must_use]
    pub const fn is_resident(self, mip: u8) -> bool {
        mip < MAX_TRACKED_MIPS && (self.0 & (1_u16 << mip)) != 0
    }

    /// Return the finest (lowest-index) resident mip level, if any.
    #[must_use]
    pub const fn finest_resident_mip(self) -> Option<u8> {
        if self.0 == 0 {
            None
        } else {
            Some(self.0.trailing_zeros() as u8)
        }
    }

    /// Number of mip levels currently marked resident.
    #[must_use]
    pub const fn resident_count(self) -> u32 {
        self.0.count_ones()
    }
}

/// Decoded feedback request emitted by the GPU visibility/feedback buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackEntry {
    /// Requested virtual page.
    pub page: PageKey,
    /// Aggregated screen-space coverage weight in pixels.
    pub screen_coverage_px: u32,
    /// Number of tiles/pixels in the feedback buffer that requested this page.
    pub hit_count: u32,
}

/// Encode a single feedback entry into [`FEEDBACK_RECORD_WORDS`] `u32` words.
///
/// Layout:
/// - word 0: `texture_id`
/// - word 1: `(mip as u32) << 24 | ((tile_y as u32 & 0xff) << 16) | (tile_x as u32)`
/// - word 2: `((tile_y as u32 >> 8) << 24) | (screen_coverage_px & 0x00ff_ffff)`
#[must_use]
pub const fn encode_feedback_word_triple(
    page: PageKey,
    screen_coverage_px: u32,
) -> [u32; FEEDBACK_RECORD_WORDS] {
    let clamped_cov = if screen_coverage_px > 0x00ff_ffff {
        0x00ff_ffff
    } else {
        screen_coverage_px
    };
    let w0 = page.texture_id;
    let w1 =
        ((page.mip as u32) << 24) | (((page.tile_y as u32) & 0x00ff) << 16) | (page.tile_x as u32);
    let w2 = (((page.tile_y as u32) >> 8) << 24) | clamped_cov;
    [w0, w1, w2]
}

/// Deterministically decode and deduplicate a raw GPU virtual-texturing feedback buffer.
///
/// Multiple hits targeting the same [`PageKey`] are folded deterministically:
/// `hit_count` saturates upward and `screen_coverage_px` retains the maximum observed value.
/// Output ordering is strictly deterministic: highest `screen_coverage_px` first,
/// then lowest `mip` (finest detail) first, then canonical [`PageKey`] ascending.
pub fn decode_feedback_buffer(words: &[u32]) -> Result<Vec<FeedbackEntry>, StreamingError> {
    let (chunks, remainder) = words.as_chunks::<FEEDBACK_RECORD_WORDS>();
    if !remainder.is_empty() {
        return Err(StreamingError::FeedbackBufferMalformed {
            len: words.len(),
            stride: FEEDBACK_RECORD_WORDS,
        });
    }

    let mut merged: BTreeMap<PageKey, FeedbackEntry> = BTreeMap::new();
    for chunk in chunks {
        let texture_id = chunk[0];
        let w1 = chunk[1];
        let w2 = chunk[2];

        let mip = (w1 >> 24) as u8;
        let tile_x = (w1 & 0xffff) as u16;
        let tile_y_lo = (w1 >> 16) & 0x00ff;
        let tile_y_hi = (w2 >> 24) & 0x00ff;
        let tile_y = ((tile_y_hi << 8) | tile_y_lo) as u16;
        let screen_coverage_px = w2 & 0x00ff_ffff;

        if mip >= MAX_TRACKED_MIPS {
            return Err(StreamingError::InvalidMipLevel {
                texture_id,
                mip,
                mip_count: MAX_TRACKED_MIPS,
            });
        }

        let page = PageKey::new(texture_id, mip, tile_x, tile_y);
        merged
            .entry(page)
            .and_modify(|entry| {
                entry.hit_count = entry.hit_count.saturating_add(1);
                entry.screen_coverage_px = entry.screen_coverage_px.max(screen_coverage_px);
            })
            .or_insert(FeedbackEntry {
                page,
                screen_coverage_px,
                hit_count: 1,
            });
    }

    let mut entries: Vec<FeedbackEntry> = merged.into_values().collect();
    entries.sort_by(|a, b| {
        b.screen_coverage_px
            .cmp(&a.screen_coverage_px)
            .then_with(|| a.page.mip.cmp(&b.page.mip))
            .then_with(|| a.page.cmp(&b.page))
    });
    Ok(entries)
}

/// Deterministic sparse virtual page table mapping `(texture_id, mip, tile_x, tile_y)`
/// to an optional [`PhysicalSlot`], with live mip residency bitmask tracking.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparsePageTable {
    descriptors: BTreeMap<u32, VirtualTextureDesc>,
    mappings: BTreeMap<PageKey, PhysicalSlot>,
    mip_masks: BTreeMap<u32, MipResidencyMask>,
    mip_resident_counts: BTreeMap<(u32, u8), u32>,
}

impl SparsePageTable {
    /// Create an empty sparse page table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register and validate a virtual texture descriptor.
    pub fn register_texture(&mut self, desc: VirtualTextureDesc) -> Result<(), StreamingError> {
        desc.validate()?;
        let _ = self.descriptors.insert(desc.texture_id, desc);
        let _ = self.mip_masks.entry(desc.texture_id).or_default();
        Ok(())
    }

    /// Retrieve a registered texture descriptor.
    #[must_use]
    pub fn descriptor(&self, texture_id: u32) -> Option<&VirtualTextureDesc> {
        self.descriptors.get(&texture_id)
    }

    /// Look up the resident [`PhysicalSlot`] for `key`, if mapped.
    #[must_use]
    pub fn lookup(&self, key: PageKey) -> Option<PhysicalSlot> {
        self.mappings.get(&key).copied()
    }

    /// Map a virtual page to a physical slot and update its mip residency bitmask.
    pub fn map_page(&mut self, key: PageKey, slot: PhysicalSlot) -> Result<(), StreamingError> {
        let desc = self.descriptors.get(&key.texture_id).ok_or_else(|| {
            StreamingError::InvalidTextureConfig {
                reason: format!("unregistered texture_id {}", key.texture_id),
            }
        })?;
        desc.validate_page(key)?;

        let previous = self.mappings.insert(key, slot);
        if previous.is_none() {
            let count = self
                .mip_resident_counts
                .entry((key.texture_id, key.mip))
                .or_insert(0);
            *count = count
                .checked_add(1)
                .ok_or_else(|| StreamingError::ArithmeticOverflow {
                    context: "mip resident tile counter".to_owned(),
                })?;
            self.mip_masks
                .entry(key.texture_id)
                .or_default()
                .set(key.mip);
        }
        Ok(())
    }

    /// Unmap a virtual page and clear its mip residency bit if it was the last tile at that mip.
    pub fn unmap_page(&mut self, key: PageKey) -> Option<PhysicalSlot> {
        let removed = self.mappings.remove(&key)?;
        let counter_key = (key.texture_id, key.mip);
        if let Some(count) = self.mip_resident_counts.get_mut(&counter_key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                let _ = self.mip_resident_counts.remove(&counter_key);
                if let Some(mask) = self.mip_masks.get_mut(&key.texture_id) {
                    mask.clear(key.mip);
                }
            }
        }
        Some(removed)
    }

    /// Return the current mip residency bitmask for `texture_id`.
    #[must_use]
    pub fn mip_residency_mask(&self, texture_id: u32) -> MipResidencyMask {
        self.mip_masks.get(&texture_id).copied().unwrap_or_default()
    }

    /// Total number of currently mapped virtual pages across all textures.
    #[must_use]
    pub fn mapped_page_count(&self) -> usize {
        self.mappings.len()
    }

    /// Total number of registered virtual textures.
    #[must_use]
    pub fn texture_count(&self) -> usize {
        self.descriptors.len()
    }

    /// Return all mapped `(PageKey, PhysicalSlot)` entries in deterministic key order.
    #[must_use]
    pub fn entries(&self) -> Vec<(PageKey, PhysicalSlot)> {
        self.mappings.iter().map(|(&k, &v)| (k, v)).collect()
    }
}
