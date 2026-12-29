//! Typed `SceneScriptGraph` DAG validator (Kahn topological sort) and deterministic evaluator.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use serde::{Deserialize, Serialize};

use crate::SceneStudioError;
use crate::scene_doc::VisibilityMode;

/// Default maximum node evaluations allowed per [`evaluate_script_event`] invocation.
pub const DEFAULT_MAX_SCRIPT_STEPS: usize = 256;

/// Strong type assigned to every [`ScriptPort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortType {
    /// Control-flow execution impulse.
    Exec,
    /// Boolean value.
    Bool,
    /// Signed 64-bit integer value.
    Int,
    /// Floating-point value.
    Float,
    /// UTF-8 text value.
    Text,
    /// Scene node / entity identifier.
    EntityId,
    /// Parameterless event signal.
    Signal,
}

/// Named, typed input or output port on a [`ScriptNode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptPort {
    /// Unique port name within the node's input or output list.
    pub name: String,
    /// Strong type enforced across edges.
    pub port_type: PortType,
}

impl ScriptPort {
    /// Constructs a new typed port.
    #[must_use]
    pub fn new(name: impl Into<String>, port_type: PortType) -> Self {
        Self {
            name: name.into(),
            port_type,
        }
    }
}

/// Integer comparison operator used by [`ScriptNodeKind::CompareInt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CompareOp {
    /// Equal (`==`).
    Eq,
    /// Not equal (`!=`).
    Ne,
    /// Less than (`<`).
    Lt,
    /// Less than or equal (`<=`).
    Le,
    /// Greater than (`>`).
    Gt,
    /// Greater than or equal (`>=`).
    Ge,
}

impl CompareOp {
    /// Evaluates `lhs <op> rhs`.
    #[must_use]
    pub const fn eval(self, lhs: i64, rhs: i64) -> bool {
        match self {
            Self::Eq => lhs == rhs,
            Self::Ne => lhs != rhs,
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
            Self::Gt => lhs > rhs,
            Self::Ge => lhs >= rhs,
        }
    }
}

/// Semantic kind of a node in a [`SceneScriptGraph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptNodeKind {
    /// Fires when the scene becomes active.
    OnSceneEnter,
    /// Fires when the matching trigger volume is entered.
    OnTriggerEnter {
        /// Trigger identifier to match.
        trigger_id: String,
    },
    /// Fires when the matching boss phase begins.
    OnBossPhase {
        /// Phase index to match.
        phase: i64,
    },
    /// Fires when the matching dialogue beat is reached.
    OnDialogueBeat {
        /// Dialogue beat identifier to match.
        beat_id: String,
    },
    /// Branches execution flow on a boolean input port.
    BranchBool,
    /// Compares an integer input against `rhs` and outputs both `result` and `true`/`false` exec.
    CompareInt {
        /// Comparison operator.
        op: CompareOp,
        /// Right-hand constant operand.
        rhs: i64,
    },
    /// Emits a named stage cue.
    EmitStageCue {
        /// Stage cue identifier.
        cue_id: String,
    },
    /// Emits a named audio cue.
    PlayAudioCue {
        /// Audio cue identifier.
        cue_id: String,
    },
    /// Emits a named visual effect cue.
    SpawnVfxCue {
        /// VFX cue identifier.
        cue_id: String,
        /// Optional anchor node identifier.
        anchor_id: Option<String>,
    },
    /// Updates a named boolean flag in [`ScriptEvalState`].
    SetFlag {
        /// Flag name.
        flag: String,
        /// New flag value.
        value: bool,
    },
    /// Emits a visibility change action for a scene node.
    SetVisibility {
        /// Target scene node identifier.
        node_id: String,
        /// Target visibility mode.
        visibility: VisibilityMode,
    },
    /// Schedules a deterministic delay of `ticks` ticks.
    DelayTicks {
        /// Number of ticks to delay downstream actions.
        ticks: u32,
    },
}

/// Node inside a [`SceneScriptGraph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptNode {
    /// Unique identifier within its graph.
    pub id: String,
    /// Human-readable display label.
    pub label: String,
    /// Node behavior definition.
    pub kind: ScriptNodeKind,
    /// Declared input ports.
    pub inputs: Vec<ScriptPort>,
    /// Declared output ports.
    pub outputs: Vec<ScriptPort>,
}

