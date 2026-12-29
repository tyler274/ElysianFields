// SPDX-License-Identifier: MIT
//! Deterministic pure-Rust procedural generator for:
//! - Rarity card frames (`Common`, `Uncommon`, `Rare`, `Mythic`, `IntaglioPeak`)
//!   and iridescent foil micro-masks.
//! - Clean-room geometric mana glyphs (`W`, `U`, `B`, `R`, `G`, `C`) and keyword
//!   badges (original geometric emblems, zero copied third-party iconography).
//! - High-contrast kinetic UI overlays (angled slash banners, rotated halftone
//!   dot screens, and jagged panel masks).
//! - Tileable weather textures (`256x256` RGBA8): raindrop/rivulet normal+flow
//!   map, wet cobblestone puddle height/roughness mask, and branching lightning
//!   sprite sheet.
//! - Content-addressed manifest registration into
//!   [`ef_art_pipeline_manifest::LfsManifestV1`] tagged with
//!   [`ProceduralAssetProvenance::ProceduralSynthesis`] and
//!   [`LicenseTier::CleanRoomOriginal`].

use std::collections::BTreeSet;
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;

use ef_art_pipeline_manifest::{
    AssetSlotKind, LfsAssetEntry, LfsManifestV1, LicenseTier, ManifestError, sha256_hex,
};
use serde::{Deserialize, Serialize};

use crate::fnv1a_64;
use crate::model::Rgb8;
use crate::raster::Rgba8Buffer;
use crate::render::escape_xml;

/// Default side length for tileable weather textures and lightning sprite sheets.
pub const WEATHER_TEXTURE_SIZE: u32 = 256;

/// Hard upper bound per dimension for procedural RGBA8 raster buffers.
const MAX_PROCEDURAL_RASTER_DIM: u32 = 1_024;

/// Hard upper bound per dimension for procedural SVG viewBoxes.
const MAX_PROCEDURAL_SVG_DIM: u32 = 4_096;

/// Default width for procedural rarity card frames and foil micro-masks.
pub const RARITY_FRAME_WIDTH: u32 = 160;

/// Default height for procedural rarity card frames and foil micro-masks.
pub const RARITY_FRAME_HEIGHT: u32 = 224;

/// Default size for square rasterized mana glyphs.
pub const MANA_GLYPH_SIZE: u32 = 64;

/// Default width for keyword badge plates.
pub const KEYWORD_BADGE_WIDTH: u32 = 96;

/// Default height for keyword badge plates.
pub const KEYWORD_BADGE_HEIGHT: u32 = 32;

/// Default width for kinetic UI overlays.
pub const DEFAULT_KINETIC_WIDTH: u32 = 256;

/// Default height for kinetic UI overlays.
pub const DEFAULT_KINETIC_HEIGHT: u32 = 128;

/// Column count of the branching lightning sprite sheet grid.
pub const LIGHTNING_SHEET_COLS: u32 = 2;

/// Row count of the branching lightning sprite sheet grid.
pub const LIGHTNING_SHEET_ROWS: u32 = 2;

/// Stable provenance prefix emitted in `prompt_ref_id` for synthesized assets.
pub const PROCEDURAL_SYNTHESIS_PROVENANCE_PREFIX: &str = "procedural_synthesis:";

/// Provenance tag identifying assets synthesized deterministically in pure Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralAssetProvenance {
    /// Clean-room algorithmic synthesis with zero external source media.
    ProceduralSynthesis,
}

impl ProceduralAssetProvenance {
    /// Stable pure-ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProceduralSynthesis => "procedural_synthesis",
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic PRNG, math, and periodic noise utilities
// ---------------------------------------------------------------------------

#[inline]
fn splitmix64(state: &mut u64) -> u64 {
    let mut rng = ef_core::prng::SplitMix64::new(*state);
    let value = rng.next_u64();
    *state = rng.state();
    value
}

#[inline]
fn rand_f32(state: &mut u64) -> f32 {
    ((splitmix64(state) >> 40) as f32) / ((1u32 << 24) as f32)
}

#[inline]
fn clamp01(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

#[inline]
fn to_u8_clamped(v: f32) -> u8 {
    (clamp01(v) * 255.0 + 0.5) as u8
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = clamp01(t);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn smoothstep_range(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return 0.0;
    }
    smoothstep01((x - edge0) / (edge1 - edge0))
}

#[inline]
fn hash2d_periodic(ix: i32, iy: i32, period: i32, seed: u64) -> f32 {
    let p = period.max(1);
    let wx = ix.rem_euclid(p) as u64;
    let wy = iy.rem_euclid(p) as u64;
    let mut s =
        seed ^ wx.wrapping_mul(0x9e37_79b1_85eb_ca87) ^ wy.wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    rand_f32(&mut s)
}

fn tileable_value_noise(u: f32, v: f32, period: i32, seed: u64) -> f32 {
    let p = period.max(1);
    let x = u.rem_euclid(1.0) * p as f32;
    let y = v.rem_euclid(1.0) * p as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = smoothstep01(x - x.floor());
    let fy = smoothstep01(y - y.floor());

    let n00 = hash2d_periodic(ix, iy, p, seed);
    let n10 = hash2d_periodic(ix + 1, iy, p, seed);
    let n01 = hash2d_periodic(ix, iy + 1, p, seed);
    let n11 = hash2d_periodic(ix + 1, iy + 1, p, seed);

    lerp(lerp(n00, n10, fx), lerp(n01, n11, fx), fy)
}

fn tileable_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u64) -> f32 {
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    let mut amp = 0.5f32;
    let mut period = base_period.max(1);
    for oct in 0..octaves {
        let oct_seed = seed.wrapping_add(u64::from(oct).wrapping_mul(0x517c_c1b7_2722_0a95));
        sum += amp * tileable_value_noise(u, v, period, oct_seed);
        norm += amp;
        amp *= 0.5;
        period = period.saturating_mul(2);
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
    let cx = ax + dx * t;
    let cy = ay + dy * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn rounded_rect_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.max(0.0).min(half_w).min(half_h);
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let out_x = qx.max(0.0);
    let out_y = qy.max(0.0);
    (out_x * out_x + out_y * out_y).sqrt() + qx.max(qy).min(0.0) - r
}

fn mix_rgb(a: Rgb8, b: Rgb8, t: f32) -> Rgb8 {
    let k = clamp01(t);
    Rgb8::new(
        (lerp(f32::from(a.r), f32::from(b.r), k) + 0.5) as u8,
        (lerp(f32::from(a.g), f32::from(b.g), k) + 0.5) as u8,
        (lerp(f32::from(a.b), f32::from(b.b), k) + 0.5) as u8,
    )
}

fn draw_line_aa(
    buf: &mut Rgba8Buffer,
    a: (f32, f32),
    b: (f32, f32),
    width: f32,
    color: Rgb8,
    alpha: f32,
) {
    let (ax, ay) = a;
    let (bx, by) = b;
    let half = width.max(0.5) * 0.5 + 1.0;
    let min_x = (ax.min(bx) - half).floor().max(0.0) as i32;
    let max_x = (ax.max(bx) + half)
        .ceil()
        .min(buf.width.saturating_sub(1) as f32) as i32;
    let min_y = (ay.min(by) - half).floor().max(0.0) as i32;
    let max_y = (ay.max(by) + half)
        .ceil()
        .min(buf.height.saturating_sub(1) as f32) as i32;
    let r = width.max(0.5) * 0.5;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = dist_to_segment(x as f32 + 0.5, y as f32 + 0.5, ax, ay, bx, by);
            let cov = smoothstep_range(r + 0.85, r - 0.65, d) * alpha;
            if cov > 0.004 {
                buf.blend_pixel(x, y, color, to_u8_clamped(cov));
            }
        }
    }
}

fn fill_polygon_aa(buf: &mut Rgba8Buffer, verts: &[(f32, f32)], color: Rgb8, alpha: f32) {
    if verts.len() < 3 || alpha <= 0.0 {
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(vx, vy) in verts {
        min_x = min_x.min(vx);
        max_x = max_x.max(vx);
        min_y = min_y.min(vy);
        max_y = max_y.max(vy);
    }
    let x0 = (min_x - 1.0).floor().max(0.0) as i32;
    let x1 = (max_x + 1.0).ceil().min(buf.width.saturating_sub(1) as f32) as i32;
    let y0 = (min_y - 1.0).floor().max(0.0) as i32;
    let y1 = (max_y + 1.0)
        .ceil()
        .min(buf.height.saturating_sub(1) as f32) as i32;

    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let mut inside = false;
            let mut min_dist = f32::INFINITY;
            let mut j = verts.len() - 1;
            for i in 0..verts.len() {
                let (xi, yi) = verts[i];
                let (xj, yj) = verts[j];
                let intersects = ((yi > py) != (yj > py))
                    && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-12) + xi);
                if intersects {
                    inside = !inside;
                }
                min_dist = min_dist.min(dist_to_segment(px, py, xi, yi, xj, yj));
                j = i;
            }
            let signed = if inside { -min_dist } else { min_dist };
            let cov = smoothstep_range(0.75, -0.75, signed) * alpha;
            if cov > 0.004 {
                buf.blend_pixel(x, y, color, to_u8_clamped(cov));
            }
        }
    }
}

fn fill_ring_aa(
    buf: &mut Rgba8Buffer,
    cx: f32,
    cy: f32,
    inner_r: f32,
    outer_r: f32,
    color: Rgb8,
    alpha: f32,
) {
    let x0 = (cx - outer_r - 1.5).floor().max(0.0) as i32;
    let x1 = (cx + outer_r + 1.5)
        .ceil()
        .min(buf.width.saturating_sub(1) as f32) as i32;
    let y0 = (cy - outer_r - 1.5).floor().max(0.0) as i32;
    let y1 = (cy + outer_r + 1.5)
        .ceil()
        .min(buf.height.saturating_sub(1) as f32) as i32;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d = (dx * dx + dy * dy).sqrt();
            let cov_out = smoothstep_range(outer_r + 0.75, outer_r - 0.75, d);
            let cov_in = if inner_r > 0.0 {
                smoothstep_range(inner_r - 0.75, inner_r + 0.75, d)
            } else {
                1.0
            };
            let cov = cov_out * cov_in * alpha;
            if cov > 0.004 {
                buf.blend_pixel(x, y, color, to_u8_clamped(cov));
            }
        }
    }
}

fn regular_polygon(
    cx: f32,
    cy: f32,
    radius: f32,
    sides: usize,
    rotation_rad: f32,
) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity(sides);
    for i in 0..sides {
        let a = rotation_rad + (i as f32) * TAU / (sides as f32);
        pts.push((cx + radius * a.cos(), cy + radius * a.sin()));
    }
    pts
}

// ---------------------------------------------------------------------------
// 1. Rarity card frames + iridescent foil micro-mask
// ---------------------------------------------------------------------------

/// Card rarity tiers controlling frame material, filigree density, and foil sheen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    IntaglioPeak,
}

impl CardRarity {
    /// Complete ordered list of rarity tiers from lowest to highest finish.
    pub const ALL: [Self; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Mythic,
        Self::IntaglioPeak,
    ];

    /// Stable pure-ASCII machine key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Uncommon => "uncommon",
            Self::Rare => "rare",
            Self::Mythic => "mythic",
            Self::IntaglioPeak => "intaglio_peak",
        }
    }

    /// Human-readable pure-ASCII label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Mythic => "Mythic",
            Self::IntaglioPeak => "Intaglio Peak",
        }
    }

    /// Whether this tier carries iridescent foil sheen.
    #[must_use]
    pub const fn has_iridescence(self) -> bool {
        matches!(self, Self::Rare | Self::Mythic | Self::IntaglioPeak)
    }

    /// Base metallic intensity in `[0.0, 1.0]`.
    #[must_use]
    pub const fn foil_intensity(self) -> f32 {
        match self {
            Self::Common => 0.0,
            Self::Uncommon => 0.22,
            Self::Rare => 0.56,
            Self::Mythic => 0.82,
            Self::IntaglioPeak => 1.0,
        }
    }
}

