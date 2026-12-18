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
    if support::isolated_test("component_diff_reports_pr_changes_without_touching_the_checkout")? {
        return Ok(());
    }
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
    if support::isolated_test(
        "component_diff_errors_for_invalid_refs_and_invalid_committed_source",
    )? {
        return Ok(());
    }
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
    if support::isolated_test("component_diff_reports_removed_project_directory")? {
        return Ok(());
    }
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

#[test]
fn component_diff_tests_ignore_inherited_git_repository() -> Result<()> {
    let caller = tempfile::tempdir()?;
    let root = caller.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::write(root.join("sentinel"), "unchanged")?;
    support::git(root, &["add", "sentinel"])?;
    support::git(root, &["commit", "-m", "Caller"])?;
    let before = support::git(root, &["status", "--porcelain"])?;
    let head_before = support::git(root, &["rev-parse", "HEAD"])?;
    let output = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "component_diff_reports_pr_changes_without_touching_the_checkout",
        ])
        .env("QUERY_TEST_GIT_ISOLATED", "1")
        .env("GIT_DIR", root.join(".git"))
        .env("GIT_WORK_TREE", root)
        .env("GIT_INDEX_FILE", root.join(".git/index"))
        .output()?;
    ensure!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("running 1 test"),
        "nested test failed: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(support::git(root, &["status", "--porcelain"])?, before);
    assert_eq!(support::git(root, &["rev-parse", "HEAD"])?, head_before);
    assert_eq!(fs::read_to_string(root.join("sentinel"))?, "unchanged");
    Ok(())
}

