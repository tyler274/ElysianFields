# G140 Visual QA Audit

Audit and hardening of `crates/ef-arena-bevy-gui/src/visual_qa.rs` with focused
regression tests in `crates/ef-arena-bevy-gui/tests/g140_visual_qa_audit_tests.rs`.

## Findings & Fixes

1. **Non-finite node size/transform and viewport bypass in `audit_ui_nodes`**:
   - Previously `size.x <= 0.0` and viewport bounds checks evaluated to `false`
     when `ComputedNode::size()` or `UiGlobalTransform::translation` contained
     `NaN`, silently passing invalid nodes as healthy.
   - Added `sanitize_qa_viewport(width, height)` falling back to
     `VISUAL_QA_WIDTH x VISUAL_QA_HEIGHT` when either dimension is non-finite
     or non-positive.
   - Flagged non-finite sizes under `zero_size_count` and non-finite bounds
     under `out_of_viewport_count`.
2. **Stale screenshot observer race after timeout**:
   - Previously `DesktopVisualQaRunner` reused the same `Arc<AtomicBool>` pair
     across stops, so a late observer firing after `SCREENSHOT_TIMEOUT_FRAMES`
     could flip the next stop's `captured_flag`.
   - Now `QaPhase::Settle` allocates fresh per-capture `Arc<AtomicBool>` flags
     whenever spawning `Screenshot::primary_window()`.
3. **Output filename traversal safety**:
   - Added `validate_qa_output_filename(&str)` rejecting empty strings, `..`,
     `/` and `\`, whitespace/control/non-ASCII bytes, and non-`.png` extensions,
     and applied it before joining `stop.png_file`.
4. **Overflow-safe report totals**:
   - Switched `write_report` sums to `fold(0usize, usize::saturating_add)`.
5. **Pure-ASCII source & diagnostics**: PASS
   - Verified `visual_qa.rs` and all sample audit diagnostics are strictly pure
     ASCII.
