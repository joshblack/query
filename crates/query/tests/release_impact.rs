use std::{collections::BTreeSet, fs, path::Path};

use anyhow::Result;
use query::{Pagination, Project, TargetResolution};

fn project() -> Result<Project> {
    Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact"
    ))
}

fn write_files(root: &Path, files: &[(&str, &str)]) -> Result<()> {
    for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, contents)?;
    }
    Ok(())
}

#[test]
fn export_lookup_ignores_asset_entrypoints_and_unrelated_exports() -> Result<()> {
    let root = tempfile::tempdir()?;
    let manifest = r#"{
        "name": "@fixture/ui",
        "version": "1.0.0",
        "exports": {".": "./index.js", "./package.json": "./package.json", "./style": "./style.css"}
    }"#;
    let entrypoint = r#"
        export { Button } from "./button.js";
        export { EventEmitter } from "node:events";
    "#;
    let button = "export function Button() { return null; }";
    write_files(
        root.path(),
        &[
            ("package.json", r#"{"workspaces":["packages/*"]}"#),
            ("node_modules/@fixture/ui/package.json", manifest),
            ("node_modules/@fixture/ui/index.js", entrypoint),
            ("node_modules/@fixture/ui/button.js", button),
            ("node_modules/@fixture/ui/style.css", ""),
            ("packages/ui/package.json", manifest),
            ("packages/ui/index.js", entrypoint),
            ("packages/ui/button.js", button),
            ("packages/ui/style.css", ""),
        ],
    )?;
    let project = Project::open(root.path())?;
    let workspace = project.lookup_workspace("packages/ui")?.id;
    for (package, workspace, expected) in [
        (
            Some("@fixture/ui"),
            None,
            "node_modules/@fixture/ui/button.js#Button",
        ),
        (None, Some(&workspace), "packages/ui/button.js#Button"),
    ] {
        let candidates = project.list_component_export_candidates(
            package,
            workspace,
            "Button",
            Pagination::default(),
        )?;
        assert_eq!(candidates.total_rows, 1);
        assert_eq!(
            candidates.rows[0].defining_selector.as_deref(),
            Some(expected)
        );
    }
    let report = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        ".",
        "Button",
        None,
        true,
        Pagination::default(),
    )?;
    assert!(matches!(
        report.target.resolution,
        TargetResolution::Resolved
    ));
    assert!(report.coverage.complete);

    fs::remove_file(root.path().join("packages/ui/index.js"))?;
    assert!(
        project
            .list_component_export_candidates(
                None,
                Some(&workspace),
                "Button",
                Pagination::default()
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn export_impact_resolves_legacy_entrypoints_with_normal_module_rules() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"dependencies":{"@fixture/ui":"1.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"version":"1.0.0","main":"./index"}"#,
            ),
            (
                "node_modules/@fixture/ui/index.js",
                "export function Button() { return null; }",
            ),
            (
                "node_modules/@fixture/ui/widgets/index.js",
                "export function Button() { return null; }",
            ),
            (
                "root.tsx",
                r#"import { Button } from "@fixture/ui"; export const Root = () => <Button />;"#,
            ),
            (
                "deep.tsx",
                r#"import { Button } from "@fixture/ui/widgets"; export const Deep = () => <Button />;"#,
            ),
        ],
    )?;
    let project = Project::open(root.path())?;
    for (subpath, expected) in [(".", "root.tsx"), ("./widgets", "deep.tsx")] {
        let report = project.list_package_export_impact(
            "@fixture/ui",
            "1.0.0",
            subpath,
            "Button",
            None,
            true,
            Pagination::default(),
        )?;
        assert_eq!(report.sites.total_rows, 1);
        assert_eq!(report.sites.rows[0].path, expected);
    }
    Ok(())
}

