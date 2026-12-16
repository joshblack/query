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
enum WorkspaceCommand {
    /// List the workspaces in the project
    List(Page),
    #[command(subcommand)]
    Dependency(WorkspaceList),
    #[command(subcommand)]
    Entrypoint(EntrypointCommand),
    #[command(subcommand)]
    Module(ModuleCommand),
    #[command(subcommand)]
    Package(WorkspaceList),
}

#[derive(Args)]
struct WorkspaceSelector {
    /// Workspace ID, or its directory relative to the project root
    workspace: String,
}

impl WorkspaceSelector {
    fn id(&self) -> WorkspaceId {
        self.workspace
            .parse()
            .unwrap_or_else(|_| WorkspaceId::from_path(&self.workspace))
    }
}

/// An entrypoint ID, or `<workspace directory>#<subpath>` such as `packages/a#./feature`.
fn entrypoint_id(selector: &str) -> Result<EntrypointId> {
    if let Ok(id) = selector.parse() {
        return Ok(id);
    }
    let (workspace, subpath) = selector.rsplit_once('#').with_context(|| {
        format!("expected an entrypoint ID or <workspace>#<subpath>, got {selector:?}")
    })?;
    Ok(EntrypointId::new(
        WorkspaceId::from_path(workspace),
        subpath,
    ))
}

#[derive(Subcommand)]
enum WorkspaceList {
    /// List rows for the selected workspace
    List(WorkspaceSelector),
}

#[derive(Subcommand)]
enum ModuleCommand {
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
        /// Entrypoint ID, or <workspace>#<subpath> (for example, .#. for the root entrypoint)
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
    fn select<'a, T>(&self, rows: &'a [T]) -> &'a [T] {
        let Some(page) = self.page else {
            return rows;
        };
        let size = self.per_page.map_or(10, NonZeroUsize::get);
        let start = (page.get() - 1).saturating_mul(size).min(rows.len());
        let end = start.saturating_add(size).min(rows.len());
        &rows[start..end]
    }
}

fn write_rows(rows: &[impl Serialize]) -> Result<()> {
    use std::io::Write;
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, rows)?;
    writeln!(out)?;
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let project = Project::open(cli.root)?;
    match cli.command {
        Command::Package(PackageCommand::List) => write_rows(&project.list_packages()?),
        Command::Workspace(command) => match command {
            WorkspaceCommand::List(page) => write_rows(page.select(&project.list_workspaces())),
            WorkspaceCommand::Dependency(WorkspaceList::List(workspace)) => {
                write_rows(&project.list_workspace_dependencies(&workspace.id())?)
            }
            WorkspaceCommand::Entrypoint(EntrypointCommand::List(workspace)) => {
                write_rows(&project.list_workspace_entrypoints(&workspace.id())?)
            }
            WorkspaceCommand::Entrypoint(EntrypointCommand::Export(
                EntrypointExportCommand::List { entrypoint },
            )) => write_rows(
                &project.list_workspace_entrypoint_exports(&entrypoint_id(&entrypoint)?)?,
            ),
            WorkspaceCommand::Module(ModuleCommand::List { workspace, page }) => {
                write_rows(page.select(&project.list_workspace_modules(&workspace.id())?))
            }
            WorkspaceCommand::Package(WorkspaceList::List(workspace)) => {
                write_rows(&project.list_workspace_packages(&workspace.id())?)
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
