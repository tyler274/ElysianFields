# G141 DRY Phase-2 Dependency Matrix & Desktop Visual QA Pass #21 Checklist

Baseline captured from `python3 scripts/audit_dry_duplication.py --json` at
commit `c8673cd2` (`feat/g63-unified-desktop-web`, zero `Cargo.toml` or
`Cargo.lock` edits).

## 1. Executive Summary

| Pattern | Total Hits | SSOT (`ef-core`) | Test-Only | API Wrapper (Keep) | Raw Prod (Has Dep) | Raw Prod (Missing Dep) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `fnv1a_fn` | 90 | 5 | 18 | 41 | 2 | 24 |
| `sha256_fn` | 17 | 3 | 12 | 1 | 0 | 1 |
| `splitmix64_struct` | 9 | 1 | 1 | 0 | 0 | 7 |
| `encode_wav_fn` | 2 | 1 | 0 | 0 | 1 | 0 |
| `math_struct` | 7 | 0 | 0 | 0 | 3 | 4 |
| **Total** | **125** | **10** | **31** | **42** | **6** | **36** |

Notes:
- `ef-table-chat-whispers/src/types.rs:485` (`pub fn fnv1a_hex`) is flagged by
  the body scan only because `fnv1a_u8` sits 5 lines below it; `fnv1a_hex`
  itself is a public formatter wrapper around `ef_core::digest::fnv1a_64`.
- `m1-mobile-lifecycle/src/state_restore.rs:395` (`fnv1a_32`) is 32-bit FNV-1a
  (`0x811c_9dc5` / `0x0100_0193`) and is **not** wire-compatible with 64-bit
  `ef_core::digest::fnv1a_64`. Leave unchanged unless adding a dedicated
  `fnv1a_32` helper to `ef-core` or bumping the state codec format version.
- Public API delegating wrappers (42 hits across `fnv1a_fn` + `sha256_fn`) and
  test-only helpers/vector checks (31 hits) should remain intact for semver and
  independent test-vector verification.

## 2. Raw Production Implementations Missing `ef-core` (Wave G142 `Cargo.toml` Candidates)

Adding `ef-core = { workspace = true }` unlocks consolidation for the following
crates in a single coordinated Wave G142 PR.

### 2.1 `fnv1a_fn` (24 hits across 22 crates; 21 crates use 64-bit FNV-1a)

