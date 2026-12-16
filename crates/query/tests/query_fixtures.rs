use std::{fs, path::Path};

use anyhow::{Context, Result, ensure};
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
    ListComponentDependencies(ComponentArgs),
    Props(ComponentArgs),
    Render(ComponentArgs),
    ListWorkspaces(ProjectArgs),
    ListPackages(ProjectArgs),
    ListWorkspaceDependencies(WorkspaceArgs),
    ListWorkspaceEntrypoints(WorkspaceArgs),
    ListWorkspaceModules(WorkspaceArgs),
    ListWorkspacePackages(WorkspaceArgs),
    ListWorkspaceEntrypointExports(EntrypointArgs),
    ListPackageDependents(PackageArgs),
    ListPackageEntrypoints(PackageArgs),
    ListPackageEntrypointExports(PackageEntrypointArgs),
    ListPackageImportDependents(PackageImportArgs),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleArgs {
    module: String,
    #[serde(rename = "maxDepth")]
    _max_depth: Option<usize>,
    #[serde(rename = "offset")]
    _offset: Option<usize>,
    #[serde(rename = "limit")]
    _limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentArgs {
    component: String,
    #[serde(rename = "maxDepth")]
    _max_depth: Option<usize>,
    #[serde(rename = "offset")]
    _offset: Option<usize>,
    #[serde(rename = "limit")]
    _limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceArgs {
    workspace: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntrypointArgs {
    entrypoint: String,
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
struct PackageImportArgs {
    package: String,
    version: String,
    subpath: String,
    imported: String,
}

impl Request {
    fn validate(self, case: &Path) -> Result<()> {
        match self {
            Self::ListWorkspaces(_) | Self::ListPackages(_) => Ok(()),
            Self::ListComponents(args)
            | Self::ListDependencies(args)
            | Self::ListExports(args)
            | Self::ListImports(args) => validate_module(case, &args.module),
            Self::ListComponentDependencies(args) | Self::Props(args) | Self::Render(args) => {
                let (module, _) = args
                    .component
                    .rsplit_once('#')
                    .filter(|(_, binding)| !binding.is_empty())
                    .with_context(|| format!("expected @path#binding, got {:?}", args.component))?;
                validate_module(case, module)
            }
            Self::ListWorkspaceDependencies(args)
            | Self::ListWorkspaceEntrypoints(args)
            | Self::ListWorkspaceModules(args)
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
            Self::ListPackageDependents(args) | Self::ListPackageEntrypoints(args) => {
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
            Self::ListPackageImportDependents(args) => {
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
    request.validate(&case)?;

    let output: Value = read_json(&case.join("output.json"))?;
    if output.is_array() {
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

#[test]
fn query_fixture_specs() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut cases = fs::read_dir(&root)
        .with_context(|| format!("list {}", root.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    cases.retain(|entry| entry.path().is_dir());
    cases.sort_by_key(fs::DirEntry::file_name);
    ensure!(!cases.is_empty(), "no fixture cases in {}", root.display());

    let mut failures = Vec::new();
    for case in cases {
        if let Err(error) = validate_fixture(&case.path()) {
            failures.push(format!("{}: {error:#}", case.file_name().to_string_lossy()));
        }
    }
    ensure!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    Ok(())
}
