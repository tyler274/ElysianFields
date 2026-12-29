#![forbid(unsafe_code)]
//! Offline pure-CPU 3D card face composition upgrading `CardFaceTextureCache`
//! with crisp vector MTG mana pips (WUBRG/C/X/generic/T/hybrid/Phyrexian) and
//! MTG Arena-style metallic card frame bevels.
//!
//! Zero network calls, zero external fonts, zero panics on unknown/malformed
//! mana symbols, and strictly pure ASCII.

use ef_procedural_card_art::{
    CardFaceRasterInput, CardLayoutMotif, Rgba8Buffer, bake_count_badge_rgba8,
    render_card_face_with_layout_rgba8, render_mana_token_rgba8,
};

/// Maximum number of mana pip tokens composited onto a single 3D card title bar.
pub const MAX_CARD_FACE_PIP_TOKENS: usize = 12;

/// Source raster size passed to `ef_procedural_card_art::render_mana_token_rgba8`.
pub const CARD_FACE_PIP_RENDER_PX: u32 = 16;

/// Target pixel diameter of each composited mana pip on a `160x224` card face.
pub const CARD_FACE_PIP_TARGET_PX: u32 = 11;

/// Horizontal spacing in pixels between adjacent composited mana pips.
pub const CARD_FACE_PIP_GAP_PX: u32 = 1;

/// Vertical top offset placing composited mana pips inside the card title bar.
pub const CARD_FACE_PIP_TOP_Y: u32 = 12;

/// Right margin from the outer card face border to the rightmost mana pip.
pub const CARD_FACE_PIP_RIGHT_MARGIN_PX: u32 = 10;

/// Extracts balanced `{...}` mana symbol tokens from `mana_cost`.
///
/// Unclosed braces, empty tokens, and non-ASCII/control characters are skipped
/// gracefully with zero panics and bounded to [`MAX_CARD_FACE_PIP_TOKENS`].
#[must_use]
pub fn parse_mana_cost_tokens(mana_cost: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = mana_cost;
    while tokens.len() < MAX_CARD_FACE_PIP_TOKENS {
        let Some(open) = rest.find('{') else {
            break;
        };
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            break;
        };
        let raw_tok = after_open[..close].trim();
        let valid = !raw_tok.is_empty()
            && raw_tok.len() <= 8
            && raw_tok
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'/');
        if valid {
            tokens.push(raw_tok);
        }
        rest = &after_open[close + 1..];
    }
    tokens
}

#[inline]
fn blend_pixel_rgba8(buf: &mut Rgba8Buffer, x: u32, y: u32, src: [u8; 4]) {
    if x >= buf.width || y >= buf.height || src[3] == 0 {
        return;
    }
    let idx = ((y * buf.width + x) * 4) as usize;
    if idx + 3 >= buf.pixels.len() {
        return;
    }
    let sa = u32::from(src[3]);
    let inv = 255 - sa;
    for (c, &src_ch) in src.iter().enumerate().take(3) {
        let dst = u32::from(buf.pixels[idx + c]);
        let blended = (u32::from(src_ch) * sa + dst * inv + 127) / 255;
        buf.pixels[idx + c] = blended.min(255) as u8;
    }
    buf.pixels[idx + 3] = 255;
}

/// Applies a crisp 2-pixel MTG Arena card frame bevel (ivory/gold top-left
/// highlight, obsidian bottom-right shadow, plus metallic foil corner glints).
pub fn apply_arena_frame_bevel_rgba8(buf: &mut Rgba8Buffer, is_foil: bool) {
    let w = buf.width;
    let h = buf.height;
    if w < 8 || h < 8 {
        return;
    }
    let highlight = if is_foil {
        [248, 232, 174, 175]
    } else {
        [226, 230, 238, 115]
    };
    let shadow = [12, 14, 22, 165];
    let inner_rim = if is_foil {
        [110, 224, 250, 96]
    } else {
        [168, 176, 192, 68]
    };

    // Outer 1 px beveled rim: bright top/left, shadowed bottom/right.
    for x in 0..w {
        blend_pixel_rgba8(buf, x, 0, highlight);
        blend_pixel_rgba8(buf, x, h - 1, shadow);
    }
    for y in 0..h {
        blend_pixel_rgba8(buf, 0, y, highlight);
        blend_pixel_rgba8(buf, w - 1, y, shadow);
    }

    // Inner 1 px tactile Arena chamfer line.
    for x in 2..(w - 2) {
        blend_pixel_rgba8(buf, x, 2, inner_rim);
        blend_pixel_rgba8(buf, x, h - 3, shadow);
    }
    for y in 2..(h - 2) {
        blend_pixel_rgba8(buf, 2, y, inner_rim);
        blend_pixel_rgba8(buf, w - 3, y, shadow);
    }

    if is_foil {
        let glint = [255, 246, 206, 200];
        for d in 0..6 {
            blend_pixel_rgba8(buf, 1 + d, 1, glint);
            blend_pixel_rgba8(buf, 1, 1 + d, glint);
            blend_pixel_rgba8(buf, w - 2 - d, h - 2, glint);
            blend_pixel_rgba8(buf, w - 2, h - 2 - d, glint);
        }
    }
}