#[test]
fn export_impact_follows_referenced_barrels_outside_discovery() -> Result<()> {
    let root = tempfile::tempdir()?;
    fs::create_dir(root.path().join(".git"))?;
    write_files(
        root.path(),
        &[
            (".gitignore", "dist/\n"),
            (
                "package.json",
                r#"{"dependencies":{"@fixture/ui":"1.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"version":"1.0.0","exports":"./index.js"}"#,
            ),
            (
                "node_modules/@fixture/ui/index.js",
                "export function Button() { return null; }",
            ),
            ("dist/first.js", r#"export * from "./second.js";"#),
            ("dist/second.js", r#"export { Button } from "@fixture/ui";"#),
            ("dist/unreferenced.js", "export const ="),
            (
                "app.tsx",
                r#"import { Button } from "./dist/first.js"; export const App = () => <Button />;"#,
            ),
        ],
    )?;
    let project = Project::open(root.path())?;
    let run = |strict| {
        project.list_package_export_impact(
            "@fixture/ui",
            "1.0.0",
            ".",
            "Button",
            None,
            strict,
            Pagination::default(),
        )
    };
    let report = run(true)?;
    assert!(report.coverage.complete);
    assert_eq!(report.coverage.files_scanned, 3);
    assert_eq!(report.sites.total_rows, 1);
    assert_eq!(report.sites.rows[0].path, "app.tsx");
    assert!(report.dependents.rows.iter().any(|row| matches!(
        row, query::PackageDependent::Component { path, .. } if path == "app.tsx"
    )));
    assert!(report.trace_sites.rows.iter().any(|site| {
        site.path == "app.tsx" && site.trace.iter().any(|step| step == "dist/second.js")
    }));

    fs::write(root.path().join("dist/second.js"), "export const =")?;
    let report = run(false)?;
    assert!(!report.coverage.complete);
    assert_eq!(report.coverage.files_skipped[0].path, "dist/second.js");
    assert!(run(true).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn export_impact_rejects_workspace_linked_targets() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"workspaces":["packages/*"],"dependencies":{"ui":"1.0.0"}}"#,
            ),
            (
                "packages/ui/package.json",
                r#"{"name":"ui","version":"1.0.0","exports":"./index.tsx"}"#,
            ),
            (
                "packages/ui/index.tsx",
                "export const Button = () => <button />;",
            ),
            (
                "app.tsx",
                r#"import { Button } from "ui"; export const App = () => <Button />;"#,
            ),
        ],
    )?;
    fs::create_dir(root.path().join("node_modules"))?;
    std::os::unix::fs::symlink("../packages/ui", root.path().join("node_modules/ui"))?;
    let project = Project::open(root.path())?;
    for strict in [false, true] {
        let error = project
            .list_package_export_impact(
                "ui",
                "1.0.0",
                ".",
                "Button",
                None,
                strict,
                Pagination::default(),
            )
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("workspace-linked package ui@1.0.0")
        );
    }
    Ok(())
}

