# G144.4 QA Report: `ef-live-settings`, `ef-arena-table-ux`, `ef-playable-shell`

- Branch: `feat/g144-settings-table-shell-parity` (base `2ea479f2`)
- Scope: read-only audit + additive `g144_*_qa.rs` suites (zero `Cargo.*`/runtime/rules edits).
- Blocking production defects found: **0**.

## Key Parity Finding: 7 Canonical VRAM Tiers (`2..=24 GiB`, Not `4..=32 GiB`)

Both `ef_live_settings::GpuVramTier::ALL` and `ef_playable_shell::CANONICAL_VRAM_TIER_SPECS` agree identically on the 7 canonical GPU VRAM tiers using a 10% OS/compositor reserve:

| Tier | Nominal MiB | Usable MiB (10% reserve) |
| --- | ---: | ---: |
| `mobile_webgpu` | 2,048 | 1,844 |
| `mobile_soc_4gib` | 4,096 | 3,687 |
| `laptop_6gib` | 6,144 | 5,530 |
| `discrete_8gib` | 8,192 | 7,373 |
| `discrete_12gib` | 12,288 | 11,060 |
| `discrete_16gib` | 16,384 | 14,746 |
| `discrete_24gib_rtx4090` | 24,576 | 22,119 |

No `32 GiB` tier currently exists in either Rust crate; web/desktop UI selectors that offer `4g..32g` should reconcile with these 7 canonical tiers.

## Added QA Suites

1. `crates/ef-live-settings/tests/g144_live_settings_parity_qa.rs` (2 tests): verifies all 7 tiers, 10% reserve math, mobile/WebGPU fallback clamping, zero-restart hot-reload plans, and out-of-range style-lock rejection.
2. `crates/ef-arena-table-ux/tests/g144_table_ux_commander_qa.rs` (2 tests): verifies disjoint 4p Commander arrow lanes, lethal-arrow retention while hovering non-lethal objects, token collapsing, and stack folding count conservation.
3. `crates/ef-playable-shell/tests/g144_playable_shell_parity_qa.rs` (2 tests): verifies zero-restart hot-swap receipts, `2..=24 GiB` 7-tier parity, `0 ms` reduced-motion/skip clamping, pure-ASCII labels, and VRAM band boundaries.
