//! Integration tests for clean-room Streamline SDK ABI tags, DLSS 5 guide
//! validation, common constants, and runtime probing.

use ef_upscaler_framegen_bridge::streamline_dlss5::{
    Dlss5NeuralGuideConfig, EXTENSION_BUFFER_TYPE_BASE, MAX_STYLE_LOCK_BPS,
    STREAMLINE_REF_SDK_VERSION, SemanticMaterialClass, StreamlineBridgeError, StreamlineBufferType,
    StreamlineCommonConstants, StreamlineFeatureId, StreamlineRuntimeMode,
    build_dlss5_resource_tags, canonical_semantic_material_table, probe_streamline_runtime,
    validate_common_constants, validate_dlss5_guide_config,
};

fn identity() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn valid_constants() -> StreamlineCommonConstants {
    StreamlineCommonConstants {
        camera_view_to_clip: identity(),
        clip_to_camera_view: identity(),
        clip_to_prev_clip: identity(),
        viewport_width: 1920,
        viewport_height: 1080,
        jitter_offset: [0.25, -0.125],
        mvec_scale: [1.0, 1.0],
        camera_near: 0.1,
        camera_far: 500.0,
        camera_fov: core::f32::consts::FRAC_PI_3,
        camera_aspect_ratio: 16.0 / 9.0,
        depth_inverted: true,
        reset: false,
        frame_index: 42,
    }
}

#[test]
fn streamline_feature_and_buffer_ids_match_mit_header_spec() {
    assert_eq!(STREAMLINE_REF_SDK_VERSION, (2, 14, 16));
    assert_eq!(StreamlineFeatureId::DlssSr.raw_id(), 0);
    assert_eq!(StreamlineFeatureId::Nis.raw_id(), 2);
    assert_eq!(StreamlineFeatureId::Reflex.raw_id(), 3);
    assert_eq!(StreamlineFeatureId::Pcl.raw_id(), 4);
    assert_eq!(StreamlineFeatureId::DlssFg.raw_id(), 1000);
    assert_eq!(StreamlineFeatureId::DlssRr.raw_id(), 1001);
    assert_eq!(StreamlineFeatureId::DirectSr.raw_id(), 1003);
    assert_eq!(StreamlineFeatureId::Dlss5NeuralRender.raw_id(), 1004);
    assert!(StreamlineFeatureId::Dlss5NeuralRender.is_forward_compatible_extension());

    assert_eq!(StreamlineBufferType::Depth.raw_id(), 0);
    assert_eq!(StreamlineBufferType::MotionVectors.raw_id(), 1);
    assert_eq!(StreamlineBufferType::ReactiveMaskHint.raw_id(), 36);
    assert_eq!(StreamlineBufferType::UpliftInputColor.raw_id(), 70);
    assert_eq!(StreamlineBufferType::UpliftOutputColor.raw_id(), 71);
    assert_eq!(StreamlineBufferType::UpliftControlMask.raw_id(), 72);
    assert!(StreamlineBufferType::SemanticMaterialGuide.raw_id() >= EXTENSION_BUFFER_TYPE_BASE);
    assert!(StreamlineBufferType::NeuralRadianceHistory.raw_id() >= EXTENSION_BUFFER_TYPE_BASE);

    let tags = build_dlss5_resource_tags(1920, 1080);
    assert_eq!(tags.len(), 11);
    assert!(tags.iter().all(|t| t.required));
}

#[test]
fn dlss5_guide_config_validates_semantic_classes_and_forbids_radius_halving() {
    let default_cfg = Dlss5NeuralGuideConfig::default();
    assert!(validate_dlss5_guide_config(&default_cfg).is_ok());
    assert!(!default_cfg.allow_spatial_radius_halving);

    let classes = canonical_semantic_material_table();
    assert_eq!(classes.len(), 8);
    assert_eq!(SemanticMaterialClass::Default as u8, 0);
    assert_eq!(SemanticMaterialClass::Skin as u8, 1);
    assert_eq!(SemanticMaterialClass::Hosiery as u8, 2);
    assert_eq!(SemanticMaterialClass::Velvet as u8, 3);
    assert_eq!(SemanticMaterialClass::Satin as u8, 4);
    assert_eq!(SemanticMaterialClass::ClearVinyl as u8, 5);
    assert_eq!(SemanticMaterialClass::Gemstone as u8, 6);
    assert_eq!(SemanticMaterialClass::Foil as u8, 7);
    assert!(
        classes
            .iter()
            .any(|c| c.class == SemanticMaterialClass::Hosiery)
    );
    assert!(
        classes
            .iter()
            .any(|c| c.class == SemanticMaterialClass::ClearVinyl)
    );
    assert!(
        classes
            .iter()
            .any(|c| c.class == SemanticMaterialClass::Gemstone)
    );
    assert!(
        classes
            .iter()
            .any(|c| c.class == SemanticMaterialClass::Foil)
    );

    let bad_halving = Dlss5NeuralGuideConfig {
        allow_spatial_radius_halving: true,
        ..default_cfg.clone()
    };
    assert_eq!(
        validate_dlss5_guide_config(&bad_halving),
        Err(StreamlineBridgeError::SpatialRadiusHalvingForbidden)
    );

    let bad_style = Dlss5NeuralGuideConfig {
        artist_style_lock_bps: MAX_STYLE_LOCK_BPS + 1,
        ..default_cfg
    };
    assert_eq!(
        validate_dlss5_guide_config(&bad_style),
        Err(StreamlineBridgeError::StyleLockOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1
        })
    );
}

#[test]
fn common_constants_validation_and_runtime_probe_fail_closed() {
    let ok = valid_constants();
    assert!(validate_common_constants(&ok).is_ok());

    let mut nan_mat = ok;
    nan_mat.camera_view_to_clip[0][0] = f32::NAN;
    assert_eq!(
        validate_common_constants(&nan_mat),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    let mut bad_planes = ok;
    bad_planes.camera_far = bad_planes.camera_near;
    assert_eq!(
        validate_common_constants(&bad_planes),
        Err(StreamlineBridgeError::InvalidCameraPlanes)
    );

    let native = probe_streamline_runtime(StreamlineRuntimeMode::NativeBevySolariNeuralPath)
        .expect("default native path always available");
    assert_eq!(
        native.active_mode,
        StreamlineRuntimeMode::NativeBevySolariNeuralPath
    );
    assert!(!native.sdk_available);

    // Without SL_SDK_DIR / DLSS_SDK pointing to an existing directory, dynamic mode fails closed.
    if std::env::var("SL_SDK_DIR").is_err() && std::env::var("DLSS_SDK").is_err() {
        assert_eq!(
            probe_streamline_runtime(StreamlineRuntimeMode::DynamicStreamlineSdk),
            Err(StreamlineBridgeError::DynamicSdkUnavailable)
        );
    }
}
