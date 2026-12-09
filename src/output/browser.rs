use crate::error::Result;
use crate::fs;
use crate::model::{
    DependencyKind, EntityEdge, EntityMetric, GitIntelligenceReport, GraphReport, MetricsReport,
    PolicyFinding, RefactorSuggestion, TOOL_NAME, TOOL_VERSION,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs as std_fs;
use std::path::{Path, PathBuf};

const DEFAULT_LINK_DISTANCE: f64 = 88.0;
const DEFAULT_CHARGE_FORCE: f64 = -240.0;
const DEFAULT_CLUSTER_FORCE: f64 = 0.05;
const DEFAULT_COLLISION_RADIUS: f64 = 12.0;
const DEFAULT_METRIC_RADIUS_MULTIPLIER: f64 = 1.6;

#[derive(Debug, Clone, Serialize)]
struct BrowserExport {
    metadata: BrowserMetadata,
    analysis_config: AnalysisConfig,
    relation_legend: Vec<RelationLegendEntry>,
    graphs: GraphsExport,
    policy_summary: PolicySummaryExport,
    top_policy_findings: Vec<BrowserPolicyFinding>,
    top_functions: Vec<BrowserFunctionMetric>,
    signal_flow: crate::model::SignalFlowReport,
    godot_insights: BrowserGodotInsights,
    insights: Option<BrowserInsights>,
}

#[derive(Debug, Clone, Serialize, Default)]
struct BrowserGodotInsights {
    autoloads: Vec<String>,
    input_actions: Vec<String>,
    files: BTreeMap<String, BrowserGodotFileInsights>,
    input_action_uses: usize,
    group_operations: usize,
    rpc_endpoints: usize,
    rpc_calls: usize,
    exported_properties: usize,
    node_bindings: usize,
    lifecycle_callbacks: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
struct BrowserGodotFileInsights {
    autoload_accesses: usize,
    input_action_uses: usize,
    group_operations: usize,
    rpc_endpoints: usize,
    rpc_calls: usize,
    exported_properties: usize,
    node_bindings: usize,
    lifecycle_callbacks: usize,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserInsights {
    git_available: bool,
    repo_bus_factor: usize,
    top_churn_files: Vec<crate::model::GitFileStats>,
    duplicates: Vec<crate::model::ClonePair>,
    refactor_suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserMetadata {
    tool_name: &'static str,
    tool_version: &'static str,
    export_format: &'static str,
    project_name: String,
    root: String,
}

#[derive(Debug, Clone, Serialize)]
struct AnalysisConfig {
    graph_types: Vec<&'static str>,
    default_graph_type: &'static str,
    default_link_distance: f64,
    default_charge_force: f64,
    default_cluster_force: f64,
    default_collision_radius: f64,
    metric_radius_multiplier: f64,
    heatmap_metric_key: &'static str,
}

/// Browser-only presentation metadata. Relationship keys in graph JSON remain stable.
#[derive(Debug, Clone, Serialize)]
struct RelationLegendEntry {
    kind: &'static str,
    label: &'static str,
    explanation: &'static str,
    color: &'static str,
    dash_pattern: &'static str,
    accessible_description: &'static str,
    order: usize,
}

#[derive(Debug, Clone, Serialize)]
struct GraphsExport {
    file_result_dependency_graph: EnrichedGraphExport,
    entity_result_dependency_graph: EnrichedGraphExport,
    entity_result_inheritance_graph: EnrichedGraphExport,
    entity_result_complete_graph: EnrichedGraphExport,
}

#[derive(Debug, Clone, Serialize)]
struct EnrichedGraphExport {
    graph: GraphPayload,
    statistics: GraphStatistics,
    overall_metric_results: OverallMetricResults,
    cluster_metrics_map: BTreeMap<String, ClusterMetrics>,
}

#[derive(Debug, Clone, Serialize)]
struct GraphPayload {
    directed: bool,
    multigraph: bool,
    graph: GraphPayloadMetadata,
    nodes: Vec<BrowserNode>,
    links: Vec<BrowserLink>,
}

#[derive(Debug, Clone, Serialize)]
struct GraphPayloadMetadata {
    name: &'static str,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserNode {
    id: String,
    display_name: String,
    absolute_name: String,
    group: String,
    line_count: usize,
    function_count: usize,
    signal_count: usize,
    signal_emit_count: usize,
    signal_connection_count: usize,
    unresolved_signal_reference_count: usize,
    signal_declarations: Vec<String>,
    parser_warning_count: usize,
    has_cycle: bool,
    community_id: usize,
    metric_sloc_in_file: usize,
    metric_fan_in_dependency_graph: usize,
    metric_fan_out_dependency_graph: usize,
    ws_complexity: usize,
    metric_file_result_dependency_graph_louvain_modularity_in_file: usize,
    metric_file_hotspot_score: usize,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserLink {
    source: String,
    target: String,
    kind: String,
    line: usize,
    cross_group: bool,
}

#[derive(Debug, Clone, Serialize)]
struct GraphStatistics {
    node_count: usize,
    edge_count: usize,
    /// Browser-only initial counts. `edge_count` remains the compatibility field.
    visible_file_pair_count: usize,
    visible_relation_count: usize,
    cycle_count: usize,
    parser_warning_count: usize,
    community_count: usize,
    group_count: usize,
    total_sloc: usize,
}

#[derive(Debug, Clone, Serialize)]
struct OverallMetricResults {
    metrics: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
struct ClusterMetrics {
    community_id: usize,
    label: String,
    node_count: usize,
    total_sloc: usize,
    percent_total_sloc: f64,
    avg_fan_in: f64,
    avg_fan_out: f64,
    avg_function_count: f64,
    files: Vec<String>,
}

#[derive(Debug, Clone)]
struct ClusterAccumulator {
    files: Vec<String>,
    total_sloc: usize,
    total_fan_in: usize,
    total_fan_out: usize,
    total_function_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct PolicySummaryExport {
    critical_count: usize,
    warning_count: usize,
    total_count: usize,
    cycle_count: usize,
    cross_group_dep_count: usize,
    parser_warning_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserPolicyFinding {
    severity: String,
    rule_id: String,
    message: String,
    file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserFunctionMetric {
    file: String,
    function_name: String,
    hotspot_score: usize,
    cyclomatic_estimate: usize,
    line_count: usize,
    start_line: usize,
}

pub fn render_emerge_json(
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
) -> Result<String> {
    let export = build_export(graph, metrics, policy_findings, cross_group_dep_count);
    Ok(serde_json::to_string_pretty(&export)?)
}

/// Browser output is a health report even when requested through `graph`:
/// consumers should never lose policy, duplication, or git context merely
/// because of the output format used to request it.
pub fn render_health_emerge_json(
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
    git: &GitIntelligenceReport,
) -> Result<String> {
    let export = build_export_with_insights(
        graph,
        metrics,
        policy_findings,
        cross_group_dep_count,
        Some(git),
    );
    Ok(serde_json::to_string_pretty(&export)?)
}

pub fn emit_emerge_html(
    root: &Path,
    output: Option<&Path>,
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
) -> Result<()> {
    emit_emerge_html_with_insights(
        root,
        output,
        graph,
        metrics,
        policy_findings,
        cross_group_dep_count,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn emit_health_emerge_html(
    root: &Path,
    output: Option<&Path>,
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
    git: &GitIntelligenceReport,
    compared_with: Option<&str>,
) -> Result<()> {
    emit_emerge_html_with_insights(
        root,
        output,
        graph,
        metrics,
        policy_findings,
        cross_group_dep_count,
        Some(git),
        compared_with,
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_emerge_html_with_insights(
    root: &Path,
    output: Option<&Path>,
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
    git: Option<&GitIntelligenceReport>,
    compared_with: Option<&str>,
) -> Result<()> {
    let export =
        build_export_with_insights(graph, metrics, policy_findings, cross_group_dep_count, git);
    let json = serde_json::to_string_pretty(&export)?;
    let (html_path, json_path) = resolve_html_output_paths(root, output);
    let no_git = <GitIntelligenceReport as crate::isolate::Diagnosable>::unavailable(
        "no git history asked for".to_string(),
    );
    let page = super::page::build(
        &export.metadata.project_name,
        graph,
        metrics,
        policy_findings,
        git.unwrap_or(&no_git),
        compared_with,
    );
    let html = super::page::render(&page)?;

    fs::write_output(&html_path, &html)?;
    fs::write_output(&json_path, &json)?;
    Ok(())
}

fn build_export(
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
) -> BrowserExport {
    build_export_with_insights(graph, metrics, policy_findings, cross_group_dep_count, None)
}

fn build_export_with_insights(
    graph: &GraphReport,
    metrics: &MetricsReport,
    policy_findings: &[PolicyFinding],
    cross_group_dep_count: usize,
    git: Option<&GitIntelligenceReport>,
) -> BrowserExport {
    let godot_insights = collect_godot_insights(Path::new(&graph.root), graph);
    let project_name = derive_project_name(&graph.root);
    let parser_warning_count_by_file = build_parser_warning_counts(&graph.parser_warnings);
    let cycle_membership = build_cycle_membership_map(&graph.cycles);
    let metric_by_file = metrics
        .files
        .iter()
        .map(|metric| (metric.file.as_str(), metric))
        .collect::<BTreeMap<_, _>>();
    let community_by_file = graph
        .file_communities
        .iter()
        .map(|item| (item.id.as_str(), item.community_id))
        .collect::<BTreeMap<_, _>>();
    let file_graph_metrics = graph
        .file_graph_metrics
        .as_ref()
        .expect("file graph metrics should exist");

    let group_by_file = graph
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.group.as_deref().unwrap_or("ungrouped")))
        .collect::<BTreeMap<_, _>>();

    let nodes = graph
        .files
        .iter()
        .map(|file| {
            let metric = metric_by_file
                .get(file.path.as_str())
                .copied()
                .expect("metrics should exist for every discovered file");
            let group = file
                .group
                .clone()
                .unwrap_or_else(|| "ungrouped".to_string());
            let parser_warning_count = parser_warning_count_by_file
                .get(file.path.as_str())
                .copied()
                .unwrap_or(0);

            BrowserNode {
                id: file.id.clone(),
                display_name: display_name(&file.path),
                absolute_name: file.path.clone(),
                group,
                line_count: file.line_count,
                function_count: metric.function_count,
                signal_count: metric.signal_count,
                signal_emit_count: metric.signal_emit_count,
                signal_connection_count: metric.signal_connection_count,
                unresolved_signal_reference_count: metric.unresolved_signal_reference_count,
                signal_declarations: metrics
                    .signal_flow
                    .files
                    .iter()
                    .find(|flow| flow.file == file.path)
                    .map(|flow| flow.declarations.clone())
                    .unwrap_or_default(),
                parser_warning_count,
                has_cycle: cycle_membership.contains(file.path.as_str()),
                community_id: community_by_file
                    .get(file.path.as_str())
                    .copied()
                    .unwrap_or(0),
                metric_sloc_in_file: file.line_count,
                metric_fan_in_dependency_graph: metric.incoming_dependency_count,
                metric_fan_out_dependency_graph: metric.outgoing_dependency_count,
                ws_complexity: metric.ws_complexity,
                metric_file_result_dependency_graph_louvain_modularity_in_file: metric
                    .louvain_modularity,
                metric_file_hotspot_score: metric.file_hotspot_score,
            }
        })
        .collect::<Vec<_>>();

    let node_id_set: BTreeSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let links = graph
        .edges
        .iter()
        .filter(|edge| {
            node_id_set.contains(edge.from.as_str()) && node_id_set.contains(edge.to.as_str())
        })
        .map(|edge| {
            let from_group = group_by_file
                .get(edge.from.as_str())
                .copied()
                .unwrap_or("ungrouped");
            let to_group = group_by_file
                .get(edge.to.as_str())
                .copied()
                .unwrap_or("ungrouped");
            BrowserLink {
                source: edge.from.clone(),
                target: edge.to.clone(),
                kind: dependency_kind_label(&edge.kind).to_string(),
                line: edge.line,
                cross_group: from_group != to_group,
            }
        })
        .collect::<Vec<_>>();
    let file_link_count = links.len();
    let file_pair_count = links
        .iter()
        .map(|link| (&link.source, &link.target))
        .collect::<BTreeSet<_>>()
        .len();

    let total_sloc = nodes.iter().map(|node| node.line_count).sum::<usize>();
    let file_cluster_metrics_map = build_cluster_metrics(&nodes, total_sloc);
    let entity_scan = graph
        .entity_scan
        .as_ref()
        .expect("entity scan should exist");
    let entity_metric_by_id = metrics
        .entities
        .iter()
        .map(|metric| (metric.entity.as_str(), metric))
        .collect::<BTreeMap<_, _>>();
    let signal_declarations_by_file = metrics
        .signal_flow
        .files
        .iter()
        .map(|flow| (flow.file.as_str(), flow.declarations.clone()))
        .collect::<BTreeMap<_, _>>();
    let entity_dependency_export = build_entity_graph_export(
        "entity_result_dependency_graph",
        &entity_scan.entities,
        &entity_scan.dependency_edges,
        &entity_metric_by_id,
        &signal_declarations_by_file,
        &entity_scan.communities,
        entity_scan.complete_graph_metrics.total_sloc,
    );
    let entity_inheritance_export = build_entity_graph_export(
        "entity_result_inheritance_graph",
        &entity_scan.entities,
        &entity_scan.inheritance_edges,
        &entity_metric_by_id,
        &signal_declarations_by_file,
        &entity_scan.communities,
        entity_scan.complete_graph_metrics.total_sloc,
    );
    let entity_complete_export = build_entity_graph_export(
        "entity_result_complete_graph",
        &entity_scan.entities,
        &entity_scan.complete_edges,
        &entity_metric_by_id,
        &signal_declarations_by_file,
        &entity_scan.communities,
        entity_scan.complete_graph_metrics.total_sloc,
    );

    let critical_count = policy_findings
        .iter()
        .filter(|f| f.severity == "critical")
        .count();
    let warning_count = policy_findings
        .iter()
        .filter(|f| f.severity == "warning")
        .count();
    let policy_summary = PolicySummaryExport {
        critical_count,
        warning_count,
        total_count: policy_findings.len(),
        cycle_count: graph.cycles.len(),
        cross_group_dep_count,
        parser_warning_count: graph.parser_warnings.len(),
    };
    let top_policy_findings = policy_findings
        .iter()
        .take(40)
        .map(|f| BrowserPolicyFinding {
            severity: f.severity.clone(),
            rule_id: f.rule_id.clone(),
            message: f.message.clone(),
            file: f.file.clone(),
        })
        .collect();
    let top_functions = metrics
        .functions
        .iter()
        .take(12)
        .map(|f| BrowserFunctionMetric {
            file: f.file.clone(),
            function_name: f.function_name.clone(),
            hotspot_score: f.hotspot_score,
            cyclomatic_estimate: f.cyclomatic_estimate,
            line_count: f.line_count,
            start_line: f.start_line,
        })
        .collect();
    let insights = git.map(|git| BrowserInsights {
        git_available: git.available,
        repo_bus_factor: git.repo_bus_factor,
        top_churn_files: git
            .files
            .iter()
            .filter(|f| f.is_churn_hotspot)
            .take(8)
            .cloned()
            .collect(),
        duplicates: metrics.duplication.clones.iter().take(8).cloned().collect(),
        refactor_suggestions: policy_findings
            .iter()
            .filter_map(|f| {
                f.suggested_fix
                    .as_ref()
                    .map(|fix| format_refactor_suggestion(f.file.as_deref(), fix))
            })
            .take(8)
            .collect(),
    });

    BrowserExport {
        metadata: BrowserMetadata {
            tool_name: TOOL_NAME,
            tool_version: TOOL_VERSION,
            export_format: "emerge-compatible-browser",
            project_name,
            root: graph.root.clone(),
        },
        analysis_config: AnalysisConfig {
            graph_types: vec![
                "file_result_dependency_graph",
                "entity_result_dependency_graph",
                "entity_result_inheritance_graph",
                "entity_result_complete_graph",
            ],
            default_graph_type: "file_result_dependency_graph",
            default_link_distance: DEFAULT_LINK_DISTANCE,
            default_charge_force: DEFAULT_CHARGE_FORCE,
            default_cluster_force: DEFAULT_CLUSTER_FORCE,
            default_collision_radius: DEFAULT_COLLISION_RADIUS,
            metric_radius_multiplier: DEFAULT_METRIC_RADIUS_MULTIPLIER,
            heatmap_metric_key: "metric_file_hotspot_score",
        },
        relation_legend: relation_legend(),
        graphs: GraphsExport {
            file_result_dependency_graph: EnrichedGraphExport {
                graph: GraphPayload {
                    directed: true,
                    multigraph: false,
                    graph: GraphPayloadMetadata {
                        name: "file_result_dependency_graph",
                    },
                    nodes,
                    links,
                },
                statistics: GraphStatistics {
                    node_count: graph.files.len(),
                    edge_count: file_link_count,
                    visible_file_pair_count: file_pair_count,
                    visible_relation_count: file_link_count,
                    cycle_count: graph.cycles.len(),
                    parser_warning_count: graph.parser_warnings.len(),
                    community_count: file_graph_metrics.community_count,
                    group_count: file_graph_metrics.group_count,
                    total_sloc,
                },
                overall_metric_results: OverallMetricResults {
                    metrics: BTreeMap::from([
                        (
                            "metric_file_result_dependency_graph_louvain_modularity".to_string(),
                            format!("{:.6}", file_graph_metrics.louvain_modularity),
                        ),
                        (
                            "metric_file_result_dependency_graph_community_count".to_string(),
                            file_graph_metrics.community_count.to_string(),
                        ),
                        (
                            "metric_file_result_dependency_graph_total_sloc".to_string(),
                            total_sloc.to_string(),
                        ),
                        (
                            "metric_file_result_dependency_graph_total_parser_warnings".to_string(),
                            graph.parser_warnings.len().to_string(),
                        ),
                    ]),
                },
                cluster_metrics_map: file_cluster_metrics_map,
            },
            entity_result_dependency_graph: entity_dependency_export,
            entity_result_inheritance_graph: entity_inheritance_export,
            entity_result_complete_graph: entity_complete_export,
        },
        policy_summary,
        top_policy_findings,
        top_functions,
        signal_flow: metrics.signal_flow.clone(),
        godot_insights,
        insights,
    }
}

/// A deliberately conservative inventory of engine-level constructs. These
/// remain metadata until an owner/target can be proven; inventing file edges
/// for a dynamic NodePath, group, or InputMap string would make the graph lie.
fn collect_godot_insights(root: &Path, graph: &GraphReport) -> BrowserGodotInsights {
    let mut result = BrowserGodotInsights::default();
    let project = std_fs::read_to_string(root.join("project.godot")).unwrap_or_default();
    let mut input_section = false;
    let mut autoload_section = false;
    for raw in project.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            input_section = line == "[input]";
            autoload_section = line == "[autoload]";
            continue;
        }
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim();
            let value = value.trim();
            if autoload_section
                && value.contains("res://")
                && name
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                result.autoloads.push(name.to_string());
            }
            if input_section
                && name
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                result.input_actions.push(name.to_string());
            }
        }
    }
    result.autoloads.sort();
    result.autoloads.dedup();
    result.input_actions.sort();
    result.input_actions.dedup();

    let autoloads = result.autoloads.clone();
    for file in &graph.files {
        let content = std_fs::read_to_string(root.join(&file.path)).unwrap_or_default();
        let file_result = result.files.entry(file.path.clone()).or_default();
        for line in content.lines() {
            let code = line.split('#').next().unwrap_or("");
            let autoload_accesses = autoloads
                .iter()
                .filter(|autoload| code.contains(autoload.as_str()))
                .count();
            let input_action_uses = code.matches("Input.is_action_").count()
                + code.matches("Input.get_axis(").count()
                + code.matches("Input.get_vector(").count();
            let group_operations = code.matches("add_to_group(").count()
                + code.matches("remove_from_group(").count()
                + code.matches("get_nodes_in_group(").count()
                + code.matches("call_group(").count()
                + code.matches("call_group_flags(").count();
            let rpc_calls = code.matches(".rpc(").count() + code.matches(".rpc_id(").count();
            let exported_properties = code.matches("@export").count();
            let node_bindings = code.matches("get_node(").count()
                + code.matches("get_node_or_null(").count()
                + code.matches("@onready").count()
                + code.matches('$').count();
            let rpc_endpoints = code.matches("@rpc").count();
            let mut lifecycle_callbacks = 0;
            for callback in [
                "_enter_tree(",
                "_ready(",
                "_exit_tree(",
                "_process(",
                "_physics_process(",
                "_input(",
                "_unhandled_input(",
            ] {
                lifecycle_callbacks += code.matches(callback).count();
            }
            result.input_action_uses += input_action_uses;
            result.group_operations += group_operations;
            result.rpc_calls += rpc_calls;
            result.exported_properties += exported_properties;
            result.node_bindings += node_bindings;
            result.rpc_endpoints += rpc_endpoints;
            result.lifecycle_callbacks += lifecycle_callbacks;
            file_result.autoload_accesses += autoload_accesses;
            file_result.input_action_uses += input_action_uses;
            file_result.group_operations += group_operations;
            file_result.rpc_calls += rpc_calls;
            file_result.exported_properties += exported_properties;
            file_result.node_bindings += node_bindings;
            file_result.rpc_endpoints += rpc_endpoints;
            file_result.lifecycle_callbacks += lifecycle_callbacks;
        }
    }
    result
}

fn format_refactor_suggestion(file: Option<&str>, suggestion: &RefactorSuggestion) -> String {
    let target = file.unwrap_or("project");
    match suggestion {
        RefactorSuggestion::BreakCycle { cut_edges } => {
            let edges = cut_edges
                .iter()
                .map(|(from, to)| format!("{from} → {to}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("Break cycle in {target}: remove {edges}")
        }
        RefactorSuggestion::SplitFile {
            proposed_groups, ..
        } => {
            format!(
                "Split {target} into {} cohesive groups",
                proposed_groups.len()
            )
        }
    }
}

fn build_entity_graph_export(
    graph_name: &'static str,
    entities: &[crate::model::EntityNode],
    edges: &[EntityEdge],
    entity_metric_by_id: &BTreeMap<&str, &EntityMetric>,
    signal_declarations_by_file: &BTreeMap<&str, Vec<String>>,
    communities: &[crate::model::GraphCommunity],
    total_sloc: usize,
) -> EnrichedGraphExport {
    let community_by_id = communities
        .iter()
        .map(|item| (item.id.as_str(), item.community_id))
        .collect::<BTreeMap<_, _>>();
    let nodes = entities
        .iter()
        .map(|entity| {
            let metric = entity_metric_by_id
                .get(entity.id.as_str())
                .copied()
                .expect("entity metrics should exist for every entity");
            BrowserNode {
                id: entity.id.clone(),
                display_name: entity.display_name.clone(),
                absolute_name: entity.file.clone(),
                group: Path::new(&entity.file)
                    .parent()
                    .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|| "root".to_string()),
                line_count: entity.line_count,
                function_count: entity.method_count,
                signal_count: metric.signal_count,
                signal_emit_count: metric.signal_emit_count,
                signal_connection_count: metric.signal_connection_count,
                unresolved_signal_reference_count: metric.unresolved_signal_reference_count,
                signal_declarations: signal_declarations_by_file
                    .get(entity.file.as_str())
                    .cloned()
                    .unwrap_or_default(),
                parser_warning_count: 0,
                has_cycle: false,
                community_id: community_by_id
                    .get(entity.id.as_str())
                    .copied()
                    .unwrap_or(0),
                metric_sloc_in_file: entity.line_count,
                metric_fan_in_dependency_graph: metric.incoming_dependency_count,
                metric_fan_out_dependency_graph: metric.outgoing_dependency_count,
                ws_complexity: metric.ws_complexity,
                metric_file_result_dependency_graph_louvain_modularity_in_file: metric
                    .louvain_modularity,
                metric_file_hotspot_score: metric.ws_complexity,
            }
        })
        .collect::<Vec<_>>();
    let entity_id_set: BTreeSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let links = edges
        .iter()
        .filter(|edge| {
            entity_id_set.contains(edge.from.as_str()) && entity_id_set.contains(edge.to.as_str())
        })
        .map(|edge| BrowserLink {
            source: edge.from.clone(),
            target: edge.to.clone(),
            kind: dependency_kind_label(&edge.kind).to_string(),
            line: edge.line,
            cross_group: false,
        })
        .collect::<Vec<_>>();
    let entity_link_count = links.len();
    let entity_pair_count = links
        .iter()
        .map(|link| (&link.source, &link.target))
        .collect::<BTreeSet<_>>()
        .len();
    let cluster_metrics_map = build_cluster_metrics(&nodes, total_sloc);
    let community_count = communities
        .iter()
        .map(|item| item.community_id)
        .collect::<BTreeSet<_>>()
        .len();

    EnrichedGraphExport {
        graph: GraphPayload {
            directed: true,
            multigraph: false,
            graph: GraphPayloadMetadata { name: graph_name },
            nodes,
            links,
        },
        statistics: GraphStatistics {
            node_count: entities.len(),
            edge_count: entity_link_count,
            visible_file_pair_count: entity_pair_count,
            visible_relation_count: entity_link_count,
            cycle_count: 0,
            parser_warning_count: 0,
            community_count,
            group_count: 0,
            total_sloc,
        },
        overall_metric_results: OverallMetricResults {
            metrics: BTreeMap::from([
                (
                    format!("metric_{graph_name}_community_count"),
                    community_count.to_string(),
                ),
                (
                    format!("metric_{graph_name}_total_sloc"),
                    total_sloc.to_string(),
                ),
            ]),
        },
        cluster_metrics_map,
    }
}

fn resolve_html_output_paths(root: &Path, output: Option<&Path>) -> (PathBuf, PathBuf) {
    let default_dir = root.join("reports").join("code-health").join("browser");
    match output {
        None => (
            default_dir.join("emerge.html"),
            default_dir.join("graph-emerge.json"),
        ),
        Some(path) if path.extension().is_some_and(|ext| ext == "html") => {
            (path.to_path_buf(), path.with_file_name("graph-emerge.json"))
        }
        Some(path) => (path.join("emerge.html"), path.join("graph-emerge.json")),
    }
}

fn derive_project_name(root: &str) -> String {
    let path = Path::new(root);
    if let Ok(canonical) = path.canonicalize()
        && let Some(name) = canonical.file_name()
    {
        let value = name.to_string_lossy().trim().to_string();
        if !value.is_empty() {
            return value;
        }
    }

    if let Some(name) = path.file_name() {
        let value = name.to_string_lossy().trim().to_string();
        if !value.is_empty() {
            return value;
        }
    }

    "gdhealth-project".to_string()
}

fn display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn dependency_kind_label(kind: &DependencyKind) -> &'static str {
    match kind {
        DependencyKind::Extends => "extends",
        DependencyKind::Preload => "preload",
        DependencyKind::Load => "load",
        DependencyKind::ConstPreload => "const_preload",
        DependencyKind::UnknownScriptReference => "unknown_script_reference",
        DependencyKind::ClassName => "class_name",
        DependencyKind::Autoload => "autoload",
        DependencyKind::Type => "type",
        DependencyKind::Scene => "scene_node",
        DependencyKind::Folder => "folder",
    }
}

fn relation_legend() -> Vec<RelationLegendEntry> {
    vec![
        (
            "extends",
            "Inheritance",
            "violet",
            "",
            "A script inherits from the referenced script.",
        ),
        (
            "preload",
            "Preloaded script",
            "teal",
            "",
            "A script statically preloads the referenced script.",
        ),
        (
            "const_preload",
            "Constant preloaded script",
            "green",
            "",
            "A constant statically preloads the referenced script.",
        ),
        (
            "load",
            "Runtime-loaded script",
            "amber",
            "7 4",
            "A script calls load with a statically resolved target.",
        ),
        (
            "class_name",
            "Class used by name",
            "blue",
            "1 4",
            "A script uses another's class_name: as a type, or to call it.",
        ),
        (
            "folder",
            "Loaded from a folder",
            "amber",
            "2 3",
            "A script loads computed paths from the referenced script's folder.",
        ),
        (
            "unknown_script_reference",
            "Path named",
            "blue",
            "1 6",
            "A script names the referenced script's path in a string.",
        ),
        (
            "signal_connection",
            "Event connection",
            "pink",
            "8 3 1 3",
            "A resolved event connection.",
        ),
        (
            "autoload",
            "Global service access",
            "orange",
            "12 5",
            "A resolved global service access.",
        ),
        (
            "scene_node",
            "Scene or node binding",
            "cyan",
            "1 4",
            "A resolved scene or node binding.",
        ),
        (
            "group",
            "Group broadcast or lookup",
            "red",
            "8 3 1 3",
            "A resolved group broadcast or lookup.",
        ),
        (
            "rpc",
            "Remote call",
            "indigo",
            "12 5",
            "A resolved remote call.",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(order, (kind, label, color, dash_pattern, explanation))| RelationLegendEntry {
            kind,
            label,
            explanation,
            color,
            dash_pattern,
            accessible_description: "Arrow points from the dependency user to the referenced file.",
            order,
        },
    )
    .collect()
}

fn build_parser_warning_counts(warnings: &[String]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for warning in warnings {
        if let Some((file, _)) = warning.split_once(':') {
            *counts.entry(file.to_string()).or_insert(0) += 1;
        }
    }
    counts
}

fn build_cycle_membership_map(cycles: &[Vec<String>]) -> BTreeSet<&str> {
    cycles
        .iter()
        .flat_map(|cycle| cycle.iter().map(String::as_str))
        .collect()
}

fn build_cluster_metrics(
    nodes: &[BrowserNode],
    total_sloc: usize,
) -> BTreeMap<String, ClusterMetrics> {
    let mut accumulators = BTreeMap::<usize, ClusterAccumulator>::new();

    for node in nodes {
        let entry = accumulators
            .entry(node.community_id)
            .or_insert_with(|| ClusterAccumulator {
                files: Vec::new(),
                total_sloc: 0,
                total_fan_in: 0,
                total_fan_out: 0,
                total_function_count: 0,
            });
        entry.files.push(node.absolute_name.clone());
        entry.total_sloc += node.line_count;
        entry.total_fan_in += node.metric_fan_in_dependency_graph;
        entry.total_fan_out += node.metric_fan_out_dependency_graph;
        entry.total_function_count += node.function_count;
    }

    let mut result: BTreeMap<String, ClusterMetrics> = accumulators
        .into_iter()
        .map(|(community_id, mut accumulator)| {
            accumulator.files.sort();
            let node_count = accumulator.files.len();
            let percent_total_sloc = if total_sloc == 0 {
                0.0
            } else {
                (accumulator.total_sloc as f64 / total_sloc as f64) * 100.0
            };
            (
                community_id.to_string(),
                ClusterMetrics {
                    community_id,
                    label: derive_cluster_label(&accumulator.files),
                    node_count,
                    total_sloc: accumulator.total_sloc,
                    percent_total_sloc,
                    avg_fan_in: average(accumulator.total_fan_in, node_count),
                    avg_fan_out: average(accumulator.total_fan_out, node_count),
                    avg_function_count: average(accumulator.total_function_count, node_count),
                    files: accumulator.files,
                },
            )
        })
        .collect();
    deduplicate_cluster_labels(&mut result);
    result
}

fn deduplicate_cluster_labels(map: &mut BTreeMap<String, ClusterMetrics>) {
    let mut label_counts: BTreeMap<String, usize> = BTreeMap::new();
    for metrics in map.values() {
        *label_counts.entry(metrics.label.clone()).or_insert(0) += 1;
    }
    for metrics in map.values_mut() {
        if label_counts.get(&metrics.label).copied().unwrap_or(0) > 1 {
            metrics.label = format!("{} #{}", metrics.label, metrics.community_id);
        }
    }
}

fn derive_cluster_label(files: &[String]) -> String {
    if files.is_empty() {
        return "ungrouped".to_string();
    }

    if files.len() == 1 {
        let path = Path::new(&files[0]);
        return path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| files[0].clone());
    }

    let directories = files
        .iter()
        .map(|path| {
            Path::new(path)
                .parent()
                .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default()
        })
        .collect::<Vec<_>>();

    let mut common_segments = directories
        .first()
        .map(|value| {
            value
                .split('/')
                .filter(|segment| !segment.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    for directory in directories.iter().skip(1) {
        let segments = directory
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>();
        let shared_length = common_segments
            .iter()
            .zip(segments.iter())
            .take_while(|(left, right)| left == right)
            .count();
        common_segments.truncate(shared_length);
        if common_segments.is_empty() {
            break;
        }
    }

    if !common_segments.is_empty() {
        return common_segments.join("/");
    }

    let mut counts = BTreeMap::<String, usize>::new();
    for directory in directories {
        let label = if directory.is_empty() {
            "root".to_string()
        } else {
            directory
                .split('/')
                .next()
                .map(str::to_string)
                .unwrap_or_else(|| "root".to_string())
        };
        *counts.entry(label).or_insert(0) += 1;
    }

    counts
        .into_iter()
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .map(|(label, _)| label)
        .unwrap_or_else(|| "ungrouped".to_string())
}

fn average(total: usize, count: usize) -> f64 {
    if count == 0 {
        0.0
    } else {
        total as f64 / count as f64
    }
}

#[cfg(test)]
mod tests {
    use super::{build_export, render_emerge_json};
    use crate::model::{
        DependencyEdge, DependencyKind, EntityMetric, EntityNode, EntityScanReport, FileMetric,
        GraphAggregateMetrics, GraphCommunity, GraphReport, MetricsReport, OutputMetadata,
        ProjectFile,
    };

    #[test]
    fn export_contains_cluster_metrics_and_node_metrics() {
        let graph = GraphReport {
            metadata: OutputMetadata::default(),
            root: ".".to_string(),
            file_count: 3,
            files: vec![
                ProjectFile {
                    id: "a.gd".to_string(),
                    path: "a.gd".to_string(),
                    group: Some("core".to_string()),
                    line_count: 20,
                },
                ProjectFile {
                    id: "b.gd".to_string(),
                    path: "b.gd".to_string(),
                    group: Some("core".to_string()),
                    line_count: 15,
                },
                ProjectFile {
                    id: "c.gd".to_string(),
                    path: "c.gd".to_string(),
                    group: Some("ui".to_string()),
                    line_count: 10,
                },
            ],
            edges: vec![
                DependencyEdge {
                    from: "a.gd".to_string(),
                    to: "b.gd".to_string(),
                    kind: DependencyKind::Preload,
                    line: 3,
                },
                DependencyEdge {
                    from: "b.gd".to_string(),
                    to: "a.gd".to_string(),
                    kind: DependencyKind::Load,
                    line: 8,
                },
            ],
            cycles: vec![vec!["a.gd".to_string(), "b.gd".to_string()]],
            parser_warnings: vec![
                "c.gd:2: unresolved resource path `res://missing.gd`".to_string(),
            ],
            file_communities: vec![
                GraphCommunity {
                    id: "a.gd".to_string(),
                    community_id: 0,
                },
                GraphCommunity {
                    id: "b.gd".to_string(),
                    community_id: 0,
                },
                GraphCommunity {
                    id: "c.gd".to_string(),
                    community_id: 1,
                },
            ],
            file_graph_metrics: Some(GraphAggregateMetrics {
                louvain_modularity: 0.25,
                community_count: 2,
                total_sloc: 45,
                group_count: 2,
            }),
            entity_scan: Some(EntityScanReport {
                entities: vec![
                    EntityNode {
                        id: "A".to_string(),
                        display_name: "A".to_string(),
                        file: "a.gd".to_string(),
                        class_name: Some("A".to_string()),
                        extends: None,
                        start_line: 1,
                        end_line: 20,
                        line_count: 20,
                        method_count: 2,
                    },
                    EntityNode {
                        id: "B".to_string(),
                        display_name: "B".to_string(),
                        file: "b.gd".to_string(),
                        class_name: Some("B".to_string()),
                        extends: Some("A".to_string()),
                        start_line: 1,
                        end_line: 15,
                        line_count: 15,
                        method_count: 1,
                    },
                ],
                dependency_edges: vec![crate::model::EntityEdge {
                    from: "A".to_string(),
                    to: "B".to_string(),
                    kind: DependencyKind::Preload,
                    line: 3,
                }],
                inheritance_edges: vec![crate::model::EntityEdge {
                    from: "B".to_string(),
                    to: "A".to_string(),
                    kind: DependencyKind::Extends,
                    line: 1,
                }],
                complete_edges: vec![
                    crate::model::EntityEdge {
                        from: "A".to_string(),
                        to: "B".to_string(),
                        kind: DependencyKind::Preload,
                        line: 3,
                    },
                    crate::model::EntityEdge {
                        from: "B".to_string(),
                        to: "A".to_string(),
                        kind: DependencyKind::Extends,
                        line: 1,
                    },
                ],
                communities: vec![
                    GraphCommunity {
                        id: "A".to_string(),
                        community_id: 0,
                    },
                    GraphCommunity {
                        id: "B".to_string(),
                        community_id: 0,
                    },
                ],
                complete_graph_metrics: GraphAggregateMetrics {
                    louvain_modularity: 0.0,
                    community_count: 1,
                    total_sloc: 35,
                    group_count: 0,
                },
            }),
        };
        let metrics = MetricsReport {
            metadata: OutputMetadata::default(),
            root: ".".to_string(),
            files: vec![
                FileMetric {
                    file: "a.gd".to_string(),
                    line_count: 20,
                    function_count: 2,
                    number_of_methods: 2,
                    signal_count: 0,
                    signal_emit_count: 0,
                    signal_connection_count: 0,
                    unresolved_signal_reference_count: 0,
                    public_function_count: 1,
                    outgoing_dependency_count: 1,
                    incoming_dependency_count: 1,
                    cycle_count: 1,
                    ws_complexity: 8,
                    tfidf: 0.7,
                    louvain_modularity: 0,
                    file_hotspot_score: 14,
                },
                FileMetric {
                    file: "b.gd".to_string(),
                    line_count: 15,
                    function_count: 1,
                    number_of_methods: 1,
                    signal_count: 1,
                    signal_emit_count: 0,
                    signal_connection_count: 0,
                    unresolved_signal_reference_count: 0,
                    public_function_count: 1,
                    outgoing_dependency_count: 1,
                    incoming_dependency_count: 1,
                    cycle_count: 1,
                    ws_complexity: 4,
                    tfidf: 0.6,
                    louvain_modularity: 0,
                    file_hotspot_score: 12,
                },
                FileMetric {
                    file: "c.gd".to_string(),
                    line_count: 10,
                    function_count: 1,
                    number_of_methods: 1,
                    signal_count: 0,
                    signal_emit_count: 0,
                    signal_connection_count: 0,
                    unresolved_signal_reference_count: 0,
                    public_function_count: 1,
                    outgoing_dependency_count: 0,
                    incoming_dependency_count: 0,
                    cycle_count: 0,
                    ws_complexity: 2,
                    tfidf: 0.4,
                    louvain_modularity: 1,
                    file_hotspot_score: 5,
                },
            ],
            functions: Vec::new(),
            entities: vec![
                EntityMetric {
                    entity: "A".to_string(),
                    file: "a.gd".to_string(),
                    line_count: 20,
                    method_count: 2,
                    signal_count: 0,
                    signal_emit_count: 0,
                    signal_connection_count: 0,
                    unresolved_signal_reference_count: 0,
                    ws_complexity: 8,
                    tfidf: 0.7,
                    incoming_dependency_count: 0,
                    outgoing_dependency_count: 1,
                    incoming_inheritance_count: 1,
                    outgoing_inheritance_count: 0,
                    louvain_modularity: 0,
                },
                EntityMetric {
                    entity: "B".to_string(),
                    file: "b.gd".to_string(),
                    line_count: 15,
                    method_count: 1,
                    signal_count: 1,
                    signal_emit_count: 0,
                    signal_connection_count: 0,
                    unresolved_signal_reference_count: 0,
                    ws_complexity: 4,
                    tfidf: 0.6,
                    incoming_dependency_count: 1,
                    outgoing_dependency_count: 0,
                    incoming_inheritance_count: 0,
                    outgoing_inheritance_count: 1,
                    louvain_modularity: 0,
                },
            ],
            signal_flow: crate::model::SignalFlowReport {
                available: true,
                files: Vec::new(),
                unresolved_references: Vec::new(),
            },
            duplication: crate::model::DuplicationReport {
                available: true,
                unavailable_reason: None,
                clones: Vec::new(),
            },
        };

        let export = build_export(&graph, &metrics, &[], 0);
        let json = render_emerge_json(&graph, &metrics, &[], 0).expect("render export");

        assert_eq!(
            export
                .graphs
                .file_result_dependency_graph
                .statistics
                .node_count,
            3
        );
        assert!(
            export
                .graphs
                .file_result_dependency_graph
                .cluster_metrics_map
                .contains_key("0")
        );
        assert!(json.contains("\"metric_fan_in_dependency_graph\""));
        assert!(json.contains("\"ws_complexity\": 8"));
        assert!(json.contains("\"relation_legend\""));
        assert!(json.contains("\"visible_file_pair_count\": 2"));
        assert!(json.contains("\"cluster_metrics_map\""));
        assert!(json.contains("\"policy_summary\""));
        assert!(json.contains("\"top_functions\""));
        assert!(json.contains("\"signal_flow\""));
        let no_git =
            <crate::model::GitIntelligenceReport as crate::isolate::Diagnosable>::unavailable(
                "none".to_string(),
            );
        let page =
            crate::output::page::build("fix</script>ture", &graph, &metrics, &[], &no_git, None);
        let html = crate::output::page::render(&page).expect("render page");
        assert!(html.contains(">What to fix</button>"));
        assert!(html.contains("<title>fix&lt;/script&gt;ture · code health</title>"));
        // The data cannot end the script element it sits in.
        assert!(html.contains(r"fix<\/script>ture"));
        assert!(!html.contains("/*DATA*/"));
    }
}
