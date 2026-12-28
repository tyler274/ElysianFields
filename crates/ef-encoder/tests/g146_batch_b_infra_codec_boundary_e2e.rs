//! G146 Batch B E2E coverage for `ef-encoder`: `f64`-promoted normalization on
//! `NaN`/`Inf`/`1e25`/`f32::MAX` vectors and checked frame total bounds.

#![forbid(unsafe_code)]

use ef_encoder::{EmbeddingVector, OfflineSemanticEncoder, checked_frame_total_bytes_pure};

#[test]
fn encoder_normalizes_extreme_vectors_and_guards_frame_overflow() {
    let extreme =
        EmbeddingVector::from_raw_normalized(vec![1.0e25, -1.0e25, f32::NAN, f32::INFINITY]);
    assert!(extreme.as_slice().iter().all(|v| v.is_finite()));
    let norm = extreme.l2_norm();
    assert!(norm.is_finite() && (norm - 1.0).abs() < 1.0e-4);

    let enc = OfflineSemanticEncoder::new(64).expect("valid dimension");
    let a = enc.encode("Astral Express trailblaze");
    let b = enc.encode("Astral Express trailblaze");
    assert_eq!(a.as_slice(), b.as_slice());
    let sim = a.cosine_similarity(&b).expect("same dim");
    assert!(sim.is_finite() && (sim - 1.0).abs() < 1.0e-4);

    assert_eq!(checked_frame_total_bytes_pure(16, usize::MAX, 1024), None);
    assert_eq!(checked_frame_total_bytes_pure(16, 1025, 1024), None);
    assert_eq!(checked_frame_total_bytes_pure(16, 64, 1024), Some(80));
}
