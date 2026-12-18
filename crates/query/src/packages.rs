use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use serde::Serialize;

use crate::{
    ComponentId, Export, ListPage, ModuleId, Pagination, Project, WorkspaceId,
    entrypoints::Targets,
    exports::{self, ExportReader},
    project::{Manifest, normalize},
    syntax::{InvalidModule, import_binding, parse},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageEntrypoint {
    pub subpath: String,
    pub module_id: ModuleId,
    #[serde(skip)]
    pub path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentExportCandidate {
    pub package: Option<String>,
    pub version: Option<String>,
    pub workspace: Option<WorkspaceId>,
    pub subpath: String,
    pub exported_name: String,
    pub defining_selector: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PackageDependent {
    Workspace {
        id: WorkspaceId,
    },
    Module {
        id: ModuleId,
        #[serde(skip)]
        path: String,
    },
    Component {
        id: ComponentId,
        #[serde(skip)]
        path: String,
    },
}

impl Project {
    /// Finds public export candidates by name across package versions or one workspace.
    pub fn list_component_export_candidates(
        &self,
        package: Option<&str>,
        workspace: Option<&WorkspaceId>,
        exported_name: &str,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentExportCandidate>> {
        ensure!(
            package.is_some() ^ workspace.is_some(),
            "select exactly one package or workspace"
        );
        ensure!(!exported_name.is_empty(), "expected a public export name");
        let mut candidates = BTreeMap::new();
        let mut reader = ExportReader::new(self);
        if let Some(package) = package {
            validate_name(package)?;
            let mut directories = BTreeSet::from([".".to_owned()]);
            for workspace in self.manifests() {
                let (path, _) = workspace?;
                directories.insert(path.to_owned());
            }
            let mut versions = BTreeSet::new();
            for directory in directories {
                if let Some((_, manifest)) = self.installed_package(&directory, package)?
                    && let Some(version) = manifest.version
                {
                    versions.insert(version);
                }
            }
            for version in versions {
                let entrypoints =
                    match self.list_package_entrypoints(package, &version, Pagination::default()) {
                        Ok(entrypoints) => entrypoints,
                        Err(error) if format!("{error:#}").contains("is not installed") => continue,
                        Err(error) => return Err(error),
                    };
                for entrypoint in entrypoints.rows {
                    let exports = self.list_package_entrypoint_exports(
                        package,
                        &version,
                        &entrypoint.subpath,
                        Pagination::default(),
                    )?;
                    let listed_as_value = exports.rows.iter().any(|export| {
                        export.binding == exported_name
                            && export.export_kind == crate::ExportKind::Value
                    });
                    let origin = reader.value_origin(&entrypoint.path, exported_name)?;
                    if !listed_as_value && origin.is_none() {
                        continue;
                    }
                    let defining_selector =
                        origin.map(|(path, binding)| format!("{path}#{binding}"));
                    let row = ComponentExportCandidate {
                        package: Some(package.into()),
                        version: Some(version.clone()),
                        workspace: None,
                        subpath: entrypoint.subpath,
                        exported_name: exported_name.into(),
                        defining_selector,
                    };
                    candidates.insert(
                        (
                            row.package.clone(),
                            row.version.clone(),
                            row.subpath.clone(),
                            row.exported_name.clone(),
                        ),
                        row,
                    );
                }
            }
        } else if let Some(workspace) = workspace {
            for entrypoint in self
                .list_workspace_entrypoints(workspace, Pagination::default())?
                .rows
            {
                let exports =
                    self.list_workspace_entrypoint_exports(&entrypoint.id, Pagination::default())?;
                let listed_as_value = exports.rows.iter().any(|export| {
                    export.binding == exported_name
                        && export.export_kind == crate::ExportKind::Value
                });
                let origin = reader.value_origin(&entrypoint.path, exported_name)?;
                if !listed_as_value && origin.is_none() {
                    continue;
                }
                let defining_selector = origin.map(|(path, binding)| format!("{path}#{binding}"));
                let row = ComponentExportCandidate {
                    package: None,
                    version: None,
                    workspace: Some(*workspace),
                    subpath: entrypoint.subpath,
                    exported_name: exported_name.into(),
                    defining_selector,
                };
                candidates.insert(
                    (
                        row.package.clone(),
                        row.version.clone(),
                        row.subpath.clone(),
                        row.exported_name.clone(),
                    ),
                    row,
                );
            }
        }
        Ok(pagination.collect(candidates.into_values()))
    }

    /// Lists public entrypoints of an installed package version.
    pub fn list_package_entrypoints(
        &self,
        package: &str,
        version: &str,
        pagination: Pagination,
    ) -> Result<ListPage<PackageEntrypoint>> {
        let (directory, manifest) = self.installed_version(package, version)?;
        let targets = Targets::from_manifest(&manifest);
        let mut rows = Vec::new();
        for subpath in self.subpaths(&directory, &targets)? {
            if let Some((Some(target), pattern)) = targets.find(&subpath) {
                match self.entrypoint_module(&directory, &subpath, &target) {
                    Ok(path) => rows.push(PackageEntrypoint {
                        subpath,
                        module_id: self.remember_module(path.clone()),
                        path,
                    }),
                    Err(_) if pattern => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(pagination.collect(rows.into_iter()))
    }

    /// Lists the exports of a public entrypoint of an installed package.
    pub fn list_package_entrypoint_exports(
        &self,
        package: &str,
        version: &str,
        subpath: &str,
        pagination: Pagination,
    ) -> Result<ListPage<Export>> {
        let (directory, manifest) = self.installed_version(package, version)?;
        let target = Targets::from_manifest(&manifest)
            .find(subpath)
            .and_then(|(target, _)| target)
            .with_context(|| {
                format!("unknown package entrypoint {subpath:?} in {package}@{version}")
            })?;
        let path = self.entrypoint_module(&directory, subpath, &target)?;
        exports::list(self, &path, pagination)
    }

    pub(crate) fn package_export_is_component(
        &self,
        package: &str,
        version: &str,
        subpath: &str,
        binding: &str,
    ) -> Result<Option<bool>> {
        validate_name(package)?;
        crate::package_usage::validate_subpath(subpath)?;
        let mut directories = vec![".".to_owned()];
        for workspace in self.manifests() {
            let (path, _) = workspace?;
            if path != "." {
                directories.push(path.to_owned());
            }
        }
        for directory in directories {
            let Some((package_path, manifest)) = self.installed_package(&directory, package)?
            else {
                continue;
            };
            if manifest.version.as_deref() != Some(version) {
                continue;
            }
            let Some((Some(target), _)) = Targets::from_manifest(&manifest).find(subpath) else {
                return Ok(Some(false));
            };
            let path = match self.entrypoint_module(&package_path, subpath, &target) {
                Ok(path) => path,
                Err(_) => return Ok(Some(false)),
            };
            let exports = exports::list(self, &path, Pagination::default())?;
            if exports.rows.iter().any(|export| {
                export.binding == binding && export.export_kind == crate::ExportKind::Value
            }) {
                return Ok(Some(true));
            }
            return Ok(Some(
                ExportReader::new(self)
                    .value_origin(&path, binding)?
                    .is_some(),
            ));
        }
        Ok(None)
    }

    /// Lists workspaces declaring a package and modules importing that version.
    pub fn list_package_dependents(
        &self,
        package: &str,
        version: &str,
        pagination: Pagination,
    ) -> Result<ListPage<PackageDependent>> {
        validate_name(package)?;
        let workspaces = self.declaring_workspaces(package, version)?;
        let mut rows: Vec<_> = workspaces
            .iter()
            .map(|directory| PackageDependent::Workspace {
                id: WorkspaceId::from_path(directory),
            })
            .collect();
        rows.extend(
            self.package_importers(package, version, &workspaces, None)?
                .into_iter()
                .map(|(path, id)| PackageDependent::Module { id, path }),
        );
        Ok(pagination.collect(rows.into_iter()))
    }

    /// Lists modules importing a named export and components referencing it.
    pub fn list_package_import_dependents(
        &self,
        package: &str,
        version: &str,
        subpath: &str,
        imported: &str,
        pagination: Pagination,
    ) -> Result<ListPage<PackageDependent>> {
        validate_name(package)?;
        let specifier = if subpath == "." {
            package.to_owned()
        } else {
            format!(
                "{package}/{}",
                subpath
                    .strip_prefix("./")
                    .context("expected a public package subpath")?
            )
        };
        let workspaces = self.declaring_workspaces(package, version)?;
        let modules =
            self.package_importers(package, version, &workspaces, Some((&specifier, imported)))?;
        let mut rows = Vec::new();
        let mut components = Vec::new();
        for (path, module) in modules {
            for binding in self.component_import_users(&path, &specifier, imported)? {
                components.push(PackageDependent::Component {
                    id: ComponentId::new(module, &binding),
                    path: path.clone(),
                });
            }
            rows.push(PackageDependent::Module { id: module, path });
        }
        rows.extend(components);
        Ok(pagination.collect(rows.into_iter()))
    }

    fn package_importers(
        &self,
        package: &str,
        version: &str,
        declaring: &BTreeSet<String>,
        binding: Option<(&str, &str)>,
    ) -> Result<Vec<(String, ModuleId)>> {
        let mut rows = Vec::new();
        let mut versions = BTreeMap::new();
        for path in self.module_files(".")? {
            let source = self.read_module(&path)?;
            let allocator = Allocator::default();
            let program = match parse(&allocator, &source, &path) {
                Err(error) if error.is::<InvalidModule>() => continue,
                parsed => parsed?,
            };
            let used = program.body.iter().any(|statement| {
                let Statement::ImportDeclaration(import) = statement else {
                    return false;
                };
                let Some(specifier) = import.source.value.as_str() else {
                    return false;
                };
                if let Some((expected, name)) = binding {
                    return specifier == expected
                        && import
                            .specifiers
                            .iter()
                            .flatten()
                            .any(|item| import_binding(item).1 == name);
                }
                specifier == package
                    || specifier
                        .strip_prefix(package)
                        .is_some_and(|tail| tail.starts_with('/'))
            });
            if !used {
                continue;
            }
            let directory = parent(&path);
            let installed = match versions.entry(directory.to_owned()) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                    self.installed_package(directory, package)?
                        .map(|(_, manifest)| manifest.version),
                ),
            };
            let id = self.module_id(&path);
            let matches = match installed {
                Some(installed) => installed.as_deref() == Some(version),
                None => id.workspace().is_some_and(|owner| {
                    declaring
                        .iter()
                        .any(|dir| WorkspaceId::from_path(dir) == owner)
                }),
            };
            if matches {
                rows.push((path, id));
            }
        }
        Ok(rows)
    }

    fn installed_version(&self, name: &str, version: &str) -> Result<(String, Manifest)> {
        validate_name(name)?;
        if let Some(found) = self.installed_package(".", name)?
            && found.1.version.as_deref() == Some(version)
        {
            return Ok(found);
        }
        for workspace in self.manifests() {
            let (path, _) = workspace?;
            if path != "."
                && let Some(found) = self.installed_package(path, name)?
                && found.1.version.as_deref() == Some(version)
            {
                return Ok(found);
            }
        }
        anyhow::bail!("package {name}@{version} is not installed")
    }

    pub(crate) fn installed_package(
        &self,
        mut directory: &str,
        name: &str,
    ) -> Result<Option<(String, Manifest)>> {
        loop {
            let path = normalize(directory, &format!("node_modules/{name}"))
                .context("invalid package name")?;
            let manifest = self.root.join(&path).join("package.json");
            if manifest.is_file() && manifest.canonicalize()?.starts_with(&self.root) {
                return Ok(Some((path.clone(), self.read_manifest(&path)?)));
            }
            if directory == "." {
                return Ok(None);
            }
            directory = parent(directory);
        }
    }
}

pub(crate) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(parent, _)| parent)
}

pub(crate) fn validate_name(name: &str) -> Result<()> {
    let valid_part =
        |part: &str| !matches!(part, "" | "." | "..") && !part.contains(['\\', '/', ':', '#']);
    let valid = if let Some(scoped) = name.strip_prefix('@') {
        scoped
            .split_once('/')
            .is_some_and(|(scope, name)| valid_part(scope) && valid_part(name))
    } else {
        valid_part(name)
    };
    ensure!(valid, "invalid package name {name:?}");
    Ok(())
}
