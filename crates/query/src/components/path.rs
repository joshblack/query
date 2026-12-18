use std::collections::{BTreeMap, BTreeSet, HashMap, btree_map::Entry, hash_map};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use super::{ComponentGraph, ComponentReference, Selection};
use crate::{
    ComponentId, ModuleId, Project,
    exports::{ExportReader, ValueOrigin},
    syntax::InvalidModule,
};

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ComponentPathStep {
    Module { path: String, binding: String },
    Package { package: String, binding: String },
}

impl Project {
    /// Finds one shortest path along static component dependencies, including both endpoints.
    ///
    /// Select a component with an ID or `module#binding`. A destination that is not an ID
    /// or an existing project module is an import specifier and export, such as
    /// `@primer/react#ActionMenu` or `./header#default`. It matches imports and barrel
    /// re-exports of that export from exactly that specifier, even when the specifier
    /// resolves to project source. Other imports from the same specifier are followed to
    /// the components that define them. Returns `None` when the destination is not reachable.
    pub fn component_path(&self, from: &str, to: &str) -> Result<Option<Vec<ComponentPathStep>>> {
        let ((path, binding), graph) = self
            .path_endpoint(from)
            .with_context(|| format!("invalid source selector {from:?}"))?;
        let mut graphs = HashMap::from([(path.clone(), graph)]);
        let target = self
            .path_target(to, &mut graphs)
            .with_context(|| format!("invalid destination selector {to:?}"))?;
        let start = ValueOrigin::Module(path, binding);
        let mut exports = ExportReader::new(self);
        let target_specifier = match &target {
            ValueOrigin::Package(specifier, export) => Some((specifier.as_str(), export.as_str())),
            ValueOrigin::Module(..) => None,
        };
        // Paths do not pass through installed packages, so an installed module is only
        // reachable as the destination itself.
        let installed_target = match &target {
            ValueOrigin::Module(path, _) if is_installed(path) => Some(path.as_str()),
            _ => None,
        };
        // Search level by level over components. Non-component definitions,
        // such as component maps and route arrays, pass the path through
        // without adding a step, so a component's neighbors include the
        // components its helpers reference. Each level keeps the frontier's
        // order and sorts each component's neighbors, which picks the path in
        // path and binding order when several are equally short.
        let mut frontier = vec![start.clone()];
        let mut predecessors = BTreeMap::from([(start, None)]);
        let mut helpers = BTreeSet::new();
        while !predecessors.contains_key(&target) {
            if frontier.is_empty() {
                return Ok(None);
            }
            let mut next = Vec::new();
            for node in std::mem::take(&mut frontier) {
                // Stop as soon as the target has a predecessor, so the search does
                // not read modules that cannot shorten the path.
                if predecessors.contains_key(&target) {
                    break;
                }
                let mut components = Vec::new();
                let mut pending = vec![node];
                while let Some(current) = pending.pop() {
                    if predecessors.contains_key(&target) {
                        break;
                    }
                    let ValueOrigin::Module(path, binding) = &current else {
                        continue;
                    };
                    let graph = self.path_graph(&mut graphs, path)?;
                    let Some(references) = graph
                        .definitions
                        .get(binding)
                        .map(|node| node.references.clone())
                    else {
                        continue;
                    };
                    let mut neighbors = Vec::new();
                    for reference in references {
                        let origin = match reference {
                            ComponentReference::Local(binding) => {
                                Some(ValueOrigin::Module(path.clone(), binding))
                            }
                            ComponentReference::Imported { source, name }
                                if installed_target.is_some() =>
                            {
                                match exports.import_value_origin(path, &source, &name) {
                                    Err(error) if error.is::<InvalidModule>() => None,
                                    origin => origin?,
                                }
                            }
                            ComponentReference::Imported { source, name } => match target_specifier
                            {
                                Some((specifier, export)) => exports.import_specifier_origin(
                                    path, &source, &name, specifier, export,
                                )?,
                                None => {
                                    exports.import_usage_origin(path, &source, &name, &|_| false)?
                                }
                            },
                        };
                        match origin {
                            Some(ValueOrigin::Module(path, binding)) => {
                                let installed = is_installed(&path);
                                if installed && installed_target != Some(path.as_str()) {
                                    continue;
                                }
                                let binding = if binding == "default" {
                                    self.path_graph(&mut graphs, &path)?
                                        .default_binding
                                        .clone()
                                        .unwrap_or(binding)
                                } else {
                                    binding
                                };
                                let origin = ValueOrigin::Module(path, binding);
                                if !installed || origin == target {
                                    neighbors.push(origin);
                                }
                            }
                            Some(origin) if origin == target => neighbors.push(origin),
                            _ => {}
                        }
                    }
                    neighbors.sort_unstable();
                    for neighbor in neighbors {
                        let Entry::Vacant(entry) = predecessors.entry(neighbor.clone()) else {
                            continue;
                        };
                        entry.insert(Some(current.clone()));
                        if self.is_helper(&mut graphs, &neighbor)? {
                            helpers.insert(neighbor.clone());
                            pending.push(neighbor);
                        } else {
                            components.push(neighbor);
                        }
                    }
                }
                components.sort_unstable();
                next.extend(components);
            }
            frontier = next;
        }
        let mut steps = Vec::new();
        let mut current = Some(&target);
        while let Some(origin) = current {
            if !helpers.contains(origin) {
                steps.push(match origin.clone() {
                    ValueOrigin::Module(path, binding) => {
                        ComponentPathStep::Module { path, binding }
                    }
                    ValueOrigin::Package(package, binding) => {
                        ComponentPathStep::Package { package, binding }
                    }
                });
            }
            current = predecessors[origin].as_ref();
        }
        steps.reverse();
        Ok(Some(steps))
    }