#[test]
fn export_impact_scopes_versions_and_entrypoints_and_reports_coverage() -> Result<()> {
    let project = project()?;
    let first = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        first.target.resolution,
        TargetResolution::Resolved
    ));
    assert!(!first.coverage.complete);
    assert!(
        first
            .coverage
            .files_skipped
            .iter()
            .any(|module| module.path.ends_with("packages/v1/broken.tsx"))
    );
    let paths: BTreeSet<_> = first
        .sites
        .rows
        .iter()
        .map(|site| site.path.as_str())
        .collect();
    assert!(paths.contains("packages/v1/base.tsx"));
    assert!(paths.contains("packages/v1/view.tsx"));
    assert!(paths.contains("packages/v1/app.tsx"));
    assert!(!paths.iter().any(|path| path.contains("packages/v2")));
    assert!(!paths.iter().any(|path| path.ends_with("nested.tsx")));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/base.tsx"
            && site.local_name == "LocalButton"
            && site.imported == "Button"
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/base.tsx"
            && site.exported.as_deref() == Some("PublicButton")
            && matches!(site.evidence, query::PackageExportTraceEvidence::Reexport)
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/view.tsx"
            && site.local_name == "PublicButton"
            && site.trace.iter().any(|step| step == "packages/v1/base.tsx")
    }));
    assert!(first.sites.rows.iter().any(|site| {
        site.path == "packages/v1/app.tsx"
            && site.local_name == "Wrapper"
            && site.trace.iter().any(|step| step.binding == "Wrapper")
    }));
    assert_eq!(
        first
            .sites
            .rows
            .iter()
            .filter(|site| {
                site.path == "packages/v1/base.tsx" && site.local_name == "LocalButton"
            })
            .count(),
        2
    );
    assert_eq!(first.sites.total_rows, 4);
    let page = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::new(0, Some(1)),
    )?;
    assert_eq!(page.sites.rows.len(), 1);
    assert_eq!(page.sites.total_rows, 4);

    let second = project.list_package_export_impact(
        "@fixture/ui",
        "2.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(
        second
            .sites
            .rows
            .iter()
            .all(|site| site.path.contains("packages/v2"))
    );
    Ok(())
}

#[test]
fn export_resolution_distinguishes_unused_missing_and_strict_results() -> Result<()> {
    let project = project()?;
    let unused = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "KnownUnused",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        unused.target.resolution,
        TargetResolution::Resolved
    ));
    assert!(unused.components.rows.is_empty());

    let missing = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Typo",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        missing.target.resolution,
        TargetResolution::MissingExport
    ));
    assert!(
        project
            .list_package_export_impact(
                "@fixture/ui",
                "1.0.0",
                "./controls",
                "Typo",
                None,
                true,
                Pagination::default(),
            )
            .is_err()
    );

    assert!(
        project
            .list_package_export_impact(
                "@fixture/ui",
                "1.0.0",
                "./controls",
                "Button",
                None,
                true,
                Pagination::default(),
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn export_lookup_lists_package_versions_subpaths_aliases_and_workspace_definitions() -> Result<()> {
    let project = project()?;
    let package_candidates = project.list_component_export_candidates(
        Some("@fixture/ui"),
        None,
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(package_candidates.total_rows, 3);
    let versions: BTreeSet<_> = package_candidates
        .rows
        .iter()
        .filter_map(|candidate| candidate.version.as_deref())
        .collect();
    assert_eq!(versions, BTreeSet::from(["1.0.0", "2.0.0"]));
    assert!(
        package_candidates
            .rows
            .iter()
            .any(|candidate| candidate.subpath == "./nested")
    );

    let workspace = project.lookup_workspace("packages/v1")?.id;
    let workspace_candidates = project.list_component_export_candidates(
        None,
        Some(&workspace),
        "PublicButton",
        Pagination::default(),
    )?;
    assert_eq!(workspace_candidates.total_rows, 1);
    assert_eq!(
        workspace_candidates.rows[0].defining_selector.as_deref(),
        Some("packages/v1/button.tsx#Button")
    );
    Ok(())
}

#[test]
fn export_lookup_resolves_star_exports_from_installed_manifests() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/package-export-candidate-star"
    ))?;

    let package_candidates = project.list_component_export_candidates(
        Some("@fixture/ui"),
        None,
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(package_candidates.total_rows, 1);
    assert_eq!(package_candidates.rows[0].version.as_deref(), Some("1.2.3"));
    assert_eq!(
        package_candidates.rows[0].defining_selector.as_deref(),
        Some("node_modules/@fixture/ui/button.js#Button")
    );

    let workspace = project.lookup_workspace("packages/ui")?.id;
    let workspace_candidates = project.list_component_export_candidates(
        None,
        Some(&workspace),
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(workspace_candidates.total_rows, 1);
    assert_eq!(
        workspace_candidates.rows[0].defining_selector.as_deref(),
        Some("packages/ui/button.js#Button")
    );

    let impact = project.list_package_export_impact(
        "@fixture/ui",
        "1.2.3",
        ".",
        "Button",
        None,
        true,
        Pagination::default(),
    )?;
    assert!(matches!(
        impact.target.resolution,
        TargetResolution::Resolved
    ));
    Ok(())
}

#[test]
fn export_impact_isolates_bindings_with_different_versions_in_one_file() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact-sites"
    ))?;
    let report = |version| {
        project.list_package_export_impact(
            "@fixture/ui",
            version,
            "./controls",
            "Button",
            None,
            true,
            Pagination::default(),
        )
    };
    let first = report("1.0.0")?;
    assert_eq!(first.sites.total_rows, 5);
    assert!(first.sites.rows.iter().all(|site| {
        site.path == "mixed.tsx"
            && matches!(site.local_name.as_str(), "OldButton" | "Button" | "Wrapper")
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "mixed.tsx" && site.local_name == "OldUI" && site.imported == "Button"
    }));
    let second = report("2.0.0")?;
    assert_eq!(second.sites.total_rows, 2);
    assert!(second.sites.rows.iter().all(|site| {
        site.path == "mixed.tsx" && site.local_name == "NewButton" && site.degree == 1
    }));
    assert!(second.trace_sites.rows.iter().any(|site| {
        site.path == "mixed.tsx" && site.local_name == "NewUI" && site.imported == "NewButton"
    }));
    Ok(())
}

