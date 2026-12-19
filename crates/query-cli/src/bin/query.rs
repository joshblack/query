use std::{io, num::NonZeroUsize, path::PathBuf, process::ExitCode};

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use query::{
    ComponentId, EntrypointId, ListPage, ModuleId, PackageExportImpactAnalysis, Pagination,
    Project, WorkspaceId,
};
use serde::{Deserialize, Serialize};

mod render_tree;

#[derive(Parser)]
#[command(version, about = "Query a JavaScript or TypeScript project")]
struct Cli {
    /// Project root directory
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Search stylesheets and trace CSS Modules selectors through JSX
    #[command(subcommand)]
    Style(StyleCommand),
    /// List, inspect, or compare JSX components
    #[command(subcommand)]
    Component(ComponentCommand),
    /// Query imports, exports, or components of a JavaScript or TypeScript module
    #[command(subcommand)]
    Module(ModuleCommand),
    /// Query external packages, their entrypoints and exports, and where the project uses them
    #[command(subcommand)]
    Package(PackageCommand),
    /// Query workspaces and their dependencies, entrypoints, modules, components, and packages
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// Run release-impact queries across multiple repositories
    #[command(subcommand)]
    Batch(BatchCommand),
}

#[derive(Subcommand)]
enum PackageCommand {
    /// List direct external packages across the project
    List(Page),
    /// Query the entrypoints of a package version
    #[command(subcommand)]
    Entrypoint(PackageEntrypointCommand),
    /// Query the exports of a package version that the project uses
    #[command(subcommand)]
    Export(UsedPackageExportCommand),
    /// Query the workspaces and modules that depend on a package version
    #[command(subcommand)]
    Dependent(PackageDependentCommand),
    /// Query the modules and components that import a package export
    #[command(subcommand)]
    ImportDependent(PackageImportDependentCommand),
    /// Query every import and JSX site of a set of packages
    #[command(subcommand)]
    Usage(PackageUsageCommand),
}

#[derive(Subcommand)]
enum PackageUsageCommand {
    /// List import bindings and JSX sites of packages that match names or globs
    List {
        /// Package names or glob patterns, such as @primer/react or '@primer/*'
        #[arg(required = true, num_args = 1..)]
        packages: Vec<String>,
    },
}

#[derive(Args)]
struct PackagePage {
    /// External package name
    package: String,
    /// Package version
    version: String,
    #[command(flatten)]
    page: Page,
}

#[derive(Subcommand)]
enum PackageEntrypointCommand {
    /// List public entrypoints of an installed package
    List(PackagePage),
    /// List package entrypoints detected in project usage
    ListUsed(PackagePage),
    /// Query the exports of a public package entrypoint
    #[command(subcommand)]
    Export(PackageExportCommand),
}

#[derive(Subcommand)]
enum UsedPackageExportCommand {
    /// List package exports detected in project usage
    List {
        #[command(flatten)]
        package: PackagePage,
        /// Only list exports for this public package subpath (. for the root)
        #[arg(long)]
        subpath: Option<String>,
    },
    /// Query what uses a package export, following local re-exports
    #[command(subcommand)]
    Dependent(PackageExportDependentCommand),
    /// Trace the impact of an exact public package export
    #[command(subcommand)]
    Impact(PackageExportImpactCommand),
}

#[derive(Subcommand)]
enum PackageExportImpactCommand {
    /// Report dependents, JSX impact, source sites, and scan coverage
    List(PackageExportImpactArgs),
}

#[derive(Args)]
struct PackageExportImpactArgs {
    #[command(flatten)]
    package: PackageBindingPage,
    /// Only match render sites that pass this prop or spread props
    #[arg(long)]
    prop: Option<String>,
    /// Fail when the export cannot be resolved or any module is skipped
    #[arg(long)]
    strict: bool,
}

#[derive(Subcommand)]
enum PackageExportDependentCommand {
    /// List workspaces, modules, and components that use an export, following local re-exports
    List(PackageBindingPage),
}

#[derive(Subcommand)]
enum PackageExportCommand {
    /// List the exports of a public package entrypoint
    List {
        #[command(flatten)]
        package: PackagePage,
        /// Public package subpath (. for the root)
        subpath: String,
    },
}

#[derive(Subcommand)]
enum PackageDependentCommand {
    /// List workspaces and modules that depend on a package
    List(PackagePage),
}

