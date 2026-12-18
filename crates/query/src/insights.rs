use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use anyhow::{Result, ensure};
use rayon::prelude::*;
use serde::Serialize;

use crate::{
    ComponentId, ListPage, ModuleId, Pagination, Project, Span,
    components::{ComponentReference, StyleUse},
    exports::{ExportReader, ValueOrigin},
    packages::parent,
    project::ModuleReader,
    syntax::InvalidModule,
};

#[derive(Debug)]
pub struct ComponentAnalysis<T> {
    pub page: ListPage<T>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug)]
pub struct ComponentImpactBatch {
    pub pages: Vec<ListPage<ComponentImpact>>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentReuse {
    pub binding: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<ComponentId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_id: Option<ModuleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    pub consumers: usize,
    pub render_sites: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentImpact {
    pub id: ComponentId,
    pub module_id: ModuleId,
    pub path: String,
    pub binding: String,
    pub degree: usize,
    pub evidence: ImpactEvidence,
    /// JSX site in this component that renders the selected or affected component.
    pub span: Span,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImpactEvidence {
    DirectRender,
    ExplicitProp,
    PossibleSpread,
    Downstream,
    PossibleDownstream,
}

#[derive(Default)]
pub(crate) struct Sites {
    pub uses: Vec<SiteUse>,
}

pub(crate) struct SiteUse {
    props: Vec<String>,
    spread: bool,
    pub span: Span,
}

impl Sites {
    /// Returns the first site that passes `prop`, falling back to the first
    /// spread site; without a prop, any site qualifies.
    fn evidence(&self, prop: Option<&str>) -> Option<(Span, bool)> {
        let Some(prop) = prop else {
            return self.uses.first().map(|site| (site.span, false));
        };
        self.uses
            .iter()
            .find(|site| site.props.iter().any(|name| name == prop))
            .map(|site| (site.span, false))
            .or_else(|| {
                self.uses
                    .iter()
                    .find(|site| site.spread)
                    .map(|site| (site.span, true))
            })
    }
}

#[derive(Default)]
pub(crate) struct ComponentUsage {
    pub consumers: BTreeMap<(String, String), Sites>,
    labels: BTreeSet<String>,
}

pub(crate) type UsageGraph = BTreeMap<ValueOrigin, ComponentUsage>;

pub(crate) struct ComponentIndex {
    pub graph: UsageGraph,
    pub styles: BTreeMap<(String, String), Vec<StyleUse>>,
    pub diagnostics: Vec<String>,
}

/// An in-memory view of component impact that does not read later project edits.
pub struct ComponentImpactSession<'a> {
    project: &'a Project,
    graph: UsageGraph,
    diagnostics: Vec<String>,
}

impl ComponentImpactSession<'_> {
    /// Problems detected while building this session, such as invalid modules.
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// Lists current session results for a component without scanning again.
    pub fn list(
        &self,
        component: &str,
        package: Option<&str>,
        prop: Option<&str>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentImpact>> {
        ensure!(!component.is_empty(), "expected a component name or ID");
        Ok(self
            .project
            .component_impact_page(&self.graph, component, package, prop, pagination))
    }
}

impl Project {
    /// Scans the project once for repeated impact queries. Open a new project
    /// and session to include later filesystem changes.
    pub fn component_impact_session(&self) -> Result<ComponentImpactSession<'_>> {
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index(false)?;
        Ok(ComponentImpactSession {
            project: self,
            graph,
            diagnostics,
        })
    }

    /// Ranks components by the number of distinct project components that
    /// render them, then by the number of static JSX sites.
    pub fn list_component_reuse(
        &self,
        pagination: Pagination,
    ) -> Result<ComponentAnalysis<ComponentReuse>> {
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index(false)?;
        let mut rows: Vec<_> = graph
            .into_iter()
            .map(|(target, usage)| {
                let (binding, package, path, module_id) = match target {
                    ValueOrigin::Module(path, binding) => {
                        let module = self.module_id(&path);
                        (binding, None, Some(path), Some(module))
                    }
                    ValueOrigin::Package(source, binding) => (binding, Some(source), None, None),
                };
                ComponentReuse {
                    id: module_id.map(|module| ComponentId::new(module, &binding)),
                    module_id,
                    binding,
                    path,
                    package,
                    consumers: usage.consumers.len(),
                    render_sites: usage.consumers.values().map(|sites| sites.uses.len()).sum(),
                }
            })
            .collect();
        rows.sort_unstable_by(|a, b| {
            b.consumers
                .cmp(&a.consumers)
                .then_with(|| b.render_sites.cmp(&a.render_sites))
                .then_with(|| {
                    (&a.binding, &a.package, &a.path).cmp(&(&b.binding, &b.package, &b.path))
                })
        });
        Ok(ComponentAnalysis {
            page: pagination.collect(rows.into_iter()),
            diagnostics,
        })
    }

    /// Lists project components that render the selected component directly
    /// or transitively. A prop limits the first hop to explicit or spread props.
    pub fn list_component_impact(
        &self,
        component: &str,
        package: Option<&str>,
        prop: Option<&str>,
        pagination: Pagination,
    ) -> Result<ComponentAnalysis<ComponentImpact>> {
        ensure!(!component.is_empty(), "expected a component name or ID");
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index(false)?;
        Ok(ComponentAnalysis {
            page: self.component_impact_page(&graph, component, package, prop, pagination),
            diagnostics,
        })
    }

    /// Lists impacts for each selector against one usage graph. Each selector
    /// gets its own page in input order, including repeated selectors.
    pub fn list_component_impacts(
        &self,
        components: &[impl AsRef<str>],
        package: Option<&str>,
        prop: Option<&str>,
        pagination: Pagination,
    ) -> Result<ComponentImpactBatch> {
        ensure!(
            !components.is_empty(),
            "expected at least one component name or ID"
        );
        ensure!(
            components
                .iter()
                .all(|component| !component.as_ref().is_empty()),
            "expected a component name or ID"
        );
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index(false)?;
        let pages = components
            .iter()
            .map(|component| {
                self.component_impact_page(&graph, component.as_ref(), package, prop, pagination)
            })
            .collect();
        Ok(ComponentImpactBatch { pages, diagnostics })
    }

    fn component_impact_page(
        &self,
        graph: &UsageGraph,
        component: &str,
        package: Option<&str>,
        prop: Option<&str>,
        pagination: Pagination,
    ) -> ListPage<ComponentImpact> {
        let id = component.parse::<ComponentId>().ok();
        let targets: BTreeSet<_> = graph
            .iter()
            .filter_map(|(target, usage)| {
                let matched = match target {
                    ValueOrigin::Module(path, binding) => {
                        package.is_none()
                            && (if let Some(id) = id {
                                id == ComponentId::new(self.module_id(path), binding)
                            } else {
                                component == binding
                                    || component.rsplit_once('#').is_some_and(|(file, name)| {
                                        file.strip_prefix("./").unwrap_or(file) == path
                                            && name == binding
                                    })
                            })
                    }
                    ValueOrigin::Package(source, binding) => {
                        package.is_none_or(|package| {
                            source == package
                                || source
                                    .strip_prefix(package)
                                    .is_some_and(|tail| tail.starts_with('/'))
                        }) && (component == binding
                            || (binding == "default" && usage.labels.contains(component)))
                    }
                };
                matched.then(|| target.clone())
            })
            .collect();

        let mut pending = VecDeque::new();
        for target in &targets {
            for ((path, binding), sites) in &graph[target].consumers {
                let Some((span, possible)) = sites.evidence(prop) else {
                    continue;
                };
                pending.push_back((
                    ValueOrigin::Module(path.clone(), binding.clone()),
                    possible,
                    1,
                    span,
                ));
            }
        }
        let mut reached = BTreeMap::new();
        while let Some((target, possible, degree, span)) = pending.pop_front() {
            if targets.contains(&target)
                || reached
                    .get(&target)
                    .is_some_and(|&(existing, _)| existing <= (degree, possible))
            {
                continue;
            }
            reached.insert(target.clone(), ((degree, possible), span));
            if let Some(usage) = graph.get(&target) {
                for ((path, binding), sites) in &usage.consumers {
                    let Some((span, _)) = sites.evidence(None) else {
                        continue;
                    };
                    pending.push_back((
                        ValueOrigin::Module(path.clone(), binding.clone()),
                        possible,
                        degree + 1,
                        span,
                    ));
                }
            }
        }
        let mut rows = Vec::new();
        for (target, ((degree, possible), span)) in reached {
            let ValueOrigin::Module(path, binding) = target else {
                continue;
            };
            let module_id = self.module_id(&path);
            let evidence = match (degree, possible, prop) {
                (1, _, None) => ImpactEvidence::DirectRender,
                (1, false, Some(_)) => ImpactEvidence::ExplicitProp,
                (1, true, Some(_)) => ImpactEvidence::PossibleSpread,
                (_, false, _) => ImpactEvidence::Downstream,
                (_, true, _) => ImpactEvidence::PossibleDownstream,
            };
            rows.push(ComponentImpact {
                id: ComponentId::new(module_id, &binding),
                module_id,
                path,
                binding,
                degree,
                evidence,
                span,
            });
        }
        rows.sort_unstable_by(|a, b| {
            (a.degree, &a.path, &a.binding).cmp(&(b.degree, &b.path, &b.binding))
        });
        pagination.collect(rows.into_iter())
    }

    pub(crate) fn component_index(&self, include_styles: bool) -> Result<ComponentIndex> {
        let packages: BTreeSet<_> = self
            .list_packages(Pagination::default())?
            .rows
            .into_iter()
            .map(|package| package.name)
            .collect();
        let is_declared = |source: &str| packages.contains(package_name(source));
        let paths: Vec<_> = self.module_files(".")?.into_iter().collect();
        let reader = ModuleReader::new(self);
        let parsed: Vec<_> = paths
            .par_iter()
            .map(|path| Self::jsx_usage_at_path(&reader, path, include_styles))
            .collect();
        let mut modules = BTreeMap::new();
        let mut diagnostics = Vec::new();
        for (path, parsed) in paths.iter().zip(parsed) {
            match parsed {
                Err(error) if error.is::<InvalidModule>() => diagnostics.push(error.to_string()),
                parsed => {
                    modules.insert(path.as_str(), parsed?);
                }
            }
        }

        let mut exports = ExportReader::new(self);
        let mut origins = BTreeMap::<_, Option<ValueOrigin>>::new();
        let mut graph = UsageGraph::new();
        for (&path, module) in &modules {
            for (binding, sites) in &module.definitions {
                for site in sites {
                    let target = match &site.target {
                        ComponentReference::Local(name) => {
                            Some(ValueOrigin::Module(path.into(), name.clone()))
                        }
                        ComponentReference::Imported { source, name } => {
                            let key = (parent(path), source.as_str(), name.as_str());
                            match origins.entry(key) {
                                Entry::Occupied(entry) => entry.get().clone(),
                                Entry::Vacant(entry) => {
                                    let origin = match exports.import_usage_origin(
                                        path,
                                        source,
                                        name,
                                        &is_declared,
                                    ) {
                                        Err(error) if error.is::<InvalidModule>() => None,
                                        origin => origin?,
                                    };
                                    entry.insert(origin.clone());
                                    origin
                                }
                            }
                        }
                    };
                    let Some(mut target) = target else { continue };
                    if let ValueOrigin::Module(target_path, name) = &mut target {
                        let Some(module) = modules.get(target_path.as_str()) else {
                            continue;
                        };
                        if name == "default"
                            && let Some(local) = &module.default_binding
                        {
                            name.clone_from(local);
                        }
                        if !module.definitions.contains_key(name)
                            || (target_path == path && name == binding)
                        {
                            continue;
                        }
                    }
                    let use_sites = graph.entry(target).or_default();
                    use_sites.labels.insert(site.label.clone());
                    let edge = use_sites
                        .consumers
                        .entry((path.to_owned(), binding.clone()))
                        .or_default();
                    edge.uses.push(SiteUse {
                        props: site.props.clone(),
                        spread: site.spread,
                        span: site.span,
                    });
                }
            }
        }
        let styles = modules
            .into_iter()
            .flat_map(|(path, module)| {
                module
                    .styles
                    .into_iter()
                    .map(move |(binding, sites)| ((path.to_owned(), binding), sites))
            })
            .collect();
        Ok(ComponentIndex {
            graph,
            styles,
            diagnostics,
        })
    }
}

pub(crate) fn package_name(source: &str) -> &str {
    let index = if source.starts_with('@') {
        source.match_indices('/').nth(1).map(|(index, _)| index)
    } else {
        source.find('/')
    };
    index.map_or(source, |index| &source[..index])
}
