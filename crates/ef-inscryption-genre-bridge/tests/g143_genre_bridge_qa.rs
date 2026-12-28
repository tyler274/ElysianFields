#![forbid(unsafe_code)]

use ef_inscryption_genre_bridge::{
    GenreNode, GenreRouter, base_transition_latency_ms, is_transition_legal, legal_targets_from,
    run_inscryption_genre_bridge_showcase, transition_matrix,
};

#[test]
fn genre_transition_matrix_isolates_dormant_node_and_stays_ascii() {
    for node in [
        GenreNode::TabletopMtgDuel,
        GenreNode::Stage3dActedPlay,
        GenreNode::RoguelikeStsMap,
        GenreNode::PvPvEBetrayalLobby,
        GenreNode::TutorialCoach,
    ] {
        assert!(!is_transition_legal(node, GenreNode::ClinicMinigame));
        assert!(!is_transition_legal(GenreNode::ClinicMinigame, node));
        assert_eq!(
            base_transition_latency_ms(node, GenreNode::ClinicMinigame),
            0
        );
        for &target in legal_targets_from(node) {
            assert!(is_transition_legal(node, target));
            assert!(!target.is_dormant());
        }
    }
    assert!(legal_targets_from(GenreNode::ClinicMinigame).is_empty());

    let matrix = transition_matrix();
    assert!(!matrix.is_empty());
    let matrix_json = serde_json::to_string(&matrix).expect("serialize matrix");
    assert!(matrix_json.is_ascii());
}

#[test]
fn genre_router_rejects_blank_player_and_showcase_is_deterministic() {
    assert!(GenreRouter::new("", 1, GenreNode::TutorialCoach).is_err());
    assert!(GenreRouter::new("   ", 1, GenreNode::TutorialCoach).is_err());
    assert!(GenreRouter::new("alice", 1, GenreNode::ClinicMinigame).is_err());

    let s1 = run_inscryption_genre_bridge_showcase().expect("showcase 1");
    let s2 = run_inscryption_genre_bridge_showcase().expect("showcase 2");
    assert_eq!(s1, s2);
    let json = serde_json::to_string(&s1).expect("serialize showcase");
    assert!(json.is_ascii());
}