impl ScriptNode {
    /// Constructs a node populated with the canonical input and output ports for `kind`.
    #[must_use]
    pub fn with_default_ports(
        id: impl Into<String>,
        label: impl Into<String>,
        kind: ScriptNodeKind,
    ) -> Self {
        let (inputs, outputs) = default_ports_for(&kind);
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            inputs,
            outputs,
        }
    }
}

/// Canonical ports for each [`ScriptNodeKind`].
#[must_use]
pub fn default_ports_for(kind: &ScriptNodeKind) -> (Vec<ScriptPort>, Vec<ScriptPort>) {
    match kind {
        ScriptNodeKind::OnSceneEnter => (vec![], vec![ScriptPort::new("exec", PortType::Exec)]),
        ScriptNodeKind::OnTriggerEnter { .. } => (
            vec![],
            vec![
                ScriptPort::new("exec", PortType::Exec),
                ScriptPort::new("trigger_id", PortType::Text),
            ],
        ),
        ScriptNodeKind::OnBossPhase { .. } => (
            vec![],
            vec![
                ScriptPort::new("exec", PortType::Exec),
                ScriptPort::new("phase", PortType::Int),
            ],
        ),
        ScriptNodeKind::OnDialogueBeat { .. } => (
            vec![],
            vec![
                ScriptPort::new("exec", PortType::Exec),
                ScriptPort::new("beat_id", PortType::Text),
            ],
        ),
        ScriptNodeKind::BranchBool => (
            vec![
                ScriptPort::new("exec", PortType::Exec),
                ScriptPort::new("condition", PortType::Bool),
            ],
            vec![
                ScriptPort::new("true", PortType::Exec),
                ScriptPort::new("false", PortType::Exec),
            ],
        ),
        ScriptNodeKind::CompareInt { .. } => (
            vec![
                ScriptPort::new("exec", PortType::Exec),
                ScriptPort::new("value", PortType::Int),
            ],
            vec![
                ScriptPort::new("true", PortType::Exec),
                ScriptPort::new("false", PortType::Exec),
                ScriptPort::new("result", PortType::Bool),
            ],
        ),
        ScriptNodeKind::EmitStageCue { .. }
        | ScriptNodeKind::PlayAudioCue { .. }
        | ScriptNodeKind::SpawnVfxCue { .. }
        | ScriptNodeKind::SetFlag { .. }
        | ScriptNodeKind::SetVisibility { .. }
        | ScriptNodeKind::DelayTicks { .. } => (
            vec![ScriptPort::new("exec", PortType::Exec)],
            vec![ScriptPort::new("exec", PortType::Exec)],
        ),
    }
}

/// Directed edge linking one output port to one input port.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ScriptEdge {
    /// Source node ID.
    pub from_node: String,
    /// Source output port name.
    pub from_port: String,
    /// Target node ID.
    pub to_node: String,
    /// Target input port name.
    pub to_port: String,
}

impl ScriptEdge {
    /// Constructs a new directed edge.
    #[must_use]
    pub fn new(
        from_node: impl Into<String>,
        from_port: impl Into<String>,
        to_node: impl Into<String>,
        to_port: impl Into<String>,
    ) -> Self {
        Self {
            from_node: from_node.into(),
            from_port: from_port.into(),
            to_node: to_node.into(),
            to_port: to_port.into(),
        }
    }
}

/// Directed acyclic scene scripting graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneScriptGraph {
    /// Stable identifier for this graph.
    pub graph_id: String,
    /// Nodes contained in this graph.
    pub nodes: Vec<ScriptNode>,
    /// Directed edges connecting node ports.
    pub edges: Vec<ScriptEdge>,
}

impl SceneScriptGraph {
    /// Constructs an empty script graph with the given identifier.
    #[must_use]
    pub fn new(graph_id: impl Into<String>) -> Self {
        Self {
            graph_id: graph_id.into(),
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }
}

/// Individual validation finding emitted by [`validate_script_graph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptValidationIssue {
    /// Stable machine-readable issue code.
    pub code: String,
    /// Optional node ID associated with the issue.
    pub node_id: Option<String>,
    /// Optional edge index associated with the issue.
    pub edge_index: Option<usize>,
    /// Human-readable description.
    pub message: String,
}

impl ScriptValidationIssue {
    fn new(
        code: &str,
        node_id: Option<&str>,
        edge_index: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.to_owned(),
            node_id: node_id.map(str::to_owned),
            edge_index,
            message: message.into(),
        }
    }
}

