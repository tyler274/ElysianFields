# G144 VFX Summon, Viewport WGPU Bridge, Virtual Geometry, and Wiki Voice Audit

Deep audit, targeted hardening fixes, and regression QA coverage across four crates:

- `crates/ef-vfx-summon`
- `crates/ef-viewport-wgpu-bridge`
- `crates/ef-virtual-geometry`
- `crates/ef-wiki-voice-catalog`

## Scope and Security Findings

### Fixed Production Gaps

1. **`crates/ef-wiki-voice-catalog/src/hsr_manifest_bridge.rs` (`is_invisible_format_char`)**
   - Extended invisible/format character stripping to include Mongolian vowel separator (`U+180E`) and invisible operators (`U+2061..=U+2065`, widening `U+2060` to `U+2060..=U+2065`).
2. **`crates/ef-wiki-voice-catalog/src/normalizer.rs` (`validate_media_path`)**
   - Rejects invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) and parent-directory traversal segments (`..`).
3. **`crates/ef-wiki-voice-catalog/src/sources.rs` (`validate_character_name`)**
   - Rejects backslashes (`\`), percent-encoded traversal/separator/NUL/double-encoding (`%2e`, `%2f`, `%5c`, `%00`, `%25`), and invisible/bidi format characters.

### Verified Clean Areas

- `crates/ef-vfx-summon`:
  - Non-finite sanitization on `SummonSequence` duration/elapsed/timestamps, `WeatherGemVfxInput` fields, and `lightning_flash_at_delay_ms`.
  - Reduced-motion clamps (`MAX_REDUCED_MOTION_FLASH = 0.15`, `MAX_REDUCED_MOTION_RAIN_DENSITY = 0.25`, `rivulet_scroll_speed = 0.0`, `particle_scale_factor = 0.25`).
  - Particle LOD culling beyond `LOD_FAR_MAX_MM` and burst clamping against `MAX_SINGLE_BURST_PARTICLES`.
- `crates/ef-viewport-wgpu-bridge`:
  - `build_hosiery_uniform_block` rejects non-finite and non-positive coverage, enforces finite output fields, and packs cleanly to 48 bytes (16-byte aligned).
  - WebGPU surface dimension bounds (`1..=8_192`), checked pixel counts, and frame-pacing FPS/budget clamps (`15..=240`).
- `crates/ef-virtual-geometry`:
  - `MeshletDag::build` and `select_lod_cut` reject empty/non-finite meshes, cameras, and SSE bounds.
  - Pure-integer LOD clamping (`0..=MAX_LOD_LEVEL`), monotonic parent-child transitions, and fail-closed cluster index validation.
- `crates/ef-wiki-voice-catalog`:
  - Commercial routing fails closed from wiki `.ogg` sources to canonical narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e` with mandatory `design_prompt`.

## Added QA Suites

All added suites use `#![forbid(unsafe_code)]` and pure ASCII:

- `crates/ef-vfx-summon/tests/g144_vfx_summon_audit_qa.rs` (3 tests)
- `crates/ef-viewport-wgpu-bridge/tests/g144_viewport_wgpu_audit_qa.rs` (2 tests)
- `crates/ef-virtual-geometry/tests/g144_virtual_geometry_audit_qa.rs` (2 tests)
- `crates/ef-wiki-voice-catalog/tests/g144_wiki_voice_audit_qa.rs` (3 tests)

## Offline Verification Results

- `cargo fmt -p ef-vfx-summon -p ef-viewport-wgpu-bridge -p ef-virtual-geometry -p ef-wiki-voice-catalog -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-vfx-summon -p ef-viewport-wgpu-bridge -p ef-virtual-geometry -p ef-wiki-voice-catalog --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-vfx-summon -p ef-viewport-wgpu-bridge -p ef-virtual-geometry -p ef-wiki-voice-catalog --lib --tests`: PASS (`123/123`)
  - `ef-vfx-summon`: `30/30` (`lib` 0, `g140_vfx_summon_audit_tests` 3, `g140_vfx_summon_qa_tests` 3, `g141_vfx_summon_qa` 3, `g142_weather_gem_vfx_qa` 3, `g143_vfx_summon_qa` 2, `g144_vfx_summon_audit_qa` 3, `particle_budget_and_lod_bounds_tests` 2, `vfx_and_audio` 11)
  - `ef-viewport-wgpu-bridge`: `30/30` (`lib` 16, `bevy_plugin_tests` 0, `g140_viewport_wgpu_bridge_audit_tests` 4, `g140_viewport_wgpu_bridge_qa_tests` 3, `g143_wgpu_bridge_desc_qa` 3, `g144_viewport_wgpu_audit_qa` 2, `surface_and_frame_pacing_bounds_tests` 2)
  - `ef-virtual-geometry`: `34/34` (`lib` 19, `cluster_lod_and_triangle_budget_bounds_tests` 2, `g140_virtual_geometry_audit_tests` 2, `g140_virtual_geometry_lod_qa_tests` 3, `g141_virtual_geometry_qa` 3, `g142_vgeom_dag_qa` 3, `g144_virtual_geometry_audit_qa` 2)
  - `ef-wiki-voice-catalog`: `29/29` (`lib` 0, `main` 0, `g140_wiki_voice_catalog_audit_tests` 3, `g140_wiki_voice_catalog_qa_tests` 3, `g141_wiki_voice_qa` 3, `g144_wiki_voice_audit_qa` 3, `hsr_manifest_audit_tests` 7, `voice_licensing_and_fallback_tests` 2, `wiki_voice_catalog_tests` 8)
- `python3 scripts/check_wall.py`: PASS (`4038 file(s) scanned, 0 violations` prior to adding this doc; re-verified after adding this doc before commit).
