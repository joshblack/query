use std::{fs, path::Path};

use anyhow::{Context, Result, ensure};
use query::{Export, Pagination};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(
    tag = "query",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Request {
    ListComponents(ModuleArgs),
    ListDependencies(ModuleArgs),
    ListExports(ModuleArgs),
    ListImports(ModuleArgs),
    ListProjectComponents(ProjectArgs),
    ListComponentDependencies(ComponentArgs),
    ComponentPath(ComponentPathArgs),
    ListComponentImpact(ComponentImpactArgs),
    Props(ComponentArgs),
    Render(ComponentArgs),
    ListWorkspaces(ProjectArgs),
    ListPackages(ProjectArgs),
    ListWorkspaceDependencies(WorkspaceArgs),
    ListWorkspaceEntrypoints(WorkspaceArgs),
    ListWorkspaceModules(WorkspaceArgs),
    ListWorkspaceComponents(WorkspaceArgs),
    ListWorkspacePackages(WorkspaceArgs),
    ListWorkspaceEntrypointExports(EntrypointArgs),
    ListPackageDependents(PackageArgs),
    ListPackageEntrypoints(PackageArgs),
    ListPackageEntrypointExports(PackageEntrypointArgs),
    ListPackageImportDependents(PackageImportArgs),
    ListUsedPackageEntrypoints(PackageArgs),
    ListUsedPackageExports(UsedPackageExportArgs),
    ListPackageExportDependents(PackageImportArgs),
    ListStyleSelectors(StyleSelectorArgs),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StyleSelectorArgs {
    selector: Option<String>,
    #[serde(default)]
    contains: bool,
    path: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectArgs {
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleArgs {
    module: String,
    #[serde(rename = "maxDepth")]
    max_depth: Option<usize>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentArgs {
    component: String,
    #[serde(rename = "maxDepth")]
    max_depth: Option<usize>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentImpactArgs {
    component: String,
    package: Option<String>,
    prop: Option<String>,
}

/// Selectors use the same syntax as `Project::component_path`: `path#binding`
/// for a fixture module, or `package#export` for an external import.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentPathArgs {
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceArgs {
    workspace: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntrypointArgs {
    entrypoint: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageArgs {
    package: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageEntrypointArgs {
    package: String,
    version: String,
    subpath: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsedPackageExportArgs {
    package: String,
    version: String,
    subpath: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageImportArgs {
    package: String,
    version: String,
    subpath: String,
    imported: String,
}

impl Request {
    fn validate(self, case: &Path) -> Result<()> {
        match self {
            Self::ListWorkspaces(_) | Self::ListPackages(_) | Self::ListProjectComponents(_) => {
                Ok(())
            }
            Self::ListComponentImpact(args) => {
                ensure!(!args.component.is_empty(), "expected a component name");
                Ok(())
            }
            Self::ListStyleSelectors(args) => {
                ensure!(
                    args.selector
                        .as_deref()
                        .is_none_or(|selector| !selector.trim().is_empty()),
                    "expected a selector"
                );
                ensure!(
                    args.path.as_deref().is_none_or(is_relative_path),
                    "expected a relative path"
                );
                Ok(())
            }
            Self::ListComponents(args)
            | Self::ListDependencies(args)
            | Self::ListExports(args)
            | Self::ListImports(args) => validate_module(case, &args.module),
            Self::ListComponentDependencies(args) if !args.component.contains('#') => {
                validate_module(case, &args.component)
            }
            Self::ListComponentDependencies(args) | Self::Props(args) | Self::Render(args) => {
                let (module, _) = args
                    .component
                    .rsplit_once('#')
                    .filter(|(_, binding)| !binding.is_empty())
                    .with_context(|| format!("expected @path#binding, got {:?}", args.component))?;
                validate_module(case, module)
            }
            Self::ComponentPath(args) => {
                let (from, _) = selector(&args.from)?;
                ensure!(
                    is_relative_path(from),
                    "expected path#binding, got {:?}",
                    args.from
                );
                fixture_file(case, &case.join(from))?;
                let (to, _) = selector(&args.to)?;
                if is_relative_path(to) && case.join(to).is_file() {
                    fixture_file(case, &case.join(to))?;
                }
                Ok(())
            }
            Self::ListWorkspaceDependencies(args)
            | Self::ListWorkspaceEntrypoints(args)
            | Self::ListWorkspaceModules(args)
            | Self::ListWorkspaceComponents(args)
            | Self::ListWorkspacePackages(args) => validate_workspace(case, &args.workspace),
            Self::ListWorkspaceEntrypointExports(args) => {
                let (workspace, _) = args
                    .entrypoint
                    .split_once('#')
                    .filter(|(_, subpath)| is_public_subpath(subpath))
                    .with_context(|| {
                        format!("expected @workspace#subpath, got {:?}", args.entrypoint)
                    })?;
                validate_workspace(case, workspace)
            }
            Self::ListPackageDependents(args)
            | Self::ListPackageEntrypoints(args)
            | Self::ListUsedPackageEntrypoints(args) => {
                validate_package(&args.package, &args.version)
            }
            Self::ListPackageEntrypointExports(args) => {
                validate_package(&args.package, &args.version)?;
                ensure!(
                    is_public_subpath(&args.subpath),
                    "expected a public subpath"
                );
                Ok(())
            }
            Self::ListUsedPackageExports(args) => {
                validate_package(&args.package, &args.version)?;
                ensure!(
                    args.subpath.as_deref().is_none_or(is_public_subpath),
                    "expected a public subpath"
                );
                Ok(())
            }
            Self::ListPackageImportDependents(args) | Self::ListPackageExportDependents(args) => {
                validate_package(&args.package, &args.version)?;
                ensure!(
                    is_public_subpath(&args.subpath),
                    "expected a public subpath"
                );
                ensure!(!args.imported.is_empty(), "expected an imported binding");
                Ok(())
            }
        }
    }
}

fn is_relative_path(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['#', '\\', ':']))
}

fn is_public_subpath(subpath: &str) -> bool {
    subpath == "." || subpath.strip_prefix("./").is_some_and(is_relative_path)
}

fn selector(text: &str) -> Result<(&str, &str)> {
    text.rsplit_once('#')
        .filter(|(module, binding)| !module.is_empty() && !binding.is_empty())
        .with_context(|| format!("expected a selector followed by #binding, got {text:?}"))
}

fn validate_module(case: &Path, selector: &str) -> Result<()> {
    let path = selector
        .strip_prefix('@')
        .filter(|path| is_relative_path(path))
        .with_context(|| format!("expected @path, got {selector:?}"))?;
    fixture_file(case, &case.join(path))?;
    Ok(())
}

fn validate_workspace(case: &Path, selector: &str) -> Result<()> {
    let path = selector
        .strip_prefix('@')
        .filter(|path| *path == "." || is_relative_path(path))
        .with_context(|| format!("expected @workspace, got {selector:?}"))?;
    let manifest = fixture_file(case, &case.join(path).join("package.json"))?;
    let _: serde_json::Map<String, Value> = read_json(&manifest)?;
    Ok(())
}

fn fixture_file(case: &Path, path: &Path) -> Result<std::path::PathBuf> {
    let resolved = path
        .canonicalize()
        .with_context(|| format!("resolve {}", path.display()))?;
    ensure!(
        resolved.is_file() && resolved.starts_with(case),
        "{} is not a file inside {}",
        path.display(),
        case.display()
    );
    Ok(resolved)
}

fn validate_package(package: &str, version: &str) -> Result<()> {
    ensure!(!package.trim().is_empty(), "expected a package name");
    ensure!(!version.trim().is_empty(), "expected a package version");
    Ok(())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let contents = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&contents).with_context(|| format!("parse {}", path.display()))
}

fn validate_fixture(case: &Path) -> Result<()> {
    let case = case.canonicalize()?;
    let request: Request = read_json(&case.join("query.json"))?;
    let props = matches!(request, Request::Props(_));
    let path = matches!(request, Request::ComponentPath(_));
    request.validate(&case)?;

    let output: Value = read_json(&case.join("output.json"))?;
    if output.is_array() || props && output.get("props").is_some() || path && output.is_null() {
        return Ok(());
    }
    let error = output
        .as_object()
        .filter(|output| output.len() == 1)
        .and_then(|output| output.get("error"))
        .and_then(Value::as_array)
        .context("expected output.json to contain rows or an error array")?;
    ensure!(
        !error.is_empty()
            && error
                .iter()
                .all(|text| text.as_str().is_some_and(|text| !text.is_empty())),
        "expected error must specify non-empty fragments"
    );
    Ok(())
}

fn fixture_cases() -> Result<Vec<fs::DirEntry>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut cases = fs::read_dir(&root)
        .with_context(|| format!("list {}", root.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    cases.retain(|entry| entry.path().is_dir());
    cases.sort_by_key(fs::DirEntry::file_name);
    ensure!(!cases.is_empty(), "no fixture cases in {}", root.display());
    Ok(cases)
}

#[test]
fn query_fixture_specs() -> Result<()> {
    let mut failures = Vec::new();
    for case in fixture_cases()? {
        if let Err(error) = validate_fixture(&case.path()) {
            failures.push(format!("{}: {error:#}", case.file_name().to_string_lossy()));
        }
    }
    ensure!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    Ok(())
}

#[test]
fn project_workspace_fixtures() -> Result<()> {
    assert_fixtures("project or workspace", |request| {
        matches!(
            request,
            Request::ListWorkspaces(_)
                | Request::ListPackages(_)
                | Request::ListWorkspaceDependencies(_)
                | Request::ListWorkspaceEntrypoints(_)
                | Request::ListWorkspaceModules(_)
                | Request::ListWorkspacePackages(_)
                | Request::ListWorkspaceEntrypointExports(_)
        )
    })
}

#[test]
fn component_render_fixtures() -> Result<()> {
    assert_fixtures("component or render", |request| {
        matches!(
            request,
            Request::ListComponents(_)
                | Request::ListProjectComponents(_)
                | Request::ListWorkspaceComponents(_)
                | Request::Render(_)
        )
    })
}

#[test]
fn component_props_fixtures() -> Result<()> {
    assert_fixtures("props", |request| matches!(request, Request::Props(_)))
}

#[test]
fn module_import_export_fixtures() -> Result<()> {
    assert_fixtures("module import or export", |request| {
        matches!(request, Request::ListImports(_) | Request::ListExports(_))
    })
}

#[test]
fn dependency_fixtures() -> Result<()> {
    assert_fixtures("dependency", |request| {
        matches!(
            request,
            Request::ListDependencies(_)
                | Request::ListComponentDependencies(_)
                | Request::ComponentPath(_)
                | Request::ListComponentImpact(_)
        )
    })
}

#[test]
fn package_fixtures() -> Result<()> {
    assert_fixtures("package", |request| {
        matches!(
            request,
            Request::ListPackageEntrypoints(_)
                | Request::ListPackageEntrypointExports(_)
                | Request::ListPackageDependents(_)
                | Request::ListPackageImportDependents(_)
                | Request::ListUsedPackageEntrypoints(_)
                | Request::ListUsedPackageExports(_)
                | Request::ListPackageExportDependents(_)
        )
    })
}

#[test]
fn style_fixtures() -> Result<()> {
    assert_fixtures("style", |request| {
        matches!(request, Request::ListStyleSelectors(_))
    })
}

#[test]
fn workspace_export_dependents() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-export-impact");
    let project = query::Project::open(root)?;
    let workspace = project.lookup_workspace("@fixture/tools")?.id;
    let entry = query::EntrypointId::new(workspace, ".");
    let alternate = query::EntrypointId::new(workspace, "./alternate");
    let module = project.module_id_for_path("packages/lib/source.ts")?;
    let all = Pagination::default();
    let paths = |result: query::ExportDependents| {
        result
            .page
            .rows
            .into_iter()
            .map(|row| row.path)
            .collect::<Vec<_>>()
    };

    assert_eq!(
        paths(project.list_module_export_dependents(&module, "format", all)?),
        [
            "packages/app/alternate.ts",
            "packages/app/barrel.ts",
            "packages/app/consumer.ts",
            "packages/app/direct.ts",
            "packages/app/shadow.ts",
            "packages/lib/index.ts",
            "packages/lib/internal.ts",
        ]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "formatValue", all)?),
        [
            "packages/app/barrel.ts",
            "packages/app/consumer.ts",
            "packages/app/direct.ts",
            "packages/app/shadow.ts",
        ]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(
            &alternate,
            "formatValue",
            all
        )?),
        ["packages/app/alternate.ts"]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "limit", all)?),
        ["packages/app/barrel.ts", "packages/app/consumer.ts"]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "default", all)?),
        ["packages/app/direct.ts"]
    );
    let types = project.list_workspace_entrypoint_export_dependents(
        &entry,
        "Options",
        Pagination::new(1, Some(1)),
    )?;
    assert_eq!(types.page.total_rows, 3);
    assert_eq!(paths(types), ["packages/app/consumer.ts"]);
    assert!(
        project
            .list_workspace_entrypoint_export_dependents(&entry, "format", all)
            .is_err()
    );
    Ok(())
}

#[test]
fn local_export_trace_handles_names_cycles_and_namespace_barrels() -> Result<()> {
    let root = tempfile::tempdir()?;
    for (path, source) in [
        (
            "package.json",
            r#"{"name":"fixture","exports":{".":"./index.ts","./alternate":"./index.ts"}}"#,
        ),
        (
            "index.ts",
            "export * from 'node:fs'; export * from './source'; export * from './cycle'; export { readFile } from 'node:fs'; export default undefined;",
        ),
        ("source.ts", "export const format = () => '';"),
        ("cycle.ts", "export * from 'fixture';"),
        (
            "alternate.ts",
            "import { format } from 'fixture/alternate'; format();",
        ),
        (
            "direct.ts",
            "import value, { format, readFile } from 'fixture'; format();",
        ),
        ("namespace.ts", "export * as tools from './source';"),
        (
            "namespace-user.ts",
            "import { tools as api } from './namespace'; api.format();",
        ),
        ("nested.ts", "export * as kit from './namespace';"),
        (
            "nested-user.ts",
            "import * as ns from './nested'; ns.kit.tools.format();",
        ),
        (
            "namespace-unrelated.ts",
            "import { tools } from './namespace'; tools.other();",
        ),
        ("other.ts", "export const format = 1;"),
        ("left.ts", "export { format } from './source';"),
        ("right.ts", "export { format } from './source';"),
        (
            "diamond.ts",
            "export * from './left'; export * from './right';",
        ),
        (
            "diamond-user.ts",
            "import { format } from './diamond'; format();",
        ),
        (
            "ambiguous.ts",
            "export * from './source'; export * from './other';",
        ),
        (
            "ambiguous-user.ts",
            "import * as ns from './ambiguous'; ns.format();",
        ),
        ("broken.ts", "import { format } from 'fixture'; const ="),
    ] {
        fs::write(root.path().join(path), source)?;
    }
    let project = query::Project::open(root.path())?;
    let all = Pagination::default();
    let entry = query::EntrypointId::new(project.lookup_workspace(".")?.id, ".");
    let source = project.module_id_for_path("source.ts")?;
    let ambiguous = project.module_id_for_path("ambiguous.ts")?;
    let paths = |result: query::ExportDependents| {
        result
            .page
            .rows
            .into_iter()
            .map(|row| row.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "default", all)?),
        ["direct.ts"]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "readFile", all)?),
        ["cycle.ts", "direct.ts"]
    );
    assert_eq!(
        paths(project.list_workspace_entrypoint_export_dependents(&entry, "format", all)?),
        ["cycle.ts", "direct.ts"]
    );
    let result = project.list_module_export_dependents(&source, "format", all)?;
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].contains("broken.ts"));
    let modules = paths(result);
    for path in [
        "namespace.ts",
        "namespace-user.ts",
        "nested.ts",
        "nested-user.ts",
        "diamond-user.ts",
    ] {
        assert!(modules.iter().any(|module| module == path), "{modules:?}");
    }
    for path in ["namespace-unrelated.ts", "ambiguous-user.ts"] {
        assert!(!modules.iter().any(|module| module == path), "{modules:?}");
    }
    assert!(
        project
            .list_module_export_dependents(&ambiguous, "format", all)
            .is_err()
    );
    Ok(())
}

