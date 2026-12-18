use std::{io, num::NonZeroUsize, path::PathBuf, process::ExitCode};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use query::{ComponentId, EntrypointId, ListPage, ModuleId, Pagination, Project, WorkspaceId};
use serde::Serialize;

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
    /// Trace CSS Modules selectors through JSX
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
    /// List a component's dependencies
    List {
        /// Component ID, or a module ID or path followed by # and a binding name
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
    /// Query how often project components render each component
    #[command(subcommand)]
    Reuse(ComponentReuseCommand),
    /// Query the JSX consumers of a component or prop
    #[command(subcommand)]
    Impact(ComponentImpactCommand),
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
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Subcommand)]
enum StyleCommand {
    /// List class uses, downstream renders, and possible declaration overrides
    Impact {
        /// Project-relative .module.css path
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
struct ListResponse<T> {
    rows: Vec<T>,
    total_rows: usize,
    page: usize,
    page_size: usize,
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
    if let Command::Component(ComponentCommand::Diff(options)) = cli.command {
        let diff = query::diff_components(&cli.root, options.base.as_deref(), &options.head)?;
        for diagnostic in &diff.diagnostics {
            eprintln!("warning: {diagnostic} (omitted from both revisions)");
        }
        return write_json(&diff);
    }
    let project = Project::open(cli.root)?;
    let module_id = |module: &str| -> Result<ModuleId> {
        module
            .parse()
            .or_else(|_| project.module_id_for_path(module))
    };
    match cli.command {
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
            page,
        })) => {
            let result = project.list_component_impact(
                &component,
                package.as_deref(),
                prop.as_deref(),
                page.pagination(),
            )?;
            for diagnostic in result.diagnostics {
                eprintln!("warning: {diagnostic}");
            }
            page.write(result.page)
        }
        Command::Component(ComponentCommand::Impact(ComponentImpactCommand::ListMany {
            components,
            package,
            prop,
            page,
        })) => {
            let result = project.list_component_impacts(
                &components,
                package.as_deref(),
                prop.as_deref(),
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
            page,
        })) => {
            use std::io::{BufRead, Write};

            let session = project.component_impact_session()?;
            for diagnostic in session.diagnostics() {
                eprintln!("warning: {diagnostic}");
            }
            let mut out = io::stdout().lock();
            for (index, line) in io::stdin().lock().lines().enumerate() {
                let context = || format!("impact selector on stdin line {}", index + 1);
                let line = line.with_context(context)?;
                let result = session
                    .list(
                        &line,
                        package.as_deref(),
                        prop.as_deref(),
                        page.pagination(),
                    )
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
            } else {
                let (module, binding) = component_selector(&component)?;
                project.list_component_dependencies(
                    &module_id(module)?,
                    binding,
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
        }))) => page.write(project.list_exports(&module_id(&module)?, page.pagination())?),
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
            page.write(project.list_package_entrypoints(&package, &version, page.pagination())?)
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
        ))) => page.write(project.list_package_entrypoint_exports(
            &package,
            &version,
            &subpath,
            page.pagination(),
        )?),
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
            )) => page.write(project.list_workspace_entrypoint_exports(
                &entrypoint_id(&project, &entrypoint)?,
                page.pagination(),
            )?),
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
    }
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
