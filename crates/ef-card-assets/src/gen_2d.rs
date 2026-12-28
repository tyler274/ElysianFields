//! Pure-Rust 2D card asset generator: SVG frames, stored-deflate PNG encoder,
//! procedural thumbnail/foil maps, PoT atlas packing, and Craft-suite upgrade plans.

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::fmt::Write as _;

use ef_asset_pipeline::{
    ArtifactOutputSpec, AtlasLayout, AtlasRectInput, CompressionFormat, CraftJobRequest, CraftTool,
    InvocationMode, ToolInvocationPlan, build_craft_plan, pack_pot_atlas,
};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};

use crate::error::CardAssetError;
use crate::types::{CardAssetInput, MAX_CARD_IMAGE_DIM, fnv1a_64, sanitize_card_id};

/// Canonical SVG canvas width in user units.
pub const SVG_WIDTH: u32 = 300;
/// Canonical SVG canvas height in user units.
pub const SVG_HEIGHT: u32 = 420;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
const MAX_STORED_BLOCK: usize = 65_535;
const ADLER_MOD: u32 = 65_521;

/// Renders a valid self-contained SVG card frame with mana gradient, Path emblem,
/// title, collector number, rarity badge, Toughness/Weakness indicators, Ultimate arc,
/// and rarity-scaled foil sheen overlay.
#[must_use]
pub fn render_card_svg(input: &CardAssetInput) -> String {
    let spec = &input.spec;
    let [frame_a, frame_b] = frame_gradient_colors(spec.color_identity.bits(), input.palette_rgb);
    let accent = hex_rgb(input.palette_rgb);
    let rarity_color = rarity_hex(spec.rarity);
    let rarity_code = rarity_badge(spec.rarity);
    let foil_opacity = rarity_foil_opacity(spec.rarity);
    let title_esc = escape_xml(&spec.name);
    let collector_esc = escape_xml(&input.collector_number);
    let path_esc = escape_xml(spec.path.label());
    let set_esc = escape_xml(spec.set.as_code());
    let element_label = spec.element.map_or("Colorless", ElementalType::label);
    let element_esc = escape_xml(element_label);
    let emblem_points = path_emblem_polygon(spec.path, 150.0, 142.0, 44.0);

    let mut svg = String::with_capacity(4096);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {SVG_WIDTH} {SVG_HEIGHT}\" width=\"{SVG_WIDTH}\" height=\"{SVG_HEIGHT}\">"
    );
    let _ = writeln!(svg, "  <title>{title_esc}</title>");
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"frame-grad\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
    );
    let _ = writeln!(svg, "      <stop offset=\"0%\" stop-color=\"{frame_a}\"/>");
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{frame_b}\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(
        svg,
        "    <radialGradient id=\"art-grad\" cx=\"50%\" cy=\"42%\" r=\"65%\">"
    );
    let _ = writeln!(svg, "      <stop offset=\"0%\" stop-color=\"{accent}\"/>");
    let _ = writeln!(svg, "      <stop offset=\"100%\" stop-color=\"#101322\"/>");
    let _ = writeln!(svg, "    </radialGradient>");
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"foil-sheen\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"#ffffff\" stop-opacity=\"0\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"45%\" stop-color=\"#f0e8ff\" stop-opacity=\"{foil_opacity:.2}\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"55%\" stop-color=\"#a8f4ff\" stop-opacity=\"{:.2}\"/>",
        foil_opacity * 0.85
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"#ffffff\" stop-opacity=\"0\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(svg, "  </defs>");

    // Outer card shell and frame border.
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"300\" height=\"420\" rx=\"16\" ry=\"16\" fill=\"#0c0f1a\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"8\" y=\"8\" width=\"284\" height=\"404\" rx=\"12\" ry=\"12\" fill=\"url(#frame-grad)\" stroke=\"{rarity_color}\" stroke-width=\"2\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"16\" y=\"16\" width=\"268\" height=\"388\" rx=\"8\" ry=\"8\" fill=\"#121627\" fill-opacity=\"0.88\"/>"
    );

    // Header bar with title and mana pips.
    let _ = writeln!(
        svg,
        "  <rect x=\"22\" y=\"22\" width=\"256\" height=\"28\" rx=\"6\" fill=\"#1b2038\" stroke=\"{accent}\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"30\" y=\"40\" font-family=\"serif\" font-size=\"11\" font-weight=\"bold\" fill=\"#f5f7ff\">{}</text>",
        escape_xml(&truncate_chars(&spec.name, 29))
    );
    write_mana_pips(&mut svg, spec.color_identity.bits());

    // Art window + Path emblem polygon.
    let _ = writeln!(
        svg,
        "  <rect x=\"22\" y=\"56\" width=\"256\" height=\"172\" rx=\"6\" fill=\"url(#art-grad)\" stroke=\"{frame_a}\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <circle cx=\"150\" cy=\"142\" r=\"58\" fill=\"none\" stroke=\"{accent}\" stroke-opacity=\"0.45\" stroke-width=\"1.5\" stroke-dasharray=\"5 4\"/>"
    );
    let _ = writeln!(
        svg,
        "  <polygon points=\"{emblem_points}\" fill=\"{accent}\" fill-opacity=\"0.38\" stroke=\"#f8fafc\" stroke-width=\"1.5\"/>"
    );

    // Ultimate Energy gauge arc inside the art window corner.
    if let Some(ult) = &spec.ultimate {
        let ratio = if ult.cost == 0 {
            1.0
        } else {
            (ult.cost.min(180) as f32 / 180.0).clamp(0.2, 1.0)
        };
        let end_angle = -std::f32::consts::FRAC_PI_2 + ratio * TAU * 0.85;
        let cx = 250.0_f32;
        let cy = 84.0_f32;
        let r = 18.0_f32;
        let sx = cx;
        let sy = cy - r;
        let ex = cx + r * end_angle.cos();
        let ey = cy + r * end_angle.sin();
        let large_arc = u8::from(ratio * 0.85 > 0.5);
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"#0b0e18\" fill-opacity=\"0.7\" stroke=\"#3b4263\" stroke-width=\"3\"/>"
        );
        let _ = writeln!(
            svg,
            "  <path d=\"M {sx:.1} {sy:.1} A {r:.1} {r:.1} 0 {large_arc} 1 {ex:.1} {ey:.1}\" fill=\"none\" stroke=\"#ffd166\" stroke-width=\"3\" stroke-linecap=\"round\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-family=\"monospace\" font-size=\"8\" fill=\"#fff3c4\">{}</text>",
            cy + 3.0,
            ult.cost
        );
    }

    // Type/Path line and rarity badge.
    let _ = writeln!(
        svg,
        "  <rect x=\"22\" y=\"234\" width=\"256\" height=\"22\" rx=\"4\" fill=\"#1d233d\" stroke=\"#3c456b\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"30\" y=\"249\" font-family=\"sans-serif\" font-size=\"9\" fill=\"#dbe4ff\">{path_esc} / {element_esc}</text>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"250\" y=\"237\" width=\"22\" height=\"16\" rx=\"3\" fill=\"{rarity_color}\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"261\" y=\"248\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"9\" font-weight=\"bold\" fill=\"#0d101b\">{rarity_code}</text>"
    );

    // Toughness & Weakness bars.
    if let Some(bar) = &spec.toughness_bar {
        let segments = ((bar.max / 20).clamp(1, 6)) as usize;
        let seg_w = 18.0_f32;
        for idx in 0..segments {
            let x = 28.0 + idx as f32 * (seg_w + 3.0);
            let _ = writeln!(
                svg,
                "  <rect x=\"{x:.1}\" y=\"262\" width=\"{seg_w:.1}\" height=\"6\" rx=\"2\" fill=\"#f5f7ff\" fill-opacity=\"0.88\"/>"
            );
        }
        for (idx, weakness) in bar.weaknesses.iter().take(4).enumerate() {
            let wx = 266.0 - idx as f32 * 16.0;
            let wcolor = element_hex(*weakness);
            let _ = writeln!(
                svg,
                "  <circle cx=\"{wx:.1}\" cy=\"265\" r=\"5.5\" fill=\"{wcolor}\" stroke=\"#0d101b\" stroke-width=\"1\"/>"
            );
        }
    }

    // Rules text box.
    let _ = writeln!(
        svg,
        "  <rect x=\"22\" y=\"274\" width=\"256\" height=\"102\" rx=\"6\" fill=\"#0f1324\" stroke=\"#384062\" stroke-width=\"1\"/>"
    );
    for (line_idx, line) in wrap_lines(&spec.rules_summary, 38)
        .into_iter()
        .take(6)
        .enumerate()
    {
        let y = 292 + line_idx * 14;
        let _ = writeln!(
            svg,
            "  <text x=\"30\" y=\"{y}\" font-family=\"sans-serif\" font-size=\"9.5\" fill=\"#e4e9ff\">{}</text>",
            escape_xml(&line)
        );
    }

    // Back-face badge for double-faced cards.
    if let Some(back_name) = &input.back_face_name {
        let _ = writeln!(
            svg,
            "  <text x=\"30\" y=\"368\" font-family=\"sans-serif\" font-size=\"8\" fill=\"#9fb3ff\">DFC: {}</text>",
            escape_xml(&truncate_chars(back_name, 30))
        );
    }

    // Footer: set code, collector number, and P/T box.
    let _ = writeln!(
        svg,
        "  <text x=\"26\" y=\"394\" font-family=\"monospace\" font-size=\"9\" fill=\"#c5d0f5\">{set_esc} {collector_esc}</text>"
    );
    if let Some((power, toughness)) = spec.power_toughness {
        let _ = writeln!(
            svg,
            "  <rect x=\"230\" y=\"380\" width=\"48\" height=\"20\" rx=\"5\" fill=\"#212848\" stroke=\"{rarity_color}\" stroke-width=\"1.2\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"254\" y=\"394\" text-anchor=\"middle\" font-family=\"serif\" font-size=\"11\" font-weight=\"bold\" fill=\"#ffffff\">{power}/{toughness}</text>"
        );
    }

    // Rarity-scaled foil sheen overlay.
    let _ = writeln!(
        svg,
        "  <rect x=\"8\" y=\"8\" width=\"284\" height=\"404\" rx=\"12\" ry=\"12\" fill=\"url(#foil-sheen)\"/>"
    );
    let _ = writeln!(svg, "</svg>");
    svg
}