/// Six-tone material palette for a rarity card frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RarityFramePalette {
    pub outer: Rgb8,
    pub inner: Rgb8,
    pub bevel_light: Rgb8,
    pub bevel_dark: Rgb8,
    pub filigree: Rgb8,
    pub foil_tint: Rgb8,
}

/// Returns the canonical clean-room metallic/matte palette for `rarity`.
#[must_use]
pub const fn rarity_frame_palette(rarity: CardRarity) -> RarityFramePalette {
    match rarity {
        CardRarity::Common => RarityFramePalette {
            outer: Rgb8::new(34, 38, 44),
            inner: Rgb8::new(68, 74, 82),
            bevel_light: Rgb8::new(112, 118, 128),
            bevel_dark: Rgb8::new(18, 21, 26),
            filigree: Rgb8::new(138, 144, 152),
            foil_tint: Rgb8::new(150, 155, 162),
        },
        CardRarity::Uncommon => RarityFramePalette {
            outer: Rgb8::new(36, 48, 60),
            inner: Rgb8::new(124, 146, 164),
            bevel_light: Rgb8::new(204, 220, 232),
            bevel_dark: Rgb8::new(20, 28, 38),
            filigree: Rgb8::new(186, 206, 222),
            foil_tint: Rgb8::new(172, 212, 238),
        },
        CardRarity::Rare => RarityFramePalette {
            outer: Rgb8::new(42, 34, 22),
            inner: Rgb8::new(196, 156, 72),
            bevel_light: Rgb8::new(252, 228, 150),
            bevel_dark: Rgb8::new(62, 44, 16),
            filigree: Rgb8::new(244, 204, 108),
            foil_tint: Rgb8::new(255, 224, 128),
        },
        CardRarity::Mythic => RarityFramePalette {
            outer: Rgb8::new(50, 22, 16),
            inner: Rgb8::new(222, 102, 46),
            bevel_light: Rgb8::new(255, 210, 126),
            bevel_dark: Rgb8::new(82, 24, 14),
            filigree: Rgb8::new(255, 152, 74),
            foil_tint: Rgb8::new(255, 168, 96),
        },
        CardRarity::IntaglioPeak => RarityFramePalette {
            outer: Rgb8::new(20, 20, 32),
            inner: Rgb8::new(212, 218, 240),
            bevel_light: Rgb8::new(255, 246, 224),
            bevel_dark: Rgb8::new(36, 30, 58),
            filigree: Rgb8::new(158, 236, 255),
            foil_tint: Rgb8::new(224, 178, 255),
        },
    }
}

/// Renders a deterministic RGBA8 rarity card frame with a transparent inner art
/// window, bevel lighting, corner crests, and tier-specific filigree engraving.
#[must_use]
pub fn render_rarity_card_frame_rgba8(
    rarity: CardRarity,
    width: u32,
    height: u32,
    seed: u64,
) -> Rgba8Buffer {
    let w = width.clamp(16, MAX_PROCEDURAL_RASTER_DIM);
    let h = height.clamp(16, MAX_PROCEDURAL_RASTER_DIM);
    let pal = rarity_frame_palette(rarity);
    let mut buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    let hw = w as f32 * 0.5;
    let hh = h as f32 * 0.5;
    let min_dim = w.min(h) as f32;
    let outer_r = (min_dim * 0.055).max(3.0);
    let frame_thick = (min_dim * 0.085).max(4.0);
    let inner_hw = (hw - frame_thick).max(2.0);
    let inner_hh = (hh - frame_thick).max(2.0);
    let inner_r = (outer_r * 0.55).max(1.5);
    let phase = ((seed & 0xffff) as f32 / 65535.0) * TAU;

    for y in 0..h {
        let py = y as f32 + 0.5 - hh;
        let v = y as f32 / h as f32;
        for x in 0..w {
            let px = x as f32 + 0.5 - hw;
            let u = x as f32 / w as f32;
            let d_outer = rounded_rect_sdf(px, py, hw - 0.5, hh - 0.5, outer_r);
            let d_inner = rounded_rect_sdf(px, py, inner_hw, inner_hh, inner_r);

            if d_outer > 0.75 || d_inner < -0.75 {
                continue;
            }

            let outer_cov = smoothstep_range(0.75, -0.75, d_outer);
            let inner_cov = smoothstep_range(-0.75, 0.75, d_inner);
            let alpha = outer_cov * inner_cov;
            if alpha <= 0.004 {
                continue;
            }

            // Normalized depth across the border band: 0 at outer edge, 1 at inner cutout.
            let t_band = clamp01(-d_outer / frame_thick.max(1.0));
            let base = mix_rgb(pal.outer, pal.inner, smoothstep01(t_band * 1.15));

            // Directional bevel highlight from top-left toward bottom-right.
            let bevel_dir = (-px / hw - py / hh) * 0.5;
            let mut rgb = if bevel_dir >= 0.0 {
                mix_rgb(base, pal.bevel_light, bevel_dir * 0.42)
            } else {
                mix_rgb(base, pal.bevel_dark, (-bevel_dir) * 0.48)
            };

            // Inner trim pinstripe.
            let trim_dist = (d_inner - 1.6).abs();
            let trim = smoothstep_range(1.4, 0.1, trim_dist);
            rgb = mix_rgb(rgb, pal.filigree, trim * 0.85);

            // Tier-specific surface micro-engraving.
            let grain = (tileable_value_noise(u * 4.0, v * 4.0, 16, seed ^ 0x1701) - 0.5) * 0.08;
            let engraving = match rarity {
                CardRarity::Common => grain,
                CardRarity::Uncommon => {
                    grain + 0.12 * ((u * 24.0 + v * 24.0 + phase).sin()).max(0.0)
                }
                CardRarity::Rare => {
                    grain + 0.20 * ((u * 42.0 - v * 28.0 + phase).sin() * 0.5 + 0.5)
                }
                CardRarity::Mythic => {
                    let wave = ((u * 30.0 + phase).sin() * (v * 30.0 - phase).cos()).abs();
                    grain + 0.28 * wave
                }
                CardRarity::IntaglioPeak => {
                    // Fine guilloche lathe rings reminiscent of engraved banknotes.
                    let g1 = ((u * 60.0 + (v * 14.0 + phase).sin() * 1.6) * PI).sin();
                    let g2 = ((v * 60.0 + (u * 14.0 - phase).cos() * 1.6) * PI).sin();
                    grain + 0.34 * ((g1 * g2).abs())
                }
            };
            rgb = mix_rgb(rgb, pal.bevel_light, engraving.max(0.0));
            if engraving < 0.0 {
                rgb = mix_rgb(rgb, pal.bevel_dark, -engraving);
            }

            // Corner diamond crests on Uncommon and above.
            if rarity != CardRarity::Common {
                let cx = px.abs() - (hw - frame_thick * 0.52);
                let cy = py.abs() - (hh - frame_thick * 0.52);
                let diamond = cx.abs() + cy.abs();
                let crest_r = frame_thick
                    * if rarity == CardRarity::IntaglioPeak {
                        0.42
                    } else {
                        0.32
                    };
                let crest = smoothstep_range(crest_r + 0.6, crest_r - 0.6, diamond);
                if crest > 0.0 {
                    let tint = if rarity == CardRarity::IntaglioPeak {
                        pal.foil_tint
                    } else {
                        pal.filigree
                    };
                    rgb = mix_rgb(rgb, tint, crest * 0.9);
                }
            }

            buf.set_pixel(x, y, [rgb.r, rgb.g, rgb.b, to_u8_clamped(alpha)]);
        }
    }

    buf
}

/// Renders a compact, digest-scoped SVG frame for `rarity`.
#[must_use]
pub fn render_rarity_card_frame_svg(
    rarity: CardRarity,
    width: u32,
    height: u32,
    seed: u64,
) -> String {
    let w = width.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let h = height.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let pal = rarity_frame_palette(rarity);
    let pad = (w.min(h) as f32 * 0.085).max(4.0);
    let outer_r = (w.min(h) as f32 * 0.055).max(3.0);
    let inner_r = (outer_r * 0.55).max(1.5);
    let digest = fnv1a_64(&format!("frame:{}:{w}:{h}:{seed}", rarity.key()).into_bytes());
    let id = format!("rf{digest:016x}");
    let outer_hex = pal.outer.hex();
    let inner_hex = pal.inner.hex();
    let light_hex = pal.bevel_light.hex();
    let fil_hex = pal.filigree.hex();
    let foil_hex = pal.foil_tint.hex();

    let mut s = String::with_capacity(1400);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-rarity=\"{}\" data-digest=\"{digest:016x}\">\
<title>{} Card Frame</title>\
<defs>\
<linearGradient id=\"{id}-g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">\
<stop offset=\"0%\" stop-color=\"{light_hex}\"/>\
<stop offset=\"45%\" stop-color=\"{inner_hex}\"/>\
<stop offset=\"100%\" stop-color=\"{outer_hex}\"/>\
</linearGradient>\
<mask id=\"{id}-m\">\
<rect width=\"{w}\" height=\"{h}\" rx=\"{outer_r:.1}\" fill=\"#ffffff\"/>\
<rect x=\"{pad:.1}\" y=\"{pad:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{inner_r:.1}\" fill=\"#000000\"/>\
</mask>\
</defs>\
<rect width=\"{w}\" height=\"{h}\" rx=\"{outer_r:.1}\" fill=\"url(#{id}-g)\" mask=\"url(#{id}-m)\"/>\
<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{inner_r:.1}\" fill=\"none\" stroke=\"{fil_hex}\" stroke-width=\"1.2\"/>",
        rarity.key(),
        escape_xml(rarity.label()),
        w as f32 - pad * 2.0,
        h as f32 - pad * 2.0,
        pad - 1.5,
        pad - 1.5,
        w as f32 - (pad - 1.5) * 2.0,
        h as f32 - (pad - 1.5) * 2.0
    );

    if rarity.has_iridescence() {
        let half_p = pad * 0.5;
        let corners = [
            (half_p, half_p),
            (w as f32 - half_p, half_p),
            (half_p, h as f32 - half_p),
            (w as f32 - half_p, h as f32 - half_p),
        ];
        for (cx, cy) in corners {
            let r = half_p * 0.45;
            let _ = write!(
                s,
                "<polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{foil_hex}\" stroke=\"{light_hex}\" stroke-width=\"0.6\"/>",
                cy - r,
                cx + r,
                cy + r,
                cx - r
            );
        }
    }
    if rarity == CardRarity::IntaglioPeak {
        let _ = write!(
            s,
            "<rect x=\"2\" y=\"2\" width=\"{}\" height=\"{}\" rx=\"{outer_r:.1}\" fill=\"none\" stroke=\"{foil_hex}\" stroke-dasharray=\"3 2\" stroke-width=\"0.8\"/>",
            w.saturating_sub(4),
            h.saturating_sub(4)
        );
    }
    s.push_str("</svg>");
    s
}

/// Renders an iridescent foil micro-mask (`RGBA8`):
/// - `R`: metallic mask strength (`0..=255`)
/// - `G`: diffraction grating phase (`0..=255`)
/// - `B`: micro-facet sparkle / inverted roughness (`0..=255`)
/// - `A`: foil coverage alpha (`0..=255`)
#[must_use]
pub fn render_iridescent_foil_micromask_rgba8(
    rarity: CardRarity,
    width: u32,
    height: u32,
    seed: u64,
) -> Rgba8Buffer {
    let w = width.clamp(8, MAX_PROCEDURAL_RASTER_DIM);
    let h = height.clamp(8, MAX_PROCEDURAL_RASTER_DIM);
    let mut buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    let intensity = rarity.foil_intensity();
    if intensity <= 0.0 {
        return buf;
    }

    let phase = ((seed & 0xffff) as f32 / 65535.0) * TAU;
    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let fbm = tileable_fbm(u, v, 8, 3, seed ^ 0xf011_0001);
            let grating = match rarity {
                CardRarity::Common => 0.0,
                CardRarity::Uncommon => (u * 10.0 + v * 6.0 + fbm * 0.8).rem_euclid(1.0),
                CardRarity::Rare => (u * 18.0 - v * 12.0 + fbm * 1.4).rem_euclid(1.0),
                CardRarity::Mythic => {
                    let diag = (u * 22.0 + v * 22.0 + phase).sin() * 0.5 + 0.5;
                    (diag * 0.65 + fbm * 0.35).clamp(0.0, 1.0)
                }
                CardRarity::IntaglioPeak => {
                    let dx = u - 0.5;
                    let dy = v - 0.5;
                    let radial = (dx * dx + dy * dy).sqrt() * 26.0;
                    let lathe = (radial + (u * 12.0 + phase).sin() * 0.8).sin() * 0.5 + 0.5;
                    (lathe * 0.72 + fbm * 0.28).clamp(0.0, 1.0)
                }
            };
            let spark_noise = tileable_value_noise(u, v, 32, seed ^ 0xf011_0002);
            let sparkle = if spark_noise > (0.94 - intensity * 0.16) {
                ((spark_noise - 0.72) / 0.28).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let metal = (intensity * (0.62 + 0.38 * fbm)).clamp(0.0, 1.0);
            let roughness_inv = (0.35 + 0.45 * intensity + 0.20 * sparkle).clamp(0.0, 1.0);
            let alpha = (intensity * (0.55 + 0.45 * (0.5 + 0.5 * grating))).clamp(0.0, 1.0);
            buf.set_pixel(
                x,
                y,
                [
                    to_u8_clamped(metal),
                    to_u8_clamped(grating),
                    to_u8_clamped(roughness_inv),
                    to_u8_clamped(alpha),
                ],
            );
        }
    }
    buf
}

