//! G146 E2E coverage for `ef-arena-table-ux`: control/invisible/BiDi stripping
//! in bundled arrow labels and count badge overflow safety.

#![forbid(unsafe_code)]

use ef_arena_table_ux::{format_arrow_label, format_count_badge};

#[test]
fn arrow_label_strips_control_and_bidi_and_badges_stay_bounded() {
    let label = format_arrow_label(1_500, "Seat\u{200B} 2\u{202E}\x1b\u{FEFF}", 36, true);
    assert_eq!(label, "x1.5k -> Seat 2 | 36 dmg [LETHAL]");
    assert_eq!(format_count_badge(u64::MAX), "x18446744073.7B");
}