/// Encodes an RGBA8 image buffer into a valid PNG byte stream using pure-Rust
/// stored-deflate zlib framing, exact Adler-32 checksum, and IEEE CRC32 chunks.
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, CardAssetError> {
    if width == 0 || height == 0 {
        return Err(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: 0,
            actual_len: rgba.len(),
        });
    }
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: usize::MAX,
            actual_len: rgba.len(),
        })?;
    let expected_len =
        row_bytes
            .checked_mul(height as usize)
            .ok_or(CardAssetError::InvalidImageBuffer {
                width,
                height,
                expected_len: usize::MAX,
                actual_len: rgba.len(),
            })?;
    if rgba.len() != expected_len {
        return Err(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len,
            actual_len: rgba.len(),
        });
    }

    // Prepend filter byte 0 (None) to each scanline.
    let filtered_len = row_bytes
        .checked_add(1)
        .and_then(|stride| stride.checked_mul(height as usize))
        .ok_or(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: usize::MAX,
            actual_len: rgba.len(),
        })?;
    let mut raw_scanlines = Vec::with_capacity(filtered_len);
    for row in 0..height as usize {
        raw_scanlines.push(0);
        let start = row * row_bytes;
        raw_scanlines.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    let zlib_data = encode_zlib_stored(&raw_scanlines);

    let mut out = Vec::with_capacity(PNG_SIGNATURE.len() + 12 + 13 + 12 + zlib_data.len() + 12);
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0_u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type RGBA
    ihdr[10] = 0; // compression method deflate
    ihdr[11] = 0; // filter method adaptive
    ihdr[12] = 0; // interlace none
    write_png_chunk(&mut out, *b"IHDR", &ihdr);
    write_png_chunk(&mut out, *b"IDAT", &zlib_data);
    write_png_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

/// Renders a deterministic procedural card thumbnail PNG keyed by card ID, color
/// identity, Path, and palette.
pub fn render_card_thumbnail_png(
    input: &CardAssetInput,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, CardAssetError> {
    if width == 0 || height == 0 || width > MAX_CARD_IMAGE_DIM || height > MAX_CARD_IMAGE_DIM {
        return Err(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: 0,
            actual_len: 0,
        });
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: usize::MAX,
            actual_len: 0,
        })?;
    let seed = fnv1a_64(input.spec.id.as_str().as_bytes())
        ^ u64::from(input.spec.color_identity.bits()).rotate_left(17)
        ^ (path_index(input.spec.path) as u64).rotate_left(31);
    let [pr, pg, pb] = input.palette_rgb;
    let [sr, sg, sb] = secondary_rgb(input.spec.color_identity.bits(), input.palette_rgb);
    let phase = ((seed & 0xFF) as f32 / 255.0) * TAU;
    let inv_w = 1.0_f32 / width as f32;
    let inv_h = 1.0_f32 / height as f32;

    let mut rgba = Vec::with_capacity(pixel_count);
    for y in 0..height {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..width {
            let u = (x as f32 + 0.5) * inv_w;
            let border = x < 2 || y < 2 || x + 2 >= width || y + 2 >= height;
            if border {
                rgba.extend_from_slice(&[pr, pg, pb, 255]);
                continue;
            }
            let dx = u - 0.5;
            let dy = v - 0.42;
            let dist = (dx * dx + dy * dy).sqrt();
            let wave = 0.5 + 0.5 * ((u * 9.0 + v * 7.0 + phase).sin() * (dist * 10.0).cos());
            let hex_x = ((u * 12.0).sin().abs()).min(1.0);
            let hex_y = ((v * 16.0).sin().abs()).min(1.0);
            let lattice = if (hex_x + hex_y) < 0.22 { 0.18 } else { 0.0 };
            let glow = (1.0 - dist * 1.65).clamp(0.0, 1.0);
            let blend = (v * 0.65 + wave * 0.25 + lattice).clamp(0.0, 1.0);

            let r = lerp_u8(pr, sr, blend) as f32 * (0.28 + 0.72 * glow) + lattice * 90.0;
            let g = lerp_u8(pg, sg, blend) as f32 * (0.28 + 0.72 * glow) + lattice * 90.0;
            let b = lerp_u8(pb, sb, blend) as f32 * (0.34 + 0.66 * glow) + lattice * 110.0;

            rgba.push(r.clamp(0.0, 255.0) as u8);
            rgba.push(g.clamp(0.0, 255.0) as u8);
            rgba.push(b.clamp(0.0, 255.0) as u8);
            rgba.push(255);
        }
    }

    encode_rgba_png(width, height, &rgba)
}

