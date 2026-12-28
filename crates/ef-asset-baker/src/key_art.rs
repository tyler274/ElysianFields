//! Multi-layer procedural key-art PNG and PBR metallic/roughness foil map baker,
//! paired with typed Craft-suite upgrade plans.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use ef_asset_pipeline::{
    ArtifactOutputSpec, CompressionFormat, CraftJobRequest, CraftTool, InvocationMode,
    ToolInvocationPlan, build_craft_plan,
};
use ef_card_assets::{CardAssetInput, encode_rgba_png, fnv1a_64, sanitize_card_id};
use ef_hsr_sets::{CardRarity, PathIdentity};
use serde::{Deserialize, Serialize};

use crate::error::AssetBakerError;

/// Multi-layer key-art PNG bundle and PBR foil maps baked for a single card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyArtLayerBundle {
    /// Layered sRGB albedo PNG (`radial glow + vignette + Path emblem + rarity border`).
    pub albedo_png: Vec<u8>,
    /// Linear grayscale roughness map encoded as RGBA PNG.
    pub roughness_png: Vec<u8>,
    /// Linear grayscale metallic foil map encoded as RGBA PNG.
    pub metallic_png: Vec<u8>,
    /// Typed Craft-suite upgrade plans (`TextureCraft`, `MaterialCraft`, `PhotoCraft`).
    pub craft_plans: Vec<ToolInvocationPlan>,
}

/// Maximum permitted width or height (pixels) for baked key-art PNG buffers.
pub const MAX_KEY_ART_DIM: u32 = 4_096;

