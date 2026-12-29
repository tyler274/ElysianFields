//! Headless Bevy `0.20.1` tests for `visual_qa::audit_ui_nodes` ancestor filtering.

#![cfg(feature = "native-window")]
#![forbid(unsafe_code)]

use bevy::app::{App, Update};
use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Query, ResMut};
use bevy::math::{Affine2, Vec2};
use bevy::ui::{ComputedNode, Display, Node, UiGlobalTransform};
use ef_arena_bevy_gui::visual_qa::{
    CaptureDisposition, MAX_BLANK_FRAME_RETRIES, UiNodeAuditResult, VISUAL_QA_HEIGHT,
    VISUAL_QA_WIDTH, audit_ui_nodes, decide_capture_disposition, is_blank_uniform_frame,
};
use ef_arena_bevy_gui::{DesktopQaReport, DesktopQaScreenReport};

#[derive(Resource, Default)]
struct CapturedAudit(UiNodeAuditResult);

fn run_audit_system(
    node_query: Query<(Entity, &Node, &ComputedNode, &UiGlobalTransform)>,
    hierarchy_query: Query<(Option<&ChildOf>, Option<&Node>)>,
    mut out: ResMut<CapturedAudit>,
) {
    out.0 = audit_ui_nodes(
        &node_query,
        &hierarchy_query,
        VISUAL_QA_WIDTH as f32,
        VISUAL_QA_HEIGHT as f32,
    );
}

fn run_audit(mut app: App) -> UiNodeAuditResult {
    app.init_resource::<CapturedAudit>()
        .add_systems(Update, run_audit_system);
    app.update();
    app.world().resource::<CapturedAudit>().0.clone()
}

fn ui_node(display: Display, size: Vec2, center: Vec2) -> (Node, ComputedNode, UiGlobalTransform) {
    let node = Node {
        display,
        ..Default::default()
    };
    let computed = ComputedNode {
        size,
        ..Default::default()
    };
    let tf = UiGlobalTransform::from(Affine2::from_translation(center));
    (node, computed, tf)
}

#[test]
fn skips_direct_descendants_of_display_none_root() {
    let mut app = App::new();
    let world = app.world_mut();

    let hidden_root = world
        .spawn(ui_node(Display::None, Vec2::ZERO, Vec2::ZERO))
        .id();
    // Zero-size child under hidden root should be skipped.
    world.spawn((
        ChildOf(hidden_root),
        ui_node(Display::Flex, Vec2::ZERO, Vec2::ZERO),
    ));
    // Out-of-viewport child under hidden root should also be skipped.
    world.spawn((
        ChildOf(hidden_root),
        ui_node(
            Display::Flex,
            Vec2::new(200.0, 100.0),
            Vec2::new(5000.0, 5000.0),
        ),
    ));

    let audit = run_audit(app);
    assert_eq!(audit.ui_node_count, 3);
    assert_eq!(audit.hidden_descendant_nodes_skipped, 2);
    assert_eq!(audit.zero_size_count, 0);
    assert_eq!(audit.out_of_viewport_count, 0);
    assert!(audit.sample_zero_size_nodes.is_empty());
    assert!(audit.sample_overflow_nodes.is_empty());
}

#[test]
fn catches_visible_zero_size_and_overflow_nodes() {
    let mut app = App::new();
    let world = app.world_mut();

    let visible_root = world
        .spawn(ui_node(
            Display::Flex,
            Vec2::new(1440.0, 900.0),
            Vec2::new(720.0, 450.0),
        ))
        .id();
    // Valid visible node.
    world.spawn((
        ChildOf(visible_root),
        ui_node(
            Display::Flex,
            Vec2::new(200.0, 60.0),
            Vec2::new(200.0, 100.0),
        ),
    ));
    // Visible zero-size node MUST be caught.
    let bad_zero = world
        .spawn((
            ChildOf(visible_root),
            ui_node(Display::Flex, Vec2::new(0.0, 40.0), Vec2::new(100.0, 100.0)),
        ))
        .id();
    // Visible out-of-viewport node MUST be caught.
    let bad_overflow = world
        .spawn((
            ChildOf(visible_root),
            ui_node(
                Display::Flex,
                Vec2::new(200.0, 80.0),
                Vec2::new(1420.0, 450.0),
            ),
        ))
        .id();

    let audit = run_audit(app);
    assert_eq!(audit.ui_node_count, 4);
    assert_eq!(audit.hidden_descendant_nodes_skipped, 0);
    assert_eq!(audit.zero_size_count, 1);
    assert_eq!(audit.out_of_viewport_count, 1);
    assert_eq!(audit.sample_zero_size_nodes.len(), 1);
    assert!(audit.sample_zero_size_nodes[0].contains(&bad_zero.to_string()));
    assert_eq!(audit.sample_overflow_nodes.len(), 1);
    assert!(audit.sample_overflow_nodes[0].contains(&bad_overflow.to_string()));
}