#[test]
fn export_impact_keeps_distinct_spreads_and_wrapper_sites() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact-sites"
    ))?;
    let report = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        Some("size"),
        true,
        Pagination::default(),
    )?;
    assert_eq!(report.sites.total_rows, 4);
    assert_eq!(report.components.total_rows, 2);
    assert!(report.components.rows.iter().all(|component| {
        component.degree == 1 && matches!(component.evidence, query::ImpactEvidence::ExplicitProp)
    }));
    assert!(report.sites.rows.iter().any(|site| {
        site.binding == "Mixed"
            && site.local_name == "OldButton"
            && site.degree == 1
            && matches!(site.evidence, query::ImpactEvidence::PossibleSpread)
    }));
    assert!(report.sites.rows.iter().any(|site| {
        site.binding == "Mixed"
            && site.local_name == "Wrapper"
            && site.degree == 2
            && matches!(site.evidence, query::ImpactEvidence::Downstream)
    }));
    let spans: BTreeSet<_> = report
        .sites
        .rows
        .iter()
        .map(|site| {
            (
                &site.path,
                site.span.start.line,
                site.span.start.column,
                site.span.end.line,
                site.span.end.column,
            )
        })
        .collect();
    assert_eq!(spans.len(), report.sites.total_rows);
    Ok(())
}

#[test]
fn export_impact_sites_include_attributes_in_source_order() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"dependencies":{"@fixture/ui":"1.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"version":"1.0.0","main":"./index.js"}"#,
            ),
            (
                "node_modules/@fixture/ui/index.js",
                "export function Button() { return null; }",
            ),
            (
                "app.tsx",
                r#"import {Button} from '@fixture/ui'

const rest = {}

export function App() {
  return <Button disabled variant="primary" size={'small'} onClick={() => {}} {...rest} />
}

export function Page() {
  return <App count={3} />
}
"#,
            ),
        ],
    )?;
    let project = Project::open(root.path())?;
    let report = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        ".",
        "Button",
        None,
        true,
        Pagination::default(),
    )?;
    let sites = serde_json::to_value(&report.sites.rows)?;
    assert_eq!(
        sites[0]["attributes"],
        serde_json::json!([
            {
                "name": "disabled",
                "value": true,
                "span": {"start": {"line": 6, "column": 18}, "end": {"line": 6, "column": 26}}
            },
            {
                "name": "variant",
                "value": "primary",
                "span": {"start": {"line": 6, "column": 27}, "end": {"line": 6, "column": 44}}
            },
            {
                "name": "size",
                "value": {"expression": "'small'", "literal": {"kind": "string", "value": "small"}},
                "span": {"start": {"line": 6, "column": 45}, "end": {"line": 6, "column": 59}}
            },
            {
                "name": "onClick",
                "value": {"expression": "() => {}"},
                "span": {"start": {"line": 6, "column": 60}, "end": {"line": 6, "column": 78}}
            },
            {
                "spread": "rest",
                "span": {"start": {"line": 6, "column": 79}, "end": {"line": 6, "column": 88}}
            }
        ])
    );
    assert_eq!(sites[1]["binding"], "Page");
    assert_eq!(
        sites[1]["attributes"],
        serde_json::json!([{
            "name": "count",
            "value": {"expression": "3", "literal": {"kind": "number", "value": 3}},
            "span": {"start": {"line": 10, "column": 15}, "end": {"line": 10, "column": 24}}
        }])
    );
    Ok(())
}

