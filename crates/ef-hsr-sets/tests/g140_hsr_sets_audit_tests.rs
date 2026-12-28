#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-hsr-sets`.

use ef_core::spoiler_norm::contains_gated_spoiler;
use ef_hsr_sets::{
    DraftConfig, DraftError, HSR_SETS_SPOILER_BOOK_5A_INDEX, all_hsr_card_records,
    audit_all_hsr_sets, simulate_penacony_draft_with_config,
};

#[test]
fn draft_config_rejects_oversized_target_deck_size_without_oom() {
    let cfg = DraftConfig {
        target_deck_size: usize::MAX,
        ..DraftConfig::default()
    };
    assert!(matches!(
        simulate_penacony_draft_with_config(1, cfg),
        Err(DraftError::InvalidConfig { .. })
    ));

    let too_small = DraftConfig {
        target_deck_size: 1,
        ..DraftConfig::default()
    };
    assert!(matches!(
        simulate_penacony_draft_with_config(1, too_small),
        Err(DraftError::InvalidConfig { .. })
    ));
}

#[test]
fn ultimate_names_and_boss_phase_titles_are_checked_by_spoiler_firewall() {
    let gated_book = HSR_SETS_SPOILER_BOOK_5A_INDEX.saturating_sub(1);
    for rec in all_hsr_card_records() {
        if let Some(ult) = &rec.spec.ultimate {
            assert!(
                !contains_gated_spoiler(&ult.signature_name, gated_book),
                "spoiler leak in ultimate for {}",
                rec.spec.id.0
            );
        }
        if let Some(saga) = &rec.spec.boss_saga {
            for phase in &saga.phases {
                assert!(
                    !contains_gated_spoiler(&phase.title, gated_book),
                    "spoiler leak in boss phase title for {}",
                    rec.spec.id.0
                );
            }
        }
    }
    let report = audit_all_hsr_sets();
    assert!(report.all_clean);
    assert_eq!(report.spoiler_hits, 0);
}
