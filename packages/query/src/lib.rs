use anyhow::{Context, Result, ensure};
use napi::{Env, Task, bindgen_prelude::AsyncTask};
use napi_derive::napi;
use query::{ComponentId, EntrypointId, ListPage, ModuleId, Pagination, Project, WorkspaceId};

mod types;
pub use types::*;

struct Paging {
    number: usize,
    size: Option<usize>,
}

impl Paging {
    fn new(page: Option<f64>, page_size: Option<f64>) -> Result<Self> {
        let page = count(page, "page")?;
        let page_size = count(page_size, "pageSize")?;
        ensure!(page != Some(0), "page must be positive");
        ensure!(page_size != Some(0), "pageSize must be positive");
        ensure!(
            page.is_some() || page_size.is_none(),
            "pageSize requires page"
        );
        Ok(Self {
            number: page.unwrap_or(1),
            size: page.map(|_| page_size.unwrap_or(10)),
        })
    }

    fn pagination(&self) -> Pagination {
        Pagination::new(
            (self.number - 1).saturating_mul(self.size.unwrap_or(0)),
            self.size,
        )
    }
}

/// Reads a JavaScript number that must be a whole, non-negative count.
fn count(value: Option<f64>, name: &str) -> Result<Option<usize>> {
    value
        .map(|value| {
            ensure!(
                value >= 0.0 && value.fract() == 0.0 && value <= u32::MAX as f64,
                "{name} must be a non-negative integer"
            );
            Ok(value as usize)
        })
        .transpose()
}

