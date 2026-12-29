#![forbid(unsafe_code)]
//! E2E tests verifying `ef-targeting-arrow-ux` empty-combat/stack zero-arrow behavior,
//! Attack/Block/SpellTarget (`Permanent`/`Player`/`StackItem`) arrow semantics,
//! unique SVG IDs, zero missing `url(#...)` refs, deterministic FNV-1a digests,
//! and XML/control/bidi escaping.

use std::collections::BTreeSet;

use ef_targeting_arrow_ux::{
    ArrowKind, ArrowLinkRequest, OverlayBuildOptions, Point2i, TargetHighlightState,
    build_targeting_overlay, clear_overlay,
};

fn audit_svg_ids_and_refs(svg: &str) -> (usize, Vec<String>) {
    let mut ids = BTreeSet::new();
    let mut duplicates = 0usize;
    let mut rest = svg;
    while let Some(pos) = rest.find(" id=\"") {
        let after = &rest[pos + 5..];
        if let Some(end) = after.find('"') {
            let id = &after[..end];
            if !ids.insert(id.to_owned()) {
                duplicates += 1;
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }

    let mut missing = Vec::new();
    let mut ref_rest = svg;
    while let Some(pos) = ref_rest.find("url(#") {
        let after = &ref_rest[pos + 5..];
        if let Some(end) = after.find(')') {
            let target = &after[..end];
            if !ids.contains(target) {
                missing.push(target.to_owned());
            }
            ref_rest = &after[end + 1..];
        } else {
            break;
        }
    }
    (duplicates, missing)
}

#[test]
fn empty_combat_and_stack_produces_zero_phantom_arrows() {
    let opts = OverlayBuildOptions::new("g146-empty");
    let overlay = build_targeting_overlay(&[], &[], &opts).expect("empty overlay builds");
    assert!(overlay.arrows.is_empty());
    assert!(overlay.svg_markup.contains("<svg"));
    assert!(overlay.svg_markup.contains("</svg>"));
    assert!(!overlay.svg_markup.contains("<path"));
    let (dups, missing) = audit_svg_ids_and_refs(&overlay.svg_markup);
    assert_eq!(dups, 0);
    assert!(missing.is_empty());
}

#[test]
fn attack_block_and_stack_targets_emit_exact_arrows_unique_ids_and_safe_svg() {
    let requests = vec![
        ArrowLinkRequest {
            source_id: 101,
            source_label: "Attacker 101".to_owned(),
            source_anchor: Point2i::new(360, 720),
            target_id: 2,
            target_label: "Player 2".to_owned(),
            target_anchor: Point2i::new(960, 140),
            kind: ArrowKind::Attack,
            order_index: Some(0),
            highlight: TargetHighlightState::Legal,
            tooltip: "Attacker 101 attacks Player 2".to_owned(),
            ward_warning: None,
        },
        ArrowLinkRequest {
            source_id: 205,
            source_label: "Blocker 205".to_owned(),
            source_anchor: Point2i::new(620, 480),
            target_id: 101,
            target_label: "Attacker 101".to_owned(),
            target_anchor: Point2i::new(360, 720),
            kind: ArrowKind::Block,
            order_index: Some(1),
            highlight: TargetHighlightState::Legal,
            tooltip: "Blocker 205 blocks Attacker 101".to_owned(),
            ward_warning: None,
        },
        ArrowLinkRequest {
            source_id: 301,
            source_label: "Bolt\u{202E}\x07".to_owned(),
            source_anchor: Point2i::new(1480, 260),
            target_id: 101,
            target_label: "Permanent 101".to_owned(),
            target_anchor: Point2i::new(360, 720),
            kind: ArrowKind::SpellTarget,
            order_index: Some(2),
            highlight: TargetHighlightState::Legal,
            tooltip: "Bolt targets Permanent 101".to_owned(),
            ward_warning: None,
        },
        ArrowLinkRequest {
            source_id: 302,
            source_label: "Burn".to_owned(),
            source_anchor: Point2i::new(1480, 350),
            target_id: 3,
            target_label: "Player 3".to_owned(),
            target_anchor: Point2i::new(1280, 140),
            kind: ArrowKind::SpellTarget,
            order_index: Some(3),
            highlight: TargetHighlightState::Legal,
            tooltip: "Burn targets Player 3".to_owned(),
            ward_warning: None,
        },
        ArrowLinkRequest {
            source_id: 303,
            source_label: "Counterspell".to_owned(),
            source_anchor: Point2i::new(1480, 440),
            target_id: 0,
            target_label: "StackItem 0".to_owned(),
            target_anchor: Point2i::new(1480, 260),
            kind: ArrowKind::SpellTarget,
            order_index: Some(4),
            highlight: TargetHighlightState::Legal,
            tooltip: "Counterspell targets StackItem 0".to_owned(),
            ward_warning: None,
        },
    ];

    let opts = OverlayBuildOptions::new("g146-combat-stack");
    let first = build_targeting_overlay(&requests, &[], &opts).expect("overlay builds");
    let second = build_targeting_overlay(&requests, &[], &opts).expect("overlay rebuilds");

    assert_eq!(first.arrows.len(), 5);
    assert_eq!(first.digest_hex, second.digest_hex);

    assert_eq!(first.arrows[0].kind, ArrowKind::Attack);
    assert_eq!(first.arrows[0].source_id, 101);
    assert_eq!(first.arrows[0].target_id, 2);
    assert_eq!(first.arrows[1].kind, ArrowKind::Block);
    assert_eq!(first.arrows[1].source_id, 205);
    assert_eq!(first.arrows[1].target_id, 101);
    assert_eq!(first.arrows[2].kind, ArrowKind::SpellTarget);
    assert_eq!(first.arrows[2].target_id, 101);
    assert_eq!(first.arrows[3].kind, ArrowKind::SpellTarget);
    assert_eq!(first.arrows[3].target_id, 3);
    assert_eq!(first.arrows[4].kind, ArrowKind::SpellTarget);
    assert_eq!(first.arrows[4].target_id, 0);

    // Scoped SVG integrity and control/bidi stripping.
    let (dups, missing) = audit_svg_ids_and_refs(&first.svg_markup);
    assert_eq!(dups, 0);
    assert!(missing.is_empty());
    assert!(!first.svg_markup.contains('\u{202E}'));
    assert!(!first.svg_markup.contains('\x07'));

    // Clearing removes every arrow cleanly.
    let cleared = clear_overlay(&first);
    assert!(cleared.arrows.is_empty());
    let (clear_dups, clear_missing) = audit_svg_ids_and_refs(&cleared.svg_markup);
    assert_eq!(clear_dups, 0);
    assert!(clear_missing.is_empty());
}