/// Renders a deterministic diagonal shimmer foil mask PNG scaled by card rarity.
pub fn render_foil_mask_png(
    input: &CardAssetInput,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, CardAssetError> {
    if width == 0 || height == 0 || width > MAX_CARD_IMAGE_DIM || height > MAX_CARD_IMAGE_DIM {
        return Err(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: 0,
            actual_len: 0,
        });
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(CardAssetError::InvalidImageBuffer {
            width,
            height,
            expected_len: usize::MAX,
            actual_len: 0,
        })?;
    let intensity = rarity_foil_opacity(input.spec.rarity);
    let seed = fnv1a_64(input.spec.id.as_str().as_bytes());
    let shift = ((seed >> 8) & 0xFF) as f32 / 255.0;
    let inv_w = 1.0_f32 / width as f32;
    let inv_h = 1.0_f32 / height as f32;

    let mut rgba = Vec::with_capacity(pixel_count);
    for y in 0..height {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..width {
            let u = (x as f32 + 0.5) * inv_w;
            let diag = (u * 5.0 + v * 4.0 + shift * TAU).sin() * 0.5 + 0.5;
            let prism_r = ((diag * TAU).sin() * 0.5 + 0.5) * intensity;
            let prism_g = ((diag * TAU + 2.094).sin() * 0.5 + 0.5) * intensity;
            let prism_b = ((diag * TAU + 4.188).sin() * 0.5 + 0.5) * intensity;
            let alpha = (diag * intensity * 255.0).clamp(0.0, 255.0) as u8;
            rgba.push((prism_r * 255.0).clamp(0.0, 255.0) as u8);
            rgba.push((prism_g * 255.0).clamp(0.0, 255.0) as u8);
            rgba.push((prism_b * 255.0).clamp(0.0, 255.0) as u8);
            rgba.push(alpha);
        }
    }

    encode_rgba_png(width, height, &rgba)
}

/// Packs all card thumbnails into a deterministic power-of-two atlas layout.
pub fn pack_card_atlas(
    inputs: &[CardAssetInput],
    thumb_width: u32,
    thumb_height: u32,
    max_atlas_dim: u32,
) -> Result<AtlasLayout, CardAssetError> {
    let rects: Vec<AtlasRectInput> = inputs
        .iter()
        .map(|input| AtlasRectInput {
            id: sanitize_card_id(input.spec.id.as_str()),
            width: thumb_width,
            height: thumb_height,
            padding: 2,
        })
        .collect();
    Ok(pack_pot_atlas(&rects, max_atlas_dim)?)
}

/// Builds typed Craft-suite upgrade plans (`VectorCraft`, `TextureCraft`, `MaterialCraft`, `FontCraft`).
pub fn build_card_craft_plans(
    set_code: &str,
    inputs: &[CardAssetInput],
    seed_base: u64,
) -> Result<Vec<ToolInvocationPlan>, CardAssetError> {
    let safe_set = sanitize_card_id(set_code);
    let svg_inputs: Vec<String> = inputs
        .iter()
        .map(|i| format!("svg/{}.svg", sanitize_card_id(i.spec.id.as_str())))
        .collect();
    let png_inputs: Vec<String> = inputs
        .iter()
        .map(|i| format!("png/{}.png", sanitize_card_id(i.spec.id.as_str())))
        .collect();

    let mut plans = Vec::with_capacity(4);
    let specs = [
        (
            format!("{safe_set}_vector_upgrade"),
            CraftTool::VectorCraft,
            "refine_frames",
            svg_inputs.clone(),
            ArtifactOutputSpec {
                logical_path: format!("vector/{safe_set}_frames.svg"),
                format: "svg".to_owned(),
                expected_compression: None,
            },
            seed_base ^ 0x101,
        ),
        (
            format!("{safe_set}_texture_atlas"),
            CraftTool::TextureCraft,
            "bake_atlas",
            png_inputs.clone(),
            ArtifactOutputSpec {
                logical_path: format!("atlas/{safe_set}_atlas.ktx2"),
                format: "ktx2".to_owned(),
                expected_compression: Some(CompressionFormat::Ktx2Uastc),
            },
            seed_base ^ 0x202,
        ),
        (
            format!("{safe_set}_material_pack"),
            CraftTool::MaterialCraft,
            "compile_pbr_foil",
            png_inputs,
            ArtifactOutputSpec {
                logical_path: format!("materials/{safe_set}_materials.json"),
                format: "json".to_owned(),
                expected_compression: Some(CompressionFormat::Bc7Linear),
            },
            seed_base ^ 0x303,
        ),
        (
            format!("{safe_set}_font_subset"),
            CraftTool::FontCraft,
            "subset_glyphs",
            svg_inputs,
            ArtifactOutputSpec {
                logical_path: format!("fonts/{safe_set}_rules.woff2"),
                format: "woff2".to_owned(),
                expected_compression: None,
            },
            seed_base ^ 0x404,
        ),
    ];

    for (job_id, tool, action, input_keys, output, seed) in specs {
        let mut parameters = BTreeMap::new();
        let _ = parameters.insert("set_code".to_owned(), safe_set.clone());
        let _ = parameters.insert("card_count".to_owned(), inputs.len().to_string());
        let plan = build_craft_plan(&CraftJobRequest {
            job_id,
            tool,
            mode: InvocationMode::CliArgs,
            action: action.to_owned(),
            input_keys,
            output_specs: vec![output],
            parameters,
            deterministic_seed: seed,
        })?;
        plans.push(plan);
    }

    Ok(plans)
}

/// Computes the standard IEEE 802.3 CRC32 digest used in PNG chunks.
#[must_use]
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Computes the exact Adler-32 checksum used inside zlib streams.
#[must_use]
pub fn adler32(bytes: &[u8]) -> u32 {
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % ADLER_MOD;
        s2 = (s2 + s1) % ADLER_MOD;
    }
    (s2 << 16) | s1
}

