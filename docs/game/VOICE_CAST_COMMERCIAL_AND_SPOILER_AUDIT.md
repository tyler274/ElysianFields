# Voice Cast Bridge Commercial Fallback and Spoiler Audit

Pure-Rust, zero-`unsafe`, `wasm32`-clean audit module in
`crates/ef-voice-cast-bridge/src/commercial_fallback_and_spoiler_audit.rs`.

## Guarantees

1. **Commercial Fail-Closed Licensing Gate**: Reuses
   `crate::commercial_cast_fallback::evaluate_cast_gate_pure` and
   `DEFAULT_FALLBACK_NARRATOR_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
   Under `DistributionProfile::Commercial`, `.ogg`-cloned and
   `non_commercial_only` voices fail closed unless routed to the canonical
   narrator fallback UUID.
2. **OmniVoice `design_prompt` Completeness** (`validate_design_prompt`):
   Requires non-empty, printable-ASCII prompts within `8..=512` bytes.
3. **Book 1-4B Spoiler Firewall Subtitle Audit**: Reuses
   `crate::commercial_cast_fallback::scrub_cast_metadata_spoiler` to reject
   gated narrator identity leaks prior to Book 5A while allowing them at
   `book_index >= 5`.

## Verification

- `cargo fmt -p ef-voice-cast-bridge -- --check`
- `cargo clippy -j 2 -p ef-voice-cast-bridge --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-voice-cast-bridge --offline --locked`
- `cargo test -j 2 -p ef-voice-cast-bridge --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify Commercial
fallback enforcement and exact `design_prompt` length bounds.