#[derive(Subcommand)]
enum PackageImportDependentCommand {
    /// List modules and components that reference a package export
    List(PackageBindingPage),
}

#[derive(Args)]
struct PackageBindingPage {
    #[command(flatten)]
    package: PackagePage,
    /// Public package subpath (. for the root)
    subpath: String,
    /// Exported name (not the local import alias)
    imported: String,
}

#[derive(Subcommand)]
enum ModuleCommand {
    /// Read a module's source and project-relative path
    Source {
        /// Module ID or project-relative path
        module: String,
    },
    /// Query JSX components
    #[command(subcommand)]
    Component(ModuleComponentCommand),
    /// Query static import bindings
    #[command(subcommand)]
    Import(ModuleImportCommand),
    /// Query named and default exports
    #[command(subcommand)]
    Export(ModuleExportCommand),
    /// Query static module dependencies
    #[command(subcommand)]
    Dependency(ModuleDependencyCommand),
}

#[derive(Subcommand)]
enum ModuleDependencyCommand {
    /// List a module's static dependencies
    List {
        /// Module ID or project-relative path
        module: String,
        #[command(flatten)]
        depth: DepthPage,
    },
}

#[derive(Subcommand)]
enum ComponentDependencyCommand {
    /// List the components that a component, value, or module references
    List {
        /// Component ID, a module ID or path followed by # and a binding name, or a
        /// module ID or path alone to start from its exports and top-level statements
        component: String,
        #[command(flatten)]
        depth: DepthPage,
    },
}

#[derive(Args)]
struct DepthPage {
    /// Maximum dependency distance (unlimited by default)
    #[arg(long)]
    max_depth: Option<usize>,
    #[command(flatten)]
    page: Page,
}

