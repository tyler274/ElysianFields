# G140.367 Audit: `ef-hsrmd-stage-compiler`

## Scope
- Crate: `crates/ef-hsrmd-stage-compiler/src/`
- Branch: `feat/g140-hsrmd-stage-compiler-audit`
- Files updated:
  - `crates/ef-hsrmd-stage-compiler/src/spoiler.rs`
  - `crates/ef-hsrmd-stage-compiler/src/parser.rs`
  - `crates/ef-hsrmd-stage-compiler/src/error.rs`
  - `crates/ef-hsrmd-stage-compiler/src/report.rs`
  - `crates/ef-hsrmd-stage-compiler/src/compile.rs`
- Tests added:
  - `crates/ef-hsrmd-stage-compiler/tests/g140_hsrmd_stage_compiler_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs`
  - Both zero-escape `#[cfg(kani)]` harnesses in `src/act_scene_cue_and_line_bounds.rs` untouched
  - Commercial frame narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` preserved
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Spoiler Firewall normalization and bidi bypass (`src/spoiler.rs`)**
   - `contains_restricted_alias` previously scanned only raw 7-byte UTF-8 sliding windows against `LATE_V4_FORBIDDEN_ALIAS_HASH`, missing homoglyphs, zero-width characters, combining diacritics, fullwidth ASCII, leetspeak, separator-split tokens, repeated-character stretching, and RTL bidi-reversed payloads (`U+202B` RLE, `U+202E` RLO, `U+2067` RLI).
   - Added pure-ASCII `fold_alias_char`, `normalize_alias_key`, `collapse_consecutive_chars`, `has_rtl_bidi_control`, and `window_matches_restricted_hash` reusing the existing imported `fnv1a_lower_str` (zero new hash helpers, zero literal gated tokens).
   - Extended `audit_document_spoiler_firewall` to also inspect `frontmatter.chapter_id`, `frontmatter.pov`, `frontmatter.location`, `scene.pov`, `turn.speaker`, `boss_phase.track_id`, and `sound_directives[i].track_id` while continuing to exclude internal `frontmatter.narrator_persona` per `staged-3d-play-spec.md` section 1.3.
   - Extended `audit_compiled_act_spoiler_firewall` to also inspect `beat.speaker`, `beat.omnivoice_performance_text`, and `beat.qwen_performance_text`.
2. **Numeric scene ID truncation (`src/parser.rs`)**
   - `parse_scene_directive` silently truncated `next_num as u32` and ignored `u32` parse failure on all-digit scene IDs. Now fails closed with `HsrmdCompilerError::InvalidDirective`.
3. **Widening cast hygiene (`src/compile.rs`)**
   - Replaced `(turn_idx + 1) as u64` with `u64::try_from(turn_idx).unwrap_or(0).saturating_add(1)` for both VFX choreography calls.
4. **Pure-ASCII clean-room compliance (`src/error.rs`, `src/parser.rs`, `src/spoiler.rs`, `src/report.rs`)**
   - Replaced non-ASCII `U+2013` en-dashes, `U+00A7` section symbol, and `U+2014` em-dash in `showcase_hsrmd_script()` with pure ASCII equivalents (`-`, `section `, `--`).
   - Added a regression test asserting every `.rs` file in `crates/ef-hsrmd-stage-compiler/src/` is strictly pure ASCII.

## Verified Notes
- `src/parser.rs` uses flat iterative loops with zero recursion; `stereo_pan` already rejects non-finite and out-of-range values (`NaN`, `inf`, `-inf`, outside `-1.0..=1.0`).
- `src/report.rs` retains `.expect(...)` inside `run_hsrmd_stage_compiler_showcase()` because it is an explicit `# Panics` static self-check entry point.
- No new DRY duplication helpers or external dependencies were introduced.
