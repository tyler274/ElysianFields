# G143.10: Prompt Pack v2, Asset Baker & Studio CLI Bridge QA

## Scope

Zero `Cargo.toml` or `Cargo.lock` edits; targeted QA regression coverage across:

1. **`crates/ef-asset-prompt-forge`** (`tests/g143_prompt_forge_v2_qa.rs`):
   - Prompt Pack v2 deterministic counts, JSON/Markdown rendering, pure-ASCII output, schema/digest tamper rejections, path-traversal ID rejections, and Book 1-4B spoiler detection.
   - Commercial replacement pack validation and parity audit (`BuildDistributionMode::Commercial`).

2. **`crates/ef-asset-baker`** (`tests/g143_asset_baker_bounds_qa.rs`):
   - Lowercase 64-char SHA-256 hex validation, `clamp_lod_tris_pure`, monotonic LOD chain validation (`1..=MAX_LOD_LEVELS`, `<= MAX_LOD_TRIS_CEILING`), overflow-safe `checked_accumulate_bytes_pure`, deterministic `digest_manifest_assets`, and `AssetBakeConfig::validate()` bounds.

3. **`crates/ef-studio-cli-bridge`** (`tests/g143_studio_cli_bridge_qa.rs`):
   - IPC header/payload bounds (`ZeroHeader`, `EmptyPayload`, `LengthOverflow`, `FrameTooLarge`, `FrameLengthMismatch`) and request timeout clamping (`MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS`).
   - Deterministic pure-ASCII showcase report/JSON, dry-run `execute_workflow` artifact verification, and tampered signature rejection.

## Bugs Uncovered & Fixed

- **`crates/ef-asset-prompt-forge/src/pack_v2.rs` (`validate_prompt_pack_v2`)**: previously checked only that `fnv1a_64_digest` and `sha256_digest` were non-empty clean-room text strings without verifying them against `compute_prompt_pack_v2_digests(pack)`. Hardened to fail closed on any mismatched `fnv1a_64_digest` or `sha256_digest`.

## Verification Summary

- `cargo fmt -p ef-asset-prompt-forge -p ef-asset-baker -p ef-studio-cli-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-asset-prompt-forge -p ef-asset-baker -p ef-studio-cli-bridge --all-targets -- -D warnings`: PASS (0 warnings, 0.76s)
- `cargo test -j 2 --offline --locked -p ef-asset-prompt-forge -p ef-asset-baker -p ef-studio-cli-bridge --lib --tests`: PASS (`80/80`: `ef-asset-baker` `18/18`, `ef-asset-prompt-forge` `32/32`, `ef-studio-cli-bridge` `30/30`)
- `python3 scripts/check_wall.py`: PASS (`3717 file(s) scanned, 0 violations`)