// ---------------------------------------------------------------------------
// 2. Clean-room geometric mana glyphs (W/U/B/R/G/C) & keyword badges
// ---------------------------------------------------------------------------

/// Six clean-room geometric mana color emblems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaGlyphKind {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaGlyphKind {
    /// Complete ordered list of all 6 mana glyph kinds.
    pub const ALL: [Self; 6] = [
        Self::White,
        Self::Blue,
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Colorless,
    ];

    /// Single-letter canonical mana code (`W`, `U`, `B`, `R`, `G`, `C`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
            Self::Colorless => "C",
        }
    }

    /// Parses a single-letter mana code case-insensitively.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_uppercase().as_str() {
            "W" => Some(Self::White),
            "U" => Some(Self::Blue),
            "B" => Some(Self::Black),
            "R" => Some(Self::Red),
            "G" => Some(Self::Green),
            "C" => Some(Self::Colorless),
            _ => None,
        }
    }

    /// Human-readable pure-ASCII label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::White => "Radiant Order",
            Self::Blue => "Tidal Aether",
            Self::Black => "Eclipse Void",
            Self::Red => "Thermal Surge",
            Self::Green => "Verdant Lattice",
            Self::Colorless => "Neutral Prism",
        }
    }

    /// Clean-room `(disc_bg, bezel_ring, glyph_fg)` color triad.
    #[must_use]
    pub const fn palette(self) -> (Rgb8, Rgb8, Rgb8) {
        match self {
            Self::White => (
                Rgb8::new(244, 236, 206),
                Rgb8::new(152, 132, 82),
                Rgb8::new(66, 52, 24),
            ),
            Self::Blue => (
                Rgb8::new(166, 214, 246),
                Rgb8::new(40, 102, 158),
                Rgb8::new(16, 48, 86),
            ),
            Self::Black => (
                Rgb8::new(56, 48, 68),
                Rgb8::new(146, 128, 174),
                Rgb8::new(224, 214, 240),
            ),
            Self::Red => (
                Rgb8::new(242, 168, 144),
                Rgb8::new(166, 46, 30),
                Rgb8::new(82, 16, 12),
            ),
            Self::Green => (
                Rgb8::new(166, 224, 178),
                Rgb8::new(44, 122, 66),
                Rgb8::new(18, 58, 30),
            ),
            Self::Colorless => (
                Rgb8::new(208, 212, 218),
                Rgb8::new(96, 104, 114),
                Rgb8::new(42, 46, 54),
            ),
        }
    }
}

/// Renders a clean-room geometric mana glyph as a digest-scoped SVG (`size x size`).
#[must_use]
pub fn render_mana_glyph_svg(kind: ManaGlyphKind, size: u32) -> String {
    let sz = size.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let (bg, ring, fg) = kind.palette();
    let digest = fnv1a_64(&format!("mana:{}:{sz}", kind.code()).into_bytes());
    let bg_hex = bg.hex();
    let ring_hex = ring.hex();
    let fg_hex = fg.hex();

    let inner = match kind {
        // 8-point compass star inside octagon.
        ManaGlyphKind::White => {
            "<polygon points=\"50,16 58,40 82,34 62,50 82,66 58,60 50,84 42,60 18,66 38,50 18,34 42,40\" fill=\"{fg}\"/><circle cx=\"50\" cy=\"50\" r=\"8\" fill=\"{bg}\"/>"
        }
        // Concentric wave-chevron triad.
        ManaGlyphKind::Blue => {
            "<polyline points=\"24,42 50,24 76,42\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><polyline points=\"24,60 50,42 76,60\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><line x1=\"32\" y1=\"72\" x2=\"68\" y2=\"72\" stroke=\"{fg}\" stroke-width=\"6\" stroke-linecap=\"round\"/>"
        }
        // Eclipse crescent and plumb needle.
        ManaGlyphKind::Black => {
            "<path d=\"M58,22 A28,28 0 1,0 58,78 A20,24 0 1,1 58,22 Z\" fill=\"{fg}\"/><rect x=\"59\" y=\"20\" width=\"6\" height=\"60\" rx=\"2\" fill=\"{fg}\"/>"
        }
        // Twin interlocking angular flame-chevrons.
        ManaGlyphKind::Red => {
            "<polygon points=\"50,18 76,56 60,56 50,38 40,56 24,56\" fill=\"{fg}\"/><polygon points=\"50,46 68,78 32,78\" fill=\"{fg}\"/>"
        }
        // Stepped hexagonal leaf lattice.
        ManaGlyphKind::Green => {
            "<polygon points=\"50,18 74,34 74,62 50,78 26,62 26,34\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"6\"/><line x1=\"50\" y1=\"20\" x2=\"50\" y2=\"82\" stroke=\"{fg}\" stroke-width=\"6\" stroke-linecap=\"round\"/><polyline points=\"30,48 50,34 70,48\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"5\"/>"
        }
        // Nested hollow isometric octahedron prism.
        ManaGlyphKind::Colorless => {
            "<polygon points=\"50,16 80,50 50,84 20,50\" fill=\"none\" stroke=\"{fg}\" stroke-width=\"7\" stroke-linejoin=\"round\"/><polygon points=\"50,32 64,50 50,68 36,50\" fill=\"{fg}\"/>"
        }
    }
    .replace("{fg}", &fg_hex)
    .replace("{bg}", &bg_hex);

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\" width=\"{sz}\" height=\"{sz}\" data-glyph-kind=\"mana\" data-mana-code=\"{}\" data-digest=\"{digest:016x}\"><title>{} Mana</title><circle cx=\"50\" cy=\"50\" r=\"46\" fill=\"{bg_hex}\" stroke=\"{ring_hex}\" stroke-width=\"6\"/>{inner}</svg>",
        kind.code(),
        escape_xml(kind.label())
    )
}

