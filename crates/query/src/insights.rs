use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use anyhow::{Result, ensure};
use rayon::prelude::*;
use serde::Serialize;

use crate::{
    ComponentId, ListPage, ModuleId, PackageDependent, Pagination, Project, Span,
    components::{ComponentReference, JsxUse, ModuleJsxUsage, StyleUse},
    exports::{ExportReader, ValueOrigin},
    package_usage::UsageMode,
    packages::parent,
    project::ModuleReader,
    prop_flow::{self, PropTraceStep},
    render::SiteAttribute,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prop_trace: Option<Vec<PropTraceStep>>,
}

/// Restricts impact to an explicit or spread prop, or traces a string value
/// through JSX consumers.
#[derive(Clone, Copy, Debug)]
pub enum ComponentPropFilter<'a> {
    Name(&'a str),
    Value { prop: &'a str, value: &'a str },
}

impl<'a> ComponentPropFilter<'a> {
    pub fn from_options(prop: Option<&'a str>, value: Option<&'a str>) -> Result<Option<Self>> {
        match (prop, value) {
            (Some(prop), Some(value)) => {
                ensure!(!prop.is_empty(), "expected a prop name with value");
                Ok(Some(Self::Value { prop, value }))
            }
            (Some(prop), None) => Ok(Some(Self::Name(prop))),
            (None, Some(_)) => anyhow::bail!("prop is required with value"),
            (None, None) => Ok(None),
        }
    }