fn export_trace_project(files: &[(&str, &str)]) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (path, source) in files {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().context("file path has a parent")?)?;
        fs::write(path, source)?;
    }
    Ok(root)
}

fn module_export_dependents(
    project: &query::Project,
    module: &str,
    imported: &str,
) -> Result<Vec<String>> {
    Ok(project
        .list_module_export_dependents(
            &project.module_id_for_path(module)?,
            imported,
            Pagination::default(),
        )?
        .page
        .rows
        .into_iter()
        .map(|row| row.path)
        .collect())
}

#[test]
fn local_export_trace_uses_es_module_binding_identity() -> Result<()> {
    let root = export_trace_project(&[
        ("source.ts", "export const format = () => '';"),
        ("other.ts", "export const format = 1;"),
        (
            "ambiguous.ts",
            "export * from './source'; export * from './other';",
        ),
        ("reexport.ts", "export { format } from './ambiguous';"),
        (
            "namespace-a.ts",
            "import * as ns from './source'; export { ns };",
        ),
        (
            "namespace-b.ts",
            "import * as ns from './source'; export { ns };",
        ),
        (
            "namespaces.ts",
            "export * from './namespace-a'; export * from './namespace-b';",
        ),
        (
            "namespaces-user.ts",
            "import { ns } from './namespaces'; ns.format();",
        ),
        (
            "default-declaration.ts",
            "export default function run() {} export { run };",
        ),
        (
            "default-left.ts",
            "export { default as run } from './default-declaration';",
        ),
        (
            "default-right.ts",
            "export { run } from './default-declaration';",
        ),
        (
            "default-diamond.ts",
            "export * from './default-left'; export * from './default-right';",
        ),
        (
            "default-user.ts",
            "import { run } from './default-diamond'; run();",
        ),
        (
            "default-expression.ts",
            "const value = 1; export { value }; export default value;",
        ),
        (
            "expression-left.ts",
            "export { default as shared } from './default-expression';",
        ),
        (
            "expression-right.ts",
            "export { value as shared } from './default-expression';",
        ),
        (
            "expression-diamond.ts",
            "export * from './expression-left'; export * from './expression-right';",
        ),
        (
            "expression-user.ts",
            "import { shared } from './expression-diamond'; shared;",
        ),
        ("broken.ts", "export const format = "),
        (
            "partly-broken.ts",
            "export * from './source'; export * from './broken';",
        ),
        (
            "partly-broken-user.ts",
            "import { format } from './partly-broken'; format();",
        ),
    ])?;
    let project = query::Project::open(root.path())?;

    // An explicit re-export of an ambiguous name resolves to nothing.
    assert!(
        project
            .list_module_export_dependents(
                &project.module_id_for_path("reexport.ts")?,
                "format",
                Pagination::default(),
            )
            .is_err()
    );

    // Each `import * as ns; export { ns }` is its own binding, so a star
    // export of two of them is ambiguous.
    let namespaces = module_export_dependents(&project, "source.ts", "format")?;
    for path in ["namespace-a.ts", "namespace-b.ts", "partly-broken-user.ts"] {
        assert!(
            namespaces.iter().any(|module| module == path),
            "{namespaces:?}"
        );
    }
    assert!(
        !namespaces
            .iter()
            .any(|module| module == "namespaces-user.ts")
    );

    // A named default declaration and its name are the same binding.
    assert_eq!(
        module_export_dependents(&project, "default-declaration.ts", "default")?,
        ["default-diamond.ts", "default-left.ts", "default-user.ts"]
    );
    // `export default value` creates a binding of its own.
    assert_eq!(
        module_export_dependents(&project, "default-expression.ts", "value")?,
        ["expression-right.ts"]
    );

    // A syntax error behind `export *` is a diagnostic, not a failure.
    let result = project.list_module_export_dependents(
        &project.module_id_for_path("partly-broken.ts")?,
        "format",
        Pagination::default(),
    )?;
    assert_eq!(
        result
            .page
            .rows
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        ["partly-broken-user.ts"]
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|message| message.contains("broken.ts"))
    );
    Ok(())
}

