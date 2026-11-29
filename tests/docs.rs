//! The docs site must keep up with the code: every option, every setting and
//! every kind of policy finding gdhealth has is named on the page that
//! documents it.

use std::{fs, process::Command};

fn read(path: &str) -> String {
    fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .replace("\r\n", "\n")
}

fn gdhealth_help(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_gdhealth"))
        .args(args)
        .arg("--help")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// The subcommands listed under `Commands:` in a help text.
fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| !line.starts_with("Commands:"))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

/// The long options declared in a help text, without `--help` and `--version`.
fn long_options(help: &str) -> Vec<String> {
    help.lines()
        .map(str::trim_start)
        .filter_map(|line| {
            let line = if line.starts_with("--") {
                line
            } else {
                line.strip_prefix('-')?.split_once(", ")?.1
            };
            let name: String = line
                .strip_prefix("--")?
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            Some(name)
        })
        .filter(|name| !name.is_empty() && name != "help" && name != "version")
        .collect()
}

#[test]
fn every_option_is_in_the_cli_reference() {
    let docs = read("docs/cli-reference.mdx");
    let top = gdhealth_help(&[]);
    // The page is GDSuite's, which runs only `health`, from the project's
    // folder, where gdhealth finds the settings itself (`--config`).
    assert!(subcommands(&top).iter().any(|command| command == "health"));
    let commands = [(String::from("gdhealth health"), gdhealth_help(&["health"]))];
    let mut missing = Vec::new();
    let mut checked = 0;
    for (command, help) in &commands {
        for option in long_options(help)
            .into_iter()
            .filter(|option| option != "config")
        {
            checked += 1;
            if !docs.contains(&format!("--{option}")) {
                missing.push(format!("{command} --{option}"));
            }
        }
    }
    assert!(checked >= 5, "found only {checked} options in the help");
    assert!(
        missing.is_empty(),
        "docs/cli-reference.mdx does not mention: {}",
        missing.join(", ")
    );
}

/// The `pub` fields of every struct in src/config.rs.
fn setting_keys() -> Vec<String> {
    let config = read("src/config.rs");
    let mut keys: Vec<String> = config
        .split("pub struct ")
        .skip(1)
        .filter_map(|rest| rest.split_once(" {").map(|(_, body)| body))
        .flat_map(|body| body.split("\n}").next().unwrap_or("").lines())
        .filter_map(|line| {
            let (field, _) = line.strip_prefix("    pub ")?.split_once(':')?;
            Some(field.to_string())
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

#[test]
fn every_setting_is_documented() {
    let docs = read("docs/configuration.mdx");
    let keys = setting_keys();
    assert!(keys.len() >= 25, "found only {keys:?} in src/config.rs");
    let shown = |key: &str| {
        docs.lines().any(|line| {
            let line = line.trim_start();
            line.strip_prefix(key)
                .is_some_and(|rest| rest.trim_start().starts_with('='))
                || line.starts_with(&format!("[{key}]"))
                || line.starts_with(&format!("[{key}."))
                || (line.starts_with('[') && line.contains(&format!(".{key}]")))
        }) || docs.contains(&format!("`{key}`"))
            || docs.contains(&format!("`[{key}]`"))
    };
    // GDSuite sets the project's root itself.
    let missing: Vec<&String> = keys
        .iter()
        .filter(|key| !["project", "root"].contains(&key.as_str()) && !shown(key))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/configuration.mdx does not show these settings: {missing:?}"
    );
}

#[test]
fn every_policy_finding_is_documented() {
    let docs = read("docs/interpreting-reports.mdx");
    let policy = read("src/policy.rs");
    // Leave out the tests module, whose findings are made up.
    let code = policy.split("#[cfg(test)]").next().unwrap();
    let rules: Vec<&str> = code
        .split("rule_id: \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert!(rules.len() >= 7, "found only {rules:?} in src/policy.rs");
    // GDSuite leaves these to lint (max-file-lines, function-arguments-number).
    for rule in rules
        .into_iter()
        .filter(|rule| !["file_lines_threshold", "parameters_threshold"].contains(rule))
    {
        assert!(
            docs.contains(&format!("| `{rule}` |")),
            "the rules table of interpreting-reports.mdx has no row for `{rule}`"
        );
    }
}