| Crate | Location | Symbol | Notes |
| --- | --- | --- | --- |
| `bevy-any-hair` | `crates/bevy-any-hair/src/math.rs:262` | `pub fn fnv1a_64` | 64-bit FNV-1a; check `bevy-*` layering rule before adding `ef-core` |
| `ef-arena-playable-slice` | `crates/ef-arena-playable-slice/src/lib.rs:95` | `pub(crate) fn fnv1a_update` | Internal helper; swap directly |
| `ef-commander-chaos-simulator` | `crates/ef-commander-chaos-simulator/src/sim.rs:380` | `pub fn fnv1a_64` | Also carries raw `SplitMix64` (single dep unlocks both) |
| `ef-commander-permutation-matrix` | `crates/ef-commander-permutation-matrix/src/axes.rs:16` | `pub fn fnv1a_64` | Re-export `ef_core::digest::fnv1a_64` |
| `ef-decklist-import` | `crates/ef-decklist-import/src/normalize.rs:117` | `pub fn fnv1a_deck_digest` | Replace inner byte loop with `fnv1a_64_update` |
| `ef-desktop-wasm-runner` | `crates/ef-desktop-wasm-runner/src/runner.rs:308` | `fn fnv1a_update` | Private helper; swap directly |
| `ef-diff-gui` | `crates/ef-diff-gui/src/snapshot.rs:19` | `pub(crate) fn fnv1a_64` | Internal helper; swap directly |
| `ef-diff-render` | `crates/ef-diff-render/src/image_buffer.rs:286` | `fn fnv1a_update` | Private helper; swap directly |
| `ef-diff-render` | `crates/ef-diff-render/src/suite.rs:154` | `fn fnv1a_update` | Same crate as above |
| `ef-gpu-cloth-hair-compute` | `crates/ef-gpu-cloth-hair-compute/src/gpu_ctx.rs:139` | `pub(crate) fn fnv1a_mix` | Internal helper; swap directly |
| `ef-gpu-golden` | `crates/ef-gpu-golden/src/ratchet.rs:699` | `fn fnv1a_update` | Private helper; swap directly |
| `ef-gpu-offscreen` | `crates/ef-gpu-offscreen/src/wesl_common.rs:32` | `pub(crate) fn fnv1a_bytes` | Internal helper; swap directly |
| `ef-inscryption-genre-bridge` | `crates/ef-inscryption-genre-bridge/src/router.rs:980` | `pub(crate) fn fnv1a_u8` | Internal helper; swap directly |
| `ef-live-ai-director` | `crates/ef-live-ai-director/src/search.rs:21` | `pub fn fnv1a_64` | Also carries raw `SplitMix64` (single dep unlocks both) |
| `ef-live-release-gate` | `crates/ef-live-release-gate/src/digest.rs:17` | `pub fn fnv1a_64` | Re-export `ef_core::digest::fnv1a_64` |
| `ef-match-controller` | `crates/ef-match-controller/src/replay.rs:19` | `pub fn fnv1a_64` | Re-export `ef_core::digest::fnv1a_64` |
| `ef-mtg-full-rules-audit` | `crates/ef-mtg-full-rules-audit/src/lib.rs:105` | `pub(crate) fn fnv1a_64_bytes` | Internal helper; swap directly |
| `ef-multiplayer-pod-server` | `crates/ef-multiplayer-pod-server/src/pod.rs:42` | `pub fn fnv1a_64_bytes` | Public wrapper over `fnv1a_64` |
| `ef-neural-render-frontier` | `crates/ef-neural-render-frontier/src/dvsm.rs:381` | `fn fnv1a_bytes` | Private helper; swap directly |
| `ef-playable-shell` | `crates/ef-playable-shell/src/save_profile.rs:31` | `pub(crate) fn fnv1a_64_update` | Internal helper; swap directly |
| `ef-replicon-transport` | `crates/ef-replicon-transport/src/stats.rs:12` | `pub fn fnv1a_64_update` | Re-export `ef_core::digest::fnv1a_64_update` |
| `ef-scene-studio` | `crates/ef-scene-studio/src/scene_doc.rs:369` | `fn fnv1a_64` | Private helper; swap directly |
| `ef-virtual-geometry` | `crates/ef-virtual-geometry/src/dag.rs:401` | `fn fnv1a_bytes` | Private helper; swap directly |
| `m1-mobile-lifecycle` | `crates/m1-mobile-lifecycle/src/state_restore.rs:395` | `fn fnv1a_32` | **32-bit FNV-1a**; do NOT swap to 64-bit `fnv1a_64` |

### 2.2 `sha256_fn` (1 raw prod hit missing `ef-core`)

| Crate | Location | Symbol | Notes |
| --- | --- | --- | --- |
| `ef-engine-mcp` | `crates/ef-engine-mcp/src/tools.rs:19089` | `pub fn sha256_hex` | Replace local FIPS 180-4 loop with `ef_core::digest::sha256_hex` |

### 2.3 `splitmix64_struct` (7 raw prod hits missing `ef-core`)

| Crate | Location | Symbol | Notes |
| --- | --- | --- | --- |
| `bevy-raytraced-audio` | `crates/bevy-raytraced-audio/src/math.rs:461` | `pub struct SplitMix64` | Check `bevy-*` layering rule; also carries local `Vec3` |
| `bevy-weather-core` | `crates/bevy-weather-core/src/lightning.rs:686` | `struct SplitMix64` | Check `bevy-*` layering rule before adding `ef-core` |
| `ef-commander-ai-playtest` | `crates/ef-commander-ai-playtest/src/pod_runner.rs:1204` | `struct SplitMix64` | Verify exact seed/gamma constants match `ef_core::prng::SplitMix64` |
| `ef-commander-chaos-simulator` | `crates/ef-commander-chaos-simulator/src/sim.rs:347` | `pub struct SplitMix64` | Shares `ef-core` dep with `fnv1a_64` above |
| `ef-diff-gameplay` | `crates/ef-diff-gameplay/src/state_diff.rs:264` | `pub(crate) struct SplitMix64` | Internal helper |
| `ef-live-ai-director` | `crates/ef-live-ai-director/src/search.rs:32` | `struct SplitMix64` | Shares `ef-core` dep with `fnv1a_64` above |
| `ef-net-transport` | `crates/ef-net-transport/src/fault.rs:11` | `pub struct SplitMix64` | Re-export `ef_core::prng::SplitMix64` if constants match |