fn int(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

macro_rules! page {
    ($doc:literal, $name:ident, $row:ident) => {
        #[doc = $doc]
        #[napi(object, object_from_js = false)]
        pub struct $name {
            pub rows: Vec<$row>,
            /// The number of rows across every page.
            pub total_rows: u32,
            /// The 1-based page these rows come from.
            pub page: u32,
            /// The requested page size, or `totalRows` when every row is returned.
            pub page_size: u32,
            /// Problems the query skipped over, such as modules that failed to parse.
            pub diagnostics: Vec<String>,
        }

        impl $name {
            fn new<T>(
                paging: &Paging,
                list: ListPage<T>,
                diagnostics: Vec<String>,
                map: impl FnMut(T) -> $row,
            ) -> Self {
                Self {
                    total_rows: int(list.total_rows),
                    page: int(paging.number),
                    page_size: int(paging.size.unwrap_or(list.total_rows)),
                    rows: list.rows.into_iter().map(map).collect(),
                    diagnostics,
                }
            }
        }
    };
}

page!("A page of workspaces.", WorkspacePage, Workspace);
page!(
    "A page of workspace modules.",
    WorkspaceModulePage,
    WorkspaceModule
);
page!(
    "A page of workspace dependencies.",
    WorkspaceDependencyPage,
    WorkspaceDependency
);
page!("A page of packages.", PackagePage, Package);
page!(
    "A page of workspace entrypoints.",
    WorkspaceEntrypointPage,
    WorkspaceEntrypoint
);
page!(
    "A page of package entrypoints.",
    PackageEntrypointPage,
    PackageEntrypoint
);
page!("A page of imports.", ImportPage, Import);
page!("A page of exports.", ExportPage, Export);
page!(
    "A page of module dependencies.",
    ModuleDependencyPage,
    ModuleDependency
);
page!(
    "A page of components defined in one module.",
    ComponentPage,
    Component
);
page!(
    "A page of components defined in a project or workspace.",
    ProjectComponentPage,
    ProjectComponent
);
page!(
    "A page of component dependencies.",
    ComponentDependencyPage,
    ComponentDependency
);
page!(
    "A page of reused components.",
    ComponentReusePage,
    ComponentReuse
);
page!(
    "A page of affected components.",
    ComponentImpactPage,
    ComponentImpact
);

/// Impact results in the same order as the requested component selectors.
#[napi(object, object_from_js = false)]
pub struct ComponentImpactBatch {
    pub pages: Vec<ComponentImpactPage>,
    /// Problems shared across the batch, such as modules that failed to parse.
    pub diagnostics: Vec<String>,
}

page!(
    "A page of public component export candidates.",
    ComponentExportCandidatePage,
    ComponentExportCandidate
);
page!(
    "A page of package dependents.",
    PackageDependentPage,
    PackageDependent
);
page!(
    "A page of used package entrypoints.",
    UsedPackageEntrypointPage,
    UsedPackageEntrypoint
);
page!(
    "A page of used package exports.",
    UsedPackageExportPage,
    UsedPackageExport
);

type Run<T> = Box<dyn FnOnce(&Project) -> Result<T> + Send>;

macro_rules! task {
    ($task:ident, $output:ty) => {
        pub struct $task {
            root: String,
            run: Option<Run<$output>>,
        }

        impl $task {
            fn spawn(
                root: String,
                run: impl FnOnce(&Project) -> Result<$output> + Send + 'static,
            ) -> AsyncTask<Self> {
                AsyncTask::new(Self {
                    root,
                    run: Some(Box::new(run)),
                })
            }
        }

        #[napi]
        impl Task for $task {
            type Output = $output;
            type JsValue = $output;

            fn compute(&mut self) -> napi::Result<Self::Output> {
                let run = self.run.take().context("query already ran");
                run.and_then(|run| run(&Project::open(&self.root)?))
                    .map_err(|error| napi::Error::from_reason(format!("{error:#}")))
            }

            fn resolve(&mut self, _: Env, output: Self::Output) -> napi::Result<Self::JsValue> {
                Ok(output)
            }
        }
    };
}

task!(WorkspaceTask, Workspace);
task!(WorkspacePageTask, WorkspacePage);
task!(WorkspaceModulePageTask, WorkspaceModulePage);
task!(WorkspaceDependencyPageTask, WorkspaceDependencyPage);
task!(PackagePageTask, PackagePage);
task!(WorkspaceEntrypointPageTask, WorkspaceEntrypointPage);
task!(PackageEntrypointPageTask, PackageEntrypointPage);
task!(ModuleSourceTask, ModuleSource);
task!(ImportPageTask, ImportPage);
task!(ExportPageTask, ExportPage);
task!(ModuleDependencyPageTask, ModuleDependencyPage);
task!(ComponentPageTask, ComponentPage);
task!(ProjectComponentPageTask, ProjectComponentPage);
task!(ComponentPropsTask, ComponentProps);
task!(RenderNodesTask, Vec<RenderNode>);
task!(ComponentDependencyPageTask, ComponentDependencyPage);
task!(ComponentReusePageTask, ComponentReusePage);
task!(ComponentImpactPageTask, ComponentImpactPage);
task!(
    ComponentExportCandidatePageTask,
    ComponentExportCandidatePage
);
task!(ComponentImpactBatchTask, ComponentImpactBatch);
task!(StyleImpactPageTask, StyleImpactPage);
task!(CssSelectorPageTask, CssSelectorPage);
task!(PackageDependentPageTask, PackageDependentPage);
task!(PackageExportImpactTask, PackageExportImpactReport);
task!(UsedPackageEntrypointPageTask, UsedPackageEntrypointPage);
task!(UsedPackageExportPageTask, UsedPackageExportPage);
task!(PackageUsageTask, PackageUsage);

fn workspace_id(project: &Project, selector: &str) -> Result<WorkspaceId> {
    Ok(project.lookup_workspace(selector)?.id)
}

fn module_id(project: &Project, module: &str) -> Result<ModuleId> {
    module
        .parse()
        .or_else(|_| project.module_id_for_path(module))
}

fn entrypoint_id(project: &Project, entrypoint: &str) -> Result<EntrypointId> {
    if let Ok(id) = entrypoint.parse() {
        return Ok(id);
    }
    let (workspace, subpath) = entrypoint
        .rsplit_once('#')
        .context("expected an entrypoint ID or workspace#subpath")?;
    Ok(EntrypointId::new(
        workspace_id(project, workspace)?,
        subpath,
    ))
}

enum ComponentSelector<'a> {
    Id(ComponentId),
    Binding(ModuleId, &'a str),
}

fn component<'a>(project: &Project, component: &'a str) -> Result<ComponentSelector<'a>> {
    if let Ok(id) = component.parse() {
        return Ok(ComponentSelector::Id(id));
    }
    let (module, binding) = component
        .rsplit_once('#')
        .context("expected a component ID or module#binding")?;
    Ok(ComponentSelector::Binding(
        module_id(project, module)?,
        binding,
    ))
}