/// Result of validating a [`SceneScriptGraph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptValidationReport {
    /// `true` when zero structural, type, arity, or cycle issues were detected.
    pub valid: bool,
    /// Deterministic topological order of acyclic nodes.
    pub topo_order: Vec<String>,
    /// Sorted node IDs participating in or blocked by directed cycles.
    pub cycle_nodes: Vec<String>,
    /// All detected validation issues.
    pub issues: Vec<ScriptValidationIssue>,
}

impl ScriptValidationReport {
    /// Returns `true` when the graph is a valid, well-typed DAG.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.valid
    }
}

/// Validates node uniqueness, port references, port types, single-source data-input arity,
/// and acyclicity via Kahn's topological sort.
#[must_use]
pub fn validate_script_graph(graph: &SceneScriptGraph) -> ScriptValidationReport {
    let mut issues = Vec::new();
    let mut node_map: BTreeMap<&str, &ScriptNode> = BTreeMap::new();

    for node in &graph.nodes {
        if node.id.trim().is_empty() {
            issues.push(ScriptValidationIssue::new(
                "empty_node_id",
                None,
                None,
                "script node id must not be empty",
            ));
            continue;
        }
        if node_map.insert(node.id.as_str(), node).is_some() {
            issues.push(ScriptValidationIssue::new(
                "duplicate_node_id",
                Some(&node.id),
                None,
                format!("duplicate script node id '{}'", node.id),
            ));
        }

        let mut seen_inputs: BTreeSet<&str> = BTreeSet::new();
        for port in &node.inputs {
            if !seen_inputs.insert(port.name.as_str()) {
                issues.push(ScriptValidationIssue::new(
                    "duplicate_port_name",
                    Some(&node.id),
                    None,
                    format!(
                        "node '{}' declares duplicate input port '{}'",
                        node.id, port.name
                    ),
                ));
            }
        }

        let mut seen_outputs: BTreeSet<&str> = BTreeSet::new();
        for port in &node.outputs {
            if !seen_outputs.insert(port.name.as_str()) {
                issues.push(ScriptValidationIssue::new(
                    "duplicate_port_name",
                    Some(&node.id),
                    None,
                    format!(
                        "node '{}' declares duplicate output port '{}'",
                        node.id, port.name
                    ),
                ));
            }
        }
    }

    let mut data_input_sources: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut in_degree: BTreeMap<&str, usize> = BTreeMap::new();

    for &node_id in node_map.keys() {
        adjacency.entry(node_id).or_default();
        in_degree.entry(node_id).or_insert(0);
    }

    for (edge_idx, edge) in graph.edges.iter().enumerate() {
        let Some(from_node) = node_map.get(edge.from_node.as_str()) else {
            issues.push(ScriptValidationIssue::new(
                "dangling_node",
                Some(&edge.from_node),
                Some(edge_idx),
                format!(
                    "edge {edge_idx} references missing source node '{}'",
                    edge.from_node
                ),
            ));
            continue;
        };
        let Some(to_node) = node_map.get(edge.to_node.as_str()) else {
            issues.push(ScriptValidationIssue::new(
                "dangling_node",
                Some(&edge.to_node),
                Some(edge_idx),
                format!(
                    "edge {edge_idx} references missing target node '{}'",
                    edge.to_node
                ),
            ));
            continue;
        };

        let Some(from_port) = from_node.outputs.iter().find(|p| p.name == edge.from_port) else {
            issues.push(ScriptValidationIssue::new(
                "dangling_port",
                Some(&edge.from_node),
                Some(edge_idx),
                format!(
                    "edge {edge_idx} references missing output port '{}.{}'",
                    edge.from_node, edge.from_port
                ),
            ));
            continue;
        };
        let Some(to_port) = to_node.inputs.iter().find(|p| p.name == edge.to_port) else {
            issues.push(ScriptValidationIssue::new(
                "dangling_port",
                Some(&edge.to_node),
                Some(edge_idx),
                format!(
                    "edge {edge_idx} references missing input port '{}.{}'",
                    edge.to_node, edge.to_port
                ),
            ));
            continue;
        };

        if from_port.port_type != to_port.port_type {
            issues.push(ScriptValidationIssue::new(
                "port_type_mismatch",
                Some(&edge.to_node),
                Some(edge_idx),
                format!(
                    "edge {edge_idx} connects '{}.{}' ({:?}) to '{}.{}' ({:?})",
                    edge.from_node,
                    edge.from_port,
                    from_port.port_type,
                    edge.to_node,
                    edge.to_port,
                    to_port.port_type
                ),
            ));
        }

        if to_port.port_type != PortType::Exec {
            let count = data_input_sources
                .entry((edge.to_node.as_str(), edge.to_port.as_str()))
                .or_insert(0);
            *count = count.saturating_add(1);
            if *count > 1 {
                issues.push(ScriptValidationIssue::new(
                    "multiple_data_sources",
                    Some(&edge.to_node),
                    Some(edge_idx),
                    format!(
                        "data input port '{}.{}' has more than one incoming edge",
                        edge.to_node, edge.to_port
                    ),
                ));
            }
        }

        adjacency
            .entry(edge.from_node.as_str())
            .or_default()
            .push(edge.to_node.as_str());
        let deg_entry = in_degree.entry(edge.to_node.as_str()).or_insert(0);
        *deg_entry = deg_entry.saturating_add(1);
    }

    // Kahn's algorithm with deterministic lexicographical min-heap ordering.
    let mut ready: BinaryHeap<Reverse<&str>> = in_degree
        .iter()
        .filter_map(|(&node_id, &deg)| (deg == 0).then_some(Reverse(node_id)))
        .collect();
    let mut topo_order: Vec<String> = Vec::with_capacity(node_map.len());

    while let Some(Reverse(current)) = ready.pop() {
        topo_order.push(current.to_owned());
        if let Some(neighbors) = adjacency.get(current) {
            for &next in neighbors {
                if let Some(deg) = in_degree.get_mut(next) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.push(Reverse(next));
                    }
                }
            }
        }
    }

    let mut cycle_nodes: Vec<String> = in_degree
        .into_iter()
        .filter_map(|(node_id, deg)| (deg > 0).then_some(node_id.to_owned()))
        .collect();
    cycle_nodes.sort();

    if !cycle_nodes.is_empty() {
        issues.push(ScriptValidationIssue::new(
            "cycle_detected",
            cycle_nodes.first().map(String::as_str),
            None,
            format!(
                "script graph contains cycle involving: {}",
                cycle_nodes.join(", ")
            ),
        ));
    }

    let valid = issues.is_empty();
    ScriptValidationReport {
        valid,
        topo_order,
        cycle_nodes,
        issues,
    }
}