#[test]
fn local_export_trace_follows_namespaces_and_entrypoint_cycles() -> Result<()> {
    let unread = export_trace_project(&[
        ("source.ts", "export const format = () => '';"),
        ("tools.ts", "export * as tools from './source';"),
        ("forward.ts", "export { tools } from './tools';"),
        ("star.ts", "export * from './forward';"),
    ])?;
    let project = query::Project::open(unread.path())?;
    assert_eq!(
        module_export_dependents(&project, "source.ts", "format")?,
        ["forward.ts", "star.ts", "tools.ts"]
    );

    let read = export_trace_project(&[
        ("source.ts", "export const format = () => '';"),
        ("tools.ts", "export * as tools from './source';"),
        (
            "parenthesized.ts",
            "import * as ns from './tools'; (ns).tools.format();",
        ),
        (
            "loop.ts",
            "export * as a from './loop'; export * as b from './loop'; export { format } from './source';",
        ),
        (
            "loop-user.ts",
            "import * as loop from './loop'; loop.a.b.a.format();",
        ),
        (
            "loop-other.ts",
            "import * as loop from './loop'; loop.a.b.other();",
        ),
        (
            "destructure.ts",
            "import * as ns from './source'; const { format: run } = ns; run();",
        ),
        (
            "assign-destructure.ts",
            "import * as ns from './source'; let run; ({ format: run } = ns); run();",
        ),
        (
            "assign-nested-destructure.ts",
            "import * as ns from './tools'; let run; ({ tools: { format: run } = {} } = ns); run();",
        ),
        (
            "nested-destructure.ts",
            "import * as ns from './tools'; const { tools: { format: run } = {} } = ns; run();",
        ),
        (
            "destructure-other.ts",
            "import * as ns from './tools'; const { tools: { other } } = ns; other();",
        ),
    ])?;
    let project = query::Project::open(read.path())?;
    assert_eq!(
        module_export_dependents(&project, "source.ts", "format")?,
        [
            "assign-destructure.ts",
            "assign-nested-destructure.ts",
            "destructure.ts",
            "loop-user.ts",
            "loop.ts",
            "nested-destructure.ts",
            "parenthesized.ts",
            "tools.ts"
        ]
    );

    let entry = export_trace_project(&[
        (
            "package.json",
            r#"{"name":"fixture","exports":{".":"./index.ts","./alternate":"./index.ts"}}"#,
        ),
        (
            "index.ts",
            "export * from './source'; export * from './renamed';",
        ),
        ("source.ts", "export const format = () => '';"),
        ("renamed.ts", "export { format as alias } from 'fixture';"),
        ("user.ts", "import { alias } from 'fixture'; alias();"),
        (
            "alternate-user.ts",
            "import { alias } from 'fixture/alternate'; alias();",
        ),
    ])?;
    let project = query::Project::open(entry.path())?;
    let entrypoint = query::EntrypointId::new(project.lookup_workspace(".")?.id, ".");
    assert_eq!(
        project
            .list_workspace_entrypoint_export_dependents(
                &entrypoint,
                "format",
                Pagination::default()
            )?
            .page
            .rows
            .into_iter()
            .map(|row| row.path)
            .collect::<Vec<_>>(),
        ["renamed.ts", "user.ts"]
    );
    Ok(())
}