/// Rasterizes a clean-room geometric mana glyph into a `size x size` RGBA8 buffer.
#[must_use]
pub fn render_mana_glyph_rgba8(kind: ManaGlyphKind, size: u32) -> Rgba8Buffer {
    let sz = size.clamp(16, MAX_PROCEDURAL_RASTER_DIM);
    let (bg, ring, fg) = kind.palette();
    let mut buf = Rgba8Buffer::new(sz, sz, [0, 0, 0, 0]);
    let s = sz as f32 / 100.0;
    let c = 50.0 * s;

    // Backing disc + bezel ring.
    fill_ring_aa(&mut buf, c, c, 0.0, 46.0 * s, bg, 1.0);
    fill_ring_aa(&mut buf, c, c, 43.0 * s, 49.0 * s, ring, 1.0);

    match kind {
        ManaGlyphKind::White => {
            let mut star = Vec::with_capacity(16);
            for i in 0..8 {
                let a = (i as f32) * TAU / 8.0 - PI * 0.5;
                let r = if i % 2 == 0 { 32.0 * s } else { 22.0 * s };
                star.push((c + r * a.cos(), c + r * a.sin()));
                let a_in = a + TAU / 16.0;
                let r_in = 11.0 * s;
                star.push((c + r_in * a_in.cos(), c + r_in * a_in.sin()));
            }
            fill_polygon_aa(&mut buf, &star, fg, 1.0);
            fill_ring_aa(&mut buf, c, c, 0.0, 7.5 * s, bg, 1.0);
        }
        ManaGlyphKind::Blue => {
            draw_line_aa(
                &mut buf,
                (24.0 * s, 44.0 * s),
                (50.0 * s, 25.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (50.0 * s, 25.0 * s),
                (76.0 * s, 44.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (24.0 * s, 62.0 * s),
                (50.0 * s, 43.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (50.0 * s, 43.0 * s),
                (76.0 * s, 62.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (30.0 * s, 74.0 * s),
                (70.0 * s, 74.0 * s),
                5.5 * s,
                fg,
                1.0,
            );
        }
        ManaGlyphKind::Black => {
            fill_ring_aa(&mut buf, 46.0 * s, c, 0.0, 27.0 * s, fg, 1.0);
            fill_ring_aa(&mut buf, 56.0 * s, c, 0.0, 21.0 * s, bg, 1.0);
            draw_line_aa(
                &mut buf,
                (62.0 * s, 20.0 * s),
                (62.0 * s, 80.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
        }
        ManaGlyphKind::Red => {
            let top = [
                (50.0 * s, 18.0 * s),
                (76.0 * s, 56.0 * s),
                (60.0 * s, 56.0 * s),
                (50.0 * s, 38.0 * s),
                (40.0 * s, 56.0 * s),
                (24.0 * s, 56.0 * s),
            ];
            let bot = [
                (50.0 * s, 46.0 * s),
                (68.0 * s, 79.0 * s),
                (32.0 * s, 79.0 * s),
            ];
            fill_polygon_aa(&mut buf, &top, fg, 1.0);
            fill_polygon_aa(&mut buf, &bot, fg, 1.0);
        }
        ManaGlyphKind::Green => {
            let hex = regular_polygon(c, 48.0 * s, 28.0 * s, 6, -PI * 0.5);
            for i in 0..hex.len() {
                draw_line_aa(&mut buf, hex[i], hex[(i + 1) % hex.len()], 5.5 * s, fg, 1.0);
            }
            draw_line_aa(
                &mut buf,
                (50.0 * s, 20.0 * s),
                (50.0 * s, 82.0 * s),
                5.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (30.0 * s, 50.0 * s),
                (50.0 * s, 35.0 * s),
                4.8 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (70.0 * s, 50.0 * s),
                (50.0 * s, 35.0 * s),
                4.8 * s,
                fg,
                1.0,
            );
        }
        ManaGlyphKind::Colorless => {
            let outer = [
                (50.0 * s, 16.0 * s),
                (80.0 * s, 50.0 * s),
                (50.0 * s, 84.0 * s),
                (20.0 * s, 50.0 * s),
            ];
            for i in 0..outer.len() {
                draw_line_aa(
                    &mut buf,
                    outer[i],
                    outer[(i + 1) % outer.len()],
                    6.5 * s,
                    fg,
                    1.0,
                );
            }
            let inner = [
                (50.0 * s, 33.0 * s),
                (63.0 * s, 50.0 * s),
                (50.0 * s, 67.0 * s),
                (37.0 * s, 50.0 * s),
            ];
            fill_polygon_aa(&mut buf, &inner, fg, 1.0);
        }
    }

    buf
}

fn parse_mana_glyph_color(code: &str) -> Option<ManaGlyphKind> {
    match code {
        "W" => Some(ManaGlyphKind::White),
        "U" => Some(ManaGlyphKind::Blue),
        "B" => Some(ManaGlyphKind::Black),
        "R" => Some(ManaGlyphKind::Red),
        "G" => Some(ManaGlyphKind::Green),
        "C" => Some(ManaGlyphKind::Colorless),
        _ => None,
    }
}

fn normalize_mana_token(token: &str) -> String {
    token
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(token.trim())
        .trim()
        .to_ascii_uppercase()
}

/// Renders any MTG mana/action token (`{W}`..`{G}`, `{C}`, `{X}`, `{0}`..`{20}`,
/// `{T}`, `{Q}`, `{S}`, `{E}`, hybrid `{W/U}`..`{G/U}`, Phyrexian `{W/P}`..`{G/P}`)
/// as a crisp, self-contained, digest-scoped offline vector SVG (`size x size`).
#[must_use]
pub fn render_mana_token_svg(token: &str, size: u32) -> String {
    let norm = normalize_mana_token(token);
    if let Some(kind) = parse_mana_glyph_color(&norm) {
        return render_mana_glyph_svg(kind, size);
    }

    let sz = size.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let digest = fnv1a_64(format!("mana_tok:{norm}:{sz}").as_bytes());
    let norm_esc = escape_xml(&norm);

    if let Some((lhs, rhs)) = norm.split_once('/') {
        if rhs == "P"
            && let Some(kind) = parse_mana_glyph_color(lhs)
        {
            let (bg, ring, fg) = kind.palette();
            let (bg_h, ring_h, fg_h) = (bg.hex(), ring.hex(), fg.hex());
            return format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\" width=\"{sz}\" height=\"{sz}\" data-glyph-kind=\"mana_phyrexian\" data-mana-code=\"{norm_esc}\" data-digest=\"{digest:016x}\"><title>Phyrexian {} Mana</title><circle cx=\"50\" cy=\"50\" r=\"46\" fill=\"{bg_h}\" stroke=\"{ring_h}\" stroke-width=\"6\"/><circle cx=\"50\" cy=\"50\" r=\"24\" fill=\"none\" stroke=\"{fg_h}\" stroke-width=\"8\"/><line x1=\"50\" y1=\"12\" x2=\"50\" y2=\"88\" stroke=\"{fg_h}\" stroke-width=\"9\" stroke-linecap=\"round\"/></svg>",
                escape_xml(kind.label())
            );
        }
        if let (Some(a), Some(b)) = (parse_mana_glyph_color(lhs), parse_mana_glyph_color(rhs)) {
            let (bg_a, ring_a, fg_a) = a.palette();
            let (bg_b, ring_b, fg_b) = b.palette();
            return format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\" width=\"{sz}\" height=\"{sz}\" data-glyph-kind=\"mana_hybrid\" data-mana-code=\"{norm_esc}\" data-digest=\"{digest:016x}\"><title>{} or {} Hybrid Mana</title><circle cx=\"50\" cy=\"50\" r=\"46\" fill=\"{}\" stroke=\"{}\" stroke-width=\"6\"/><path d=\"M82.5,17.5 A46,46 0 0,1 17.5,82.5 Z\" fill=\"{}\"/><line x1=\"82.5\" y1=\"17.5\" x2=\"17.5\" y2=\"82.5\" stroke=\"{}\" stroke-width=\"4\" stroke-opacity=\"0.65\"/><circle cx=\"50\" cy=\"50\" r=\"46\" fill=\"none\" stroke=\"{}\" stroke-width=\"6\"/><circle cx=\"34\" cy=\"34\" r=\"10\" fill=\"{}\" opacity=\"0.88\"/><circle cx=\"66\" cy=\"66\" r=\"10\" fill=\"{}\" opacity=\"0.88\"/></svg>",
                escape_xml(a.label()),
                escape_xml(b.label()),
                bg_a.hex(),
                ring_a.hex(),
                bg_b.hex(),
                ring_b.hex(),
                ring_a.hex(),
                fg_a.hex(),
                fg_b.hex(),
            );
        }
    }

    let (bg, ring, fg) = (
        Rgb8::new(212, 210, 206),
        Rgb8::new(98, 96, 94),
        Rgb8::new(28, 26, 30),
    );
    let (bg_h, ring_h, fg_h) = (bg.hex(), ring.hex(), fg.hex());
    let inner = match norm.as_str() {
        "T" => format!(
            "<path d=\"M28,60 A24,24 0 1,1 72,44\" fill=\"none\" stroke=\"{fg_h}\" stroke-width=\"9\" stroke-linecap=\"round\"/><polygon points=\"78,56 58,42 80,34\" fill=\"{fg_h}\"/>"
        ),
        "Q" => format!(
            "<path d=\"M72,60 A24,24 0 1,0 28,44\" fill=\"none\" stroke=\"{fg_h}\" stroke-width=\"9\" stroke-linecap=\"round\"/><polygon points=\"22,56 42,42 20,34\" fill=\"{fg_h}\"/>"
        ),
        "S" => format!(
            "<line x1=\"50\" y1=\"16\" x2=\"50\" y2=\"84\" stroke=\"{fg_h}\" stroke-width=\"7\" stroke-linecap=\"round\"/><line x1=\"21\" y1=\"33\" x2=\"79\" y2=\"67\" stroke=\"{fg_h}\" stroke-width=\"7\" stroke-linecap=\"round\"/><line x1=\"79\" y1=\"33\" x2=\"21\" y2=\"67\" stroke=\"{fg_h}\" stroke-width=\"7\" stroke-linecap=\"round\"/><circle cx=\"50\" cy=\"50\" r=\"9\" fill=\"{bg_h}\" stroke=\"{fg_h}\" stroke-width=\"5\"/>"
        ),
        "E" => format!("<polygon points=\"58,14 26,56 47,56 40,86 74,44 53,44\" fill=\"{fg_h}\"/>"),
        _ => {
            let fs = match norm.len() {
                1 => 56,
                2 => 44,
                _ => 28,
            };
            format!(
                "<text x=\"50\" y=\"52\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-weight=\"800\" font-size=\"{fs}\" fill=\"{fg_h}\">{norm_esc}</text>"
            )
        }
    };

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\" width=\"{sz}\" height=\"{sz}\" data-glyph-kind=\"mana_token\" data-mana-code=\"{norm_esc}\" data-digest=\"{digest:016x}\"><title>{norm_esc} Symbol</title><circle cx=\"50\" cy=\"50\" r=\"46\" fill=\"{bg_h}\" stroke=\"{ring_h}\" stroke-width=\"6\"/>{inner}</svg>"
    )
}

/// Rasterizes any MTG mana/action token into a `size x size` RGBA8 buffer.
#[must_use]
pub fn render_mana_token_rgba8(token: &str, size: u32) -> Rgba8Buffer {
    let norm = normalize_mana_token(token);
    if let Some(kind) = parse_mana_glyph_color(&norm) {
        return render_mana_glyph_rgba8(kind, size);
    }

    let sz = size.clamp(16, MAX_PROCEDURAL_RASTER_DIM);
    let mut buf = Rgba8Buffer::new(sz, sz, [0, 0, 0, 0]);
    let s = sz as f32 / 100.0;
    let c = 50.0 * s;

    if let Some((lhs, rhs)) = norm.split_once('/') {
        if rhs == "P"
            && let Some(kind) = parse_mana_glyph_color(lhs)
        {
            let (bg, ring, fg) = kind.palette();
            fill_ring_aa(&mut buf, c, c, 0.0, 46.0 * s, bg, 1.0);
            fill_ring_aa(&mut buf, c, c, 43.0 * s, 49.0 * s, ring, 1.0);
            fill_ring_aa(&mut buf, c, c, 20.0 * s, 28.0 * s, fg, 1.0);
            draw_line_aa(
                &mut buf,
                (50.0 * s, 12.0 * s),
                (50.0 * s, 88.0 * s),
                8.5 * s,
                fg,
                1.0,
            );
            return buf;
        }
        if let (Some(a), Some(b)) = (parse_mana_glyph_color(lhs), parse_mana_glyph_color(rhs)) {
            let (bg_a, ring_a, fg_a) = a.palette();
            let (bg_b, _ring_b, fg_b) = b.palette();
            let r_lim = 46.0 * s;
            for py in 0..sz {
                for px in 0..sz {
                    let dx = (px as f32 + 0.5) - c;
                    let dy = (py as f32 + 0.5) - c;
                    if dx * dx + dy * dy <= r_lim * r_lim {
                        let col = if dx + dy <= 0.0 { bg_a } else { bg_b };
                        buf.set_pixel(px, py, [col.r, col.g, col.b, 255]);
                    }
                }
            }
            draw_line_aa(
                &mut buf,
                (82.5 * s, 17.5 * s),
                (17.5 * s, 82.5 * s),
                3.5 * s,
                ring_a,
                0.7,
            );
            fill_ring_aa(&mut buf, c, c, 43.0 * s, 49.0 * s, ring_a, 1.0);
            fill_ring_aa(&mut buf, 34.0 * s, 34.0 * s, 0.0, 9.5 * s, fg_a, 0.88);
            fill_ring_aa(&mut buf, 66.0 * s, 66.0 * s, 0.0, 9.5 * s, fg_b, 0.88);
            return buf;
        }
    }

    let (bg, ring, fg) = (
        Rgb8::new(212, 210, 206),
        Rgb8::new(98, 96, 94),
        Rgb8::new(28, 26, 30),
    );
    fill_ring_aa(&mut buf, c, c, 0.0, 46.0 * s, bg, 1.0);
    fill_ring_aa(&mut buf, c, c, 43.0 * s, 49.0 * s, ring, 1.0);
    match norm.as_str() {
        "S" => {
            draw_line_aa(
                &mut buf,
                (50.0 * s, 18.0 * s),
                (50.0 * s, 82.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (22.0 * s, 34.0 * s),
                (78.0 * s, 66.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (78.0 * s, 34.0 * s),
                (22.0 * s, 66.0 * s),
                6.5 * s,
                fg,
                1.0,
            );
            fill_ring_aa(&mut buf, c, c, 0.0, 7.5 * s, bg, 1.0);
        }
        "E" => {
            let bolt = [
                (58.0 * s, 14.0 * s),
                (26.0 * s, 56.0 * s),
                (47.0 * s, 56.0 * s),
                (40.0 * s, 86.0 * s),
                (74.0 * s, 44.0 * s),
                (53.0 * s, 44.0 * s),
            ];
            fill_polygon_aa(&mut buf, &bolt, fg, 1.0);
        }
        "T" | "Q" => {
            let sign = if norm == "T" { 1.0 } else { -1.0 };
            fill_ring_aa(&mut buf, c, c, 19.0 * s, 27.0 * s, fg, 1.0);
            fill_ring_aa(
                &mut buf,
                c - sign * 18.0 * s,
                c + 14.0 * s,
                0.0,
                13.0 * s,
                bg,
                1.0,
            );
            let tip = [
                (c + sign * 28.0 * s, 56.0 * s),
                (c + sign * 8.0 * s, 42.0 * s),
                (c + sign * 30.0 * s, 34.0 * s),
            ];
            fill_polygon_aa(&mut buf, &tip, fg, 1.0);
        }
        _ => {
            // Crisp beveled inner pip ring for generic/variable numeric tokens.
            fill_ring_aa(&mut buf, c, c, 32.0 * s, 36.0 * s, ring, 0.45);
            let seed = fnv1a_64(norm.as_bytes());
            let r_core = 8.0 + ((seed % 7) as f32) * 1.4;
            fill_ring_aa(&mut buf, c, c, 0.0, r_core * s, fg, 0.72);
        }
    }

    buf
}

/// Core keyword badges rendered with clean-room chamfered geometric iconography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywordBadgeKind {
    Flying,
    Vigilance,
    Lifelink,
    Deathtouch,
    Trample,
    Haste,
    Hexproof,
    Ward,
}

impl KeywordBadgeKind {
    /// Complete ordered list of all 8 keyword badges.
    pub const ALL: [Self; 8] = [
        Self::Flying,
        Self::Vigilance,
        Self::Lifelink,
        Self::Deathtouch,
        Self::Trample,
        Self::Haste,
        Self::Hexproof,
        Self::Ward,
    ];

    /// Stable pure-ASCII machine key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Flying => "flying",
            Self::Vigilance => "vigilance",
            Self::Lifelink => "lifelink",
            Self::Deathtouch => "deathtouch",
            Self::Trample => "trample",
            Self::Haste => "haste",
            Self::Hexproof => "hexproof",
            Self::Ward => "ward",
        }
    }

    /// Display label (pure ASCII).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Flying => "Flying",
            Self::Vigilance => "Vigilance",
            Self::Lifelink => "Lifelink",
            Self::Deathtouch => "Deathtouch",
            Self::Trample => "Trample",
            Self::Haste => "Haste",
            Self::Hexproof => "Hexproof",
            Self::Ward => "Ward",
        }
    }

    /// Short uppercase tag (pure ASCII).
    #[must_use]
    pub const fn short_tag(self) -> &'static str {
        match self {
            Self::Flying => "FLY",
            Self::Vigilance => "VIG",
            Self::Lifelink => "LFK",
            Self::Deathtouch => "DTH",
            Self::Trample => "TRM",
            Self::Haste => "HST",
            Self::Hexproof => "HXP",
            Self::Ward => "WRD",
        }
    }

    /// Clean-room `(plate_bg, accent, glyph_fg)` color triad.
    #[must_use]
    pub const fn palette(self) -> (Rgb8, Rgb8, Rgb8) {
        match self {
            Self::Flying => (
                Rgb8::new(22, 42, 68),
                Rgb8::new(118, 206, 255),
                Rgb8::new(236, 248, 255),
            ),
            Self::Vigilance => (
                Rgb8::new(56, 46, 20),
                Rgb8::new(242, 208, 108),
                Rgb8::new(255, 248, 224),
            ),
            Self::Lifelink => (
                Rgb8::new(62, 24, 38),
                Rgb8::new(246, 132, 168),
                Rgb8::new(255, 236, 242),
            ),
            Self::Deathtouch => (
                Rgb8::new(24, 42, 28),
                Rgb8::new(118, 228, 102),
                Rgb8::new(228, 255, 222),
            ),
            Self::Trample => (
                Rgb8::new(54, 30, 18),
                Rgb8::new(244, 146, 68),
                Rgb8::new(255, 240, 220),
            ),
            Self::Haste => (
                Rgb8::new(68, 20, 20),
                Rgb8::new(255, 96, 82),
                Rgb8::new(255, 236, 232),
            ),
            Self::Hexproof => (
                Rgb8::new(20, 50, 56),
                Rgb8::new(82, 228, 214),
                Rgb8::new(228, 255, 252),
            ),
            Self::Ward => (
                Rgb8::new(36, 28, 62),
                Rgb8::new(178, 146, 255),
                Rgb8::new(242, 236, 255),
            ),
        }
    }
}

