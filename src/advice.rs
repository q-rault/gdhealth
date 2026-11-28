//! What to do about a finding, where it applies.
//!
//! A threshold says that a function is too complex; these say which part of
//! it, and what usually helps, in words a developer new to the measure can
//! act on. They are hints, not fixes: each names a line and a way out.

use crate::model::{FunctionMetric, Hint};

/// The most hints one finding gets: the biggest places, not all of them.
const MOST: usize = 2;

fn hint(line: Option<usize>, text: String) -> Hint {
    Hint { line, text }
}

/// Where a complex function branches most, and how to branch less.
pub fn complexity(function: &FunctionMetric) -> Vec<Hint> {
    let mut spots = function.spots.branching.clone();
    spots.sort_by(|a, b| b.count.cmp(&a.count).then(a.line.cmp(&b.line)));
    let mut hints: Vec<Hint> = spots
        .iter()
        .take(MOST)
        .map(|spot| {
            let text = match spot.kind {
                "match" => format!(
                    "A match with {} branches. When each branch does its own work, give that work a function per branch; when branches only pick a value, a Dictionary lookup can replace the match.",
                    spot.count
                ),
                "if" => format!(
                    "An if with {} elif. Return early for the simple cases, or replace the chain with a Dictionary when it only maps one value to another.",
                    spot.count - 1
                ),
                _ => format!(
                    "A condition with {} and/or. Give it a name: a variable or a function such as `can_attack()` says what it checks, and can be tested alone.",
                    spot.count
                ),
            };
            hint(Some(spot.line), text)
        })
        .collect();
    if hints.is_empty() {
        hints.push(hint(
            Some(function.start_line),
            "Its branches are spread through it. Split it by the steps it takes, each step a function named after what it does.".to_string(),
        ));
    }
    hints
}

/// Which blocks of a long function could be functions of their own.
pub fn length(function: &FunctionMetric) -> Vec<Hint> {
    let mut blocks = function.spots.blocks.clone();
    // A block that is most of the function would only move the problem.
    let span = function.end_line + 1 - function.start_line;
    blocks.retain(|block| {
        let size = block.end + 1 - block.start;
        size >= 8 && size * 4 <= span * 3
    });
    blocks.sort_by(|a, b| {
        (b.end - b.start)
            .cmp(&(a.end - a.start))
            .then(a.start.cmp(&b.start))
    });
    let mut hints: Vec<Hint> = blocks
        .iter()
        .take(MOST)
        .map(|block| {
            hint(
                Some(block.start),
                format!(
                    "Lines {}–{}: this {} block is {} lines. It could be a function of its own, named after what it does.",
                    block.start,
                    block.end,
                    block.kind,
                    block.end + 1 - block.start
                ),
            )
        })
        .collect();
    if hints.is_empty() {
        hints.push(hint(
            Some(function.start_line),
            "Its lines run one after another. Where a comment or a blank line starts a new step, that step can be a function named after it.".to_string(),
        ));
    }
    hints
}

/// Where a function nests deepest, and how to flatten it.
pub fn nesting(function: &FunctionMetric) -> Vec<Hint> {
    let Some((line, path)) = &function.spots.deepest else {
        return Vec::new();
    };
    let inner = path.last().copied().unwrap_or("block");
    let inner = match inner {
        "elif" | "else" => "if",
        other => other,
    };
    vec![hint(
        Some(*line),
        format!(
            "{} blocks deep here ({}). Return, continue or break as soon as a condition fails, which removes a level, or move the inner {inner} to a function of its own.",
            path.len(),
            path.join(" › ")
        ),
    )]
}

pub fn parameters(function: &FunctionMetric) -> Vec<Hint> {
    vec![hint(
        Some(function.start_line),
        "Pass the values that go together as one: a class, a Resource or a Dictionary, or the node they come from.".to_string(),
    )]
}

pub fn file_length() -> Vec<Hint> {
    vec![hint(
        None,
        "Look for functions that work on the same data, and move them together to a script of their own: a child node, a Resource, or a class the script uses.".to_string(),
    )]
}

/// A cycle that only types or calls close: allowed, but the scripts change
/// together.
pub fn cycle(load_time: bool) -> Vec<Hint> {
    let text = if load_time {
        "These scripts extend or preload each other in a loop, which can stop one of them from loading. Use load() where it is needed instead of preload, or move what they share to a script both use."
    } else {
        "Godot 4 allows this loop, but none of these scripts can be changed or tested alone. Let one of them emit a signal the other connects to, or move what they share to a script both use."
    };
    vec![hint(None, text.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, Branching, Spots};

    fn function(spots: Spots) -> FunctionMetric {
        FunctionMetric {
            file: "a.gd".to_string(),
            function_name: "f".to_string(),
            start_line: 10,
            end_line: 60,
            line_count: 50,
            branch_count: 0,
            cyclomatic_estimate: 1,
            max_nesting_depth: 0,
            parameter_count: 0,
            hotspot_score: 0,
            spots,
        }
    }

    #[test]
    fn hints_name_the_biggest_places_first() {
        let f = function(Spots {
            branching: vec![
                Branching {
                    line: 12,
                    kind: "if",
                    count: 3,
                },
                Branching {
                    line: 20,
                    kind: "match",
                    count: 9,
                },
                Branching {
                    line: 30,
                    kind: "condition",
                    count: 2,
                },
            ],
            deepest: Some((44, vec!["for", "if", "match"])),
            blocks: vec![
                Block {
                    kind: "for",
                    start: 20,
                    end: 40,
                },
                Block {
                    kind: "if",
                    start: 42,
                    end: 45,
                },
            ],
        });
        let complexity = complexity(&f);
        assert_eq!(complexity.len(), 2);
        assert_eq!(complexity[0].line, Some(20));
        assert!(complexity[0].text.starts_with("A match with 9 branches."));
        assert!(complexity[1].text.starts_with("An if with 2 elif."));
        let length = length(&f);
        assert_eq!(length.len(), 1, "a 4-line block is no function of its own");
        assert!(
            length[0]
                .text
                .starts_with("Lines 20–40: this for block is 21 lines.")
        );
        assert!(
            nesting(&f)[0]
                .text
                .starts_with("3 blocks deep here (for › if › match).")
        );
        assert!(nesting(&f)[0].text.contains("the inner match"));
    }

    #[test]
    fn without_a_place_the_hint_is_general() {
        let f = function(Spots::default());
        assert!(
            complexity(&f)[0]
                .text
                .starts_with("Its branches are spread")
        );
        assert!(length(&f)[0].text.starts_with("Its lines run"));
        assert!(nesting(&f).is_empty());
    }
}
