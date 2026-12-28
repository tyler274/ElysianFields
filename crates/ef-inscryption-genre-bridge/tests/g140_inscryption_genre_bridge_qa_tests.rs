//! Integration QA tests for `ef-inscryption-genre-bridge`.
//!
//! Covers cross-genre handoff mode matrix and saturation bounds, Rule-0 privacy
//! preservation and digest field sensitivity, transition matrix consistency,
//! and serde/display contracts.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_inscryption_genre_bridge::{
    CrossGenreCarryoverState, DEFAULT_BRIDGE_SEED, GenreNode, HandoffInvariantReceipt, HandoffMode,
    HandoffPrivacySetting, HandoffRequest, RunContext, apply_cross_genre_handoff,
    base_transition_latency_ms, handoff_state_fnv1a, is_transition_legal, legal_targets_from,
    transition_matrix,
};

#[test]
fn handoff_mode_matrix_and_saturation_bounds_hold() {
    for &from in &HandoffMode::ALL {
        for &to in &HandoffMode::ALL {
            for extraction_failed in [false, true] {
                let mut state = CrossGenreCarryoverState::new(from, 3, 0b1010, 100);
                state.pending_raid_shards = 40;
                let next = apply_cross_genre_handoff(
                    state,
                    HandoffRequest {
                        target_mode: to,
                        newly_learned_design_mask: 0b0101,
                        raid_loot_delta: 25,
                        extraction_failed,
                        explicit_admin_privacy_change: None,
                    },
                );

                assert_eq!(next.active_mode, to);
                assert_eq!(next.starter_decks_intact, 3);
                assert_eq!(next.learned_design_mask, 0b1111);
                assert_eq!(next.learned_design_count(), 4);
                assert_eq!(next.transition_count, 1);

                match (from, to) {
                    (HandoffMode::RoguelikeExtraction, HandoffMode::RoguelikeExtraction) => {
                        if extraction_failed {
                            assert_eq!(next.banked_gem_shards, 100);
                            assert_eq!(next.pending_raid_shards, 0);
                        } else {
                            assert_eq!(next.banked_gem_shards, 100);
                            assert_eq!(next.pending_raid_shards, 65);
                        }
                    }
                    (HandoffMode::RoguelikeExtraction, _) => {
                        if extraction_failed {
                            assert_eq!(next.banked_gem_shards, 100);
                            assert_eq!(next.pending_raid_shards, 0);
                        } else {
                            assert_eq!(next.banked_gem_shards, 165);
                            assert_eq!(next.pending_raid_shards, 0);
                        }
                    }
                    (_, HandoffMode::RoguelikeExtraction) => {
                        assert_eq!(next.banked_gem_shards, 100);
                        assert_eq!(next.pending_raid_shards, 65);
                    }
                    _ => {
                        assert_eq!(next.banked_gem_shards, 100);
                        assert_eq!(next.pending_raid_shards, 40);
                    }
                }
            }
        }
    }

    // Saturation bounds on u32 shards and u64 transition counter.
    let mut saturated = CrossGenreCarryoverState::new(
        HandoffMode::RoguelikeExtraction,
        u32::MAX,
        u64::MAX,
        u32::MAX,
    );
    saturated.pending_raid_shards = u32::MAX;
    saturated.transition_count = u64::MAX;
    let next = apply_cross_genre_handoff(
        saturated,
        HandoffRequest {
            target_mode: HandoffMode::LapidaryWorkshop,
            newly_learned_design_mask: 0,
            raid_loot_delta: 500,
            extraction_failed: false,
            explicit_admin_privacy_change: None,
        },
    );
    assert_eq!(next.starter_decks_intact, u32::MAX);
    assert_eq!(next.learned_design_mask, u64::MAX);
    assert_eq!(next.learned_design_count(), 64);
    assert_eq!(next.banked_gem_shards, u32::MAX);
    assert_eq!(next.pending_raid_shards, 0);
    assert_eq!(next.transition_count, u64::MAX);
}