fn jsx_site_project(root: &Path) -> Result<Project> {
    fs::create_dir(root.join(".git"))?;
    write_files(
        root,
        &[
            (
                "package.json",
                r#"{"dependencies":{"@fixture/ui":"1.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"version":"1.0.0","exports":"./index.js"}"#,
            ),
            (
                "node_modules/@fixture/ui/index.js",
                "export function ActionList() { return null; }\n\
                 ActionList.Item = function Item() { return null; };\n\
                 export function Avatar() { return null; }\n\
                 export function Button() { return null; }\n",
            ),
            (
                "compound.tsx",
                r#"import { ActionList } from "@fixture/ui";
import * as UI from "@fixture/ui";

export function A() {
  return (
    <ActionList>
      <ActionList.Item variant="danger" />
      <UI.ActionList.Item />
    </ActionList>
  );
}
"#,
            ),
            (
                "outside.tsx",
                r#"import { useMemo } from "react";
import { Avatar, Button } from "@fixture/ui";

const el = <Button variant="invisible" />;

const items = [{ leadingVisual: () => <Avatar src="a.png" /> }];

export function List() {
  const content = useMemo(() => <Button>Hi</Button>, []);
  return content;
}

console.log(<Button />);

export function Card() {
  return <Button />;
}
"#,
            ),
        ],
    )?;
    Project::open(root)
}

fn export_impact(
    project: &Project,
    imported: &str,
    prop: Option<&str>,
) -> Result<query::PackageExportImpactAnalysis> {
    project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        ".",
        imported,
        prop,
        false,
        Pagination::default(),
    )
}

#[test]
fn export_impact_reports_compound_member_sites() -> Result<()> {
    let root = tempfile::tempdir()?;
    let project = jsx_site_project(root.path())?;

    let report = export_impact(&project, "ActionList", None)?;
    let sites: Vec<_> = report
        .sites
        .rows
        .iter()
        .map(|site| {
            (
                site.local_name.as_str(),
                site.tag_name.as_str(),
                site.span.start.line,
                site.span.start.column,
            )
        })
        .collect();
    assert_eq!(
        sites,
        [
            ("ActionList", "ActionList", 6, 5),
            ("ActionList", "ActionList.Item", 7, 7),
            ("ActionList", "UI.ActionList.Item", 8, 7),
        ]
    );
    assert!(
        report
            .sites
            .rows
            .iter()
            .all(|site| matches!(site.evidence, query::ImpactEvidence::DirectRender))
    );

    // Props on a member belong to the member, not the export.
    let report = export_impact(&project, "ActionList", Some("variant"))?;
    assert_eq!(report.sites.total_rows, 0);

    let members = project.list_component_impact(
        "ActionList.Item",
        Some("@fixture/ui"),
        None,
        Pagination::default(),
    )?;
    assert_eq!(members.page.total_rows, 1);
    let row = &members.page.rows[0];
    assert_eq!((row.binding.as_str(), row.span.start.line), ("A", 7));
    assert!(matches!(row.evidence, query::ImpactEvidence::DirectRender));

    let members = project.list_component_impact(
        "ActionList.Item",
        Some("@fixture/ui"),
        Some("variant"),
        Pagination::default(),
    )?;
    assert_eq!(members.page.total_rows, 1);
    assert!(matches!(
        members.page.rows[0].evidence,
        query::ImpactEvidence::ExplicitProp
    ));
    Ok(())
}