#[derive(Subcommand)]
enum ComponentCommand {
    /// List JSX components across the project
    List(Page),
    /// Compare JSX components between Git revisions
    Diff(ComponentDiffOptions),
    /// Query the modules and components that a component depends on
    #[command(subcommand)]
    Dependency(ComponentDependencyCommand),
    /// List the JSX components that render a target
    Dependents {
        /// Component name, ID, or project-relative module#binding
        component: String,
        /// Limit matching to this package or public import specifier
        #[arg(long)]
        package: Option<String>,
        /// Include indirect renderers
        #[arg(long)]
        transitive: bool,
        #[command(flatten)]
        page: Page,
    },
    /// Find a shortest path between two components
    Path {
        /// Source component ID or module#binding
        #[arg(long)]
        from: String,
        /// Destination component ID, module#binding, or import specifier#export
        #[arg(long)]
        to: String,
        /// Output format
        #[arg(long, value_enum, default_value = "json")]
        format: ComponentPathFormat,
    },
    /// Query how often project components render each component
    #[command(subcommand)]
    Reuse(ComponentReuseCommand),
    /// Query the JSX consumers of a component or prop
    #[command(subcommand)]
    Impact(ComponentImpactCommand),
    /// Find public package or workspace exports by name
    #[command(subcommand)]
    Lookup(ComponentLookupCommand),
    /// List possible JSX trees returned by a component
    Render {
        /// Component ID, or a module ID or path followed by # and a binding name
        component: String,
        /// Output format
        #[arg(long, value_enum, default_value = "json")]
        output: RenderOutput,
    },
    /// Get a component's props
    Props {
        /// Component ID, or a module ID or path followed by # and a binding name
        component: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ComponentPathFormat {
    Json,
}

#[derive(Args)]
struct ComponentDiffOptions {
    /// Base Git ref (defaults to origin/main when present, otherwise main)
    #[arg(long)]
    base: Option<String>,
    /// Git ref to compare against the merge base
    #[arg(long, default_value = "HEAD")]
    head: String,
}

#[derive(Subcommand)]
enum ComponentLookupCommand {
    /// List matching public export candidates
    List {
        /// Public export name
        name: String,
        /// Search all installed versions of a package
        #[arg(long)]
        package: Option<String>,
        /// Search public entrypoints from a workspace
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Subcommand)]
enum BatchCommand {
    /// Run an exact package export impact query for each repository in a manifest
    #[command(subcommand)]
    Export(BatchExportCommand),
}

#[derive(Subcommand)]
enum BatchExportCommand {
    /// Produce one isolated report per repository
    #[command(subcommand)]
    Impact(BatchImpactCommand),
}

#[derive(Subcommand)]
enum BatchImpactCommand {
    List {
        /// JSON file containing repositories and exact export targets
        manifest: PathBuf,
        /// Only match render sites that pass this prop or spread props
        #[arg(long)]
        prop: Option<String>,
        /// Fail when any repository has an unresolved target or incomplete scan
        #[arg(long)]
        strict: bool,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchManifest {
    repositories: Vec<BatchRepository>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchRepository {
    name: String,
    root: PathBuf,
    commit: String,
    package: String,
    version: String,
    subpath: String,
    binding: String,
}

#[derive(Subcommand)]
enum ComponentReuseCommand {
    /// Rank components by the number of project components that render them
    List(Page),
}

#[derive(Subcommand)]
enum ComponentImpactCommand {
    /// List direct and downstream JSX consumers of a component or prop
    List {
        /// Component name, ID, or project-relative module#binding
        component: String,
        /// Limit matching to this package or public import specifier
        #[arg(long)]
        package: Option<String>,
        /// Limit the first hop to callers passing this prop or spreading props
        #[arg(long)]
        prop: Option<String>,
        /// Trace this string value through wrappers (requires --prop)
        #[arg(long, requires = "prop")]
        value: Option<String>,
        #[command(flatten)]
        page: Page,
    },
    /// List direct and downstream JSX consumers for each component
    ListMany {
        /// Component names, IDs, or project-relative module#binding selectors
        #[arg(required = true, num_args = 1..)]
        components: Vec<String>,
        /// Limit matching to this package or public import specifier
        #[arg(long)]
        package: Option<String>,
        /// Limit the first hop to callers passing this prop or spreading props
        #[arg(long)]
        prop: Option<String>,
        /// Trace this string value through wrappers (requires --prop)
        #[arg(long, requires = "prop")]
        value: Option<String>,
        #[command(flatten)]
        page: Page,
    },
    /// Answer successive component selectors from stdin using one project scan
    Session {
        /// Limit matching to this package or public import specifier
        #[arg(long)]
        package: Option<String>,
        /// Limit the first hop to callers passing this prop or spreading props
        #[arg(long)]
        prop: Option<String>,
        /// Trace this string value through wrappers (requires --prop)
        #[arg(long, requires = "prop")]
        value: Option<String>,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Subcommand)]
enum StyleCommand {
    /// Find rules in project .css and .scss files, or list every rule
    Selectors {
        /// Selector text to match, with nested selectors resolved. Omit it to list every rule
        selector: Option<String>,
        /// Match selectors that contain this text instead of the exact selector
        #[arg(long, requires = "selector")]
        contains: bool,
        /// Only search this project-relative directory
        #[arg(long)]
        path: Option<String>,
        #[command(flatten)]
        page: Page,
    },
    /// List class uses, downstream renders, and possible declaration overrides
    Impact {
        /// Project-relative .module.css path, including installed packages in node_modules
        stylesheet: String,
        /// One selector as written in the stylesheet
        selector: String,
        /// Limit matching to this CSS property
        #[arg(long)]
        property: Option<String>,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum RenderOutput {
    Json,
    Tree,
}

#[derive(Args)]
struct ModulePage {
    /// Module ID, or its file path relative to the project root
    module: String,
    #[command(flatten)]
    page: Page,
}

#[derive(Subcommand)]
enum ModuleComponentCommand {
    /// List the JSX components defined in a module
    List(ModulePage),
}

#[derive(Subcommand)]
enum ModuleImportCommand {
    /// List the static import bindings of a module
    List(ModulePage),
}

#[derive(Subcommand)]
enum ModuleExportCommand {
    /// List the named and default exports of a module
    List(ModulePage),
    /// Find modules that use one of this module's exports
    #[command(subcommand)]
    Dependent(ModuleExportDependentCommand),
}

#[derive(Subcommand)]
enum ModuleExportDependentCommand {
    /// List the modules that import or re-export a binding
    List {
        /// Module ID or project-relative module path
        module: String,
        /// Exported binding name, or "default"
        imported: String,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Subcommand)]
enum WorkspaceCommand {
    /// List the workspaces in the project
    List(Page),
    /// Get a workspace by ID, path, or name
    Get(WorkspaceSelector),
    /// Query the dependencies declared in a workspace's package.json
    #[command(subcommand)]
    Dependency(WorkspaceDependencyCommand),
    /// Query the public entrypoints of a workspace and their exports
    #[command(subcommand)]
    Entrypoint(EntrypointCommand),
    /// Query the modules owned by a workspace
    #[command(subcommand)]
    Module(WorkspaceModuleCommand),
    /// Query the components in modules owned by a workspace
    #[command(subcommand)]
    Component(WorkspaceComponentCommand),
    /// Query the external packages that a workspace declares
    #[command(subcommand)]
    Package(WorkspacePackageCommand),
}

#[derive(Args)]
struct WorkspaceSelector {
    /// Workspace ID, project-relative directory, or package name
    workspace: String,
}

impl WorkspaceSelector {
    fn id(&self, project: &Project) -> Result<WorkspaceId> {
        Ok(project.lookup_workspace(&self.workspace)?.id)
    }
}

fn entrypoint_id(project: &Project, selector: &str) -> Result<EntrypointId> {
    if let Ok(id) = selector.parse() {
        return Ok(id);
    }
    let (workspace, subpath) = selector.rsplit_once('#').with_context(|| {
        format!("expected an entrypoint ID or <workspace>#<subpath>, got {selector:?}")
    })?;
    Ok(EntrypointId::new(
        project.lookup_workspace(workspace)?.id,
        subpath,
    ))
}

#[derive(Subcommand)]
enum WorkspaceDependencyCommand {
    /// List the dependencies declared in the selected workspace's package.json
    List(WorkspacePage),
}

#[derive(Subcommand)]
enum WorkspacePackageCommand {
    /// List the direct external packages that the selected workspace declares
    List(WorkspacePage),
}

#[derive(Args)]
struct WorkspacePage {
    #[command(flatten)]
    workspace: WorkspaceSelector,
    #[command(flatten)]
    page: Page,
}

#[derive(Subcommand)]
enum WorkspaceModuleCommand {
    /// List modules owned by the selected workspace
    List(WorkspacePage),
}

#[derive(Subcommand)]
enum WorkspaceComponentCommand {
    /// List components in modules owned by the selected workspace
    List(WorkspacePage),
}

#[derive(Subcommand)]
enum EntrypointCommand {
    /// List the public entrypoints of the selected workspace
    List(WorkspacePage),
    /// Query the exports of a workspace entrypoint
    #[command(subcommand)]
    Export(EntrypointExportCommand),
}

#[derive(Subcommand)]
enum EntrypointExportCommand {
    /// List the exports of a workspace entrypoint
    List {
        /// Entrypoint ID, or <workspace ID, path, or name>#<subpath>
        entrypoint: String,
        #[command(flatten)]
        page: Page,
    },
    /// Find modules that use an export through this public entrypoint
    #[command(subcommand)]
    Dependent(EntrypointExportDependentCommand),
}

#[derive(Subcommand)]
enum EntrypointExportDependentCommand {
    /// List the modules that import or re-export a public binding
    List {
        /// Entrypoint ID, or <workspace ID, path, or name>#<subpath>
        entrypoint: String,
        /// Exported binding name, or "default"
        imported: String,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Args)]
struct Page {
    /// One-based page number
    #[arg(long)]
    page: Option<NonZeroUsize>,
    /// Rows per page (defaults to 10 when --page is set)
    #[arg(long, requires = "page")]
    per_page: Option<NonZeroUsize>,
}

impl Page {
    fn size(&self) -> Option<usize> {
        self.page
            .map(|_| self.per_page.map_or(10, NonZeroUsize::get))
    }

    fn number(&self) -> usize {
        self.page.map_or(1, NonZeroUsize::get)
    }

    fn pagination(&self) -> Pagination {
        let size = self.size();
        Pagination::new((self.number() - 1).saturating_mul(size.unwrap_or(0)), size)
    }

    fn write<T: Serialize>(&self, result: ListPage<T>) -> Result<()> {
        write_json(&self.response(result))
    }

    fn write_export_dependents(&self, result: query::ExportDependents) -> Result<()> {
        for diagnostic in result.diagnostics {
            eprintln!("warning: {diagnostic}");
        }
        self.write(result.page)
    }

    fn response<T>(&self, result: ListPage<T>) -> ListResponse<T> {
        ListResponse {
            rows: result.rows,
            total_rows: result.total_rows,
            page: self.number(),
            page_size: self.size().unwrap_or(result.total_rows),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackageExportImpactResponse {
    target: query::PackageExportImpactTarget,
    coverage: query::ImpactCoverage,
    dependents: ListResponse<query::PackageDependent>,
    trace_sites: ListResponse<query::PackageExportTraceSite>,
    components: ListResponse<query::ComponentImpact>,
    sites: ListResponse<query::ComponentImpactSite>,
}

impl PackageExportImpactResponse {
    fn new(result: PackageExportImpactAnalysis, page: &Page) -> Self {
        Self {
            target: result.target,
            coverage: result.coverage,
            dependents: page.response(result.dependents),
            trace_sites: page.response(result.trace_sites),
            components: page.response(result.components),
            sites: page.response(result.sites),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListResponse<T> {
    rows: Vec<T>,
    total_rows: usize,
    page: usize,
    page_size: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchTarget {
    package: String,
    version: String,
    subpath: String,
    binding: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchRepositoryResult {
    repository: String,
    root: String,
    commit: String,
    target: BatchTarget,
    report: Option<PackageExportImpactResponse>,
    error: Option<String>,
}

#[derive(Serialize)]
struct StyleResponse {
    #[serde(flatten)]
    page: ListResponse<query::StyleImpact>,
    rules: Vec<query::CssRule>,
}

fn write_json(value: &(impl Serialize + ?Sized)) -> Result<()> {
    use std::io::Write;
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn component_selector(component: &str) -> Result<(&str, &str)> {
    component
        .rsplit_once('#')
        .filter(|(_, binding)| !binding.is_empty())
        .context("expected a component ID or a module followed by # and a component binding")
}

fn run(cli: Cli) -> Result<()> {
    let Cli { root, command } = cli;
    match command {
        Command::Batch(batch) => run_batch(root, batch),
        Command::Component(ComponentCommand::Diff(options)) => {
            let diff = query::diff_components(&root, options.base.as_deref(), &options.head)?;
            for diagnostic in &diff.diagnostics {
                eprintln!("warning: {diagnostic} (omitted from both revisions)");
            }
            write_json(&diff)
        }
        command => run_project(root, command),
    }
}

fn run_project(root: PathBuf, command: Command) -> Result<()> {
    let project = Project::open(root)?;
    let module_id = |module: &str| -> Result<ModuleId> {
        module
            .parse()
            .or_else(|_| project.module_id_for_path(module))
    };
    match command {
        Command::Style(StyleCommand::Selectors {
            selector,
            contains,
            path,
            page,
        }) => {
            let mode = if contains {
                query::SelectorMatch::Contains
            } else {
                query::SelectorMatch::Exact
            };
            let result = project.list_style_selectors(
                selector.as_deref(),
                mode,
                path.as_deref(),
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Style(StyleCommand::Impact {
            stylesheet,
            selector,
            property,
            page,
        }) => {
            let result = project.list_style_impact(
                &stylesheet,
                &selector,
                property.as_deref(),
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            write_json(&StyleResponse {
                page: page.response(result.page),
                rules: result.rules,
            })
        }
        Command::Component(ComponentCommand::List(page)) => {
            let result = project.list_project_components(page.pagination())?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Component(ComponentCommand::Diff(_)) => unreachable!(),
        Command::Component(ComponentCommand::Dependents {
            component,
            package,
            transitive,
            page,
        }) => {
            let result = project.list_component_dependents(
                &component,
                package.as_deref(),
                transitive,
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Component(ComponentCommand::Path { from, to, format }) => match format {
            ComponentPathFormat::Json => write_json(&project.component_path(&from, &to)?),
        },
        Command::Component(ComponentCommand::Reuse(ComponentReuseCommand::List(page))) => {
            let result = project.list_component_reuse(page.pagination())?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Component(ComponentCommand::Impact(ComponentImpactCommand::List {
            component,
            package,
            prop,
            value,
            page,
        })) => {
            let filter =
                query::ComponentPropFilter::from_options(prop.as_deref(), value.as_deref())?;
            let result = project.list_component_impact_with_filter(
                &component,
                package.as_deref(),
                filter,
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Component(ComponentCommand::Lookup(ComponentLookupCommand::List {
            name,
            package,
            workspace,
            page,
        })) => {
            let workspace = workspace
                .as_deref()
                .map(|workspace| project.lookup_workspace(workspace).map(|result| result.id))
                .transpose()?;
            page.write(project.list_component_export_candidates(
                package.as_deref(),
                workspace.as_ref(),
                &name,
                page.pagination(),
            )?)
        }
        Command::Component(ComponentCommand::Impact(ComponentImpactCommand::ListMany {
            components,
            package,
            prop,
            value,
            page,
        })) => {
            let filter =
                query::ComponentPropFilter::from_options(prop.as_deref(), value.as_deref())?;
            let result = project.list_component_impacts_with_filter(
                &components,
                package.as_deref(),
                filter,
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            let responses: Vec<_> = result
                .pages
                .into_iter()
                .map(|result| page.response(result))
                .collect();
            write_json(&responses)
        }
        Command::Component(ComponentCommand::Impact(ComponentImpactCommand::Session {
            package,
            prop,
            value,
            page,
        })) => {
            use std::io::{BufRead, Write};

            let filter =
                query::ComponentPropFilter::from_options(prop.as_deref(), value.as_deref())?;
            let session = project.component_impact_session()?;
            for diagnostic in session.diagnostics() {
                eprintln!("warning: {diagnostic}");
            }
            let mut out = io::stdout().lock();
            for (index, line) in io::stdin().lock().lines().enumerate() {
                let context = || format!("impact selector on stdin line {}", index + 1);
                let line = line.with_context(context)?;
                let result = session
                    .list_with_filter(&line, package.as_deref(), filter, page.pagination())
                    .with_context(context)?;
                serde_json::to_writer(&mut out, &page.response(result))?;
                writeln!(out)?;
                out.flush()?;
            }
            Ok(())
        }
        Command::Component(ComponentCommand::Render { component, output }) => {
            let nodes = if let Ok(id) = component.parse::<ComponentId>() {
                project.render_by_id(&id)?
            } else {
                let (module, binding) = component_selector(&component)?;
                project.render(&module_id(module)?, binding)?
            };
            match output {
                RenderOutput::Json => write_json(&nodes),
                RenderOutput::Tree => {
                    render_tree::write(&mut io::stdout().lock(), &nodes)?;
                    Ok(())
                }
            }
        }
        Command::Component(ComponentCommand::Props { component }) => {
            if let Ok(id) = component.parse::<ComponentId>() {
                return write_json(&project.props_by_id(&id)?);
            }
            let (module, binding) = component_selector(&component)?;
            write_json(&project.props(&module_id(module)?, binding)?)
        }
        Command::Component(ComponentCommand::Dependency(ComponentDependencyCommand::List {
            component,
            depth,
        })) => {
            let pagination = depth.page.pagination();
            let rows = if let Ok(id) = component.parse::<ComponentId>() {
                project.list_component_dependencies_by_id(&id, depth.max_depth, pagination)?
            } else if let Ok((module, binding)) = component_selector(&component) {
                project.list_component_dependencies(
                    &module_id(module)?,
                    binding,
                    depth.max_depth,
                    pagination,
                )?
            } else {
                project.list_module_component_dependencies(
                    &module_id(&component)?,
                    depth.max_depth,
                    pagination,
                )?
            };
            depth.page.write(rows)
        }
        Command::Module(ModuleCommand::Component(ModuleComponentCommand::List(ModulePage {
            module,
            page,
        }))) => page.write(project.list_components(&module_id(&module)?, page.pagination())?),
        Command::Module(ModuleCommand::Source { module }) => {
            write_json(&project.module_source(&module_id(&module)?)?)
        }
        Command::Module(ModuleCommand::Import(ModuleImportCommand::List(ModulePage {
            module,
            page,
        }))) => page.write(project.list_imports(&module_id(&module)?, page.pagination())?),
        Command::Module(ModuleCommand::Export(ModuleExportCommand::List(ModulePage {
            module,
            page,
        }))) => {
            let result = project.list_exports(&module_id(&module)?, page.pagination())?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Module(ModuleCommand::Export(ModuleExportCommand::Dependent(
            ModuleExportDependentCommand::List {
                module,
                imported,
                page,
            },
        ))) => page.write_export_dependents(project.list_module_export_dependents(
            &module_id(&module)?,
            &imported,
            page.pagination(),
        )?),
        Command::Module(ModuleCommand::Dependency(ModuleDependencyCommand::List {
            module,
            depth,
        })) => depth.page.write(project.list_dependencies(
            &module_id(&module)?,
            depth.max_depth,
            depth.page.pagination(),
        )?),
        Command::Package(PackageCommand::List(page)) => {
            page.write(project.list_packages(page.pagination())?)
        }
        Command::Package(PackageCommand::Entrypoint(PackageEntrypointCommand::List(
            PackagePage {
                package,
                version,
                page,
            },
        ))) => {
            let result = project.list_package_entrypoints(&package, &version, page.pagination())?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Package(PackageCommand::Entrypoint(PackageEntrypointCommand::ListUsed(
            PackagePage {
                package,
                version,
                page,
            },
        ))) => page.write(project.list_used_package_entrypoints(
            &package,
            &version,
            page.pagination(),
        )?),
        Command::Package(PackageCommand::Export(UsedPackageExportCommand::List {
            package:
                PackagePage {
                    package,
                    version,
                    page,
                },
            subpath,
        })) => page.write(project.list_used_package_exports(
            &package,
            &version,
            subpath.as_deref(),
            page.pagination(),
        )?),
        Command::Package(PackageCommand::Export(UsedPackageExportCommand::Dependent(
            PackageExportDependentCommand::List(PackageBindingPage {
                package:
                    PackagePage {
                        package,
                        version,
                        page,
                    },
                subpath,
                imported,
            }),
        ))) => page.write(project.list_package_export_dependents(
            &package,
            &version,
            &subpath,
            &imported,
            page.pagination(),
        )?),
        Command::Package(PackageCommand::Export(UsedPackageExportCommand::Impact(
            PackageExportImpactCommand::List(PackageExportImpactArgs {
                package:
                    PackageBindingPage {
                        package:
                            PackagePage {
                                package,
                                version,
                                page,
                            },
                        subpath,
                        imported,
                    },
                prop,
                strict,
            }),
        ))) => {
            let result = project.list_package_export_impact(
                &package,
                &version,
                &subpath,
                &imported,
                prop.as_deref(),
                strict,
                page.pagination(),
            )?;
            write_json(&PackageExportImpactResponse::new(result, &page))
        }
        Command::Package(PackageCommand::Usage(PackageUsageCommand::List { packages })) => {
            let result = project.list_package_usage(&packages)?;
            for diagnostic in &result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            write_json(&result)
        }
        Command::Package(PackageCommand::Entrypoint(PackageEntrypointCommand::Export(
            PackageExportCommand::List {
                package:
                    PackagePage {
                        package,
                        version,
                        page,
                    },
                subpath,
            },
        ))) => {
            let result = project.list_package_entrypoint_exports(
                &package,
                &version,
                &subpath,
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Package(PackageCommand::Dependent(PackageDependentCommand::List(
            PackagePage {
                package,
                version,
                page,
            },
        ))) => {
            page.write(project.list_package_dependents(&package, &version, page.pagination())?)
        }
        Command::Package(PackageCommand::ImportDependent(PackageImportDependentCommand::List(
            PackageBindingPage {
                package:
                    PackagePage {
                        package,
                        version,
                        page,
                    },
                subpath,
                imported,
            },
        ))) => page.write(project.list_package_import_dependents(
            &package,
            &version,
            &subpath,
            &imported,
            page.pagination(),
        )?),
        Command::Workspace(command) => match command {
            WorkspaceCommand::List(page) => page.write(project.list_workspaces(page.pagination())?),
            WorkspaceCommand::Get(workspace) => {
                write_json(&project.lookup_workspace(&workspace.workspace)?)
            }
            WorkspaceCommand::Dependency(WorkspaceDependencyCommand::List(WorkspacePage {
                workspace,
                page,
            })) => page.write(
                project.list_workspace_dependencies(&workspace.id(&project)?, page.pagination())?,
            ),
            WorkspaceCommand::Entrypoint(EntrypointCommand::List(WorkspacePage {
                workspace,
                page,
            })) => page.write(
                project.list_workspace_entrypoints(&workspace.id(&project)?, page.pagination())?,
            ),
            WorkspaceCommand::Entrypoint(EntrypointCommand::Export(
                EntrypointExportCommand::List { entrypoint, page },
            )) => {
                let result = project.list_workspace_entrypoint_exports(
                    &entrypoint_id(&project, &entrypoint)?,
                    page.pagination(),
                )?;
                for diagnostic in result.diagnostics {
                    eprintln!("warning: {diagnostic}");
                }
                page.write(result.page)
            }
            WorkspaceCommand::Entrypoint(EntrypointCommand::Export(
                EntrypointExportCommand::Dependent(EntrypointExportDependentCommand::List {
                    entrypoint,
                    imported,
                    page,
                }),
            )) => {
                page.write_export_dependents(project.list_workspace_entrypoint_export_dependents(
                    &entrypoint_id(&project, &entrypoint)?,
                    &imported,
                    page.pagination(),
                )?)
            }
            WorkspaceCommand::Module(WorkspaceModuleCommand::List(WorkspacePage {
                workspace,
                page,
            })) => page.write(
                project.list_workspace_modules(&workspace.id(&project)?, page.pagination())?,
            ),
            WorkspaceCommand::Component(WorkspaceComponentCommand::List(WorkspacePage {
                workspace,
                page,
            })) => {
                let result = project
                    .list_workspace_components(&workspace.id(&project)?, page.pagination())?;
                for diagnostic in result.diagnostics {
                    eprintln!("warning: {diagnostic}");
                }
                page.write(result.page)
            }
            WorkspaceCommand::Package(WorkspacePackageCommand::List(WorkspacePage {
                workspace,
                page,
            })) => page.write(
                project.list_workspace_packages(&workspace.id(&project)?, page.pagination())?,
            ),
        },
        Command::Batch(_) => unreachable!("batch commands are dispatched before opening a project"),
    }
}

fn run_batch(root: PathBuf, batch: BatchCommand) -> Result<()> {
    let BatchCommand::Export(BatchExportCommand::Impact(BatchImpactCommand::List {
        manifest,
        prop,
        strict,
        page,
    })) = batch;
    let manifest_path = if manifest.is_absolute() {
        manifest
    } else {
        root.join(manifest)
    };
    let contents = std::fs::read(&manifest_path)
        .with_context(|| format!("read batch manifest {}", manifest_path.display()))?;
    let manifest: BatchManifest = serde_json::from_slice(&contents)
        .with_context(|| format!("parse batch manifest {}", manifest_path.display()))?;
    ensure!(
        !manifest.repositories.is_empty(),
        "batch manifest must include at least one repository"
    );
    let base = manifest_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut reports = Vec::new();
    for repository in manifest.repositories {
        ensure!(
            !repository.name.is_empty() && !repository.commit.is_empty(),
            "batch repository name and commit must be non-empty"
        );
        let target = BatchTarget {
            package: repository.package.clone(),
            version: repository.version.clone(),
            subpath: repository.subpath.clone(),
            binding: repository.binding.clone(),
        };
        let repository_root = if repository.root.is_absolute() {
            repository.root.clone()
        } else {
            base.join(&repository.root)
        };
        let report = Project::open(&repository_root)
            .and_then(|project| {
                project.list_package_export_impact(
                    &repository.package,
                    &repository.version,
                    &repository.subpath,
                    &repository.binding,
                    prop.as_deref(),
                    false,
                    page.pagination(),
                )
            })
            .map(|report| {
                let report = PackageExportImpactResponse::new(report, &page);
                let unresolved =
                    !matches!(&report.target.resolution, query::TargetResolution::Resolved);
                let error = if strict && (unresolved || !report.coverage.complete) {
                    Some("target resolution or scan coverage is incomplete".to_owned())
                } else {
                    None
                };
                (report, error)
            })
            .map_err(|error| format!("{error:#}"));
        let (report, error) = match report {
            Ok((report, error)) => (Some(report), error),
            Err(error) => (None, Some(error)),
        };
        reports.push(BatchRepositoryResult {
            repository: repository.name,
            root: repository.root.to_string_lossy().into_owned(),
            commit: repository.commit,
            target,
            report,
            error,
        });
    }
    write_json(&reports)?;
    ensure!(
        reports.iter().all(|report| report.error.is_none()),
        "one or more batch impact analyses failed"
    );
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
