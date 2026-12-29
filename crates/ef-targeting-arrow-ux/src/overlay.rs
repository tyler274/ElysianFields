use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::evaluator::evaluate_targets;
use crate::geometry::{ArrowCurve, compute_arrow_curve};
use crate::types::{
    ArrowKind, ManaColor, Point2i, TargetCandidate, TargetEvaluation, TargetHighlightState,
    TargetQuery, TargetingArrowError, WardCost, ZoneKind,
};

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_64_hex};

/// Formats an integer opacity percentage (`0..=100`) as a decimal string without floats.
#[must_use]
pub fn format_opacity_percent(percent: u8) -> String {
    let clamped = percent.min(100);
    format!("{}.{:02}", clamped / 100, clamped % 100)
}

/// Escapes special XML/SVG characters and strips disallowed XML 1.0/C1 control
/// characters plus invisible/BiDi/zero-width formatting controls for safe markup embedding.
#[must_use]
pub fn escape_svg_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            ch if ef_core::spoiler_norm::is_xml_disallowed_or_invisible_char(ch) => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Single targeting arrow request from a source (stack item, hand card, creature) to a target.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ArrowLinkRequest {
    pub source_id: u64,
    pub source_label: String,
    pub source_anchor: Point2i,
    pub target_id: u64,
    pub target_label: String,
    pub target_anchor: Point2i,
    pub kind: ArrowKind,
    pub order_index: Option<u32>,
    pub highlight: TargetHighlightState,
    pub tooltip: String,
    pub ward_warning: Option<String>,
}

/// Options controlling SVG overlay ID scoping, hover dimming, and 0 ms clear behavior.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct OverlayBuildOptions {
    pub overlay_id: String,
    pub canvas_width_px: i32,
    pub canvas_height_px: i32,
    pub hovered_arrow_index: Option<usize>,
    pub dim_opacity_percent: u8,
    pub active_opacity_percent: u8,
    pub max_arc_height_px: i32,
    pub arrowhead_len_px: i32,
    pub arrowhead_half_width_px: i32,
    pub show_badges: bool,
    pub cleared: bool,
}

impl OverlayBuildOptions {
    /// Creates standard 1920x1080 overlay options scoped to `overlay_id`.
    #[must_use]
    pub fn new(overlay_id: impl Into<String>) -> Self {
        Self {
            overlay_id: overlay_id.into(),
            canvas_width_px: 1920,
            canvas_height_px: 1080,
            hovered_arrow_index: None,
            dim_opacity_percent: 30,
            active_opacity_percent: 100,
            max_arc_height_px: 140,
            arrowhead_len_px: 16,
            arrowhead_half_width_px: 8,
            show_badges: true,
            cleared: false,
        }
    }
}

/// Fully rendered arrow descriptor with unique DOM IDs and integer curve geometry.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct RenderedArrow {
    pub index: usize,
    pub marker_id: String,
    pub path_id: String,
    pub badge_id: Option<String>,
    pub source_id: u64,
    pub target_id: u64,
    pub kind: ArrowKind,
    pub order_index: Option<u32>,
    pub highlight: TargetHighlightState,
    pub opacity_percent: u8,
    pub stroke_hex: String,
    pub curve: ArrowCurve,
    pub tooltip: String,
    pub ward_warning: Option<String>,
    pub is_hovered: bool,
    pub is_dimmed: bool,
}

/// Complete targeting arrow overlay including SVG markup, evaluations, and FNV-1a digest.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct TargetingOverlay {
    pub overlay_id: String,
    pub canvas_width_px: i32,
    pub canvas_height_px: i32,
    pub clear_duration_ms: u32,
    pub is_cleared: bool,
    pub hovered_arrow_index: Option<usize>,
    pub arrows: Vec<RenderedArrow>,
    pub evaluations: Vec<TargetEvaluation>,
    pub svg_markup: String,
    pub digest_hex: String,
}

fn validate_overlay_id(overlay_id: &str) -> Result<(), TargetingArrowError> {
    if overlay_id.is_empty() {
        return Err(TargetingArrowError::EmptyOverlayId);
    }
    for ch in overlay_id.chars() {
        let valid = ch.is_ascii_alphanumeric() || ch == '-' || ch == '_';
        if !valid {
            return Err(TargetingArrowError::InvalidOverlayIdChar(ch));
        }
    }
    Ok(())
}