#[test]
fn export_impact_reports_sites_outside_components() -> Result<()> {
    let root = tempfile::tempdir()?;
    let project = jsx_site_project(root.path())?;

    let report = export_impact(&project, "Button", None)?;
    let mut sites: Vec<_> = report
        .sites
        .rows
        .iter()
        .map(|site| {
            (
                site.binding.as_str(),
                site.span.start.line,
                site.span.start.column,
                matches!(site.evidence, query::ImpactEvidence::OutsideComponent),
            )
        })
        .collect();
    sites.sort_unstable();
    assert_eq!(
        sites,
        [
            ("", 13, 13, true),
            ("Card", 16, 10, false),
            ("List", 9, 33, true),
            ("el", 4, 12, true),
        ]
    );

    let report = export_impact(&project, "Avatar", None)?;
    assert_eq!(report.sites.total_rows, 1);
    let site = &report.sites.rows[0];
    assert_eq!(
        (
            site.binding.as_str(),
            site.span.start.line,
            site.span.start.column
        ),
        ("items", 6, 39)
    );
    assert!(matches!(
        site.evidence,
        query::ImpactEvidence::OutsideComponent
    ));

    let impact = project.list_component_impact(
        "Button",
        Some("@fixture/ui"),
        Some("variant"),
        Pagination::default(),
    )?;
    assert_eq!(impact.page.total_rows, 1);
    let row = &impact.page.rows[0];
    assert_eq!(row.binding, "el");
    assert!(matches!(
        row.evidence,
        query::ImpactEvidence::OutsideComponent
    ));
    Ok(())
}

fn impact_rows(project: &Project, component: &str) -> Result<Vec<(String, usize, usize, bool)>> {
    let impact = project.list_component_impact(
        component,
        Some("@fixture/ui"),
        None,
        Pagination::default(),
    )?;
    Ok(impact
        .page
        .rows
        .into_iter()
        .map(|row| {
            (
                row.binding,
                row.degree,
                row.span.start.line,
                matches!(row.evidence, query::ImpactEvidence::OutsideComponent),
            )
        })
        .collect())
}

#[test]
fn outside_sites_stay_direct_and_per_site() -> Result<()> {
    let root = tempfile::tempdir()?;
    let project = jsx_site_project(root.path())?;
    write_files(
        root.path(),
        &[(
            "edge.tsx",
            r#"import { Avatar } from "@fixture/ui";

namespace Stories {
  export const example = <Avatar />;
}

export function Panel({ icon = <Avatar size="small" /> }) {
  return <Avatar />;
}

const panel = <Panel />;
"#,
        )],
    )?;

    // `panel` renders `Panel` outside a component, so it is not followed.
    assert_eq!(
        impact_rows(&project, "Avatar")?,
        [
            ("Panel".to_owned(), 1, 7, false),
            ("Stories".to_owned(), 1, 4, true),
            ("items".to_owned(), 1, 6, true),
        ]
    );

    let report = export_impact(&project, "Avatar", None)?;
    let mut sites: Vec<_> = report
        .sites
        .rows
        .iter()
        .map(|site| {
            (
                site.binding.as_str(),
                site.degree,
                site.span.start.line,
                matches!(site.evidence, query::ImpactEvidence::OutsideComponent),
            )
        })
        .collect();
    sites.sort_unstable();
    assert_eq!(
        sites,
        [
            ("Panel", 1, 7, false),
            ("Panel", 1, 8, false),
            ("Stories", 1, 4, true),
            ("items", 1, 6, true),
        ]
    );

    let traced = project.list_component_impact_with_filter(
        "Avatar",
        Some("@fixture/ui"),
        Some(query::ComponentPropFilter::Value {
            prop: "size",
            value: "small",
        }),
        Pagination::default(),
    )?;
    let bindings: Vec<_> = traced
        .page
        .rows
        .iter()
        .map(|row| (row.binding.as_str(), row.degree))
        .collect();
    assert_eq!(bindings, [("Panel", 1)]);
    Ok(())
}