/// External event fed into [`evaluate_script_event`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptEvent {
    /// Emitted when entering a scene.
    SceneEnter,
    /// Emitted when entering a named trigger volume.
    TriggerEnter {
        /// Trigger identifier.
        trigger_id: String,
    },
    /// Emitted when a boss enters `phase`.
    BossPhase {
        /// Boss phase index.
        phase: i64,
    },
    /// Emitted when a dialogue beat starts.
    DialogueBeat {
        /// Dialogue beat identifier.
        beat_id: String,
    },
}

/// Typed runtime value carried across non-`Exec` ports during script evaluation.
#[derive(Debug, Clone, PartialEq)]
enum PortValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

/// Side-effect command emitted by deterministic script evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmittedAction {
    /// Requests a stage cue.
    StageCue {
        /// Stage cue identifier.
        cue_id: String,
    },
    /// Requests an audio cue.
    AudioCue {
        /// Audio cue identifier.
        cue_id: String,
    },
    /// Requests a VFX cue.
    VfxCue {
        /// VFX cue identifier.
        cue_id: String,
        /// Optional anchor node identifier.
        anchor_id: Option<String>,
    },
    /// Records a flag mutation.
    SetFlag {
        /// Flag name.
        flag: String,
        /// New flag value.
        value: bool,
    },
    /// Requests a node visibility update.
    SetVisibility {
        /// Target scene node identifier.
        node_id: String,
        /// Requested visibility mode.
        visibility: VisibilityMode,
    },
    /// Records a deterministic tick delay step.
    DelayScheduled {
        /// Number of ticks to delay.
        ticks: u32,
        /// Node ID that emitted the delay.
        source_node_id: String,
    },
}

/// Persistent state shared across script event evaluations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptEvalState {
    /// Named boolean flags.
    pub flags: BTreeMap<String, bool>,
    /// Named signed integer counters.
    pub counters: BTreeMap<String, i64>,
    /// Cumulative emitted actions across evaluations.
    pub emitted_actions: Vec<EmittedAction>,
    /// Maximum node evaluation steps allowed per single event.
    pub max_steps: usize,
}

