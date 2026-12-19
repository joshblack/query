use std::{fs, path::Path};

use anyhow::Result;
use query::{PackageUsage, Project};
use serde_json::{Value, json};

fn write_files(root: &Path, files: &[(&str, &str)]) -> Result<()> {
    for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, contents)?;
    }
    Ok(())
}

fn imports(usage: &PackageUsage) -> Vec<Value> {
    usage
        .imports
        .iter()
        .map(|import| {
            json!([
                import.path,
                import.package,
                import.version,
                import.subpath,
                import.imported,
                import.local_name,
                import.import_kind,
                import.span.start.line,
            ])
        })
        .collect()
}

fn sites(usage: &PackageUsage) -> Vec<Value> {
    usage
        .sites
        .iter()
        .map(|site| {
            json!([
                site.path,
                site.binding,
                site.package,
                site.version,
                site.imported,
                site.local_name,
                site.tag_name,
                site.evidence,
                site.span.start.line,
                site.attributes.len(),
            ])
        })
        .collect()
}

#[test]
fn lists_imports_and_sites_of_matching_packages_in_one_pass() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"name":"root","workspaces":["packages/*"]}"#,
            ),
            (
                "package-lock.json",
                r#"{
                    "name": "root",
                    "lockfileVersion": 3,
                    "packages": {
                        "": {"name": "root", "workspaces": ["packages/*"]},
                        "node_modules/@fixture/ui": {"version": "1.2.0"},
                        "node_modules/@fixture/icons": {"version": "3.0.1"},
                        "node_modules/@acme/tokens": {"version": "5.0.0"},
                        "node_modules/@fixture/shared": {"resolved": "packages/shared", "link": true},
                        "packages/app": {
                            "dependencies": {
                                "@fixture/ui": "^1.0.0",
                                "@fixture/icons": "^3.0.0",
                                "@fixture/shared": "*",
                                "@acme/tokens": "^5.0.0"
                            }
                        },
                        "packages/shared": {"version": "0.4.0"}
                    }
                }"#,
            ),
            (
                "packages/app/package.json",
                r#"{
                    "name": "app",
                    "dependencies": {
                        "@fixture/ui": "^1.0.0",
                        "@fixture/icons": "^3.0.0",
                        "@fixture/shared": "*",
                        "@acme/tokens": "^5.0.0"
                    }
                }"#,
            ),
            (
                "packages/shared/package.json",
                r#"{"name":"@fixture/shared","version":"0.4.0"}"#,
            ),
            (
                "packages/app/src/app.tsx",
                r#"import {ActionList, Button as LocalButton, type ButtonProps} from '@fixture/ui'
import type {Theme} from '@fixture/ui/theme'
import * as Icons from '@fixture/icons'
import {Card} from '@fixture/shared'
import {color} from '@acme/tokens'
import {useState} from 'react'

export function App(props: ButtonProps) {
  const [open] = useState(false)
  return (
    <Card>
      <LocalButton variant="primary" {...props} />
      <ActionList.Item />
      <Icons.CheckIcon size={16} />
    </Card>
  )
}

export const items = [<LocalButton key="outside" />]
"#,
            ),
            (
                "packages/app/src/broken.tsx",
                "import {Button} from '@fixture/ui'\n<",
            ),
        ],
    )?;
    let project = Project::open(root.path())?;
    let usage = project.list_package_usage(&["@fixture/*"])?;

    let path = "packages/app/src/app.tsx";
    assert_eq!(
        imports(&usage),
        [
            json!([
                path,
                "@fixture/ui",
                "1.2.0",
                ".",
                "ActionList",
                "ActionList",
                "value",
                1
            ]),
            json!([
                path,
                "@fixture/ui",
                "1.2.0",
                ".",
                "Button",
                "LocalButton",
                "value",
                1
            ]),
            json!([
                path,
                "@fixture/ui",
                "1.2.0",
                ".",
                "ButtonProps",
                "ButtonProps",
                "type",
                1
            ]),
            json!([
                path,
                "@fixture/ui",
                "1.2.0",
                "./theme",
                "Theme",
                "Theme",
                "type",
                2
            ]),
            json!([
                path,
                "@fixture/icons",
                "3.0.1",
                ".",
                "*",
                "Icons",
                "value",
                3
            ]),
            json!([
                path,
                "@fixture/shared",
                "0.4.0",
                ".",
                "Card",
                "Card",
                "value",
                4
            ]),
        ]
    );
    assert_eq!(
        sites(&usage),
        [
            json!([
                path,
                "App",
                "@fixture/shared",
                "0.4.0",
                "Card",
                "Card",
                "Card",
                "direct-render",
                11,
                0
            ]),
            json!([
                path,
                "App",
                "@fixture/ui",
                "1.2.0",
                "Button",
                "LocalButton",
                "LocalButton",
                "direct-render",
                12,
                2
            ]),
            json!([
                path,
                "App",
                "@fixture/ui",
                "1.2.0",
                "ActionList",
                "ActionList",
                "ActionList.Item",
                "direct-render",
                13,
                0
            ]),
            json!([
                path,
                "App",
                "@fixture/icons",
                "3.0.1",
                "CheckIcon",
                "CheckIcon",
                "Icons.CheckIcon",
                "direct-render",
                14,
                1
            ]),
            json!([
                path,
                "items",
                "@fixture/ui",
                "1.2.0",
                "Button",
                "LocalButton",
                "LocalButton",
                "outside-component",
                19,
                1
            ]),
        ]
    );
    assert_eq!(usage.diagnostics.len(), 1);
    assert!(usage.diagnostics[0].contains("packages/app/src/broken.tsx"));

    let exact = project.list_package_usage(&["@acme/tokens"])?;
    assert_eq!(
        imports(&exact),
        [json!([
            path,
            "@acme/tokens",
            "5.0.0",
            ".",
            "color",
            "color",
            "value",
            5
        ])]
    );
    assert!(exact.sites.is_empty());
    Ok(())
}