/// Lists the workspaces in a project, starting with the root workspace.
#[napi]
pub fn list_workspaces(options: ProjectPageOptions) -> AsyncTask<WorkspacePageTask> {
    WorkspacePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_workspaces(paging.pagination())?;
        Ok(WorkspacePage::new(
            &paging,
            list,
            Vec::new(),
            Workspace::from,
        ))
    })
}

/// Finds a workspace by its ID, `package.json` name, or project-relative path.
#[napi]
pub fn lookup_workspace(options: WorkspaceOptions) -> AsyncTask<WorkspaceTask> {
    WorkspaceTask::spawn(options.root, move |project| {
        Ok(project.lookup_workspace(&options.workspace)?.into())
    })
}

/// Lists the modules that a workspace owns.
#[napi]
pub fn list_workspace_modules(options: WorkspacePageOptions) -> AsyncTask<WorkspaceModulePageTask> {
    WorkspaceModulePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_workspace_modules(
            &workspace_id(project, &options.workspace)?,
            paging.pagination(),
        )?;
        Ok(WorkspaceModulePage::new(
            &paging,
            list,
            Vec::new(),
            WorkspaceModule::from,
        ))
    })
}

/// Lists the components defined in a workspace's modules.
#[napi]
pub fn list_workspace_components(
    options: WorkspacePageOptions,
) -> AsyncTask<ProjectComponentPageTask> {
    ProjectComponentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_workspace_components(
            &workspace_id(project, &options.workspace)?,
            paging.pagination(),
        )?;
        Ok(ProjectComponentPage::new(
            &paging,
            result.page,
            result.diagnostics,
            ProjectComponent::from,
        ))
    })
}

/// Lists the dependencies a workspace declares in its `package.json`.
#[napi]
pub fn list_workspace_dependencies(
    options: WorkspacePageOptions,
) -> AsyncTask<WorkspaceDependencyPageTask> {
    WorkspaceDependencyPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_workspace_dependencies(
            &workspace_id(project, &options.workspace)?,
            paging.pagination(),
        )?;
        Ok(WorkspaceDependencyPage::new(
            &paging,
            list,
            Vec::new(),
            WorkspaceDependency::from,
        ))
    })
}

/// Lists the installed packages a workspace resolves through the lockfile.
#[napi]
pub fn list_workspace_packages(options: WorkspacePageOptions) -> AsyncTask<PackagePageTask> {
    PackagePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_workspace_packages(
            &workspace_id(project, &options.workspace)?,
            paging.pagination(),
        )?;
        Ok(PackagePage::new(&paging, list, Vec::new(), Package::from))
    })
}

/// Lists the public entrypoints a workspace exposes through its `package.json`.
#[napi]
pub fn list_workspace_entrypoints(
    options: WorkspacePageOptions,
) -> AsyncTask<WorkspaceEntrypointPageTask> {
    WorkspaceEntrypointPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_workspace_entrypoints(
            &workspace_id(project, &options.workspace)?,
            paging.pagination(),
        )?;
        Ok(WorkspaceEntrypointPage::new(
            &paging,
            list,
            Vec::new(),
            WorkspaceEntrypoint::from,
        ))
    })
}

/// Lists the exports of a workspace entrypoint, given its ID or `workspace#subpath`.
#[napi]
pub fn list_workspace_entrypoint_exports(
    options: WorkspaceEntrypointOptions,
) -> AsyncTask<ExportPageTask> {
    ExportPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_workspace_entrypoint_exports(
            &entrypoint_id(project, &options.entrypoint)?,
            paging.pagination(),
        )?;
        Ok(ExportPage::new(
            &paging,
            result.page,
            result.diagnostics,
            Export::from,
        ))
    })
}