/// Renders a clean-room chamfered SVG badge for `kind`.
#[must_use]
pub fn render_keyword_badge_svg(kind: KeywordBadgeKind, width: u32, height: u32) -> String {
    let w = width.clamp(48, MAX_PROCEDURAL_SVG_DIM);
    let h = height.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let (bg, acc, fg) = kind.palette();
    let digest = fnv1a_64(&format!("kw:{}:{w}:{h}", kind.key()).into_bytes());
    let bg_hex = bg.hex();
    let acc_hex = acc.hex();
    let fg_hex = fg.hex();

    let icon = match kind {
        KeywordBadgeKind::Flying => "<polyline points=\"7,20 16,10 25,20\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.4\" stroke-linecap=\"round\"/>",
        KeywordBadgeKind::Vigilance => "<polygon points=\"16,8 25,16 16,24 7,16\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.2\"/><circle cx=\"16\" cy=\"16\" r=\"2.8\" fill=\"{a}\"/>",
        KeywordBadgeKind::Lifelink => "<polyline points=\"6,16 12,16 15,9 18,23 21,16 26,16\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.2\" stroke-linejoin=\"round\"/>",
        KeywordBadgeKind::Deathtouch => "<polygon points=\"9,9 23,9 16,24\" fill=\"{a}\"/>",
        KeywordBadgeKind::Trample => "<polygon points=\"7,23 11,10 15,23\" fill=\"{a}\"/><polygon points=\"17,23 21,10 25,23\" fill=\"{a}\"/>",
        KeywordBadgeKind::Haste => "<polyline points=\"18,7 11,17 17,17 14,25\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.4\" stroke-linejoin=\"round\"/>",
        KeywordBadgeKind::Hexproof => "<polygon points=\"16,7 24,11.5 24,20.5 16,25 8,20.5 8,11.5\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.2\"/>",
        KeywordBadgeKind::Ward => "<circle cx=\"16\" cy=\"16\" r=\"8\" fill=\"none\" stroke=\"{a}\" stroke-width=\"2.2\"/><circle cx=\"16\" cy=\"16\" r=\"3.5\" fill=\"{a}\"/>",
    }
    .replace("{a}", &acc_hex);

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 96 32\" width=\"{w}\" height=\"{h}\" data-badge-kind=\"keyword\" data-keyword=\"{}\" data-digest=\"{digest:016x}\"><title>{}</title><polygon points=\"6,2 90,2 94,8 94,24 90,30 6,30 2,24 2,8\" fill=\"{bg_hex}\" stroke=\"{acc_hex}\" stroke-width=\"2\"/>{icon}<text x=\"34\" y=\"21\" font-family=\"monospace\" font-size=\"13\" font-weight=\"700\" fill=\"{fg_hex}\">{}</text></svg>",
        kind.key(),
        escape_xml(kind.label()),
        kind.short_tag()
    )
}

/// Rasterizes a clean-room keyword badge into a `width x height` RGBA8 buffer.
#[must_use]
pub fn render_keyword_badge_rgba8(kind: KeywordBadgeKind, width: u32, height: u32) -> Rgba8Buffer {
    let w = width.clamp(24, MAX_PROCEDURAL_RASTER_DIM);
    let h = height.clamp(12, MAX_PROCEDURAL_RASTER_DIM);
    let (bg, acc, fg) = kind.palette();
    let mut buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    let sx = w as f32 / 96.0;
    let sy = h as f32 / 32.0;

    let chamfer = [
        (6.0 * sx, 2.0 * sy),
        (90.0 * sx, 2.0 * sy),
        (94.0 * sx, 8.0 * sy),
        (94.0 * sx, 24.0 * sy),
        (90.0 * sx, 30.0 * sy),
        (6.0 * sx, 30.0 * sy),
        (2.0 * sx, 24.0 * sy),
        (2.0 * sx, 8.0 * sy),
    ];
    fill_polygon_aa(&mut buf, &chamfer, bg, 1.0);
    for i in 0..chamfer.len() {
        draw_line_aa(
            &mut buf,
            chamfer[i],
            chamfer[(i + 1) % chamfer.len()],
            1.8 * sy.min(sx),
            acc,
            1.0,
        );
    }

    // Left geometric emblem.
    let s = sx.min(sy);
    match kind {
        KeywordBadgeKind::Flying => {
            draw_line_aa(
                &mut buf,
                (7.0 * sx, 21.0 * sy),
                (16.0 * sx, 9.0 * sy),
                2.2 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (16.0 * sx, 9.0 * sy),
                (25.0 * sx, 21.0 * sy),
                2.2 * s,
                acc,
                1.0,
            );
        }
        KeywordBadgeKind::Vigilance => {
            let d = [
                (16.0 * sx, 8.0 * sy),
                (25.0 * sx, 16.0 * sy),
                (16.0 * sx, 24.0 * sy),
                (7.0 * sx, 16.0 * sy),
            ];
            for i in 0..4 {
                draw_line_aa(&mut buf, d[i], d[(i + 1) % 4], 2.0 * s, acc, 1.0);
            }
            fill_ring_aa(&mut buf, 16.0 * sx, 16.0 * sy, 0.0, 2.8 * s, acc, 1.0);
        }
        KeywordBadgeKind::Lifelink => {
            draw_line_aa(
                &mut buf,
                (6.0 * sx, 16.0 * sy),
                (12.0 * sx, 16.0 * sy),
                2.0 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (12.0 * sx, 16.0 * sy),
                (15.0 * sx, 8.0 * sy),
                2.0 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (15.0 * sx, 8.0 * sy),
                (18.0 * sx, 24.0 * sy),
                2.0 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (18.0 * sx, 24.0 * sy),
                (21.0 * sx, 16.0 * sy),
                2.0 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (21.0 * sx, 16.0 * sy),
                (26.0 * sx, 16.0 * sy),
                2.0 * s,
                acc,
                1.0,
            );
        }
        KeywordBadgeKind::Deathtouch => {
            let tri = [
                (9.0 * sx, 9.0 * sy),
                (23.0 * sx, 9.0 * sy),
                (16.0 * sx, 24.0 * sy),
            ];
            fill_polygon_aa(&mut buf, &tri, acc, 1.0);
        }
        KeywordBadgeKind::Trample => {
            let t1 = [
                (7.0 * sx, 23.0 * sy),
                (11.5 * sx, 9.0 * sy),
                (15.5 * sx, 23.0 * sy),
            ];
            let t2 = [
                (16.5 * sx, 23.0 * sy),
                (20.5 * sx, 9.0 * sy),
                (25.0 * sx, 23.0 * sy),
            ];
            fill_polygon_aa(&mut buf, &t1, acc, 1.0);
            fill_polygon_aa(&mut buf, &t2, acc, 1.0);
        }
        KeywordBadgeKind::Haste => {
            draw_line_aa(
                &mut buf,
                (18.0 * sx, 7.0 * sy),
                (11.0 * sx, 17.0 * sy),
                2.3 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (11.0 * sx, 17.0 * sy),
                (17.0 * sx, 17.0 * sy),
                2.3 * s,
                acc,
                1.0,
            );
            draw_line_aa(
                &mut buf,
                (17.0 * sx, 17.0 * sy),
                (13.0 * sx, 25.0 * sy),
                2.3 * s,
                acc,
                1.0,
            );
        }
        KeywordBadgeKind::Hexproof => {
            let hex = regular_polygon(16.0 * sx, 16.0 * sy, 8.2 * s, 6, -PI * 0.5);
            for i in 0..6 {
                draw_line_aa(&mut buf, hex[i], hex[(i + 1) % 6], 2.0 * s, acc, 1.0);
            }
        }
        KeywordBadgeKind::Ward => {
            fill_ring_aa(&mut buf, 16.0 * sx, 16.0 * sy, 5.8 * s, 8.4 * s, acc, 1.0);
            fill_ring_aa(&mut buf, 16.0 * sx, 16.0 * sy, 0.0, 3.3 * s, acc, 1.0);
        }
    }

    // Abstract geometric speed-bar signature on the right half representing the badge tag.
    let tag_bytes = kind.short_tag().as_bytes();
    for (idx, &b) in tag_bytes.iter().enumerate() {
        let bx = (36.0 + idx as f32 * 18.0) * sx;
        let top_w = (8.0 + f32::from(b % 5)) * sx;
        draw_line_aa(
            &mut buf,
            (bx, 12.0 * sy),
            (bx + top_w, 12.0 * sy),
            2.6 * s,
            fg,
            0.95,
        );
        let bot_w = (6.0 + f32::from((b / 3) % 7)) * sx;
        draw_line_aa(
            &mut buf,
            (bx, 20.0 * sy),
            (bx + bot_w, 20.0 * sy),
            2.6 * s,
            fg,
            0.78,
        );
    }

    buf
}

// ---------------------------------------------------------------------------
// 3. Persona 5 / ZZZ kinetic UI overlays
// ---------------------------------------------------------------------------

/// Configuration for angled kinetic slash banners.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KineticSlashConfig {
    pub width: u32,
    pub height: u32,
    pub angle_deg: f32,
    pub primary: Rgb8,
    pub accent: Rgb8,
    pub stripe_count: u32,
    pub seed: u64,
}

impl Default for KineticSlashConfig {
    fn default() -> Self {
        Self {
            width: DEFAULT_KINETIC_WIDTH,
            height: DEFAULT_KINETIC_HEIGHT,
            angle_deg: -16.0,
            primary: Rgb8::new(226, 26, 42),
            accent: Rgb8::new(248, 244, 232),
            stripe_count: 4,
            seed: 0x0505_2220,
        }
    }
}