    fn is_helper(
        &self,
        graphs: &mut HashMap<String, ComponentGraph>,
        origin: &ValueOrigin,
    ) -> Result<bool> {
        let ValueOrigin::Module(path, binding) = origin else {
            return Ok(false);
        };
        match self.path_graph(graphs, path) {
            Ok(graph) => Ok(graph
                .definitions
                .get(binding)
                .is_some_and(|node| !node.component)),
            // Report invalid modules only if the search expands them.
            Err(error) if error.is::<InvalidModule>() => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn path_graph<'a>(
        &self,
        graphs: &'a mut HashMap<String, ComponentGraph>,
        path: &str,
    ) -> Result<&'a ComponentGraph> {
        Ok(match graphs.entry(path.into()) {
            hash_map::Entry::Occupied(entry) => entry.into_mut(),
            hash_map::Entry::Vacant(entry) => {
                entry.insert(self.with_components(path, |components, program, _| {
                    Ok(components.reference_graph(program))
                })?)
            }
        })
    }

    fn path_target(
        &self,
        text: &str,
        graphs: &mut HashMap<String, ComponentGraph>,
    ) -> Result<ValueOrigin> {
        if text.parse::<ComponentId>().is_err() {
            let (module, binding) = split_selector(text)?;
            if module.parse::<ModuleId>().is_err() && self.module_id_for_path(module).is_err() {
                return Ok(ValueOrigin::Package(module.into(), binding.into()));
            }
        }
        let ((path, binding), graph) = self.path_endpoint(text)?;
        graphs.insert(path.clone(), graph);
        Ok(ValueOrigin::Module(path, binding))
    }

    fn path_endpoint(&self, text: &str) -> Result<((String, String), ComponentGraph)> {
        let (module, selection) = if let Ok(id) = text.parse::<ComponentId>() {
            (id.module(), Selection::Id(id))
        } else {
            let (module, binding) = split_selector(text)?;
            let id = module
                .parse()
                .or_else(|_| self.module_id_for_path(module))?;
            (id, Selection::Binding(binding))
        };
        let path = self.module_path(&module)?;
        let (binding, graph) = self.with_components(&path, |components, program, _| {
            let key = components.component_key(selection)?;
            let binding = components.definitions[&key].binding;
            ensure!(
                components.is_component(key),
                "{binding:?} is not a JSX component"
            );
            Ok((binding.to_owned(), components.reference_graph(program)))
        })?;
        Ok(((path, binding), graph))
    }
}

fn is_installed(path: &str) -> bool {
    path.split('/').any(|part| part == "node_modules")
}

fn split_selector(text: &str) -> Result<(&str, &str)> {
    text.rsplit_once('#')
        .filter(|(module, binding)| !module.is_empty() && !binding.is_empty())
        .context("expected a component ID or a module or package followed by # and a binding")
}