/// Lists the modules that use an export through a workspace's public entrypoint.
#[napi]
pub fn list_workspace_entrypoint_export_dependents(
    options: WorkspaceEntrypointExportDependentsOptions,
) -> AsyncTask<WorkspaceModulePageTask> {
    WorkspaceModulePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_workspace_entrypoint_export_dependents(
            &entrypoint_id(project, &options.entrypoint)?,
            &options.imported,
            paging.pagination(),
        )?;
        Ok(WorkspaceModulePage::new(
            &paging,
            result.page,
            result.diagnostics,
            WorkspaceModule::from,
        ))
    })
}

/// Reads a module's source, given its ID or project-relative path.
#[napi]
pub fn module_source(options: ModuleSourceOptions) -> AsyncTask<ModuleSourceTask> {
    ModuleSourceTask::spawn(options.root, move |project| {
        Ok(project
            .module_source(&module_id(project, &options.module)?)?
            .into())
    })
}

/// Lists a module's imports, given its ID or project-relative path.
#[napi]
pub fn list_module_imports(options: ModulePageOptions) -> AsyncTask<ImportPageTask> {
    ImportPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list =
            project.list_imports(&module_id(project, &options.module)?, paging.pagination())?;
        Ok(ImportPage::new(&paging, list, Vec::new(), Import::from))
    })
}

/// Lists a module's exports, given its ID or project-relative path.
#[napi]
pub fn list_module_exports(options: ModulePageOptions) -> AsyncTask<ExportPageTask> {
    ExportPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result =
            project.list_exports(&module_id(project, &options.module)?, paging.pagination())?;
        Ok(ExportPage::new(
            &paging,
            result.page,
            result.diagnostics,
            Export::from,
        ))
    })
}

/// Lists the modules that import or re-export a binding, including through local re-exports.
#[napi]
pub fn list_module_export_dependents(
    options: ModuleExportDependentsOptions,
) -> AsyncTask<WorkspaceModulePageTask> {
    WorkspaceModulePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_module_export_dependents(
            &module_id(project, &options.module)?,
            &options.imported,
            paging.pagination(),
        )?;
        Ok(WorkspaceModulePage::new(
            &paging,
            result.page,
            result.diagnostics,
            WorkspaceModule::from,
        ))
    })
}

/// Lists the modules a module depends on, at their shortest import distance.
#[napi]
pub fn list_module_dependencies(
    options: ModuleDependencyOptions,
) -> AsyncTask<ModuleDependencyPageTask> {
    ModuleDependencyPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_dependencies(
            &module_id(project, &options.module)?,
            count(options.max_depth, "maxDepth")?,
            paging.pagination(),
        )?;
        Ok(ModuleDependencyPage::new(
            &paging,
            list,
            Vec::new(),
            ModuleDependency::from,
        ))
    })
}

/// Lists the components a module defines, given its ID or project-relative path.
#[napi]
pub fn list_module_components(options: ModulePageOptions) -> AsyncTask<ComponentPageTask> {
    ComponentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let module = module_id(project, &options.module)?;
        let path = project.module_source(&module)?.path;
        let list = project.list_components(&module, paging.pagination())?;
        Ok(ComponentPage::new(&paging, list, Vec::new(), |component| {
            Component::new(component, &path)
        }))
    })
}

/// Lists the components defined anywhere in the project.
#[napi]
pub fn list_project_components(options: ProjectPageOptions) -> AsyncTask<ProjectComponentPageTask> {
    ProjectComponentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_project_components(paging.pagination())?;
        Ok(ProjectComponentPage::new(
            &paging,
            result.page,
            result.diagnostics,
            ProjectComponent::from,
        ))
    })
}

/// Gets a component's declared props, given its ID or `module#binding`.
#[napi]
pub fn component_props(options: ComponentOptions) -> AsyncTask<ComponentPropsTask> {
    ComponentPropsTask::spawn(options.root, move |project| {
        let props = match component(project, &options.component)? {
            ComponentSelector::Id(id) => project.props_by_id(&id)?,
            ComponentSelector::Binding(module, binding) => project.props(&module, binding)?,
        };
        Ok(props.into())
    })
}