#[test]
fn outside_sites_do_not_expand_through_merged_namespaces() -> Result<()> {
    let root = tempfile::tempdir()?;
    let project = jsx_site_project(root.path())?;
    write_files(
        root.path(),
        &[(
            "edge.tsx",
            r#"import { Avatar } from "@fixture/ui";

export function Box() {
  return <div />;
}

namespace Box {
  export const example = <Avatar size="small" />;
}

export function App() {
  return <Box />;
}
"#,
        )],
    )?;

    // `Box` only renders `Avatar` outside its body, so `App` is not affected.
    assert_eq!(
        impact_rows(&project, "Avatar")?,
        [
            ("Box".to_owned(), 1, 8, true),
            ("items".to_owned(), 1, 6, true),
        ]
    );

    let report = export_impact(&project, "Avatar", None)?;
    let mut sites: Vec<_> = report
        .sites
        .rows
        .iter()
        .map(|site| (site.binding.as_str(), site.degree, site.span.start.line))
        .collect();
    sites.sort_unstable();
    assert_eq!(sites, [("Box", 1, 8), ("items", 1, 6)]);

    let traced = project.list_component_impact_with_filter(
        "Avatar",
        Some("@fixture/ui"),
        Some(query::ComponentPropFilter::Value {
            prop: "size",
            value: "small",
        }),
        Pagination::default(),
    )?;
    let bindings: Vec<_> = traced
        .page
        .rows
        .iter()
        .map(|row| (row.binding.as_str(), row.degree))
        .collect();
    assert_eq!(bindings, [("Box", 1)]);
    Ok(())
}

#[test]
fn member_sites_do_not_load_installed_root_styles() -> Result<()> {
    let root = tempfile::tempdir()?;
    fs::create_dir(root.path().join(".git"))?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"dependencies":{"@fixture/ui":"1.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"version":"1.0.0","type":"module","exports":"./index.js"}"#,
            ),
            (
                "node_modules/@fixture/ui/index.js",
                r#"export { ActionList } from "./ActionList.jsx";"#,
            ),
            (
                "node_modules/@fixture/ui/ActionList.jsx",
                r#"import styles from "./ActionList.module.css";

export function ActionList({ className }) {
  return <ul className={`${styles.root} ${className}`} />;
}
ActionList.Item = function Item() { return <li />; };
"#,
            ),
            (
                "node_modules/@fixture/ui/ActionList.module.css",
                ".root { color: red; }\n",
            ),
            (
                "App.tsx",
                r#"import { ActionList } from "@fixture/ui";

export function App() {
  return <ActionList.Item />;
}
"#,
            ),
        ],
    )?;
    let project = Project::open(root.path())?;
    let analysis = project.list_style_impact(
        "node_modules/@fixture/ui/ActionList.module.css",
        ".root",
        None,
        Pagination::default(),
    )?;
    assert_eq!(analysis.page.total_rows, 0);

    fs::write(
        root.path().join("App.tsx"),
        "import { ActionList } from \"@fixture/ui\";\n\nexport function App() {\n  return <ActionList />;\n}\n",
    )?;
    let project = Project::open(root.path())?;
    let analysis = project.list_style_impact(
        "node_modules/@fixture/ui/ActionList.module.css",
        ".root",
        None,
        Pagination::default(),
    )?;
    assert_ne!(analysis.page.total_rows, 0);
    Ok(())
}