fn downsample_pip_rgba8(src: &Rgba8Buffer, dst_size: u32) -> Rgba8Buffer {
    let mut out = Rgba8Buffer::new(dst_size, dst_size, [0, 0, 0, 0]);
    if src.width == 0 || src.height == 0 || dst_size == 0 {
        return out;
    }
    for dy in 0..dst_size {
        let sy0 = (dy * src.height) / dst_size;
        let sy1 = (((dy + 1) * src.height) / dst_size)
            .max(sy0 + 1)
            .min(src.height);
        for dx in 0..dst_size {
            let sx0 = (dx * src.width) / dst_size;
            let sx1 = (((dx + 1) * src.width) / dst_size)
                .max(sx0 + 1)
                .min(src.width);
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let idx = ((sy * src.width + sx) * 4) as usize;
                    if idx + 3 < src.pixels.len() {
                        acc[0] += u32::from(src.pixels[idx]);
                        acc[1] += u32::from(src.pixels[idx + 1]);
                        acc[2] += u32::from(src.pixels[idx + 2]);
                        acc[3] += u32::from(src.pixels[idx + 3]);
                        count += 1;
                    }
                }
            }
            if let Some(d0) = acc[0].checked_div(count) {
                let d_idx = ((dy * dst_size + dx) * 4) as usize;
                out.pixels[d_idx] = d0 as u8;
                out.pixels[d_idx + 1] = acc[1].checked_div(count).unwrap_or(0) as u8;
                out.pixels[d_idx + 2] = acc[2].checked_div(count).unwrap_or(0) as u8;
                out.pixels[d_idx + 3] = acc[3].checked_div(count).unwrap_or(0) as u8;
            }
        }
    }
    out
}

/// Composites offline vector MTG mana pips right-aligned into the card title bar.
///
/// Returns the number of mana pip tokens actually drawn.
pub fn composite_mana_pips_rgba8(buf: &mut Rgba8Buffer, mana_cost: &str) -> usize {
    let tokens = parse_mana_cost_tokens(mana_cost);
    if tokens.is_empty() || buf.width < 32 || buf.height < 24 {
        return 0;
    }
    let pip_sz = CARD_FACE_PIP_TARGET_PX;
    let stride = pip_sz + CARD_FACE_PIP_GAP_PX;
    let max_fit =
        ((buf.width.saturating_sub(CARD_FACE_PIP_RIGHT_MARGIN_PX + 12)) / stride) as usize;
    let draw_count = tokens.len().min(max_fit);
    if draw_count == 0 {
        return 0;
    }

    let start_x = buf
        .width
        .saturating_sub(CARD_FACE_PIP_RIGHT_MARGIN_PX)
        .saturating_sub((draw_count as u32) * stride - CARD_FACE_PIP_GAP_PX);

    let mut drawn = 0usize;
    for (idx, token) in tokens.iter().take(draw_count).enumerate() {
        let hi_pip = render_mana_token_rgba8(token, CARD_FACE_PIP_RENDER_PX);
        let pip = downsample_pip_rgba8(&hi_pip, pip_sz);
        let dst_x0 = start_x + (idx as u32) * stride;
        for py in 0..pip.height {
            for px in 0..pip.width {
                let s_idx = ((py * pip.width + px) * 4) as usize;
                let src = [
                    pip.pixels[s_idx],
                    pip.pixels[s_idx + 1],
                    pip.pixels[s_idx + 2],
                    pip.pixels[s_idx + 3],
                ];
                blend_pixel_rgba8(buf, dst_x0 + px, CARD_FACE_PIP_TOP_Y + py, src);
            }
        }
        drawn += 1;
    }
    drawn
}

/// Sanitizes `mana_cost` before passing it into `ef_procedural_card_art`'s base
/// card-face rasterizer so non-WUBRGCX symbols (for example `{T}`, `{S}`, `{E}`,
/// `{UNKNOWN}`, or bare letters outside braces) cannot trigger unbounded recursion
/// in upstream `parse_mana_pips` / `mana_token_to_pip`.
///
/// Unknown valid `{...}` tokens are replaced with `{C}` so title-bar text width
/// reservation still matches the vector pips composited right afterward.
#[must_use]
pub fn sanitize_mana_cost_for_base_raster(mana_cost: &str) -> String {
    let mut out = String::new();
    for raw in parse_mana_cost_tokens(mana_cost) {
        let up = raw.to_ascii_uppercase();
        out.push('{');
        if matches!(up.as_str(), "W" | "U" | "B" | "R" | "G" | "C" | "X")
            || up.parse::<u8>().is_ok()
        {
            out.push_str(&up);
        } else if let Some((lhs, _)) = up.split_once('/')
            && matches!(lhs, "W" | "U" | "B" | "R" | "G" | "C" | "X")
        {
            out.push_str(lhs);
        } else {
            out.push('C');
        }
        out.push('}');
    }
    out
}

/// Renders a complete 3D card face texture with layout motif, Arena frame bevel,
/// offline vector mana pips, and optional token stack count badge.
#[must_use]
pub fn compose_card_face_with_pips_and_bevel(
    input: &CardFaceRasterInput,
    layout_motif: CardLayoutMotif,
    token_count: u64,
) -> Rgba8Buffer {
    let mut base_input = input.clone();
    base_input.mana_cost = sanitize_mana_cost_for_base_raster(&input.mana_cost);
    let mut face_buf = render_card_face_with_layout_rgba8(&base_input, layout_motif);
    apply_arena_frame_bevel_rgba8(&mut face_buf, input.is_foil_surface());
    let _ = composite_mana_pips_rgba8(&mut face_buf, &input.mana_cost);
    if token_count > 1 {
        bake_count_badge_rgba8(&mut face_buf, token_count);
    }
    face_buf
}

/// Computes a deterministic 64-bit FNV-1a checksum over a rasterized card face buffer.
#[must_use]
pub fn card_face_pixel_fnv1a64(buf: &Rgba8Buffer) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let prime: u64 = 0x0100_0000_01b3;
    for b in buf
        .width
        .to_le_bytes()
        .into_iter()
        .chain(buf.height.to_le_bytes())
        .chain(buf.pixels.iter().copied())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(prime);
    }
    h
}