/// Renders an angled high-contrast kinetic slash banner (`RGBA8`).
#[must_use]
pub fn render_kinetic_slash_banner_rgba8(config: &KineticSlashConfig) -> Rgba8Buffer {
    let w = config.width.clamp(16, 1_024);
    let h = config.height.clamp(16, 1_024);
    let mut buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    let safe_deg = if config.angle_deg.is_finite() {
        config.angle_deg.clamp(-75.0, 75.0)
    } else {
        0.0
    };
    let angle = safe_deg * PI / 180.0;
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_h = h as f32;
    let mut rng = config.seed ^ 0x51a5_51a5;
    let jitter = (rand_f32(&mut rng) - 0.5) * 0.08;
    let main_half = max_h * (0.28 + jitter);
    let stripes = config.stripe_count.max(1);

    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let rx = dx * cos_a - dy * sin_a;
            let ry = dx * sin_a + dy * cos_a;

            // Slight wedge taper for kinetic forward momentum.
            let taper = 1.0 + (rx / (w as f32 * 0.5)).clamp(-1.0, 1.0) * 0.14;
            let abs_ry = ry.abs();
            let band_half = main_half * taper;
            let main_cov = smoothstep_range(band_half + 1.2, band_half - 1.2, abs_ry);

            // Sharp outer accent trim ribbon.
            let trim_d = (abs_ry - (band_half + 5.0)).abs();
            let trim_cov = smoothstep_range(3.2, 0.8, trim_d);

            // Angled speed-line cutouts inside the main band.
            let stripe_pos =
                ((ry + max_h) / max_h * stripes as f32 * 2.1 + rx * 0.008).rem_euclid(1.0);
            let is_cut = stripe_pos > 0.86 && rx.abs() > w as f32 * 0.22;

            if main_cov > 0.01 && !is_cut {
                let ink = if trim_cov > 0.55 {
                    config.accent
                } else {
                    config.primary
                };
                buf.set_pixel(x, y, [ink.r, ink.g, ink.b, to_u8_clamped(main_cov)]);
            } else if trim_cov > 0.01 {
                buf.set_pixel(
                    x,
                    y,
                    [
                        config.accent.r,
                        config.accent.g,
                        config.accent.b,
                        to_u8_clamped(trim_cov),
                    ],
                );
            }
        }
    }
    buf
}

/// Renders an angled kinetic slash banner as a compact SVG.
#[must_use]
pub fn render_kinetic_slash_banner_svg(config: &KineticSlashConfig) -> String {
    let w = config.width.clamp(16, 4_096);
    let h = config.height.clamp(16, 4_096);
    let deg = if config.angle_deg.is_finite() {
        config.angle_deg.clamp(-75.0, 75.0)
    } else {
        0.0
    };
    let digest = fnv1a_64(&format!("slash:{w}:{h}:{deg:.1}:{}", config.seed).into_bytes());
    let p_hex = config.primary.hex();
    let a_hex = config.accent.hex();
    let cy = h as f32 * 0.5;
    let bh = h as f32 * 0.44;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-overlay=\"kinetic_slash\" data-digest=\"{digest:016x}\"><title>Kinetic Slash Banner</title><g transform=\"rotate({deg:.1} {:.1} {cy:.1})\"><polygon points=\"-24,{:.1} {},{:.1} {},{:.1} -24,{:.1}\" fill=\"{p_hex}\"/><rect x=\"-24\" y=\"{:.1}\" width=\"{}\" height=\"4\" fill=\"{a_hex}\"/><rect x=\"-24\" y=\"{:.1}\" width=\"{}\" height=\"4\" fill=\"{a_hex}\"/></g></svg>",
        w as f32 * 0.5,
        cy - bh * 0.5,
        w + 24,
        cy - bh * 0.62,
        w + 24,
        cy + bh * 0.62,
        cy + bh * 0.5,
        cy - bh * 0.5 - 7.0,
        w + 48,
        cy + bh * 0.5 + 3.0,
        w + 48
    )
}

/// Modulation gradient used by halftone dot screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HalftoneGradient {
    LeftToRight,
    TopToBottom,
    Diagonal,
    Radial,
}

/// Configuration for rotated halftone dot screens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HalftoneConfig {
    pub width: u32,
    pub height: u32,
    pub cell_size: u32,
    pub angle_deg: f32,
    pub ink: Rgb8,
    pub paper: Rgb8,
    pub gradient: HalftoneGradient,
    pub seed: u64,
}

impl Default for HalftoneConfig {
    fn default() -> Self {
        Self {
            width: DEFAULT_KINETIC_WIDTH,
            height: DEFAULT_KINETIC_HEIGHT,
            cell_size: 10,
            angle_deg: 28.0,
            ink: Rgb8::new(16, 16, 20),
            paper: Rgb8::new(244, 240, 224),
            gradient: HalftoneGradient::Diagonal,
            seed: 0x0505_2221,
        }
    }
}

fn halftone_density(config: &HalftoneConfig, u: f32, v: f32) -> f32 {
    let raw = match config.gradient {
        HalftoneGradient::LeftToRight => u,
        HalftoneGradient::TopToBottom => v,
        HalftoneGradient::Diagonal => (u + v) * 0.5,
        HalftoneGradient::Radial => {
            let dx = u - 0.5;
            let dy = v - 0.5;
            ((dx * dx + dy * dy).sqrt() * 1.45).clamp(0.0, 1.0)
        }
    };
    clamp01(raw)
}

/// Renders a rotated comic halftone dot screen (`RGBA8`).
#[must_use]
pub fn render_halftone_dot_screen_rgba8(config: &HalftoneConfig) -> Rgba8Buffer {
    let w = config.width.clamp(16, 1_024);
    let h = config.height.clamp(16, 1_024);
    let cell = config.cell_size.max(4) as f32;
    let safe_deg = if config.angle_deg.is_finite() {
        config.angle_deg
    } else {
        0.0
    };
    let angle = safe_deg * PI / 180.0;
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let mut buf = Rgba8Buffer::new(w, h, [config.paper.r, config.paper.g, config.paper.b, 255]);

    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let rx = (px * cos_a - py * sin_a) / cell;
            let ry = (px * sin_a + py * cos_a) / cell;
            let fx = rx.rem_euclid(1.0) - 0.5;
            let fy = ry.rem_euclid(1.0) - 0.5;
            let dist = (fx * fx + fy * fy).sqrt();
            let density = halftone_density(config, u, v);
            let dot_r = 0.08 + 0.44 * density.sqrt();
            let cov = smoothstep_range(dot_r + 0.07, dot_r - 0.07, dist);
            if cov > 0.004 {
                let rgb = mix_rgb(config.paper, config.ink, cov);
                buf.set_pixel(x, y, [rgb.r, rgb.g, rgb.b, 255]);
            }
        }
    }
    buf
}

/// Renders a compact SVG halftone dot screen using rotated circles.
#[must_use]
pub fn render_halftone_dot_screen_svg(config: &HalftoneConfig) -> String {
    let w = config.width.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let h = config.height.clamp(16, MAX_PROCEDURAL_SVG_DIM);
    let cell = config.cell_size.max(8);
    let digest = fnv1a_64(&format!("ht:{w}:{h}:{cell}:{}", config.seed).into_bytes());
    let ink_hex = config.ink.hex();
    let paper_hex = config.paper.hex();
    let mut s = String::with_capacity(2048);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-overlay=\"halftone_screen\" data-digest=\"{digest:016x}\"><title>Halftone Dot Screen</title><rect width=\"{w}\" height=\"{h}\" fill=\"{paper_hex}\"/>"
    );
    let step = cell.max(16);
    let mut y = step / 2;
    while y < h {
        let v = y as f32 / h as f32;
        let mut x = step / 2;
        while x < w {
            let u = x as f32 / w as f32;
            let r = (step as f32) * (0.09 + 0.36 * halftone_density(config, u, v).sqrt());
            let _ = write!(
                s,
                "<circle cx=\"{x}\" cy=\"{y}\" r=\"{r:.1}\" fill=\"{ink_hex}\"/>"
            );
            x += step;
        }
        y += step;
    }
    s.push_str("</svg>");
    s
}

/// Configuration for jagged angular comic-panel UI masks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JaggedMaskConfig {
    pub width: u32,
    pub height: u32,
    pub tooth_count: u32,
    pub tooth_depth_px: f32,
    pub border_px: f32,
    pub seed: u64,
}

impl Default for JaggedMaskConfig {
    fn default() -> Self {
        Self {
            width: DEFAULT_KINETIC_WIDTH,
            height: DEFAULT_KINETIC_HEIGHT,
            tooth_count: 9,
            tooth_depth_px: 10.0,
            border_px: 4.0,
            seed: 0x0505_2222,
        }
    }
}

fn jagged_polygon_vertices(config: &JaggedMaskConfig) -> Vec<(f32, f32)> {
    let w = config.width.clamp(32, 1_024) as f32;
    let h = config.height.clamp(32, 1_024) as f32;
    let teeth = config.tooth_count.clamp(3, 512) as usize;
    let max_depth = (w.min(h) * 0.22).max(2.0);
    let depth = if config.tooth_depth_px.is_finite() {
        config.tooth_depth_px.clamp(2.0, max_depth)
    } else {
        2.0
    };
    let margin = depth + 2.0;
    let mut rng = config.seed ^ 0x7a99_ed01;
    let mut verts = Vec::with_capacity(teeth * 2 + 4);

    // Top serrated edge (left -> right).
    for i in 0..=teeth {
        let t = i as f32 / teeth as f32;
        let x = lerp(margin, w - margin, t);
        let y = if i % 2 == 0 {
            margin - depth * (0.45 + 0.55 * rand_f32(&mut rng))
        } else {
            margin + depth * (0.25 + 0.55 * rand_f32(&mut rng))
        };
        verts.push((x, y));
    }
    // Right diagonal edge.
    verts.push((w - margin + depth * 0.65, h * 0.52));
    // Bottom serrated edge (right -> left).
    for i in (0..=teeth).rev() {
        let t = i as f32 / teeth as f32;
        let x = lerp(margin, w - margin, t);
        let y = if i % 2 == 1 {
            h - margin + depth * (0.45 + 0.55 * rand_f32(&mut rng))
        } else {
            h - margin - depth * (0.25 + 0.55 * rand_f32(&mut rng))
        };
        verts.push((x, y));
    }
    // Left diagonal edge.
    verts.push((margin - depth * 0.65, h * 0.48));
    verts
}

/// Renders a jagged angular panel mask (`RGBA8`):
/// - `R`: interior cutout mask (`255` inside, `0` outside)
/// - `G`: sharp edge border highlight mask
/// - `B`: diagonal comic print grain
/// - `A`: combined mask alpha
#[must_use]
pub fn render_jagged_panel_mask_rgba8(config: &JaggedMaskConfig) -> Rgba8Buffer {
    let w = config.width.clamp(32, MAX_PROCEDURAL_RASTER_DIM);
    let h = config.height.clamp(32, MAX_PROCEDURAL_RASTER_DIM);
    let verts = jagged_polygon_vertices(config);
    let mut fill_buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    fill_polygon_aa(&mut fill_buf, &verts, Rgb8::new(255, 255, 255), 1.0);

    let mut edge_buf = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    let border = if config.border_px.is_finite() {
        config.border_px.clamp(1.0, 14.0)
    } else {
        1.0
    };
    for i in 0..verts.len() {
        draw_line_aa(
            &mut edge_buf,
            verts[i],
            verts[(i + 1) % verts.len()],
            border,
            Rgb8::new(255, 255, 255),
            1.0,
        );
    }

    let mut out = Rgba8Buffer::new(w, h, [0, 0, 0, 0]);
    for y in 0..h {
        for x in 0..w {
            let inside = fill_buf.get_pixel(x, y)[3];
            let edge = edge_buf.get_pixel(x, y)[3];
            let grain = if ((x + y) % 6) < 2 { 210u8 } else { 90u8 };
            let alpha = inside.max(edge);
            if alpha > 0 {
                out.set_pixel(x, y, [inside, edge, grain, alpha]);
            }
        }
    }
    out
}