#[test]
fn local_export_trace_reuses_resolutions_across_star_diamonds() -> Result<()> {
    assert_star_diamonds("export * from './source';")?;
    // Each lookup through the diamonds also reaches the cycle back to the top.
    assert_star_diamonds("export * from './source'; export * from './level-32';")
}

fn assert_star_diamonds(base: &str) -> Result<()> {
    let mut files = vec![
        ("level-0.ts".to_owned(), base.to_owned()),
        (
            "source.ts".to_owned(),
            "export const format = 1;".to_owned(),
        ),
    ];
    for level in 1..=32 {
        for side in ["left", "right"] {
            files.push((
                format!("level-{level}-{side}.ts"),
                format!("export * from './level-{}';", level - 1),
            ));
        }
        files.push((
            format!("level-{level}.ts"),
            format!("export * from './level-{level}-left'; export * from './level-{level}-right';"),
        ));
    }
    files.push((
        "user.ts".to_owned(),
        "import { format } from './level-32'; format;".to_owned(),
    ));
    let files: Vec<_> = files
        .iter()
        .map(|(path, source)| (path.as_str(), source.as_str()))
        .collect();
    let root = export_trace_project(&files)?;
    let project = query::Project::open(root.path())?;
    let modules = module_export_dependents(&project, "source.ts", "format")?;
    assert_eq!(modules.len(), 32 * 3 + 2, "{modules:?}");
    assert!(modules.iter().any(|module| module == "user.ts"));
    Ok(())
}

