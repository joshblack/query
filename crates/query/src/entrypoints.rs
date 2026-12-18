use std::{collections::BTreeSet, path::Path};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{
    Export, ListPage, Pagination, Project, exports,
    id::{EntrypointId, ModuleId, WorkspaceId},
    project::{Manifest, is_module, normalize},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEntrypoint {
    pub id: EntrypointId,
    pub subpath: String,
    pub module_id: ModuleId,
    #[serde(skip)]
    pub path: String,
}

impl Project {
    pub fn list_workspace_entrypoints(
        &self,
        workspace: &WorkspaceId,
        pagination: Pagination,
    ) -> Result<ListPage<WorkspaceEntrypoint>> {
        let (directory, manifest) = self.workspace(workspace)?;
        let targets = Targets::from_manifest(manifest);
        let mut rows = Vec::new();
        for subpath in self.subpaths(directory, &targets)? {
            let Some((Some(target), pattern)) = targets.find(&subpath) else {
                continue;
            };
            let module = match self.entrypoint_module(directory, &subpath, &target) {
                Ok(module) => module,
                // A wildcard only names the files that exist, so skip a miss.
                Err(_) if pattern => continue,
                Err(error) => return Err(error),
            };
            rows.push(WorkspaceEntrypoint {
                id: EntrypointId::new(*workspace, &subpath),
                module_id: self.module_id(&module),
                path: module,
                subpath,
            });
        }
        Ok(pagination.collect(rows.into_iter()))
    }

    pub fn list_workspace_entrypoint_exports(
        &self,
        entrypoint: &EntrypointId,
        pagination: Pagination,
    ) -> Result<ListPage<Export>> {
        let (_, _, module) = self.workspace_entrypoint(entrypoint)?;
        exports::list(self, &module, pagination)
    }

    pub(crate) fn workspace_entrypoint(
        &self,
        entrypoint: &EntrypointId,
    ) -> Result<(&Manifest, String, String)> {
        let (directory, manifest) = self.workspace(&entrypoint.workspace())?;
        let targets = Targets::from_manifest(manifest);
        let explicit = targets
            .0
            .iter()
            .map(|&(subpath, _)| subpath)
            .find(|subpath| !subpath.contains('*') && entrypoint.matches_subpath(subpath))
            .map(str::to_owned);
        let subpath = match explicit {
            Some(subpath) => subpath,
            None => self
                .subpaths(directory, &targets)?
                .into_iter()
                .find(|subpath| entrypoint.matches_subpath(subpath))
                .with_context(|| format!("unknown workspace entrypoint {entrypoint}"))?,
        };
        let Some((Some(target), _)) = targets.find(&subpath) else {
            bail!("unknown workspace entrypoint {entrypoint}");
        };
        let module = self.entrypoint_module(directory, &subpath, &target)?;
        Ok((manifest, subpath, module))
    }

    /// Concrete public subpaths. Wildcards expand to matching module files.
    pub(crate) fn subpaths(
        &self,
        directory: &str,
        targets: &Targets<'_>,
    ) -> Result<BTreeSet<String>> {
        let mut subpaths = BTreeSet::new();
        let mut files = None;
        let prefix = if directory == "." {
            String::new()
        } else {
            format!("{directory}/")
        };
        for &(subpath, target) in &targets.0 {
            if !subpath.contains('*') {
                subpaths.insert(subpath.to_owned());
            } else if let Some(target) = target
                && let Some(target) = normalize(directory, target)
                && let Some((head, _)) = target.split_once('*')
            {
                let files = match &mut files {
                    Some(files) => files,
                    slot @ None => slot.insert(self.export_target_files(directory)?),
                };
                for file in files.range(head.to_owned()..) {
                    if !file.starts_with(head) {
                        break;
                    }
                    if file.starts_with(&prefix)
                        && let Some(capture) = capture(&target, file)
                    {
                        subpaths.insert(subpath.replace('*', capture));
                    }
                }
            }
        }
        Ok(subpaths)
    }

    pub(crate) fn entrypoint_module(
        &self,
        directory: &str,
        subpath: &str,
        target: &str,
    ) -> Result<String> {
        let label = || format!("resolve entrypoint {subpath:?} in {directory:?} to {target:?}");
        let module = normalize(".", target)
            .filter(|target| target != ".")
            .and_then(|target| normalize(directory, &target))
            .with_context(label)?;
        let path = self.root.join(&module);
        let resolved = path.canonicalize().with_context(label)?;
        // Compare canonical paths so a symlinked workspace contains its files.
        let workspace = self
            .root
            .join(directory)
            .canonicalize()
            .with_context(label)?;
        ensure!(
            resolved.starts_with(&workspace)
                && resolved.starts_with(&self.root)
                && resolved.is_file()
                && is_module(&path),
            "{}",
            label()
        );
        Ok(module)
    }

    pub(crate) fn component_entrypoints(
        &self,
        directory: &str,
        manifest: &Manifest,
    ) -> Result<Vec<(String, String)>> {
        let targets = Targets::from_manifest(manifest);
        let mut modules = Vec::new();
        for subpath in self.subpaths(directory, &targets)? {
            let Some((Some(target), pattern)) = targets.find(&subpath) else {
                continue;
            };
            let target_path = Path::new(&target);
            if target_path.extension().is_some() && !is_module(target_path) {
                continue;
            }
            match self.entrypoint_module(directory, &subpath, &target) {
                Ok(path) => modules.push((subpath, path)),
                Err(_) if pattern => {}
                Err(error) => return Err(error),
            }
        }
        Ok(modules)
    }
}

pub(crate) fn deserialize_exports<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// The text `*` stands for when `target` expands to `file`. Every `*` in a
/// target is replaced by the same capture.
fn capture<'f>(target: &str, file: &'f str) -> Option<&'f str> {
    let (head, tail) = target.split_once('*')?;
    let rest = file.strip_prefix(head)?;
    if !tail.contains('*') {
        return rest
            .strip_suffix(tail)
            .filter(|capture| !capture.is_empty());
    }
    let (_, last) = target.rsplit_once('*')?;
    if !rest.ends_with(last) {
        return None;
    }
    rest.char_indices()
        .map(|(start, character)| &rest[..start + character.len_utf8()])
        .find(|capture| target.replace('*', capture) == file)
}

