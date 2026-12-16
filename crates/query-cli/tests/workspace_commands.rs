use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};
use query::{EntrypointId, Project, WorkspaceId};
use serde::Serialize;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../query/tests/fixtures")
        .join(name)
}

fn query(root: &Path, args: &[&str]) -> Result<Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "query {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn json(rows: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(rows)?)
}

#[test]
fn workspace_commands_match_the_library() -> Result<()> {
    type Expected = fn(&Project) -> Result<Value>;
    let cases: &[(&str, &[&str], Expected)] = &[
        ("workspaces-pnpm", &["workspace", "list"], |project| {
            json(project.list_workspaces()?)
        }),
        ("packages-project-npm", &["package", "list"], |project| {
            json(project.list_packages()?)
        }),
        (
            "workspace-dependencies",
            &["workspace", "dependency", "list", "packages/app"],
            |project| {
                json(project.list_workspace_dependencies(&WorkspaceId::from_path("packages/app"))?)
            },
        ),
        (
            "workspace-entrypoints-patterns",
            &["workspace", "entrypoint", "list", "."],
            |project| json(project.list_workspace_entrypoints(&WorkspaceId::from_path("."))?),
        ),
        (
            "workspace-entrypoint-exports-subpath",
            &["workspace", "entrypoint", "export", "list", ".#./feature"],
            |project| {
                let id = EntrypointId::new(WorkspaceId::from_path("."), "./feature");
                json(project.list_workspace_entrypoint_exports(&id)?)
            },
        ),
        (
            "workspace-modules",
            &["workspace", "module", "list", "packages/t1"],
            |project| json(project.list_workspace_modules(&WorkspaceId::from_path("packages/t1"))?),
        ),
        (
            "packages-workspace-pnpm",
            &["workspace", "package", "list", "packages/app"],
            |project| {
                json(project.list_workspace_packages(&WorkspaceId::from_path("packages/app"))?)
            },
        ),
    ];
    for (name, args, expected) in cases {
        let root = fixture(name);
        let project = Project::open(&root)?;
        assert_eq!(query(&root, args)?, expected(&project)?, "{name}");
    }
    Ok(())
}

#[test]
fn returned_ids_select_the_same_items_as_paths() -> Result<()> {
    let root = fixture("workspace-entrypoint-exports-subpath");
    let workspace = query(&root, &["workspace", "list"])?[0]["id"].clone();
    let workspace = workspace.as_str().unwrap_or_default();
    let entrypoints = query(&root, &["workspace", "entrypoint", "list", workspace])?;
    assert_eq!(
        entrypoints,
        query(&root, &["workspace", "entrypoint", "list", "."])?
    );
    let feature = entrypoints
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["subpath"] == "./feature"))
        .and_then(|row| row["id"].as_str())
        .unwrap_or_default();
    assert_eq!(
        query(
            &root,
            &["workspace", "entrypoint", "export", "list", feature]
        )?,
        query(
            &root,
            &["workspace", "entrypoint", "export", "list", ".#./feature"]
        )?
    );
    Ok(())
}

#[test]
fn workspace_lookup_accepts_id_path_and_name() -> Result<()> {
    let root = fixture("workspaces-package-json");
    let rows = query(&root, &["workspace", "list"])?;
    let workspace = &rows[1];
    let id = workspace["id"].as_str().context("missing workspace ID")?;
    for selector in [id, "./packages/t1/", "t1"] {
        assert_eq!(&query(&root, &["workspace", "get", selector])?, workspace);
    }
    assert_eq!(
        query(&root, &["workspace", "module", "list", "t1"])?,
        query(&root, &["workspace", "module", "list", id])?,
    );
    assert_eq!(
        query(
            &root,
            &["workspace", "list", "--page", "2", "--per-page", "1"]
        )?,
        serde_json::json!([workspace]),
    );
    let project = Project::open(&root)?;
    assert!(project.lookup_workspace("not-a-workspace").is_err());
    Ok(())
}

#[test]
fn module_commands_follow_ids_across_workspaces() -> Result<()> {
    let root = fixture("import-workspace");
    let modules = query(&root, &["workspace", "module", "list", "."])?;
    let input = modules[0]["id"]
        .as_str()
        .context("missing input module ID")?;
    let imports = query(&root, &["module", "import", "list", input])?;
    assert_eq!(
        imports,
        query(&root, &["module", "import", "list", "./input.ts"])?,
    );

    let source = imports[0]["source"]
        .as_str()
        .context("missing source module ID")?;
    let exports = query(&root, &["module", "export", "list", source])?;
    let project = Project::open(&root)?;
    let id = project.module_id_for_path("packages/shared/t.ts")?;
    assert_eq!(source, id.to_string());
    assert_eq!(exports, json(project.list_exports(&id)?)?);
    assert_eq!(exports[0]["binding"], "t");
    Ok(())
}

#[test]
fn entrypoint_error_uses_stderr_and_a_failed_exit_status() -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(fixture("workspace-entrypoints-missing"))
        .args(["workspace", "entrypoint", "list", "."])
        .output()?;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr)?;
    assert!(
        message.contains("./unavailable") && message.contains("./dist/not-built.js"),
        "{message}"
    );
    Ok(())
}
