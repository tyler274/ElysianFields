# G140.270: `ef-mtg-importer` Script/Style Block Sanitization

## Root Cause
`sanitize_import_line` in `crates/ef-mtg-importer/src/universal_import_bounds_and_sanitization.rs` previously tracked only single `<...>` angle-bracket tags, so `<script>alert(1)</script>` and `<style>...</style>` stripped the tags while leaving executable/stylesheet text behind.

## Fix
Added pure-ASCII, linear-time, zero-regex block helpers (`parse_blocked_open_tag` and `find_blocked_close_tag_end`) inside `sanitize_import_line`:
- Drops `<script>...</script>` and `<style>...</style>` block contents ASCII case-insensitively, including attributes and trailing whitespace inside closing tags (`</SCRIPT >`).
- Drops through end of line fail-closed when a `<script>` or `<style>` block is unclosed or the opening tag lacks `>`.
- Honors self-closing tags (`<script src=x/>`) without swallowing following card text.
- Enforces tag-name boundaries so unrelated prefixes such as `<scripting>` or `<styled>` keep their inner text.
- Preserves existing `#[kani::proof]` harnesses untouched and updates the assertion in `universal_import_bounds_and_sanitization_tests.rs` plus regression cases in `g140_mtg_importer_qa_tests.rs`.