#[test]
fn local_export_trace_checks_reexport_sources() -> Result<()> {
    let outside = tempfile::tempdir()?;
    fs::write(outside.path().join("linked.ts"), "export const format = 2;")?;
    fs::write(outside.path().join("linked.cjs"), "exports.format = 2;")?;
    let root = export_trace_project(&[
        ("source.ts", "export const format = () => '';"),
        ("missing.ts", "export { missing } from './source';"),
        ("broken.ts", "export const value = "),
        ("unreadable.ts", "export { value } from './broken';"),
        ("unreadable-barrel.ts", "export * from './unreadable';"),
        (
            "unreadable-user.ts",
            "import { value } from './unreadable-barrel'; value;",
        ),
        ("other-value.ts", "export const value = 1;"),
        (
            "shadow-barrel.ts",
            "export * from './unreadable'; export * from './other-value';",
        ),
        (
            "shadow-user.ts",
            "import { value } from './shadow-barrel'; value;",
        ),
        (
            "linked-barrel.ts",
            "export * from './source'; export * from './linked';",
        ),
        (
            "linked-user.ts",
            "import { format } from './linked-barrel'; format();",
        ),
        ("linked-forward.ts", "export { format } from './linked';"),
        (
            "linked-shadow-barrel.ts",
            "export * from './linked-forward'; export * from './source';",
        ),
        (
            "linked-shadow-user.ts",
            "import { format } from './linked-shadow-barrel'; format();",
        ),
        ("linked-namespace.ts", "export * as format from './linked';"),
        ("linked-common.ts", "export { format } from './linked.cjs';"),
        ("escaping.ts", "export { format } from '../../outside';"),
        (
            "rejected-barrel.ts",
            "export * from './linked-namespace'; export * from './linked-common'; export * from './escaping'; export * from './source';",
        ),
        (
            "rejected-user.ts",
            "import { format } from './rejected-barrel'; format();",
        ),
        ("common.cjs", "exports.value = 1;"),
        ("common-forward.ts", "export { value } from './common.cjs';"),
        (
            "common-user.ts",
            "import { value } from './common-forward'; value;",
        ),
        ("star-name.ts", "const value = 1; export { value as '*' };"),
        (
            "star-left.ts",
            "import { '*' as value } from './star-name'; export { value };",
        ),
        (
            "star-right.ts",
            "export { '*' as value } from './star-name';",
        ),
        (
            "star-barrel.ts",
            "export * from './star-left'; export * from './star-right';",
        ),
        (
            "star-user.ts",
            "import { value } from './star-barrel'; value;",
        ),
        ("left/fs.ts", "export { readFile } from 'node:fs';"),
        ("right/fs.ts", "export { readFile } from 'node:fs';"),
        (
            "fs-barrel.ts",
            "export * from './left/fs'; export * from './right/fs';",
        ),
        (
            "fs-user.ts",
            "import { readFile } from './fs-barrel'; readFile;",
        ),
        ("bare-fs.ts", "export { readFile } from 'fs';"),
        (
            "mixed-fs-barrel.ts",
            "export * from './left/fs'; export * from './bare-fs';",
        ),
        (
            "mixed-fs-user.ts",
            "import { readFile } from './mixed-fs-barrel'; readFile;",
        ),
    ])?;
    #[cfg(unix)]
    for file in ["linked.ts", "linked.cjs"] {
        std::os::unix::fs::symlink(outside.path().join(file), root.path().join(file))?;
    }
    #[cfg(not(unix))]
    fs::write(root.path().join("linked.ts"), "export const other = 2;")?;
    let project = query::Project::open(root.path())?;

    // A name that an inspected source does not export is an error.
    assert!(module_export_dependents(&project, "missing.ts", "missing").is_err());
    // A source that cannot be inspected still allows its explicit export,
    // which a star export forwards only while no other source shadows it.
    assert_eq!(
        module_export_dependents(&project, "unreadable.ts", "value")?,
        ["unreadable-barrel.ts", "unreadable-user.ts"]
    );
    // A resolver candidate outside the project provides no exports.
    assert_eq!(
        module_export_dependents(&project, "source.ts", "format")?,
        [
            "linked-barrel.ts",
            "linked-shadow-barrel.ts",
            "linked-shadow-user.ts",
            "linked-user.ts",
            "rejected-barrel.ts",
            "rejected-user.ts"
        ]
    );
    // CommonJS exports are not read, so an explicit re-export still counts.
    assert_eq!(
        module_export_dependents(&project, "common-forward.ts", "value")?,
        ["common-user.ts"]
    );
    // A named import of `"*"` is not a namespace import.
    assert_eq!(
        module_export_dependents(&project, "star-name.ts", "*")?,
        [
            "star-barrel.ts",
            "star-left.ts",
            "star-right.ts",
            "star-user.ts"
        ]
    );
    // A built-in is one module wherever, and however, it is imported.
    assert_eq!(
        module_export_dependents(&project, "left/fs.ts", "readFile")?,
        [
            "fs-barrel.ts",
            "fs-user.ts",
            "mixed-fs-barrel.ts",
            "mixed-fs-user.ts"
        ]
    );
    Ok(())
}

