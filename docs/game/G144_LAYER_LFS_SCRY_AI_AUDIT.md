# G144 Layer Solver, LFS Publisher, Scry/Tutor UX, and AI Director Audit

Scope: `ef-layer-dependency-solver`, `ef-lfs-publisher`,
`ef-library-scry-tutor-ux`, and `ef-live-ai-director`.

## Findings and Targeted Fixes

1. **`ef-lfs-publisher/src/promoter.rs` and `src/pack_index.rs`**
   - Added `is_invisible_format_char` (`U+00AD`, `U+061C`, `U+180E`,
     `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) and
     `has_forbidden_percent_encoding` (`%2e`, `%2f`, `%5c`, `%00`, `%25`).
   - Hardened `validate_fs_path`, `validate_virtual_prefix`, and
     `validate_relative_file_path` to reject invisible/bidi format characters
     and percent-encoded traversal or separator sequences.
   - Added `validate_relative_path_str` and enforced it inside
     `try_build_cdn_pack_index` before accepting entries into a `CdnPackIndex`.

2. **`ef-live-ai-director/src/llm_persona.rs` (`contains_spoiler_leak`)**
   - Delegated to `ef_core::spoiler_norm::contains_gated_spoiler(text, 0)`
     ahead of the raw ASCII window scan so printable-ASCII leetspeak,
     punctuation-split, and invisible/bidi obfuscations fail closed with
     `PersonaValidationError::SpoilerLeak`.

3. **Audit-clean crates**
   - `ef-layer-dependency-solver`: duplicate object/effect ID rejection,
     depth-bounded filter/conditional evaluation, pure-integer CR 613 layer
     index (`1..=7`), monotonic timestamps, checked overflow, cycle-step cap,
     and deterministic sink-SCC cycle breaking by `(timestamp, effect_id)`.
   - `ef-library-scry-tutor-ux`: duplicate card ID rejection, modal index
     bounds, conservation and `Brainstorm` exact top-count enforcement, and
     strict owner vs opponent/spectator fog-of-war redaction across Scry,
     Surveil, Mulligan, Tutor, and `project_library_for_viewer`.

## Added QA Suites

- `crates/ef-layer-dependency-solver/tests/g144_layer_dependency_solver_audit_qa.rs`
- `crates/ef-lfs-publisher/tests/g144_lfs_publisher_audit_qa.rs`
- `crates/ef-library-scry-tutor-ux/tests/g144_library_scry_tutor_audit_qa.rs`
- `crates/ef-live-ai-director/tests/g144_live_ai_director_audit_qa.rs`

## Verification

Offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):

- `cargo fmt -p ef-layer-dependency-solver -p ef-lfs-publisher -p ef-library-scry-tutor-ux -p ef-live-ai-director -- --check`: PASS
- `cargo clippy --offline --locked -j 2 -p ef-layer-dependency-solver -p ef-lfs-publisher -p ef-library-scry-tutor-ux -p ef-live-ai-director --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test --offline --locked -j 2 -p ef-layer-dependency-solver -p ef-lfs-publisher -p ef-library-scry-tutor-ux -p ef-live-ai-director --lib --tests`: PASS (`149/149`)
  - `ef-layer-dependency-solver`: `36/36`
  - `ef-lfs-publisher`: `22/22`
  - `ef-library-scry-tutor-ux`: `40/40`
  - `ef-live-ai-director`: `51/51`
- `python3 scripts/check_wall.py`: PASS (`4059 file(s) scanned, 0 violations`)
- Clean-room and pure-ASCII scan: PASS (`8 files, 0 violations`)