fn encode_zlib_stored(raw: &[u8]) -> Vec<u8> {
    let block_count = raw.len().max(1).div_ceil(MAX_STORED_BLOCK);
    let mut out = Vec::with_capacity(2 + raw.len() + block_count * 5 + 4);
    out.push(0x78); // CMF: deflate, 32K window
    out.push(0x01); // FLG: check bits valid ((0x7801 % 31) == 0), no dict

    if raw.is_empty() {
        out.push(0x01); // BFINAL=1, BTYPE=00
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0xFFFF_u16.to_le_bytes());
    } else {
        let mut offset = 0_usize;
        while offset < raw.len() {
            let end = (offset + MAX_STORED_BLOCK).min(raw.len());
            let chunk = &raw[offset..end];
            let is_final = u8::from(end == raw.len());
            let len = chunk.len() as u16;
            out.push(is_final);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
            offset = end;
        }
    }

    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn escape_xml(input: &str) -> String {
    ef_core::spoiler_norm::escape_xml_safe(input)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('\u{2026}');
        out
    }
}

fn wrap_lines(text: &str, max_cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        let cur_len = current.chars().count();
        if cur_len > 0 && cur_len + 1 + word_len > max_cols {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn write_mana_pips(svg: &mut String, bits: u8) {
    let colors = [
        (1 << 0, "#f8f4dc"),
        (1 << 1, "#3b82f6"),
        (1 << 2, "#6b5b7b"),
        (1 << 3, "#ef4444"),
        (1 << 4, "#22c55e"),
    ];
    let mut active: Vec<&str> = colors
        .into_iter()
        .filter_map(|(mask, hex)| (bits & mask != 0).then_some(hex))
        .collect();
    if active.is_empty() {
        active.push("#a1a1aa");
    }
    for (idx, hex) in active.into_iter().rev().enumerate() {
        let cx = 266.0 - idx as f32 * 14.0;
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx:.1}\" cy=\"36\" r=\"5.2\" fill=\"{hex}\" stroke=\"#0d101b\" stroke-width=\"1\"/>"
        );
    }
}