pub(crate) struct Targets<'a>(Vec<(&'a str, Option<&'a str>)>);

impl<'a> Targets<'a> {
    pub(crate) fn from_manifest(manifest: &'a Manifest) -> Self {
        let targets = match &manifest.exports {
            Some(Value::Object(map)) if map.keys().any(|key| key.starts_with('.')) => map
                .iter()
                .filter(|(subpath, _)| public_subpath(subpath))
                .map(|(subpath, value)| (subpath.as_str(), export_target(value).flatten()))
                .collect(),
            Some(exports) => vec![(".", export_target(exports).flatten())],
            None => manifest
                .module
                .as_deref()
                .or(manifest.main.as_deref())
                .map(|target| vec![(".", Some(target))])
                .unwrap_or_default(),
        };
        Self(targets)
    }

    pub(crate) fn find(&self, subpath: &str) -> Option<(Option<String>, bool)> {
        if let Some((_, target)) = self.0.iter().find(|(key, _)| *key == subpath) {
            return Some((target.map(str::to_owned), false));
        }
        self.0
            .iter()
            .filter_map(|(key, target)| {
                let (head, tail) = key.split_once('*')?;
                let capture = subpath.strip_prefix(head)?.strip_suffix(tail)?;
                if capture.is_empty() {
                    return None;
                }
                Some((
                    (head.len(), tail.len()),
                    target.map(|target| target.replace('*', capture)),
                ))
            })
            .max_by_key(|(specificity, _)| *specificity)
            .map(|(_, target)| (target, true))
    }
}

fn public_subpath(subpath: &str) -> bool {
    subpath == "."
        || subpath.strip_prefix("./").is_some_and(|path| {
            path.split('/').all(|part| {
                !matches!(part, "" | "." | ".." | "node_modules")
                    && !part.contains(['\\', ':', '#'])
            })
        })
}

fn export_target(value: &Value) -> Option<Option<&str>> {
    match value {
        Value::String(target) if target.starts_with("./") => Some(Some(target)),
        Value::Null => Some(None),
        Value::Array(values) => values.iter().find_map(export_target),
        Value::Object(conditions) => {
            conditions
                .iter()
                .find_map(|(condition, value)| match condition.as_str() {
                    "types" | "import" | "node" | "default" => export_target(value),
                    _ => None,
                })
        }
        _ => None,
    }
}
