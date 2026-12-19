use std::{
    cell::LazyCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, btree_map::Entry},
};

use anyhow::{Context, Result, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::{ExportDefaultDeclarationKind, ImportDeclarationSpecifier, Program, Statement};
use oxc_span::Span as ByteSpan;
use serde::Serialize;

use crate::{
    ComponentId, EntrypointId, ListPage, ModuleId, PackageDependent, Pagination, Project, Span,
    WorkspaceId, WorkspaceModule,
    components::{import_member_paths, namespace_members},
    exports::ExportReader,
    packages::{parent, validate_name},
    project::ModuleReader,
    resolution::Resolver,
    syntax::{InvalidModule, SourceIndex, import_binding, parse},
};

#[derive(Debug, Serialize)]
pub struct UsedPackageEntrypoint {
    pub subpath: String,
}

#[derive(Debug, Serialize)]
pub struct UsedPackageExport {
    pub subpath: String,
    pub binding: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedModule {
    pub path: String,
    pub reason: String,
}

#[derive(Debug)]
pub struct ExportDependents {
    pub page: ListPage<WorkspaceModule>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageExportTraceSite {
    pub path: String,
    pub local_name: String,
    pub imported: String,
    pub exported: Option<String>,
    pub evidence: PackageExportTraceEvidence,
    pub span: Span,
    pub trace: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PackageExportTraceEvidence {
    Import,
    Reexport,
    StarReexport,
}

pub(crate) struct PackageUsageAnalysis {
    pub(crate) index: UsageIndex,
    pub files_scanned: usize,
    pub skipped: Vec<SkippedModule>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UsageMode {
    Entrypoints,
    Dependents,
    Impact,
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Target {
    Package(String),
    Module(String),
}

enum Usage<'a> {
    Entrypoint,
    Member(Vec<&'a str>),
    Namespace(&'a str),
    Import {
        name: &'a str,
        local: &'a str,
        exports: Vec<(&'a str, Option<Span>)>,
        span: Option<Span>,
    },
    Forward {
        name: &'a str,
        export: &'a str,
        span: Option<Span>,
    },
    Star {
        span: Option<Span>,
    },
}

#[derive(Clone)]
pub(crate) enum Consumer {
    Entrypoint,
    Member(Vec<String>),
    Namespace(String),
    Import {
        name: String,
        local: String,
        specifier: String,
        exports: Vec<(String, Option<Span>)>,
        span: Option<Span>,
    },
    Forward {
        name: String,
        export: String,
        span: Option<Span>,
    },
    Star {
        span: Option<Span>,
    },
}

pub(crate) type UsageIndex = BTreeMap<Target, BTreeMap<String, Vec<Consumer>>>;
type DependentModules<'a> = BTreeMap<&'a str, BTreeSet<(&'a str, &'a str)>>;

/// A binding reached by the trace: `name`, followed by `members` when the
/// traced export sits inside re-exported namespaces. `members` is `None`
/// once the path no longer matches the tail of any static member read, so
/// such states collapse into one and namespace cycles terminate.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct ExportBinding {
    name: String,
    members: Option<Vec<String>>,
}

/// Entry-module scoping for a trace that starts at a public entrypoint.
struct EntryScope<'a> {
    module: &'a str,
    target: Target,
}

enum UsageScope<'a> {
    External {
        package: &'a str,
        version: &'a str,
    },
    Local {
        module: &'a str,
        entrypoint: Option<&'a str>,
    },
}

impl Project {
    /// Lists package subpaths seen in static imports or re-exports, including
    /// side-effect and namespace imports. Does not require installed sources.
    pub fn list_used_package_entrypoints(
        &self,
        package: &str,
        version: &str,
        pagination: Pagination,
    ) -> Result<ListPage<UsedPackageEntrypoint>> {
        let index = self
            .package_usage(package, version, UsageMode::Entrypoints)?
            .index;
        let rows: Vec<_> = index
            .into_keys()
            .filter_map(|target| match target {
                Target::Package(subpath) => Some(UsedPackageEntrypoint { subpath }),
                Target::Module(_) => None,
            })
            .collect();
        Ok(pagination.collect(rows.into_iter()))
    }

    /// Lists named or default bindings explicitly imported or re-exported
    /// from a package. A namespace import or star export alone names no binding.
    pub fn list_used_package_exports(
        &self,
        package: &str,
        version: &str,
        subpath: Option<&str>,
        pagination: Pagination,
    ) -> Result<ListPage<UsedPackageExport>> {
        if let Some(subpath) = subpath {
            validate_subpath(subpath)?;
        }
        let index = self
            .package_usage(package, version, UsageMode::Entrypoints)?
            .index;
        let mut rows = Vec::new();
        for (target, modules) in index {
            let Target::Package(path) = target else {
                continue;
            };
            if subpath.is_some_and(|selected| selected != path) {
                continue;
            }
            let bindings: BTreeSet<_> = modules
                .into_values()
                .flatten()
                .filter_map(|consumer| match consumer {
                    Consumer::Import { name, .. } | Consumer::Forward { name, .. } => Some(name),
                    _ => None,
                })
                .collect();
            rows.extend(bindings.into_iter().map(|binding| UsedPackageExport {
                subpath: path.clone(),
                binding,
            }));
        }
        Ok(pagination.collect(rows.into_iter()))
    }

    /// Lists workspaces, modules, and components that use a package binding
    /// directly or through local ES module re-exports.
    pub fn list_package_export_dependents(
        &self,
        package: &str,
        version: &str,
        subpath: &str,
        imported: &str,
        pagination: Pagination,
    ) -> Result<ListPage<PackageDependent>> {
        validate_subpath(subpath)?;
        ensure!(!imported.is_empty(), "expected an imported binding");
        let package_analysis = self.package_usage(package, version, UsageMode::Dependents)?;
        self.package_export_dependents_from_index(
            &package_analysis.index,
            subpath,
            imported,
            pagination,
        )
    }

    pub(crate) fn package_export_dependents_from_index(
        &self,
        index: &UsageIndex,
        subpath: &str,
        imported: &str,
        pagination: Pagination,
    ) -> Result<ListPage<PackageDependent>> {
        let mut exports = ExportReader::new(self);
        let modules = dependent_modules(
            index,
            &mut exports,
            Target::Package(subpath.into()),
            imported,
            false,
            None,
        )?;

        let mut workspace_ids = HashSet::new();
        let mut module_rows = Vec::new();
        let mut component_rows = Vec::new();
        for (path, imports) in modules {
            let id = self.module_id(path);
            workspace_ids.extend(id.workspace());
            module_rows.push(PackageDependent::Module {
                id,
                path: path.into(),
            });
            let mut bindings = BTreeSet::new();
            for (specifier, name) in imports {
                bindings.extend(self.component_import_users(path, specifier, name)?);
            }
            component_rows.extend(bindings.into_iter().map(|binding| {
                PackageDependent::Component {
                    id: ComponentId::new(id, &binding),
                    path: path.into(),
                }
            }));
        }
        let mut rows = Vec::new();
        for workspace in self.manifests() {
            let (path, _) = workspace?;
            let id = WorkspaceId::from_path(path);
            if workspace_ids.contains(&id) {
                rows.push(PackageDependent::Workspace { id });
            }
        }
        rows.extend(module_rows);
        rows.extend(component_rows);
        Ok(pagination.collect(rows.into_iter()))
    }

    /// Lists modules that import or re-export a binding from this module,
    /// including consumers reached through local re-exports.
    pub fn list_module_export_dependents(
        &self,
        module: &ModuleId,
        imported: &str,
        pagination: Pagination,
    ) -> Result<ExportDependents> {
        self.module_export_dependents(&self.module_path(module)?, imported, None, pagination)
    }

    /// Lists modules that use a binding through this workspace package's
    /// public entrypoint, including consumers reached through local re-exports.
    pub fn list_workspace_entrypoint_export_dependents(
        &self,
        entrypoint: &EntrypointId,
        imported: &str,
        pagination: Pagination,
    ) -> Result<ExportDependents> {
        let (manifest, subpath, path) = self.workspace_entrypoint(entrypoint)?;
        let name = manifest
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .with_context(|| format!("workspace entrypoint {entrypoint} has no package name"))?;
        let specifier = if let Some(subpath) = subpath.strip_prefix("./") {
            format!("{name}/{subpath}")
        } else {
            name.to_owned()
        };
        self.module_export_dependents(&path, imported, Some(&specifier), pagination)
    }

    fn module_export_dependents(
        &self,
        path: &str,
        imported: &str,
        entrypoint: Option<&str>,
        pagination: Pagination,
    ) -> Result<ExportDependents> {
        ensure!(!imported.is_empty(), "expected an imported binding");
        let analysis = self.usage_analysis(
            UsageScope::Local {
                module: path,
                entrypoint,
            },
            UsageMode::Dependents,
        )?;
        // Files that failed the scan provide no exports, so a broken sibling
        // behind `export *` is reported instead of failing the query.
        let skipped: BTreeSet<_> = analysis
            .skipped
            .iter()
            .map(|module| module.path.clone())
            .collect();
        let mut exports = ExportReader::new_ignoring(self, &skipped);
        ensure!(
            exports.has_export(path, imported)?,
            "cannot resolve export {imported:?} in {path}"
        );
        let target = match entrypoint {
            Some(specifier) => Target::Package(specifier.into()),
            None => Target::Module(path.into()),
        };
        let entry = entrypoint.map(|_| EntryScope {
            module: path,
            target: target.clone(),
        });
        let mut modules =
            dependent_modules(&analysis.index, &mut exports, target, imported, true, entry)?;
        modules.remove(path);
        Ok(ExportDependents {
            page: pagination.collect(modules.into_keys().map(|path| WorkspaceModule {
                id: self.module_id(path),
                path: path.into(),
            })),
            diagnostics: analysis
                .skipped
                .into_iter()
                .map(|module| format!("{}: {}", module.path, module.reason))
                .collect(),
        })
    }

    pub(crate) fn package_usage(
        &self,
        package: &str,
        version: &str,
        mode: UsageMode,
    ) -> Result<PackageUsageAnalysis> {
        self.usage_analysis(UsageScope::External { package, version }, mode)
    }

    fn usage_analysis(
        &self,
        scope: UsageScope<'_>,
        mode: UsageMode,
    ) -> Result<PackageUsageAnalysis> {
        let (external, module, entrypoint) = match scope {
            UsageScope::External { package, version } => {
                validate_name(package)?;
                let owners: HashSet<_> = self
                    .declaring_workspaces(package, version)?
                    .iter()
                    .map(|path| WorkspaceId::from_path(path))
                    .collect();
                (Some((package, version, owners)), None, None)
            }
            UsageScope::Local { module, entrypoint } => (None, Some(module), entrypoint),
        };
        let mut versions = BTreeMap::new();
        let mut sources = BTreeMap::<String, BTreeMap<String, Option<String>>>::new();
        let files = self.module_files(".")?;
        let mut discovered = files.iter().cloned();
        let mut referenced = BTreeSet::new();
        let mut pending = VecDeque::new();
        let mut skipped = Vec::new();
        let reader = ModuleReader::new(self);
        let mut resolver = Resolver::new(self);
        let mut index = UsageIndex::new();
        while let Some(path) = discovered.next().or_else(|| pending.pop_front()) {
            let source = if files.contains(&path) {
                self.read_module(&path)?
            } else if let Some(source) = reader.read_resolved(&path)? {
                source
            } else {
                skipped.push(SkippedModule {
                    path,
                    reason: "referenced module is not readable within the project".into(),
                });
                continue;
            };
            let allocator = Allocator::default();
            let program = match parse(&allocator, &source, &path) {
                Err(error) if error.is::<InvalidModule>() => {
                    let invalid = error.downcast_ref::<InvalidModule>().unwrap();
                    skipped.push(SkippedModule {
                        path: invalid.path.clone(),
                        reason: invalid.diagnostic.clone(),
                    });
                    continue;
                }
                parsed => parsed?,
            };
            let directory = parent(&path);
            let sources = sources.entry(directory.into()).or_default();
            for (specifier, usage) in references(&program, mode, &source, module.is_some()) {
                let subpath = external
                    .as_ref()
                    .and_then(|(package, _, _)| package_subpath(package, specifier));
                if subpath.is_none()
                    && (mode == UsageMode::Entrypoints || matches!(usage, Usage::Entrypoint))
                {
                    continue;
                }
                let resolved = match sources.entry(specifier.into()) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => {
                        entry.insert(resolver.resolve(&path, specifier)?.filter(|path| {
                            files.contains(path)
                                || module == Some(path.as_str())
                                || (mode == UsageMode::Impact
                                    && !path
                                        .split('/')
                                        .any(|part| matches!(part, "node_modules" | ".git")))
                        }))
                    }
                };
                let target = if let Some(path) = resolved {
                    if mode == UsageMode::Entrypoints || matches!(usage, Usage::Entrypoint) {
                        continue;
                    }
                    if mode == UsageMode::Impact
                        && !files.contains(path)
                        && referenced.insert(path.clone())
                    {
                        pending.push_back(path.clone());
                    }
                    Target::Module(path.clone())
                } else if let (Some(subpath), Some((package, version, owners))) =
                    (subpath, &external)
                {
                    let installed = match versions.entry(directory.to_owned()) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => entry.insert(
                            self.installed_package(directory, package)?
                                .map(|(_, manifest)| manifest.version),
                        ),
                    };
                    let matched = match installed {
                        Some(installed) => installed.as_deref() == Some(*version),
                        None => self
                            .module_id(&path)
                            .workspace()
                            .is_some_and(|id| owners.contains(&id)),
                    };
                    if !matched {
                        continue;
                    }
                    Target::Package(subpath)
                } else {
                    continue;
                };
                let consumer = match usage {
                    Usage::Entrypoint => Consumer::Entrypoint,
                    Usage::Member(path) => {
                        Consumer::Member(path.into_iter().map(str::to_owned).collect())
                    }
                    Usage::Namespace(export) => Consumer::Namespace(export.into()),
                    Usage::Import {
                        name,
                        local,
                        exports,
                        span,
                    } => Consumer::Import {
                        name: name.into(),
                        local: local.into(),
                        specifier: specifier.into(),
                        exports: exports
                            .into_iter()
                            .map(|(export, span)| (export.to_owned(), span))
                            .collect(),
                        span,
                    },
                    Usage::Forward { name, export, span } => Consumer::Forward {
                        name: name.into(),
                        export: export.into(),
                        span,
                    },
                    Usage::Star { span } => Consumer::Star { span },
                };
                // Only exact entrypoint references seed the trace. Keep the
                // module edge too, for subsequent hops through local exports.
                if entrypoint == Some(specifier)
                    && matches!(&target, Target::Module(path) if module == Some(path.as_str()))
                {
                    index
                        .entry(Target::Package(specifier.into()))
                        .or_default()
                        .entry(path.clone())
                        .or_default()
                        .push(consumer.clone());
                }
                index
                    .entry(target)
                    .or_default()
                    .entry(path.clone())
                    .or_default()
                    .push(consumer);
            }
        }
        Ok(PackageUsageAnalysis {
            index,
            files_scanned: files.len() + referenced.len(),
            skipped,
        })
    }

    pub(crate) fn package_export_trace_sites(
        &self,
        index: &UsageIndex,
        package: &str,
        version: &str,
        subpath: &str,
        imported: &str,
    ) -> Result<Vec<PackageExportTraceSite>> {
        let mut pending = VecDeque::from([(
            Target::Package(subpath.into()),
            imported.to_owned(),
            vec![format!("{package}@{version}:{subpath}#{imported}")],
        )]);
        let mut visited = BTreeSet::new();
        let mut reader = ExportReader::new(self);
        let mut sites = Vec::new();
        while let Some((target, binding, trace)) = pending.pop_front() {
            if !visited.insert((target.clone(), binding.clone())) {
                continue;
            }
            let Some(consumers) = index.get(&target) else {
                continue;
            };
            for (path, uses) in consumers {
                for usage in uses {
                    match usage {
                        Consumer::Import {
                            name,
                            local,
                            exports,
                            span,
                            ..
                        } if name == &binding => {
                            let mut route = trace.clone();
                            route.push(path.clone());
                            sites.push(PackageExportTraceSite {
                                path: path.clone(),
                                local_name: local.clone(),
                                imported: name.clone(),
                                exported: None,
                                evidence: PackageExportTraceEvidence::Import,
                                span: span.expect("impact reference has a source span"),
                                trace: route.clone(),
                            });
                            for (export, span) in exports {
                                sites.push(PackageExportTraceSite {
                                    path: path.clone(),
                                    local_name: local.clone(),
                                    imported: name.clone(),
                                    exported: Some(export.clone()),
                                    evidence: PackageExportTraceEvidence::Reexport,
                                    span: span.expect("impact re-export has a source span"),
                                    trace: route.clone(),
                                });
                                pending.push_back((
                                    Target::Module(path.clone()),
                                    export.clone(),
                                    route.clone(),
                                ));
                            }
                        }
                        Consumer::Forward { name, export, span } if name == &binding => {
                            let mut route = trace.clone();
                            route.push(path.clone());
                            sites.push(PackageExportTraceSite {
                                path: path.clone(),
                                local_name: name.clone(),
                                imported: name.clone(),
                                exported: Some(export.clone()),
                                evidence: PackageExportTraceEvidence::Reexport,
                                span: span.expect("impact reference has a source span"),
                                trace: route.clone(),
                            });
                            pending.push_back((
                                Target::Module(path.clone()),
                                export.clone(),
                                route,
                            ));
                        }
                        Consumer::Star { span }
                            if binding != "default"
                                && !reader.has_explicit_export(path, &binding)? =>
                        {
                            let mut route = trace.clone();
                            route.push(path.clone());
                            sites.push(PackageExportTraceSite {
                                path: path.clone(),
                                local_name: binding.clone(),
                                imported: binding.clone(),
                                exported: Some(binding.clone()),
                                evidence: PackageExportTraceEvidence::StarReexport,
                                span: span.expect("impact reference has a source span"),
                                trace: route.clone(),
                            });
                            pending.push_back((
                                Target::Module(path.clone()),
                                binding.clone(),
                                route,
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
        sites.sort_unstable_by(|a, b| {
            (
                &a.path,
                a.span.start.line,
                a.span.start.column,
                &a.local_name,
            )
                .cmp(&(
                    &b.path,
                    b.span.start.line,
                    b.span.start.column,
                    &b.local_name,
                ))
        });
        Ok(sites)
    }
}

fn dependent_modules<'a>(
    index: &'a UsageIndex,
    exports: &mut ExportReader<'_>,
    target: Target,
    imported: &str,
    local_trace: bool,
    entry: Option<EntryScope<'_>>,
) -> Result<DependentModules<'a>> {
    // Namespace forwards only add qualifiers at the front of the path, so a
    // path can still match a read only while it is a suffix of that read's
    // members after the imported name.
    let read_suffixes: HashSet<&[String]> = index
        .values()
        .flat_map(|modules| modules.values())
        .flatten()
        .filter_map(|consumer| match consumer {
            Consumer::Member(path) => path.get(1..),
            _ => None,
        })
        .flat_map(|members| (0..members.len()).map(move |start| &members[start..]))
        .collect();
    let mut pending = VecDeque::from([(
        target,
        ExportBinding {
            name: imported.to_owned(),
            members: Some(Vec::new()),
        },
    )]);
    let mut visited = BTreeSet::new();
    let mut modules = DependentModules::new();
    while let Some((target, binding)) = pending.pop_front() {
        if !visited.insert((target.clone(), binding.clone())) {
            continue;
        }
        let Some(consumers) = index.get(&target) else {
            continue;
        };
        let name = &binding.name;
        let direct = binding.members.as_ref().is_some_and(Vec::is_empty);
        let source = match &target {
            Target::Module(module) => Some(module.as_str()),
            Target::Package(_) => entry.as_ref().map(|entry| entry.module),
        };
        for (path, uses) in consumers {
            // A trace that returns to the entry module continues through the
            // selected public specifier, not every path to that file.
            let next = match &entry {
                Some(entry) if path == entry.module => entry.target.clone(),
                _ => Target::Module(path.clone()),
            };
            let mut forward = |forwarded| {
                pending.push_back((next.clone(), forwarded));
            };
            for usage in uses {
                match usage {
                    Consumer::Import {
                        name: imported,
                        specifier,
                        exports,
                        ..
                    } if imported == name && (direct || !exports.is_empty()) => {
                        modules
                            .entry(path)
                            .or_default()
                            .insert((specifier, imported));
                        for (export, _) in exports {
                            forward(ExportBinding {
                                name: export.clone(),
                                members: binding.members.clone(),
                            });
                        }
                    }
                    Consumer::Forward {
                        name: imported,
                        export,
                        ..
                    } if imported == name => {
                        modules.entry(path).or_default();
                        forward(ExportBinding {
                            name: export.clone(),
                            members: binding.members.clone(),
                        });
                    }
                    Consumer::Star { .. }
                        if name != "default"
                            && !exports.has_explicit_export(path, name)?
                            && (!local_trace
                                || match source {
                                    Some(source) => exports.star_forwards(path, source, name)?,
                                    None => false,
                                }) =>
                    {
                        modules.entry(path).or_default();
                        forward(binding.clone());
                    }
                    Consumer::Namespace(export) => {
                        modules.entry(path).or_default();
                        let members = binding.members.as_ref().and_then(|members| {
                            let mut members = members.clone();
                            members.insert(0, name.clone());
                            read_suffixes
                                .contains(members.as_slice())
                                .then_some(members)
                        });
                        forward(ExportBinding {
                            name: export.clone(),
                            members,
                        });
                    }
                    Consumer::Member(member)
                        if binding.members.as_ref().is_some_and(|members| {
                            member
                                .split_first()
                                .is_some_and(|(first, rest)| first == name && rest == members)
                        }) =>
                    {
                        modules.entry(path).or_default();
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(modules)
}

fn references<'a>(
    program: &'a Program<'a>,
    mode: UsageMode,
    source_text: &str,
    local_trace: bool,
) -> Vec<(&'a str, Usage<'a>)> {
    let positions = LazyCell::new(|| SourceIndex::new(source_text));
    let span = |span: ByteSpan| {
        (mode == UsageMode::Impact).then(|| positions.span(span.start as usize, span.end as usize))
    };
    let trace = mode != UsageMode::Entrypoints;
    let mut local_exports = BTreeMap::<&str, Vec<(&str, Option<Span>)>>::new();
    if trace {
        for statement in &program.body {
            match statement {
                Statement::ExportNamedDeclaration(node) => {
                    for item in &node.specifiers {
                        local_exports
                            .entry(item.local.name().as_str())
                            .or_default()
                            .push((item.exported.name().as_str(), span(item.span)));
                    }
                }
                Statement::ExportDefaultDeclaration(node) => {
                    if let ExportDefaultDeclarationKind::Identifier(local) = &node.declaration {
                        local_exports
                            .entry(local.name.as_str())
                            .or_default()
                            .push(("default", span(node.span)));
                    }
                }
                _ => {}
            }
        }
    }
    let has_namespace = trace
        && program.body.iter().any(|statement| {
            let Statement::ImportDeclaration(node) = statement else {
                return false;
            };
            node.specifiers.iter().flatten().any(|item| {
                matches!(
                    item,
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(_)
                )
            })
        });
    let namespaces = if has_namespace && !local_trace {
        namespace_members(program)
    } else {
        HashMap::new()
    };
    let member_paths = if local_trace
        && program
            .body
            .iter()
            .any(|statement| matches!(statement, Statement::ImportDeclaration(_)))
    {
        import_member_paths(program)
    } else {
        HashMap::new()
    };
    let mut rows = Vec::new();
    for statement in &program.body {
        match statement {
            Statement::ImportDeclaration(node) => {
                let Some(source) = node.source.value.as_str() else {
                    continue;
                };
                if node.specifiers.iter().flatten().all(|item| {
                    matches!(
                        item,
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(_)
                    )
                }) {
                    rows.push((source, Usage::Entrypoint));
                }
                for item in node.specifiers.iter().flatten() {
                    let (local, name, _) = import_binding(item);
                    let namespace = matches!(
                        item,
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(_)
                    );
                    if let Some(paths) = member_paths.get(local) {
                        rows.extend(paths.iter().map(|path| {
                            let mut binding =
                                Vec::with_capacity(path.len() + usize::from(!namespace));
                            if !namespace {
                                binding.push(name);
                            }
                            binding.extend_from_slice(path);
                            (source, Usage::Member(binding))
                        }));
                    }
                    if !namespace {
                        rows.push((
                            source,
                            Usage::Import {
                                name,
                                local,
                                exports: local_exports.get(local).cloned().unwrap_or_default(),
                                span: span(node.span),
                            },
                        ));
                    } else if local_trace {
                        if let Some(exports) = local_exports.get(local) {
                            rows.extend(
                                exports
                                    .iter()
                                    .map(|(export, _)| (source, Usage::Namespace(export))),
                            );
                        }
                    } else if let Some(members) = namespaces.get(local) {
                        rows.extend(members.iter().map(|&name| {
                            (
                                source,
                                Usage::Import {
                                    name,
                                    local,
                                    exports: Vec::new(),
                                    span: span(node.span),
                                },
                            )
                        }));
                    }
                }
            }
            Statement::ExportFromDeclaration(node) => {
                let Some(source) = node.source.value.as_str() else {
                    continue;
                };
                if node.specifiers.is_empty() {
                    rows.push((source, Usage::Entrypoint));
                }
                for item in &node.specifiers {
                    rows.push((
                        source,
                        Usage::Forward {
                            name: item.local.name().as_str(),
                            export: item.exported.name().as_str(),
                            span: span(item.span),
                        },
                    ));
                }
            }
            Statement::ExportAllDeclaration(node) => {
                if let Some(source) = node.source.value.as_str() {
                    rows.push((
                        source,
                        if node.exported.is_none() {
                            Usage::Star {
                                span: span(node.span),
                            }
                        } else if let Some(export) = node.exported.as_ref().filter(|_| local_trace)
                        {
                            Usage::Namespace(export.name().as_str())
                        } else {
                            Usage::Entrypoint
                        },
                    ));
                }
            }
            _ => {}
        }
    }
    rows
}

pub(crate) fn package_subpath(package: &str, specifier: &str) -> Option<String> {
    if specifier == package {
        return Some(".".into());
    }
    let subpath = specifier.strip_prefix(package)?.strip_prefix('/')?;
    valid_subpath(subpath).then(|| format!("./{subpath}"))
}

pub(crate) fn validate_subpath(subpath: &str) -> Result<()> {
    ensure!(
        subpath == "." || subpath.strip_prefix("./").is_some_and(valid_subpath),
        "expected a public package subpath"
    );
    Ok(())
}

fn valid_subpath(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '#']))
}
