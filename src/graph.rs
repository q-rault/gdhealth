//! Which script uses which: the project graph of `gdsyntax::project`, with
//! the discovered scripts as its nodes. A scene or resource a script uses
//! stands for the scripts in it, so that `a.gd` preloading `level.tscn`,
//! whose root runs `b.gd`, is `a.gd → b.gd`.
//!
//! Names (`class_name`s and autoloads) come from gdanalyzer's analysis
//! where it understands the script, and from the text otherwise: the
//! analysis tells a class from a node path or a local named like it, and
//! finds the scripts a script uses only through a type.

use crate::analysis::{analyze_file_graph, build_entity_scan};
use crate::cli::CommandOptions;
use crate::config::Config;
use crate::discovery::discover_files;
use crate::error::{GdHealthError, Result};
use crate::model::{DependencyEdge, DependencyKind, GraphReport, OutputMetadata, ProjectFile};
use crate::parser::extract::{ParsedFile, parse_file};
use gdsyntax::project::{Graph, UseKind};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub fn build_graph(config: &Config, options: &CommandOptions) -> Result<GraphReport> {
    let files = discover_files(config, options)?;
    let root = options.root.as_path();
    let parsed_files = parse_project_files(root, &files)?;
    let mut parser_warnings = collect_class_warnings(&parsed_files);
    let project = Graph::build(root);
    let analyzed = gdanalyzer::project::Project::open(root);
    let scripts: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();

    let mut edges = Vec::new();
    for file in &files {
        let mut seen = BTreeSet::new();
        let exact = gdanalyzer::uses::script_uses(&analyzed, &res(&file.path));
        let mut used_files: Vec<(String, DependencyKind, usize)> = Vec::new();
        for used in project.uses(&res(&file.path)) {
            let Some(kind) = kind_of(used.kind) else {
                continue;
            };
            // The analysis says which names are scripts; an autoloaded scene
            // is still the text's.
            let by_name = matches!(kind, DependencyKind::ClassName | DependencyKind::Autoload);
            if exact.is_some() && by_name && used.to.ends_with(".gd") {
                continue;
            }
            used_files.push((used.to.clone(), kind, used.line));
        }
        for used in exact.iter().flatten() {
            let kind = match used.kind {
                gdanalyzer::uses::UseKind::ClassName => DependencyKind::ClassName,
                gdanalyzer::uses::UseKind::Autoload => DependencyKind::Autoload,
                gdanalyzer::uses::UseKind::Type => DependencyKind::Type,
            };
            used_files.push((used.path.clone(), kind, used.line.max(1) as usize));
        }
        used_files.sort_by_key(|(_, _, line)| *line);
        for (to, kind, line) in used_files {
            let used = UsedFile { to, line };
            let Some(to) = used.to.strip_prefix("res://") else {
                continue;
            };
            let targets = if scripts.contains(to) {
                vec![(to.to_string(), kind)]
            } else if to.ends_with(".gd") {
                if !root.join(to).exists() {
                    parser_warnings.push(format!(
                        "{}:{}: unresolved resource path `{}`",
                        file.path, used.line, used.to
                    ));
                }
                Vec::new()
            } else {
                // A scene or resource: the scripts in it. An autoloaded
                // scene's scripts are autoloads.
                let kind = if kind == DependencyKind::Autoload {
                    kind
                } else {
                    DependencyKind::Scene
                };
                scripts_in(&project, &used.to, &scripts)
                    .into_iter()
                    .map(|script| (script, kind.clone()))
                    .collect()
            };
            for (to, kind) in targets {
                // A script that uses itself is no dependency, and one used
                // several ways is listed once each way.
                if to != file.path && seen.insert((to.clone(), kind_rank(&kind))) {
                    edges.push(DependencyEdge {
                        from: file.path.clone(),
                        to,
                        kind,
                        line: used.line,
                    });
                }
            }
        }
    }
    parser_warnings.sort();
    parser_warnings.dedup();

    edges.sort_by(|left, right| {
        left.from
            .cmp(&right.from)
            .then_with(|| left.to.cmp(&right.to))
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| kind_rank(&left.kind).cmp(&kind_rank(&right.kind)))
    });

    let cycles = find_cycles(&files, &edges);

    let mut report = GraphReport {
        metadata: OutputMetadata::default(),
        root: options.root.to_string_lossy().into_owned(),
        file_count: files.len(),
        files,
        edges,
        cycles,
        parser_warnings,
        file_communities: Vec::new(),
        file_graph_metrics: None,
        entity_scan: None,
    };
    let file_graph_analysis = analyze_file_graph(&report);
    report.file_communities = file_graph_analysis.communities;
    report.file_graph_metrics = Some(file_graph_analysis.metrics);
    report.entity_scan = Some(build_entity_scan(root, &report, &[])?);

    Ok(report)
}

/// A file a script uses, from the text or from the analysis.
struct UsedFile {
    to: String,
    line: usize,
}

fn res(path: &str) -> String {
    format!("res://{path}")
}

