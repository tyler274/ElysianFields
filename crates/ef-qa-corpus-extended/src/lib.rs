//! Cross-subsystem end-to-end QA soak harness and fail-closed release readiness scorecard.
#![forbid(unsafe_code)]

pub mod complex_board_state_qa;
pub mod scorecard;
pub mod soak;

pub use complex_board_state_qa::{
    AnteImmunitySummary, ComplexBoardStateQaReport, ContestedSeatDecision,
    ContestedStackAutopassReport, DeepStackLifoReport, GoadAttackVerdict, GoadCheckSummary,
    MonarchGoadAnteReport, MonarchState, ProtectedAssetsPreservedSummary,
    SCENARIO_A_CREATURE_TOKENS, SCENARIO_A_MIN_TOKENS, SCENARIO_A_TREASURE_TOKENS,
    SCENARIO_B_STACK_DEPTH, SimultaneousSbaReport, TokenSwarmWipeReport,
    check_token_wipe_conservation_pure, check_token_wipe_conservation_u128_pure,
    run_complex_board_state_qa_suite, run_scenario_a_token_swarm_wipe,
    run_scenario_b_deep_12_item_lifo_stack, run_scenario_c_contested_stack_autopass,
    run_scenario_d_simultaneous_legend_saga_dfc, run_scenario_e_monarch_goad_ante_immunity,
    transfer_monarch_on_combat_damage, validate_goaded_attack_pure,
};
pub use scorecard::{
    ReleaseReadinessScorecard, VERIFIED_GAME_CRATES_COUNT, compute_release_readiness_scorecard,
};
pub use soak::{ExtendedQaSoakReport, SoakAxisKind, SoakAxisResult, run_extended_qa_soak};