impl Default for ScriptEvalState {
    fn default() -> Self {
        Self {
            flags: BTreeMap::new(),
            counters: BTreeMap::new(),
            emitted_actions: Vec::new(),
            max_steps: DEFAULT_MAX_SCRIPT_STEPS,
        }
    }
}

/// Validates `graph` and deterministically evaluates `event` in topological order,
/// returning the actions emitted during this event (and appending them to `state.emitted_actions`).
pub fn evaluate_script_event(
    graph: &SceneScriptGraph,
    event: &ScriptEvent,
    state: &mut ScriptEvalState,
) -> Result<Vec<EmittedAction>, SceneStudioError> {
    let report = validate_script_graph(graph);
    if !report.valid {
        return Err(SceneStudioError::InvalidScriptGraph {
            graph_id: graph.graph_id.clone(),
            issue_count: report.issues.len(),
            cycle_nodes: report.cycle_nodes,
        });
    }

    let node_map: BTreeMap<&str, &ScriptNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let topo_rank: BTreeMap<&str, usize> = report
        .topo_order
        .iter()
        .enumerate()
        .map(|(idx, id)| (id.as_str(), idx))
        .collect();

    let mut outgoing: BTreeMap<(&str, &str), Vec<&ScriptEdge>> = BTreeMap::new();
    let mut has_exec_input: BTreeSet<&str> = BTreeSet::new();
    for edge in &graph.edges {
        outgoing
            .entry((edge.from_node.as_str(), edge.from_port.as_str()))
            .or_default()
            .push(edge);
        if let Some(target_node) = node_map.get(edge.to_node.as_str())
            && target_node
                .inputs
                .iter()
                .any(|p| p.name == edge.to_port && p.port_type == PortType::Exec)
        {
            has_exec_input.insert(edge.to_node.as_str());
        }
    }
    for edges in outgoing.values_mut() {
        edges.sort();
    }

    let mut exec_queue: BTreeSet<(usize, &str)> = BTreeSet::new();
    let mut data_ready: BTreeSet<(usize, &str)> = BTreeSet::new();
    let mut port_values: BTreeMap<(&str, &str), PortValue> = BTreeMap::new();
    let mut triggered_nodes: BTreeSet<&str> = BTreeSet::new();

    for id in &report.topo_order {
        let Some(node) = node_map.get(id.as_str()) else {
            continue;
        };
        if event_matches_node(event, &node.kind)
            && let Some(&rank) = topo_rank.get(id.as_str())
        {
            exec_queue.insert((rank, id.as_str()));
            triggered_nodes.insert(id.as_str());
        }
    }

    let mut steps = 0usize;
    let mut emitted_this_event: Vec<EmittedAction> = Vec::new();
    let mut working_flags = state.flags.clone();

    loop {
        let next_exec = exec_queue.first().copied();
        let next_data = data_ready.first().copied();

        let (node_id, run_exec) = match (next_exec, next_data) {
            (Some(e), Some(d)) if e <= d => {
                exec_queue.remove(&e);
                data_ready.remove(&e);
                (e.1, true)
            }
            (Some(e), None) => {
                exec_queue.remove(&e);
                (e.1, true)
            }
            (_, Some(d)) => {
                data_ready.remove(&d);
                (d.1, false)
            }
            (None, None) => break,
        };

        steps = steps.saturating_add(1);
        if steps > state.max_steps {
            return Err(SceneStudioError::StepBudgetExceeded {
                max_steps: state.max_steps,
            });
        }

        let Some(node) = node_map.get(node_id) else {
            continue;
        };

        let mut active_exec_outputs: Vec<&str> = Vec::new();
        let mut produced_data: Vec<(&str, PortValue)> = Vec::new();

        match &node.kind {
            ScriptNodeKind::OnSceneEnter => {
                if run_exec && triggered_nodes.contains(node_id) {
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::OnTriggerEnter { trigger_id } => {
                if run_exec && triggered_nodes.contains(node_id) {
                    active_exec_outputs.push("exec");
                    produced_data.push(("trigger_id", PortValue::Text(trigger_id.clone())));
                }
            }
            ScriptNodeKind::OnBossPhase { phase } => {
                if run_exec && triggered_nodes.contains(node_id) {
                    active_exec_outputs.push("exec");
                    produced_data.push(("phase", PortValue::Int(*phase)));
                }
            }
            ScriptNodeKind::OnDialogueBeat { beat_id } => {
                if run_exec && triggered_nodes.contains(node_id) {
                    active_exec_outputs.push("exec");
                    produced_data.push(("beat_id", PortValue::Text(beat_id.clone())));
                }
            }
            ScriptNodeKind::CompareInt { op, rhs } => {
                let lhs = match port_values.get(&(node_id, "value")) {
                    Some(PortValue::Int(v)) => *v,
                    _ => state.counters.get(node_id).copied().unwrap_or(0),
                };
                let passed = op.eval(lhs, *rhs);
                produced_data.push(("result", PortValue::Bool(passed)));
                if run_exec {
                    active_exec_outputs.push(if passed { "true" } else { "false" });
                }
            }
            ScriptNodeKind::BranchBool => {
                if run_exec {
                    let cond = match port_values.get(&(node_id, "condition")) {
                        Some(PortValue::Bool(v)) => *v,
                        _ => false,
                    };
                    active_exec_outputs.push(if cond { "true" } else { "false" });
                }
            }
            ScriptNodeKind::EmitStageCue { cue_id } => {
                if run_exec {
                    emitted_this_event.push(EmittedAction::StageCue {
                        cue_id: cue_id.clone(),
                    });
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::PlayAudioCue { cue_id } => {
                if run_exec {
                    emitted_this_event.push(EmittedAction::AudioCue {
                        cue_id: cue_id.clone(),
                    });
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::SpawnVfxCue { cue_id, anchor_id } => {
                if run_exec {
                    emitted_this_event.push(EmittedAction::VfxCue {
                        cue_id: cue_id.clone(),
                        anchor_id: anchor_id.clone(),
                    });
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::SetFlag { flag, value } => {
                if run_exec {
                    working_flags.insert(flag.clone(), *value);
                    emitted_this_event.push(EmittedAction::SetFlag {
                        flag: flag.clone(),
                        value: *value,
                    });
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::SetVisibility {
                node_id: target_node,
                visibility,
            } => {
                if run_exec {
                    emitted_this_event.push(EmittedAction::SetVisibility {
                        node_id: target_node.clone(),
                        visibility: *visibility,
                    });
                    active_exec_outputs.push("exec");
                }
            }
            ScriptNodeKind::DelayTicks { ticks } => {
                if run_exec {
                    emitted_this_event.push(EmittedAction::DelayScheduled {
                        ticks: *ticks,
                        source_node_id: node_id.to_owned(),
                    });
                    active_exec_outputs.push("exec");
                }
            }
        }

        // Propagate produced data values to connected input ports.
        for (out_port, val) in produced_data {
            if let Some(edges) = outgoing.get(&(node_id, out_port)) {
                for edge in edges {
                    port_values.insert((edge.to_node.as_str(), edge.to_port.as_str()), val.clone());
                    if !has_exec_input.contains(edge.to_node.as_str())
                        && let Some(&rank) = topo_rank.get(edge.to_node.as_str())
                    {
                        data_ready.insert((rank, edge.to_node.as_str()));
                    }
                }
            }
        }

        // Propagate active exec impulses to connected target nodes.
        for out_port in active_exec_outputs {
            if let Some(edges) = outgoing.get(&(node_id, out_port)) {
                for edge in edges {
                    if let Some(&rank) = topo_rank.get(edge.to_node.as_str()) {
                        exec_queue.insert((rank, edge.to_node.as_str()));
                    }
                }
            }
        }
    }

    state.flags = working_flags;
    state
        .emitted_actions
        .extend(emitted_this_event.iter().cloned());
    Ok(emitted_this_event)
}

fn event_matches_node(event: &ScriptEvent, kind: &ScriptNodeKind) -> bool {
    match (event, kind) {
        (ScriptEvent::SceneEnter, ScriptNodeKind::OnSceneEnter) => true,
        (
            ScriptEvent::TriggerEnter { trigger_id: ev },
            ScriptNodeKind::OnTriggerEnter { trigger_id: nd },
        ) => ev == nd,
        (ScriptEvent::BossPhase { phase: ev }, ScriptNodeKind::OnBossPhase { phase: nd }) => {
            ev == nd
        }
        (
            ScriptEvent::DialogueBeat { beat_id: ev },
            ScriptNodeKind::OnDialogueBeat { beat_id: nd },
        ) => ev == nd,
        _ => false,
    }
}