fn kind_of(kind: UseKind) -> Option<DependencyKind> {
    Some(match kind {
        UseKind::Extends => DependencyKind::Extends,
        UseKind::ConstPreload => DependencyKind::ConstPreload,
        UseKind::Preload => DependencyKind::Preload,
        UseKind::Load => DependencyKind::Load,
        UseKind::Folder => DependencyKind::Folder,
        UseKind::ClassName => DependencyKind::ClassName,
        UseKind::Autoload => DependencyKind::Autoload,
        UseKind::Path => DependencyKind::UnknownScriptReference,
        // A script names no ext_resource, and a name is resolved by now.
        _ => return None,
    })
}

/// The scripts of `scripts` that the scene or resource `res_path` holds,
/// directly or through the scenes and resources it holds.
fn scripts_in(project: &Graph, res_path: &str, scripts: &BTreeSet<&str>) -> Vec<String> {
    let mut found = BTreeSet::new();
    let mut visited = BTreeSet::from([res_path.to_string()]);
    let mut frontier = vec![res_path.to_string()];
    while let Some(resource) = frontier.pop() {
        for used in project.uses(&resource) {
            let Some(to) = used.to.strip_prefix("res://") else {
                continue;
            };
            if scripts.contains(to) {
                found.insert(to.to_string());
            } else if is_container(to) && visited.insert(used.to.clone()) {
                frontier.push(used.to.clone());
            }
        }
    }
    found.into_iter().collect()
}

fn is_container(path: &str) -> bool {
    path.ends_with(".tscn") || path.ends_with(".tres")
}

/// Kinds that load the used script with the script itself, so that a cycle
/// of them can fail to load: `extends` and `preload`.
pub(crate) fn loads_with_script(kind: &DependencyKind) -> bool {
    matches!(
        kind,
        DependencyKind::Extends | DependencyKind::ConstPreload | DependencyKind::Preload
    )
}

fn parse_project_files(root: &Path, files: &[ProjectFile]) -> Result<BTreeMap<String, ParsedFile>> {
    let mut parsed = BTreeMap::new();

    for file in files {
        let absolute_path = root.join(&file.path);
        let content =
            fs::read_to_string(&absolute_path).map_err(|source| GdHealthError::ReadFile {
                path: absolute_path.clone(),
                source,
            })?;
        let parsed_file = if file.path.ends_with(".gd") {
            parse_file(&file.path, &content)
        } else {
            ParsedFile::default()
        };
        parsed.insert(file.path.clone(), parsed_file);
    }

    Ok(parsed)
}

fn collect_class_warnings(parsed_files: &BTreeMap<String, ParsedFile>) -> Vec<String> {
    let mut index = BTreeMap::<&str, Vec<(&str, usize)>>::new();
    for (path, parsed) in parsed_files {
        if let Some(class_name) = &parsed.class_name {
            index
                .entry(class_name.name.as_str())
                .or_default()
                .push((path.as_str(), class_name.line));
        }
    }

    let mut warnings = Vec::new();
    for (class_name, declarations) in &index {
        if declarations.len() > 1 {
            let locations = declarations
                .iter()
                .map(|(path, line)| format!("{path}:{line}"))
                .collect::<Vec<_>>()
                .join(", ");
            warnings.push(format!(
                "duplicate class_name `{class_name}` declared at {locations}"
            ));
        }
    }

    for (path, parsed) in parsed_files {
        for warning in &parsed.warnings {
            warnings.push(format!(
                "{}:{}: {}",
                if warning.file.is_empty() {
                    path
                } else {
                    &warning.file
                },
                warning.line,
                warning.message
            ));
        }
    }

    warnings
}

fn kind_rank(kind: &DependencyKind) -> usize {
    match kind {
        DependencyKind::Extends => 0,
        DependencyKind::ConstPreload => 1,
        DependencyKind::Preload => 2,
        DependencyKind::Load => 3,
        DependencyKind::Scene => 4,
        DependencyKind::Folder => 5,
        DependencyKind::ClassName => 6,
        DependencyKind::Autoload => 7,
        DependencyKind::Type => 8,
        DependencyKind::UnknownScriptReference => 9,
    }
}

pub(crate) fn find_cycles(files: &[ProjectFile], edges: &[DependencyEdge]) -> Vec<Vec<String>> {
    let known_files = files
        .iter()
        .map(|file| file.path.clone())
        .collect::<BTreeSet<_>>();
    let mut adjacency = BTreeMap::<String, Vec<String>>::new();

    for file in files {
        adjacency.entry(file.path.clone()).or_default();
    }

    for edge in edges {
        if known_files.contains(&edge.to) {
            adjacency
                .entry(edge.from.clone())
                .or_default()
                .push(edge.to.clone());
        }
    }

    for neighbors in adjacency.values_mut() {
        neighbors.sort();
        neighbors.dedup();
    }

    let mut tarjan = Tarjan::new(adjacency);
    tarjan.run()
}

struct Tarjan {
    adjacency: BTreeMap<String, Vec<String>>,
    next_index: usize,
    indices: BTreeMap<String, usize>,
    lowlinks: BTreeMap<String, usize>,
    stack: Vec<String>,
    on_stack: BTreeSet<String>,
    components: Vec<Vec<String>>,
}

