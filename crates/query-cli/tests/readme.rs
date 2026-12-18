use std::{collections::BTreeSet, fs::File, path::Path, process::Command};

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

mod support;

const README: &str = include_str!("../../../packages/query-cli/README.md");

fn query(root: Option<&Path>, args: &[&str], stdin: Option<File>) -> Result<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_query"));
    if let Some(root) = root {
        command.arg("--root").arg(root);
    }
    if let Some(stdin) = stdin {
        command.stdin(stdin);
    }
    let output = command.args(args).output()?;
    ensure!(
        output.status.success(),
        "query {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

fn help(path: &[String]) -> Result<String> {
    let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
    args.push("--help");
    query(None, &args, None)
}

fn help_section<'a>(help: &'a str, title: &str) -> impl Iterator<Item = &'a str> {
    help.lines()
        .skip_while(move |line| *line != title)
        .skip(1)
        .take_while(|line| !line.trim().is_empty())
}

fn leaf_commands(path: Vec<String>, leaves: &mut Vec<Vec<String>>) -> Result<()> {
    let help = help(&path)?;
    let subcommands: Vec<String> = help_section(&help, "Commands:")
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect();
    if subcommands.is_empty() {
        leaves.push(path);
        return Ok(());
    }
    for subcommand in subcommands {
        let mut child = path.clone();
        child.push(subcommand);
        leaf_commands(child, leaves)?;
    }
    Ok(())
}

struct Heading {
    line: usize,
    level: usize,
    text: String,
}

fn headings(lines: &[&str]) -> Vec<Heading> {
    let mut in_fence = false;
    let mut headings = Vec::new();
    for (line, text) in lines.iter().enumerate() {
        if text.starts_with("```") {
            in_fence = !in_fence;
        } else if !in_fence && text.starts_with('#') {
            let level = text.chars().take_while(|ch| *ch == '#').count();
            headings.push(Heading {
                line,
                level,
                text: text[level..].trim().to_owned(),
            });
        }
    }
    headings
}

/// Every command in `query --help` has a table row and a section that covers
/// its usage, arguments, and options, and every command section names a real
/// command.
#[test]
fn readme_documents_every_command() -> Result<()> {
    let mut leaves = Vec::new();
    leaf_commands(Vec::new(), &mut leaves)?;
    ensure!(!leaves.is_empty(), "no commands found in query --help");

    let lines: Vec<&str> = README.lines().collect();
    let headings = headings(&lines);
    let mut documented = BTreeSet::new();
    for (index, heading) in headings.iter().enumerate() {
        let Some(command) = heading
            .text
            .strip_prefix("`query ")
            .and_then(|text| text.strip_suffix('`'))
        else {
            continue;
        };
        let end = headings[index + 1..]
            .iter()
            .find(|next| next.level <= heading.level)
            .map_or(lines.len(), |next| next.line);
        documented.insert((command.to_owned(), lines[heading.line..end].join("\n")));
    }

    let mut missing = Vec::new();
    for path in &leaves {
        let command = path.join(" ");
        let Some((_, section)) = documented.iter().find(|(name, _)| *name == command) else {
            missing.push(format!("no section for `query {command}`"));
            continue;
        };
        let anchor = format!("](#query-{})", path.join("-"));
        if !README.contains(&anchor) {
            missing.push(format!("no table link {anchor} for `query {command}`"));
        }
        let help = help(path)?;
        let usage = help
            .lines()
            .find_map(|line| line.strip_prefix("Usage: "))
            .context("missing usage line")?
            .replacen("query.exe", "query", 1);
        if !section.contains(&usage) {
            missing.push(format!("`query {command}` section is missing `{usage}`"));
        }
        let arguments = help_section(&help, "Arguments:")
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_owned);
        let options = help_section(&help, "Options:")
            .filter_map(|line| {
                line.split_whitespace()
                    .find(|word| word.starts_with("--"))
                    .map(str::to_owned)
            })
            .filter(|option| option != "--root" && option != "--help");
        for name in arguments.chain(options) {
            if !section.contains(&format!("`{name}")) {
                missing.push(format!("`query {command}` section is missing `{name}`"));
            }
        }
    }
    for (command, _) in &documented {
        if !leaves.iter().any(|path| path.join(" ") == *command) {
            missing.push(format!("section for unknown command `query {command}`"));
        }
    }
    ensure!(
        missing.is_empty(),
        "README is out of date:\n{}",
        missing.join("\n")
    );
    Ok(())
}

/// Each example preceded by `<!-- fixture: <name> -->` prints the output shown
/// after it when run against that fixture.
#[test]
fn readme_examples_match_fixture_output() -> Result<()> {
    if support::isolated_test("readme_examples_match_fixture_output")? {
        return Ok(());
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../query/tests/fixtures");
    let lines: Vec<&str> = README.lines().collect();
    let mut examples = 0;
    let mut index = 0;
    while index < lines.len() {
        let Some(fixture) = lines[index]
            .strip_prefix("<!-- fixture: ")
            .and_then(|line| line.strip_suffix(" -->"))
        else {
            index += 1;
            continue;
        };
        let mut blocks = Vec::new();
        while blocks.len() < 2 {
            index += 1;
            let line = lines.get(index).context("unterminated example")?;
            let Some(language) = line.strip_prefix("```") else {
                continue;
            };
            let start = index + 1;
            index = start
                + lines[start..]
                    .iter()
                    .position(|line| *line == "```")
                    .context("unterminated code block")?;
            blocks.push((language, lines[start..index].join("\n")));
        }
        let [(command_language, command), (output_language, expected)] = &blocks[..] else {
            unreachable!();
        };
        ensure!(
            *command_language == "bash",
            "{fixture}: expected a bash block"
        );
        let fixture_path = fixtures.join(fixture);
        let repo = (fixture == "component-diff-example")
            .then(|| support::git_fixture(&fixture_path))
            .transpose()?;
        let root = repo
            .as_ref()
            .map_or(fixture_path.as_path(), |repo| repo.path());
        let (invocation, stdin) = if let Some((invocation, input)) = command.split_once(" < ") {
            let path = root.join(input);
            let file = File::open(&path).with_context(|| format!("open {}", path.display()))?;
            (invocation, Some(file))
        } else {
            (command.as_str(), None)
        };
        let args: Vec<&str> = invocation
            .strip_prefix("query ")
            .with_context(|| format!("{fixture}: expected a query command, got {command:?}"))?
            .split_whitespace()
            .collect();
        let actual = query(Some(root), &args, stdin)?;
        match *output_language {
            "json" => {
                let expected: Value = serde_json::from_str(expected)?;
                let actual: Value = serde_json::from_str(&actual)?;
                assert_eq!(actual, expected, "{command} ({fixture})");
            }
            "text" => assert_eq!(
                actual.trim_end(),
                expected.as_str(),
                "{command} ({fixture})"
            ),
            language => bail!("{fixture}: unsupported output block {language:?}"),
        }
        examples += 1;
    }
    ensure!(examples > 0, "no README examples found");
    Ok(())
}
