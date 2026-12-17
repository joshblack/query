use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, btree_map::Entry};

use anyhow::{Result, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::{ExportDefaultDeclarationKind, Program, Statement};
use serde::Serialize;

use crate::{
    ComponentId, ListPage, PackageDependent, Pagination, Project, WorkspaceId,
    components::namespace_members,
    exports::ExportReader,
    packages::{parent, validate_name},
    resolution::Resolver,
    syntax::{InvalidModule, import_binding, parse},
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

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
enum Target {
    Package(String),
    Module(String),
}

enum Usage<'a> {
    Entrypoint,
    Import {
        name: &'a str,
        exports: Vec<&'a str>,
    },
    Forward {
        name: &'a str,
        export: &'a str,
    },
    Star,
}

enum Consumer {
    Entrypoint,
    Import {
        name: String,
        specifier: String,
        exports: Vec<String>,
    },
    Forward {
        name: String,
        export: String,
    },
    Star,
}

type UsageIndex = BTreeMap<Target, BTreeMap<String, Vec<Consumer>>>;

impl Project {
    /// Lists package subpaths seen in static imports or re-exports, including
    /// side-effect and namespace imports. Does not require installed sources.
    pub fn list_used_package_entrypoints(
        &self,
        package: &str,
        version: &str,
        pagination: Pagination,
    ) -> Result<ListPage<UsedPackageEntrypoint>> {
        let index = self.package_usage(package, version, false)?;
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
        let index = self.package_usage(package, version, false)?;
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
                    Consumer::Entrypoint | Consumer::Star => None,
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
        let index = self.package_usage(package, version, true)?;
        let mut pending = VecDeque::from([(Target::Package(subpath.into()), imported.to_owned())]);
        let mut visited = BTreeSet::new();
        let mut exports = ExportReader::new(self);
        let mut modules = BTreeMap::<&str, BTreeSet<(&str, &str)>>::new();
        while let Some((target, binding)) = pending.pop_front() {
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
                            specifier,
                            exports,
                        } if name == &binding => {
                            modules.entry(path).or_default().insert((specifier, name));
                            for export in exports {
                                pending.push_back((Target::Module(path.clone()), export.clone()));
                            }
                        }
                        Consumer::Forward { name, export } if name == &binding => {
                            modules.entry(path).or_default();
                            pending.push_back((Target::Module(path.clone()), export.clone()));
                        }
                        Consumer::Star
                            if binding != "default"
                                && !exports.has_explicit_export(path, &binding)? =>
                        {
                            modules.entry(path).or_default();
                            pending.push_back((Target::Module(path.clone()), binding.clone()));
                        }
                        _ => {}
                    }
                }
            }
        }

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

    fn package_usage(&self, package: &str, version: &str, trace: bool) -> Result<UsageIndex> {
        validate_name(package)?;
        let declaring = self.declaring_workspaces(package, version)?;
        let owners: HashSet<_> = declaring
            .iter()
            .map(|path| WorkspaceId::from_path(path))
            .collect();
        let mut versions = BTreeMap::new();
        let mut sources = BTreeMap::<(&str, String), Option<String>>::new();
        let files = self.module_files(".")?;
        let mut resolver = Resolver::new(self);
        let mut index = UsageIndex::new();
        for path in &files {
            let source = self.read_module(path)?;
            let allocator = Allocator::default();
            let program = match parse(&allocator, &source, path) {
                Err(error) if error.is::<InvalidModule>() => continue,
                parsed => parsed?,
            };
            for (specifier, usage) in references(&program, trace) {
                let subpath = package_subpath(package, specifier);
                if subpath.is_none() && (!trace || matches!(usage, Usage::Entrypoint)) {
                    continue;
                }
                let directory = parent(path);
                let resolved = match sources.entry((directory, specifier.into())) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(
                        resolver
                            .resolve(path, specifier)?
                            .filter(|path| files.contains(path)),
                    ),
                };
                let target = if let Some(path) = resolved {
                    if !trace || matches!(usage, Usage::Entrypoint) {
                        continue;
                    }
                    Target::Module(path.clone())
                } else if let Some(subpath) = subpath {
                    let installed = match versions.entry(directory) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => entry.insert(
                            self.installed_package(directory, package)?
                                .map(|(_, manifest)| manifest.version),
                        ),
                    };
                    let matched = match installed {
                        Some(installed) => installed.as_deref() == Some(version),
                        None => self
                            .module_id(path)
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
                    Usage::Import { name, exports } => Consumer::Import {
                        name: name.into(),
                        specifier: specifier.into(),
                        exports: exports.into_iter().map(str::to_owned).collect(),
                    },
                    Usage::Forward { name, export } => Consumer::Forward {
                        name: name.into(),
                        export: export.into(),
                    },
                    Usage::Star => Consumer::Star,
                };
                index
                    .entry(target)
                    .or_default()
                    .entry(path.clone())
                    .or_default()
                    .push(consumer);
            }
        }
        Ok(index)
    }
}

fn references<'a>(program: &'a Program<'a>, trace: bool) -> Vec<(&'a str, Usage<'a>)> {
    let mut local_exports = BTreeMap::<&str, Vec<&str>>::new();
    if trace {
        for statement in &program.body {
            match statement {
                Statement::ExportNamedDeclaration(node) => {
                    for item in &node.specifiers {
                        local_exports
                            .entry(item.local.name().as_str())
                            .or_default()
                            .push(item.exported.name().as_str());
                    }
                }
                Statement::ExportDefaultDeclaration(node) => {
                    if let ExportDefaultDeclarationKind::Identifier(local) = &node.declaration {
                        local_exports
                            .entry(local.name.as_str())
                            .or_default()
                            .push("default");
                    }
                }
                _ => {}
            }
        }
    }
    let has_namespace = program.body.iter().any(|statement| {
        let Statement::ImportDeclaration(node) = statement else {
            return false;
        };
        node.specifiers
            .iter()
            .flatten()
            .any(|item| import_binding(item).1 == "*")
    });
    let namespaces = if trace && has_namespace {
        namespace_members(program)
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
                if node
                    .specifiers
                    .iter()
                    .flatten()
                    .all(|item| import_binding(item).1 == "*")
                {
                    rows.push((source, Usage::Entrypoint));
                }
                for item in node.specifiers.iter().flatten() {
                    let (local, name, _) = import_binding(item);
                    if name != "*" {
                        rows.push((
                            source,
                            Usage::Import {
                                name,
                                exports: local_exports.get(local).cloned().unwrap_or_default(),
                            },
                        ));
                    } else if let Some(members) = namespaces.get(local) {
                        rows.extend(members.iter().map(|&name| {
                            (
                                source,
                                Usage::Import {
                                    name,
                                    exports: Vec::new(),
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
                        },
                    ));
                }
            }
            Statement::ExportAllDeclaration(node) => {
                if let Some(source) = node.source.value.as_str() {
                    rows.push((
                        source,
                        if node.exported.is_none() {
                            Usage::Star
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

fn package_subpath(package: &str, specifier: &str) -> Option<String> {
    if specifier == package {
        return Some(".".into());
    }
    let subpath = specifier.strip_prefix(package)?.strip_prefix('/')?;
    valid_subpath(subpath).then(|| format!("./{subpath}"))
}

fn validate_subpath(subpath: &str) -> Result<()> {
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
