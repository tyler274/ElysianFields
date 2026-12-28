//! Self-contained, XML-escaped SVG card renderer driven directly by [`CardLayoutScene`].

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::layout::{
    BPS_SCALE, CardLayoutScene, CardRenderLod, IconKind, LayerRole, RectBps, SceneIconCall,
    SceneRectLayer, SceneTextCall, TextAlign, TextRole, compose_card_layout,
};
use crate::model::{CardFrameStyle, CardRenderModel, HsrPathAccent};

/// Escapes all five XML special characters (`&`, `<`, `>`, `"`, `'`) while stripping
/// XML-invalid control characters (preserving `\n`, `\r`, `\t`) and invisible/bidi
/// format characters.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    ef_core::spoiler_norm::escape_xml_safe(input)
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

    // Precompute single-line clip/truncation specs so <clipPath> definitions live inside <defs>.
    let mut single_line_specs: HashMap<&str, SingleLineSpec> = HashMap::new();
    for text in &scene.texts {
        if !is_multiline_role(text.role)
            && let Some(spec) = compute_single_line_spec(scene, text, w, h)
        {
            single_line_specs.insert(text.id.as_str(), spec);
        }
    }

    let scope = card_svg_scope(scene.digest_fnv1a, model.art_seed);
    let frame_grad_id = scoped_id(scope, "frame-grad");
    let art_grad_id = scoped_id(scope, "art-grad");
    let foil_grad_id = scoped_id(scope, "foil-grad");
    let mist_grad_id = scoped_id(scope, "mist-grad");

    // Definitions: gradients for frame, art, foil shimmer, summoning-sick mist, hybrid split, and text clips.
    let p = &scene.palette;
    let _ = writeln!(svg, "  <defs>");
    if is_hybrid {
        let _ = writeln!(
            svg,
            "    <linearGradient id=\"{frame_grad_id}\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"0%\">"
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
            "    <linearGradient id=\"{frame_grad_id}\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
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
        "    <radialGradient id=\"{art_grad_id}\" cx=\"50%\" cy=\"38%\" r=\"72%\">"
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
        "    <linearGradient id=\"{foil_grad_id}\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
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
        "    <linearGradient id=\"{mist_grad_id}\" x1=\"0%\" y1=\"0%\" x2=\"0%\" y2=\"100%\">"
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
    for text in &scene.texts {
        if let Some(spec) = single_line_specs.get(text.id.as_str())
            && spec.needs_clip
        {
            let clip_id = text_clip_id(scope, &text.id);
            let _ = writeln!(
                svg,
                "    <clipPath id=\"{clip_id}\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\"/></clipPath>",
                spec.clip_x, spec.clip_y, spec.clip_w, spec.clip_h
            );
        }
    }
    if let Some(art_layer) = scene.layers.iter().find(|l| l.role == LayerRole::ArtWindow) {
        let (ax, ay, aw, ah) = rect_px(art_layer.rect, w, h);
        let arx = bps_to_px(art_layer.corner_radius_bps, w.min(h));
        let art_clip_id = art_window_clip_id(scope);
        let _ = writeln!(
            svg,
            "    <clipPath id=\"{art_clip_id}\"><rect x=\"{ax:.1}\" y=\"{ay:.1}\" width=\"{aw:.1}\" height=\"{ah:.1}\" rx=\"{arx:.1}\"/></clipPath>"
        );
    }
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
            Item::Layer(layer) => emit_layer(&mut svg, layer, model, scope, w, h),
            Item::Icon(icon) => emit_icon(&mut svg, icon, scope, w, h),
            Item::Text(text) => emit_text(
                &mut svg,
                text,
                w,
                h,
                scope,
                single_line_specs.get(text.id.as_str()),
            ),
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

fn card_svg_scope(scene_digest: u64, art_seed: u64) -> u64 {
    scene_digest ^ art_seed.rotate_left(33)
}

fn scoped_id(scope: u64, raw_id: &str) -> String {
    format!("c{scope:016x}-{}", escape_xml(raw_id))
}

fn emit_layer(
    svg: &mut String,
    layer: &SceneRectLayer,
    model: &CardRenderModel,
    scope: u64,
    w: f32,
    h: f32,
) {
    let (x, y, rw, rh) = rect_px(layer.rect, w, h);
    let rx = bps_to_px(layer.corner_radius_bps, w.min(h));
    let id_esc = scoped_id(scope, &layer.id);
    let role_esc = escape_xml(layer.role.key());

    let fill_attr = match layer.role {
        LayerRole::InnerBody => format!("url(#{})", scoped_id(scope, "frame-grad")),
        LayerRole::ArtWindow => format!("url(#{})", scoped_id(scope, "art-grad")),
        LayerRole::FoilSheen => format!("url(#{})", scoped_id(scope, "foil-grad")),
        LayerRole::SummoningSickMist => format!("url(#{})", scoped_id(scope, "mist-grad")),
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

    if layer.role == LayerRole::InnerBody && rw > 32.0 && rh > 32.0 {
        let inset = (w.min(h) * 0.014).clamp(1.5, 4.0);
        let irx = (rx - inset * 0.5).max(1.0);
        let _ = writeln!(
            svg,
            "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{irx:.1}\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.18\" stroke-width=\"0.9\"/>",
            x + inset,
            y + inset,
            rw - inset * 2.0,
            rh - inset * 2.0,
        );
    }

    if layer.role == LayerRole::ArtWindow {
        emit_procedural_art(svg, model, scope, x, y, rw, rh);
        if !stroke_attr.is_empty() {
            let _ = writeln!(
                svg,
                "    <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" rx=\"{rx:.1}\" fill=\"none\"{stroke_attr}/>"
            );
        }
    }
}

fn art_window_clip_id(scope: u64) -> String {
    format!("art-clip-{scope:016x}")
}

fn color_identity_code(model: &CardRenderModel) -> String {
    if model.color_identity.is_empty() {
        "C".to_string()
    } else {
        model
            .color_identity
            .iter()
            .map(|c| c.code())
            .collect::<String>()
    }
}

fn extract_xml_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn emit_procedural_art(
    svg: &mut String,
    model: &CardRenderModel,
    card_scope: u64,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
) {
    let color_id = color_identity_code(model);
    let hsr_path = model.hsr_path_accent.map(HsrPathAccent::label);
    let raw_art = ef_procedural_card_art::render_card_art_for_card(
        &model.title,
        &model.typeline,
        &color_id,
        hsr_path,
    );

    let Some(open_end) = raw_art.find('>') else {
        return;
    };
    let open_tag = &raw_art[..=open_end];
    let subject = escape_xml(extract_xml_attr(open_tag, "data-subject").unwrap_or("unknown"));
    let backdrop = escape_xml(extract_xml_attr(open_tag, "data-backdrop").unwrap_or("unknown"));
    let art_digest_hex = extract_xml_attr(open_tag, "data-digest").unwrap_or("0000000000000000");
    let art_digest_hex_esc = escape_xml(art_digest_hex);
    let art_digest = u64::from_str_radix(art_digest_hex, 16).unwrap_or(0);

    // Strip the nested <title> so screen readers announce the outer card title cleanly.
    let mut inner = raw_art[open_end + 1..].to_string();
    if let (Some(t_start), Some(t_end)) = (inner.find("<title>"), inner.find("</title>"))
        && t_start < t_end
    {
        let remove_end = t_end + "</title>".len();
        inner.replace_range(t_start..remove_end, "");
    }

    // Re-scope the procedural art's internal <defs> IDs with the combined card+scene+seed digest
    // so multiple cards (or the same card at different LODs/seeds) never collide in the DOM.
    let old_prefix = format!("a{art_digest_hex}-");
    let scope = art_digest ^ card_scope.rotate_left(17);
    let new_prefix = format!("pa{scope:016x}-");
    let scoped_inner = inner.trim_start().replace(&old_prefix, &new_prefix);
    let art_clip_id = art_window_clip_id(card_scope);

    let _ = writeln!(svg, "    <g clip-path=\"url(#{art_clip_id})\">");
    let _ = writeln!(
        svg,
        "      <svg x=\"{x:.1}\" y=\"{y:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" viewBox=\"0 0 320 200\" preserveAspectRatio=\"xMidYMid slice\" data-subject=\"{subject}\" data-backdrop=\"{backdrop}\" data-digest=\"{art_digest_hex_esc}\">"
    );
    let _ = writeln!(svg, "        {}", scoped_inner.trim_end());
    let _ = writeln!(svg, "    </g>");
}

fn emit_icon(svg: &mut String, icon: &SceneIconCall, scope: u64, w: f32, h: f32) {
    let (x, y, iw, ih) = rect_px(icon.rect, w, h);
    let cx = x + iw * 0.5;
    let cy = y + ih * 0.5;
    let r = iw.min(ih) * 0.48;
    let id_esc = scoped_id(scope, &icon.id);
    let label_esc = escape_xml(&icon.label);
    let stroke_hex = icon
        .stroke
        .map_or_else(|| "#1a1820".to_string(), |c| c.to_hex_rgb());

    match icon.kind {
        IconKind::ManaPip => {
            let fill_hex = icon.fill.to_hex_rgb();
            let _ = writeln!(
                svg,
                "    <circle id=\"{id_esc}\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{fill_hex}\" stroke=\"{stroke_hex}\" stroke-width=\"1.0\"/>"
            );
            if let Some(sec) = icon.secondary_fill {
                let d_diag = r * std::f32::consts::FRAC_1_SQRT_2;
                let _ = writeln!(
                    svg,
                    "    <path d=\"M {:.1} {:.1} A {r:.1} {r:.1} 0 0 1 {:.1} {:.1} Z\" fill=\"{}\"/>",
                    cx + d_diag,
                    cy - d_diag,
                    cx - d_diag,
                    cy + d_diag,
                    sec.to_hex_rgb()
                );
                let _ = writeln!(
                    svg,
                    "    <line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{stroke_hex}\" stroke-width=\"0.8\" stroke-opacity=\"0.65\"/>",
                    cx + d_diag * 0.96,
                    cy - d_diag * 0.96,
                    cx - d_diag * 0.96,
                    cy + d_diag * 0.96,
                );
                let _ = writeln!(
                    svg,
                    "    <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"none\" stroke=\"{stroke_hex}\" stroke-width=\"1.0\"/>"
                );
            }
            let glyph_fg = "#18161a";
            let g = r * 0.72;
            match icon.label.as_str() {
                "W" => {
                    let _ = writeln!(
                        svg,
                        "    <polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{cy:.1} {:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{cy:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{glyph_fg}\"/><circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"{fill_hex}\"/>",
                        cy - g,
                        cx + g * 0.24,
                        cy - g * 0.36,
                        cx + g * 0.86,
                        cy - g * 0.56,
                        cx + g * 0.40,
                        cx + g * 0.86,
                        cy + g * 0.56,
                        cx + g * 0.24,
                        cy + g * 0.36,
                        cy + g,
                        cx - g * 0.24,
                        cy + g * 0.36,
                        cx - g * 0.86,
                        cy + g * 0.56,
                        cx - g * 0.40,
                        cx - g * 0.86,
                        cy - g * 0.56,
                        cx - g * 0.24,
                        cy - g * 0.36,
                        g * 0.26,
                    );
                }
                "U" => {
                    let _ = writeln!(
                        svg,
                        "    <path d=\"M{cx:.1},{:.1} C{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} A{:.1},{:.1} 0 1,1 {:.1},{:.1} C{:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} Z\" fill=\"{glyph_fg}\"/>",
                        cy - g * 0.94,
                        cx + g * 0.38,
                        cy - g * 0.38,
                        cx + g * 0.68,
                        cy + g * 0.02,
                        cx + g * 0.68,
                        cy + g * 0.34,
                        g * 0.68,
                        g * 0.68,
                        cx - g * 0.68,
                        cy + g * 0.34,
                        cx - g * 0.68,
                        cy + g * 0.02,
                        cx - g * 0.38,
                        cy - g * 0.38,
                        cy - g * 0.94,
                    );
                }
                "B" => {
                    let _ = writeln!(
                        svg,
                        "    <path d=\"M{:.1},{:.1} A{:.1},{:.1} 0 1,0 {:.1},{:.1} A{:.1},{:.1} 0 1,1 {:.1},{:.1} Z\" fill=\"{glyph_fg}\"/><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{glyph_fg}\"/>",
                        cx + g * 0.26,
                        cy - g * 0.84,
                        g * 0.84,
                        g * 0.84,
                        cx + g * 0.26,
                        cy + g * 0.84,
                        g * 0.62,
                        g * 0.72,
                        cx + g * 0.26,
                        cy - g * 0.84,
                        cx + g * 0.28,
                        cy - g * 0.86,
                        g * 0.22,
                        g * 1.72,
                        g * 0.09,
                    );
                }
                "R" => {
                    let _ = writeln!(
                        svg,
                        "    <polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{glyph_fg}\"/><polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{fill_hex}\"/>",
                        cy - g * 0.94,
                        cx + g * 0.76,
                        cy + g * 0.28,
                        cx + g * 0.38,
                        cy + g * 0.86,
                        cy + g * 0.56,
                        cx - g * 0.38,
                        cy + g * 0.86,
                        cx - g * 0.76,
                        cy + g * 0.28,
                        cy - g * 0.04,
                        cx + g * 0.30,
                        cy + g * 0.62,
                        cx - g * 0.30,
                        cy + g * 0.62,
                    );
                }
                "G" => {
                    let _ = writeln!(
                        svg,
                        "    <polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"none\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\"/><line x1=\"{cx:.1}\" y1=\"{:.1}\" x2=\"{cx:.1}\" y2=\"{:.1}\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        cy - g * 0.86,
                        cx + g * 0.74,
                        cy - g * 0.38,
                        cx + g * 0.74,
                        cy + g * 0.38,
                        cy + g * 0.74,
                        cx - g * 0.74,
                        cy + g * 0.38,
                        cx - g * 0.74,
                        cy - g * 0.38,
                        (r * 0.17).max(1.0),
                        cy - g * 0.76,
                        cy + g * 0.96,
                        (r * 0.17).max(1.0),
                    );
                }
                "C" => {
                    let _ = writeln!(
                        svg,
                        "    <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"none\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\"/><polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{glyph_fg}\"/>",
                        cy - g * 0.92,
                        cx + g * 0.84,
                        cy + g * 0.92,
                        cx - g * 0.84,
                        (r * 0.18).max(1.0),
                        cy - g * 0.42,
                        cx + g * 0.38,
                        cy + g * 0.42,
                        cx - g * 0.38,
                    );
                }
                "T" => {
                    let _ = writeln!(
                        svg,
                        "    <path d=\"M{:.1},{:.1} A{:.1},{:.1} 0 1,1 {:.1},{:.1}\" fill=\"none\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/><polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{glyph_fg}\"/>",
                        cx - g * 0.56,
                        cy + g * 0.28,
                        g * 0.62,
                        g * 0.62,
                        cx + g * 0.56,
                        cy - g * 0.18,
                        (r * 0.20).max(1.1),
                        cx + g * 0.76,
                        cy + g * 0.20,
                        cx + g * 0.20,
                        cy - g * 0.18,
                        cx + g * 0.82,
                        cy - g * 0.38,
                    );
                }
                "Q" => {
                    let _ = writeln!(
                        svg,
                        "    <path d=\"M{:.1},{:.1} A{:.1},{:.1} 0 1,0 {:.1},{:.1}\" fill=\"none\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/><polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{glyph_fg}\"/>",
                        cx + g * 0.56,
                        cy + g * 0.28,
                        g * 0.62,
                        g * 0.62,
                        cx - g * 0.56,
                        cy - g * 0.18,
                        (r * 0.20).max(1.1),
                        cx - g * 0.76,
                        cy + g * 0.20,
                        cx - g * 0.20,
                        cy - g * 0.18,
                        cx - g * 0.82,
                        cy - g * 0.38,
                    );
                }
                "S" => {
                    let _ = writeln!(
                        svg,
                        "    <line x1=\"{cx:.1}\" y1=\"{:.1}\" x2=\"{cx:.1}\" y2=\"{:.1}\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/><line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/><line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        cy - g * 0.90,
                        cy + g * 0.90,
                        (r * 0.16).max(1.0),
                        cx - g * 0.78,
                        cy - g * 0.45,
                        cx + g * 0.78,
                        cy + g * 0.45,
                        (r * 0.16).max(1.0),
                        cx + g * 0.78,
                        cy - g * 0.45,
                        cx - g * 0.78,
                        cy + g * 0.45,
                        (r * 0.16).max(1.0),
                    );
                }
                "E" => {
                    let _ = writeln!(
                        svg,
                        "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{glyph_fg}\"/>",
                        cx + g * 0.20,
                        cy - g * 0.94,
                        cx - g * 0.62,
                        cy + g * 0.12,
                        cx - g * 0.06,
                        cy + g * 0.12,
                        cx - g * 0.24,
                        cy + g * 0.94,
                        cx + g * 0.62,
                        cy - g * 0.14,
                        cx + g * 0.06,
                        cy - g * 0.14,
                    );
                }
                label if label.ends_with("/P") => {
                    let _ = writeln!(
                        svg,
                        "    <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\"/><line x1=\"{cx:.1}\" y1=\"{:.1}\" x2=\"{cx:.1}\" y2=\"{:.1}\" stroke=\"{glyph_fg}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        g * 0.64,
                        (r * 0.19).max(1.0),
                        cy - g * 0.98,
                        cy + g * 0.98,
                        (r * 0.21).max(1.1),
                    );
                }
                _ => {
                    let fs = match icon.label.len() {
                        1 => (r * 1.12).max(7.0),
                        2 => (r * 0.96).max(6.5),
                        _ => (r * 0.72).max(5.5),
                    };
                    let _ = writeln!(
                        svg,
                        "    <text x=\"{cx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{fs:.1}\" font-weight=\"700\" fill=\"{glyph_fg}\" text-anchor=\"middle\">{label_esc}</text>",
                        cy + fs * 0.34
                    );
                }
            }
        }
        IconKind::LegalityDot => {
            let _ = writeln!(
                svg,
                "    <circle id=\"{id_esc}\" data-legality=\"{label_esc}\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{stroke_hex}\" stroke-width=\"1.0\"/>",
                icon.fill.to_hex_rgb()
            );
        }
        IconKind::PathCrest => {
            let primary = icon.fill.to_hex_rgb();
            let bg = icon
                .secondary_fill
                .map_or_else(|| "#141622".to_string(), |c| c.to_hex_rgb());
            let _ = writeln!(svg, "    <g id=\"{id_esc}\" data-path=\"{label_esc}\">");
            let _ = writeln!(
                svg,
                "      <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{bg}\" stroke=\"{primary}\" stroke-width=\"1.5\"/>"
            );
            let g = r * 0.68;
            match icon.label.as_str() {
                "P" => {
                    // Preservation: hexagonal amber bastion shield + inner diamond core.
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{primary}\" stroke=\"{stroke_hex}\" stroke-width=\"0.9\"/>",
                        cy - g,
                        cx + g * 0.82,
                        cy - g * 0.42,
                        cx + g * 0.68,
                        cy + g * 0.48,
                        cy + g * 0.96,
                        cx - g * 0.68,
                        cy + g * 0.48,
                        cx - g * 0.82,
                        cy - g * 0.42,
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{stroke_hex}\"/>",
                        cy - g * 0.42,
                        cx + g * 0.30,
                        cy + g * 0.42,
                        cx - g * 0.30,
                    );
                }
                "H" => {
                    // Hunt: curved cyan bow arc + diagonal starlight arrow.
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1}\" fill=\"none\" stroke=\"{primary}\" stroke-width=\"1.6\" stroke-linecap=\"round\"/>",
                        cx - g * 0.60,
                        cy - g * 0.66,
                        cx + g * 0.56,
                        cy - g * 0.20,
                        cx + g * 0.26,
                        cy + g * 0.72,
                    );
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{:.1},{:.1} L{:.1},{:.1}\" stroke=\"{stroke_hex}\" stroke-width=\"1.3\" stroke-linecap=\"round\"/>",
                        cx - g * 0.72,
                        cy + g * 0.66,
                        cx + g * 0.66,
                        cy - g * 0.64,
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{primary}\"/>",
                        cx + g * 0.86,
                        cy - g * 0.82,
                        cx + g * 0.32,
                        cy - g * 0.62,
                        cx + g * 0.62,
                        cy - g * 0.28,
                    );
                }
                "E" => {
                    // Erudition: astrolabe gear ring + crossed orbits + pupil core.
                    let _ = writeln!(
                        svg,
                        "      <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{primary}\" stroke-width=\"1.4\" stroke-dasharray=\"2.6 1.8\"/>",
                        g * 0.82
                    );
                    let _ = writeln!(
                        svg,
                        "      <ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"{stroke_hex}\" stroke-width=\"0.9\"/>",
                        g * 0.72,
                        g * 0.30
                    );
                    let _ = writeln!(
                        svg,
                        "      <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"{stroke_hex}\"/>",
                        g * 0.22
                    );
                }
                "M" => {
                    // Harmony: concentric rings + intersecting chord wave + diamond core.
                    let _ = writeln!(
                        svg,
                        "      <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{primary}\" stroke-width=\"1.2\"/>",
                        g * 0.80
                    );
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{:.1},{cy:.1} Q{:.1},{:.1} {cx:.1},{cy:.1} T{:.1},{cy:.1}\" fill=\"none\" stroke=\"{stroke_hex}\" stroke-width=\"1.2\"/>",
                        cx - g * 0.88,
                        cx - g * 0.44,
                        cy - g * 0.68,
                        cx + g * 0.88
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{primary}\"/>",
                        cy - g * 0.36,
                        cx + g * 0.26,
                        cy + g * 0.36,
                        cx - g * 0.26
                    );
                }
                "N" => {
                    // Nihility: tilted accretion disk + violet rim + obsidian black hole.
                    let _ = writeln!(
                        svg,
                        "      <ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"{primary}\" stroke-width=\"1.4\" transform=\"rotate(-18 {cx:.1} {cy:.1})\"/>",
                        g * 0.96,
                        g * 0.28
                    );
                    let _ = writeln!(
                        svg,
                        "      <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.1}\" fill=\"{bg}\" stroke=\"{stroke_hex}\" stroke-width=\"1.2\"/>",
                        g * 0.46
                    );
                }
                "A" => {
                    // Abundance: three-tier jade lotus petals + core pearl.
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{cx:.1},{:.1} Q{:.1},{:.1} {cx:.1},{:.1} Q{:.1},{:.1} {cx:.1},{:.1} Z\" fill=\"{primary}\"/>",
                        cy + g * 0.78,
                        cx - g * 0.56,
                        cy - g * 0.08,
                        cy - g * 0.88,
                        cx + g * 0.56,
                        cy - g * 0.08,
                        cy + g * 0.78,
                    );
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{cx:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1} Q{:.1},{:.1} {cx:.1},{:.1} Z\" fill=\"{primary}\" fill-opacity=\"0.78\"/>",
                        cy + g * 0.70,
                        cx - g * 0.88,
                        cy + g * 0.32,
                        cx - g * 0.72,
                        cy - g * 0.26,
                        cx - g * 0.28,
                        cy + g * 0.20,
                        cy + g * 0.70,
                    );
                    let _ = writeln!(
                        svg,
                        "      <path d=\"M{cx:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1} Q{:.1},{:.1} {cx:.1},{:.1} Z\" fill=\"{primary}\" fill-opacity=\"0.78\"/>",
                        cy + g * 0.70,
                        cx + g * 0.88,
                        cy + g * 0.32,
                        cx + g * 0.72,
                        cy - g * 0.26,
                        cx + g * 0.28,
                        cy + g * 0.20,
                        cy + g * 0.70,
                    );
                    let _ = writeln!(
                        svg,
                        "      <circle cx=\"{cx:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{stroke_hex}\"/>",
                        cy + g * 0.08,
                        g * 0.20
                    );
                }
                "D" => {
                    // Destruction: jagged shatter starburst + inner spark diamond.
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {cx:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{primary}\" stroke=\"{stroke_hex}\" stroke-width=\"0.8\"/>",
                        cy - g * 0.96,
                        cx + g * 0.24,
                        cy - g * 0.32,
                        cx + g * 0.86,
                        cy - g * 0.42,
                        cx + g * 0.34,
                        cy + g * 0.16,
                        cx + g * 0.66,
                        cy + g * 0.82,
                        cy + g * 0.40,
                        cx - g * 0.66,
                        cy + g * 0.82,
                        cx - g * 0.34,
                        cy + g * 0.16,
                        cx - g * 0.86,
                        cy - g * 0.42,
                        cx - g * 0.24,
                        cy - g * 0.32,
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{stroke_hex}\"/>",
                        cy - g * 0.26,
                        cx + g * 0.22,
                        cy + g * 0.26,
                        cx - g * 0.22,
                    );
                }
                "R" => {
                    // Remembrance: faceted frost-glass diamond prism + side shards.
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{primary}\" stroke=\"{stroke_hex}\" stroke-width=\"0.9\"/>",
                        cy - g * 0.92,
                        cx + g * 0.56,
                        cy + g * 0.92,
                        cx - g * 0.56,
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1}\" fill=\"{stroke_hex}\" fill-opacity=\"0.65\"/>",
                        cy - g * 0.92,
                        cx - g * 0.56,
                        cy + g * 0.92,
                    );
                    let _ = writeln!(
                        svg,
                        "      <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{stroke_hex}\"/>",
                        cx - g * 0.78,
                        cy - g * 0.44,
                        cx - g * 0.62,
                        cy - g * 0.22,
                        cx - g * 0.78,
                        cy,
                        cx - g * 0.94,
                        cy - g * 0.22,
                    );
                }
                _ => {
                    let fs = (r * 0.92).max(7.5);
                    let _ = writeln!(
                        svg,
                        "      <text x=\"{cx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{fs:.1}\" font-weight=\"700\" fill=\"{stroke_hex}\" text-anchor=\"middle\">{label_esc}</text>",
                        cy + fs * 0.34
                    );
                }
            }
            let _ = writeln!(svg, "    </g>");
        }
        IconKind::DfcFaceBadge => {
            let is_back = icon.label == "[B]";
            let glyph_hex = icon.fill.to_hex_rgb();
            let bg_hex = icon
                .secondary_fill
                .map_or_else(|| "#10121c".to_string(), |c| c.to_hex_rgb());
            let gx = x + (ih * 0.52);
            let gy = cy;
            let gr = (ih * 0.32).max(3.2);
            let _ = writeln!(
                svg,
                "    <g id=\"{id_esc}\" data-dfc-badge=\"{label_esc}\">"
            );
            if is_back {
                // Crescent moon vector glyph for back face.
                let _ = writeln!(
                    svg,
                    "      <circle cx=\"{gx:.1}\" cy=\"{gy:.1}\" r=\"{gr:.1}\" fill=\"{glyph_hex}\"/>"
                );
                let _ = writeln!(
                    svg,
                    "      <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{bg_hex}\"/>",
                    gx + gr * 0.48,
                    gy - gr * 0.26,
                    gr * 0.82
                );
            } else {
                // Radiant sun vector glyph for front face.
                let _ = writeln!(
                    svg,
                    "      <circle cx=\"{gx:.1}\" cy=\"{gy:.1}\" r=\"{:.1}\" fill=\"{glyph_hex}\"/>",
                    gr * 0.62
                );
                let inner = gr * 0.84;
                let outer = gr * 1.18;
                let mut d = String::new();
                for i in 0..8 {
                    let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                    let _ = write!(
                        d,
                        "M{:.1},{:.1}L{:.1},{:.1}",
                        gx + ang.cos() * inner,
                        gy + ang.sin() * inner,
                        gx + ang.cos() * outer,
                        gy + ang.sin() * outer
                    );
                }
                let _ = writeln!(
                    svg,
                    "      <path d=\"{d}\" stroke=\"{glyph_hex}\" stroke-width=\"1.1\" stroke-linecap=\"round\"/>"
                );
            }
            let fs = (ih * 0.62).max(7.0);
            let tx = gx + gr + (iw * 0.26).max(6.0);
            let _ = writeln!(
                svg,
                "      <text x=\"{tx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{fs:.1}\" font-weight=\"700\" fill=\"{glyph_hex}\" text-anchor=\"middle\">{label_esc}</text>",
                cy + fs * 0.34
            );
            let _ = writeln!(svg, "    </g>");
        }
        IconKind::RaritySet | IconKind::KeywordGlyph | IconKind::TappedIndicator => {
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

fn is_multiline_role(role: TextRole) -> bool {
    matches!(
        role,
        TextRole::Oracle | TextRole::Flavor | TextRole::LoyaltyText | TextRole::SagaText
    )
}

fn text_clip_id(scope: u64, text_id: &str) -> String {
    format!("clip-{scope:016x}-{}", escape_xml(text_id))
}

fn y_overlaps(y1: f32, h1: f32, y2: f32, h2: f32) -> bool {
    y1 < y2 + h2 && y2 < y1 + h1
}

fn char_width_em(ch: char) -> f32 {
    match ch {
        'i' | 'l' | 'I' | 'j' | '!' | ':' | ';' | '.' | ',' | '\'' | '|' => 0.34,
        ' ' | '-' | '(' | ')' | '[' | ']' => 0.38,
        'f' | 'r' | 't' => 0.44,
        'm' | 'w' | 'M' | 'W' => 0.92,
        'G' | 'O' | 'Q' | 'D' | 'H' | 'N' | 'U' | 'C' => 0.78,
        'A'..='Z' => 0.70,
        '0'..='9' => 0.60,
        '&' | '%' | '@' => 0.84,
        '\u{2014}' | '\u{2013}' => 0.92,
        _ => 0.58,
    }
}

fn estimate_text_width(text: &str, font_size: f32, bold: bool) -> f32 {
    let weight_mul = if bold { 1.07 } else { 1.0 };
    let em_sum: f32 = text.chars().map(char_width_em).sum();
    em_sum * font_size * weight_mul
}

fn truncate_to_width(text: &str, max_width: f32, font_size: f32, bold: bool) -> String {
    if estimate_text_width(text, font_size, bold) <= max_width {
        return text.to_string();
    }
    let ellipsis = "...";
    let ellipsis_w = estimate_text_width(ellipsis, font_size, bold);
    if max_width <= ellipsis_w {
        return ellipsis.to_string();
    }
    let budget = max_width - ellipsis_w;
    let weight_mul = if bold { 1.07 } else { 1.0 };
    let mut out = String::new();
    let mut used = 0.0;
    for ch in text.chars() {
        let cw = char_width_em(ch) * font_size * weight_mul;
        if used + cw > budget {
            break;
        }
        out.push(ch);
        used += cw;
    }
    let trimmed = out.trim_end();
    format!("{trimmed}{ellipsis}")
}

struct SingleLineSpec {
    clip_x: f32,
    clip_y: f32,
    clip_w: f32,
    clip_h: f32,
    font_size: f32,
    rendered_text: String,
    needs_clip: bool,
}

fn compute_single_line_spec(
    scene: &CardLayoutScene,
    text: &SceneTextCall,
    w: f32,
    h: f32,
) -> Option<SingleLineSpec> {
    if !matches!(
        text.role,
        TextRole::Title
            | TextRole::Typeline
            | TextRole::Collector
            | TextRole::Keyword
            | TextRole::TargetTag
            | TextRole::DfcIndicator
    ) {
        return None;
    }

    let (x, y, tw, th) = rect_px(text.rect, w, h);
    let base_font = bps_to_px(text.font_size_bps, h).max(7.5);
    let pad = (w * 0.018).clamp(3.0, 6.0);
    let mut right_limit = x + tw;

    match text.role {
        TextRole::Title => {
            let (band_y, band_h, bar_right) = scene
                .layers
                .iter()
                .find(|l| l.role == LayerRole::TitleBar)
                .map_or((y, th, x + tw), |bar| {
                    let (bx, by, bw, bh) = rect_px(bar.rect, w, h);
                    (by, bh, bx + bw - pad)
                });

            if scene.lod == crate::layout::CardRenderLod::BattlefieldPermanent {
                // Allow non-creature battlefield tiles (no P/T or loyalty shield) to use the full bar.
                right_limit = bar_right;
            } else {
                right_limit = right_limit.min(bar_right);
            }

            // Never let title text collide with mana pips sharing the header band.
            for icon in &scene.icons {
                if icon.kind == IconKind::ManaPip {
                    let (ix, iy, _iw, ih) = rect_px(icon.rect, w, h);
                    if ix > x && y_overlaps(band_y, band_h, iy, ih) {
                        right_limit = right_limit.min(ix - pad);
                    }
                }
            }

            // Never let title text collide with P/T or loyalty shields sharing the bar band.
            for layer in &scene.layers {
                if matches!(layer.role, LayerRole::PtShield | LayerRole::LoyaltyShield) {
                    let (lx, ly, _lw, lh) = rect_px(layer.rect, w, h);
                    if lx > x && y_overlaps(band_y, band_h, ly, lh) {
                        right_limit = right_limit.min(lx - pad);
                    }
                }
            }
        }
        TextRole::Typeline => {
            for icon in &scene.icons {
                if icon.kind == IconKind::RaritySet {
                    let (ix, iy, _iw, ih) = rect_px(icon.rect, w, h);
                    if ix > x && y_overlaps(y, th, iy, ih) {
                        right_limit = right_limit.min(ix - pad);
                    }
                }
            }
        }
        TextRole::Collector => {
            for layer in &scene.layers {
                if matches!(layer.role, LayerRole::PtShield | LayerRole::LoyaltyShield) {
                    let (lx, ly, _lw, lh) = rect_px(layer.rect, w, h);
                    if lx > x && y_overlaps(y, th, ly, lh) {
                        right_limit = right_limit.min(lx - pad);
                    }
                }
            }
        }
        _ => {}
    }

    let avail_w = (right_limit - x).max(16.0);
    let mut font_size = base_font;
    if matches!(text.role, TextRole::Title) {
        let est = estimate_text_width(&text.text, base_font, text.bold);
        if est > avail_w {
            let min_font = (base_font * 0.84).max(8.5).min(base_font);
            font_size = (base_font * (avail_w / est)).clamp(min_font, base_font);
        }
    }

    let rendered_text = if matches!(
        text.role,
        TextRole::Title | TextRole::Typeline | TextRole::Collector | TextRole::Keyword
    ) {
        truncate_to_width(&text.text, avail_w, font_size, text.bold)
    } else {
        text.text.clone()
    };
    Some(SingleLineSpec {
        clip_x: x,
        clip_y: (y - 2.0).max(0.0),
        clip_w: avail_w,
        clip_h: th + 4.0,
        font_size,
        rendered_text,
        needs_clip: true,
    })
}

fn emit_text(
    svg: &mut String,
    text: &SceneTextCall,
    w: f32,
    h: f32,
    scope: u64,
    spec: Option<&SingleLineSpec>,
) {
    let (x, y, tw, th) = rect_px(text.rect, w, h);
    let font_size = spec.map_or_else(
        || bps_to_px(text.font_size_bps, h).max(7.5),
        |s| s.font_size,
    );
    let span_w = spec.map_or(tw, |s| s.clip_w);
    let anchor = match text.align {
        TextAlign::Left => "start",
        TextAlign::Center => "middle",
        TextAlign::Right => "end",
    };
    let tx = match text.align {
        TextAlign::Left => x,
        TextAlign::Center => x + span_w * 0.5,
        TextAlign::Right => x + span_w,
    };
    let weight = if text.bold { "700" } else { "400" };
    let style_attr = if text.italic {
        " font-style=\"italic\""
    } else {
        ""
    };
    let fill = text.color.to_hex_rgb();
    let id_esc = scoped_id(scope, &text.id);

    if is_multiline_role(text.role) {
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
        let content = spec.map_or(text.text.as_str(), |s| s.rendered_text.as_str());
        let escaped = escape_xml(content);
        let clip_attr = if spec.is_some_and(|s| s.needs_clip) {
            format!(" clip-path=\"url(#{})\"", text_clip_id(scope, &text.id))
        } else {
            String::new()
        };
        let ty = y + th * 0.5 + font_size * 0.34;
        let _ = writeln!(
            svg,
            "    <text id=\"{id_esc}\" x=\"{tx:.1}\" y=\"{ty:.1}\" font-family=\"sans-serif\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\"{style_attr} fill=\"{fill}\" text-anchor=\"{anchor}\"{clip_attr}>{escaped}</text>"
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