    fn traces_values(self) -> bool {
        matches!(self, Self::Value { .. })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageExportImpactTarget {
    pub package: String,
    pub version: String,
    pub subpath: String,
    pub binding: String,
    pub resolution: TargetResolution,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetResolution {
    Resolved,
    MissingExport,
    NotInstalled,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactCoverage {
    pub files_scanned: usize,
    pub files_skipped: Vec<crate::SkippedModule>,
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactTraceStep {
    pub path: String,
    pub binding: String,
    pub local_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentImpactSite {
    pub id: ComponentId,
    pub module_id: ModuleId,
    pub path: String,
    pub binding: String,
    pub local_name: String,
    /// The JSX tag as written, such as `ActionList.Item` or `UI.Button`.
    pub tag_name: String,
    pub degree: usize,
    pub evidence: ImpactEvidence,
    pub span: Span,
    /// JSX attributes passed at this site, in source order.
    pub attributes: Vec<SiteAttribute>,
    pub trace: Vec<ImpactTraceStep>,
}

#[derive(Debug)]
pub struct PackageExportImpactAnalysis {
    pub target: PackageExportImpactTarget,
    pub coverage: ImpactCoverage,
    pub dependents: ListPage<PackageDependent>,
    pub trace_sites: ListPage<crate::PackageExportTraceSite>,
    pub components: ListPage<ComponentImpact>,
    pub sites: ListPage<ComponentImpactSite>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImpactEvidence {
    DirectRender,
    ExplicitProp,
    PossibleSpread,
    Downstream,
    PossibleDownstream,
    PropValueMatch,
    PossiblePropValue,
    /// A JSX site outside every detected component, such as module-level JSX
    /// or JSX in a callback stored in data.
    OutsideComponent,
    /// A JSX site outside every detected component that may pass the prop
    /// through a spread.
    PossibleOutsideComponent,
}

#[derive(Default)]
pub(crate) struct Sites {
    pub uses: Vec<SiteUse>,
}

pub(crate) type SiteUse = JsxUse;

impl SiteUse {
    /// The export name for an imported target.
    fn imported(&self) -> Option<&str> {
        match &*self.target {
            ComponentReference::Imported { name, .. } => Some(name.as_str()),
            ComponentReference::Local(_) => None,
        }
    }

    /// Whether this site renders `member` of the target, or the target itself
    /// when `member` is `None`. Without a prop, a member site such as
    /// `<ActionList.Item>` also counts as a use of `ActionList`.
    fn selects(&self, member: Option<&str>, prop: Option<&str>) -> bool {
        match member {
            Some(member) => self.member() == Some(member),
            None => prop.is_none() || self.member().is_none(),
        }
    }
}

impl Sites {
    /// Returns the first site that passes `prop`, falling back to the first
    /// spread site; without a prop, any site qualifies. Sites inside
    /// components come before outside sites.
    fn evidence(&self, member: Option<&str>, prop: Option<&str>) -> Option<(&SiteUse, bool)> {
        let uses = self.uses.iter().filter(|site| site.selects(member, prop));
        let Some(prop) = prop else {
            return uses
                .min_by_key(|site| site.outside)
                .map(|site| (site, false));
        };
        let mut spread = None;
        for site in uses.filter(|site| !site.outside).chain(
            self.uses
                .iter()
                .filter(|site| site.outside && site.selects(member, Some(prop))),
        ) {
            if site.props.iter().any(|name| &**name == prop) {
                return Some((site, false));
            }
            if spread.is_none() && site.spread {
                spread = Some((site, true));
            }
        }
        spread
    }

    /// Sites inside components, which are the only ones followed downstream.
    fn downstream(&self) -> impl Iterator<Item = &SiteUse> {
        self.uses.iter().filter(|site| !site.outside)
    }

    fn matching(&self, member: Option<&str>, prop: Option<&str>) -> Vec<&SiteUse> {
        self.uses
            .iter()
            .filter(|site| site.selects(member, prop))
            .filter(|site| {
                prop.is_none_or(|prop| site.spread || site.props.iter().any(|name| &**name == prop))
            })
            .collect()
    }

    /// Sites that render the target itself inside a component.
    pub(crate) fn component_roots(&self) -> impl Iterator<Item = &SiteUse> {
        self.uses
            .iter()
            .filter(|site| !site.outside && site.member().is_none())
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
    pub skipped: Vec<crate::SkippedModule>,
    pub files_scanned: usize,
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
        self.list_with_filter(
            component,
            package,
            prop.map(ComponentPropFilter::Name),
            pagination,
        )
    }

    /// Lists impacts with optional prop-value tracing without scanning again.
    pub fn list_with_filter(
        &self,
        component: &str,
        package: Option<&str>,
        filter: Option<ComponentPropFilter<'_>>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentImpact>> {
        ensure!(!component.is_empty(), "expected a component name or ID");
        Ok(self.project.component_impact_page(
            &self.graph,
            component,
            package,
            filter,
            true,
            pagination,
        ))
    }
}

impl Project {
    /// Scans the project once for repeated impact queries. Open a new project
    /// and session to include later filesystem changes.
    pub fn component_impact_session(&self) -> Result<ComponentImpactSession<'_>> {
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index_with_prop_flow(false, true, false, true)?;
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
            .filter(|(_, usage)| {
                usage
                    .consumers
                    .values()
                    .any(|sites| sites.component_roots().next().is_some())
            })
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
                    consumers: usage
                        .consumers
                        .values()
                        .filter(|sites| sites.component_roots().next().is_some())
                        .count(),
                    render_sites: usage
                        .consumers
                        .values()
                        .map(|sites| sites.component_roots().count())
                        .sum(),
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
        self.list_component_impact_with_filter(
            component,
            package,
            prop.map(ComponentPropFilter::Name),
            pagination,
        )
    }

    /// Lists impacts with optional prop-value tracing.
    pub fn list_component_impact_with_filter(
        &self,
        component: &str,
        package: Option<&str>,
        filter: Option<ComponentPropFilter<'_>>,
        pagination: Pagination,
    ) -> Result<ComponentAnalysis<ComponentImpact>> {
        self.analyze_component_consumers(component, package, filter, true, pagination)
    }

    /// Lists project components that render the selected component directly
    /// or, with `transitive`, through other components.
    pub fn list_component_dependents(
        &self,
        component: &str,
        package: Option<&str>,
        transitive: bool,
        pagination: Pagination,
    ) -> Result<ComponentAnalysis<ComponentImpact>> {
        self.analyze_component_consumers(component, package, None, transitive, pagination)
    }

    fn analyze_component_consumers(
        &self,
        component: &str,
        package: Option<&str>,
        filter: Option<ComponentPropFilter<'_>>,
        transitive: bool,
        pagination: Pagination,
    ) -> Result<ComponentAnalysis<ComponentImpact>> {
        ensure!(!component.is_empty(), "expected a component name or ID");
        let ComponentIndex {
            graph, diagnostics, ..
        } = self.component_index_with_prop_flow(
            false,
            filter.is_some_and(ComponentPropFilter::traces_values),
            false,
            true,
        )?;
        Ok(ComponentAnalysis {
            page: self
                .component_impact_page(&graph, component, package, filter, transitive, pagination),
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
        self.list_component_impacts_with_filter(
            components,
            package,
            prop.map(ComponentPropFilter::Name),
            pagination,
        )
    }

    /// Lists impacts for each selector with optional prop-value tracing.
    pub fn list_component_impacts_with_filter(
        &self,
        components: &[impl AsRef<str>],
        package: Option<&str>,
        filter: Option<ComponentPropFilter<'_>>,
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
        } = self.component_index_with_prop_flow(
            false,
            filter.is_some_and(ComponentPropFilter::traces_values),
            false,
            true,
        )?;
        let pages = components
            .iter()
            .map(|component| {
                self.component_impact_page(
                    &graph,
                    component.as_ref(),
                    package,
                    filter,
                    true,
                    pagination,
                )
            })
            .collect();
        Ok(ComponentImpactBatch { pages, diagnostics })
    }

    fn component_impact_page(
        &self,
        graph: &UsageGraph,
        component: &str,
        package: Option<&str>,
        filter: Option<ComponentPropFilter<'_>>,
        transitive: bool,
        pagination: Pagination,
    ) -> ListPage<ComponentImpact> {
        let id = component.parse::<ComponentId>().ok();
        let (component, member) = if id.is_some() {
            (component, None)
        } else {
            split_member(component)
        };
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

        let prop = match filter {
            Some(ComponentPropFilter::Value { prop, value }) => {
                return impact_page(
                    prop_flow::impact_rows(self, graph, &targets, member, prop, value),
                    pagination,
                );
            }
            Some(ComponentPropFilter::Name(prop)) => Some(prop),
            None => None,
        };
        let mut pending = VecDeque::new();
        for target in &targets {
            for ((path, binding), sites) in &graph[target].consumers {
                let Some((site, possible)) = sites.evidence(member, prop) else {
                    continue;
                };
                pending.push_back((
                    ValueOrigin::Module(path.clone(), binding.clone()),
                    possible,
                    1,
                    site.span(),
                    site.outside,
                ));
            }
        }
        let mut reached = BTreeMap::new();
        while let Some((target, possible, degree, span, outside)) = pending.pop_front() {
            if targets.contains(&target)
                || reached
                    .get(&target)
                    .is_some_and(|&(existing, _, was_outside)| {
                        (existing, was_outside) <= ((degree, possible), outside)
                    })
            {
                continue;
            }
            reached.insert(target.clone(), ((degree, possible), span, outside));
            // Outside sites are direct only, even when the owner shares a
            // name with a component.
            if transitive
                && !outside
                && let Some(usage) = graph.get(&target)
            {
                for ((path, binding), sites) in &usage.consumers {
                    let Some(site) = sites.downstream().next() else {
                        continue;
                    };
                    pending.push_back((
                        ValueOrigin::Module(path.clone(), binding.clone()),
                        possible,
                        degree + 1,
                        site.span(),
                        false,
                    ));
                }
            }
        }
        let mut rows = Vec::new();
        for (target, ((degree, possible), span, outside)) in reached {
            let ValueOrigin::Module(path, binding) = target else {
                continue;
            };
            let module_id = self.module_id(&path);
            let evidence = impact_evidence(degree, possible, prop, outside);
            rows.push(ComponentImpact {
                id: ComponentId::new(module_id, &binding),
                module_id,
                path,
                binding,
                degree,
                evidence,
                span,
                prop_trace: None,
            });
        }
        impact_page(rows, pagination)
    }

    /// Traces one exact package export to its project dependents and JSX sites.
    #[expect(
        clippy::too_many_arguments,
        reason = "The public API takes the exact export selector and query options separately"
    )]
    pub fn list_package_export_impact(
        &self,
        package: &str,
        version: &str,
        subpath: &str,
        imported: &str,
        prop: Option<&str>,
        strict: bool,
        pagination: Pagination,
    ) -> Result<PackageExportImpactAnalysis> {
        crate::package_usage::validate_subpath(subpath)?;
        ensure!(!imported.is_empty(), "expected an imported binding");
        let source = if subpath == "." {
            package.to_owned()
        } else {
            format!("{package}/{}", subpath.strip_prefix("./").unwrap())
        };
        let resolution =
            match self.package_export_is_component(package, version, subpath, imported)? {
                Some(true) => TargetResolution::Resolved,
                Some(false) => TargetResolution::MissingExport,
                None => TargetResolution::NotInstalled,
            };

        let package_analysis = self.package_usage(package, version, UsageMode::Impact)?;
        let trace_sites = self.package_export_trace_sites(
            &package_analysis.index,
            package,
            version,
            subpath,
            imported,
        )?;
        let dependencies = self.package_export_dependents_from_index(
            &package_analysis.index,
            subpath,
            imported,
            Pagination::default(),
        )?;
        let allowed_bindings: BTreeSet<_> = trace_sites
            .iter()
            .filter_map(|site| match site.evidence {
                crate::PackageExportTraceEvidence::Import => Some((
                    site.path.as_str(),
                    site.local_name.as_str(),
                    site.imported.as_str(),
                )),
                _ => None,
            })
            .collect();
        let ComponentIndex {
            graph,
            skipped: component_skips,
            files_scanned: component_files_scanned,
            ..
        } = self.component_index_with_prop_flow(false, false, true, true)?;

        let mut skipped = BTreeMap::new();
        for file in package_analysis.skipped.into_iter().chain(component_skips) {
            skipped.entry(file.path).or_insert(file.reason);
        }
        let files_scanned = package_analysis.files_scanned.max(component_files_scanned);
        let files_skipped: Vec<_> = skipped
            .into_iter()
            .map(|(path, reason)| crate::SkippedModule { path, reason })
            .collect();
        let complete = files_skipped.is_empty() && matches!(resolution, TargetResolution::Resolved);
        if strict {
            ensure!(
                matches!(resolution, TargetResolution::Resolved),
                "cannot resolve component export {package}@{version} {subpath}#{imported}"
            );
            ensure!(
                files_skipped.is_empty(),
                "incomplete component impact analysis: {} file(s) could not be scanned",
                files_skipped.len()
            );
        }

        let targets: Vec<_> = graph
            .keys()
            .filter(|target| {
                matches!(
                    target,
                    ValueOrigin::Package(actual, binding)
                        if actual == &source && binding == imported
                )
            })
            .cloned()
            .collect();
        let mut pending = VecDeque::new();
        for target in &targets {
            if let Some(usage) = graph.get(target) {
                for ((path, binding), sites) in &usage.consumers {
                    for site in sites.matching(None, prop) {
                        if !site.imported().is_some_and(|imported| {
                            allowed_bindings.contains(&(
                                path.as_str(),
                                site.local_binding(),
                                imported,
                            ))
                        }) {
                            continue;
                        }
                        pending.push_back((
                            ValueOrigin::Module(path.clone(), binding.clone()),
                            prop.is_some_and(|prop| !site.props.iter().any(|name| &**name == prop)),
                            1,
                            site.span(),
                            site.jsx_attributes.clone(),
                            site.label().to_owned(),
                            site.tag_name.to_string(),
                            site.outside,
                            Vec::new(),
                        ));
                    }
                }
            }
        }

        let mut seen = BTreeMap::<(String, String), (usize, bool, bool)>::new();
        let mut component_rows = BTreeMap::new();
        let mut site_rows = BTreeMap::new();
        while let Some((
            target,
            possible,
            degree,
            span,
            attributes,
            local_name,
            tag_name,
            outside,
            trace,
        )) = pending.pop_front()
        {
            let ValueOrigin::Module(path, binding) = target else {
                continue;
            };
            let key = (path.clone(), binding.clone());
            let current = (degree, possible, outside);
            let is_best = seen.get(&key).is_none_or(|&existing| current < existing);
            if is_best {
                seen.insert(key.clone(), current);
            }
            let module_id = self.module_id(&path);
            let evidence = impact_evidence(degree, possible, prop, outside);
            let mut site_trace = trace;
            site_trace.push(ImpactTraceStep {
                path: path.clone(),
                binding: binding.clone(),
                local_name: local_name.clone(),
            });
            if is_best {
                component_rows.insert(
                    key,
                    ComponentImpact {
                        id: ComponentId::new(module_id, &binding),
                        module_id,
                        path: path.clone(),
                        binding: binding.clone(),
                        degree,
                        evidence,
                        span,
                        prop_trace: None,
                    },
                );
            }
            let site_key = (
                path.clone(),
                span.start.line,
                span.start.column,
                span.end.line,
                span.end.column,
            );
            let row = ComponentImpactSite {
                id: ComponentId::new(module_id, &binding),
                module_id,
                path: path.clone(),
                binding: binding.clone(),
                local_name,
                tag_name,
                degree,
                evidence,
                span,
                attributes: attributes.to_vec(),
                trace: site_trace.clone(),
            };
            match site_rows.entry(site_key) {
                Entry::Vacant(entry) => {
                    entry.insert((current, row));
                }
                Entry::Occupied(mut entry) if current < entry.get().0 => {
                    entry.insert((current, row));
                }
                _ => {}
            }
            if is_best
                && !outside
                && let Some(usage) = graph.get(&ValueOrigin::Module(path, binding))
            {
                for ((consumer_path, consumer_binding), sites) in &usage.consumers {
                    for site in sites.downstream() {
                        pending.push_back((
                            ValueOrigin::Module(consumer_path.clone(), consumer_binding.clone()),
                            possible,
                            degree + 1,
                            site.span(),
                            site.jsx_attributes.clone(),
                            site.label().to_owned(),
                            site.tag_name.to_string(),
                            false,
                            site_trace.clone(),
                        ));
                    }
                }
            }
        }
        let mut components: Vec<_> = component_rows.into_values().collect();
        components.sort_unstable_by(|a, b| {
            (a.degree, &a.path, &a.binding).cmp(&(b.degree, &b.path, &b.binding))
        });
        let mut site_rows: Vec<_> = site_rows.into_values().map(|(_, row)| row).collect();
        site_rows.sort_unstable_by(|a, b| {
            (
                a.degree,
                &a.path,
                &a.binding,
                a.span.start.line,
                a.span.start.column,
            )
                .cmp(&(
                    b.degree,
                    &b.path,
                    &b.binding,
                    b.span.start.line,
                    b.span.start.column,
                ))
        });
        let dependents = pagination.collect(dependencies.rows.into_iter());
        Ok(PackageExportImpactAnalysis {
            target: PackageExportImpactTarget {
                package: package.into(),
                version: version.into(),
                subpath: subpath.into(),
                binding: imported.into(),
                resolution,
            },
            coverage: ImpactCoverage {
                files_scanned,
                files_skipped,
                complete,
            },
            dependents,
            trace_sites: pagination.collect(trace_sites.into_iter()),
            components: pagination.collect(components.into_iter()),
            sites: pagination.collect(site_rows.into_iter()),
        })
    }

    pub(crate) fn component_index(&self, include_styles: bool) -> Result<ComponentIndex> {
        self.component_index_with_prop_flow(include_styles, false, false, false)
    }

    fn component_index_with_prop_flow(
        &self,
        include_styles: bool,
        include_prop_flow: bool,
        include_attributes: bool,
        include_outside: bool,
    ) -> Result<ComponentIndex> {
        let packages: BTreeSet<_> = self
            .list_packages(Pagination::default())?
            .rows
            .into_iter()
            .map(|package| package.name)
            .collect();
        let is_declared = |source: &str| packages.contains(package_name(source));
        let paths: Vec<_> = self.module_files(".")?.into_iter().collect();
        let files_scanned = paths.len();
        let reader = ModuleReader::new(self);
        let parsed: Vec<_> = paths
            .par_iter()
            .map(|path| {
                Self::jsx_usage_at_path(
                    &reader,
                    path,
                    include_styles,
                    include_prop_flow,
                    include_attributes,
                    include_outside,
                )
            })
            .collect();
        let mut modules = BTreeMap::new();
        let mut diagnostics = Vec::new();
        let mut skipped = Vec::new();
        for (path, parsed) in paths.iter().zip(parsed) {
            match parsed {
                Err(error) if error.is::<InvalidModule>() => {
                    diagnostics.push(error.to_string());
                    let invalid = error.downcast_ref::<InvalidModule>().unwrap();
                    skipped.push(crate::SkippedModule {
                        path: invalid.path.clone(),
                        reason: invalid.diagnostic.clone(),
                    });
                }
                parsed => {
                    modules.insert(path.as_str(), parsed?);
                }
            }
        }

        let mut exports = ExportReader::new(self);
        let mut origins = BTreeMap::<_, Option<ValueOrigin>>::new();
        // Style analysis follows imports into installed packages, so a caller's
        // `className` or `style` can meet the package component's own classes.
        let mut installed_origins = BTreeMap::<_, Option<ValueOrigin>>::new();
        let mut installed = BTreeMap::<String, Option<ModuleJsxUsage>>::new();
        let mut graph = UsageGraph::new();
        // Outside sites outnumber component sites, so move them into the graph.
        let mut outside_sites: BTreeMap<_, _> = modules
            .iter_mut()
            .map(|(&path, module)| (path, std::mem::take(&mut module.outside)))
            .collect();
        for (&path, module) in &modules {
            let owners = module
                .definitions
                .iter()
                .map(|(binding, sites)| (binding.clone(), sites.clone()))
                .chain(outside_sites.remove(path).unwrap_or_default());
            for (binding, sites) in owners {
                for site in sites {
                    let target = match &*site.target {
                        ComponentReference::Local(name) => {
                            Some(ValueOrigin::Module(path.into(), name.clone()))
                        }
                        ComponentReference::Imported { source, name } => {
                            let key = (parent(path), site.target.clone());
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
                    // Only component roots carry styles, so other sites keep
                    // their package edge.
                    if include_styles
                        && !site.outside
                        && site.member().is_none()
                        && let ComponentReference::Imported { source, name } = &*site.target
                        && !matches!(&target, ValueOrigin::Module(target_path, _)
                            if modules.contains_key(target_path.as_str()))
                    {
                        let key = (parent(path), site.target.clone());
                        let origin = installed_origins
                            .entry(key)
                            .or_insert_with(|| {
                                // Packages without installed source keep their package edge.
                                exports
                                    .import_value_origin(path, source, name)
                                    .ok()
                                    .flatten()
                            })
                            .clone();
                        if let Some(ValueOrigin::Module(installed_path, _)) = &origin {
                            if !modules.contains_key(installed_path.as_str())
                                && !installed.contains_key(installed_path)
                            {
                                let usage = Self::jsx_usage_at_path(
                                    &reader,
                                    installed_path,
                                    true,
                                    false,
                                    false,
                                    false,
                                )
                                .map_err(|error| {
                                    diagnostics.push(error.to_string());
                                })
                                .ok();
                                installed.insert(installed_path.clone(), usage);
                            }
                            target = origin.expect("matched a module origin");
                        }
                    }
                    if let ValueOrigin::Module(target_path, name) = &mut target {
                        let Some(module) = modules.get(target_path.as_str()).or_else(|| {
                            installed.get(target_path.as_str()).and_then(Option::as_ref)
                        }) else {
                            continue;
                        };
                        if name == "default"
                            && let Some(local) = &module.default_binding
                        {
                            name.clone_from(local);
                        }
                        if !module.definitions.contains_key(name)
                            || (target_path == path && *name == binding)
                        {
                            continue;
                        }
                    }
                    let use_sites = graph.entry(target).or_default();
                    use_sites.labels.insert(site.label().to_owned());
                    let edge = use_sites
                        .consumers
                        .entry((path.to_owned(), binding.clone()))
                        .or_default();
                    edge.uses.push(site);
                }
            }
        }
        for sites in graph
            .values_mut()
            .flat_map(|usage| usage.consumers.values_mut())
        {
            sites.uses.shrink_to_fit();
        }
        let styles = modules
            .into_iter()
            .map(|(path, module)| (path.to_owned(), module))
            .chain(
                installed
                    .into_iter()
                    .filter_map(|(path, module)| Some((path, module?))),
            )
            .flat_map(|(path, module)| {
                module
                    .styles
                    .into_iter()
                    .map(move |(binding, sites)| ((path.clone(), binding), sites))
            })
            .collect();
        Ok(ComponentIndex {
            graph,
            styles,
            diagnostics,
            skipped,
            files_scanned,
        })
    }
}

fn impact_page(
    mut rows: Vec<ComponentImpact>,
    pagination: Pagination,
) -> ListPage<ComponentImpact> {
    rows.sort_unstable_by(|a, b| {
        (a.degree, &a.path, &a.binding).cmp(&(b.degree, &b.path, &b.binding))
    });
    pagination.collect(rows.into_iter())
}

fn impact_evidence(
    degree: usize,
    possible: bool,
    prop: Option<&str>,
    outside: bool,
) -> ImpactEvidence {
    if outside {
        return if possible {
            ImpactEvidence::PossibleOutsideComponent
        } else {
            ImpactEvidence::OutsideComponent
        };
    }
    match (degree, possible, prop) {
        (1, _, None) => ImpactEvidence::DirectRender,
        (1, false, Some(_)) => ImpactEvidence::ExplicitProp,
        (1, true, Some(_)) => ImpactEvidence::PossibleSpread,
        (_, false, _) => ImpactEvidence::Downstream,
        (_, true, _) => ImpactEvidence::PossibleDownstream,
    }
}

/// Splits a member selector such as `ActionList.Item` or `./a.tsx#List.Item`
/// into the component selector and its member path.
fn split_member(selector: &str) -> (&str, Option<&str>) {
    let start = selector.rfind('#').map_or(0, |index| index + 1);
    match selector[start..].find('.') {
        Some(dot) => (&selector[..start + dot], Some(&selector[start + dot + 1..])),
        None => (selector, None),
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
