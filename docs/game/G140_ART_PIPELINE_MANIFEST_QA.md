# G140 Art Pipeline Manifest Schema, Prompt Parity, and Distribution Gate QA

Integration QA suite added at
`crates/ef-art-pipeline-manifest/tests/g140_art_pipeline_manifest_qa_tests.rs`
exercising `ef-art-pipeline-manifest` public APIs (this crate owns Git-LFS
SHA-256 content addressing, schema/slot/byte-budget validation, `Dev` vs
fail-closed `Commercial` replacement/narrator-fallback gating, and canonical
JSON serialization; filesystem path-traversal checks live in mirror/IO crates).

## Verified Invariants

1. **Schema, Slot Bounds & SHA-256 Pointer Integrity**:
   - Exercises `clamp_manifest_slot_cap_pure`, `validate_schema_version_pure`,
     overflow-safe `checked_accumulate_manifest_bytes_pure`,
     `is_valid_slot_id_pure`, duplicate slot-ID rejection, and byte-budget
     enforcement.
   - Verifies lowercase FIPS 180-4 SHA-256 hex validation (`sha256_hex`,
     `is_valid_sha256_hex`) and Git-LFS v1 pointer round-trips and malformed
     input rejection.
2. **Dev vs Fail-Closed Commercial Gate & Prompt Parity**:
   - Confirms `DistributionProfile::Dev` permits placeholders and clones with an
     itemized replacement queue, while `DistributionProfile::Commercial` fails
     closed on unbacked placeholders (retaining `prompt_ref_id`) and routes
     `NonCommercialClone` voice stems to the locked narrator fallback UUID
     (`00613a3b-6460-4b4c-81df-13b06418310e`).
3. **Canonical Deduplication & JSON Determinism**:
   - Checks order-independent `LfsManifestV1` canonicalization, pure-ASCII
     JSON round-tripping, and content-addressed `deduplicate_by_sha256()`
     reclaimable-byte accounting.
