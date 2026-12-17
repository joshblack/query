use anyhow::{Context, Result, ensure};
use napi::{Env, Task, bindgen_prelude::AsyncTask};
use napi_derive::napi;
use query::{ComponentId, EntrypointId, ListPage, ModuleId, PackageDependent, Pagination, Project};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod filter;
use filter::Filter;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Query {
    Workspaces,
    Workspace,
    WorkspaceModules,
    WorkspaceComponents,
    WorkspaceDependencies,
    WorkspacePackages,
    WorkspaceEntrypoints,
    WorkspaceEntrypointExports,
    ModuleSource,
    ModuleImports,
    ModuleExports,
    ModuleDependencies,
    ModuleComponents,
    Components,
    ComponentProps,
    ComponentRender,
    ComponentDependencies,
    ComponentReuse,
    ComponentImpact,
    Packages,
    PackageEntrypoints,
    PackageEntrypointExports,
    PackageDependents,
    PackageImportDependents,
    UsedPackageEntrypoints,
    UsedPackageExports,
    PackageExportDependents,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    query: Query,
    target: Option<String>,
    package: Option<String>,
    version: Option<String>,
    subpath: Option<String>,
    imported: Option<String>,
    prop: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
    max_depth: Option<usize>,
    filter: Option<String>,
}

struct Page {
    number: usize,
    size: Option<usize>,
    filter: Filter,
}

impl Page {
    fn new(request: &Request) -> Result<Self> {
        ensure!(request.page != Some(0), "page must be positive");
        ensure!(request.page_size != Some(0), "pageSize must be positive");
        ensure!(
            request.page.is_some() || request.page_size.is_none(),
            "pageSize requires page"
        );
        Ok(Self {
            number: request.page.unwrap_or(1),
            size: request.page.map(|_| request.page_size.unwrap_or(10)),
            filter: Filter::parse(request.filter.as_deref().unwrap_or_default())?,
        })
    }

    fn pagination(&self) -> Pagination {
        if self.filter.is_empty() {
            Pagination::new(self.offset(), self.size)
        } else {
            Pagination::default()
        }
    }

    fn offset(&self) -> usize {
        (self.number - 1).saturating_mul(self.size.unwrap_or(0))
    }

    fn value<T: Serialize>(&self, result: ListPage<T>) -> Result<Value> {
        if self.filter.is_empty() {
            self.response(result)
        } else {
            self.mapped(result, |row| Ok(serde_json::to_value(row)?))
        }
    }

    fn response<T: Serialize>(&self, result: ListPage<T>) -> Result<Value> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Response<T> {
            rows: Vec<T>,
            total_rows: usize,
            page: usize,
            page_size: usize,
        }
        Ok(serde_json::to_value(Response {
            rows: result.rows,
            total_rows: result.total_rows,
            page: self.number,
            page_size: self.size.unwrap_or(result.total_rows),
        })?)
    }

    fn located<T: Serialize>(
        &self,
        result: ListPage<T>,
        location: impl Fn(&T) -> (Option<&str>, Option<&str>),
    ) -> Result<Value> {
        self.mapped(result, |row| {
            let (module, span) = location(row);
            located(row, module, span)
        })
    }

    fn mapped<T>(&self, result: ListPage<T>, map: impl Fn(&T) -> Result<Value>) -> Result<Value> {
        if self.filter.is_empty() {
            return self.response(ListPage {
                rows: result.rows.iter().map(map).collect::<Result<_>>()?,
                total_rows: result.total_rows,
            });
        }
        let mut rows = Vec::new();
        let mut total_rows = 0;
        let offset = self.offset();
        for row in result.rows.iter().map(map) {
            let row = row?;
            if self.filter.matches(&row) {
                if total_rows >= offset && rows.len() < self.size.unwrap_or(usize::MAX) {
                    rows.push(row);
                }
                total_rows += 1;
            }
        }
        self.response(ListPage { rows, total_rows })
    }

    fn props(&self, props: &query::ComponentProps) -> Result<Value> {
        let mut rows = Vec::new();
        for prop in &props.props {
            let row = located(prop, None, Some(&prop.path))?;
            if self
                .filter
                .matches(&prop_columns(row.clone(), prop.jsdoc.as_ref()))
            {
                rows.push(row);
            }
        }
        let resolved = match &props.resolved {
            Some(resolved) => {
                let mut rows = Vec::new();
                for prop in &resolved.props {
                    if self.filter.matches(&resolved_columns(prop)?) {
                        rows.push(prop);
                    }
                }
                serde_json::json!({
                    "tsconfig": resolved.tsconfig,
                    "props": rows,
                })
            }
            None => Value::Null,
        };
        Ok(serde_json::json!({
            "type": props.props_type,
            "cast": props.cast,
            "props": rows,
            "resolved": resolved,
        }))
    }
}

