# G144 Fluid, Wetness, Kinetic UI, and Cosmetics Deep Audit

Scope: `avian-fluid-sim`, `bevy-wesl-wetness`, `bevy-kinetic-ui`, and
`ef-cosmetics-playmats`.

## Findings and Targeted Fixes

1. **`bevy-kinetic-ui/src/spring.rs` (`SpringScalar`, `SpringVec3`)**
   - Sanitized non-finite inputs in `snap_to` and `set_target` (mapping
     non-finite components to `0.0`).
   - Hardened `step` to snap back to sanitized `target` if internal state or
     post-step displacement/velocity becomes non-finite.
   - Hardened `is_settled` to return `false` on non-finite `value`, `target`, or
     `velocity`, and to replace non-finite `threshold` (e.g. `f32::INFINITY`)
     with `SETTLE_THRESHOLD_DEFAULT` so diverged springs never report settled.

2. **`ef-cosmetics-playmats/src/entitlement_and_foil_budget_bounds.rs` (`evaluate_cosmetic_entitlement`)**
   - Added `is_clean_cosmetic_id` rejecting blank IDs as well as ASCII/Unicode
     control characters (`char::is_control()`) and invisible/bidi formatters
     (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`,
     `U+2060..=U+2069`, `U+FEFF`) on both `item_id` and `fallback_id`.

3. **Audit-clean crates**
   - `avian-fluid-sim`: pure-integer particle pool conservation, rain
     absorption/runoff conservation, monotonic evaporation decay, and non-finite
     sanitization in `character_runoff` verified.
   - `bevy-wesl-wetness`: `cpu_ref` non-finite sanitization, LDR clamp, and
     film/contact-angle bounds verified.

## Added QA Suites

- `crates/avian-fluid-sim/tests/g144_fluid_wetness_audit_qa.rs`
- `crates/bevy-wesl-wetness/tests/g144_wesl_wetness_audit_qa.rs`
- `crates/bevy-kinetic-ui/tests/g144_kinetic_ui_audit_qa.rs`
- `crates/ef-cosmetics-playmats/tests/g144_cosmetics_playmats_audit_qa.rs`

## Verification

- `cargo fmt -p avian-fluid-sim -p bevy-wesl-wetness -p bevy-kinetic-ui -p ef-cosmetics-playmats -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p avian-fluid-sim -p bevy-wesl-wetness -p bevy-kinetic-ui -p ef-cosmetics-playmats --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p avian-fluid-sim -p bevy-wesl-wetness -p bevy-kinetic-ui -p ef-cosmetics-playmats --lib --tests`: PASS (112/112: `avian-fluid-sim` 20/20, `bevy-kinetic-ui` 19/19, `bevy-wesl-wetness` 22/22, `ef-cosmetics-playmats` 51/51)
- `python3 scripts/check_wall.py`: PASS (3976 file(s) scanned, 0 violations)
- Clean-room and pure-ASCII scan: PASS (7 files, 0 violations)
