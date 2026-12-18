use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
};

use crate::{ComponentProps, ModuleId, Project, ProjectComponent, components::ComponentInspection};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::Value;

mod snapshot;

#[derive(Default, Serialize)]
pub struct ComponentDiff {
    pub added: Vec<DiffComponent>,
    pub changed: Vec<ChangedComponent>,
    pub removed: Vec<DiffComponent>,
    /// Diagnostics for modules omitted from both revisions; excluded from serialized output.
    #[serde(skip)]
    pub diagnostics: Vec<String>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct DiffComponent {
    pub path: String,
    pub binding: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedComponent {
    #[serde(flatten)]
    pub component: DiffComponent,
    pub source_changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render: Option<Change<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub props: Option<Change<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Change<Vec<DiffComponent>>>,
}

#[derive(Serialize)]
pub struct Change<T> {
    pub before: T,
    pub after: T,
}

fn change<T: PartialEq>(before: T, after: T) -> Option<Change<T>> {
    (before != after).then_some(Change { before, after })
}

/// Compare components in the merge base of `base` and `head` with `head`.
///
/// When `base` is absent, use `origin/main` if available, otherwise `main`.
/// Both refs must name commits; uncommitted source changes are ignored and
/// the checkout is not modified. Source discovery uses each revision's
/// committed `.gitignore` and `.ignore` rules.
/// Shared parse diagnostics are returned in [`ComponentDiff::diagnostics`].
pub fn diff_components(root: &Path, base: Option<&str>, head: &str) -> Result<ComponentDiff> {
    let requested = std::env::current_dir()?.join(root);
    let mut existing = requested.as_path();
    let ancestor = loop {
        match existing.canonicalize() {
            Ok(path) if path.is_dir() => break path,
            Ok(_) => {
                existing = existing
                    .parent()
                    .with_context(|| format!("resolve project root {}", root.display()))?;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                existing = existing
                    .parent()
                    .with_context(|| format!("resolve project root {}", root.display()))?;
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("resolve project root {}", root.display()));
            }
        }
    };
    let suffix = requested.strip_prefix(existing)?;
    anyhow::ensure!(
        suffix
            .components()
            .all(|part| matches!(part, Component::Normal(_))),
        "invalid project root {}",
        root.display()
    );
    let repo = snapshot::git_text(&ancestor, &["rev-parse", "--show-toplevel"])?;
    let repo = PathBuf::from(repo).canonicalize()?;
    let root = ancestor.join(suffix);
    let scope = root
        .strip_prefix(&repo)
        .context("project root is outside the Git repository")?;
    let base = match base {
        Some(base) => base.to_owned(),
        None => snapshot::default_base(&repo)?,
    };
    let base = snapshot::commit(&repo, &base)?;
    let head = snapshot::commit(&repo, head)?;
    let base = snapshot::git_text(&repo, &["merge-base", &base, &head])
        .context("find a common ancestor of --base and --head")?;
    if base == head {
        return Ok(ComponentDiff::default());
    }

    let snapshots = snapshot::tempdir().context("create temporary Git snapshots")?;
    let before_root = snapshots.path().join("before");
    let after_root = snapshots.path().join("after");
    snapshot::materialize(&repo, &base, scope, &before_root)?;
    snapshot::materialize(&repo, &head, scope, &after_root)?;
    let before_project_root = before_root.join(scope);
    let after_project_root = after_root.join(scope);
    let before = open_project(&before_project_root, &before_root)?;
    let after = open_project(&after_project_root, &after_root)?;
    let before_snapshot = components(before.as_ref()).with_context(|| format!("analyze {base}"))?;
    let after_snapshot = components(after.as_ref()).with_context(|| format!("analyze {head}"))?;
    let shared_invalid = shared_invalid_modules(
        before.as_ref(),
        after.as_ref(),
        &before_snapshot.invalid_modules,
        &after_snapshot.invalid_modules,
    )?;
    for (revision, errors) in [
        (&base, &before_snapshot.invalid_modules),
        (&head, &after_snapshot.invalid_modules),
    ] {
        let differences: Vec<_> = errors
            .iter()
            .filter(|(path, _)| !shared_invalid.contains_key(*path))
            .map(|(_, diagnostic)| diagnostic.as_str())
            .collect();
        if !differences.is_empty() {
            bail!("analyze {revision}:\n{}", differences.join("\n"));
        }
    }
    let ignored_modules: BTreeSet<_> = shared_invalid.keys().cloned().collect();
    let mut diff = ComponentDiff {
        diagnostics: shared_invalid.values().cloned().collect(),
        ..ComponentDiff::default()
    };
    let mut before_rows = before_snapshot.rows;
    let mut matched = Vec::new();
    for (component, after_row) in after_snapshot.rows {
        let Some(before_row) = before_rows.remove(&component) else {
            diff.added.push(component);
            continue;
        };
        matched.push((component, before_row, after_row));
    }
    let before_refs: Vec<_> = matched.iter().map(|(_, row, _)| row).collect();
    let after_refs: Vec<_> = matched.iter().map(|(_, _, row)| row).collect();
    let (before_project, after_project, before_inspections, after_inspections) =
        if matched.is_empty() {
            (None, None, HashMap::new(), HashMap::new())
        } else {
            let before_project = before.as_ref().context("missing base project")?;
            let after_project = after.as_ref().context("missing head project")?;
            (
                Some(before_project),
                Some(after_project),
                before_project.inspect_components_for_diff(&before_refs, &ignored_modules)?,
                after_project.inspect_components_for_diff(&after_refs, &ignored_modules)?,
            )
        };
    for (component, before_row, after_row) in matched {
        let changed = compare_component(
            component,
            before_project.context("missing base project")?,
            before_inspections
                .get(&before_row.id)
                .context("missing base component inspection")?,
            after_project.context("missing head project")?,
            after_inspections
                .get(&after_row.id)
                .context("missing head component inspection")?,
        )?;
        if changed.source_changed
            || changed.render.is_some()
            || changed.props.is_some()
            || changed.dependencies.is_some()
        {
            diff.changed.push(changed);
        }
    }
    diff.removed.extend(before_rows.into_keys());
    snapshots
        .close()
        .context("remove temporary Git snapshots")?;
    Ok(diff)
}

fn open_project(root: &Path, snapshot_root: &Path) -> Result<Option<Project>> {
    match fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => Ok(Some(Project::open_confined(root, snapshot_root)?)),
        Ok(_) => Ok(None),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error).with_context(|| format!("inspect {}", root.display())),
    }
}