/// Renders a jagged angular panel mask as a compact SVG polygon.
#[must_use]
pub fn render_jagged_panel_mask_svg(config: &JaggedMaskConfig) -> String {
    let w = config.width.clamp(32, MAX_PROCEDURAL_RASTER_DIM);
    let h = config.height.clamp(32, MAX_PROCEDURAL_RASTER_DIM);
    let verts = jagged_polygon_vertices(config);
    let border = if config.border_px.is_finite() {
        config.border_px.clamp(1.0, 14.0)
    } else {
        1.0
    };
    let digest =
        fnv1a_64(&format!("jag:{w}:{h}:{}:{}", config.tooth_count, config.seed).into_bytes());
    let mut pts = String::with_capacity(verts.len() * 14);
    for (idx, &(x, y)) in verts.iter().enumerate() {
        if idx > 0 {
            pts.push(' ');
        }
        let _ = write!(pts, "{x:.1},{y:.1}");
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-overlay=\"jagged_panel_mask\" data-digest=\"{digest:016x}\"><title>Jagged Panel Mask</title><polygon points=\"{pts}\" fill=\"#ffffff\" stroke=\"#111118\" stroke-width=\"{border:.1}\" stroke-linejoin=\"miter\"/></svg>"
    )
}

// ---------------------------------------------------------------------------
// 4. Silver-Palace-inspired weather textures (256x256 RGBA8)
// ---------------------------------------------------------------------------

fn sample_rain_height(u: f32, v: f32, drops: &[(f32, f32, f32, f32)], seed: u64) -> (f32, f32) {
    // Periodic sinusoidal rivulet channels wrapping seamlessly across both axes.
    let warp = tileable_fbm(u, v, 4, 2, seed ^ 0x90a1_1101) * 0.14;
    let r1 =
        ((u * TAU * 6.0 + (v * TAU * 2.0).sin() * 1.1 + warp * TAU).cos() * 0.5 + 0.5).powf(5.0);
    let r2 = ((u * TAU * 11.0 - (v * TAU * 3.0).cos() * 0.8 + warp * TAU * 1.7).cos() * 0.5 + 0.5)
        .powf(6.0);
    let rivulet = r1 * 0.65 + r2 * 0.35;

    // Wrapped raindrop beads and downward streaks.
    let mut bead = 0.0f32;
    let mut flow = rivulet * 0.72;
    for &(du, dv, rad, streak) in drops {
        let mut dx = (u - du).rem_euclid(1.0);
        if dx > 0.5 {
            dx -= 1.0;
        }
        let mut dy = (v - dv).rem_euclid(1.0);
        if dy > 0.5 {
            dy -= 1.0;
        }
        let r_head = (dx * dx + dy * dy).sqrt();
        if r_head < rad {
            let dome = (1.0 - (r_head / rad).powi(2)).sqrt();
            bead = bead.max(dome);
            flow = flow.max(0.85);
        } else if dy < 0.0 && dy > -streak {
            // Trailing rivulet tail behind the falling drop.
            let tail_t = 1.0 + dy / streak;
            let tail_w = rad * 0.45 * tail_t;
            if dx.abs() < tail_w {
                let h = 0.42 * tail_t * (1.0 - (dx / tail_w).powi(2));
                bead = bead.max(h);
                flow = flow.max(0.55 * tail_t);
            }
        }
    }

    let total_h = (bead * 0.75 + rivulet * 0.45).clamp(0.0, 1.0);
    (total_h, clamp01(flow))
}

/// Renders a seamlessly tileable raindrop and rivulet normal+flow map (`size x size`, RGBA8).
///
/// Channel layout:
/// - `R`: tangent-space normal X mapped `[-1, 1] -> [0, 255]` (`128` neutral)
/// - `G`: tangent-space normal Y mapped `[-1, 1] -> [0, 255]` (`128` neutral)
/// - `B`: downward flow velocity (`0..=255`)
/// - `A`: surface droplet/rivulet wetness mask (`0..=255`)
#[must_use]
pub fn render_rain_rivulet_normal_flow_rgba8(size: u32, seed: u64) -> Rgba8Buffer {
    let sz = size.clamp(16, 1_024);
    let mut rng = seed ^ 0x2a10_f107;
    let drop_count = 36usize;
    let mut drops = Vec::with_capacity(drop_count);
    for _ in 0..drop_count {
        drops.push((
            rand_f32(&mut rng),
            rand_f32(&mut rng),
            0.014 + rand_f32(&mut rng) * 0.022,
            0.06 + rand_f32(&mut rng) * 0.14,
        ));
    }

    let mut heights = vec![0.0f32; (sz * sz) as usize];
    let mut flows = vec![0.0f32; (sz * sz) as usize];
    for y in 0..sz {
        let v = y as f32 / sz as f32;
        for x in 0..sz {
            let u = x as f32 / sz as f32;
            let (h, f) = sample_rain_height(u, v, &drops, seed);
            let idx = (y * sz + x) as usize;
            heights[idx] = h;
            flows[idx] = f;
        }
    }

    let mut buf = Rgba8Buffer::new(sz, sz, [128, 128, 0, 0]);
    let strength = 3.2f32;
    for y in 0..sz {
        let ym = y.checked_sub(1).unwrap_or(sz - 1);
        let yp = (y + 1) % sz;
        for x in 0..sz {
            let xm = x.checked_sub(1).unwrap_or(sz - 1);
            let xp = (x + 1) % sz;
            let hl = heights[(y * sz + xm) as usize];
            let hr = heights[(y * sz + xp) as usize];
            let hu = heights[(ym * sz + x) as usize];
            let hd = heights[(yp * sz + x) as usize];
            let nx = (hl - hr) * strength;
            let ny = (hu - hd) * strength;
            let len = (nx * nx + ny * ny + 1.0).sqrt();
            let nx_n = (nx / len).clamp(-1.0, 1.0);
            let ny_n = (ny / len).clamp(-1.0, 1.0);
            let idx = (y * sz + x) as usize;
            buf.set_pixel(
                x,
                y,
                [
                    to_u8_clamped(nx_n * 0.5 + 0.5),
                    to_u8_clamped(ny_n * 0.5 + 0.5),
                    to_u8_clamped(flows[idx]),
                    to_u8_clamped(heights[idx]),
                ],
            );
        }
    }
    buf
}

/// Renders a seamlessly tileable wet cobblestone puddle height/roughness mask (`size x size`, RGBA8).
///
/// Channel layout:
/// - `R`: cobblestone heightfield (`0..=255`, mortar low, crowns high)
/// - `G`: surface roughness (`0..=255`, mirror puddles low, damp mortar high)
/// - `B`: standing puddle water mask (`0..=255`)
/// - `A`: ambient occlusion (`0..=255`)
#[must_use]
pub fn render_wet_cobblestone_puddle_rgba8(size: u32, seed: u64) -> Rgba8Buffer {
    let sz = size.clamp(16, MAX_PROCEDURAL_RASTER_DIM);
    let cells = 6i32;
    let mut buf = Rgba8Buffer::new(sz, sz, [0, 0, 0, 255]);

    for y in 0..sz {
        let v = y as f32 / sz as f32;
        for x in 0..sz {
            let u = x as f32 / sz as f32;
            let cu = u * cells as f32;
            let cv = v * cells as f32;
            let bx = cu.floor() as i32;
            let by = cv.floor() as i32;

            let mut d1 = f32::INFINITY;
            let mut d2 = f32::INFINITY;
            let mut stone_bias = 0.5f32;

            // Wrapped 3x3 cellular search guarantees exact toroidal tiling.
            for oy in -1..=1 {
                for ox in -1..=1 {
                    let gx = bx + ox;
                    let gy = by + oy;
                    let jx = 0.16 + 0.68 * hash2d_periodic(gx, gy, cells, seed ^ 0xc0bb_0001);
                    let jy = 0.16 + 0.68 * hash2d_periodic(gx, gy, cells, seed ^ 0xc0bb_0002);
                    let fx = gx as f32 + jx - cu;
                    let fy = gy as f32 + jy - cv;
                    let d = (fx * fx + fy * fy).sqrt();
                    if d < d1 {
                        d2 = d1;
                        d1 = d;
                        stone_bias = hash2d_periodic(gx, gy, cells, seed ^ 0xc0bb_0003);
                    } else if d < d2 {
                        d2 = d;
                    }
                }
            }

            let edge_gap = (d2 - d1).clamp(0.0, 1.0);
            let crown = smoothstep_range(0.03, 0.24, edge_gap);
            let micro = tileable_fbm(u, v, 8, 3, seed ^ 0xc0bb_0004);
            let basin_noise = tileable_fbm(u, v, 3, 3, seed ^ 0xc0bb_0005);

            let height = (crown * (0.58 + 0.24 * stone_bias) + micro * 0.18).clamp(0.0, 1.0);
            // Standing water collects where both macro basin noise and cobble height dip.
            let water_level = 0.44 + (basin_noise - 0.5) * 0.34;
            let puddle = smoothstep_range(water_level + 0.06, water_level - 0.08, height);
            let stone_rough = 0.36 + 0.32 * micro + (1.0 - crown) * 0.24;
            let roughness = lerp(stone_rough, 0.06, puddle).clamp(0.0, 1.0);
            let ao = (0.38 + 0.62 * crown).clamp(0.0, 1.0);

            buf.set_pixel(
                x,
                y,
                [
                    to_u8_clamped(height),
                    to_u8_clamped(roughness),
                    to_u8_clamped(puddle),
                    to_u8_clamped(ao),
                ],
            );
        }
    }
    buf
}

fn generate_lightning_branch(
    segs: &mut Vec<(f32, f32, f32, f32, f32)>,
    a: (f32, f32),
    b: (f32, f32),
    width: f32,
    depth: u32,
    rng: &mut u64,
) {
    let (ax, ay) = a;
    let (bx, by) = b;
    if depth == 0 {
        segs.push((ax, ay, bx, by, width));
        return;
    }
    let dx = bx - ax;
    let dy = by - ay;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let nx = -dy / len;
    let ny = dx / len;
    let jitter = (rand_f32(rng) - 0.5) * len * 0.34;
    let mx = (ax + bx) * 0.5 + nx * jitter;
    let my = (ay + by) * 0.5 + ny * jitter;

    generate_lightning_branch(segs, a, (mx, my), width, depth - 1, rng);
    generate_lightning_branch(segs, (mx, my), b, width * 0.88, depth - 1, rng);

    // Deterministic fork probability for branching arcs.
    if depth >= 2 && rand_f32(rng) > 0.42 {
        let side = if rand_f32(rng) > 0.5 { 1.0 } else { -1.0 };
        let fork_len = len * (0.28 + 0.22 * rand_f32(rng));
        let fx = mx + (dx / len * 0.65 + nx * side * 0.72) * fork_len;
        let fy = my + (dy / len * 0.65 + ny * side * 0.72) * fork_len;
        generate_lightning_branch(
            segs,
            (mx, my),
            (fx, fy),
            (width * 0.56).max(0.7),
            depth - 2,
            rng,
        );
    }
}

