use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use anyhow::{Result, ensure};
use serde_json::{Value, json};

mod support;

fn query(root: &Path, args: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(root)
        .args(["component", "diff"])
        .args(args)
        .output()?)
}

fn diff(root: &Path, args: &[&str]) -> Result<Value> {
    let output = query(root, args)?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn component_diff_reports_pr_changes_without_touching_the_checkout() -> Result<()> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/component-diff");
    let repo = support::git_fixture(&fixture)?;
    let root = repo.path();
    let scope = root.join("ui");
    let topic = support::git(root, &["rev-parse", "HEAD"])?;
    let fork = support::git(root, &["rev-parse", "main"])?;

    // A component added to main after the branch diverged must not appear
    // removed by the PR, even when origin/main is newer than local main.
    support::git(root, &["checkout", "-b", "upstream", "main"])?;
    fs::write(
        scope.join("Upstream.tsx"),
        "export const Upstream = () => <div />;\n",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Unrelated upstream change"])?;
    support::git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"])?;
    support::git(root, &["checkout", "topic"])?;
    support::git(root, &["update-ref", "refs/heads/main", &topic])?;

    fs::write(scope.join("Views.tsx"), "not the committed file")?;
    support::git(root, &["add", "ui/Views.tsx"])?;
    fs::write(
        scope.join("Untracked.tsx"),
        "export const Untracked = () => <div />;\n",
    )?;
    let status = support::git(root, &["status", "--porcelain"])?;

    let result = diff(&scope, &[])?;
    let library_result = query::diff_components(&scope, None, "HEAD")?;
    assert!(library_result.diagnostics.is_empty());
    assert_eq!(serde_json::to_value(&library_result)?, result);
    assert_eq!(
        result["added"],
        json!([{"path": "Views.tsx", "binding": "Added"}])
    );
    assert_eq!(
        result["removed"],
        json!([{"path": "Views.tsx", "binding": "Retired"}])
    );
    let changed = result["changed"].as_array().unwrap();
    let names: Vec<_> = changed
        .iter()
        .map(|row| row["binding"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Card", "Label", "Logic", "Screen"]);
    assert_eq!(changed[0]["render"]["before"][0]["tag"], "article");
    assert_eq!(changed[0]["render"]["after"][0]["tag"], "section");
    assert_eq!(
        changed[0]["props"]["before"]["props"][0]["default"],
        "\"New\""
    );
    assert_eq!(
        changed[0]["props"]["after"]["props"][0]["default"],
        "\"Updated\""
    );
    assert_eq!(changed[1]["sourceChanged"], false);
    assert_eq!(changed[1]["props"]["before"]["props"][0]["type"], "string");
    assert_eq!(changed[1]["props"]["after"]["props"][0]["type"], "number");
    assert_eq!(
        changed[2],
        json!({"path": "Views.tsx", "binding": "Logic", "sourceChanged": true})
    );
    assert_eq!(
        changed[3],
        json!({
            "path": "Views.tsx",
            "binding": "Screen",
            "sourceChanged": false,
            "dependencies": {
                "before": [{"path": "targets.tsx", "binding": "First"}],
                "after": [{"path": "targets.tsx", "binding": "Second"}]
            }
        })
    );

    assert_eq!(diff(&scope, &["--base", &fork, "--head", &topic])?, result);
    assert_eq!(
        diff(&scope, &["--base", "main", "--head", "main"])?,
        json!({
            "added": [], "changed": [], "removed": []
        })
    );
    assert_eq!(
        support::git(root, &["rev-parse", "--abbrev-ref", "HEAD"])?,
        "topic"
    );
    assert_eq!(support::git(root, &["status", "--porcelain"])?, status);
    assert_eq!(
        fs::read_to_string(scope.join("Views.tsx"))?,
        "not the committed file"
    );
    Ok(())
}

#[test]
fn component_diff_errors_for_invalid_refs_and_invalid_committed_source() -> Result<()> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../query/tests/fixtures/component-diff-example");
    let repo = support::git_fixture(&fixture)?;
    let root = repo.path();
    let shared = query(root, &[])?;
    assert!(shared.status.success());
    assert!(String::from_utf8_lossy(&shared.stderr).contains("(omitted from both revisions)"));
    let library_result = query::diff_components(root, None, "HEAD")?;
    assert_eq!(library_result.diagnostics.len(), 1);
    assert!(library_result.diagnostics[0].contains("Broken.invalid.tsx"));
    assert_eq!(
        serde_json::to_value(&library_result)?,
        serde_json::from_slice::<Value>(&shared.stdout)?
    );
    let invalid = query(root, &["--head", "missing"])?;
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("resolve Git commit \"missing\""));

    fs::write(
        root.join("Status.tsx"),
        "export function Status() { return <; }\n",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Invalid component"])?;
    let invalid = query(root, &[])?;
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Invalid module Status.tsx"));
    Ok(())
}

#[test]
fn component_diff_reports_removed_project_directory() -> Result<()> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/component-diff");
    let repo = support::git_fixture(&fixture)?;
    let root = repo.path();
    support::git(root, &["rm", "-r", "ui"])?;
    support::git(root, &["commit", "-m", "Remove project"])?;

    let result = diff(&root.join("ui"), &[])?;
    assert_eq!(result["added"], json!([]));
    assert_eq!(result["changed"], json!([]));
    assert!(
        result["removed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row == &json!({"path": "Views.tsx", "binding": "Retired"}))
    );
    assert!(!query(&root.join("missing/../ui"), &[])?.status.success());

    fs::write(root.join("ui"), "replacement file")?;
    support::git(root, &["add", "ui"])?;
    support::git(root, &["commit", "-m", "Replace project with file"])?;
    assert_eq!(diff(&root.join("ui"), &[])?, result);
    assert_eq!(
        diff(&root.join("ui/nested"), &[])?,
        json!({"added": [], "changed": [], "removed": []})
    );
    Ok(())
}