/// Bakes deterministic layered key-art albedo, roughness, and metallic foil PNGs
/// alongside typed `storytold_bridge` upgrade plans for `TextureCraft`, `MaterialCraft`,
/// and `PhotoCraft`.
pub fn bake_layered_key_art(
    input: &CardAssetInput,
    width: u32,
    height: u32,
) -> Result<KeyArtLayerBundle, AssetBakerError> {
    if width == 0 || height == 0 || width > MAX_KEY_ART_DIM || height > MAX_KEY_ART_DIM {
        return Err(AssetBakerError::InvalidConfig {
            reason: format!(
                "key-art dimensions must be in 1..={MAX_KEY_ART_DIM}, got {width}x{height}"
            ),
        });
    }

    let safe_id = sanitize_card_id(input.spec.id.as_str());
    let seed = fnv1a_64(safe_id.as_bytes())
        ^ u64::from(input.spec.color_identity.bits()).rotate_left(19)
        ^ (path_index(input.spec.path) as u64).rotate_left(37);
    let phase = ((seed & 0xFF) as f32 / 255.0) * TAU;
    let foil_shift = (((seed >> 8) & 0xFF) as f32 / 255.0) * TAU;

    let [pr, pg, pb] = input.palette_rgb;
    let [ar, ag, ab] = accent_rgb(input.spec.color_identity.bits(), input.palette_rgb);
    let [br, bg, bb] = rarity_border_rgb(input.spec.rarity);
    let (base_metallic, base_roughness, foil_strength) = rarity_pbr_params(input.spec.rarity);
    let (lobes, inner_ratio) = path_motif_params(input.spec.path);

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| AssetBakerError::InvalidConfig {
            reason: format!("key-art pixel count overflow for {width}x{height}"),
        })?;
    let buffer_len = pixel_count
        .checked_mul(4)
        .ok_or_else(|| AssetBakerError::InvalidConfig {
            reason: format!("key-art buffer length overflow for {width}x{height}"),
        })?;

    let mut albedo_rgba = Vec::with_capacity(buffer_len);
    let mut roughness_rgba = Vec::with_capacity(buffer_len);
    let mut metallic_rgba = Vec::with_capacity(buffer_len);

    let border_px = (width.min(height) / 24).max(1);
    let inner_trim_px = border_px.saturating_add(1);
    let inv_w = 1.0_f32 / width as f32;
    let inv_h = 1.0_f32 / height as f32;

    for y in 0..height {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..width {
            let u = (x as f32 + 0.5) * inv_w;

            // Layer 1: Normalized coordinates for radial glow and vignette.
            let dx = u - 0.5;
            let dy = (v - 0.44) * 1.12;
            let dist = (dx * dx + dy * dy).sqrt();
            let radial_glow = (1.0 - dist * 1.65).clamp(0.0, 1.0).powf(1.35);

            let vx = (u - 0.5) * 2.0;
            let vy = (v - 0.5) * 2.0;
            let vignette = (1.0 - (vx * vx + vy * vy) * 0.36).clamp(0.18, 1.0);

            // Layer 2: Procedural harmonic background wave and Path emblem motif.
            let wave = 0.5 + 0.5 * ((u * 8.0 + v * 6.0 + phase).sin() * (dist * 9.0).cos());
            let angle = dy.atan2(dx);
            let star_wave = (angle * lobes as f32 + phase * 0.5).cos() * 0.5 + 0.5;
            let emblem_radius = 0.24 * (inner_ratio + (1.0 - inner_ratio) * star_wave);
            let ring_dist = (dist - 0.31).abs();
            let halo_mask = (1.0 - ring_dist / 0.025).clamp(0.0, 1.0) * 0.55;
            let emblem_mask = if dist < emblem_radius {
                (1.0 - (dist / emblem_radius.max(1.0e-4)).powf(3.0)).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Layer 3: Foil interference band shared across albedo highlight and PBR maps.
            let foil_band = (u * 6.5 + v * 5.0 + foil_shift).sin() * 0.5 + 0.5;
            let foil_crest = foil_band.powf(2.2) * foil_strength;

            // Layer 4: Rarity border frame detection.
            let on_outer_border = x < border_px
                || y < border_px
                || x.saturating_add(border_px) >= width
                || y.saturating_add(border_px) >= height;
            let on_inner_trim = !on_outer_border
                && (x < inner_trim_px
                    || y < inner_trim_px
                    || x.saturating_add(inner_trim_px) >= width
                    || y.saturating_add(inner_trim_px) >= height);

            let (r, g, b, rough, metal) = if on_outer_border {
                let trim_sheen = 0.85 + 0.15 * foil_band;
                let metal_v = (base_metallic + 0.28).clamp(0.0, 1.0);
                let rough_v = (base_roughness * 0.62).clamp(0.06, 1.0);
                (
                    f32::from(br) * trim_sheen,
                    f32::from(bg) * trim_sheen,
                    f32::from(bb) * trim_sheen,
                    rough_v,
                    metal_v,
                )
            } else if on_inner_trim {
                (
                    f32::from(pr) * 0.6 + f32::from(br) * 0.4,
                    f32::from(pg) * 0.6 + f32::from(bg) * 0.4,
                    f32::from(pb) * 0.6 + f32::from(bb) * 0.4,
                    (base_roughness * 0.72).clamp(0.08, 1.0),
                    (base_metallic + 0.18).clamp(0.0, 1.0),
                )
            } else {
                let mix_t = (v * 0.55 + wave * 0.28).clamp(0.0, 1.0);
                let base_r = lerp(f32::from(pr), f32::from(ar), mix_t);
                let base_g = lerp(f32::from(pg), f32::from(ag), mix_t);
                let base_b = lerp(f32::from(pb), f32::from(ab), mix_t);

                let lit_scale = (0.24 + 0.78 * radial_glow) * vignette;
                let motif_boost = emblem_mask * 0.58 + halo_mask * 0.45;
                let out_r =
                    base_r * lit_scale + f32::from(br) * motif_boost * 0.65 + foil_crest * 95.0;
                let out_g =
                    base_g * lit_scale + f32::from(bg) * motif_boost * 0.65 + foil_crest * 88.0;
                let out_b =
                    base_b * lit_scale + f32::from(bb) * motif_boost * 0.70 + foil_crest * 112.0;

                let micro_grain = ((u * 41.0 + phase).sin() * (v * 37.0 - phase).cos()) * 0.04;
                let rough_v = (base_roughness - foil_crest * 0.32 - emblem_mask * 0.12
                    + micro_grain)
                    .clamp(0.05, 1.0);
                let metal_v =
                    (base_metallic + foil_crest * 0.55 + emblem_mask * 0.25 + halo_mask * 0.20)
                        .clamp(0.0, 1.0);

                (out_r, out_g, out_b, rough_v, metal_v)
            };

            albedo_rgba.push(clamp_u8(r));
            albedo_rgba.push(clamp_u8(g));
            albedo_rgba.push(clamp_u8(b));
            albedo_rgba.push(255);

            let rough_u8 = clamp_u8(rough * 255.0);
            roughness_rgba.extend_from_slice(&[rough_u8, rough_u8, rough_u8, 255]);

            let metal_u8 = clamp_u8(metal * 255.0);
            metallic_rgba.extend_from_slice(&[metal_u8, metal_u8, metal_u8, 255]);
        }
    }

    let albedo_png = encode_rgba_png(width, height, &albedo_rgba)?;
    let roughness_png = encode_rgba_png(width, height, &roughness_rgba)?;
    let metallic_png = encode_rgba_png(width, height, &metallic_rgba)?;
    let craft_plans = build_key_art_craft_plans(&safe_id, width, height, seed)?;

    Ok(KeyArtLayerBundle {
        albedo_png,
        roughness_png,
        metallic_png,
        craft_plans,
    })
}

