use std::{io, num::NonZeroUsize, path::PathBuf, process::ExitCode};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use query::{EntrypointId, Project, WorkspaceId};
use serde::Serialize;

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
    /// Query imports or exports of a JavaScript or TypeScript module
    #[command(subcommand)]
    Module(ModuleCommand),
    #[command(subcommand)]
    Package(PackageCommand),
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
}

#[derive(Subcommand)]
enum PackageCommand {
    /// List direct external packages across the project
    List,
}

#[derive(Subcommand)]
enum ModuleCommand {
    /// Query static import bindings
    #[command(subcommand)]
    Import(ModuleList),
    /// Query named and default exports
    #[command(subcommand)]
    Export(ModuleList),
}

#[derive(Subcommand)]
enum ModuleList {
    /// List bindings in the selected module
    List {
        /// Module ID, or its file path relative to the project root
        module: String,
    },
}

#[derive(Subcommand)]
enum WorkspaceCommand {
    /// List the workspaces in the project
    List(Page),
    /// Get a workspace by ID, path, or name
    Get(WorkspaceSelector),
    #[command(subcommand)]
    Dependency(WorkspaceList),
    #[command(subcommand)]
    Entrypoint(EntrypointCommand),
    #[command(subcommand)]
    Module(WorkspaceModuleCommand),
    #[command(subcommand)]
    Package(WorkspaceList),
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
enum WorkspaceList {
    /// List rows for the selected workspace
    List(WorkspaceSelector),
}

#[derive(Subcommand)]
enum WorkspaceModuleCommand {
    /// List modules owned by the selected workspace
    List {
        #[command(flatten)]
        workspace: WorkspaceSelector,
        #[command(flatten)]
        page: Page,
    },
}

#[derive(Subcommand)]
enum EntrypointCommand {
    /// List the public entrypoints of the selected workspace
    List(WorkspaceSelector),
    #[command(subcommand)]
    Export(EntrypointExportCommand),
}

#[derive(Subcommand)]
enum EntrypointExportCommand {
    /// List the exports of a workspace entrypoint
    List {
        /// Entrypoint ID, or <workspace ID, path, or name>#<subpath>
        entrypoint: String,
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
    fn range(&self, len: usize) -> std::ops::Range<usize> {
        let Some(page) = self.page else {
            return 0..len;
        };
        let size = self.per_page.map_or(10, NonZeroUsize::get);
        let start = (page.get() - 1).saturating_mul(size).min(len);
        start..start.saturating_add(size).min(len)
    }
}

fn write_json(value: &(impl Serialize + ?Sized)) -> Result<()> {
    use std::io::Write;
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let project = Project::open(cli.root)?;
    match cli.command {
        Command::Module(ModuleCommand::Import(ModuleList::List { module })) => {
            let id = module
                .parse()
                .or_else(|_| project.module_id_for_path(&module))?;
            write_json(&project.list_imports(&id)?)
        }
        Command::Module(ModuleCommand::Export(ModuleList::List { module })) => {
            let id = module
                .parse()
                .or_else(|_| project.module_id_for_path(&module))?;
            write_json(&project.list_exports(&id)?)
        }
        Command::Package(PackageCommand::List) => write_json(&project.list_packages()?),
        Command::Workspace(command) => match command {
            WorkspaceCommand::List(page) => {
                if page.page.is_none() {
                    return write_json(&project.list_workspaces()?);
                }
                let rows = project.workspaces();
                let range = page.range(rows.len());
                write_json(
                    &rows
                        .skip(range.start)
                        .take(range.len())
                        .collect::<Result<Vec<_>>>()?,
                )
            }
            WorkspaceCommand::Get(workspace) => {
                write_json(&project.lookup_workspace(&workspace.workspace)?)
            }
            WorkspaceCommand::Dependency(WorkspaceList::List(workspace)) => {
                write_json(&project.list_workspace_dependencies(&workspace.id(&project)?)?)
            }
            WorkspaceCommand::Entrypoint(EntrypointCommand::List(workspace)) => {
                write_json(&project.list_workspace_entrypoints(&workspace.id(&project)?)?)
            }
            WorkspaceCommand::Entrypoint(EntrypointCommand::Export(
                EntrypointExportCommand::List { entrypoint },
            )) => write_json(
                &project
                    .list_workspace_entrypoint_exports(&entrypoint_id(&project, &entrypoint)?)?,
            ),
            WorkspaceCommand::Module(WorkspaceModuleCommand::List { workspace, page }) => {
                let rows = project.list_workspace_modules(&workspace.id(&project)?)?;
                write_json(&rows[page.range(rows.len())])
            }
            WorkspaceCommand::Package(WorkspaceList::List(workspace)) => {
                write_json(&project.list_workspace_packages(&workspace.id(&project)?)?)
            }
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
