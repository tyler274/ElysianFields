# G140 Corpus Ingestor Bridge QA

Integration test suite in
`crates/ef-corpus-ingestor-bridge/tests/g140_corpus_ingestor_bridge_qa_tests.rs`
verifying offline locator hygiene, 5-source manifest validation, SHA-256
content-address integrity, bounded batch accounting, order-independent bundle
digests, and monotonic diff enforcement.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `offline_locator_and_five_source_manifest_validation_fail_closed` | `validate_offline_locator`, `build_offline_bundle`, `verify_complete_five_source_bundle` | All 10 network URI schemes rejected; empty ID, empty list, duplicate source, and missing required source fail closed |
| `content_address_sha256_and_tamper_rejection` | `validate_sha256_hex`, `validate_digest_bytes_format_pure`, `verify_bundle_integrity` | Malformed/uppercase/short digests rejected; payload and bundle digest tampering fail closed |
| `batch_cap_monotonic_offset_and_accounting_conservation` | `IngestBatchVerifier`, `clamp_ingest_batch_size_pure`, `try_step_ingest_batch_pure` | Batch cap clamped `[1, 4_096]`; strict monotonic offsets; `accepted + skipped + rejected == submitted`; `CounterOverflow` fail-closed |
| `deterministic_bundle_digest_and_monotonic_diff_guard` | `build_offline_bundle`, `enforce_monotonic_diff`, `run_corpus_ingestor_bridge_showcase` | Reversed input ordering yields identical `bundle_sha256`; card-count regression fails closed; showcase digest deterministic |