## 3. Raw Production `math_struct` Missing `glam` (Wave G142 `glam` Candidates)

| Crate | Location | Symbol | Notes |
| --- | --- | --- | --- |
| `bevy-raytraced-audio` | `crates/bevy-raytraced-audio/src/math.rs:20` | `pub struct Vec3` | Verify `f32` vs `f64` and `#[repr(C)]` layout before switching to `glam::Vec3` |
| `ef-gpu-holo-summon-render` | `crates/ef-gpu-holo-summon-render/src/scene11_holo_summon.rs:274` | `struct Vec3` | Check GPU buffer alignment and PSNR golden stability |
| `ef-gpu-pathtrace-tabletop` | `crates/ef-gpu-pathtrace-tabletop/src/scene10_hosiery_ii.rs:185` | `struct Vec3` | Same crate as `scene9_tabletop.rs` (one `glam` dep unlocks both) |
| `ef-gpu-pathtrace-tabletop` | `crates/ef-gpu-pathtrace-tabletop/src/scene9_tabletop.rs:182` | `struct Vec3` | Verify `f32` vs `f64` precision |

## 4. Already Has Dep (No `Cargo.toml` Edit Needed)

These 6 raw prod hits already have the required workspace dependency and can
be consolidated without touching `Cargo.toml`:

| Pattern | Crate | Location | Dep Present | Action |
| --- | --- | --- | --- | --- |
| `fnv1a_fn` | `ef-table-chat-whispers` | `crates/ef-table-chat-whispers/src/types.rs:485,490` | `ef-core` | Replace `fnv1a_u8` raw multiply with `fnv1a_64_update` (keep `pub fn fnv1a_hex`) |
| `encode_wav_fn` | `ef-audio-playback-bridge` | `crates/ef-audio-playback-bridge/src/mixer.rs:407` | `ef-core` | Delegate to `ef_core::pcm::encode_wav_pcm_s16le` (scheduled in G141.1) |
| `math_struct` | `ef-render-pathtrace` | `crates/ef-render-pathtrace/src/bvh.rs:16` | `glam` | Switch to `glam::Vec3` / `DVec3` (scheduled in G141.2) |
| `math_struct` | `ef-rig-anim` | `crates/ef-rig-anim/src/math.rs:9,133` | `glam` | Audit `Vec3` / `Quat` alignment and migrate to `glam` |

## 5. Recommended Wave G142 Grouping (Single-PR `Cargo.toml` Consolidation)

1. **Group A - Add `ef-core` to 25 `ef-*` crates (no `bevy-*` layering risk)**:
   `ef-arena-playable-slice`, `ef-commander-ai-playtest`,
   `ef-commander-chaos-simulator`, `ef-commander-permutation-matrix`,
   `ef-decklist-import`, `ef-desktop-wasm-runner`, `ef-diff-gameplay`,
   `ef-diff-gui`, `ef-diff-render`, `ef-engine-mcp`,
   `ef-gpu-cloth-hair-compute`, `ef-gpu-golden`, `ef-gpu-offscreen`,
   `ef-inscryption-genre-bridge`, `ef-live-ai-director`,
   `ef-live-release-gate`, `ef-match-controller`, `ef-mtg-full-rules-audit`,
   `ef-multiplayer-pod-server`, `ef-net-transport`,
   `ef-neural-render-frontier`, `ef-playable-shell`, `ef-replicon-transport`,
   `ef-scene-studio`, `ef-virtual-geometry` (25 `ef-*` crates total).
   - Check `ef-boundaries` workspace layering rules before editing each
     `Cargo.toml` so no forbidden dependency edges are introduced.
   - Verify exact PRNG gamma/seed and FNV-1a bit-for-bit equality before
     removing each local implementation.
2. **Group B - Evaluate `bevy-*` layering (3 crates)**:
   `bevy-any-hair`, `bevy-raytraced-audio`, `bevy-weather-core`.
   Keep local helpers if `bevy-*` crates must remain independent of `ef-core`
   and `glam`; otherwise consolidate alongside Group A.
