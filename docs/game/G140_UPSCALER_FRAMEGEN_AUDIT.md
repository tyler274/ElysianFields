# G140 Upscaler & Framegen Bridge Audit

Hardening audit for `crates/ef-upscaler-framegen-bridge/src/`:

## Findings & Fixes
1. **Divide-by-zero / out-of-bounds panic in `JitterSequence::sample_for_frame` (`jitter.rs`)**: Guarded empty `samples` and clamped the modulo denominator to `phase_count.min(samples.len()).max(1)` with safe `.get(idx)` access.
2. **Non-finite mip-bias guard (`jitter.rs`)**: Ensured `build_reactive_mask_directive` maps non-finite `hosiery_mip_bias_ev` values (including `+Inf`) to `0.0`.
3. **Pure-ASCII source hygiene (`backend.rs`, `framegen.rs`, `jitter.rs`)**: Replaced `U+00D7` multiplication signs and `U+00E9` accented letters in doc comments with ASCII `x` and `e` so all 8 `src/*.rs` files are 100% pure ASCII.
4. **Verified invariants**: Fail-closed fallback negotiation (`backend.rs`), saturating VRAM budget accounting (`framegen.rs`), finite camera/matrix validation and intact zero-escape Kani harnesses (`streamline_dlss5.rs`).
5. **Regression tests (`tests/g140_upscaler_framegen_audit_tests.rs`)**: 3 tests covering zero-phase/empty/mismatched `JitterSequence`, non-finite timing rejection, `u32::MAX` VRAM saturation, non-finite reactive-mask coverage rejection, and WebGPU fallback negotiation.