/// Renders a `2x2` branching lightning sprite sheet (`size x size`, RGBA8)
/// containing 4 distinct storm-bolt animation frames with white cores and
/// electric cyan/violet bloom over a transparent background.
#[must_use]
pub fn render_lightning_sprite_sheet_rgba8(size: u32, seed: u64) -> Rgba8Buffer {
    let sz = size.clamp(64, MAX_PROCEDURAL_RASTER_DIM);
    let cell_w = sz / LIGHTNING_SHEET_COLS;
    let cell_h = sz / LIGHTNING_SHEET_ROWS;
    let mut buf = Rgba8Buffer::new(sz, sz, [0, 0, 0, 0]);

    for row in 0..LIGHTNING_SHEET_ROWS {
        for col in 0..LIGHTNING_SHEET_COLS {
            let frame_idx = row * LIGHTNING_SHEET_COLS + col;
            let mut rng =
                seed ^ u64::from(frame_idx + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1167_7106;
            let ox = (col * cell_w) as f32;
            let oy = (row * cell_h) as f32;
            let pad_x = cell_w as f32 * 0.14;
            let start_x = ox + cell_w as f32 * (0.38 + 0.24 * rand_f32(&mut rng));
            let start_y = oy + cell_h as f32 * 0.05;
            let end_x = ox + cell_w as f32 * (0.30 + 0.40 * rand_f32(&mut rng));
            let end_y = oy + cell_h as f32 * 0.95;

            let mut segs = Vec::with_capacity(64);
            generate_lightning_branch(
                &mut segs,
                (start_x, start_y),
                (end_x, end_y),
                (cell_w as f32 * 0.022).max(1.8),
                4,
                &mut rng,
            );

            // Clamp segment endpoints inside their quadrant cell so frames never bleed.
            let min_cx = ox + pad_x * 0.25;
            let max_cx = ox + cell_w as f32 - pad_x * 0.25;
            let min_cy = oy + 2.0;
            let max_cy = oy + cell_h as f32 - 2.0;
            for seg in &mut segs {
                seg.0 = seg.0.clamp(min_cx, max_cx);
                seg.1 = seg.1.clamp(min_cy, max_cy);
                seg.2 = seg.2.clamp(min_cx, max_cx);
                seg.3 = seg.3.clamp(min_cy, max_cy);
            }

            let y0 = row * cell_h;
            let y1 = y0 + cell_h;
            let x0 = col * cell_w;
            let x1 = x0 + cell_w;
            for y in y0..y1 {
                let py = y as f32 + 0.5;
                for x in x0..x1 {
                    let px = x as f32 + 0.5;
                    let mut best_core = 0.0f32;
                    let mut best_halo = 0.0f32;
                    for &(ax, ay, bx, by, w) in &segs {
                        let d = dist_to_segment(px, py, ax, ay, bx, by);
                        let core = smoothstep_range(w * 0.95, w * 0.12, d);
                        let halo = (-(d / (w * 3.1)).powi(2)).exp();
                        if core > best_core {
                            best_core = core;
                        }
                        if halo > best_halo {
                            best_halo = halo;
                        }
                    }
                    let intensity = (best_core * 0.95 + best_halo * 0.55).clamp(0.0, 1.0);
                    if intensity > 0.02 {
                        let rgb = mix_rgb(
                            Rgb8::new(112, 168, 255),
                            Rgb8::new(255, 252, 255),
                            best_core.clamp(0.0, 1.0),
                        );
                        buf.set_pixel(x, y, [rgb.r, rgb.g, rgb.b, to_u8_clamped(intensity)]);
                    }
                }
            }
        }
    }

    buf
}

// ---------------------------------------------------------------------------
// 5. Generated procedural asset pack & LfsManifestV1 registration
// ---------------------------------------------------------------------------

/// Metadata for one deterministically synthesized asset registered in a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedProceduralAsset {
    pub slot_id: String,
    pub kind: AssetSlotKind,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub sha256_hex: String,
    pub size_bytes: u64,
    pub provenance: ProceduralAssetProvenance,
    pub prompt_ref_id: String,
}

/// Complete inventory of synthesized card frames, glyphs, kinetic overlays,
/// and weather textures generated from a single seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedProceduralPack {
    pub seed: u64,
    pub assets: Vec<GeneratedProceduralAsset>,
    pub total_bytes: u64,
}

fn push_rgba_asset(
    assets: &mut Vec<GeneratedProceduralAsset>,
    total_bytes: &mut u64,
    slot_id: String,
    kind: AssetSlotKind,
    buf: &Rgba8Buffer,
) {
    let size_bytes = buf.pixels.len() as u64;
    let digest = sha256_hex(&buf.pixels);
    let prompt_ref_id = format!("{PROCEDURAL_SYNTHESIS_PROVENANCE_PREFIX}{slot_id}");
    *total_bytes = total_bytes.saturating_add(size_bytes);
    assets.push(GeneratedProceduralAsset {
        slot_id,
        kind,
        mime_type: "image/x-rgba8".to_owned(),
        width: buf.width,
        height: buf.height,
        sha256_hex: digest,
        size_bytes,
        provenance: ProceduralAssetProvenance::ProceduralSynthesis,
        prompt_ref_id,
    });
}

fn push_svg_asset(
    assets: &mut Vec<GeneratedProceduralAsset>,
    total_bytes: &mut u64,
    slot_id: String,
    kind: AssetSlotKind,
    width: u32,
    height: u32,
    svg: &str,
) {
    let bytes = svg.as_bytes();
    let size_bytes = bytes.len() as u64;
    let digest = sha256_hex(bytes);
    let prompt_ref_id = format!("{PROCEDURAL_SYNTHESIS_PROVENANCE_PREFIX}{slot_id}");
    *total_bytes = total_bytes.saturating_add(size_bytes);
    assets.push(GeneratedProceduralAsset {
        slot_id,
        kind,
        mime_type: "image/svg+xml".to_owned(),
        width,
        height,
        sha256_hex: digest,
        size_bytes,
        provenance: ProceduralAssetProvenance::ProceduralSynthesis,
        prompt_ref_id,
    });
}

/// Synthesizes the complete deterministic procedural asset pack for `seed`
/// covering rarity frames, foil micro-masks, clean-room mana glyphs, keyword
/// badges, kinetic UI overlays, and `256x256` weather textures.
#[must_use]
pub fn generate_procedural_asset_pack(seed: u64) -> GeneratedProceduralPack {
    let mut assets = Vec::with_capacity(50);
    let mut total_bytes = 0u64;

    // 1. Rarity card frames (RGBA8 + SVG) + iridescent foil micro-masks (RGBA8).
    for rarity in CardRarity::ALL {
        let frame_rgba =
            render_rarity_card_frame_rgba8(rarity, RARITY_FRAME_WIDTH, RARITY_FRAME_HEIGHT, seed);
        push_rgba_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_frame_{}_rgba8", rarity.key()),
            AssetSlotKind::CardArt2d,
            &frame_rgba,
        );
        let frame_svg =
            render_rarity_card_frame_svg(rarity, RARITY_FRAME_WIDTH, RARITY_FRAME_HEIGHT, seed);
        push_svg_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_frame_{}_svg", rarity.key()),
            AssetSlotKind::CardArt2d,
            RARITY_FRAME_WIDTH,
            RARITY_FRAME_HEIGHT,
            &frame_svg,
        );
        let foil_rgba = render_iridescent_foil_micromask_rgba8(
            rarity,
            RARITY_FRAME_WIDTH,
            RARITY_FRAME_HEIGHT,
            seed,
        );
        let foil_kind = if rarity == CardRarity::IntaglioPeak {
            AssetSlotKind::GemIntaglioRelief
        } else {
            AssetSlotKind::CardArt2d
        };
        push_rgba_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_foil_mask_{}_rgba8", rarity.key()),
            foil_kind,
            &foil_rgba,
        );
    }

    // 2. Clean-room geometric mana glyphs (W/U/B/R/G/C).
    for kind in ManaGlyphKind::ALL {
        let code_lower = kind.code().to_ascii_lowercase();
        let svg = render_mana_glyph_svg(kind, MANA_GLYPH_SIZE);
        push_svg_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_mana_{code_lower}_svg"),
            AssetSlotKind::CardArt2d,
            MANA_GLYPH_SIZE,
            MANA_GLYPH_SIZE,
            &svg,
        );
        let rgba = render_mana_glyph_rgba8(kind, MANA_GLYPH_SIZE);
        push_rgba_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_mana_{code_lower}_rgba8"),
            AssetSlotKind::CardArt2d,
            &rgba,
        );
    }

    // 3. Clean-room keyword badges.
    for kind in KeywordBadgeKind::ALL {
        let svg = render_keyword_badge_svg(kind, KEYWORD_BADGE_WIDTH, KEYWORD_BADGE_HEIGHT);
        push_svg_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_keyword_{}_svg", kind.key()),
            AssetSlotKind::CardArt2d,
            KEYWORD_BADGE_WIDTH,
            KEYWORD_BADGE_HEIGHT,
            &svg,
        );
        let rgba = render_keyword_badge_rgba8(kind, KEYWORD_BADGE_WIDTH, KEYWORD_BADGE_HEIGHT);
        push_rgba_asset(
            &mut assets,
            &mut total_bytes,
            format!("proc_keyword_{}_rgba8", kind.key()),
            AssetSlotKind::CardArt2d,
            &rgba,
        );
    }

    // 4. Kinetic UI overlays (slash banner, halftone screen, jagged mask).
    let slash_cfg = KineticSlashConfig {
        seed,
        ..KineticSlashConfig::default()
    };
    let slash_rgba = render_kinetic_slash_banner_rgba8(&slash_cfg);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_kinetic_slash_rgba8".to_owned(),
        AssetSlotKind::KineticUiPlate,
        &slash_rgba,
    );
    let slash_svg = render_kinetic_slash_banner_svg(&slash_cfg);
    push_svg_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_kinetic_slash_svg".to_owned(),
        AssetSlotKind::KineticUiPlate,
        slash_cfg.width,
        slash_cfg.height,
        &slash_svg,
    );

    let halftone_cfg = HalftoneConfig {
        seed,
        ..HalftoneConfig::default()
    };
    let halftone_rgba = render_halftone_dot_screen_rgba8(&halftone_cfg);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_halftone_screen_rgba8".to_owned(),
        AssetSlotKind::KineticUiPlate,
        &halftone_rgba,
    );
    let halftone_svg = render_halftone_dot_screen_svg(&halftone_cfg);
    push_svg_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_halftone_screen_svg".to_owned(),
        AssetSlotKind::KineticUiPlate,
        halftone_cfg.width,
        halftone_cfg.height,
        &halftone_svg,
    );

    let jagged_cfg = JaggedMaskConfig {
        seed,
        ..JaggedMaskConfig::default()
    };
    let jagged_rgba = render_jagged_panel_mask_rgba8(&jagged_cfg);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_jagged_mask_rgba8".to_owned(),
        AssetSlotKind::KineticUiPlate,
        &jagged_rgba,
    );
    let jagged_svg = render_jagged_panel_mask_svg(&jagged_cfg);
    push_svg_asset(
        &mut assets,
        &mut total_bytes,
        "proc_ui_jagged_mask_svg".to_owned(),
        AssetSlotKind::KineticUiPlate,
        jagged_cfg.width,
        jagged_cfg.height,
        &jagged_svg,
    );

    // 5. Weather textures (256x256 RGBA8).
    let rain_rgba = render_rain_rivulet_normal_flow_rgba8(WEATHER_TEXTURE_SIZE, seed);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_weather_rain_normal_flow_256".to_owned(),
        AssetSlotKind::WeatherTexture,
        &rain_rgba,
    );
    let cobble_rgba = render_wet_cobblestone_puddle_rgba8(WEATHER_TEXTURE_SIZE, seed);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_weather_cobble_puddle_256".to_owned(),
        AssetSlotKind::WeatherTexture,
        &cobble_rgba,
    );
    let lightning_rgba = render_lightning_sprite_sheet_rgba8(WEATHER_TEXTURE_SIZE, seed);
    push_rgba_asset(
        &mut assets,
        &mut total_bytes,
        "proc_weather_lightning_sheet_256".to_owned(),
        AssetSlotKind::WeatherTexture,
        &lightning_rgba,
    );

    GeneratedProceduralPack {
        seed,
        assets,
        total_bytes,
    }
}

/// Registers every synthesized output in `pack` into `manifest` as
/// [`LicenseTier::CleanRoomOriginal`] with canonical Git-LFS pointers and
/// `procedural_synthesis:` provenance tags.
///
/// Re-registering the same `slot_id` updates it in place (idempotent).
/// Returns the number of assets registered.
pub fn register_generated_pack_in_manifest(
    manifest: &mut LfsManifestV1,
    pack: &GeneratedProceduralPack,
) -> Result<usize, ManifestError> {
    let incoming_slots: BTreeSet<&str> = pack.assets.iter().map(|a| a.slot_id.as_str()).collect();
    manifest
        .entries
        .retain(|entry| !incoming_slots.contains(entry.slot_id.as_str()));

    let mut registered = 0usize;
    for asset in &pack.assets {
        let entry = LfsAssetEntry::with_formatted_pointer(
            asset.slot_id.clone(),
            asset.kind,
            asset.sha256_hex.clone(),
            asset.size_bytes,
            LicenseTier::CleanRoomOriginal,
            None,
            asset.prompt_ref_id.clone(),
        )?;
        manifest.entries.push(entry);
        registered += 1;
    }

    manifest.sort_deterministic();
    Ok(registered)
}