/// Lists the JSX trees a component may return, given its ID or `module#binding`.
#[napi]
pub fn component_render(options: ComponentOptions) -> AsyncTask<RenderNodesTask> {
    RenderNodesTask::spawn(options.root, move |project| {
        let nodes = match component(project, &options.component)? {
            ComponentSelector::Id(id) => project.render_by_id(&id)?,
            ComponentSelector::Binding(module, binding) => project.render(&module, binding)?,
        };
        Ok(nodes.into_iter().map(RenderNode::from).collect())
    })
}

/// Lists the components a component references, directly or transitively, at their
/// shortest reference distance. Any reference counts, not only a JSX render. The
/// selector can also name a non-component value, or a module alone to start from
/// its exports and top-level statements.
#[napi]
pub fn list_component_dependencies(
    options: ComponentDependencyOptions,
) -> AsyncTask<ComponentDependencyPageTask> {
    ComponentDependencyPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let max_depth = count(options.max_depth, "maxDepth")?;
        let target = &options.component;
        let selector = if target.contains('#') || target.parse::<ComponentId>().is_ok() {
            component(project, target)?
        } else {
            let module = module_id(project, target)?;
            let list = project.list_module_component_dependencies(
                &module,
                max_depth,
                paging.pagination(),
            )?;
            return Ok(ComponentDependencyPage::new(
                &paging,
                list,
                Vec::new(),
                ComponentDependency::from,
            ));
        };
        let list = match selector {
            ComponentSelector::Id(id) => {
                project.list_component_dependencies_by_id(&id, max_depth, paging.pagination())?
            }
            ComponentSelector::Binding(module, binding) => project.list_component_dependencies(
                &module,
                binding,
                max_depth,
                paging.pagination(),
            )?,
        };
        Ok(ComponentDependencyPage::new(
            &paging,
            list,
            Vec::new(),
            ComponentDependency::from,
        ))
    })
}

/// Ranks components by how many other components render them.
#[napi]
pub fn list_component_reuse(options: ProjectPageOptions) -> AsyncTask<ComponentReusePageTask> {
    ComponentReusePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_component_reuse(paging.pagination())?;
        Ok(ComponentReusePage::new(
            &paging,
            result.page,
            result.diagnostics,
            ComponentReuse::from,
        ))
    })
}

/// Lists the components that a change to a component may affect, given its
/// name, ID, or `module#binding`.
#[napi]
pub fn list_component_impact(
    options: ComponentImpactOptions,
) -> AsyncTask<ComponentImpactPageTask> {
    ComponentImpactPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let filter = query::ComponentPropFilter::from_options(
            options.prop.as_deref(),
            options.value.as_deref(),
        )?;
        let result = project.list_component_impact_with_filter(
            &options.component,
            options.package.as_deref(),
            filter,
            paging.pagination(),
        )?;
        Ok(ComponentImpactPage::new(
            &paging,
            result.page,
            result.diagnostics,
            ComponentImpact::from,
        ))
    })
}

/// Finds all package or workspace public exports matching a component name.
#[napi]
pub fn list_component_export_candidates(
    options: ComponentExportCandidateOptions,
) -> AsyncTask<ComponentExportCandidatePageTask> {
    ComponentExportCandidatePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let workspace = options
            .workspace
            .as_deref()
            .map(|workspace| workspace_id(project, workspace))
            .transpose()?;
        let list = project.list_component_export_candidates(
            options.package.as_deref(),
            workspace.as_ref(),
            &options.exported_name,
            paging.pagination(),
        )?;
        Ok(ComponentExportCandidatePage::new(
            &paging,
            list,
            Vec::new(),
            ComponentExportCandidate::from,
        ))
    })
}

/// Lists impact for multiple component selectors using one project analysis.
#[napi]
pub fn list_component_impacts(
    options: ComponentImpactsOptions,
) -> AsyncTask<ComponentImpactBatchTask> {
    ComponentImpactBatchTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let filter = query::ComponentPropFilter::from_options(
            options.prop.as_deref(),
            options.value.as_deref(),
        )?;
        let result = project.list_component_impacts_with_filter(
            &options.components,
            options.package.as_deref(),
            filter,
            paging.pagination(),
        )?;
        Ok(ComponentImpactBatch {
            pages: result
                .pages
                .into_iter()
                .map(|page| {
                    ComponentImpactPage::new(&paging, page, Vec::new(), ComponentImpact::from)
                })
                .collect(),
            diagnostics: result.diagnostics,
        })
    })
}