type Components = BTreeMap<DiffComponent, ProjectComponent>;

struct ComponentSnapshot {
    rows: Components,
    invalid_modules: BTreeMap<String, String>,
}

fn components(project: Option<&Project>) -> Result<ComponentSnapshot> {
    let Some(project) = project else {
        return Ok(ComponentSnapshot {
            rows: Components::new(),
            invalid_modules: BTreeMap::new(),
        });
    };
    let (list, invalid_modules) = project.list_project_components_for_diff()?;
    let rows = list
        .page
        .rows
        .into_iter()
        .map(|row| {
            (
                DiffComponent {
                    path: row.path.clone(),
                    binding: row.binding.clone(),
                },
                row,
            )
        })
        .collect();
    Ok(ComponentSnapshot {
        rows,
        invalid_modules,
    })
}

fn shared_invalid_modules(
    before: Option<&Project>,
    after: Option<&Project>,
    before_errors: &BTreeMap<String, String>,
    after_errors: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let (Some(before), Some(after)) = (before, after) else {
        return Ok(BTreeMap::new());
    };
    let mut shared = BTreeMap::new();
    for (path, diagnostic) in before_errors {
        if after_errors.contains_key(path)
            && fs::read(before.root.join(path))? == fs::read(after.root.join(path))?
        {
            shared.insert(path.clone(), diagnostic.clone());
        }
    }
    Ok(shared)
}

fn compare_component(
    component: DiffComponent,
    before_project: &Project,
    before: &ComponentInspection,
    after_project: &Project,
    after: &ComponentInspection,
) -> Result<ChangedComponent> {
    let context = || format!("compare {}#{}", component.path, component.binding);
    let old_render = serde_json::to_value(&before.render).with_context(context)?;
    let new_render = serde_json::to_value(&after.render).with_context(context)?;
    let old_props = props_value(&before.props).with_context(context)?;
    let new_props = props_value(&after.props).with_context(context)?;
    let dependencies = |inspection: &ComponentInspection| {
        inspection
            .dependencies
            .iter()
            .map(|dependency| DiffComponent {
                path: dependency.path.clone(),
                binding: dependency.binding.clone(),
            })
            .collect::<Vec<_>>()
    };
    let old_dependencies = dependencies(before);
    let new_dependencies = dependencies(after);
    let old_props_key = comparable_props(before_project, &old_props).with_context(context)?;
    let new_props_key = comparable_props(after_project, &new_props).with_context(context)?;
    Ok(ChangedComponent {
        component,
        source_changed: before.definition != after.definition,
        render: change(old_render, new_render),
        props: (old_props_key != new_props_key).then_some(Change {
            before: old_props,
            after: new_props,
        }),
        dependencies: change(old_dependencies, new_dependencies),
    })
}

fn props_value(props: &ComponentProps) -> Result<Value> {
    let mut props = serde_json::to_value(props)?;
    props
        .as_object_mut()
        .context("expected a props object")?
        .remove("resolved");
    for prop in props["props"]
        .as_array_mut()
        .context("missing declared props")?
    {
        prop.as_object_mut()
            .context("expected a declared prop")?
            .remove("span");
    }
    Ok(props)
}

fn comparable_props(project: &Project, props: &Value) -> Result<Value> {
    let mut props = props.clone();
    normalize_module_origins(&mut props, &mut |id| {
        let module = id.parse::<ModuleId>()?;
        project.module_path(&module)
    })?;
    Ok(props)
}

fn normalize_module_origins(
    value: &mut Value,
    module_path: &mut impl FnMut(&str) -> Result<String>,
) -> Result<()> {
    match value {
        Value::Object(object) => {
            if let Some(module) = object
                .get_mut("origin")
                .and_then(|origin| origin.get_mut("module"))
                && let Some(id) = module.as_str()
            {
                *module = Value::String(module_path(id)?);
            }
            for value in object.values_mut() {
                normalize_module_origins(value, module_path)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                normalize_module_origins(value, module_path)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn propagates_nested_module_origin_errors() {
        let mut props = json!({
            "cast": { "arguments": [{ "origin": { "module": "unreadable" } }] }
        });
        let error = normalize_module_origins(&mut props, &mut |_| {
            bail!("permission denied reading declaration")
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "permission denied reading declaration");
    }
}
