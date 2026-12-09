use serde::Serialize;

pub const TOOL_NAME: &str = "gdhealth";
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct OutputMetadata {
    pub tool_name: &'static str,
    pub tool_version: &'static str,
    pub schema_version: u32,
}

impl Default for OutputMetadata {
    fn default() -> Self {
        Self {
            tool_name: TOOL_NAME,
            tool_version: TOOL_VERSION,
            schema_version: SCHEMA_VERSION,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectFile {
    pub id: String,
    pub path: String,
    pub group: Option<String>,
    pub line_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DependencyKind {
    Extends,
    Preload,
    Load,
    ConstPreload,
    /// A path named in a string, used no way the source tells.
    UnknownScriptReference,
    /// Another script's `class_name`, used by name.
    ClassName,
    /// An autoload used by name.
    Autoload,
    /// Another script reached only through a type, as gdanalyzer resolved
    /// it: `spawner.make().hp` when `make()` returns an `Enemy`.
    Type,
    /// A script of a scene or resource the script uses.
    Scene,
    /// A script of a folder the script loads from.
    Folder,
}

#[derive(Debug, Clone, Serialize)]
pub struct DependencyEdge {
    pub from: String,
    pub to: String,
    pub kind: DependencyKind,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphReport {
    #[serde(flatten)]
    pub metadata: OutputMetadata,
    pub root: String,
    pub file_count: usize,
    pub files: Vec<ProjectFile>,
    pub edges: Vec<DependencyEdge>,
    pub cycles: Vec<Vec<String>>,
    pub parser_warnings: Vec<String>,
    pub file_communities: Vec<GraphCommunity>,
    pub file_graph_metrics: Option<GraphAggregateMetrics>,
    pub entity_scan: Option<EntityScanReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FunctionMetric {
    pub file: String,
    pub function_name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub line_count: usize,
    pub branch_count: usize,
    pub cyclomatic_estimate: usize,
    pub max_nesting_depth: usize,
    pub parameter_count: usize,
    pub hotspot_score: usize,
    /// Where its measures come from, for the advice on findings.
    #[serde(skip)]
    pub spots: Spots,
}

/// Where in a function its measures come from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Spots {
    /// The places with several branches: matches, `if`/`elif` chains, and
    /// conditions with several `and`/`or`.
    pub branching: Vec<Branching>,
    /// The deepest block: the line it starts on, and the blocks it is in,
    /// outermost first (`for`, `if`, `match`...).
    pub deepest: Option<(usize, Vec<&'static str>)>,
    /// The statements of the body that hold a block (`if`, `for`, `while`,
    /// `match`), with their first and last line: what could become a
    /// function of its own.
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branching {
    pub line: usize,
    /// `match`, `if` (an `if` with its `elif`s) or `condition`.
    pub kind: &'static str,
    /// Its branches, or the `and`/`or` of a condition.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileMetric {
    pub file: String,
    pub line_count: usize,
    pub function_count: usize,
    pub number_of_methods: usize,
    pub signal_count: usize,
    pub signal_emit_count: usize,
    pub signal_connection_count: usize,
    pub unresolved_signal_reference_count: usize,
    pub public_function_count: usize,
    pub outgoing_dependency_count: usize,
    pub incoming_dependency_count: usize,
    pub cycle_count: usize,
    pub ws_complexity: usize,
    pub tfidf: f64,
    pub louvain_modularity: usize,
    pub file_hotspot_score: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricsReport {
    #[serde(flatten)]
    pub metadata: OutputMetadata,
    pub root: String,
    pub files: Vec<FileMetric>,
    pub functions: Vec<FunctionMetric>,
    pub entities: Vec<EntityMetric>,
    pub signal_flow: SignalFlowReport,
    /// Experimental — token-kind clone detection, not yet a stable API
    /// surface (same posture as `entity_scan` when it was introduced).
    pub duplication: DuplicationReport,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignalFlowReport {
    pub available: bool,
    pub files: Vec<SignalFileFlow>,
    pub unresolved_references: Vec<UnresolvedSignalReference>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignalFileFlow {
    pub file: String,
    pub declarations: Vec<String>,
    pub signal_emit_count: usize,
    pub signal_connection_count: usize,
    pub unresolved_signal_reference_count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum SignalOperation {
    Emit,
    Connect,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UnresolvedSignalReference {
    pub file: String,
    pub line: usize,
    pub operation: SignalOperation,
    pub signal: Option<String>,
    pub receiver: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClonePair {
    pub file_a: String,
    pub start_line_a: usize,
    pub end_line_a: usize,
    pub file_b: String,
    pub start_line_b: usize,
    pub end_line_b: usize,
    /// How many tokens the copy has.
    pub token_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicationReport {
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub clones: Vec<ClonePair>,
}

impl crate::isolate::Diagnosable for DuplicationReport {
    fn unavailable(reason: String) -> Self {
        Self {
            available: false,
            unavailable_reason: Some(reason),
            clones: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphCommunity {
    pub id: String,
    pub community_id: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphAggregateMetrics {
    pub louvain_modularity: f64,
    pub community_count: usize,
    pub total_sloc: usize,
    pub group_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityNode {
    pub id: String,
    pub display_name: String,
    pub file: String,
    pub class_name: Option<String>,
    pub extends: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
    pub line_count: usize,
    pub method_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityEdge {
    pub from: String,
    pub to: String,
    pub kind: DependencyKind,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityScanReport {
    pub entities: Vec<EntityNode>,
    pub dependency_edges: Vec<EntityEdge>,
    pub inheritance_edges: Vec<EntityEdge>,
    pub complete_edges: Vec<EntityEdge>,
    pub communities: Vec<GraphCommunity>,
    pub complete_graph_metrics: GraphAggregateMetrics,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityMetric {
    pub entity: String,
    pub file: String,
    pub line_count: usize,
    pub method_count: usize,
    pub signal_count: usize,
    pub signal_emit_count: usize,
    pub signal_connection_count: usize,
    pub unresolved_signal_reference_count: usize,
    pub ws_complexity: usize,
    pub tfidf: f64,
    pub incoming_dependency_count: usize,
    pub outgoing_dependency_count: usize,
    pub incoming_inheritance_count: usize,
    pub outgoing_inheritance_count: usize,
    pub louvain_modularity: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PolicyFinding {
    pub rule_id: String,
    pub severity: String,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub related_files: Vec<String>,
    /// Present only when a refactoring detector has a concrete, gated
    /// suggestion for this finding (e.g. which edge to cut, how to split a
    /// file). Absent by default so existing JSON consumers see no shape
    /// change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fix: Option<RefactorSuggestion>,
    /// The function a function-level finding is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// What was measured, for a threshold finding: lines, complexity,
    /// nesting depth or parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<usize>,
    /// With `--compare REV`: whether the finding is new since REV, worse
    /// than it was there, or as it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<FindingChange>,
    /// With git history: how often the file changed lately, which orders
    /// findings (see `crate::churn`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub churn: Option<FindingChurn>,
    /// What to do about it, where it applies: plain sentences, each with the
    /// line it is about when there is one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Hint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub text: String,
}

/// How a finding compares with the same finding at the compared revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingChange {
    /// Not found at the compared revision.
    New,
    /// Found there with a lower value or severity.
    Worse,
    /// Found there, as bad or worse.
    Existing,
}

/// How often the file of a finding changed in the git window.
#[derive(Debug, Clone, Serialize)]
pub struct FindingChurn {
    /// Commits touching the file in the last 90 days.
    pub commits_90d: usize,
    /// Where the file ranks by recent change, 0 (least) to 1 (most).
    pub percentile: f64,
    /// Among the files that change most (top quarter, with a few commits
    /// lately): debt there costs the most.
    pub hotspot: bool,
    /// Not changed in the 90 days before the last commit: debt there costs
    /// little until someone works on it.
    pub cold: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind")]
pub enum RefactorSuggestion {
    BreakCycle {
        cut_edges: Vec<(String, String)>,
    },
    SplitFile {
        proposed_groups: Vec<Vec<String>>,
        modularity: f64,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PolicyReport {
    #[serde(flatten)]
    pub metadata: OutputMetadata,
    pub root: String,
    pub findings: Vec<PolicyFinding>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthSummary {
    pub file_count: usize,
    pub edge_count: usize,
    pub policy_finding_count: usize,
    pub signal_declaration_count: usize,
    pub signal_emit_count: usize,
    pub signal_connection_count: usize,
    pub unresolved_signal_reference_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    #[serde(flatten)]
    pub metadata: OutputMetadata,
    pub summary: HealthSummary,
    pub top_files: Vec<FileMetric>,
    pub top_functions: Vec<FunctionMetric>,
    pub cycles: Vec<Vec<String>>,
    pub policy_findings: Vec<PolicyFinding>,
    pub cross_group_dependencies: Vec<String>,
    pub git_available: bool,
    pub git_unavailable_reason: Option<String>,
    pub git_shallow_repository: bool,
    pub repo_bus_factor: usize,
    pub top_churn_files: Vec<GitFileStats>,
    pub top_co_changes: Vec<CoChangePair>,
    /// With `--compare`: the commit the findings were compared with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compared_with: Option<String>,
}

// ── Git intelligence (available but not yet a stable API surface, same
// posture as entity_scan when it was introduced) ─────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct GitOwnershipShare {
    pub author_email: String,
    pub share: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitFileStats {
    pub file: String,
    pub commit_count_total: usize,
    pub commit_count_90d: usize,
    pub commit_count_30d: usize,
    pub lines_added_90d: usize,
    pub lines_deleted_90d: usize,
    pub temporal_hotspot_score: f64,
    pub change_entropy: f64,
    pub prior_defect_count: usize,
    pub ownership: Vec<GitOwnershipShare>,
    pub churn_percentile: f64,
    pub is_churn_hotspot: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CoChangePair {
    pub file_a: String,
    pub file_b: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitIntelligenceReport {
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub shallow_repository: bool,
    pub anchor_commit_unix_time: Option<i64>,
    pub repo_bus_factor: usize,
    pub repo_bus_factor_contributors: Vec<String>,
    pub files: Vec<GitFileStats>,
    pub co_change_pairs: Vec<CoChangePair>,
    pub warnings: Vec<String>,
}

impl crate::isolate::Diagnosable for GitIntelligenceReport {
    fn unavailable(reason: String) -> Self {
        Self {
            available: false,
            unavailable_reason: Some(reason),
            shallow_repository: false,
            anchor_commit_unix_time: None,
            repo_bus_factor: 0,
            repo_bus_factor_contributors: Vec::new(),
            files: Vec::new(),
            co_change_pairs: Vec::new(),
            warnings: Vec::new(),
        }
    }
}