/// Find rules in project `.css` and `.scss` files, or list every rule.
#[napi]
pub fn list_style_selectors(options: StyleSelectorOptions) -> AsyncTask<CssSelectorPageTask> {
    CssSelectorPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let mode = if options.contains.unwrap_or(false) {
            query::SelectorMatch::Contains
        } else {
            query::SelectorMatch::Exact
        };
        let result = project.list_style_selectors(
            options.selector.as_deref(),
            mode,
            options.path.as_deref(),
            paging.pagination(),
        )?;
        Ok(CssSelectorPage {
            total_rows: int(result.page.total_rows),
            page: int(paging.number),
            page_size: int(paging.size.unwrap_or(result.page.total_rows)),
            rows: result
                .page
                .rows
                .into_iter()
                .map(CssSelector::from)
                .collect(),
            diagnostics: result.diagnostics,
        })
    })
}

/// Trace a CSS Modules selector to JSX and find possible declaration overrides.
#[napi]
pub fn list_style_impact(options: StyleImpactOptions) -> AsyncTask<StyleImpactPageTask> {
    StyleImpactPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_style_impact(
            &options.stylesheet,
            &options.selector,
            options.property.as_deref(),
            paging.pagination(),
        )?;
        Ok(StyleImpactPage {
            total_rows: int(result.page.total_rows),
            page: int(paging.number),
            page_size: int(paging.size.unwrap_or(result.page.total_rows)),
            rows: result
                .page
                .rows
                .into_iter()
                .map(StyleImpact::from)
                .collect(),
            rules: result.rules.into_iter().map(CssRule::from).collect(),
            diagnostics: result.diagnostics,
        })
    })
}

/// Lists the installed packages in the project's lockfile.
#[napi]
pub fn list_packages(options: ProjectPageOptions) -> AsyncTask<PackagePageTask> {
    PackagePageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_packages(paging.pagination())?;
        Ok(PackagePage::new(&paging, list, Vec::new(), Package::from))
    })
}

/// Lists the public entrypoints of an installed package version.
#[napi]
pub fn list_package_entrypoints(
    options: PackageVersionOptions,
) -> AsyncTask<PackageEntrypointPageTask> {
    PackageEntrypointPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_package_entrypoints(
            &options.name,
            &options.version,
            paging.pagination(),
        )?;
        Ok(PackageEntrypointPage::new(
            &paging,
            result.page,
            result.diagnostics,
            PackageEntrypoint::from,
        ))
    })
}

/// Lists the exports of one entrypoint of an installed package version.
#[napi]
pub fn list_package_entrypoint_exports(
    options: PackageEntrypointOptions,
) -> AsyncTask<ExportPageTask> {
    ExportPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_package_entrypoint_exports(
            &options.name,
            &options.version,
            &options.subpath,
            paging.pagination(),
        )?;
        Ok(ExportPage::new(
            &paging,
            result.page,
            result.diagnostics,
            Export::from,
        ))
    })
}

/// Lists the workspaces, modules, and components that depend on a package version.
#[napi]
pub fn list_package_dependents(
    options: PackageVersionOptions,
) -> AsyncTask<PackageDependentPageTask> {
    PackageDependentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_package_dependents(
            &options.name,
            &options.version,
            paging.pagination(),
        )?;
        Ok(PackageDependentPage::new(
            &paging,
            list,
            Vec::new(),
            PackageDependent::from,
        ))
    })
}

/// Lists the modules and components that import one export of a package entrypoint.
#[napi]
pub fn list_package_import_dependents(
    options: PackageExportOptions,
) -> AsyncTask<PackageDependentPageTask> {
    PackageDependentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_package_import_dependents(
            &options.name,
            &options.version,
            &options.subpath,
            &options.imported,
            paging.pagination(),
        )?;
        Ok(PackageDependentPage::new(
            &paging,
            list,
            Vec::new(),
            PackageDependent::from,
        ))
    })
}

