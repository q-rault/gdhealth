# gdhealth

`gdhealth` is a code-health CLI for Godot/GDScript repositories. It extracts dependency graphs, computes complexity metrics, evaluates architecture policies, and bundles actionable reports — without requiring Godot to run.

- Surface dependency cycles and architecture violations before they compound
- Identify the highest-complexity files and functions as refactor targets
- Enforce size, complexity, and dependency rules in CI with exit-code semantics
- Produce stable, machine-readable JSON artifacts for trend tracking and tooling
- See which files actually churn and carry bug history, via git (ownership, co-change, hotspots)
- Flag likely copy-pasted code and get concrete "cut this edge" / "split this file" suggestions

gdhealth is part of [GDSuite](https://q-rault.github.io/gdsuite/), which runs it as `gdsuite health`, as a step of `gdsuite check`, and in the Godot editor's Problems dock. Its documentation is on GDSuite's site; new to the terms? Start with [Code health](https://q-rault.github.io/gdsuite/check/code-health).

## Install

```sh
cargo install gdhealth
```

Requires Rust 1.96+. Or install [gdsuite](https://q-rault.github.io/gdsuite/install), which includes gdhealth.

## Example

```sh
gdhealth health --root .                     # writes reports/code-health/
cat reports/code-health/summary.txt          # what to look at first
gdhealth health --root . --fail-on critical  # exit 1 on critical findings, for CI
```

Settings go in `gdhealth.toml` at the project root, or in the `[health]` section of `gdsuite.toml`:

```toml
[thresholds]
file_lines_warn = 500
cyclomatic_warn = 10

[[policy.forbidden_dependencies]]
from     = "server"
to       = "gameplay"
severity = "critical"
```

## Documentation

- [Code health](https://q-rault.github.io/gdsuite/check/code-health): what it finds and what to do about it
- [Health metrics](https://q-rault.github.io/gdsuite/reference/health-metrics): each metric and finding, and what it can't see
- [Options](https://q-rault.github.io/gdsuite/reference/health-options): every subcommand (`graph`, `metrics`, `policy`, `risk`, `validate-defects`), flag, format and exit code
- [Settings](https://q-rault.github.io/gdsuite/reference/health-settings): every section of the file

The pages' sources are in [`docs/`](docs/): edit them there.

For tooling, `gdhealth --version` and `gdhealth --schema-version` are stable probes; GDSuite reads the exit code, `reports/code-health/summary.txt` and `health.json`.

## License

Dual licensed under MIT or Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