fn frame_gradient_colors(bits: u8, fallback: [u8; 3]) -> [String; 2] {
    let mut chosen = Vec::new();
    let mana_hex = [
        (1 << 0, "#d8cfa3"),
        (1 << 1, "#3366cc"),
        (1 << 2, "#4a3b5c"),
        (1 << 3, "#b83b3b"),
        (1 << 4, "#2d8a57"),
    ];
    for (mask, hex) in mana_hex {
        if bits & mask != 0 {
            chosen.push(hex.to_owned());
        }
    }
    match chosen.as_slice() {
        [] => [hex_rgb(fallback), "#404966".to_owned()],
        [only] => [only.clone(), hex_rgb(fallback)],
        [first, second, ..] => [first.clone(), second.clone()],
    }
}

fn secondary_rgb(bits: u8, primary: [u8; 3]) -> [u8; 3] {
    if bits & (1 << 1) != 0 {
        [52, 108, 204]
    } else if bits & (1 << 3) != 0 {
        [188, 62, 58]
    } else if bits & (1 << 4) != 0 {
        [48, 152, 92]
    } else if bits & (1 << 0) != 0 {
        [218, 206, 162]
    } else if bits & (1 << 2) != 0 {
        [90, 68, 126]
    } else {
        [
            primary[0].saturating_add(36),
            primary[1].saturating_add(24),
            primary[2].saturating_add(48),
        ]
    }
}