fn build_key_art_craft_plans(
    safe_id: &str,
    width: u32,
    height: u32,
    seed_base: u64,
) -> Result<Vec<ToolInvocationPlan>, AssetBakerError> {
    let albedo_key = format!("key_art/{safe_id}_albedo.png");
    let roughness_key = format!("key_art/{safe_id}_roughness.png");
    let metallic_key = format!("key_art/{safe_id}_metallic.png");

    let specs = [
        (
            format!("{safe_id}_texture_craft"),
            CraftTool::TextureCraft,
            "upscale_albedo",
            vec![albedo_key.clone()],
            ArtifactOutputSpec {
                logical_path: format!("key_art/{safe_id}_albedo.ktx2"),
                format: "ktx2".to_owned(),
                expected_compression: Some(CompressionFormat::Ktx2Uastc),
            },
            seed_base ^ 0x1101,
        ),
        (
            format!("{safe_id}_material_craft"),
            CraftTool::MaterialCraft,
            "pack_foil_pbr",
            vec![roughness_key.clone(), metallic_key.clone()],
            ArtifactOutputSpec {
                logical_path: format!("key_art/{safe_id}_foil_mr.ktx2"),
                format: "ktx2".to_owned(),
                expected_compression: Some(CompressionFormat::Bc7Linear),
            },
            seed_base ^ 0x2202,
        ),
        (
            format!("{safe_id}_photo_craft"),
            CraftTool::PhotoCraft,
            "grade_key_art",
            vec![albedo_key, roughness_key, metallic_key],
            ArtifactOutputSpec {
                logical_path: format!("key_art/{safe_id}_graded.png"),
                format: "png".to_owned(),
                expected_compression: Some(CompressionFormat::Bc7Srgb),
            },
            seed_base ^ 0x3303,
        ),
    ];

    let mut plans = Vec::with_capacity(specs.len());
    for (job_id, tool, action, input_keys, output, deterministic_seed) in specs {
        let mut parameters = BTreeMap::new();
        let _ = parameters.insert("card_id".to_owned(), safe_id.to_owned());
        let _ = parameters.insert("width".to_owned(), width.to_string());
        let _ = parameters.insert("height".to_owned(), height.to_string());

        let plan = build_craft_plan(&CraftJobRequest {
            job_id,
            tool,
            mode: InvocationMode::CliArgs,
            action: action.to_owned(),
            input_keys,
            output_specs: vec![output],
            parameters,
            deterministic_seed,
        })?;
        plans.push(plan);
    }

    Ok(plans)
}

const fn rarity_pbr_params(rarity: CardRarity) -> (f32, f32, f32) {
    match rarity {
        CardRarity::Common => (0.08, 0.78, 0.14),
        CardRarity::Uncommon => (0.20, 0.58, 0.26),
        CardRarity::Rare => (0.46, 0.36, 0.52),
        CardRarity::Mythic => (0.72, 0.24, 0.78),
    }
}

const fn rarity_border_rgb(rarity: CardRarity) -> [u8; 3] {
    match rarity {
        CardRarity::Common => [156, 166, 182],
        CardRarity::Uncommon => [108, 198, 232],
        CardRarity::Rare => [242, 196, 86],
        CardRarity::Mythic => [249, 128, 52],
    }
}

const fn path_index(path: PathIdentity) -> usize {
    match path {
        PathIdentity::Destruction => 0,
        PathIdentity::Preservation => 1,
        PathIdentity::Hunt => 2,
        PathIdentity::Abundance => 3,
        PathIdentity::Nihility => 4,
        PathIdentity::Elation => 5,
        PathIdentity::Harmony => 6,
        PathIdentity::Erudition => 7,
        PathIdentity::Remembrance => 8,
        PathIdentity::Propagation => 9,
    }
}

const fn path_motif_params(path: PathIdentity) -> (u8, f32) {
    match path {
        PathIdentity::Destruction => (6, 0.52),
        PathIdentity::Preservation => (4, 0.86),
        PathIdentity::Hunt => (3, 0.48),
        PathIdentity::Abundance => (8, 0.74),
        PathIdentity::Nihility => (5, 0.42),
        PathIdentity::Elation => (7, 0.50),
        PathIdentity::Harmony => (6, 0.82),
        PathIdentity::Erudition => (8, 0.58),
        PathIdentity::Remembrance => (4, 0.62),
        PathIdentity::Propagation => (5, 0.72),
    }
}

const fn accent_rgb(bits: u8, primary: [u8; 3]) -> [u8; 3] {
    if bits & (1 << 1) != 0 {
        [56, 114, 212]
    } else if bits & (1 << 3) != 0 {
        [196, 68, 62]
    } else if bits & (1 << 4) != 0 {
        [52, 156, 98]
    } else if bits & (1 << 0) != 0 {
        [224, 212, 168]
    } else if bits & (1 << 2) != 0 {
        [98, 72, 134]
    } else {
        [
            primary[0].saturating_add(40),
            primary[1].saturating_add(28),
            primary[2].saturating_add(52),
        ]
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn clamp_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    v.clamp(0.0, 255.0).round() as u8
}
