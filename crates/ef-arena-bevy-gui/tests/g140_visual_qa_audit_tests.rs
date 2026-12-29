//! Focused audit tests for `ef_arena_bevy_gui::visual_qa` covering capture
//! filename traversal safety, viewport/node non-finite guards, blank-frame
//! retry bounds, and deterministic layout audit reporting.
#![cfg(feature = "native-window")]
#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::SystemState;
use bevy::ecs::world::World;
use bevy::math::{Affine2, Vec2};
use bevy::ui::{ComputedNode, Display, Node, UiGlobalTransform};
use ef_arena_bevy_gui::visual_qa::{
    CaptureDisposition, MAX_BLANK_FRAME_RETRIES, VISUAL_QA_HEIGHT, VISUAL_QA_WIDTH, audit_ui_nodes,
    decide_capture_disposition, is_blank_uniform_frame, sanitize_qa_viewport,
    validate_qa_output_filename,
};

#[test]
fn output_filename_validation_rejects_traversal_and_unsafe_paths() {
    assert!(validate_qa_output_filename("01_main_menu.png"));
    assert!(validate_qa_output_filename("stop-8.png"));

    for bad in [
        "",
        "../escape.png",
        "dir/file.png",
        r"dir\file.png",
        "01_main_menu.jpg",
        "has space.png",
        "bad\0name.png",
        "non_ascii_\u{00e9}.png",
        "a..b.png",
    ] {
        assert!(
            !validate_qa_output_filename(bad),
            "expected reject: {bad:?}"
        );
    }
}

#[test]
fn viewport_sanitization_and_blank_frame_retry_caps_hold() {
    let fallback = (VISUAL_QA_WIDTH as f32, VISUAL_QA_HEIGHT as f32);
    assert_eq!(sanitize_qa_viewport(1280.0, 720.0), (1280.0, 720.0));
    assert_eq!(sanitize_qa_viewport(0.0, -5.0), fallback);
    assert_eq!(sanitize_qa_viewport(f32::NAN, f32::INFINITY), fallback);
    assert_eq!(
        sanitize_qa_viewport(f32::NEG_INFINITY, 800.0),
        (fallback.0, 800.0)
    );

    // Only stop 0 retries blank captures, strictly capped by MAX_BLANK_FRAME_RETRIES.
    assert_eq!(
        decide_capture_disposition(0, true, 0),
        CaptureDisposition::Retry
    );
    assert_eq!(
        decide_capture_disposition(0, true, MAX_BLANK_FRAME_RETRIES - 1),
        CaptureDisposition::Retry
    );
    assert_eq!(
        decide_capture_disposition(0, true, MAX_BLANK_FRAME_RETRIES),
        CaptureDisposition::Accept
    );
    assert_eq!(
        decide_capture_disposition(0, false, 0),
        CaptureDisposition::Accept
    );
    assert_eq!(
        decide_capture_disposition(1, true, 0),
        CaptureDisposition::Accept
    );

    // Blank/uniform frame detection handles empty, near-black, flat, and colored buffers.
    assert!(is_blank_uniform_frame(&[], 0, 0));
    assert!(is_blank_uniform_frame(&[0u8; 4 * 4], 2, 2));
    assert!(is_blank_uniform_frame(
        &[120u8, 120, 120, 255, 121, 121, 121, 255],
        2,
        1
    ));
    assert!(!is_blank_uniform_frame(
        &[0u8, 0, 0, 255, 250, 20, 20, 255],
        2,
        1
    ));
    // Unrecognized byte layout fails open rather than retrying forever.
    assert!(!is_blank_uniform_frame(&[1u8, 2, 3], 4, 4));
}

#[test]
fn audit_ui_nodes_flags_non_finite_size_and_transform_and_skips_hidden_subtrees() {
    let mut world = World::new();

    // Valid visible node centered in 1440x900 viewport.
    let ok_computed = ComputedNode {
        size: Vec2::new(100.0, 50.0),
        ..Default::default()
    };
    let ok_tf = UiGlobalTransform::from(Affine2::from_translation(Vec2::new(200.0, 200.0)));
    world.spawn((Node::default(), ok_computed, ok_tf));

    // Non-finite ComputedNode size must be flagged under zero_size_count.
    let nan_computed = ComputedNode {
        size: Vec2::new(f32::NAN, 40.0),
        ..Default::default()
    };
    let nan_tf = UiGlobalTransform::from(Affine2::from_translation(Vec2::new(200.0, 200.0)));
    world.spawn((Node::default(), nan_computed, nan_tf));

    // Non-finite transform must be flagged under out_of_viewport_count.
    let inf_computed = ComputedNode {
        size: Vec2::new(40.0, 40.0),
        ..Default::default()
    };
    let inf_tf = UiGlobalTransform::from(Affine2::from_translation(Vec2::new(f32::INFINITY, 20.0)));
    world.spawn((Node::default(), inf_computed, inf_tf));

    // Hidden parent + visible descendant must skip descendant cleanly.
    let hidden_parent = world
        .spawn((
            Node {
                display: Display::None,
                ..Default::default()
            },
            ComputedNode::default(),
            UiGlobalTransform::default(),
        ))
        .id();
    world.spawn((
        ChildOf(hidden_parent),
        Node::default(),
        ComputedNode::default(),
        UiGlobalTransform::default(),
    ));

    let mut sys = SystemState::<(
        bevy::ecs::system::Query<(Entity, &Node, &ComputedNode, &UiGlobalTransform)>,
        bevy::ecs::system::Query<(Option<&ChildOf>, Option<&Node>)>,
    )>::new(&mut world);
    let (node_q, hier_q) = sys.get(&world).expect("query UI nodes");

    let audit = audit_ui_nodes(&node_q, &hier_q, f32::NAN, -10.0);
    assert_eq!(audit.ui_node_count, 5);
    assert_eq!(audit.hidden_descendant_nodes_skipped, 1);
    assert_eq!(audit.zero_size_count, 1);
    assert_eq!(audit.out_of_viewport_count, 1);
    for msg in audit
        .sample_zero_size_nodes
        .iter()
        .chain(audit.sample_overflow_nodes.iter())
    {
        assert!(msg.is_ascii(), "non-ASCII audit diagnostic: {msg}");
    }
}