/// Lists the entrypoints of a package version that the project imports.
#[napi]
pub fn list_used_package_entrypoints(
    options: PackageVersionOptions,
) -> AsyncTask<UsedPackageEntrypointPageTask> {
    UsedPackageEntrypointPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_used_package_entrypoints(
            &options.name,
            &options.version,
            paging.pagination(),
        )?;
        Ok(UsedPackageEntrypointPage::new(
            &paging,
            list,
            Vec::new(),
            UsedPackageEntrypoint::from,
        ))
    })
}

/// Lists the exports of a package version that the project imports.
#[napi]
pub fn list_used_package_exports(
    options: UsedPackageExportsOptions,
) -> AsyncTask<UsedPackageExportPageTask> {
    UsedPackageExportPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_used_package_exports(
            &options.name,
            &options.version,
            options.subpath.as_deref(),
            paging.pagination(),
        )?;
        Ok(UsedPackageExportPage::new(
            &paging,
            list,
            Vec::new(),
            UsedPackageExport::from,
        ))
    })
}

/// Lists the modules and components that use one package export, including
/// through re-exports.
#[napi]
pub fn list_package_export_dependents(
    options: PackageExportOptions,
) -> AsyncTask<PackageDependentPageTask> {
    PackageDependentPageTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let list = project.list_package_export_dependents(
            &options.name,
            &options.version,
            &options.subpath,
            &options.imported,
            paging.pagination(),
        )?;
        Ok(PackageDependentPage::new(
            &paging,
            list,
            Vec::new(),
            PackageDependent::from,
        ))
    })
}

#[napi(object, object_from_js = false)]
pub struct NodeParents {
    /// The workspace that contains the node, if any.
    pub workspace_id: Option<String>,
    /// The module that defines a component.
    pub module_id: Option<String>,
}

/// Reports exact package-export dependents, JSX impact, source sites, and scan coverage.
#[napi]
pub fn list_package_export_impact(
    options: PackageExportImpactOptions,
) -> AsyncTask<PackageExportImpactTask> {
    PackageExportImpactTask::spawn(options.root, move |project| {
        let paging = Paging::new(options.page, options.page_size)?;
        let result = project.list_package_export_impact(
            &options.name,
            &options.version,
            &options.subpath,
            &options.imported,
            options.prop.as_deref(),
            options.strict.unwrap_or(false),
            paging.pagination(),
        )?;
        Ok(PackageExportImpactReport {
            target: result.target.into(),
            coverage: result.coverage.into(),
            dependents: PackageDependentPage::new(
                &paging,
                result.dependents,
                Vec::new(),
                PackageDependent::from,
            ),
            trace_sites: PackageExportTraceSitePage::new(&paging, result.trace_sites),
            components: ComponentImpactPage::new(
                &paging,
                result.components,
                Vec::new(),
                ComponentImpact::from,
            ),
            sites: ComponentImpactSitePage::new(&paging, result.sites),
        })
    })
}

/// Lists every import binding and JSX site of packages whose names match
/// `packages`, such as `@primer/*`, using one project analysis.
#[napi]
pub fn list_package_usage(options: PackageUsageOptions) -> AsyncTask<PackageUsageTask> {
    PackageUsageTask::spawn(options.root, move |project| {
        Ok(project.list_package_usage(&options.packages)?.into())
    })
}

/// Gets the parent workspace and module IDs of an opaque module, component, or
/// entrypoint ID without opening the project.
#[napi]
pub fn node_parents(options: NodeParentsOptions) -> NodeParents {
    let id = options.id;
    let module_id = id.parse::<ComponentId>().ok().map(|id| id.module());
    let workspace_id = module_id
        .or_else(|| id.parse::<ModuleId>().ok())
        .and_then(|id| id.workspace())
        .or_else(|| id.parse::<EntrypointId>().ok().map(|id| id.workspace()));
    NodeParents {
        workspace_id: workspace_id.map(|id| id.to_string()),
        module_id: module_id.map(|id| id.to_string()),
    }
}