impl Tarjan {
    fn new(adjacency: BTreeMap<String, Vec<String>>) -> Self {
        Self {
            adjacency,
            next_index: 0,
            indices: BTreeMap::new(),
            lowlinks: BTreeMap::new(),
            stack: Vec::new(),
            on_stack: BTreeSet::new(),
            components: Vec::new(),
        }
    }

    fn run(&mut self) -> Vec<Vec<String>> {
        let nodes = self.adjacency.keys().cloned().collect::<Vec<_>>();
        for node in nodes {
            if !self.indices.contains_key(&node) {
                self.visit(node);
            }
        }

        self.components
            .sort_by(|left, right| left[0].cmp(&right[0]));
        self.components.clone()
    }

    fn visit(&mut self, node: String) {
        let index = self.next_index;
        self.next_index += 1;
        self.indices.insert(node.clone(), index);
        self.lowlinks.insert(node.clone(), index);
        self.stack.push(node.clone());
        self.on_stack.insert(node.clone());

        let neighbors = self.adjacency.get(&node).cloned().unwrap_or_default();
        for neighbor in neighbors {
            if !self.indices.contains_key(&neighbor) {
                self.visit(neighbor.clone());
                let neighbor_lowlink = self.lowlinks[&neighbor];
                let current_lowlink = self.lowlinks[&node];
                self.lowlinks
                    .insert(node.clone(), current_lowlink.min(neighbor_lowlink));
            } else if self.on_stack.contains(&neighbor) {
                let neighbor_index = self.indices[&neighbor];
                let current_lowlink = self.lowlinks[&node];
                self.lowlinks
                    .insert(node.clone(), current_lowlink.min(neighbor_index));
            }
        }

        if self.lowlinks[&node] == self.indices[&node] {
            let mut component = Vec::new();
            while let Some(member) = self.stack.pop() {
                self.on_stack.remove(&member);
                component.push(member.clone());
                if member == node {
                    break;
                }
            }

            component.sort();
            // A script that uses itself is no loop between scripts.
            if component.len() > 1 {
                self.components.push(component);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build_graph, find_cycles};
    use crate::cli::CommandOptions;
    use crate::config::Config;
    use crate::model::{DependencyEdge, DependencyKind, ProjectFile};

    #[test]
    fn detects_multi_file_cycles() {
        let files = ["a.gd", "b.gd"]
            .map(|path| ProjectFile {
                id: path.to_string(),
                path: path.to_string(),
                group: None,
                line_count: 1,
            })
            .to_vec();
        let edge = |from: &str, to: &str| DependencyEdge {
            from: from.to_string(),
            to: to.to_string(),
            kind: DependencyKind::Extends,
            line: 1,
        };
        let edges = vec![
            edge("a.gd", "b.gd"),
            edge("b.gd", "a.gd"),
            edge("a.gd", "a.gd"),
        ];

        let cycles = find_cycles(&files, &edges);
        assert_eq!(cycles, vec![vec!["a.gd".to_string(), "b.gd".to_string()]]);
    }

    #[test]
    fn reads_names_autoloads_and_the_scripts_of_scenes() {
        let root = std::env::temp_dir().join(format!("gdhealth-graph-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in [
            ("project.godot", "[autoload]\n\nClock=\"*res://clock.gd\"\n"),
            ("clock.gd", "extends Node\n"),
            ("actor.gd", "class_name Actor\nextends Node\n"),
            (
                "player.gd",
                "class_name Player\nextends Actor\nvar me: Player\nfunc f():\n    Clock.tick()\n    return preload(\"res://hud.tscn\")\n",
            ),
            ("hud.gd", "extends Control\nvar p: Player\n"),
            (
                "hud.tscn",
                "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://hud.gd\" id=\"1\"]\n",
            ),
        ] {
            std::fs::write(root.join(path), text)
                .or_else(|_| {
                    std::fs::create_dir_all(&root)?;
                    std::fs::write(root.join(path), text)
                })
                .expect("write fixture");
        }
        let options = CommandOptions {
            root: root.clone(),
            format: crate::cli::OutputFormat::Json,
            output: None,
            include_tests: false,
            fail_on: None,
            no_git: true,
            compare: None,
        };
        let graph = build_graph(&Config::default(), &options).expect("graph");
        let edges: Vec<(&str, &str, String, usize)> = graph
            .edges
            .iter()
            .map(|edge| {
                (
                    edge.from.as_str(),
                    edge.to.as_str(),
                    format!("{:?}", edge.kind),
                    edge.line,
                )
            })
            .collect();
        assert_eq!(
            edges,
            [
                ("hud.gd", "player.gd", "ClassName".to_string(), 2),
                ("player.gd", "actor.gd", "Extends".to_string(), 2),
                ("player.gd", "clock.gd", "Autoload".to_string(), 5),
                ("player.gd", "hud.gd", "Scene".to_string(), 6),
            ]
        );
        // hud.gd → player.gd → hud.gd, through a type and a scene.
        assert_eq!(
            graph.cycles,
            vec![vec!["hud.gd".to_string(), "player.gd".to_string()]]
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