#[test]
fn prefers_installed_versions_nearest_to_the_module() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            (
                "package.json",
                r#"{"workspaces":["packages/*"],"dependencies":{"@fixture/ui":"^1.0.0"}}"#,
            ),
            ("packages/v1/package.json", r#"{"name":"v1"}"#),
            (
                "packages/v2/package.json",
                r#"{"name":"v2","dependencies":{"@fixture/ui":"^2.0.0"}}"#,
            ),
            (
                "node_modules/@fixture/ui/package.json",
                r#"{"name":"@fixture/ui","version":"1.0.0"}"#,
            ),
            (
                "packages/v2/node_modules/@fixture/ui/package.json",
                r#"{"name":"@fixture/ui","version":"2.0.0"}"#,
            ),
            ("packages/v1/a.ts", "import {a} from '@fixture/ui'"),
            ("packages/v2/b.ts", "import {b} from '@fixture/ui'"),
            ("packages/v2/nested/c.ts", "import {c} from '@fixture/ui'"),
            ("packages/v2/d.ts", "import {d} from '@other/ui'"),
        ],
    )?;
    let usage = Project::open(root.path())?.list_package_usage(&["@fixture/ui"])?;
    let versions: Vec<_> = usage
        .imports
        .iter()
        .map(|import| (import.path.as_str(), import.version.as_deref()))
        .collect();
    assert_eq!(
        versions,
        [
            ("packages/v1/a.ts", Some("1.0.0")),
            ("packages/v2/b.ts", Some("2.0.0")),
            ("packages/v2/nested/c.ts", Some("2.0.0")),
        ]
    );
    Ok(())
}

#[test]
fn resolves_unlocked_workspace_dependencies_to_the_workspace_version() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            ("package.json", r#"{"workspaces":["packages/*"]}"#),
            (
                "packages/shared/package.json",
                r#"{"name":"@fixture/shared","version":"0.4.0"}"#,
            ),
            (
                "packages/star/package.json",
                r#"{"name":"star","dependencies":{"@fixture/shared":"*","@fixture/ext":"^2.0.0"}}"#,
            ),
            (
                "packages/protocol/package.json",
                r#"{"name":"protocol","dependencies":{"@fixture/shared":"workspace:*"}}"#,
            ),
            (
                "packages/other/package.json",
                r#"{"name":"other","dependencies":{"@fixture/shared":"^2.0.0","@fixture/beta":"^1.0.0"}}"#,
            ),
            ("packages/other/c.ts", "import {c} from '@fixture/shared'"),
            (
                "packages/beta/package.json",
                r#"{"name":"@fixture/beta","version":"1.1.0-beta.0"}"#,
            ),
            ("packages/other/d.ts", "import {d} from '@fixture/beta'"),
            (
                "packages/star/a.ts",
                "import {a} from '@fixture/shared'\nimport {e} from '@fixture/ext'",
            ),
            (
                "packages/protocol/b.ts",
                "import {b} from '@fixture/shared'",
            ),
        ],
    )?;
    let usage = Project::open(root.path())?.list_package_usage(&["@fixture/*"])?;
    let versions: Vec<_> = usage
        .imports
        .iter()
        .map(|import| {
            (
                import.path.as_str(),
                import.package.as_str(),
                import.version.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        versions,
        [
            ("packages/other/c.ts", "@fixture/shared", Some("^2.0.0")),
            ("packages/other/d.ts", "@fixture/beta", Some("^1.0.0")),
            ("packages/protocol/b.ts", "@fixture/shared", Some("0.4.0")),
            ("packages/star/a.ts", "@fixture/shared", Some("0.4.0")),
            ("packages/star/a.ts", "@fixture/ext", Some("^2.0.0")),
        ]
    );
    Ok(())
}

#[test]
fn finds_specifiers_written_with_string_escapes() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(
        root.path(),
        &[
            ("package.json", "{}"),
            (
                "unicode.tsx",
                "import {Button} from '\\u0040fixture/ui'\nexport const a = <Button />",
            ),
            ("hex.ts", "import {b} from '\\x40fixture/ui'"),
        ],
    )?;
    let usage = Project::open(root.path())?.list_package_usage(&["@fixture/*"])?;
    let found: Vec<_> = usage
        .imports
        .iter()
        .map(|import| (import.path.as_str(), import.package.as_str()))
        .collect();
    assert_eq!(
        found,
        [("hex.ts", "@fixture/ui"), ("unicode.tsx", "@fixture/ui")]
    );
    assert_eq!(usage.sites.len(), 1);
    Ok(())
}

#[test]
fn rejects_missing_or_invalid_package_patterns() -> Result<()> {
    let root = tempfile::tempdir()?;
    write_files(root.path(), &[("package.json", "{}")])?;
    let project = Project::open(root.path())?;
    let none: [&str; 0] = [];
    assert!(project.list_package_usage(&none).is_err());
    assert!(project.list_package_usage(&[""]).is_err());
    assert!(project.list_package_usage(&["@fixture/[ui"]).is_err());
    Ok(())
}
