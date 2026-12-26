//! Self-contained, XML-escaped SVG card renderer driven directly by [`CardLayoutScene`].

use std::fmt::Write as _;

use crate::layout::{
    BPS_SCALE, CardLayoutScene, CardRenderLod, IconKind, LayerRole, RectBps, SceneIconCall,
    SceneRectLayer, SceneTextCall, TextAlign, TextRole, compose_card_layout,
};
use crate::model::{CardFrameStyle, CardRenderModel};

/// Escapes all five XML special characters (`&`, `<`, `>`, `"`, `'`).
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Renders a valid, self-contained SVG string for a card model at the requested LOD.
#[must_use]
pub fn render_card_svg(model: &CardRenderModel, lod: CardRenderLod) -> String {
    let scene = compose_card_layout(model, lod);
    render_card_svg_from_scene(model, &scene)
}

/// Renders a valid, self-contained SVG string directly from a precomputed [`CardLayoutScene`].
#[must_use]
pub fn render_card_svg_from_scene(model: &CardRenderModel, scene: &CardLayoutScene) -> String {
    let w = scene.aspect_width as f32;
    let h = scene.aspect_height as f32;
    let (vb_w, vb_h, offset_x, offset_y) = if scene.rotation_deg == 90 {
        let side = w.max(h);
        (side, side, (side - w) * 0.5, (side - h) * 0.5)
    } else {
        (w, h, 0.0, 0.0)
    };

    let title_esc = escape_xml(&model.title);
    let lod_key = escape_xml(scene.lod.key());
    let frame_key = escape_xml(&scene.frame_key);
    let aura_key = escape_xml(model.playable_aura.label());
    let is_hybrid = matches!(model.frame_style, CardFrameStyle::HybridSplit(_, _));

    let mut svg = String::with_capacity(6144);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {vb_w:.0} {vb_h:.0}\" width=\"{vb_w:.0}\" height=\"{vb_h:.0}\" data-lod=\"{lod_key}\" data-frame=\"{frame_key}\" data-aura=\"{aura_key}\" data-digest=\"{:016x}\">",
        scene.digest_fnv1a
    );
    let _ = writeln!(svg, "  <title>{title_esc}</title>");

    // Definitions: gradients for frame, art, foil shimmer, summoning-sick mist, hybrid split.
    let p = &scene.palette;
    let _ = writeln!(svg, "  <defs>");
    if is_hybrid {
        let _ = writeln!(
            svg,
            "    <linearGradient id=\"frame-grad\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"0%\">"
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"0%\" stop-color=\"{}\"/>",
            p.frame_start.to_hex_rgb()
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"49%\" stop-color=\"{}\"/>",
            p.frame_start.to_hex_rgb()
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"51%\" stop-color=\"{}\"/>",
            p.frame_end.to_hex_rgb()
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"100%\" stop-color=\"{}\"/>",
            p.frame_end.to_hex_rgb()
        );
        let _ = writeln!(svg, "    </linearGradient>");
    } else {
        let _ = writeln!(
            svg,
            "    <linearGradient id=\"frame-grad\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"0%\" stop-color=\"{}\" stop-opacity=\"{}\"/>",
            p.frame_start.to_hex_rgb(),
            p.frame_start.opacity_css()
        );
        let _ = writeln!(
            svg,
            "      <stop offset=\"100%\" stop-color=\"{}\" stop-opacity=\"{}\"/>",
            p.frame_end.to_hex_rgb(),
            p.frame_end.opacity_css()
        );
        let _ = writeln!(svg, "    </linearGradient>");
    }
    let _ = writeln!(
        svg,
        "    <radialGradient id=\"art-grad\" cx=\"50%\" cy=\"38%\" r=\"72%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"{}\"/>",
        p.art_start.to_hex_rgb()
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{}\"/>",
        p.art_end.to_hex_rgb()
    );
    let _ = writeln!(svg, "    </radialGradient>");
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"foil-grad\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"#ffffff\" stop-opacity=\"0.00\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"35%\" stop-color=\"#ffe4ff\" stop-opacity=\"0.28\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"55%\" stop-color=\"#c8f6ff\" stop-opacity=\"0.34\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"#ffffff\" stop-opacity=\"0.00\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"mist-grad\" x1=\"0%\" y1=\"0%\" x2=\"0%\" y2=\"100%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"#c4e0f8\" stop-opacity=\"0.46\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"#6a90c8\" stop-opacity=\"0.20\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(svg, "  </defs>");

    if scene.rotation_deg == 90 {
        let cx = vb_w * 0.5;
        let cy = vb_h * 0.5;
        let _ = writeln!(
            svg,
            "  <g transform=\"rotate(90 {cx:.1} {cy:.1}) translate({offset_x:.1} {offset_y:.1})\" data-tapped=\"true\">"
        );
    } else {
        let _ = writeln!(svg, "  <g>");
    }

    // Collect renderables sorted by z_order for exact painter-order consistency.
    enum Item<'a> {
        Layer(&'a SceneRectLayer),
        Icon(&'a SceneIconCall),
        Text(&'a SceneTextCall),
    }
    impl Item<'_> {
        fn z(&self) -> u16 {
            match self {
                Self::Layer(l) => l.z_order,
                Self::Icon(i) => i.z_order,
                Self::Text(t) => t.z_order,
            }
        }
    }

    let mut items = Vec::with_capacity(scene.layers.len() + scene.icons.len() + scene.texts.len());
    for l in &scene.layers {
        items.push(Item::Layer(l));
    }
    for i in &scene.icons {
        items.push(Item::Icon(i));
    }
    for t in &scene.texts {
        items.push(Item::Text(t));
    }
    items.sort_by_key(Item::z);

    for item in items {
        match item {
            Item::Layer(layer) => emit_layer(&mut svg, layer, model.art_seed, w, h),
            Item::Icon(icon) => emit_icon(&mut svg, icon, w, h),
            Item::Text(text) => emit_text(&mut svg, text, w, h),
        }
    }

    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

fn bps_to_px(v: u16, span: f32) -> f32 {
    (f32::from(v) / f32::from(BPS_SCALE)) * span
}

fn rect_px(r: RectBps, w: f32, h: f32) -> (f32, f32, f32, f32) {
    (
        bps_to_px(r.x, w),
        bps_to_px(r.y, h),
        bps_to_px(r.w, w),
        bps_to_px(r.h, h),
    )
}

fn emit_layer(svg: &mut String, layer: &SceneRectLayer, art_seed: u64, w: f32, h: f32) {
    let (x, y, rw, rh) = rect_px(layer.rect, w, h);
    let rx = bps_to_px(layer.corner_radius_bps, w.min(h));
    let id_esc = escape_xml(&layer.id);
    let role_esc = escape_xml(layer.role.key());

    let fill_attr = match layer.role {
        LayerRole::InnerBody => "url(#frame-grad)".to_string(),
        LayerRole::ArtWindow => "url(#art-grad)".to_string(),
        LayerRole::FoilSheen => "url(#foil-grad)".to_string(),
        LayerRole::SummoningSickMist => "url(#mist-grad)".to_string(),
        _ => layer.fill.to_hex_rgb(),
    };
    let opacity_attr = match layer.role {
        LayerRole::InnerBody
        | LayerRole::ArtWindow
        | LayerRole::FoilSheen
        | LayerRole::SummoningSickMist => String::new(),
        _ if layer.fill.a < 255 => format!(" fill-opacity=\"{}\"", layer.fill.opacity_css()),
        _ => String::new(),
    };
    let stroke_attr = match layer.border {
        Some(c) => {
            let sw = bps_to_px(layer.border_bps, w.min(h)).max(1.0);
            format!(
                " stroke=\"{}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{}\"",
                c.to_hex_rgb(),
                c.opacity_css()
            )
        }
        None => String::new(),
    };

    let _ = writeln!(
        svg,
        "    <rect id=\"{id_esc}\" data-role=\"{role_esc}\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" rx=\"{rx:.1}\" fill=\"{fill_attr}\"{opacity_attr}{stroke_attr}/>"
    );

    if layer.role == LayerRole::ArtWindow {
        emit_procedural_art(svg, x, y, rw, rh, art_seed, &layer.fill.to_hex_rgb());
    }
}

fn emit_procedural_art(
    svg: &mut String,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    seed: u64,
    accent_hex: &str,
) {
    let cx = x + rw * 0.5;
    let cy = y + rh * 0.52;
    let r1 = rw.min(rh) * 0.34;
    let r2 = rw.min(rh) * 0.19;
    let shift = ((seed % 11) as f32 - 5.0) * (rw * 0.02);
    let _ = writeln!(
        svg,
        "    <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r1:.1}\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.24\" stroke-width=\"1.2\"/>",
        cx + shift,
        cy
    );
    let _ = writeln!(
        svg,
        "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{accent_hex}\" fill-opacity=\"0.28\" stroke=\"#f8f2e2\" stroke-opacity=\"0.42\" stroke-width=\"1.0\"/>",
        cx + shift,
        cy - r2,
        cx + shift + r2,
        cy,
        cx + shift,
        cy + r2,
        cx + shift - r2,
        cy
    );
}

fn emit_icon(svg: &mut String, icon: &SceneIconCall, w: f32, h: f32) {
    let (x, y, iw, ih) = rect_px(icon.rect, w, h);
    let cx = x + iw * 0.5;
    let cy = y + ih * 0.5;
    let r = iw.min(ih) * 0.48;
    let id_esc = escape_xml(&icon.id);
    let label_esc = escape_xml(&icon.label);
    let stroke_hex = icon
        .stroke
        .map_or_else(|| "#1a1820".to_string(), |c| c.to_hex_rgb());

    match icon.kind {
        IconKind::ManaPip => {
            let _ = writeln!(
                svg,
                "    <circle id=\"{id_esc}\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{stroke_hex}\" stroke-width=\"1.0\"/>",
                icon.fill.to_hex_rgb()
            );
            if let Some(sec) = icon.secondary_fill {
                let _ = writeln!(
                    svg,
                    "    <path d=\"M {cx:.1} {:.1} A {r:.1} {r:.1} 0 0 1 {cx:.1} {:.1} Z\" fill=\"{}\"/>",
                    cy - r,
                    cy + r,
                    sec.to_hex_rgb()
                );
            }
            let fs = (r * 1.05).max(7.0);
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{fs:.1}\" font-weight=\"700\" fill=\"#18161a\" text-anchor=\"middle\">{label_esc}</text>",
                cy + fs * 0.34
            );
        }
        IconKind::LegalityDot => {
            let _ = writeln!(
                svg,
                "    <circle id=\"{id_esc}\" data-legality=\"{label_esc}\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{stroke_hex}\" stroke-width=\"1.0\"/>",
                icon.fill.to_hex_rgb()
            );
        }
        IconKind::RaritySet
        | IconKind::PathCrest
        | IconKind::KeywordGlyph
        | IconKind::TappedIndicator
        | IconKind::DfcFaceBadge => {
            let _ = writeln!(
                svg,
                "    <polygon id=\"{id_esc}\" points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{}\" stroke=\"{stroke_hex}\" stroke-width=\"1.2\"/>",
                cy - r,
                cx + r,
                cy + r,
                cx - r,
                icon.fill.to_hex_rgb()
            );
            let fs = (r * 0.92).max(7.5);
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{fs:.1}\" font-weight=\"700\" fill=\"#f8f4ea\" text-anchor=\"middle\">{label_esc}</text>",
                cy + fs * 0.34
            );
        }
    }
}