/// Convenience builder for ordered multi-target chains (`1`, `2`, `3`, ...).
#[must_use]
pub fn build_multi_target_chain(
    source_id: u64,
    source_label: impl Into<String>,
    source_anchor: Point2i,
    kind: ArrowKind,
    ordered_targets: &[(u64, String, Point2i)],
    evaluations: &[TargetEvaluation],
) -> Vec<ArrowLinkRequest> {
    let source_label = source_label.into();
    ordered_targets
        .iter()
        .enumerate()
        .map(|(idx, (target_id, target_label, target_anchor))| {
            let eval = evaluations.iter().find(|e| e.object_id == *target_id);
            let (highlight, tooltip, ward_warning) = match eval {
                Some(e) => (e.state, e.primary_tooltip.clone(), e.ward_warning.clone()),
                None => (
                    TargetHighlightState::Legal,
                    "Legal target".to_string(),
                    None,
                ),
            };
            ArrowLinkRequest {
                source_id,
                source_label: source_label.clone(),
                source_anchor,
                target_id: *target_id,
                target_label: target_label.clone(),
                target_anchor: *target_anchor,
                kind,
                order_index: Some(u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX)),
                highlight,
                tooltip,
                ward_warning,
            }
        })
        .collect()
}

fn push_framed(payload: &mut String, field: &str) {
    let _ = write!(payload, "{}:{field}|", field.len());
}

fn push_framed_opt(payload: &mut String, field: Option<&str>) {
    match field {
        Some(value) => {
            payload.push('1');
            push_framed(payload, value);
        }
        None => payload.push_str("0|"),
    }
}

fn compute_overlay_digest(overlay: &TargetingOverlay) -> String {
    let mut payload = String::new();
    push_framed(&mut payload, &overlay.overlay_id);
    let _ = write!(
        payload,
        "{}x{}|{}|{}|{:?}|{}|{}|",
        overlay.canvas_width_px,
        overlay.canvas_height_px,
        overlay.clear_duration_ms,
        overlay.is_cleared,
        overlay.hovered_arrow_index,
        overlay.arrows.len(),
        overlay.evaluations.len()
    );
    for arrow in &overlay.arrows {
        payload.push_str("a:");
        push_framed(&mut payload, &arrow.path_id);
        let _ = write!(
            payload,
            "{}->{}|{:?}|{:?}|{}|{}|{:?}|",
            arrow.source_id,
            arrow.target_id,
            arrow.kind,
            arrow.order_index,
            arrow.opacity_percent,
            arrow.stroke_hex,
            arrow.curve
        );
        push_framed(&mut payload, &arrow.tooltip);
        push_framed_opt(&mut payload, arrow.ward_warning.as_deref());
    }
    for eval in &overlay.evaluations {
        let _ = write!(payload, "e:{}|{:?}|", eval.object_id, eval.state);
        push_framed(&mut payload, &eval.primary_tooltip);
        push_framed_opt(&mut payload, eval.ward_warning.as_deref());
    }
    push_framed(&mut payload, &overlay.svg_markup);
    fnv1a_64_hex(payload.as_bytes())
}

