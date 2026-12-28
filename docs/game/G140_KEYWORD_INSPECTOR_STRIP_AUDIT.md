# G140 Keyword Inspector Strip Audit

## Audit Scope

- File audited: `crates/ef-arena-bevy-gui/src/keyword_inspector_strip.rs`
- Added test file: `crates/ef-arena-bevy-gui/tests/g140_keyword_inspector_audit_tests.rs`

## Findings and Fixes

1. **Vertical overflow clamping (fixed)**: `KeywordInspectorStripRootMarker` had `width`,
   `max_width`, and `Overflow::clip()`, but no `max_height`, allowing a 20-keyword card tooltip
   to expand vertically past the top edge of `1280x720` / `1440x900` viewports. Added
   `KEYWORD_INSPECTOR_MAX_HEIGHT_PX = 420.0` (`bottom: 72 + max_height: 420 = 492 <= 720`).
2. **Long-title header clamping (fixed)**: `KeywordInspectorState::inspect_card` scrubbed
   non-ASCII bytes and spoiler tokens via `scrub_pure_ascii_no_spoiler`, without capping title
   length. Added `KEYWORD_INSPECTOR_MAX_TITLE_BYTES = 64` and `scrub_and_clamp_title` to
   truncate titles over 64 ASCII bytes with `"..."`.
3. **Word-boundary and em-dash safety (verified)**: Official MTG em-dash separators
   (`Ward-Pay 2 life` with `U+2014`) match cleanly, repeated keywords deduplicate in canonical
   order, and substring/prefix traps (e.g., `first striker`, `rewarding`, `scrying`) are
   rejected.
4. **Pure-ASCII, spoiler firewall, and `B0004` hierarchy hygiene (verified)**: All rendered
   `Text` nodes are strictly ASCII, restricted v4.x tokens redact to `"[REDACTED]"`, and every
   spawned parent/child pair carries `Node` with zero `B0004` warnings.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_keyword_inspector_audit_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
