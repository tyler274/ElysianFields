#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mechanic_explainer::{
    MAX_TOOLTIP_RECURSION_DEPTH, MechanicCategory, all_mechanics, effective_tooltip_depth_cap_pure,
    mechanic_count, sanitize_explainer_text_ascii,
};

#[test]
fn mechanic_catalog_is_exact_104_partition_with_zero_empty_categories() {
    let entries = all_mechanics();
    assert_eq!(mechanic_count(), 104);
    assert_eq!(entries.len(), 104);

    let mut seen_ids = BTreeSet::new();
    let mut counts: BTreeMap<MechanicCategory, usize> = BTreeMap::new();
    for entry in &entries {
        assert!(
            seen_ids.insert(entry.id.as_str()),
            "duplicate mechanic id `{}`",
            entry.id
        );
        assert!(!entry.name.trim().is_empty());
        assert!(!entry.cr_citation.trim().is_empty());
        *counts.entry(entry.category).or_insert(0) += 1;
    }

    let mut total = 0usize;
    for cat in MechanicCategory::ALL {
        let count = counts.get(&cat).copied().unwrap_or(0);
        assert!(count > 0, "category {:?} must not be empty", cat);
        total += count;
    }
    assert_eq!(total, 104);
}

#[test]
fn tooltip_depth_cap_and_ascii_sanitizer_stay_bounded_and_clean() {
    assert_eq!(effective_tooltip_depth_cap_pure(0), 0);
    assert_eq!(
        effective_tooltip_depth_cap_pure(u8::MAX),
        MAX_TOOLTIP_RECURSION_DEPTH
    );

    let clean = sanitize_explainer_text_ascii("Ward {2}\u{202E}\u{200B}\x00\x07\x1b.");
    assert_eq!(clean, "Ward [2].");
    assert!(clean.is_ascii());
}