#[test]
fn handoff_privacy_preservation_and_digest_sensitivity_hold() {
    let settings = [
        (
            HandoffPrivacySetting::HostValidationOnly,
            "\"host_validation_only\"",
            false,
        ),
        (
            HandoffPrivacySetting::RevealCommandersOnly,
            "\"reveal_commanders_only\"",
            false,
        ),
        (
            HandoffPrivacySetting::FullOpenDecklists,
            "\"full_open_decklists\"",
            true,
        ),
    ];

    for (setting, expected_json, expected_visible) in settings {
        assert_eq!(setting.decklists_visible(), expected_visible);
        let encoded = serde_json::to_string(&setting).expect("serialize privacy");
        assert_eq!(encoded, expected_json);
        let decoded: HandoffPrivacySetting =
            serde_json::from_str(&encoded).expect("deserialize privacy");
        assert_eq!(decoded, setting);

        let mut state = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 1, 1, 10);
        state.privacy = setting;
        let receipt = state.transition(HandoffRequest {
            target_mode: HandoffMode::RoguelikeExtraction,
            explicit_admin_privacy_change: None,
            ..HandoffRequest::default()
        });
        assert_eq!(receipt.privacy, setting);
        assert_eq!(
            receipt.digest_hex,
            format!("{:016x}", handoff_state_fnv1a(state))
        );
    }

    // Verify FNV-1a digest changes when any single field mutates.
    let base = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 2, 0b101, 100);
    let base_digest = handoff_state_fnv1a(base);

    let variants = [
        CrossGenreCarryoverState {
            active_mode: HandoffMode::LapidaryWorkshop,
            ..base
        },
        CrossGenreCarryoverState {
            privacy: HandoffPrivacySetting::FullOpenDecklists,
            ..base
        },
        CrossGenreCarryoverState {
            starter_decks_intact: 3,
            ..base
        },
        CrossGenreCarryoverState {
            learned_design_mask: 0b111,
            ..base
        },
        CrossGenreCarryoverState {
            banked_gem_shards: 101,
            ..base
        },
        CrossGenreCarryoverState {
            pending_raid_shards: 1,
            ..base
        },
        CrossGenreCarryoverState {
            transition_count: 1,
            ..base
        },
    ];

    for variant in variants {
        assert_ne!(handoff_state_fnv1a(variant), base_digest);
    }
}

#[test]
fn transition_matrix_matches_legal_targets_and_dormant_blocks() {
    let matrix = transition_matrix();
    assert_eq!(matrix.len(), GenreNode::ALL.len() * GenreNode::ALL.len());

    let mut dormant_count = 0_usize;
    let mut allowed_count = 0_usize;
    for rule in &matrix {
        assert_eq!(rule.allowed, is_transition_legal(rule.from, rule.to));
        assert_eq!(
            rule.base_latency_ms,
            base_transition_latency_ms(rule.from, rule.to)
        );
        assert_eq!(
            rule.dormant_blocked,
            rule.from.is_dormant() || rule.to.is_dormant()
        );
        if rule.dormant_blocked {
            dormant_count += 1;
            assert!(!rule.allowed);
            assert_eq!(rule.base_latency_ms, 0);
        }
        if rule.allowed {
            allowed_count += 1;
            assert!(rule.base_latency_ms > 0);
            assert!(legal_targets_from(rule.from).contains(&rule.to));
        } else {
            assert_eq!(rule.base_latency_ms, 0);
            assert!(!legal_targets_from(rule.from).contains(&rule.to));
        }
    }

    assert_eq!(dormant_count, 11);
    assert_eq!(allowed_count, 16);

    for node in GenreNode::ALL {
        assert_eq!(node.to_string(), node.slug());
        assert!(node.slug().is_ascii());
    }
}

#[test]
fn handoff_and_run_context_serde_and_digest_contracts_hold() {
    let mut labels = BTreeSet::new();
    for &mode in &HandoffMode::ALL {
        assert!(!mode.label().is_empty() && mode.label().is_ascii());
        assert!(labels.insert(mode.label()));
        let json = serde_json::to_string(&mode).expect("serialize mode");
        let back: HandoffMode = serde_json::from_str(&json).expect("deserialize mode");
        assert_eq!(back, mode);
    }

    let mut state = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 2, 0b11, 50);
    let receipt = state.transition(HandoffRequest {
        target_mode: HandoffMode::HsrStoryEncounter,
        newly_learned_design_mask: 0b100,
        ..HandoffRequest::default()
    });
    let state_json = serde_json::to_string(&state).expect("serialize state");
    let state_back: CrossGenreCarryoverState =
        serde_json::from_str(&state_json).expect("deserialize state");
    assert_eq!(state_back, state);

    let receipt_json = serde_json::to_string(&receipt).expect("serialize receipt");
    let receipt_back: HandoffInvariantReceipt =
        serde_json::from_str(&receipt_json).expect("deserialize receipt");
    assert_eq!(receipt_back, receipt);

    let mut ctx = RunContext::new("stelle-qa", DEFAULT_BRIDGE_SEED).expect("context");
    let d0 = ctx.digest();
    let _ = ctx.cleared_volumes.insert(0);
    let d1 = ctx.digest();
    let _ = ctx.completed_lessons.insert("mana-and-casting".to_owned());
    let d2 = ctx.digest();
    let _ = ctx.curio_tags.insert("curio-test".to_owned());
    let d3 = ctx.digest();

    assert_ne!(d0, d1);
    assert_ne!(d1, d2);
    assert_ne!(d2, d3);
}