#[test]
fn skips_multilevel_nested_descendants_including_non_node_gap() {
    let mut app = App::new();
    let world = app.world_mut();

    let hidden_root = world
        .spawn(ui_node(Display::None, Vec2::ZERO, Vec2::ZERO))
        .id();
    let child = world
        .spawn((
            ChildOf(hidden_root),
            ui_node(Display::Flex, Vec2::ZERO, Vec2::ZERO),
        ))
        .id();
    // Intermediate entity without `Node` component should still propagate ancestor walk.
    let non_node_gap = world.spawn(ChildOf(child)).id();
    let grandchild = world
        .spawn((
            ChildOf(non_node_gap),
            ui_node(Display::Flex, Vec2::ZERO, Vec2::ZERO),
        ))
        .id();
    // Great-grandchild with out-of-viewport coordinates.
    world.spawn((
        ChildOf(grandchild),
        ui_node(
            Display::Flex,
            Vec2::new(100.0, 100.0),
            Vec2::new(-500.0, -500.0),
        ),
    ));

    // Sibling visible subtree must NOT be masked by the hidden sibling tree.
    let visible_root = world
        .spawn(ui_node(
            Display::Flex,
            Vec2::new(1440.0, 900.0),
            Vec2::new(720.0, 450.0),
        ))
        .id();
    world.spawn((
        ChildOf(visible_root),
        ui_node(Display::Flex, Vec2::ZERO, Vec2::new(100.0, 100.0)),
    ));

    let audit = run_audit(app);
    // 4 hidden nodes (root + child + grandchild + great-grandchild) + 2 visible nodes.
    assert_eq!(audit.ui_node_count, 6);
    // 3 non-self-hidden descendants under hidden_root skipped.
    assert_eq!(audit.hidden_descendant_nodes_skipped, 3);
    assert_eq!(audit.zero_size_count, 1);
    assert_eq!(audit.out_of_viewport_count, 0);
}

#[test]
fn visibility_hidden_ancestor_does_not_mask_display_visible_zero_size_node() {
    let mut app = App::new();
    let world = app.world_mut();

    let vis_hidden_root = world
        .spawn((
            Visibility::Hidden,
            ui_node(
                Display::Flex,
                Vec2::new(400.0, 300.0),
                Vec2::new(200.0, 150.0),
            ),
        ))
        .id();
    world.spawn((
        ChildOf(vis_hidden_root),
        ui_node(Display::Flex, Vec2::ZERO, Vec2::new(200.0, 150.0)),
    ));

    let audit = run_audit(app);
    assert_eq!(audit.ui_node_count, 2);
    assert_eq!(audit.hidden_descendant_nodes_skipped, 0);
    assert_eq!(audit.zero_size_count, 1);
}

#[test]
fn report_json_includes_skipped_descendant_fields() {
    let stop = DesktopQaScreenReport {
        stop_index: 0,
        name: "main_menu".to_owned(),
        png_file: "01_main_menu.png".to_owned(),
        screen: "MainMenu".to_owned(),
        hub_tab: "None".to_owned(),
        ui_node_count: 275,
        hidden_descendant_nodes_skipped: 91,
        zero_size_count: 0,
        out_of_viewport_count: 0,
        viewport_width: 1440.0,
        viewport_height: 900.0,
        elapsed_ms: 120,
        settle_frames: 45,
        timed_out: false,
        sample_zero_size_nodes: Vec::new(),
        sample_overflow_nodes: Vec::new(),
    };
    let report = DesktopQaReport {
        window_resolution: [VISUAL_QA_WIDTH, VISUAL_QA_HEIGHT],
        total_stops: 1,
        total_zero_size_nodes: 0,
        total_hidden_descendant_nodes_skipped: 91,
        total_out_of_viewport_nodes: 0,
        timed_out_stops: 0,
        stops: vec![stop],
    };

    let value = serde_json::to_value(&report).expect("serialize DesktopQaReport");
    assert_eq!(value["total_hidden_descendant_nodes_skipped"], 91);
    assert_eq!(value["stops"][0]["hidden_descendant_nodes_skipped"], 91);
    assert_eq!(value["total_zero_size_nodes"], 0);
}

