//! The HTML report: what to fix first, then how the scripts fit together.
//!
//! The page is `page.html`, a template; this module gives it its data, as
//! one JSON object put in place of `/*DATA*/null`. Everything shown is
//! computed here, so that the page only lays it out.

use crate::model::{
    DependencyKind, FindingChange, GitIntelligenceReport, GraphReport, MetricsReport,
    PolicyFinding, RefactorSuggestion,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const TEMPLATE: &str = include_str!("page.html");

#[derive(Debug, Serialize)]
pub struct PageData {
    project: String,
    /// With `--compare`: the commit findings were compared with.
    compared_with: Option<String>,
    git: Git,
    summary: Summary,
    scripts: Vec<Script>,
    findings: Vec<Finding>,
    duplicates: Vec<Duplicate>,
    cycles: Vec<Cycle>,
}

#[derive(Debug, Serialize)]
struct Git {
    available: bool,
    reason: Option<String>,
    /// How many people wrote most of the code.
    bus_factor: usize,
}

#[derive(Debug, Serialize, Default)]
struct Summary {
    scripts: usize,
    links: usize,
    cycles: usize,
    critical: usize,
    warning: usize,
    info: usize,
    new: usize,
    worse: usize,
    duplicate_lines: usize,
}

#[derive(Debug, Serialize)]
struct Script {
    path: String,
    /// The folder it is in, which the graph groups by.
    folder: String,
    lines: usize,
    functions: Vec<Function>,
    uses: Vec<Use>,
    used_by: Vec<Use>,
    /// Commits in the last 90 days, with git history.
    commits_90d: Option<usize>,
    /// Among the most changed files of the project.
    hotspot: bool,
    in_cycle: bool,
}

#[derive(Debug, Serialize)]
struct Function {
    name: String,
    line: usize,
    lines: usize,
    complexity: usize,
    nesting: usize,
    parameters: usize,
}

#[derive(Debug, Serialize, Clone)]
struct Use {
    script: String,
    /// How: `extends`, `preload`, `load`, `class`, `autoload`, `scene`,
    /// `folder` or `path`.
    how: &'static str,
    line: usize,
}

#[derive(Debug, Serialize)]
struct Finding {
    rule: String,
    severity: String,
    /// The message without the script it is about, which the page shows.
    message: String,
    file: Option<String>,
    line: Option<usize>,
    function: Option<String>,
    /// What a threshold finding measured.
    value: Option<usize>,
    change: Option<&'static str>,
    suggestion: Option<String>,
    /// What to do, where: see `crate::advice`.
    hints: Vec<crate::model::Hint>,
    related: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Duplicate {
    a: String,
    a_lines: (usize, usize),
    b: String,
    b_lines: (usize, usize),
    tokens: usize,
}

#[derive(Debug, Serialize)]
struct Cycle {
    scripts: Vec<String>,
    severity: String,
}

pub fn build(
    project: &str,
    graph: &GraphReport,
    metrics: &MetricsReport,
    findings: &[PolicyFinding],
    git: &GitIntelligenceReport,
    compared_with: Option<&str>,
) -> PageData {
    let git_files: BTreeMap<&str, _> = git.files.iter().map(|f| (f.file.as_str(), f)).collect();
    let in_cycle: BTreeSet<&str> = graph.cycles.iter().flatten().map(String::as_str).collect();
    let lines: BTreeMap<&str, usize> = metrics
        .files
        .iter()
        .map(|file| (file.file.as_str(), file.line_count))
        .collect();

    let mut uses: BTreeMap<&str, Vec<Use>> = BTreeMap::new();
    let mut used_by: BTreeMap<&str, Vec<Use>> = BTreeMap::new();
    let mut pairs = BTreeSet::new();
    for edge in &graph.edges {
        pairs.insert((edge.from.as_str(), edge.to.as_str()));
        let how = how(&edge.kind);
        uses.entry(&edge.from).or_default().push(Use {
            script: edge.to.clone(),
            how,
            line: edge.line,
        });
        used_by.entry(&edge.to).or_default().push(Use {
            script: edge.from.clone(),
            how,
            line: edge.line,
        });
    }

    let mut functions: BTreeMap<&str, Vec<Function>> = BTreeMap::new();
    for function in &metrics.functions {
        functions.entry(&function.file).or_default().push(Function {
            name: function.function_name.clone(),
            line: function.start_line,
            lines: function.line_count,
            complexity: function.cyclomatic_estimate,
            nesting: function.max_nesting_depth,
            parameters: function.parameter_count,
        });
    }
    for list in functions.values_mut() {
        list.sort_by_key(|function| function.line);
    }

    let scripts = graph
        .files
        .iter()
        .map(|file| {
            let stats = git_files.get(file.path.as_str());
            Script {
                folder: file
                    .path
                    .rsplit_once('/')
                    .map_or(String::new(), |(folder, _)| folder.to_string()),
                lines: lines
                    .get(file.path.as_str())
                    .copied()
                    .unwrap_or(file.line_count),
                functions: functions.remove(file.path.as_str()).unwrap_or_default(),
                uses: uses.remove(file.path.as_str()).unwrap_or_default(),
                used_by: used_by.remove(file.path.as_str()).unwrap_or_default(),
                commits_90d: git
                    .available
                    .then(|| stats.map_or(0, |s| s.commit_count_90d)),
                hotspot: stats.is_some_and(|s| s.is_churn_hotspot),
                in_cycle: in_cycle.contains(file.path.as_str()),
                path: file.path.clone(),
            }
        })
        .collect();

    let findings: Vec<Finding> = findings.iter().map(finding).collect();
    let duplicates: Vec<Duplicate> = metrics
        .duplication
        .clones
        .iter()
        .map(|clone| Duplicate {
            a: clone.file_a.clone(),
            a_lines: (clone.start_line_a, clone.end_line_a),
            b: clone.file_b.clone(),
            b_lines: (clone.start_line_b, clone.end_line_b),
            tokens: clone.token_count,
        })
        .collect();
    let cycles = graph
        .cycles
        .iter()
        .map(|scripts| Cycle {
            scripts: scripts.clone(),
            severity: findings
                .iter()
                .find(|f| f.rule == "cycle_detected" && f.related == *scripts)
                .map_or("info".to_string(), |f| f.severity.clone()),
        })
        .collect::<Vec<_>>();

    let count = |severity: &str| findings.iter().filter(|f| f.severity == severity).count();
    let summary = Summary {
        scripts: graph.files.len(),
        links: pairs.len(),
        cycles: cycles.len(),
        critical: count("critical"),
        warning: count("warning"),
        info: count("info"),
        new: findings.iter().filter(|f| f.change == Some("new")).count(),
        worse: findings
            .iter()
            .filter(|f| f.change == Some("worse"))
            .count(),
        duplicate_lines: duplicates
            .iter()
            .map(|d| d.a_lines.1 + 1 - d.a_lines.0)
            .sum(),
    };

    PageData {
        project: project.to_string(),
        compared_with: compared_with.map(str::to_string),
        git: Git {
            available: git.available,
            reason: git.unavailable_reason.clone(),
            bus_factor: git.repo_bus_factor,
        },
        summary,
        scripts,
        findings,
        duplicates,
        cycles,
    }
}

pub fn render(data: &PageData) -> crate::error::Result<String> {
    // `</` would end the script element the data sits in.
    let json = serde_json::to_string(data)?.replace("</", "<\\/");
    Ok(TEMPLATE
        .replace("/*TITLE*/", &escape(&data.project))
        .replace("/*DATA*/null", &json))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn how(kind: &DependencyKind) -> &'static str {
    match kind {
        DependencyKind::Extends => "extends",
        DependencyKind::ConstPreload | DependencyKind::Preload => "preload",
        DependencyKind::Load => "load",
        DependencyKind::ClassName => "class",
        DependencyKind::Autoload => "autoload",
        DependencyKind::Type => "type",
        DependencyKind::Scene => "scene",
        DependencyKind::Folder => "folder",
        DependencyKind::UnknownScriptReference => "path",
    }
}

fn finding(finding: &PolicyFinding) -> Finding {
    Finding {
        rule: finding.rule_id.clone(),
        severity: finding.severity.clone(),
        message: message(&finding.message, finding.file.as_deref()),
        file: finding.file.clone(),
        line: finding.line,
        function: finding.function.clone(),
        value: finding.value,
        change: finding.change.as_ref().map(|change| match change {
            FindingChange::New => "new",
            FindingChange::Worse => "worse",
            FindingChange::Existing => "existing",
        }),
        suggestion: finding.suggested_fix.as_ref().map(suggestion),
        hints: finding.hints.clone(),
        related: finding.related_files.clone(),
    }
}

/// The message without the script it starts with, which the page shows:
/// `a.gd::f has 90 lines` is `f() has 90 lines`.
fn message(message: &str, file: Option<&str>) -> String {
    let Some(rest) = file.and_then(|file| message.strip_prefix(file)) else {
        return message.to_string();
    };
    match rest.strip_prefix("::") {
        Some(rest) => match rest.split_once(' ') {
            Some((function, rest)) => format!("{function}() {rest}"),
            None => rest.to_string(),
        },
        None => format!("The script{rest}"),
    }
}

fn suggestion(suggestion: &RefactorSuggestion) -> String {
    match suggestion {
        RefactorSuggestion::BreakCycle { cut_edges } => format!(
            "Removing one of these uses ends the cycle: {}.",
            cut_edges
                .iter()
                .map(|(from, to)| format!("{from} → {to}"))
                .collect::<Vec<_>>()
                .join(", or ")
        ),
        RefactorSuggestion::SplitFile {
            proposed_groups, ..
        } => format!(
            "Its functions fall in {} groups that share little: {}.",
            proposed_groups.len(),
            proposed_groups
                .iter()
                .map(|group| group.join(", "))
                .collect::<Vec<_>>()
                .join(" | ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::message;

    #[test]
    fn a_message_names_its_script_once() {
        assert_eq!(
            message("a/b.gd::_ready has 90 lines of code", Some("a/b.gd")),
            "_ready() has 90 lines of code"
        );
        assert_eq!(
            message("a/b.gd has 600 lines (warn above 500)", Some("a/b.gd")),
            "The script has 600 lines (warn above 500)"
        );
        assert_eq!(message("dependency cycle", None), "dependency cycle");
    }
}
