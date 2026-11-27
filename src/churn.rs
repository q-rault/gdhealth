//! Orders findings by where the work happens.
//!
//! A long function in a file nobody has touched for months costs little
//! until someone works on it; the same function in a file that changes every
//! week slows down each of those changes. Severity stays what the thresholds
//! say, so a finding does not turn critical or pass with time: churn only
//! orders findings of the same severity, the busiest files first, and marks
//! each with how its file changed (see [`FindingChurn`]).

use crate::model::{FindingChange, FindingChurn, GitIntelligenceReport, PolicyFinding};
use crate::policy::severity_rank;
use std::collections::HashMap;

/// Adds each finding's churn from `git`, then orders `findings`: by
/// severity, new and worse before what was already there, then hotspots
/// first and cold files last.
pub fn prioritize(findings: &mut [PolicyFinding], git: &GitIntelligenceReport) {
    if git.available {
        let stats: HashMap<&str, _> = git.files.iter().map(|f| (f.file.as_str(), f)).collect();
        for finding in findings.iter_mut() {
            let Some(file) = finding.file.as_deref().and_then(|file| stats.get(file)) else {
                continue;
            };
            finding.churn = Some(FindingChurn {
                commits_90d: file.commit_count_90d,
                percentile: file.churn_percentile,
                hotspot: file.is_churn_hotspot,
                cold: file.commit_count_90d == 0,
            });
        }
    }
    // Stable: findings that compare equal keep their order.
    findings.sort_by(|left, right| {
        severity_rank(&right.severity)
            .cmp(&severity_rank(&left.severity))
            .then_with(|| is_old(left).cmp(&is_old(right)))
            .then_with(|| heat(right).total_cmp(&heat(left)))
    });
}

fn is_old(finding: &PolicyFinding) -> bool {
    finding.change == Some(FindingChange::Existing)
}

/// Unknown churn ranks with the middle, so that files git does not know
/// (new, untracked) sit between hot and cold ones.
fn heat(finding: &PolicyFinding) -> f64 {
    finding
        .churn
        .as_ref()
        .map_or(0.5, |churn| if churn.cold { 0.0 } else { churn.percentile })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GitFileStats;

    fn stats(file: &str, commits: usize, percentile: f64) -> GitFileStats {
        GitFileStats {
            file: file.to_string(),
            commit_count_total: commits,
            commit_count_90d: commits,
            commit_count_30d: 0,
            lines_added_90d: 0,
            lines_deleted_90d: 0,
            temporal_hotspot_score: 0.0,
            change_entropy: 0.0,
            prior_defect_count: 0,
            ownership: Vec::new(),
            churn_percentile: percentile,
            is_churn_hotspot: percentile >= 0.75 && commits >= 3,
        }
    }

    fn finding(file: &str, severity: &str) -> PolicyFinding {
        PolicyFinding {
            rule_id: "function_lines_threshold".to_string(),
            severity: severity.to_string(),
            file: Some(file.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn orders_by_severity_then_by_churn() {
        let git = GitIntelligenceReport {
            available: true,
            files: vec![
                stats("cold.gd", 0, 0.0),
                stats("busy.gd", 9, 1.0),
                stats("calm.gd", 1, 0.5),
            ],
            ..crate::isolate::Diagnosable::unavailable(String::new())
        };
        let mut findings = [
            finding("cold.gd", "critical"),
            finding("calm.gd", "warning"),
            finding("cold.gd", "warning"),
            finding("busy.gd", "warning"),
        ];
        prioritize(&mut findings, &git);
        let order: Vec<_> = findings
            .iter()
            .map(|f| (f.file.as_deref().unwrap(), f.severity.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                // Severity is never changed by churn.
                ("cold.gd", "critical"),
                ("busy.gd", "warning"),
                ("calm.gd", "warning"),
                ("cold.gd", "warning"),
            ]
        );
        assert!(findings[1].churn.as_ref().unwrap().hotspot);
        assert!(findings[3].churn.as_ref().unwrap().cold);
    }

    #[test]
    fn new_debt_comes_before_old_debt() {
        let mut old = finding("busy.gd", "warning");
        old.change = Some(FindingChange::Existing);
        let mut new = finding("cold.gd", "warning");
        new.change = Some(FindingChange::New);
        let mut findings = [old, new];
        prioritize(
            &mut findings,
            &crate::isolate::Diagnosable::unavailable(String::new()),
        );
        assert_eq!(findings[0].change, Some(FindingChange::New));
    }
}