#[test]
fn component_diff_compares_nested_props_and_casts_across_workspace_changes() -> Result<()> {
    if support::isolated_test(
        "component_diff_compares_nested_props_and_casts_across_workspace_changes",
    )? {
        return Ok(());
    }
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::create_dir(root.join("ui"))?;
    fs::write(root.join("package.json"), r#"{"private":true}"#)?;
    fs::write(root.join("ui/package.json"), r#"{"name":"ui"}"#)?;
    // Hidden declarations, including missing exports, must not rely on source discovery.
    let declarations = "\
export interface Base { label: string }
export interface Props extends Base {}
export type Cast<T> = (props: T) => unknown;
";
    fs::write(root.join("ui/.hidden.ts"), declarations)?;
    fs::write(
        root.join("ui/Views.tsx"),
        "\
import type { Props, Cast, Missing } from './.hidden';
interface Inherited extends Missing {}
export function Plain({ label }: Props) { return <div>{label}</div>; }
export const Casted = (({ label }: Props) => <span>{label}</span>) as Cast<Props>;
export const MissingCast = (({ label }: Props) => <span>{label}</span>) as Missing<Props>;
export function MissingBase(props: Inherited) { return <aside />; }
",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(
        root,
        &["commit", "-m", "Components with nested props and casts"],
    )?;
    let before_project = query::Project::open(root)?;
    let before_origin = before_project.module_id_for_path("ui/.hidden.ts")?;

    support::git(root, &["checkout", "-b", "topic"])?;
    fs::write(
        root.join("package.json"),
        r#"{"private":true,"workspaces":["ui"]}"#,
    )?;
    support::git(root, &["add", "package.json"])?;
    support::git(root, &["commit", "-m", "Change workspace ownership"])?;
    let after_project = query::Project::open(root)?;
    let after_origin = after_project.module_id_for_path("ui/.hidden.ts")?;
    assert_ne!(before_origin, after_origin);
    let components = after_project.list_project_components(query::Pagination::default())?;
    assert_eq!(components.page.rows.len(), 4);
    let missing = components
        .page
        .rows
        .iter()
        .find(|row| row.binding == "MissingCast")
        .unwrap();
    let missing_props = serde_json::to_value(after_project.declared_props_by_id(&missing.id)?)?;
    assert_eq!(
        missing_props["cast"]["origin"]["module"],
        json!(after_origin)
    );
    assert_eq!(missing_props["cast"]["target"], Value::Null);
    let inherited = components
        .page
        .rows
        .iter()
        .find(|row| row.binding == "MissingBase")
        .unwrap();
    let inherited_props = serde_json::to_value(after_project.declared_props_by_id(&inherited.id)?)?;
    assert_eq!(
        inherited_props["type"]["target"]["extends"][0]["origin"]["module"],
        json!(after_origin)
    );
    assert_eq!(
        inherited_props["type"]["target"]["extends"][0]["target"],
        Value::Null
    );
    assert_eq!(
        diff(root, &[])?,
        json!({"added": [], "changed": [], "removed": []})
    );

    fs::write(
        root.join("ui/.hidden.ts"),
        declarations.replace("label: string", "label: number"),
    )?;
    support::git(root, &["add", "--update"])?;
    support::git(root, &["commit", "-m", "Change inherited prop type"])?;
    let result = diff(root, &[])?;
    assert_eq!(result["added"], json!([]));
    assert_eq!(result["removed"], json!([]));
    let changed = result["changed"].as_array().unwrap();
    let names: Vec<_> = changed
        .iter()
        .map(|row| row["binding"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Casted", "MissingCast", "Plain"]);
    for row in changed {
        assert_eq!(row["sourceChanged"], false);
        assert_eq!(row["props"]["before"]["props"][0]["type"], "string");
        assert_eq!(row["props"]["after"]["props"][0]["type"], "number");
        for (side, origin) in [("before", before_origin), ("after", after_origin)] {
            let props = &row["props"][side];
            assert_eq!(props["type"]["origin"]["module"], json!(origin));
            assert_eq!(
                props["type"]["target"]["extends"][0]["origin"]["module"],
                json!(origin)
            );
            if row["binding"] != "Plain" {
                assert_eq!(props["cast"]["origin"]["module"], json!(origin));
                assert_eq!(
                    props["cast"]["arguments"][0]["origin"]["module"],
                    json!(origin)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn component_diff_skips_shared_invalid_imports_but_reports_other_changes() -> Result<()> {
    if support::isolated_test(
        "component_diff_skips_shared_invalid_imports_but_reports_other_changes",
    )? {
        return Ok(());
    }
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::create_dir(root.join("ui"))?;
    fs::write(
        root.join("ui/Broken.tsx"),
        "export function Broken() { return <; }\n",
    )?;
    fs::write(
        root.join("ui/Views.tsx"),
        "\
import type { Props } from './Broken';
import { Broken } from './Broken';
export function Screen(props: Props) { return <Broken />; }
",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Shared invalid import"])?;
    support::git(root, &["checkout", "-b", "topic"])?;
    fs::write(
        root.join("ui/Views.tsx"),
        "\
import type { Props } from './Broken';
import { Broken } from './Broken';
export function Screen(props: Props) { return <Broken updated />; }
",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Change valid component"])?;

    let output = query(root, &[])?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(result["changed"][0]["binding"], "Screen");
    assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid module ui/Broken.tsx"));
    let library_result = query::diff_components(root, None, "HEAD")?;
    assert_eq!(library_result.diagnostics.len(), 1);
    assert_eq!(serde_json::to_value(library_result)?, result);
    Ok(())
}

#[test]
fn component_diff_rejects_new_diagnostics_after_a_shared_parse_error() -> Result<()> {
    if support::isolated_test("component_diff_rejects_new_diagnostics_after_a_shared_parse_error")?
    {
        return Ok(());
    }
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::write(
        root.join("Broken.tsx"),
        "export function Broken() { return <; }\n",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "One syntax error"])?;
    support::git(root, &["checkout", "-b", "topic"])?;
    fs::write(
        root.join("Broken.tsx"),
        "export function Broken() { return <; }\nexport const Added = () => <;\n",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Add another syntax error"])?;

    let output = query(root, &[])?;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid module Broken.tsx"));
    Ok(())
}

#[test]
fn component_diff_ignores_external_ignore_files() -> Result<()> {
    const TEST: &str = "component_diff_ignores_external_ignore_files";
    if std::env::var_os("QUERY_TEST_GIT_ISOLATED").is_none() {
        let parent = tempfile::tempdir()?;
        fs::write(parent.path().join(".ignore"), "*.tsx\n")?;
        let output = Command::new(std::env::current_exe()?)
            .args(["--exact", TEST, "--nocapture"])
            .env("QUERY_TEST_GIT_ISOLATED", "1")
            .env("TMPDIR", parent.path())
            .output()?;
        ensure!(
            output.status.success(),
            "nested test failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(());
    }

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/component-diff");
    let repo = support::git_fixture(&fixture)?;
    let result = diff(repo.path(), &[])?;
    assert!(
        result["added"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
            || result["changed"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
            || result["removed"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
    );
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn component_diff_does_not_materialize_non_utf8_paths_outside_the_root() -> Result<()> {
    use std::os::unix::ffi::OsStringExt;

    if support::isolated_test(
        "component_diff_does_not_materialize_non_utf8_paths_outside_the_root",
    )? {
        return Ok(());
    }
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::create_dir(root.join("ui"))?;
    fs::write(
        root.join("ui/Views.tsx"),
        "export function Screen() { return <main />; }\n",
    )?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Component project"])?;
    support::git(root, &["checkout", "-b", "topic"])?;
    fs::create_dir(root.join("outside"))?;
    let non_utf8 = root.join(std::ffi::OsString::from_vec(b"outside/\xff.tsx".to_vec()));
    fs::write(non_utf8, "not part of the selected project")?;
    support::git(root, &["add", "--all"])?;
    support::git(root, &["commit", "-m", "Non-UTF-8 path outside project"])?;

    let result = diff(&root.join("ui"), &[])?;
    assert_eq!(result, json!({"added": [], "changed": [], "removed": []}));
    Ok(())
}

#[test]
fn component_diff_honors_committed_ignore_rules() -> Result<()> {
    if support::isolated_test("component_diff_honors_committed_ignore_rules")? {
        return Ok(());
    }
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    support::git(root, &["init", "-b", "main"])?;
    fs::create_dir_all(root.join("ui/nested"))?;
    fs::write(root.join(".ignore"), "Ignored.tsx\n")?;
    fs::write(
        root.join(".gitignore"),
        "RootGenerated.tsx\nui/nested/NestedVisible.tsx\n",
    )?;
    fs::write(
        root.join("ui/nested/.gitignore"),
        "/Generated.tsx\n*.demo.tsx\n!.Hidden.tsx\n!Ignored.tsx\n!/NestedVisible.tsx\n",
    )?;
    let components = [
        ("Visible.demo.tsx", "Visible"),
        ("nested/.Hidden.tsx", "Hidden"),
        ("nested/NestedVisible.tsx", "NestedVisible"),
    ];
    for (path, binding) in components {
        fs::write(
            root.join("ui").join(path),
            format!("export function {binding}() {{ return <main />; }}\n"),
        )?;
    }
    support::git(root, &["add", "-f", ".ignore", ".gitignore", "ui"])?;
    support::git(root, &["commit", "-m", "Committed ignore rules"])?;
    support::git(root, &["checkout", "-b", "topic"])?;
    for (path, binding) in components {
        fs::write(
            root.join("ui").join(path),
            format!("export function {binding}() {{ return <section />; }}\n"),
        )?;
    }
    for path in [
        "RootGenerated.tsx",
        "nested/Generated.tsx",
        "nested/Ignored.tsx",
        "nested/Story.demo.tsx",
        "nested/.Unlisted.tsx",
    ] {
        fs::write(
            root.join("ui").join(path),
            "export function Broken() { return <; }\n",
        )?;
    }
    support::git(root, &["add", "-f", "ui"])?;
    support::git(root, &["commit", "-m", "Change included components"])?;

    let result = diff(&root.join("ui"), &[])?;
    assert_eq!(result["added"], json!([]));
    assert_eq!(result["removed"], json!([]));
    let changed: Vec<_> = result["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["path"].as_str().unwrap(),
                row["binding"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(changed, components);
    Ok(())
}