fn hex_rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn rarity_hex(rarity: CardRarity) -> &'static str {
    match rarity {
        CardRarity::Common => "#9aa5b4",
        CardRarity::Uncommon => "#67c1e6",
        CardRarity::Rare => "#f2c14e",
        CardRarity::Mythic => "#f97316",
    }
}

fn rarity_badge(rarity: CardRarity) -> &'static str {
    match rarity {
        CardRarity::Common => "C",
        CardRarity::Uncommon => "U",
        CardRarity::Rare => "R",
        CardRarity::Mythic => "M",
    }
}

fn rarity_foil_opacity(rarity: CardRarity) -> f32 {
    match rarity {
        CardRarity::Common => 0.12,
        CardRarity::Uncommon => 0.20,
        CardRarity::Rare => 0.34,
        CardRarity::Mythic => 0.48,
    }
}

fn element_hex(element: ElementalType) -> &'static str {
    match element {
        ElementalType::Physical => "#d4d4d8",
        ElementalType::Fire => "#f97316",
        ElementalType::Ice => "#38bdf8",
        ElementalType::Lightning => "#a855f7",
        ElementalType::Wind => "#34d399",
        ElementalType::Quantum => "#6366f1",
        ElementalType::Imaginary => "#facc15",
    }
}

fn path_index(path: PathIdentity) -> usize {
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

fn path_emblem_polygon(path: PathIdentity, cx: f32, cy: f32, radius: f32) -> String {
    let (sides, inner_ratio) = match path {
        PathIdentity::Destruction => (6, 0.55),
        PathIdentity::Preservation => (4, 0.92),
        PathIdentity::Hunt => (3, 0.48),
        PathIdentity::Abundance => (8, 0.78),
        PathIdentity::Nihility => (5, 0.42),
        PathIdentity::Elation => (7, 0.50),
        PathIdentity::Harmony => (6, 0.88),
        PathIdentity::Erudition => (8, 0.58),
        PathIdentity::Remembrance => (4, 0.60),
        PathIdentity::Propagation => (5, 0.74),
    };
    let total = sides * 2;
    let mut pts = Vec::with_capacity(total);
    for idx in 0..total {
        let angle = -std::f32::consts::FRAC_PI_2 + (idx as f32 / total as f32) * TAU;
        let r = if idx % 2 == 0 {
            radius
        } else {
            radius * inner_ratio
        };
        let x = cx + r * angle.cos();
        let y = cy + r * angle.sin();
        pts.push(format!("{x:.1},{y:.1}"));
    }
    pts.join(" ")
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let af = f32::from(a);
    let bf = f32::from(b);
    (af + (bf - af) * t).clamp(0.0, 255.0) as u8
}
