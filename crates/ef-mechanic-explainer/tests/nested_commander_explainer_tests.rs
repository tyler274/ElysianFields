//! Integration tests for the nested Commander & Lapidary keyword explainer DAG.

use ef_mechanic_explainer::{
    ExplainDepth, ExplainerNodeId, MAX_NESTED_EXPLAINER_DEPTH, NUM_COMMANDER_EXPLAINER_NODES,
    expand_explainer_tree, is_dag_strictly_acyclic, lookup_rule_card, lookup_rule_card_by_index,
    lookup_rule_card_by_key,
};

#[test]
fn dag_is_strictly_acyclic_and_all_nodes_are_ascii_and_indexed() {
    assert!(is_dag_strictly_acyclic());
    assert_eq!(ExplainerNodeId::ALL.len(), NUM_COMMANDER_EXPLAINER_NODES);

    for (expected_idx, id) in ExplainerNodeId::ALL.into_iter().enumerate() {
        assert_eq!(id.index(), expected_idx);
        let node = lookup_rule_card(id);
        assert_eq!(node.id, id);
        assert_eq!(lookup_rule_card_by_index(expected_idx), Some(node));
        assert_eq!(lookup_rule_card_by_key(id.key()), Some(node));
        assert!(node.title.is_ascii());
        assert!(node.cr_citation.is_ascii());
        assert!(node.beginner.is_ascii());
        assert!(node.standard.is_ascii());
        assert!(node.comprehensive_rules.is_ascii());
        for mref in node.mana_refs {
            assert!(mref.token.is_ascii());
            assert!(mref.css_class.is_ascii());
            assert!(mref.ascii_fallback.is_ascii());
        }
        for &child in id.children() {
            assert!(
                child.index() > id.index(),
                "edge {:?} -> {:?} violates topological ordering",
                id,
                child
            );
        }
    }

    assert!(lookup_rule_card_by_index(NUM_COMMANDER_EXPLAINER_NODES).is_none());
    assert!(lookup_rule_card_by_key("unknown_node").is_none());
}

#[test]
fn expansion_clamps_depth_to_three_and_preserves_determinism() {
    let tree = expand_explainer_tree(
        ExplainerNodeId::Background,
        ExplainDepth::Standard,
        255, // intentionally excessive depth
    );
    assert_eq!(tree.max_depth_applied, MAX_NESTED_EXPLAINER_DEPTH);
    assert!(
        tree.entries
            .iter()
            .all(|e| e.depth <= MAX_NESTED_EXPLAINER_DEPTH)
    );
    // Background -> PartnerPair -> ColorIdentity -> ManaSymbols (depth 3)
    assert!(
        tree.entries
            .iter()
            .any(|e| e.id == ExplainerNodeId::ManaSymbols && e.depth == 3)
    );
    // Background -> ColorIdentity -> ManaSymbols -> HybridMana (depth 3) is included,
    // while LifePayment (shortest path depth 4: Background -> ColorIdentity -> ManaSymbols -> PhyrexianMana -> LifePayment)
    // must be truncated by MAX_NESTED_EXPLAINER_DEPTH.
    assert!(
        tree.entries
            .iter()
            .any(|e| e.id == ExplainerNodeId::HybridMana && e.depth == 3)
    );
    assert!(
        tree.entries
            .iter()
            .all(|e| e.id != ExplainerNodeId::LifePayment)
    );

    let tree_repeat =
        expand_explainer_tree(ExplainerNodeId::Background, ExplainDepth::Standard, 255);
    assert_eq!(tree, tree_repeat);
    assert_eq!(tree.digest_fnv1a64, tree_repeat.digest_fnv1a64);
}

#[test]
fn covers_commander_lapidary_ante_and_rule0_subtrees() {
    let lapidary = expand_explainer_tree(
        ExplainerNodeId::LapidaryGemSockets,
        ExplainDepth::ComprehensiveRules,
        2,
    );
    let ids: Vec<ExplainerNodeId> = lapidary.entries.iter().map(|e| e.id).collect();
    assert!(ids.contains(&ExplainerNodeId::GemCutQuality));
    assert!(ids.contains(&ExplainerNodeId::IntaglioCarving));
    assert!(ids.contains(&ExplainerNodeId::PermanentLearnedDesigns));
    assert!(ids.contains(&ExplainerNodeId::ReverseIntaglio));
    assert!(ids.contains(&ExplainerNodeId::EssexCrystal));

    let ante = expand_explainer_tree(ExplainerNodeId::AnteEscrow, ExplainDepth::Beginner, 2);
    let ante_ids: Vec<ExplainerNodeId> = ante.entries.iter().map(|e| e.id).collect();
    assert!(ante_ids.contains(&ExplainerNodeId::StarterProtection));
    assert!(ante_ids.contains(&ExplainerNodeId::RaidSatchel));

    let rule0 = expand_explainer_tree(
        ExplainerNodeId::Rule0HouseOverrides,
        ExplainDepth::Standard,
        2,
    );
    let rule0_ids: Vec<ExplainerNodeId> = rule0.entries.iter().map(|e| e.id).collect();
    assert!(rule0_ids.contains(&ExplainerNodeId::DecklistPrivacy));
    assert!(rule0_ids.contains(&ExplainerNodeId::CustomBanlist));

    let tax = expand_explainer_tree(ExplainerNodeId::CommanderTax, ExplainDepth::Standard, 1);
    assert!(tax.entries[0].mana_tokens.contains(&"{2}".to_string()));
}
