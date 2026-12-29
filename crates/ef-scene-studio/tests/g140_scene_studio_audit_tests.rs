#![forbid(unsafe_code)]

use ef_scene_studio::{
    EfSceneDoc, NodeKind, SceneNode, SceneScriptGraph, SceneStudioError, ScriptEdge,
    ScriptEvalState, ScriptEvent, ScriptNode, ScriptNodeKind, evaluate_script_event,
    inspect_scene_hierarchy,
};

#[test]
fn inspect_scene_hierarchy_handles_deep_chain_without_stack_overflow() {
    let mut doc = EfSceneDoc::new("deep-chain", "Deep Chain");
    let depth = 512usize;
    for i in 0..depth {
        let mut node = SceneNode::new(format!("n{i:04}"), format!("Node {i}"), NodeKind::VfxAnchor);
        if i > 0 {
            node.parent_id = Some(format!("n{:04}", i - 1));
        }
        doc.nodes.push(node);
    }

    let snap = inspect_scene_hierarchy(&doc, Some("n0511"));
    assert_eq!(snap.node_count, depth);
    assert_eq!(snap.hierarchy.len(), depth);
    assert_eq!(snap.hierarchy[0].depth, 0);
    assert_eq!(snap.hierarchy[depth - 1].depth, depth - 1);
    assert!(snap.validation.is_valid());
}

#[test]
fn script_step_budget_overflow_does_not_partially_commit_flags() {
    let mut graph = SceneScriptGraph::new("budget-test");
    graph.nodes.push(ScriptNode::with_default_ports(
        "start",
        "Start",
        ScriptNodeKind::OnSceneEnter,
    ));
    graph.nodes.push(ScriptNode::with_default_ports(
        "flag",
        "Flag",
        ScriptNodeKind::SetFlag {
            flag: "committed".to_owned(),
            value: true,
        },
    ));
    graph.nodes.push(ScriptNode::with_default_ports(
        "cue",
        "Cue",
        ScriptNodeKind::EmitStageCue {
            cue_id: "final".to_owned(),
        },
    ));
    graph
        .edges
        .push(ScriptEdge::new("start", "exec", "flag", "exec"));
    graph
        .edges
        .push(ScriptEdge::new("flag", "exec", "cue", "exec"));

    let mut state = ScriptEvalState {
        max_steps: 2,
        ..ScriptEvalState::default()
    };

    let err = evaluate_script_event(&graph, &ScriptEvent::SceneEnter, &mut state)
        .expect_err("step budget must fail");
    assert_eq!(err, SceneStudioError::StepBudgetExceeded { max_steps: 2 });
    assert!(!state.flags.contains_key("committed"));
    assert!(state.emitted_actions.is_empty());
}