3. **Group C - Add `glam` to 2 GPU crates (3 `Vec3` structs)**:
   `ef-gpu-holo-summon-render`, `ef-gpu-pathtrace-tabletop`.
   Run golden/PSNR regression checks after replacing local `Vec3`.
4. **Group D - Intentionally Excluded**:
   `m1-mobile-lifecycle::state_restore::fnv1a_32` (32-bit FNV-1a wire format),
   all 42 public API delegating wrappers, and all 31 test-only helpers.

## 6. Desktop Visual QA Pass #21: UI & Card-Text Seam Checklist

> Note on crate path: no standalone `crates/ef-card-frame-layout` crate exists
> on disk. Card-frame layout and text-fit bounds live in
> `crates/ef-card-renderer-core/src/card_frame_layout_and_text_fit_bounds.rs`.

| Seam Area | Crate / File | Check | Pass Criteria |
| --- | --- | --- | --- |
| Colorblind parity | `ef-rich-card-text` (`src/colorblind_and_keyword_spans.rs`) | Run `build_colorblind_parity_table` and render W/U/B/R/G/C/hybrid pips across all `ColorblindPalette` modes. | Distinct shape/icon + label semantics accompany every color; zero color-only meaning loss. |
| Mana-font PUA fallback | `ef-rich-card-text` (`src/mana_font.rs`, `src/ascii_fallback.rs`) | Test `resolve_effective_symbol_mode`, `is_mana_font_allowed`, `audit_mana_font_coverage`, and unknown-token `PUA_UNKNOWN_FALLBACK` + `render_rich_text_ascii`. | Local font loads offline under permitted profiles; disallowed profiles or missing glyphs fall back cleanly to inline SVG / ASCII with zero tofu boxes. |
| Reminder & symbol wrapping | `ef-rich-card-text` (`src/mana_symbol_and_reminder_wrap_bounds.rs`) | Verify `wrap_oracle_text_bounded` and `fold_reminder_text_bounded` against `MAX_INLINE_SYMBOL_RUN`, `MAX_REMINDER_BYTES`, and `MAX_WRAP_LINES_CAP`. | Zero clipped mana symbols, zero mid-scalar UTF-8 splits, deterministic line-break digests across desktop and WASM. |
| Card-frame box layout & text fit | `ef-card-renderer-core` (`src/card_frame_layout_and_text_fit_bounds.rs`) | Verify `canonical_card_frame_boxes`, `compute_frame_layout_report`, `rects_overlap_pure`, and `estimate_oracle_capacity_chars_pure` across `ORACLE_FONT_MIN_TENTHS_PT..=ORACLE_FONT_MAX_TENTHS_PT` (`ORACLE_FONT_STEP_TENTHS_PT`). | Zero overlapping frame boxes, oracle text fits within box capacity at desktop zoom `100%` / `150%` / `200%`. |
| Non-finite virtualization clamping | `ef-ui-catalog` (`src/virtualized.rs`) | Feed `NaN`, `+Inf`, `-Inf`, and negative values into `compute_visible_range`, `VirtualizedListView::{scroll_to,scroll_by,set_viewport_height}`, and `VirtualizedTableView::scroll_horizontal_by`. | All returned offsets, spacer heights, `total_width_px`, and `total_content_height_px` remain finite and non-negative; `start_row <= end_row <= total_rows`. |
| WCAG 2.1 AA contrast bounds | `ef-ui-catalog` (`src/theme.rs`, `src/catalog_entry_and_contrast_bounds.rs`) | Run `verify_theme_wcag_aa` for both `ThemeMode::Light` and `ThemeMode::Dark`, plus `validate_wcag_aa_contrast_pure` against `WCAG_AA_NORMAL_CONTRAST_X100` (`450`) and `WCAG_AA_LARGE_CONTRAST_X100` (`300`). | Every semantic Light/Dark pair passes WCAG 2.1 AA; low-contrast synthetic pairs fail closed with `ContrastBelowWcagAa` / `ContrastViolation`. |
| Preferences load & IME safety | `ef-ui-catalog` (`src/prefs.rs`, `src/composer.rs`) | Verify `DesktopPrefsStore::load` rejects files exceeding `MAX_DESKTOP_PREFS_BYTES` (`64 KiB`) and `ComposerSurface` handles mid-UTF-8 `ImePreedit` / `next_cluster_boundary` and non-finite `SoftKeyboardInsets`. | Zero panics, bounded reads, clean error propagation. |