fn assert_fixtures(group: &str, includes: impl Fn(&Request) -> bool) -> Result<()> {
    let mut failures = Vec::new();
    let mut count = 0;
    for case in fixture_cases()? {
        let path = case.path();
        let request: Request = read_json(&path.join("query.json"))?;
        if !includes(&request) {
            continue;
        }
        count += 1;
        let raw: Value = read_json(&path.join("output.json"))?;
        let actual = run_query(&path, request);
        let comparison = match (raw.get("error"), actual) {
            (Some(fragments), Err(error)) => {
                let message = format!("{error:#}");
                ensure_fragments(fragments, &message)
            }
            (Some(_), Ok((rows, _))) => Err(anyhow::anyhow!("expected an error, got {rows}")),
            (None, actual) => actual.and_then(|(rows, expected)| {
                ensure!(rows == expected, "expected {expected}\ngot {rows}");
                Ok(())
            }),
        };
        if let Err(error) = comparison {
            failures.push(format!("{}: {error:#}", case.file_name().to_string_lossy()));
        }
    }
    ensure!(count > 0, "no {group} fixtures executed");
    ensure!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    Ok(())
}

fn run_query(path: &Path, request: Request) -> Result<(Value, Value)> {
    let project = query::Project::open(path)?;
    let ids = Placeholders::new(&project)?;
    let expected = |field: &str| -> Result<Value> {
        let mut output: Value = read_json(&path.join("output.json"))?;
        ids.translate(&mut output, field);
        Ok(output)
    };
    let pagination =
        |offset: Option<usize>, limit| Pagination::new(offset.unwrap_or_default(), limit);
    Ok(match request {
        Request::ListStyleSelectors(args) => (
            serde_json::to_value(
                project
                    .list_style_selectors(
                        args.selector.as_deref(),
                        if args.contains {
                            query::SelectorMatch::Contains
                        } else {
                            query::SelectorMatch::Exact
                        },
                        args.path.as_deref(),
                        pagination(args.offset, args.limit),
                    )?
                    .page
                    .rows,
            )?,
            expected("style")?,
        ),
        Request::ListComponentImpact(args) => (
            serde_json::to_value(
                project
                    .list_component_impact(
                        &args.component,
                        args.package.as_deref(),
                        args.prop.as_deref(),
                        Pagination::default(),
                    )?
                    .page
                    .rows,
            )?,
            expected("component")?,
        ),
        Request::ListDependencies(args) => (
            serde_json::to_value(
                project
                    .list_dependencies(
                        &ids.module(&args.module)?,
                        args.max_depth,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("module")?,
        ),
        Request::ListComponentDependencies(args) => (
            serde_json::to_value(
                if args.component.contains('#') {
                    project.list_component_dependencies_by_id(
                        &ids.component(&args.component)?,
                        args.max_depth,
                        pagination(args.offset, args.limit),
                    )?
                } else {
                    project.list_module_component_dependencies(
                        &ids.module(&args.component)?,
                        args.max_depth,
                        pagination(args.offset, args.limit),
                    )?
                }
                .rows,
            )?,
            expected("component")?,
        ),
        Request::ComponentPath(args) => (
            serde_json::to_value(project.component_path(&args.from, &args.to)?)?,
            expected("path")?,
        ),
        Request::ListPackageEntrypoints(args) => (
            serde_json::to_value(
                project
                    .list_package_entrypoints(&args.package, &args.version, Pagination::default())?
                    .page
                    .rows,
            )?,
            expected("package")?,
        ),
        Request::ListPackageEntrypointExports(args) => (
            serde_json::to_value(
                project
                    .list_package_entrypoint_exports(
                        &args.package,
                        &args.version,
                        &args.subpath,
                        Pagination::default(),
                    )?
                    .page
                    .rows,
            )?,
            expected("export")?,
        ),
        Request::ListPackageDependents(args) => (
            serde_json::to_value(
                project
                    .list_package_dependents(&args.package, &args.version, Pagination::default())?
                    .rows,
            )?,
            expected("dependent")?,
        ),
        Request::ListPackageImportDependents(args) => (
            serde_json::to_value(
                project
                    .list_package_import_dependents(
                        &args.package,
                        &args.version,
                        &args.subpath,
                        &args.imported,
                        Pagination::default(),
                    )?
                    .rows,
            )?,
            expected("dependent")?,
        ),
        Request::ListUsedPackageEntrypoints(args) => (
            serde_json::to_value(
                project
                    .list_used_package_entrypoints(
                        &args.package,
                        &args.version,
                        Pagination::default(),
                    )?
                    .rows,
            )?,
            expected("package")?,
        ),
        Request::ListUsedPackageExports(args) => (
            serde_json::to_value(
                project
                    .list_used_package_exports(
                        &args.package,
                        &args.version,
                        args.subpath.as_deref(),
                        Pagination::default(),
                    )?
                    .rows,
            )?,
            expected("export")?,
        ),
        Request::ListPackageExportDependents(args) => (
            serde_json::to_value(
                project
                    .list_package_export_dependents(
                        &args.package,
                        &args.version,
                        &args.subpath,
                        &args.imported,
                        Pagination::default(),
                    )?
                    .rows,
            )?,
            expected("dependent")?,
        ),
        Request::ListComponents(args) => (
            serde_json::to_value(
                project
                    .list_components(
                        &ids.module(&args.module)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("component")?,
        ),
        Request::ListProjectComponents(args) => (
            serde_json::to_value(
                project
                    .list_project_components(pagination(args.offset, args.limit))?
                    .page
                    .rows,
            )?,
            expected("component")?,
        ),
        Request::ListWorkspaceComponents(args) => (
            serde_json::to_value(
                project
                    .list_workspace_components(
                        &ids.workspace(&args.workspace)?,
                        pagination(args.offset, args.limit),
                    )?
                    .page
                    .rows,
            )?,
            expected("component")?,
        ),
        Request::Render(args) => {
            let (module, binding) = args
                .component
                .rsplit_once('#')
                .context("missing component binding")?;
            (
                serde_json::to_value(project.render(&ids.module(module)?, binding)?)?,
                expected("render")?,
            )
        }
        Request::Props(args) => {
            let (module, binding) = args
                .component
                .rsplit_once('#')
                .context("missing component binding")?;
            (
                serde_json::to_value(project.props(&ids.module(module)?, binding)?)?,
                expected("props")?,
            )
        }
        Request::ListImports(args) => (
            serde_json::to_value(
                project
                    .list_imports(
                        &ids.module(&args.module)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("import")?,
        ),
        Request::ListExports(args) => (
            serde_json::to_value(
                project
                    .list_exports(
                        &ids.module(&args.module)?,
                        pagination(args.offset, args.limit),
                    )?
                    .page
                    .rows,
            )?,
            expected("export")?,
        ),
        Request::ListWorkspaces(args) => (
            serde_json::to_value(
                project
                    .list_workspaces(pagination(args.offset, args.limit))?
                    .rows,
            )?,
            expected("workspace")?,
        ),
        Request::ListPackages(args) => (
            serde_json::to_value(
                project
                    .list_packages(pagination(args.offset, args.limit))?
                    .rows,
            )?,
            expected("workspace")?,
        ),
        Request::ListWorkspaceDependencies(args) => (
            serde_json::to_value(
                project
                    .list_workspace_dependencies(
                        &ids.workspace(&args.workspace)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("workspace")?,
        ),
        Request::ListWorkspaceEntrypoints(args) => (
            serde_json::to_value(
                project
                    .list_workspace_entrypoints(
                        &ids.workspace(&args.workspace)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("entrypoint")?,
        ),
        Request::ListWorkspaceModules(args) => (
            serde_json::to_value(
                project
                    .list_workspace_modules(
                        &ids.workspace(&args.workspace)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("module")?,
        ),
        Request::ListWorkspacePackages(args) => (
            serde_json::to_value(
                project
                    .list_workspace_packages(
                        &ids.workspace(&args.workspace)?,
                        pagination(args.offset, args.limit),
                    )?
                    .rows,
            )?,
            expected("workspace")?,
        ),
        Request::ListWorkspaceEntrypointExports(args) => (
            serde_json::to_value(
                project
                    .list_workspace_entrypoint_exports(
                        &ids.entrypoint(&args.entrypoint)?,
                        pagination(args.offset, args.limit),
                    )?
                    .page
                    .rows,
            )?,
            expected("workspace")?,
        ),
    })
}

/// Translates fixture placeholders (`@path`, `@workspace#subpath`) into the
/// IDs that queries return.
struct Placeholders {
    workspaces: std::collections::HashSet<query::WorkspaceId>,
}

impl Placeholders {
    fn new(project: &query::Project) -> Result<Self> {
        Ok(Self {
            workspaces: project
                .list_workspaces(Pagination::default())?
                .rows
                .into_iter()
                .map(|workspace| workspace.id)
                .collect(),
        })
    }

    fn path(placeholder: &str) -> Result<&str> {
        placeholder
            .strip_prefix('@')
            .with_context(|| format!("expected a @placeholder, got {placeholder:?}"))
    }

    fn workspace(&self, placeholder: &str) -> Result<query::WorkspaceId> {
        Ok(query::WorkspaceId::from_path(Self::path(placeholder)?))
    }

    fn entrypoint(&self, placeholder: &str) -> Result<query::EntrypointId> {
        let (workspace, subpath) = Self::path(placeholder)?
            .split_once('#')
            .with_context(|| format!("expected @workspace#subpath, got {placeholder:?}"))?;
        Ok(query::EntrypointId::new(
            query::WorkspaceId::from_path(workspace),
            subpath,
        ))
    }

    fn module(&self, placeholder: &str) -> Result<query::ModuleId> {
        let path = Self::path(placeholder)?;
        if let Some(package) = package_directory(path) {
            return Ok(query::ModuleId::new(
                Some(query::WorkspaceId::from_path(&package)),
                path,
            ));
        }
        let owner = Path::new(path)
            .ancestors()
            .skip(1)
            .map(|ancestor| query::WorkspaceId::from_path(ancestor.to_str().unwrap_or_default()))
            .find(|workspace| self.workspaces.contains(workspace));
        Ok(query::ModuleId::new(owner, path))
    }

    fn component(&self, placeholder: &str) -> Result<query::ComponentId> {
        let (module, binding) = placeholder
            .rsplit_once('#')
            .with_context(|| format!("expected @path#binding, got {placeholder:?}"))?;
        Ok(query::ComponentId::new(self.module(module)?, binding))
    }

    /// `id` holds an ID of kind `id_kind`; `workspaceId` and `moduleId` fields
    /// always hold their named kinds. An import's `source` holds a module ID.
    fn translate(&self, output: &mut Value, id_kind: &str) {
        if id_kind == "props" {
            self.translate_origins(output);
            return;
        }
        let Some(rows) = output.as_array_mut() else {
            return;
        };
        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
            let kind = if id_kind == "dependent" {
                match row.get("kind").and_then(Value::as_str) {
                    Some("workspace") => "workspace",
                    Some("module") => "module",
                    Some("component") => "component",
                    _ => id_kind,
                }
            } else {
                id_kind
            };
            for (field, value) in row.iter_mut() {
                let Some(placeholder) = value.as_str() else {
                    continue;
                };
                let id = match (field.as_str(), kind) {
                    ("workspaceId", _) | ("id", "workspace") => {
                        self.workspace(placeholder).map(|id| id.to_string())
                    }
                    ("moduleId", _) | ("id", "module") | ("source", "import") => {
                        self.module(placeholder).map(|id| id.to_string())
                    }
                    ("id", "entrypoint") => self.entrypoint(placeholder).map(|id| id.to_string()),
                    ("id", "component") => self.component(placeholder).map(|id| id.to_string()),
                    _ => continue,
                };
                if let Ok(id) = id {
                    *value = Value::String(id);
                }
            }
        }
    }
}

/// The innermost `node_modules/<name>` or `node_modules/@scope/<name>`
/// directory that contains `path`.
fn package_directory(path: &str) -> Option<String> {
    let parts: Vec<_> = path.split('/').collect();
    let index = parts.iter().rposition(|part| *part == "node_modules")?;
    let length = if parts.get(index + 1)?.starts_with('@') {
        3
    } else {
        2
    };
    (parts.len() > index + length).then(|| parts[..index + length].join("/"))
}

impl Placeholders {
    fn translate_origins(&self, value: &mut Value) {
        match value {
            Value::Object(object) => {
                if let Some(module) = object
                    .get_mut("origin")
                    .and_then(|origin| origin.get_mut("module"))
                    && let Some(id) = module
                        .as_str()
                        .and_then(|placeholder| self.module(placeholder).ok())
                {
                    *module = Value::String(id.to_string());
                }
                object
                    .values_mut()
                    .for_each(|value| self.translate_origins(value));
            }
            Value::Array(values) => values
                .iter_mut()
                .for_each(|value| self.translate_origins(value)),
            _ => {}
        }
    }
}

fn ensure_fragments(fragments: &Value, message: &str) -> Result<()> {
    for fragment in fragments.as_array().context("expected error fragments")? {
        let fragment = fragment.as_str().context("expected a string fragment")?;
        ensure!(
            message.contains(fragment),
            "expected {fragment:?} in {message:?}"
        );
    }
    Ok(())
}

#[test]
fn package_entrypoint_queries_report_unresolvable_items() -> Result<()> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let project = query::Project::open(fixtures.join("package-entrypoints-non-module"))?;
    let result = project.list_package_entrypoints("@fixture/ui", "1.2.0", Pagination::default())?;
    assert_eq!(result.page.total_rows, 1);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].contains("./missing"));

    let project = query::Project::open(fixtures.join("package-entrypoint-exports-pnpm"))?;
    let result = project.list_package_entrypoint_exports(
        "@fixture/ui",
        "1.2.0",
        ".",
        Pagination::default(),
    )?;
    assert_eq!(result.page.total_rows, 3);
    assert_eq!(result.page.rows.len(), 3);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].contains("\"missing\""));

    // Pages stay full in declared order (`dep`, `missing`, `own`), and only
    // the requested page is resolved.
    let page = |offset| {
        project.list_package_entrypoint_exports(
            "@fixture/ui",
            "1.2.0",
            ".",
            Pagination::new(offset, Some(1)),
        )
    };
    let first = page(0)?;
    assert_eq!(first.page.total_rows, 3);
    assert!(matches!(
        &first.page.rows[..],
        [Export::Resolved(export)] if export.binding == "dep"
    ));
    assert!(first.diagnostics.is_empty());
    let second = page(1)?;
    assert_eq!(second.page.total_rows, 3);
    let [Export::Unresolved(unresolved)] = &second.page.rows[..] else {
        panic!("expected one unresolved row, got {:?}", second.page.rows);
    };
    assert_eq!(unresolved.binding, "missing");
    assert!(
        unresolved.reason.contains("values.js"),
        "{}",
        unresolved.reason
    );
    assert_eq!(second.diagnostics.len(), 1);
    Ok(())
}

#[test]
fn module_and_workspace_entrypoint_exports_list_unresolved_rows() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/workspace-entrypoint-exports-unresolved");
    let project = query::Project::open(&root)?;
    let module = project.module_id_for_path("index.js")?;
    let entrypoint = query::EntrypointId::new(query::WorkspaceId::from_path("."), ".");
    // Pages stay full in binding order (`Button`, `Missing`), and only the
    // requested page is resolved.
    let pages = [
        (
            project.list_exports(&module, Pagination::new(0, Some(1)))?,
            project.list_exports(&module, Pagination::new(1, Some(1)))?,
        ),
        (
            project.list_workspace_entrypoint_exports(&entrypoint, Pagination::new(0, Some(1)))?,
            project.list_workspace_entrypoint_exports(&entrypoint, Pagination::new(1, Some(1)))?,
        ),
    ];
    for (first, second) in pages {
        assert_eq!(first.page.total_rows, 2);
        assert!(matches!(
            &first.page.rows[..],
            [Export::Resolved(export)] if export.binding == "Button"
        ));
        assert!(first.diagnostics.is_empty());
        assert_eq!(second.page.total_rows, 2);
        let [Export::Unresolved(unresolved)] = &second.page.rows[..] else {
            panic!("expected one unresolved row, got {:?}", second.page.rows);
        };
        assert_eq!(unresolved.binding, "Missing");
        assert!(
            unresolved.reason.contains("./missing.js"),
            "{}",
            unresolved.reason
        );
        assert_eq!(second.diagnostics.len(), 1);
    }
    Ok(())
}

#[test]
fn pnpm_dependency_ids_round_trip_across_projects() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/package-entrypoint-exports-pnpm");
    let project = query::Project::open(&root)?;
    let entrypoint =
        project.list_package_entrypoints("@fixture/ui", "1.2.0", Pagination::default())?;
    let entrypoint = &entrypoint.page.rows[0];
    let dependencies =
        project.list_dependencies(&entrypoint.module_id, None, Pagination::default())?;
    let dependency = dependencies
        .rows
        .iter()
        .find(|row| row.path.contains("@fixture/dep"))
        .context("expected the pnpm dependency")?;
    assert!(dependency.path.starts_with("node_modules/.pnpm/"));

    let fresh = query::Project::open(&root)?;
    let source = fresh.module_source(&dependency.id)?;
    assert_eq!(source.path, dependency.path);

    // `@fixture/hoisted` is only reachable through pnpm's shared hoist
    // directory, `node_modules/.pnpm/node_modules`.
    let dependencies = project.list_dependencies(&dependency.id, None, Pagination::default())?;
    let hoisted = dependencies
        .rows
        .iter()
        .find(|row| row.path.contains("@fixture/hoisted"))
        .context("expected the hoisted dependency")?;
    assert!(
        hoisted.path.starts_with("node_modules/.pnpm/node_modules/"),
        "{}",
        hoisted.path
    );
    let fresh = query::Project::open(&root)?;
    let source = fresh.module_source(&hoisted.id)?;
    assert_eq!(source.path, hoisted.path);
    Ok(())
}