/// Builds a complete targeting overlay with collision-safe scoped SVG `<path>` and `<marker>` markup.
pub fn build_targeting_overlay(
    requests: &[ArrowLinkRequest],
    evaluations: &[TargetEvaluation],
    options: &OverlayBuildOptions,
) -> Result<TargetingOverlay, TargetingArrowError> {
    validate_overlay_id(&options.overlay_id)?;
    if options.canvas_width_px <= 0 || options.canvas_height_px <= 0 {
        return Err(TargetingArrowError::InvalidCanvasDimensions {
            width: options.canvas_width_px,
            height: options.canvas_height_px,
        });
    }
    if options.dim_opacity_percent > 100 {
        return Err(TargetingArrowError::InvalidOpacityPercent(
            options.dim_opacity_percent,
        ));
    }
    if options.active_opacity_percent > 100 {
        return Err(TargetingArrowError::InvalidOpacityPercent(
            options.active_opacity_percent,
        ));
    }
    if !options.cleared
        && let Some(idx) = options.hovered_arrow_index
        && idx >= requests.len()
    {
        return Err(TargetingArrowError::InvalidHoverIndex {
            index: idx,
            count: requests.len(),
        });
    }

    if options.cleared {
        let svg_markup = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" id=\"{id}-root\" viewBox=\"0 0 {w} {h}\" data-overlay-id=\"{id}\" data-cleared=\"true\" data-clear-ms=\"0\"></svg>",
            id = escape_svg_text(&options.overlay_id),
            w = options.canvas_width_px,
            h = options.canvas_height_px
        );
        let mut overlay = TargetingOverlay {
            overlay_id: options.overlay_id.clone(),
            canvas_width_px: options.canvas_width_px,
            canvas_height_px: options.canvas_height_px,
            clear_duration_ms: 0,
            is_cleared: true,
            hovered_arrow_index: None,
            arrows: Vec::new(),
            evaluations: Vec::new(),
            svg_markup,
            digest_hex: String::new(),
        };
        overlay.digest_hex = compute_overlay_digest(&overlay);
        return Ok(overlay);
    }

    let mut arrows = Vec::with_capacity(requests.len());
    let mut defs = String::new();
    let mut body = String::new();

    for (index, req) in requests.iter().enumerate() {
        let curve = compute_arrow_curve(
            req.source_anchor,
            req.target_anchor,
            options.max_arc_height_px,
            options.arrowhead_len_px,
            options.arrowhead_half_width_px,
        );

        let is_hovered = options.hovered_arrow_index == Some(index);
        let is_dimmed = options.hovered_arrow_index.is_some() && !is_hovered;
        let opacity_percent = if is_dimmed {
            options.dim_opacity_percent
        } else {
            options.active_opacity_percent
        };
        let stroke_hex = match req.highlight {
            TargetHighlightState::Illegal => TargetHighlightState::Illegal.glow_hex().to_string(),
            TargetHighlightState::LegalWithWard => {
                TargetHighlightState::LegalWithWard.glow_hex().to_string()
            }
            TargetHighlightState::Legal => req.kind.stroke_hex().to_string(),
        };

        let marker_id = format!("{}-arrow-{index}-head", options.overlay_id);
        let path_id = format!("{}-arrow-{index}-path", options.overlay_id);
        let badge_id = if options.show_badges && req.order_index.is_some() {
            Some(format!("{}-arrow-{index}-badge", options.overlay_id))
        } else {
            None
        };

        let _ = write!(
            defs,
            "<marker id=\"{marker_id}\" markerWidth=\"12\" markerHeight=\"12\" refX=\"10\" refY=\"6\" orient=\"auto\" markerUnits=\"strokeWidth\"><path d=\"M 0 0 L 12 6 L 0 12 Z\" fill=\"{stroke_hex}\"/></marker>"
        );

        let opacity_str = format_opacity_percent(opacity_percent);
        let path_d = curve.svg_cubic_path_data();
        let dash = match req.highlight {
            TargetHighlightState::Illegal => " stroke-dasharray=\"10 6\"",
            TargetHighlightState::LegalWithWard => " stroke-dasharray=\"14 4\"",
            TargetHighlightState::Legal => "",
        };
        let stroke_width = if is_hovered { 6 } else { 4 };
        let tooltip_escaped = escape_svg_text(&req.tooltip);

        let _ = write!(
            body,
            "<path id=\"{path_id}\" d=\"{path_d}\" fill=\"none\" stroke=\"{stroke_hex}\" stroke-width=\"{stroke_width}\" stroke-linecap=\"round\" opacity=\"{opacity_str}\"{dash} marker-end=\"url(#{marker_id})\" data-source-id=\"{src}\" data-target-id=\"{dst}\" data-kind=\"{kind}\" data-state=\"{state}\" data-hovered=\"{hovered}\"><title>{tooltip}</title></path>",
            src = req.source_id,
            dst = req.target_id,
            kind = escape_svg_text(req.kind.label()),
            state = escape_svg_text(req.highlight.label()),
            hovered = is_hovered,
            tooltip = tooltip_escaped
        );

        if let (Some(bid), Some(order)) = (&badge_id, req.order_index) {
            let bx = curve.badge_center.x;
            let by = curve.badge_center.y;
            let _ = write!(
                body,
                "<g id=\"{bid}\" opacity=\"{opacity_str}\" data-order=\"{order}\"><circle cx=\"{bx}\" cy=\"{by}\" r=\"14\" fill=\"#0f172a\" stroke=\"{stroke_hex}\" stroke-width=\"2\"/><text x=\"{bx}\" y=\"{ty}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"700\" fill=\"#f8fafc\">{order}</text></g>",
                ty = by.saturating_add(5)
            );
        }

        arrows.push(RenderedArrow {
            index,
            marker_id,
            path_id,
            badge_id,
            source_id: req.source_id,
            target_id: req.target_id,
            kind: req.kind,
            order_index: req.order_index,
            highlight: req.highlight,
            opacity_percent,
            stroke_hex,
            curve,
            tooltip: req.tooltip.clone(),
            ward_warning: req.ward_warning.clone(),
            is_hovered,
            is_dimmed,
        });
    }

    let svg_markup = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" id=\"{id}-root\" viewBox=\"0 0 {w} {h}\" data-overlay-id=\"{id}\" data-cleared=\"false\" data-clear-ms=\"0\"><defs>{defs}</defs>{body}</svg>",
        id = escape_svg_text(&options.overlay_id),
        w = options.canvas_width_px,
        h = options.canvas_height_px
    );

    let mut overlay = TargetingOverlay {
        overlay_id: options.overlay_id.clone(),
        canvas_width_px: options.canvas_width_px,
        canvas_height_px: options.canvas_height_px,
        clear_duration_ms: 0,
        is_cleared: false,
        hovered_arrow_index: options.hovered_arrow_index,
        arrows,
        evaluations: evaluations.to_vec(),
        svg_markup,
        digest_hex: String::new(),
    };
    overlay.digest_hex = compute_overlay_digest(&overlay);
    Ok(overlay)
}