/// Matches the columns the website shows for a declared prop, so filters see the
/// JSDoc fields by their displayed names instead of one nested `jsdoc` value.
fn prop_columns(mut row: Value, doc: Option<&query::JsDoc>) -> Value {
    let Some(fields) = row.as_object_mut() else {
        return row;
    };
    fields.remove("jsdoc");
    let Some(doc) = doc else {
        return row;
    };
    let tags = doc
        .tags
        .iter()
        .filter(|tag| {
            !matches!(
                tag.tag.as_str(),
                "deprecated" | "default" | "defaultValue" | "example" | "see"
            )
        })
        .map(|tag| format!("@{}", tag.tag))
        .collect::<Vec<_>>();
    let columns = [
        ("docDefault", doc.default.clone()),
        ("description", doc.description.clone()),
        (
            "deprecated",
            doc.deprecated.as_ref().map(|deprecated| {
                deprecated
                    .message
                    .clone()
                    .unwrap_or_else(|| "Deprecated".into())
            }),
        ),
        ("examples", join(&doc.examples, "\n\n")),
        ("see", join(&doc.see, "\n")),
        ("tags", join(&tags, " ")),
    ];
    for (key, value) in columns {
        if let Some(value) = value {
            fields.insert(key.into(), value.into());
        }
    }
    row
}

fn join(values: &[String], separator: &str) -> Option<String> {
    (!values.is_empty()).then(|| values.join(separator))
}

/// Matches the columns the website shows for a checker-backed prop.
fn resolved_columns(prop: &query::ResolvedProp) -> Result<Value> {
    let mut row = serde_json::to_value(prop)?;
    if let Some(fields) = row.as_object_mut() {
        fields.remove("origin");
        match &prop.origin {
            Some(query::PropOrigin::Module { module, path }) => {
                fields.insert("moduleId".into(), serde_json::to_value(module)?);
                fields.insert("modulePath".into(), path.clone().into());
            }
            Some(query::PropOrigin::Package { package }) => {
                fields.insert("package".into(), package.clone().into());
            }
            None => {
                fields.insert("package".into(), "TypeScript".into());
            }
        }
    }
    Ok(row)
}

fn located(
    row: impl Serialize,
    module_path: Option<&str>,
    span_path: Option<&str>,
) -> Result<Value> {
    let mut value = serde_json::to_value(row)?;
    if let Some(path) = module_path {
        value["modulePath"] = path.into();
    }
    if let Some(path) = span_path {
        value["spanPath"] = path.into();
    }
    Ok(value)
}

fn dependent_location(row: &PackageDependent) -> (Option<&str>, Option<&str>) {
    match row {
        PackageDependent::Module { path, .. } | PackageDependent::Component { path, .. } => {
            (Some(path), None)
        }
        PackageDependent::Workspace { .. } => (None, None),
    }
}

