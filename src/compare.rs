//! `--compare REV`: which findings are new since REV, or worse than there.
//!
//! The project is analyzed a second time as it was where the current branch
//! left REV (their merge base, so that what REV gained since does not count
//! against the branch), with the same settings. A finding is the same one
//! when it has the same rule, function and files: a function renamed or
//! moved to another file counts as new. With `--fail-on`, only new and
//! worse findings count, so a project with old debt can fail on new debt.

use crate::cli::CommandOptions;
use crate::error::{GdHealthError, Result};
use crate::git::exec::run_git_text;
use crate::model::{FindingChange, PolicyFinding};
use crate::policy::severity_rank;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a project file is to gdhealth: scripts, scenes, resources, and the
/// files that mark folders it skips.
fn is_read(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == ".gdignore"
        || name == "project.godot"
        || [".gd", ".tscn", ".tres", ".uid"]
            .iter()
            .any(|extension| name.ends_with(extension))
}

/// The files gdhealth reads, as they were at a commit, in a folder that is
/// removed when this is dropped.
struct Snapshot {
    dir: PathBuf,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn git_error(rev: &str, error: impl std::fmt::Display) -> GdHealthError {
    GdHealthError::Git {
        message: format!("cannot compare with {rev}: {error}"),
    }
}

/// The merge base of `rev` and HEAD.
fn base_commit(root: &Path, rev: &str) -> Result<String> {
    run_git_text(root, &["merge-base", rev, "HEAD"])
        .map(|text| text.trim().to_string())
        .map_err(|error| git_error(rev, error))
}

/// Writes the files under `root` gdhealth reads, as they were at `commit`.
fn snapshot(root: &Path, rev: &str, commit: &str) -> Result<Snapshot> {
    // Paths come relative to `root`, which may be a folder of the repository.
    let listing = run_git_text(root, &["ls-tree", "-r", "-z", commit, "--", "."])
        .map_err(|error| git_error(rev, error))?;
    let blobs: Vec<(String, String)> = listing
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let mut meta = meta.split(' ');
            let (mode, kind, id) = (meta.next()?, meta.next()?, meta.next()?);
            // Links and submodules are not the project's files.
            (kind == "blob" && mode != "120000" && is_read(path))
                .then(|| (id.to_string(), path.to_string()))
        })
        .collect();

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("gdhealth-compare-{}-{nanos}", std::process::id()));
    let snapshot = Snapshot { dir };
    std::fs::create_dir_all(&snapshot.dir).map_err(|source| GdHealthError::WriteFile {
        path: snapshot.dir.clone(),
        source,
    })?;

    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| git_error(rev, error))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let ids: String = blobs.iter().map(|(id, _)| format!("{id}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(ids.as_bytes()));
    let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
    for (_, path) in &blobs {
        let mut header = String::new();
        stdout
            .read_line(&mut header)
            .map_err(|error| git_error(rev, error))?;
        let size: usize = header
            .split(' ')
            .nth(2)
            .and_then(|size| size.trim().parse().ok())
            .ok_or_else(|| git_error(rev, format!("unexpected `{}`", header.trim())))?;
        let mut content = vec![0; size + 1];
        stdout
            .read_exact(&mut content)
            .map_err(|error| git_error(rev, error))?;
        content.pop();
        let target = snapshot.dir.join(path);
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&target, content).map_err(|source| GdHealthError::WriteFile {
            path: target.clone(),
            source,
        })?;
    }
    let _ = writer.join();
    let _ = child.wait();
    Ok(snapshot)
}

/// A finding's identity across revisions.
fn key(finding: &PolicyFinding) -> (String, Option<String>, Vec<String>) {
    let mut files = finding.related_files.clone();
    if files.is_empty() {
        files.extend(finding.file.clone());
    }
    files.sort();
    (finding.rule_id.clone(), finding.function.clone(), files)
}

/// Marks each of `findings` as new, worse or existing against `base`.
pub fn mark(findings: &mut [PolicyFinding], base: &[PolicyFinding]) {
    let before: HashMap<_, &PolicyFinding> = base.iter().map(|f| (key(f), f)).collect();
    for finding in findings {
        finding.change = Some(match before.get(&key(finding)) {
            None => FindingChange::New,
            Some(old)
                if finding.value > old.value
                    || severity_rank(&finding.severity) > severity_rank(&old.severity) =>
            {
                FindingChange::Worse
            }
            Some(_) => FindingChange::Existing,
        });
    }
}

/// With `--compare`, marks `findings` against the findings `analyze` makes
/// of the project at the compared revision; returns that commit.
pub fn compare(
    options: &CommandOptions,
    findings: &mut [PolicyFinding],
    analyze: impl FnOnce(&CommandOptions) -> Result<Vec<PolicyFinding>>,
) -> Result<Option<String>> {
    let Some(rev) = options.compare.as_deref() else {
        return Ok(None);
    };
    let root = options.root.as_path();
    let commit = base_commit(root, rev)?;
    let snapshot = snapshot(root, rev, &commit)?;
    let base = analyze(&options.at(snapshot.dir.clone()))?;
    mark(findings, &base);
    Ok(Some(commit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(rule: &str, function: Option<&str>, value: usize, severity: &str) -> PolicyFinding {
        PolicyFinding {
            rule_id: rule.to_string(),
            severity: severity.to_string(),
            file: Some("player.gd".to_string()),
            related_files: vec!["player.gd".to_string()],
            function: function.map(ToString::to_string),
            value: Some(value),
            ..Default::default()
        }
    }

    #[test]
    fn marks_new_worse_and_existing() {
        let base = [
            finding("function_lines_threshold", Some("move"), 50, "warning"),
            finding("cyclomatic_threshold", Some("move"), 12, "warning"),
            finding("file_lines_threshold", None, 900, "warning"),
        ];
        let mut now = [
            finding("function_lines_threshold", Some("move"), 50, "warning"),
            finding("cyclomatic_threshold", Some("move"), 16, "critical"),
            finding("file_lines_threshold", None, 800, "warning"),
            finding("function_lines_threshold", Some("jump"), 45, "warning"),
        ];
        mark(&mut now, &base);
        let changes: Vec<_> = now.iter().map(|f| f.change.unwrap()).collect();
        assert_eq!(
            changes,
            [
                FindingChange::Existing,
                FindingChange::Worse,
                // Shorter, though still over: not worse.
                FindingChange::Existing,
                FindingChange::New,
            ]
        );
    }

    #[test]
    fn a_cycle_is_the_same_whichever_file_it_starts_from() {
        let cycle = |files: &[&str]| PolicyFinding {
            rule_id: "cycle_detected".to_string(),
            severity: "info".to_string(),
            file: Some(files[0].to_string()),
            related_files: files.iter().map(ToString::to_string).collect(),
            ..Default::default()
        };
        let mut now = [cycle(&["b.gd", "a.gd"])];
        mark(&mut now, &[cycle(&["a.gd", "b.gd"])]);
        assert_eq!(now[0].change, Some(FindingChange::Existing));
    }

    #[test]
    fn reads_what_gdhealth_reads() {
        assert!(is_read("player/player.gd"));
        assert!(is_read("levels/main.tscn"));
        assert!(is_read("addons/x/.gdignore"));
        assert!(is_read("project.godot"));
        assert!(!is_read("art/player.png"));
    }
}