/// Performs an instant (`0 ms`) clear of an existing targeting overlay.
#[must_use]
pub fn clear_overlay(overlay: &TargetingOverlay) -> TargetingOverlay {
    let options = OverlayBuildOptions {
        overlay_id: overlay.overlay_id.clone(),
        canvas_width_px: overlay.canvas_width_px,
        canvas_height_px: overlay.canvas_height_px,
        hovered_arrow_index: None,
        dim_opacity_percent: 30,
        active_opacity_percent: 100,
        max_arc_height_px: 140,
        arrowhead_len_px: 16,
        arrowhead_half_width_px: 8,
        show_badges: true,
        cleared: true,
    };
    build_targeting_overlay(&[], &[], &options).unwrap_or_else(|_| TargetingOverlay {
        overlay_id: overlay.overlay_id.clone(),
        canvas_width_px: overlay.canvas_width_px,
        canvas_height_px: overlay.canvas_height_px,
        clear_duration_ms: 0,
        is_cleared: true,
        hovered_arrow_index: None,
        arrows: Vec::new(),
        evaluations: Vec::new(),
        svg_markup: String::new(),
        digest_hex: fnv1a_64_hex(b""),
    })
}

/// Produces a deterministic showcase overlay featuring legal targets, Ward warning,
/// Hexproof/Shroud/Protection/PhasedOut illegal targets, a 3-target ordered chain,
/// and hover dimming.
#[must_use]
pub fn showcase_targeting_arrow_ux() -> TargetingOverlay {
    let mut query = TargetQuery::new(9001, 0);
    query.source_colors = vec![ManaColor::Red];

    let mut legal = TargetCandidate::new(
        101,
        "Ironclad Vanguard",
        ZoneKind::Battlefield,
        1,
        Point2i::new(720, 320),
    );
    legal.indestructible_note =
        Some("Indestructible \u{2014} damage will not destroy this permanent.".to_string());

    let mut warded = TargetCandidate::new(
        102,
        "Aether Sentinel",
        ZoneKind::Battlefield,
        1,
        Point2i::new(960, 300),
    );
    warded.has_ward_cost = Some(WardCost::mana(2));

    let mut hexproof = TargetCandidate::new(
        103,
        "Veiled Stalker",
        ZoneKind::Battlefield,
        1,
        Point2i::new(1200, 320),
    );
    hexproof.has_hexproof = true;

    let mut protected = TargetCandidate::new(
        104,
        "Crimson Warder",
        ZoneKind::Battlefield,
        1,
        Point2i::new(1420, 340),
    );
    protected.protection_colors = vec![ManaColor::Red];

    let mut phased = TargetCandidate::new(
        105,
        "Chrono Witness",
        ZoneKind::Battlefield,
        1,
        Point2i::new(480, 340),
    );
    phased.phase_out = true;

    let candidates = vec![legal, warded, hexproof, protected, phased];
    let evaluations = evaluate_targets(&candidates, &query);

    let ordered_targets = vec![
        (101, "Ironclad Vanguard".to_string(), Point2i::new(720, 320)),
        (102, "Aether Sentinel".to_string(), Point2i::new(960, 300)),
        (103, "Veiled Stalker".to_string(), Point2i::new(1200, 320)),
    ];
    let requests = build_multi_target_chain(
        9001,
        "Arcane Volley",
        Point2i::new(960, 880),
        ArrowKind::SpellTarget,
        &ordered_targets,
        &evaluations,
    );

    let mut options = OverlayBuildOptions::new("showcase-targeting");
    options.hovered_arrow_index = Some(1);

    build_targeting_overlay(&requests, &evaluations, &options)
        .expect("showcase targeting overlay must build cleanly")
}