fn select(project: &Project, request: Request) -> Result<(Value, Vec<String>)> {
    let page = Page::new(&request)?;
    let pagination = page.pagination();
    let target = || request.target.as_deref().context("missing target");
    let module_id = |target: &str| -> Result<ModuleId> {
        target
            .parse()
            .or_else(|_| project.module_id_for_path(target))
    };
    let module = || module_id(target()?);
    let workspace = || Ok::<_, anyhow::Error>(project.lookup_workspace(target()?)?.id);
    let package = || request.package.as_deref().context("missing package");
    let version = || request.version.as_deref().context("missing version");
    let subpath = || request.subpath.as_deref().context("missing subpath");
    let mut diagnostics = Vec::new();
    let value = match request.query {
        Query::Workspaces => page.value(project.list_workspaces(pagination)?)?,
        Query::Workspace => serde_json::to_value(project.lookup_workspace(target()?)?)?,
        Query::WorkspaceModules => {
            page.value(project.list_workspace_modules(&workspace()?, pagination)?)?
        }
        Query::WorkspaceComponents => {
            let result = project.list_workspace_components(&workspace()?, pagination)?;
            diagnostics = result.diagnostics;
            page.located(result.page, |row| (None, Some(&row.path)))?
        }
        Query::WorkspaceDependencies => {
            page.value(project.list_workspace_dependencies(&workspace()?, pagination)?)?
        }
        Query::WorkspacePackages => {
            page.value(project.list_workspace_packages(&workspace()?, pagination)?)?
        }
        Query::WorkspaceEntrypoints => page.located(
            project.list_workspace_entrypoints(&workspace()?, pagination)?,
            |row| (Some(&row.path), None),
        )?,
        Query::WorkspaceEntrypointExports => {
            let target = target()?;
            let entrypoint = match target.parse::<EntrypointId>() {
                Ok(id) => id,
                Err(_) => {
                    let (workspace, subpath) = target
                        .rsplit_once('#')
                        .context("expected workspace#subpath")?;
                    EntrypointId::new(project.lookup_workspace(workspace)?.id, subpath)
                }
            };
            page.located(
                project.list_workspace_entrypoint_exports(&entrypoint, pagination)?,
                |row| (None, Some(&row.path)),
            )?
        }
        Query::ModuleSource => serde_json::to_value(project.module_source(&module()?)?)?,
        Query::ModuleImports => page
            .located(project.list_imports(&module()?, pagination)?, |row| {
                (row.source_path.as_deref(), Some(&row.path))
            })?,
        Query::ModuleExports => page
            .located(project.list_exports(&module()?, pagination)?, |row| {
                (None, Some(&row.path))
            })?,
        Query::ModuleDependencies => page.located(
            project.list_dependencies(&module()?, request.max_depth, pagination)?,
            |row| (Some(&row.path), None),
        )?,
        Query::ModuleComponents => {
            let module = module()?;
            let path = project.module_source(&module)?.path;
            page.mapped(project.list_components(&module, pagination)?, |row| {
                located(row, Some(&path), Some(&path))
            })?
        }
        Query::Components => {
            let result = project.list_project_components(pagination)?;
            diagnostics = result.diagnostics;
            page.located(result.page, |row| (None, Some(&row.path)))?
        }
        Query::ComponentReuse => {
            let result = project.list_component_reuse(pagination)?;
            diagnostics = result.diagnostics;
            page.value(result.page)?
        }
        Query::ComponentImpact => {
            let result = project.list_component_impact(
                target()?,
                request.package.as_deref(),
                request.prop.as_deref(),
                pagination,
            )?;
            diagnostics = result.diagnostics;
            page.located(result.page, |row| (None, Some(&row.path)))?
        }
        Query::ComponentProps | Query::ComponentRender | Query::ComponentDependencies => {
            let target = target()?;
            match target.parse() {
                Ok(id) => match request.query {
                    Query::ComponentProps => page.props(&project.props_by_id(&id)?)?,
                    Query::ComponentRender => serde_json::to_value(project.render_by_id(&id)?)?,
                    _ => page.located(
                        project.list_component_dependencies_by_id(
                            &id,
                            request.max_depth,
                            pagination,
                        )?,
                        |row| (Some(&row.path), None),
                    )?,
                },
                Err(_) => {
                    let (module, binding) =
                        target.rsplit_once('#').context("expected module#binding")?;
                    let module = module_id(module)?;
                    match request.query {
                        Query::ComponentProps => page.props(&project.props(&module, binding)?)?,
                        Query::ComponentRender => {
                            serde_json::to_value(project.render(&module, binding)?)?
                        }
                        _ => page.located(
                            project.list_component_dependencies(
                                &module,
                                binding,
                                request.max_depth,
                                pagination,
                            )?,
                            |row| (Some(&row.path), None),
                        )?,
                    }
                }
            }
        }
        Query::Packages => page.value(project.list_packages(pagination)?)?,
        Query::PackageEntrypoints => page.located(
            project.list_package_entrypoints(package()?, version()?, pagination)?,
            |row| (Some(&row.path), None),
        )?,
        Query::PackageEntrypointExports => page.located(
            project.list_package_entrypoint_exports(
                package()?,
                version()?,
                subpath()?,
                pagination,
            )?,
            |row| (None, Some(&row.path)),
        )?,
        Query::PackageDependents => page.located(
            project.list_package_dependents(package()?, version()?, pagination)?,
            dependent_location,
        )?,
        Query::PackageImportDependents => page.located(
            project.list_package_import_dependents(
                package()?,
                version()?,
                subpath()?,
                request
                    .imported
                    .as_deref()
                    .context("missing imported name")?,
                pagination,
            )?,
            dependent_location,
        )?,
        Query::UsedPackageEntrypoints => page.value(project.list_used_package_entrypoints(
            package()?,
            version()?,
            pagination,
        )?)?,
        Query::UsedPackageExports => page.value(project.list_used_package_exports(
            package()?,
            version()?,
            request.subpath.as_deref(),
            pagination,
        )?)?,
        Query::PackageExportDependents => page.located(
            project.list_package_export_dependents(
                package()?,
                version()?,
                subpath()?,
                request
                    .imported
                    .as_deref()
                    .context("missing imported name")?,
                pagination,
            )?,
            dependent_location,
        )?,
    };
    Ok((value, diagnostics))
}

pub struct QueryTask {
    root: String,
    request: Value,
}

#[napi(object)]
pub struct QueryResponse {
    pub data: Value,
    pub diagnostics: Vec<String>,
}

impl Task for QueryTask {
    type Output = QueryResponse;
    type JsValue = QueryResponse;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        let result = (|| {
            let request = serde_json::from_value(std::mem::take(&mut self.request))?;
            let (data, diagnostics) = select(&Project::open(&self.root)?, request)?;
            Ok::<_, anyhow::Error>(QueryResponse { data, diagnostics })
        })();
        result.map_err(|error| napi::Error::from_reason(format!("{error:#}")))
    }

    fn resolve(&mut self, _: Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

#[napi]
pub fn query_project(root: String, request: Value) -> AsyncTask<QueryTask> {
    AsyncTask::new(QueryTask { root, request })
}

#[napi(object)]
pub struct NodeParents {
    pub workspace_id: Option<String>,
    pub module_id: Option<String>,
}

#[napi]
pub fn node_parents(id: String) -> NodeParents {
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
