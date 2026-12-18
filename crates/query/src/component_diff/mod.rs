use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

use crate::{ModuleId, Pagination, Position, Project, ProjectComponent};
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
/// the checkout is not modified.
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
    snapshot::materialize(&repo, &base, &before_root)?;
    snapshot::materialize(&repo, &head, &after_root)?;
    let before = open_project(&before_root.join(scope))?;
    let after = open_project(&after_root.join(scope))?;
    let (mut before_rows, before_errors) =
        components(before.as_ref()).with_context(|| format!("analyze {base}"))?;
    let (after_rows, after_errors) =
        components(after.as_ref()).with_context(|| format!("analyze {head}"))?;
    for (revision, errors, other_errors) in [
        (&base, &before_errors, &after_errors),
        (&head, &after_errors, &before_errors),
    ] {
        let differences: Vec<_> = errors
            .difference(other_errors)
            .map(String::as_str)
            .collect();
        if !differences.is_empty() {
            bail!("analyze {revision}:\n{}", differences.join("\n"));
        }
    }
    let mut diff = ComponentDiff {
        diagnostics: before_errors.into_iter().collect(),
        ..ComponentDiff::default()
    };
    for (component, after_row) in after_rows {
        let Some(before_row) = before_rows.remove(&component) else {
            diff.added.push(component);
            continue;
        };
        let changed = compare_component(
            component,
            (before.as_ref().context("missing base project")?, before_row),
            (after.as_ref().context("missing head project")?, after_row),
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

fn open_project(root: &Path) -> Result<Option<Project>> {
    match fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => Ok(Some(Project::open_confined(root)?)),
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

fn components(project: Option<&Project>) -> Result<(Components, BTreeSet<String>)> {
    let Some(project) = project else {
        return Ok((Components::new(), BTreeSet::new()));
    };
    let list = project.list_project_components(Pagination::default())?;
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
    Ok((rows, list.diagnostics.into_iter().collect()))
}

fn compare_component(
    component: DiffComponent,
    before: (&Project, ProjectComponent),
    after: (&Project, ProjectComponent),
) -> Result<ChangedComponent> {
    let inspect = |(project, row): (&Project, ProjectComponent)| -> Result<_> {
        let source = project.module_source(&row.module_id)?.source;
        let start = byte_offset(&source, row.span.start)?;
        let end = byte_offset(&source, row.span.end)?;
        let definition = source[start..end].to_owned();
        let render = serde_json::to_value(project.render_by_id(&row.id)?)?;
        let props = props(project, &row)?;
        let dependencies = project
            .list_component_dependencies_by_id(&row.id, Some(1), Pagination::default())?
            .rows
            .into_iter()
            .map(|dep| DiffComponent {
                path: dep.path,
                binding: dep.binding,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok((definition, render, props, dependencies))
    };
    let context = || format!("compare {}#{}", component.path, component.binding);
    let before_project = before.0;
    let after_project = after.0;
    let (old_source, old_render, old_props, old_dependencies) =
        inspect(before).with_context(context)?;
    let (new_source, new_render, new_props, new_dependencies) =
        inspect(after).with_context(context)?;
    let old_props_key = comparable_props(before_project, &old_props).with_context(context)?;
    let new_props_key = comparable_props(after_project, &new_props).with_context(context)?;
    Ok(ChangedComponent {
        component,
        source_changed: old_source != new_source,
        render: change(old_render, new_render),
        props: (old_props_key != new_props_key).then_some(Change {
            before: old_props,
            after: new_props,
        }),
        dependencies: change(old_dependencies, new_dependencies),
    })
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

fn props(project: &Project, row: &ProjectComponent) -> Result<Value> {
    let mut props = serde_json::to_value(project.declared_props_by_id(&row.id)?)?;
    props
        .as_object_mut()
        .context("expected a props object")?
        .remove("resolved");
    // Locations change when the declaration is moved, even if the prop does not.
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

fn byte_offset(source: &str, position: Position) -> Result<usize> {
    // Query reports one-based UTF-16 columns, not byte offsets.
    let mut offset = 0;
    for (line, text) in source.split_inclusive('\n').enumerate() {
        if line + 1 == position.line {
            let mut column = 1;
            for (byte, ch) in text.char_indices() {
                if column == position.column {
                    return Ok(offset + byte);
                }
                column += ch.len_utf16();
            }
            if column == position.column {
                return Ok(offset + text.len());
            }
            break;
        }
        offset += text.len();
    }
    bail!("component location is outside its module")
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
