# G140 HoYoverse Model Catalog Indexing, Rigging, and Material Tag QA

Integration QA suite added at
`crates/ef-hoyo-model-catalog/tests/g140_hoyo_model_catalog_qa_tests.rs`
exercising `ef-hoyo-model-catalog` public APIs.

## Verified Invariants

1. **Deterministic Catalog Indexing & Fail-Closed Offline Validation**:
   - Checks determinism of `normalize_viewer_slug`, `relaxed_search_key`,
     `semantic_tag_key`, and `sha256_bytes`.
   - Verifies fail-closed rejection on empty/malformed JSON
     (`parse_catalog_json`), missing offline mirror root (`index_mirror`), and
     empty/truncated/bad-magic PMX payloads (`parse_pmx`).
2. **Rigging, Hosiery, Garter & Abyssal Tags + Commercial Gate**:
   - Checks all 9 `CharacterRigArchetype::ALL` presets enforce fail-closed
     Commercial blocking with deterministic 16-hex digests and non-empty
     replacement prompt keys while remaining usable under `NonCommercial`.
   - Verifies `Skirk` (`ABYSSAL_SUBSURFACE`, `GARTER_BELT_STRAPS`,
     `SKINDENTATION_RING`, `RAIN_WETNESS_RIVULETS`) and `Kafka` (`HOSIERY_SHEER`,
     `HOSIERY_FISHNET`, `SECONDARY_JIGGLE`) flags plus semantic material/bone
     classification (`classify_material`, `classify_bone`).
3. **Garter, Skindentation & Damped Spring Rig Audit**:
   - Verifies order-independent `audit_digest_hex`, strict damped spring energy
     dissipation (`step_damped_spring_energy_bps`), and fail-closed reporting of
     excess tension/depth, undamped springs, duplicate IDs, and Commercial
     replacement parity breaches.
