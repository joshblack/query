use napi::{
    bindgen_prelude::{Either, Either3, ToNapiValue, TypeName},
    sys,
};
use napi_derive::napi;

/// A value that is `null` in JavaScript when it is missing, since enum
/// variants drop `None` fields.
pub struct Nullable<T>(Option<T>);

impl<T> TypeName for Nullable<T> {
    fn type_name() -> &'static str {
        "Nullable"
    }

    fn value_type() -> napi::ValueType {
        napi::ValueType::Unknown
    }
}

impl<T: ToNapiValue> ToNapiValue for Nullable<T> {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> napi::Result<sys::napi_value> {
        // SAFETY: napi calls this with a valid `env`, which we forward unchanged.
        unsafe { Option::<T>::to_napi_value(env, value.0) }
    }
}

/// Lets a recursive type hold itself, since napi cannot convert a `Box`.
pub struct Boxed<T>(Box<T>);

impl<T: ToNapiValue> ToNapiValue for Boxed<T> {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> napi::Result<sys::napi_value> {
        // SAFETY: napi calls this with a valid `env`, which we forward unchanged.
        unsafe { T::to_napi_value(env, *value.0) }
    }
}

fn int(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

macro_rules! paged_options {
    ($(#[$doc:meta])* $name:ident { $($fields:tt)* }) => {
        $(#[$doc])*
        #[napi(object, object_to_js = false)]
        pub struct $name {
            /// The project directory, absolute or relative to the current working directory.
            pub root: String,
            $($fields)*
            /// The 1-based page to return. Omit to return every row.
            pub page: Option<f64>,
            /// The number of rows per page. Defaults to 10 and requires `page`.
            pub page_size: Option<f64>,
        }
    };
}

#[napi(object, object_to_js = false)]
pub struct WorkspaceOptions {
    pub root: String,
    /// A workspace ID, package name, or project-relative path.
    pub workspace: String,
}

#[napi(object, object_to_js = false)]
pub struct ModuleSourceOptions {
    pub root: String,
    /// A module ID or project-relative path.
    pub module: String,
}

#[napi(object, object_to_js = false)]
pub struct ComponentOptions {
    pub root: String,
    /// A component ID or `module#binding`.
    pub component: String,
}

#[napi(object, object_to_js = false)]
pub struct NodeParentsOptions {
    /// An opaque module, component, or entrypoint ID.
    pub id: String,
}

paged_options!(ProjectPageOptions {});

paged_options!(WorkspacePageOptions {
    pub workspace: String,
});

paged_options!(WorkspaceEntrypointOptions {
    pub entrypoint: String,
});

paged_options!(WorkspaceEntrypointExportDependentsOptions {
    pub entrypoint: String,
    pub imported: String,
});

paged_options!(ModulePageOptions {
    pub module: String,
});

paged_options!(ModuleExportDependentsOptions {
    pub module: String,
    pub imported: String,
});

paged_options!(ModuleDependencyOptions {
    pub module: String,
    /// The most import hops to follow. Omit to walk every dependency.
    pub max_depth: Option<f64>,
});

paged_options!(ComponentDependencyOptions {
    /// A component ID, `module#binding`, or a module selector.
    pub component: String,
    /// The most reference hops to follow. Omit to walk every dependency.
    pub max_depth: Option<f64>,
});

paged_options! {
    /// Narrows a component impact analysis and selects one page of its rows.
    ComponentImpactOptions {
        /// A component ID, `module#binding`, or component name.
        pub component: String,
        /// The package that exports the component, such as `@primer/react`.
        pub package: Option<String>,
        /// Only count render sites that pass this prop.
        pub prop: Option<String>,
        /// Trace this string value through wrappers. Requires `prop`.
        pub value: Option<String>,
    }
}

paged_options!(ComponentImpactsOptions {
    /// Component IDs, `module#binding` selectors, or component names.
    pub components: Vec<String>,
    /// The package that exports the component, such as `@primer/react`.
    pub package: Option<String>,
    /// Only count render sites that pass this prop.
    pub prop: Option<String>,
    /// Trace this string value through wrappers. Requires `prop`.
    pub value: Option<String>,
});

paged_options! {
    /// Selects public component exports from one package or workspace.
    ComponentExportCandidateOptions {
        pub exported_name: String,
        /// Search every installed version of this package in the project.
        pub package: Option<String>,
        /// Search public entrypoints from this workspace.
        pub workspace: Option<String>,
    }
}

// `///` comments reach napi as raw strings inside a macro, which leaves a
// stray `r"` in `index.d.ts`. Plain `#[doc]` strings keep the docs clean.
paged_options!(StyleSelectorOptions {
    #[doc = " Selector text as written in the stylesheet, with nested selectors resolved. Omit it to list every rule."]
    pub selector: Option<String>,
    #[doc = " Match selectors that contain the text instead of the exact selector."]
    pub contains: Option<bool>,
    #[doc = " Only search this project-relative directory."]
    pub path: Option<String>,
});

paged_options!(StyleImpactOptions {
    pub stylesheet: String,
    pub selector: String,
    /// Limit matching to a CSS property as declared.
    pub property: Option<String>,
});

paged_options!(PackageVersionOptions {
    pub name: String,
    pub version: String,
});

paged_options!(PackageEntrypointOptions {
    pub name: String,
    pub version: String,
    pub subpath: String,
});

paged_options!(PackageExportOptions {
    pub name: String,
    pub version: String,
    pub subpath: String,
    pub imported: String,
});

paged_options!(PackageExportImpactOptions {
    pub name: String,
    pub version: String,
    pub subpath: String,
    pub imported: String,
    /// Only match render sites that pass this prop, including possible prop spreads.
    pub prop: Option<String>,
    /// Fail when the export cannot be resolved or any module is skipped.
    pub strict: Option<bool>,
});

paged_options!(UsedPackageExportsOptions {
    pub name: String,
    pub version: String,
    /// The public subpath, such as `.` or `./button`.
    pub subpath: Option<String>,
});

#[napi(object, object_from_js = false)]
pub struct Position {
    /// 1-based line.
    pub line: u32,
    /// 1-based column.
    pub column: u32,
}

#[napi(object, object_from_js = false)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl From<query::Span> for Span {
    fn from(span: query::Span) -> Self {
        let position = |position: query::Position| Position {
            line: int(position.line),
            column: int(position.column),
        };
        Self {
            start: position(span.start),
            end: position(span.end),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct Workspace {
    /// Opaque workspace ID, such as `w_...`.
    pub id: String,
    /// Project-relative path of the workspace directory.
    pub path: String,
    /// The `name` from the workspace's `package.json`, if any.
    pub name: Option<String>,
}

impl From<query::Workspace> for Workspace {
    fn from(workspace: query::Workspace) -> Self {
        Self {
            id: workspace.id.to_string(),
            path: workspace.path,
            name: workspace.name,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct WorkspaceModule {
    /// Opaque module ID, such as `m_...`.
    pub id: String,
    /// Project-relative path of the module.
    pub path: String,
}

impl From<query::WorkspaceModule> for WorkspaceModule {
    fn from(module: query::WorkspaceModule) -> Self {
        Self {
            id: module.id.to_string(),
            path: module.path,
        }
    }
}

#[napi(string_enum = "camelCase")]
pub enum DependencyKind {
    Dependencies,
    DevDependencies,
    OptionalDependencies,
    PeerDependencies,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct WorkspaceDependency {
    pub name: String,
    /// The `package.json` field that declares the dependency.
    pub kind: DependencyKind,
    pub specifier: String,
    /// The workspace that provides the dependency, or `null` for an external package.
    pub workspace_id: Option<String>,
}

impl From<query::WorkspaceDependency> for WorkspaceDependency {
    fn from(dependency: query::WorkspaceDependency) -> Self {
        Self {
            name: dependency.name,
            kind: match dependency.kind {
                "devDependencies" => DependencyKind::DevDependencies,
                "optionalDependencies" => DependencyKind::OptionalDependencies,
                "peerDependencies" => DependencyKind::PeerDependencies,
                _ => DependencyKind::Dependencies,
            },
            specifier: dependency.specifier,
            workspace_id: dependency.workspace_id.map(|id| id.to_string()),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct Package {
    pub name: String,
    pub version: String,
}

impl From<query::Package> for Package {
    fn from(package: query::Package) -> Self {
        Self {
            name: package.name,
            version: package.version,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct WorkspaceEntrypoint {
    /// Opaque entrypoint ID, such as `e_...`.
    pub id: String,
    /// The public subpath, such as `.` or `./button`.
    pub subpath: String,
    pub module_id: String,
    /// Project-relative path of the entrypoint module.
    pub module_path: String,
}

impl From<query::WorkspaceEntrypoint> for WorkspaceEntrypoint {
    fn from(entrypoint: query::WorkspaceEntrypoint) -> Self {
        Self {
            id: entrypoint.id.to_string(),
            subpath: entrypoint.subpath,
            module_id: entrypoint.module_id.to_string(),
            module_path: entrypoint.path,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct PackageEntrypoint {
    /// The public subpath, such as `.` or `./button`.
    pub subpath: String,
    pub module_id: String,
    /// Project-relative path of the entrypoint module.
    pub module_path: String,
}

impl From<query::PackageEntrypoint> for PackageEntrypoint {
    fn from(entrypoint: query::PackageEntrypoint) -> Self {
        Self {
            subpath: entrypoint.subpath,
            module_id: entrypoint.module_id.to_string(),
            module_path: entrypoint.path,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ModuleSource {
    /// Project-relative path of the module.
    pub path: String,
    pub source: String,
}

impl From<query::ModuleSource> for ModuleSource {
    fn from(module: query::ModuleSource) -> Self {
        Self {
            path: module.path,
            source: module.source,
        }
    }
}

#[napi(string_enum = "lowercase")]
pub enum ImportKind {
    Type,
    Value,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct Import {
    /// The module specifier as written, such as `./button.js`.
    pub specifier: String,
    /// The resolved module ID, or `null` when the import does not resolve to a module.
    pub source: Option<String>,
    /// The imported name, `default`, or `*` for a namespace import.
    pub imported: String,
    pub import_kind: ImportKind,
    pub span: Span,
    /// Project-relative path of the resolved module, when it resolves to one.
    pub module_path: Option<String>,
    /// Project-relative path of the file that contains `span`.
    pub span_path: String,
}

impl From<query::Import> for Import {
    fn from(import: query::Import) -> Self {
        Self {
            specifier: import.specifier,
            source: import.source.map(|id| id.to_string()),
            imported: import.imported,
            import_kind: match import.import_kind {
                query::ImportKind::Type => ImportKind::Type,
                query::ImportKind::Value => ImportKind::Value,
            },
            span: import.span.into(),
            module_path: import.source_path,
            span_path: import.path,
        }
    }
}

#[napi(string_enum = "lowercase")]
pub enum ExportKind {
    Type,
    Value,
}

/// An export of a module. Exports whose origin can't be resolved are listed as
/// `unresolved` rows with a `reason`, so every page is full. `spanPath` is the
/// project-relative file that contains `span`.
#[napi(
    discriminant = "resolution",
    discriminant_case = "lowercase",
    object_from_js = false
)]
pub enum Export {
    Resolved {
        binding: String,
        #[napi(js_name = "exportKind")]
        export_kind: ExportKind,
        span: Span,
        #[napi(js_name = "spanPath")]
        span_path: String,
    },
    Unresolved {
        binding: String,
        reason: String,
        span: Span,
        #[napi(js_name = "spanPath")]
        span_path: String,
    },
}

impl From<query::Export> for Export {
    fn from(export: query::Export) -> Self {
        match export {
            query::Export::Resolved(export) => Self::Resolved {
                binding: export.binding,
                export_kind: match export.export_kind {
                    query::ExportKind::Type => ExportKind::Type,
                    query::ExportKind::Value => ExportKind::Value,
                },
                span: export.span.into(),
                span_path: export.path,
            },
            query::Export::Unresolved(export) => Self::Unresolved {
                binding: export.binding,
                reason: export.reason,
                span: export.span.into(),
                span_path: export.path,
            },
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ModuleDependency {
    pub id: String,
    /// The number of import hops from the starting module.
    pub degree: u32,
    /// Project-relative path of the dependency.
    pub module_path: String,
}

impl From<query::ModuleDependency> for ModuleDependency {
    fn from(dependency: query::ModuleDependency) -> Self {
        Self {
            id: dependency.id.to_string(),
            degree: int(dependency.degree),
            module_path: dependency.path,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct Component {
    /// Opaque component ID, such as `c_...`.
    pub id: String,
    pub binding: String,
    pub span: Span,
    /// Project-relative path of the module that defines the component.
    pub module_path: String,
    /// Project-relative path of the file that contains `span`.
    pub span_path: String,
}

impl Component {
    pub fn new(component: query::Component, path: &str) -> Self {
        Self {
            id: component.id.to_string(),
            binding: component.binding,
            span: component.span.into(),
            module_path: path.into(),
            span_path: path.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ProjectComponent {
    /// Opaque component ID, such as `c_...`.
    pub id: String,
    pub module_id: String,
    /// Project-relative path of the module that defines the component.
    pub path: String,
    pub binding: String,
    pub span: Span,
    /// Project-relative path of the file that contains `span`.
    pub span_path: String,
}

impl From<query::ProjectComponent> for ProjectComponent {
    fn from(component: query::ProjectComponent) -> Self {
        Self {
            id: component.id.to_string(),
            module_id: component.module_id.to_string(),
            span_path: component.path.clone(),
            path: component.path,
            binding: component.binding,
            span: component.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ComponentDependency {
    pub id: String,
    pub binding: String,
    pub module_id: String,
    /// The number of component-reference hops from the starting component.
    pub degree: u32,
    /// Project-relative path of the module that defines the dependency.
    pub module_path: String,
}

impl From<query::ComponentDependency> for ComponentDependency {
    fn from(dependency: query::ComponentDependency) -> Self {
        Self {
            id: dependency.id.to_string(),
            binding: dependency.binding,
            module_id: dependency.module_id.to_string(),
            degree: int(dependency.degree),
            module_path: dependency.path,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ComponentReuse {
    pub binding: String,
    /// The component ID, for a component defined in the project.
    pub id: Option<String>,
    /// The defining module ID, for a component defined in the project.
    pub module_id: Option<String>,
    /// The defining module path, for a component defined in the project.
    pub path: Option<String>,
    /// The package that exports the component, for a package component.
    pub package: Option<String>,
    /// The number of components that render this component.
    pub consumers: u32,
    /// The number of JSX elements that render this component.
    pub render_sites: u32,
}

impl From<query::ComponentReuse> for ComponentReuse {
    fn from(reuse: query::ComponentReuse) -> Self {
        Self {
            binding: reuse.binding,
            id: reuse.id.map(|id| id.to_string()),
            module_id: reuse.module_id.map(|id| id.to_string()),
            path: reuse.path,
            package: reuse.package,
            consumers: int(reuse.consumers),
            render_sites: int(reuse.render_sites),
        }
    }
}

#[napi(string_enum = "kebab-case")]
pub enum ImpactEvidence {
    DirectRender,
    ExplicitProp,
    PossibleSpread,
    Downstream,
    PossibleDownstream,
    PropValueMatch,
    PossiblePropValue,
    OutsideComponent,
    PossibleOutsideComponent,
}

impl From<query::ImpactEvidence> for ImpactEvidence {
    fn from(evidence: query::ImpactEvidence) -> Self {
        match evidence {
            query::ImpactEvidence::DirectRender => Self::DirectRender,
            query::ImpactEvidence::ExplicitProp => Self::ExplicitProp,
            query::ImpactEvidence::PossibleSpread => Self::PossibleSpread,
            query::ImpactEvidence::Downstream => Self::Downstream,
            query::ImpactEvidence::PossibleDownstream => Self::PossibleDownstream,
            query::ImpactEvidence::PropValueMatch => Self::PropValueMatch,
            query::ImpactEvidence::PossiblePropValue => Self::PossiblePropValue,
            query::ImpactEvidence::OutsideComponent => Self::OutsideComponent,
            query::ImpactEvidence::PossibleOutsideComponent => Self::PossibleOutsideComponent,
        }
    }
}

#[napi(string_enum = "kebab-case")]
pub enum PropTraceKind {
    Literal,
    Forward,
    Spread,
    Omitted,
    Unknown,
    Render,
}

#[napi(object, object_from_js = false)]
pub struct PropTraceStep {
    pub path: String,
    pub binding: String,
    pub span: Span,
    pub prop: Option<String>,
    pub kind: PropTraceKind,
    pub input_prop: Option<String>,
}

impl From<query::PropTraceStep> for PropTraceStep {
    fn from(step: query::PropTraceStep) -> Self {
        Self {
            path: step.path,
            binding: step.binding,
            span: step.span.into(),
            prop: step.prop,
            kind: match step.kind {
                query::PropTraceKind::Literal => PropTraceKind::Literal,
                query::PropTraceKind::Forward => PropTraceKind::Forward,
                query::PropTraceKind::Spread => PropTraceKind::Spread,
                query::PropTraceKind::Omitted => PropTraceKind::Omitted,
                query::PropTraceKind::Unknown => PropTraceKind::Unknown,
                query::PropTraceKind::Render => PropTraceKind::Render,
            },
            input_prop: step.input_prop,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ComponentImpact {
    pub id: String,
    pub module_id: String,
    /// Project-relative path of the module that defines the component.
    pub path: String,
    pub binding: String,
    /// The number of render hops from the target component.
    pub degree: u32,
    pub evidence: ImpactEvidence,
    /// The JSX site that links this component to the target.
    pub span: Span,
    /// Project-relative path of the file that contains `span`.
    pub span_path: String,
    /// The JSX sites from this component toward the target, when tracing a value.
    pub prop_trace: Option<Vec<PropTraceStep>>,
}

#[napi(object, object_from_js = false)]
pub struct ComponentExportCandidate {
    pub package: Option<String>,
    pub version: Option<String>,
    pub workspace: Option<String>,
    pub subpath: String,
    pub exported_name: String,
    pub defining_selector: Option<String>,
}

impl From<query::ComponentExportCandidate> for ComponentExportCandidate {
    fn from(candidate: query::ComponentExportCandidate) -> Self {
        Self {
            package: candidate.package,
            version: candidate.version,
            workspace: candidate.workspace.map(|id| id.to_string()),
            subpath: candidate.subpath,
            exported_name: candidate.exported_name,
            defining_selector: candidate.defining_selector,
        }
    }
}

impl From<query::ComponentImpact> for ComponentImpact {
    fn from(impact: query::ComponentImpact) -> Self {
        Self {
            id: impact.id.to_string(),
            module_id: impact.module_id.to_string(),
            span_path: impact.path.clone(),
            path: impact.path,
            binding: impact.binding,
            degree: int(impact.degree),
            evidence: impact.evidence.into(),
            span: impact.span.into(),
            prop_trace: impact
                .prop_trace
                .map(|trace| trace.into_iter().map(PropTraceStep::from).collect()),
        }
    }
}

#[napi(string_enum = "kebab-case")]
pub enum TargetResolution {
    Resolved,
    MissingExport,
    NotInstalled,
}

#[napi(object, object_from_js = false)]
pub struct PackageExportImpactTarget {
    pub package: String,
    pub version: String,
    pub subpath: String,
    pub binding: String,
    pub resolution: TargetResolution,
}

impl From<query::PackageExportImpactTarget> for PackageExportImpactTarget {
    fn from(target: query::PackageExportImpactTarget) -> Self {
        Self {
            package: target.package,
            version: target.version,
            subpath: target.subpath,
            binding: target.binding,
            resolution: match target.resolution {
                query::TargetResolution::Resolved => TargetResolution::Resolved,
                query::TargetResolution::MissingExport => TargetResolution::MissingExport,
                query::TargetResolution::NotInstalled => TargetResolution::NotInstalled,
            },
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct SkippedModule {
    pub path: String,
    pub reason: String,
}

impl From<query::SkippedModule> for SkippedModule {
    fn from(module: query::SkippedModule) -> Self {
        Self {
            path: module.path,
            reason: module.reason,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ImpactCoverage {
    pub files_scanned: u32,
    pub files_skipped: Vec<SkippedModule>,
    pub complete: bool,
}

impl From<query::ImpactCoverage> for ImpactCoverage {
    fn from(coverage: query::ImpactCoverage) -> Self {
        Self {
            files_scanned: int(coverage.files_scanned),
            files_skipped: coverage
                .files_skipped
                .into_iter()
                .map(SkippedModule::from)
                .collect(),
            complete: coverage.complete,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ImpactTraceStep {
    pub path: String,
    pub binding: String,
    pub local_name: String,
}

impl From<query::ImpactTraceStep> for ImpactTraceStep {
    fn from(step: query::ImpactTraceStep) -> Self {
        Self {
            path: step.path,
            binding: step.binding,
            local_name: step.local_name,
        }
    }
}

#[napi(string_enum = "kebab-case")]
pub enum PackageExportTraceEvidence {
    Import,
    Reexport,
    StarReexport,
}

#[napi(object, object_from_js = false)]
pub struct PackageExportTraceSite {
    pub path: String,
    pub local_name: String,
    pub imported: String,
    pub exported: Option<String>,
    pub evidence: PackageExportTraceEvidence,
    pub span: Span,
    pub trace: Vec<String>,
}

impl From<query::PackageExportTraceSite> for PackageExportTraceSite {
    fn from(site: query::PackageExportTraceSite) -> Self {
        Self {
            path: site.path,
            local_name: site.local_name,
            imported: site.imported,
            exported: site.exported,
            evidence: match site.evidence {
                query::PackageExportTraceEvidence::Import => PackageExportTraceEvidence::Import,
                query::PackageExportTraceEvidence::Reexport => PackageExportTraceEvidence::Reexport,
                query::PackageExportTraceEvidence::StarReexport => {
                    PackageExportTraceEvidence::StarReexport
                }
            },
            span: site.span.into(),
            trace: site.trace,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct PackageExportTraceSitePage {
    pub rows: Vec<PackageExportTraceSite>,
    pub total_rows: u32,
    pub page: u32,
    pub page_size: u32,
}

impl PackageExportTraceSitePage {
    pub(super) fn new(
        paging: &super::Paging,
        list: query::ListPage<query::PackageExportTraceSite>,
    ) -> Self {
        Self {
            rows: list
                .rows
                .into_iter()
                .map(PackageExportTraceSite::from)
                .collect(),
            total_rows: int(list.total_rows),
            page: int(paging.number),
            page_size: int(paging.size.unwrap_or(list.total_rows)),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ComponentImpactSite {
    pub id: String,
    pub module_id: String,
    pub path: String,
    pub binding: String,
    pub local_name: String,
    /// The JSX tag as written, such as `ActionList.Item` or `UI.Button`.
    pub tag_name: String,
    pub degree: u32,
    pub evidence: ImpactEvidence,
    pub span: Span,
    /// JSX attributes passed at this site, in source order.
    pub attributes: Vec<Either<NamedSiteAttribute, SpreadSiteAttribute>>,
    pub trace: Vec<ImpactTraceStep>,
}

impl From<query::ComponentImpactSite> for ComponentImpactSite {
    fn from(site: query::ComponentImpactSite) -> Self {
        Self {
            id: site.id.to_string(),
            module_id: site.module_id.to_string(),
            path: site.path,
            binding: site.binding,
            local_name: site.local_name,
            tag_name: site.tag_name,
            degree: int(site.degree),
            evidence: site.evidence.into(),
            span: site.span.into(),
            attributes: site.attributes.into_iter().map(site_attribute).collect(),
            trace: site.trace.into_iter().map(ImpactTraceStep::from).collect(),
        }
    }
}

#[napi(object, object_to_js = false)]
pub struct PackageUsageOptions {
    /// The project directory, absolute or relative to the current working directory.
    pub root: String,
    /// Package names or glob patterns, such as `@primer/react` or `@primer/*`.
    pub packages: Vec<String>,
}

/// Every import binding and JSX site of the matching packages.
#[napi(object, object_from_js = false)]
pub struct PackageUsage {
    pub imports: Vec<PackageUsageImport>,
    pub sites: Vec<PackageUsageSite>,
    /// Problems the query skipped over, such as modules that failed to parse.
    pub diagnostics: Vec<String>,
}

impl From<query::PackageUsage> for PackageUsage {
    fn from(usage: query::PackageUsage) -> Self {
        Self {
            imports: usage
                .imports
                .into_iter()
                .map(PackageUsageImport::from)
                .collect(),
            sites: usage
                .sites
                .into_iter()
                .map(PackageUsageSite::from)
                .collect(),
            diagnostics: usage.diagnostics,
        }
    }
}

/// One binding of an import declaration from a matching package.
#[napi(object, object_from_js = false, use_nullable = true)]
pub struct PackageUsageImport {
    pub module_id: String,
    /// Project-relative path of the importing module.
    pub path: String,
    pub package: String,
    /// The package version this module uses, or `null` when it is unknown.
    pub version: Option<String>,
    /// The public subpath, such as `.` or `./button`.
    pub subpath: String,
    /// The imported name, `default`, or `*` for a namespace import.
    pub imported: String,
    pub local_name: String,
    pub import_kind: ImportKind,
    /// The import binding, such as `Button as LocalButton`.
    pub span: Span,
}

impl From<query::PackageUsageImport> for PackageUsageImport {
    fn from(import: query::PackageUsageImport) -> Self {
        Self {
            module_id: import.module_id.to_string(),
            path: import.path,
            package: import.package,
            version: import.version,
            subpath: import.subpath,
            imported: import.imported,
            local_name: import.local_name,
            import_kind: match import.import_kind {
                query::ImportKind::Type => ImportKind::Type,
                query::ImportKind::Value => ImportKind::Value,
            },
            span: import.span.into(),
        }
    }
}

/// A JSX site that renders a binding imported from a matching package.
#[napi(object, object_from_js = false, use_nullable = true)]
pub struct PackageUsageSite {
    pub id: String,
    pub module_id: String,
    pub path: String,
    /// The component, or top-level binding outside components, that contains the site.
    pub binding: String,
    pub package: String,
    /// The package version this module uses, or `null` when it is unknown.
    pub version: Option<String>,
    pub subpath: String,
    /// The rendered export, such as `Button` for `<UI.Button>`.
    pub imported: String,
    pub local_name: String,
    /// The JSX tag as written, such as `ActionList.Item` or `UI.Button`.
    pub tag_name: String,
    /// `direct-render` inside a component, or `outside-component`.
    pub evidence: ImpactEvidence,
    pub span: Span,
    /// JSX attributes passed at this site, in source order.
    pub attributes: Vec<Either<NamedSiteAttribute, SpreadSiteAttribute>>,
}

impl From<query::PackageUsageSite> for PackageUsageSite {
    fn from(site: query::PackageUsageSite) -> Self {
        Self {
            id: site.id.to_string(),
            module_id: site.module_id.to_string(),
            path: site.path,
            binding: site.binding,
            package: site.package,
            version: site.version,
            subpath: site.subpath,
            imported: site.imported,
            local_name: site.local_name,
            tag_name: site.tag_name,
            evidence: site.evidence.into(),
            span: site.span.into(),
            attributes: site.attributes.into_iter().map(site_attribute).collect(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ComponentImpactSitePage {
    pub rows: Vec<ComponentImpactSite>,
    pub total_rows: u32,
    pub page: u32,
    pub page_size: u32,
}

impl ComponentImpactSitePage {
    pub(super) fn new(
        paging: &super::Paging,
        list: query::ListPage<query::ComponentImpactSite>,
    ) -> Self {
        Self {
            rows: list
                .rows
                .into_iter()
                .map(ComponentImpactSite::from)
                .collect(),
            total_rows: int(list.total_rows),
            page: int(paging.number),
            page_size: int(paging.size.unwrap_or(list.total_rows)),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct PackageExportImpactReport {
    pub target: PackageExportImpactTarget,
    pub coverage: ImpactCoverage,
    pub dependents: super::PackageDependentPage,
    pub trace_sites: PackageExportTraceSitePage,
    pub components: super::ComponentImpactPage,
    pub sites: ComponentImpactSitePage,
}

#[napi(object, object_from_js = false)]
pub struct CssSelectorPage {
    pub rows: Vec<CssSelector>,
    pub total_rows: u32,
    pub page: u32,
    pub page_size: u32,
    pub diagnostics: Vec<String>,
}

#[napi(object, object_from_js = false)]
pub struct CssSelector {
    pub path: String,
    pub selector: String,
    pub conditions: Vec<String>,
    pub span: Span,
    pub declarations: Vec<CssDeclaration>,
}

impl From<query::CssSelector> for CssSelector {
    fn from(rule: query::CssSelector) -> Self {
        Self {
            path: rule.path,
            selector: rule.selector,
            conditions: rule.conditions,
            span: rule.span.into(),
            declarations: rule
                .declarations
                .into_iter()
                .map(CssDeclaration::from)
                .collect(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct StyleImpactPage {
    pub rows: Vec<StyleImpact>,
    pub rules: Vec<CssRule>,
    pub total_rows: u32,
    pub page: u32,
    pub page_size: u32,
    pub diagnostics: Vec<String>,
}

#[napi(object, object_from_js = false)]
pub struct StyleImpact {
    pub id: String,
    pub module_id: String,
    pub path: String,
    pub binding: String,
    /// Render hops from a component that uses a class in the selector.
    pub degree: u32,
    pub uses: Vec<CssClassUse>,
    pub overrides: Vec<StyleOverride>,
    pub inline_overrides: Vec<InlineStyleOverride>,
    pub via: Option<StyleLocation>,
}

impl From<query::StyleImpact> for StyleImpact {
    fn from(row: query::StyleImpact) -> Self {
        Self {
            id: row.id.to_string(),
            module_id: row.module_id.to_string(),
            path: row.path,
            binding: row.binding,
            degree: int(row.degree),
            uses: row.uses.into_iter().map(CssClassUse::from).collect(),
            overrides: row.overrides.into_iter().map(StyleOverride::from).collect(),
            inline_overrides: row
                .inline_overrides
                .into_iter()
                .map(InlineStyleOverride::from)
                .collect(),
            via: row.via.map(StyleLocation::from),
        }
    }
}

#[napi(string_enum = "kebab-case")]
pub enum CssClassUseKind {
    Element,
    ComponentProp,
}

#[napi(object, object_from_js = false)]
pub struct CssClassUse {
    pub kind: CssClassUseKind,
    pub classes: Vec<String>,
    pub span: Span,
}

impl From<query::CssClassUse> for CssClassUse {
    fn from(site: query::CssClassUse) -> Self {
        let kind = match site.kind {
            query::CssClassUseKind::Element => CssClassUseKind::Element,
            query::CssClassUseKind::ComponentProp => CssClassUseKind::ComponentProp,
        };
        Self {
            kind,
            classes: site.classes,
            span: site.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct StyleLocation {
    pub path: String,
    pub span: Span,
}

impl From<query::StyleLocation> for StyleLocation {
    fn from(location: query::StyleLocation) -> Self {
        Self {
            path: location.path,
            span: location.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct CssRule {
    pub path: String,
    pub selector: String,
    pub conditions: Vec<String>,
    pub span: Span,
}

impl From<query::CssRule> for CssRule {
    fn from(rule: query::CssRule) -> Self {
        Self {
            path: rule.path,
            selector: rule.selector,
            conditions: rule.conditions,
            span: rule.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct CssDeclaration {
    pub property: String,
    /// The value as written, without `!important`.
    pub value: String,
    pub important: bool,
    pub span: Span,
}

impl From<query::CssDeclaration> for CssDeclaration {
    fn from(declaration: query::CssDeclaration) -> Self {
        Self {
            property: declaration.property,
            value: declaration.value,
            important: declaration.important,
            span: declaration.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct StyleOverride {
    pub rule: CssRule,
    pub declaration: CssDeclaration,
    pub competing_rule: CssRule,
    pub competing_declaration: CssDeclaration,
    pub element: StyleLocation,
    pub forwarded_at: Option<StyleLocation>,
}

impl From<query::StyleOverride> for StyleOverride {
    fn from(candidate: query::StyleOverride) -> Self {
        Self {
            rule: candidate.rule.into(),
            declaration: candidate.declaration.into(),
            competing_rule: candidate.competing_rule.into(),
            competing_declaration: candidate.competing_declaration.into(),
            element: candidate.element.into(),
            forwarded_at: candidate.forwarded_at.map(StyleLocation::from),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct InlineStyleDeclaration {
    pub path: String,
    /// The CSS property name, such as `background-color` for `backgroundColor`.
    pub property: String,
    /// The CSS value React writes. Absent when the value is not static.
    pub value: Option<String>,
    pub span: Span,
}

impl From<query::InlineStyleDeclaration> for InlineStyleDeclaration {
    fn from(declaration: query::InlineStyleDeclaration) -> Self {
        Self {
            path: declaration.path,
            property: declaration.property,
            value: declaration.value,
            span: declaration.span.into(),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct InlineStyleOverride {
    pub rule: CssRule,
    pub declaration: CssDeclaration,
    pub inline: InlineStyleDeclaration,
    pub element: StyleLocation,
    pub forwarded_at: Option<StyleLocation>,
}

impl From<query::InlineStyleOverride> for InlineStyleOverride {
    fn from(candidate: query::InlineStyleOverride) -> Self {
        Self {
            rule: candidate.rule.into(),
            declaration: candidate.declaration.into(),
            inline: candidate.inline.into(),
            element: candidate.element.into(),
            forwarded_at: candidate.forwarded_at.map(StyleLocation::from),
        }
    }
}

/// A workspace, module, or component that depends on a package.
#[napi(
    discriminant = "kind",
    discriminant_case = "lowercase",
    object_from_js = false
)]
pub enum PackageDependent {
    Workspace {
        id: String,
    },
    Module {
        id: String,
        #[napi(js_name = "modulePath")]
        module_path: String,
    },
    Component {
        id: String,
        #[napi(js_name = "modulePath")]
        module_path: String,
    },
}

impl From<query::PackageDependent> for PackageDependent {
    fn from(dependent: query::PackageDependent) -> Self {
        match dependent {
            query::PackageDependent::Workspace { id } => Self::Workspace { id: id.to_string() },
            query::PackageDependent::Module { id, path } => Self::Module {
                id: id.to_string(),
                module_path: path,
            },
            query::PackageDependent::Component { id, path } => Self::Component {
                id: id.to_string(),
                module_path: path,
            },
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct UsedPackageEntrypoint {
    pub subpath: String,
}

impl From<query::UsedPackageEntrypoint> for UsedPackageEntrypoint {
    fn from(entrypoint: query::UsedPackageEntrypoint) -> Self {
        Self {
            subpath: entrypoint.subpath,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct UsedPackageExport {
    pub subpath: String,
    pub binding: String,
}

impl From<query::UsedPackageExport> for UsedPackageExport {
    fn from(export: query::UsedPackageExport) -> Self {
        Self {
            subpath: export.subpath,
            binding: export.binding,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ModuleTypeOrigin {
    pub module: String,
}

#[napi(object, object_from_js = false)]
pub struct PackageTypeOrigin {
    pub package: String,
    pub export: String,
}

/// The module or package export that declares a referenced type.
pub type TypeOrigin = Either<ModuleTypeOrigin, PackageTypeOrigin>;

fn type_origin(origin: query::TypeOrigin) -> TypeOrigin {
    match origin {
        query::TypeOrigin::Module { module } => Either::A(ModuleTypeOrigin {
            module: module.to_string(),
        }),
        query::TypeOrigin::Package { package, export } => {
            Either::B(PackageTypeOrigin { package, export })
        }
    }
}

/// The structure of a props type annotation.
#[napi(
    discriminant = "kind",
    discriminant_case = "lowercase",
    object_from_js = false
)]
pub enum PropsType {
    Reference {
        name: String,
        #[napi(ts_type = "ModuleTypeOrigin | PackageTypeOrigin | null")]
        origin: Nullable<TypeOrigin>,
        arguments: Vec<PropsType>,
        #[napi(ts_type = "PropsType | null")]
        target: Nullable<Boxed<PropsType>>,
    },
    Intersection {
        types: Vec<PropsType>,
    },
    Union {
        types: Vec<PropsType>,
    },
    Object {
        extends: Vec<PropsType>,
        props: Vec<String>,
    },
    Literal {
        text: String,
    },
    Unknown {
        text: String,
    },
}

impl From<query::PropsType> for PropsType {
    fn from(props_type: query::PropsType) -> Self {
        let all = |types: Vec<query::PropsType>| types.into_iter().map(Self::from).collect();
        match props_type {
            query::PropsType::Reference {
                name,
                origin,
                arguments,
                target,
            } => Self::Reference {
                name,
                origin: Nullable(origin.map(type_origin)),
                arguments: all(arguments),
                target: Nullable(target.map(|target| Boxed(Box::new((*target).into())))),
            },
            query::PropsType::Intersection { types } => Self::Intersection { types: all(types) },
            query::PropsType::Union { types } => Self::Union { types: all(types) },
            query::PropsType::Object { extends, props } => Self::Object {
                extends: all(extends),
                props,
            },
            query::PropsType::Literal { text } => Self::Literal { text },
            query::PropsType::Unknown { text } => Self::Unknown { text },
        }
    }
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct Deprecated {
    pub message: Option<String>,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct JsDocTag {
    /// The tag name without `@`.
    pub tag: String,
    pub text: Option<String>,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct JsDoc {
    pub description: Option<String>,
    pub deprecated: Option<Deprecated>,
    /// The `@default` or `@defaultValue` tag.
    pub default: Option<String>,
    pub examples: Vec<String>,
    pub see: Vec<String>,
    /// Every tag, including the ones above.
    pub tags: Vec<JsDocTag>,
}

impl From<query::JsDoc> for JsDoc {
    fn from(doc: query::JsDoc) -> Self {
        Self {
            description: doc.description,
            deprecated: doc.deprecated.map(|deprecated| Deprecated {
                message: deprecated.message,
            }),
            default: doc.default,
            examples: doc.examples,
            see: doc.see,
            tags: doc
                .tags
                .into_iter()
                .map(|tag| JsDocTag {
                    tag: tag.tag,
                    text: tag.text,
                })
                .collect(),
        }
    }
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct Prop {
    pub name: String,
    /// The declared type as written.
    #[napi(js_name = "type")]
    pub type_text: Option<String>,
    pub optional: Option<bool>,
    /// The default value from destructuring, as written.
    pub default: Option<String>,
    pub jsdoc: Option<JsDoc>,
    pub span: Span,
    /// Project-relative path of the file that declares the prop.
    pub span_path: String,
}

impl From<query::Prop> for Prop {
    fn from(prop: query::Prop) -> Self {
        Self {
            name: prop.name,
            type_text: prop.type_text,
            optional: prop.optional,
            default: prop.default,
            jsdoc: prop.jsdoc.map(JsDoc::from),
            span: prop.span.into(),
            span_path: prop.path,
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ModulePropOrigin {
    pub module: String,
    /// Project-relative path of the module.
    pub path: String,
}

#[napi(object, object_from_js = false)]
pub struct PackagePropOrigin {
    pub package: String,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct ResolvedProp {
    pub name: String,
    #[napi(js_name = "type")]
    pub type_text: String,
    pub optional: bool,
    /// Where the prop is declared, or `null` for a TypeScript built-in.
    pub origin: Option<Either<ModulePropOrigin, PackagePropOrigin>>,
}

impl From<query::ResolvedProp> for ResolvedProp {
    fn from(prop: query::ResolvedProp) -> Self {
        Self {
            name: prop.name,
            type_text: prop.type_text,
            optional: prop.optional,
            origin: prop.origin.map(|origin| match origin {
                query::PropOrigin::Module { module, path } => Either::A(ModulePropOrigin {
                    module: module.to_string(),
                    path,
                }),
                query::PropOrigin::Package { package } => Either::B(PackagePropOrigin { package }),
            }),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct ResolvedProps {
    /// The project-relative `tsconfig.json` the checker used.
    pub tsconfig: String,
    pub props: Vec<ResolvedProp>,
}

#[napi(object, object_from_js = false, use_nullable = true)]
pub struct ComponentProps {
    /// The props type annotation, if the component declares one.
    #[napi(js_name = "type")]
    pub props_type: Option<PropsType>,
    /// The type of a cast on the component, such as `as PolymorphicComponent<...>`.
    pub cast: Option<PropsType>,
    pub props: Vec<Prop>,
    /// Props from the TypeScript checker, when the project has a `tsconfig.json`.
    pub resolved: Option<ResolvedProps>,
}

impl From<query::ComponentProps> for ComponentProps {
    fn from(props: query::ComponentProps) -> Self {
        Self {
            props_type: props.props_type.map(PropsType::from),
            cast: props.cast.map(PropsType::from),
            props: props.props.into_iter().map(Prop::from).collect(),
            resolved: props.resolved.map(|resolved| ResolvedProps {
                tsconfig: resolved.tsconfig,
                props: resolved.props.into_iter().map(ResolvedProp::from).collect(),
            }),
        }
    }
}

#[napi(object, object_from_js = false)]
pub struct NamedAttribute {
    pub name: String,
    /// `true` for a bare attribute, a string literal, or the source of an expression.
    pub value: Either3<bool, String, ExpressionValue>,
}

#[napi(object, object_from_js = false)]
pub struct ExpressionValue {
    pub expression: String,
    /// The value of a string, number, or boolean literal expression, such as
    /// `{'small'}`, `{3}`, `{false}`, or a template literal without expressions.
    pub literal: Option<AttributeLiteral>,
}

/// The value of a literal attribute expression.
#[napi(
    discriminant = "kind",
    discriminant_case = "lowercase",
    object_from_js = false
)]
pub enum AttributeLiteral {
    String { value: String },
    Number { value: f64 },
    Boolean { value: bool },
}

#[napi(object, object_from_js = false)]
pub struct SpreadAttribute {
    /// The source of the spread expression.
    pub spread: String,
}

/// A named JSX attribute at a render site.
#[napi(object, object_from_js = false)]
pub struct NamedSiteAttribute {
    pub name: String,
    /// `true` for a bare attribute, a string literal, or the source of an expression.
    pub value: Either3<bool, String, ExpressionValue>,
    pub span: Span,
}

/// A spread JSX attribute at a render site.
#[napi(object, object_from_js = false)]
pub struct SpreadSiteAttribute {
    /// The source of the spread expression.
    pub spread: String,
    pub span: Span,
}

fn attribute_value(value: query::RenderAttributeValue) -> Either3<bool, String, ExpressionValue> {
    match value {
        query::RenderAttributeValue::Boolean(value) => Either3::A(value),
        query::RenderAttributeValue::String(value) => Either3::B(value),
        query::RenderAttributeValue::Expression {
            expression,
            literal,
        } => Either3::C(ExpressionValue {
            expression,
            literal: literal.map(|literal| match literal {
                query::AttributeLiteral::String(value) => AttributeLiteral::String { value },
                query::AttributeLiteral::Number(value) => AttributeLiteral::Number { value },
                query::AttributeLiteral::Boolean(value) => AttributeLiteral::Boolean { value },
            }),
        }),
    }
}

fn site_attribute(
    attribute: query::SiteAttribute,
) -> Either<NamedSiteAttribute, SpreadSiteAttribute> {
    let span = attribute.span.into();
    match attribute.attribute {
        query::RenderAttribute::Named { name, value } => Either::A(NamedSiteAttribute {
            name,
            value: attribute_value(value),
            span,
        }),
        query::RenderAttribute::Spread { spread } => {
            Either::B(SpreadSiteAttribute { spread, span })
        }
    }
}

/// A node in a JSX tree that a component may return.
#[napi(
    discriminant = "kind",
    discriminant_case = "lowercase",
    object_from_js = false
)]
pub enum RenderNode {
    Element {
        tag: String,
        attributes: Vec<Either<NamedAttribute, SpreadAttribute>>,
        children: Vec<RenderNode>,
    },
    Fragment {
        children: Vec<RenderNode>,
    },
    Text {
        value: String,
    },
    Expression {
        value: String,
    },
}

impl From<query::RenderNode> for RenderNode {
    fn from(node: query::RenderNode) -> Self {
        let all = |nodes: Vec<query::RenderNode>| nodes.into_iter().map(Self::from).collect();
        match node {
            query::RenderNode::Element {
                tag,
                attributes,
                children,
            } => Self::Element {
                tag,
                attributes: attributes
                    .into_iter()
                    .map(|attribute| match attribute {
                        query::RenderAttribute::Named { name, value } => {
                            Either::A(NamedAttribute {
                                name,
                                value: attribute_value(value),
                            })
                        }
                        query::RenderAttribute::Spread { spread } => {
                            Either::B(SpreadAttribute { spread })
                        }
                    })
                    .collect(),
                children: all(children),
            },
            query::RenderNode::Fragment { children } => Self::Fragment {
                children: all(children),
            },
            query::RenderNode::Text { value } => Self::Text { value },
            query::RenderNode::Expression { value } => Self::Expression { value },
        }
    }
}