fn emit_text(svg: &mut String, text: &SceneTextCall, w: f32, h: f32) {
    let (x, y, tw, th) = rect_px(text.rect, w, h);
    let font_size = bps_to_px(text.font_size_bps, h).max(7.5);
    let anchor = match text.align {
        TextAlign::Left => "start",
        TextAlign::Center => "middle",
        TextAlign::Right => "end",
    };
    let tx = match text.align {
        TextAlign::Left => x,
        TextAlign::Center => x + tw * 0.5,
        TextAlign::Right => x + tw,
    };
    let weight = if text.bold { "700" } else { "400" };
    let style_attr = if text.italic {
        " font-style=\"italic\""
    } else {
        ""
    };
    let fill = text.color.to_hex_rgb();
    let id_esc = escape_xml(&text.id);

    let multiline = matches!(
        text.role,
        TextRole::Oracle | TextRole::Flavor | TextRole::LoyaltyText | TextRole::SagaText
    );
    if multiline {
        let chars_per_line = ((tw / (font_size * 0.52)).floor() as usize).max(12);
        let max_lines = ((th / (font_size * 1.28)).floor() as usize).max(1);
        let lines = wrap_lines(&text.text, chars_per_line, max_lines);
        let _ = writeln!(
            svg,
            "    <text id=\"{id_esc}\" x=\"{tx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\"{style_attr} fill=\"{fill}\" text-anchor=\"{anchor}\">",
            y + font_size
        );
        for (idx, line) in lines.iter().enumerate() {
            let line_esc = escape_xml(line);
            let dy = if idx == 0 { 0.0 } else { font_size * 1.26 };
            let _ = writeln!(
                svg,
                "      <tspan x=\"{tx:.1}\" dy=\"{dy:.1}\">{line_esc}</tspan>"
            );
        }
        let _ = writeln!(svg, "    </text>");
    } else {
        let escaped = escape_xml(&text.text);
        let ty = y + th * 0.5 + font_size * 0.34;
        let _ = writeln!(
            svg,
            "    <text id=\"{id_esc}\" x=\"{tx:.1}\" y=\"{ty:.1}\" font-family=\"sans-serif\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\"{style_attr} fill=\"{fill}\" text-anchor=\"{anchor}\">{escaped}</text>"
        );
    }
}

fn wrap_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let candidate_len = if current.is_empty() {
                word.chars().count()
            } else {
                current.chars().count() + 1 + word.chars().count()
            };
            if candidate_len > max_chars && !current.is_empty() {
                lines.push(current);
                if lines.len() >= max_lines {
                    return lines;
                }
                current = word.to_string();
            } else {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            lines.push(current);
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
