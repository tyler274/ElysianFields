//! Regression tests from the ef-encoder deep audit.

#![forbid(unsafe_code)]

use ef_encoder::{
    EmbeddingVector, EncoderError, FrameEncodeBoundsError, MAX_EMBEDDING_DIM,
    OfflineSemanticEncoder, SemanticChartIndex, decode_and_verify_bounded_frame,
    encode_bounded_frame,
};

#[test]
fn raw_normalization_handles_non_finite_subnormal_and_extreme_values() {
    let sanitized = EmbeddingVector::from_raw_normalized(vec![f32::NAN, f32::INFINITY, 3.0, -4.0]);
    assert_eq!(sanitized.as_slice(), &[0.0, 0.0, 0.6, -0.8]);
    assert!((sanitized.l2_norm() - 1.0).abs() < 1e-6);

    let subnormal = EmbeddingVector::from_raw_normalized(vec![1e-40_f32, 0.0]);
    assert!(subnormal.as_slice().iter().all(|v| v.is_finite()));
    assert!((subnormal.as_slice()[0] - 1.0).abs() < 1e-6);
    assert_eq!(subnormal.as_slice()[1], 0.0);

    let extreme = EmbeddingVector::from_raw_normalized(vec![f32::MAX, f32::MAX]);
    assert!(extreme.as_slice().iter().all(|v| v.is_finite()));
    assert!((extreme.l2_norm() - 1.0).abs() < 1e-6);
}

#[test]
fn cosine_similarity_validates_deserialized_len_and_non_finite_values() {
    let bad_dim: EmbeddingVector =
        serde_json::from_str(r#"{"dim":16,"values":[1.0]}"#).expect("deserialize bad dim");
    let valid = EmbeddingVector::from_raw_normalized(vec![1.0; 16]);
    assert_eq!(
        bad_dim.cosine_similarity(&valid),
        Err(EncoderError::DimensionMismatch { left: 16, right: 1 })
    );
    assert_eq!(
        valid.cosine_similarity(&bad_dim),
        Err(EncoderError::DimensionMismatch { left: 16, right: 1 })
    );

    let zero_vec = EmbeddingVector::from_raw_normalized(vec![0.0; 16]);
    assert_eq!(zero_vec.cosine_similarity(&zero_vec).expect("zero"), 0.0);
    let large_a: EmbeddingVector =
        serde_json::from_str(r#"{"dim":2,"values":[1.0e38, 1.0e38]}"#).expect("large vec");
    assert!((large_a.cosine_similarity(&large_a).expect("same") - 1.0).abs() < 1e-6);
}

#[test]
fn encoder_and_index_reject_oversized_dimensions() {
    let too_large = MAX_EMBEDDING_DIM + 1;
    assert_eq!(
        OfflineSemanticEncoder::new(too_large),
        Err(EncoderError::InvalidDimension { dim: too_large })
    );
    assert_eq!(
        SemanticChartIndex::new(usize::MAX).expect_err("must reject usize::MAX"),
        EncoderError::InvalidDimension { dim: usize::MAX }
    );
}

#[test]
fn search_skips_tampered_cross_scope_deserialized_entries() {
    let encoder = OfflineSemanticEncoder::new(16).expect("valid encoder");
    let mut index = SemanticChartIndex::new(16).expect("valid index");
    index
        .insert_document(&encoder, "scope-a", "doc-a", "creatinine renal lab")
        .expect("insert scope-a");
    index
        .insert_document(&encoder, "scope-b", "doc-b", "creatinine renal lab")
        .expect("insert scope-b");

    let mut json: serde_json::Value = serde_json::to_value(&index).expect("serialize");
    json["scopes"]["scope-a"]["doc-a"]["scope_id"] = serde_json::json!("scope-b");
    let tampered: SemanticChartIndex = serde_json::from_value(json).expect("deserialize tampered");

    let hits = tampered
        .search(&encoder, "scope-a", "creatinine", 5)
        .expect("search");
    assert!(hits.is_empty(), "tampered cross-scope entry must not leak");
}

#[test]
fn decode_rejects_nonzero_reserved_header_flags() {
    let mut encoded = encode_bounded_frame(b"payload").expect("encode");
    encoded[6] = 0x01;
    assert_eq!(
        decode_and_verify_bounded_frame(&encoded),
        Err(FrameEncodeBoundsError::UnsupportedFlags { flags: 0x0001 })
    );
}