#[test]
fn detects_blank_black_and_uniform_frames() {
    // Empty or zero-dimension buffers are treated as blank.
    assert!(is_blank_uniform_frame(&[], 0, 0));
    assert!(is_blank_uniform_frame(&[], 4, 4));
    assert!(is_blank_uniform_frame(&[0; 64], 0, 4));

    // All-black RGBA frame (alpha may be 0 or 255).
    let black_rgba_opaque = [0, 0, 0, 255].repeat(16);
    let black_rgba_zero = vec![0u8; 16 * 4];
    assert!(is_blank_uniform_frame(&black_rgba_opaque, 4, 4));
    assert!(is_blank_uniform_frame(&black_rgba_zero, 4, 4));

    // Near-black frame with subtle noise/dither (all channels <= 8).
    let mut near_black = vec![0u8; 4 * 4 * 4];
    for (i, px) in near_black.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let v = (i % 7) as u8;
        px.copy_from_slice(&[v, v / 2, v, 255]);
    }
    assert!(is_blank_uniform_frame(&near_black, 4, 4));

    // Solid flat clear color (non-black, zero spread) is trivially uniform.
    let solid_slate_rgba = [18, 22, 34, 255].repeat(16);
    assert!(is_blank_uniform_frame(&solid_slate_rgba, 4, 4));

    // Solid flat white RGB frame is also trivially uniform.
    let solid_white_rgb = [255, 255, 255].repeat(16);
    assert!(is_blank_uniform_frame(&solid_white_rgb, 4, 4));

    // Varying only alpha while RGB stays black is still blank.
    let mut alpha_only = [0, 0, 0, 255].repeat(16);
    alpha_only[3] = 0;
    alpha_only[7] = 128;
    assert!(is_blank_uniform_frame(&alpha_only, 4, 4));
}

#[test]
fn accepts_valid_ui_frames_in_rgba_bgra_and_rgb() {
    // Dark background with a lit UI button pixel in RGBA.
    let mut rgba_ui = [14, 18, 28, 255].repeat(16);
    rgba_ui[5 * 4..5 * 4 + 4].copy_from_slice(&[218, 178, 92, 255]);
    assert!(!is_blank_uniform_frame(&rgba_ui, 4, 4));

    // Same frame in BGRA swapchain byte order.
    let mut bgra_ui = [28, 18, 14, 255].repeat(16);
    bgra_ui[5 * 4..5 * 4 + 4].copy_from_slice(&[92, 178, 218, 255]);
    assert!(!is_blank_uniform_frame(&bgra_ui, 4, 4));

    // RGB8 frame with panel contrast.
    let mut rgb_ui = [12, 14, 20].repeat(16);
    rgb_ui[3 * 3..3 * 3 + 3].copy_from_slice(&[40, 52, 74]);
    assert!(!is_blank_uniform_frame(&rgb_ui, 4, 4));

    // Unrecognized buffer length fails open rather than causing retry loops.
    let unknown_layout = vec![0u8; 4 * 4 * 8];
    assert!(!is_blank_uniform_frame(&unknown_layout, 4, 4));
}

#[test]
fn blank_frame_retry_is_strictly_capped_and_scoped_to_stop_zero() {
    // Stop 0 retries blank captures up to MAX_BLANK_FRAME_RETRIES, then accepts.
    for used in 0..MAX_BLANK_FRAME_RETRIES {
        assert_eq!(
            decide_capture_disposition(0, true, used),
            CaptureDisposition::Retry
        );
    }
    assert_eq!(
        decide_capture_disposition(0, true, MAX_BLANK_FRAME_RETRIES),
        CaptureDisposition::Accept
    );
    assert_eq!(
        decide_capture_disposition(0, true, MAX_BLANK_FRAME_RETRIES + 5),
        CaptureDisposition::Accept
    );

    // Non-blank stop 0 frames are accepted immediately.
    assert_eq!(
        decide_capture_disposition(0, false, 0),
        CaptureDisposition::Accept
    );

    // Subsequent stops never retry even if blank.
    for stop in 1..8 {
        assert_eq!(
            decide_capture_disposition(stop, true, 0),
            CaptureDisposition::Accept
        );
    }
}
