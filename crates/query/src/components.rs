use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::{ScopeFlags, Scoping, SemanticBuilder, SymbolId};
use oxc_span::GetSpan;
use rayon::prelude::*;
use serde::Serialize;

mod path;
pub use path::ComponentPathStep;

use crate::{
    ComponentId, ListPage, ModuleId, Pagination, Project, Span, WorkspaceId,
    exports::{ExportReader, ModuleExport},
    packages::parent,
    project::{ModuleReader, normalize},
    prop_flow::{PropAttribute, PropValue},
    props::{ComponentProps, Signature, collect_props},
    render::{RenderNode, SiteAttribute, append_trees, render_attribute, visit_jsx},
    resolution::Resolver,
    resolved::resolve_props,
    syntax::{InvalidModule, SourceIndex, import_binding, is_type, parse, span_at},
};

#[derive(Debug, Serialize)]
pub struct Component {
    pub id: ComponentId,
    pub binding: String,
    pub span: Span,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectComponent {
    pub id: ComponentId,
    pub module_id: ModuleId,
    /// Path to the defining module, relative to the project root.
    pub path: String,
    pub binding: String,
    pub span: Span,
}

#[derive(Debug)]
pub struct ProjectComponents {
    pub page: ListPage<ProjectComponent>,
    /// Parse errors for modules omitted from the component list.
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDependency {
    pub id: ComponentId,
    pub binding: String,
    pub module_id: ModuleId,
    #[serde(skip)]
    pub path: String,
    pub degree: usize,
}

pub(crate) struct ComponentInspection {
    pub definition: String,
    pub render: Vec<RenderNode>,
    pub props: ComponentProps,
    pub dependencies: Vec<ComponentDependency>,
}

impl Project {
    /// Lists exported JSX components and the local components they reference.
    pub fn list_components(
        &self,
        module: &ModuleId,
        pagination: Pagination,
    ) -> Result<ListPage<Component>> {
        Ok(pagination.collect(
            self.components_at_path(&self.module_path(module)?, || *module)?
                .into_iter(),
        ))
    }

    /// Lists components across the project's source modules, ordered by path and binding.
    /// Reports syntax errors without dropping results from other modules.
    pub fn list_project_components(&self, pagination: Pagination) -> Result<ProjectComponents> {
        Ok(self
            .components_in_files(self.module_files(".")?, pagination)?
            .0)
    }

    pub(crate) fn list_project_components_for_diff(
        &self,
    ) -> Result<(ProjectComponents, BTreeMap<String, String>)> {
        self.components_in_files(self.module_files(".")?, Pagination::default())
    }

    /// Lists components in the modules a workspace owns, ordered by path and binding.
    /// Files in nested workspaces belong to those workspaces and are excluded.
    pub fn list_workspace_components(
        &self,
        workspace: &WorkspaceId,
        pagination: Pagination,
    ) -> Result<ProjectComponents> {
        Ok(self
            .components_in_files(self.workspace_module_files(workspace)?, pagination)?
            .0)
    }

    fn components_in_files(
        &self,
        files: BTreeSet<String>,
        pagination: Pagination,
    ) -> Result<(ProjectComponents, BTreeMap<String, String>)> {
        let paths: Vec<_> = files.into_iter().collect();
        let modules: Vec<_> = paths
            .into_par_iter()
            .map(|path| {
                self.components_at_path(&path, || self.module_id(&path))
                    .map(|components| (path, components))
            })
            .collect();
        let mut invalid_modules = BTreeMap::new();
        let mut rows = Vec::new();
        for module in modules {
            let (path, components) = match module {
                Err(error) if error.is::<InvalidModule>() => {
                    let path = error
                        .downcast_ref::<InvalidModule>()
                        .expect("error was checked as InvalidModule")
                        .path
                        .clone();
                    invalid_modules.insert(path, error.to_string());
                    continue;
                }
                module => module?,
            };
            rows.extend(components.into_iter().map(|component| ProjectComponent {
                id: component.id,
                module_id: component.id.module(),
                path: path.clone(),
                binding: component.binding,
                span: component.span,
            }));
        }
        let diagnostics = invalid_modules.values().cloned().collect();
        Ok((
            ProjectComponents {
                page: pagination.collect(rows.into_iter()),
                diagnostics,
            },
            invalid_modules,
        ))
    }

    /// Lists the possible JSX trees returned by a component in the module.
    pub fn render(&self, module: &ModuleId, binding: &str) -> Result<Vec<RenderNode>> {
        self.render_selected(module, Selection::Binding(binding))
    }

    /// Lists the possible JSX trees returned by an opaque component ID.
    pub fn render_by_id(&self, id: &ComponentId) -> Result<Vec<RenderNode>> {
        self.render_selected(&id.module(), Selection::Id(*id))
    }

    /// Lists the unique component dependencies at their shortest distance.
    pub fn list_component_dependencies(
        &self,
        module: &ModuleId,
        binding: &str,
        max_depth: Option<usize>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentDependency>> {
        self.component_dependencies(
            module,
            Some(Selection::Binding(binding)),
            max_depth,
            pagination,
        )
    }

    /// Lists the component dependencies of an opaque component ID.
    pub fn list_component_dependencies_by_id(
        &self,
        id: &ComponentId,
        max_depth: Option<usize>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentDependency>> {
        self.component_dependencies(
            &id.module(),
            Some(Selection::Id(*id)),
            max_depth,
            pagination,
        )
    }

    /// Lists the components a module's exports and top-level statements reference,
    /// such as the component passed to `registerApp("name", () => App)`.
    pub fn list_module_component_dependencies(
        &self,
        module: &ModuleId,
        max_depth: Option<usize>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentDependency>> {
        self.component_dependencies(module, None, max_depth, pagination)
    }

    fn component_dependencies(
        &self,
        module: &ModuleId,
        selection: Option<Selection<'_>>,
        max_depth: Option<usize>,
        pagination: Pagination,
    ) -> Result<ListPage<ComponentDependency>> {
        let path = self.module_path(module)?;
        let binding = self.with_components(&path, |components, program, _| {
            let binding = match selection {
                Some(selection) => {
                    let key = components.component_key(selection)?;
                    components.definitions[&key].binding
                }
                None => MODULE_NODE,
            };
            Ok((binding.to_owned(), components.reference_graph(program)))
        })?;
        let (binding, graph) = binding;
        let ignored_modules = BTreeSet::new();
        let mut context = ComponentDependencyContext {
            project: self,
            graphs: HashMap::from([(path.clone(), graph)]),
            resolver: Resolver::new(self),
            exports: ExportReader::new(self),
            ignored_modules: &ignored_modules,
        };
        let rows = context.rows(&path, &binding, max_depth)?;
        Ok(
            pagination.collect(rows.into_iter().map(|((path, binding), degree)| {
                let module_id = self.module_id(&path);
                ComponentDependency {
                    id: ComponentId::new(module_id, &binding),
                    binding,
                    module_id,
                    path,
                    degree,
                }
            })),
        )
    }

    pub(crate) fn inspect_components_for_diff(
        &self,
        rows: &[&ProjectComponent],
        ignored_modules: &BTreeSet<String>,
    ) -> Result<HashMap<ComponentId, ComponentInspection>> {
        let mut modules = BTreeMap::<String, Vec<&ProjectComponent>>::new();
        for row in rows {
            modules.entry(row.path.clone()).or_default().push(*row);
        }

        let mut graphs = HashMap::new();
        let mut inspections = HashMap::new();
        for (path, rows) in modules {
            self.with_components(&path, |components, program, source| {
                graphs.insert(path.clone(), components.reference_graph(program));
                for row in rows {
                    let key = components.component_key(Selection::Id(row.id))?;
                    let definition = &components.definitions[&key];
                    let inspection = ComponentInspection {
                        definition: source
                            [definition.span.start as usize..definition.span.end as usize]
                            .to_owned(),
                        render: components.render(key, source)?,
                        props: props_for_key(
                            self,
                            &path,
                            components,
                            program,
                            source,
                            key,
                            PropsOptions {
                                resolve: false,
                                ignored_modules,
                            },
                        )?,
                        dependencies: Vec::new(),
                    };
                    inspections.insert(row.id, inspection);
                }
                Ok(())
            })?;
        }

        let mut context = ComponentDependencyContext {
            project: self,
            graphs,
            resolver: Resolver::new(self),
            exports: ExportReader::new_ignoring(self, ignored_modules),
            ignored_modules,
        };
        for row in rows {
            let dependencies = context.rows(&row.path, &row.binding, Some(1))?;
            inspections
                .get_mut(&row.id)
                .context("missing component inspection")?
                .dependencies = dependencies
                .into_iter()
                .map(|((path, binding), degree)| {
                    let module_id = self.module_id(&path);
                    ComponentDependency {
                        id: ComponentId::new(module_id, &binding),
                        binding,
                        module_id,
                        path,
                        degree,
                    }
                })
                .collect();
        }
        Ok(inspections)
    }

    fn render_selected(
        &self,
        module: &ModuleId,
        selection: Selection<'_>,
    ) -> Result<Vec<RenderNode>> {
        self.with_components(&self.module_path(module)?, |components, _, source| {
            let key = components.component_key(selection)?;
            components.render(key, source)
        })
    }

    /// Gets the declared props and destructuring defaults of a component.
    pub fn props(&self, module: &ModuleId, binding: &str) -> Result<ComponentProps> {
        self.props_selected(module, Selection::Binding(binding), true)
    }

    /// Gets the declared props and defaults for an opaque component ID.
    pub fn props_by_id(&self, id: &ComponentId) -> Result<ComponentProps> {
        self.props_selected(&id.module(), Selection::Id(*id), true)
    }

    /// Gets declared props and defaults without running the TypeScript checker.
    pub fn declared_props_by_id(&self, id: &ComponentId) -> Result<ComponentProps> {
        self.props_selected(&id.module(), Selection::Id(*id), false)
    }

    fn props_selected(
        &self,
        module: &ModuleId,
        selection: Selection<'_>,
        resolve: bool,
    ) -> Result<ComponentProps> {
        let path = self.module_path(module)?;
        self.with_components(&path, |components, program, source| {
            let key = components.component_key(selection)?;
            props_for_key(
                self,
                &path,
                components,
                program,
                source,
                key,
                PropsOptions {
                    resolve,
                    ignored_modules: &BTreeSet::new(),
                },
            )
        })
    }

    fn components_at_path(
        &self,
        path: &str,
        module: impl FnOnce() -> ModuleId,
    ) -> Result<Vec<Component>> {
        self.with_components(path, |components, _, source| {
            Ok(components.list(source, module))
        })
    }

    pub(crate) fn component_import_users(
        &self,
        path: &str,
        specifier: &str,
        imported: &str,
    ) -> Result<Vec<String>> {
        self.with_components(path, |components, program, source| {
            let mut imports = HashSet::new();
            let mut namespaces = HashSet::new();
            for (symbol, reference) in components.imports(program) {
                if let ComponentReference::Imported { source, name } = reference
                    && source == specifier
                {
                    if name == imported {
                        imports.insert(symbol);
                    } else if name == "*" {
                        namespaces.insert(symbol);
                    }
                }
            }
            let mut rows = Vec::new();
            if !imports.is_empty() || !namespaces.is_empty() {
                let module = self.module_id(path);
                for component in components.list(source, || module) {
                    let key = components.component_key(Selection::Binding(&component.binding))?;
                    let mut references = Symbols::new(components.scoping);
                    components.definitions[&key]
                        .value
                        .visit_references(&mut references);
                    if !references.ids.is_disjoint(&imports)
                        || references.members.iter().any(|(symbol, member)| {
                            *member == imported && namespaces.contains(symbol)
                        })
                    {
                        rows.push(component.binding);
                    }
                }
            }
            Ok(rows)
        })
    }

    pub(crate) fn jsx_usage_at_path(
        reader: &ModuleReader<'_>,
        path: &str,
        include_styles: bool,
        include_prop_flow: bool,
        include_attributes: bool,
        include_outside: bool,
    ) -> Result<ModuleJsxUsage> {
        let source = &reader.read(path)?;
        let allocator = Allocator::default();
        let program = allocator.alloc(parse(&allocator, source, path)?);
        Self::jsx_usage_in_program(
            program,
            source,
            path,
            include_styles,
            include_prop_flow,
            include_attributes,
            include_outside,
        )
    }

    /// Like [`Self::jsx_usage_at_path`], for a module the caller already parsed.
    pub(crate) fn jsx_usage_in_program<'a>(
        program: &'a Program<'a>,
        source: &'a str,
        path: &str,
        include_styles: bool,
        include_prop_flow: bool,
        include_attributes: bool,
        include_outside: bool,
    ) -> Result<ModuleJsxUsage> {
        // Even a module without JSX can define a component through React.lazy.
        if !(program.source_type.is_jsx() && source.as_bytes().contains(&b'<'))
            && !program.body.iter().any(|statement| {
                matches!(statement, Statement::ImportDeclaration(import)
                    if import.source.value.as_str() == Some("react"))
            })
        {
            return Ok(ModuleJsxUsage::default());
        }
        with_component_program(program, source, |components, program, source| {
            let imports = components.imports(program);
            let positions = SourceIndex::new(source);
            let mut cache = SiteCache::default();
            let mut definitions = BTreeMap::new();
            let mut styles = BTreeMap::new();
            for (&key, definition) in &components.definitions {
                if components.is_component(key) {
                    let implementation = components.implementation(key, |_, _| {});
                    let mut visitor = JsxUses {
                        components,
                        imports: &imports,
                        source,
                        positions: &positions,
                        cache: &mut cache,
                        outside: false,
                        include_attributes,
                        sites: Vec::new(),
                        inputs: include_prop_flow.then(|| {
                            implementation
                                .as_ref()
                                .map(|implementation| implementation.prop_bindings(components))
                                .unwrap_or_default()
                        }),
                    };
                    // Parameter defaults run when the component renders.
                    if let Value::Function(function) = definition.value {
                        visitor.visit_formal_parameters(&function.params);
                    }
                    definition.value.visit_references(&mut visitor);
                    // A wrapper such as `memo(Impl)` renders the JSX in `Impl`.
                    match implementation {
                        Some(Implementation::Function(function))
                            if !definition.span.contains_inclusive(function.span) =>
                        {
                            visitor.visit_formal_parameters(&function.params);
                            if let Some(body) = &function.body {
                                visitor.visit_function_body(body);
                            }
                        }
                        Some(Implementation::Arrow(function))
                            if !definition.span.contains_inclusive(function.span) =>
                        {
                            visitor.visit_arrow_function_expression(function);
                        }
                        _ => {}
                    }
                    definitions.insert(definition.binding.to_owned(), visitor.sites);
                    if include_styles {
                        let implementation = components.implementation(key, |_, _| {});
                        let class_name = implementation.as_ref().and_then(|implementation| {
                            implementation.class_name_binding(components)
                        });
                        let style = implementation
                            .as_ref()
                            .and_then(|implementation| implementation.style_binding(components));
                        let mut visitor = StyleUses {
                            components,
                            imports: &imports,
                            directory: parent(path),
                            source,
                            class_name,
                            style,
                            sites: Vec::new(),
                        };
                        components.returns(key, |expression| visitor.visit_expression(expression));
                        if !visitor.sites.is_empty() {
                            styles.insert(definition.binding.to_owned(), visitor.sites);
                        }
                    }
                }
            }
            let mut outside = BTreeMap::<String, Vec<JsxUse>>::new();
            if include_outside {
                let mut visitor = JsxUses {
                    components,
                    imports: &imports,
                    source,
                    positions: &positions,
                    cache: &mut cache,
                    outside: true,
                    include_attributes,
                    sites: Vec::new(),
                    inputs: include_prop_flow.then(PropBindings::default),
                };
                let mut collect = |owner: &str, visitor: &mut JsxUses<'_, '_>| {
                    // Only components can be impacted, so drop local targets
                    // that are not one.
                    let sites = visitor.sites.drain(..).filter(|site| {
                        !matches!(&*site.target, ComponentReference::Local(name)
                            if !definitions.contains_key(name))
                    });
                    let mut sites = sites.peekable();
                    if sites.peek().is_some() {
                        outside.entry(owner.to_owned()).or_default().extend(sites);
                    }
                };
                for statement in &program.body {
                    match statement {
                        Statement::ExportDeclaration(node) => {
                            visit_owned_declaration(&node.declaration, &mut visitor, &mut collect);
                        }
                        Statement::ExportDefaultDeclaration(node) => {
                            let owner = match &node.declaration {
                                ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                                    function.id.as_ref().map(|id| id.name.as_str())
                                }
                                ExportDefaultDeclarationKind::ClassDeclaration(class) => {
                                    class.id.as_ref().map(|id| id.name.as_str())
                                }
                                _ => None,
                            };
                            visitor.visit_export_default_declaration(node);
                            collect(owner.unwrap_or("default"), &mut visitor);
                        }
                        _ => {
                            if let Some(declaration) = statement.as_declaration() {
                                visit_owned_declaration(declaration, &mut visitor, &mut collect);
                            } else {
                                visitor.visit_statement(statement);
                                collect(MODULE_NODE, &mut visitor);
                            }
                        }
                    }
                }
            }
            for sites in outside.values_mut() {
                sites.shrink_to_fit();
            }
            let default_binding = components
                .exports
                .get("default")
                .and_then(|key| components.definitions.get(key))
                .map(|definition| definition.binding.to_owned());
            Ok(ModuleJsxUsage {
                definitions,
                outside,
                default_binding,
                styles,
            })
        })
    }

    fn with_components<T>(
        &self,
        path: &str,
        query: impl for<'a> FnOnce(&Components<'a>, &'a Program<'a>, &'a str) -> Result<T>,
    ) -> Result<T> {
        with_components(path, &self.read_module(path)?, query)
    }
}

/// Visits a top-level declaration and collects its JSX sites under the
/// binding it declares, or the module for patterns without one binding.
fn visit_owned_declaration<'a>(
    declaration: &Declaration<'a>,
    visitor: &mut JsxUses<'a, '_>,
    collect: &mut impl FnMut(&str, &mut JsxUses<'a, '_>),
) {
    match declaration {
        Declaration::VariableDeclaration(node) => {
            for declarator in &node.declarations {
                visitor.visit_variable_declarator(declarator);
                let owner = match &declarator.id {
                    BindingPattern::BindingIdentifier(id) => id.name.as_str(),
                    _ => MODULE_NODE,
                };
                collect(owner, visitor);
            }
        }
        Declaration::FunctionDeclaration(function) => {
            visitor.visit_function(function, ScopeFlags::Function);
            collect(
                function
                    .id
                    .as_ref()
                    .map_or(MODULE_NODE, |id| id.name.as_str()),
                visitor,
            );
        }
        Declaration::ClassDeclaration(class) => {
            visitor.visit_class(class);
            collect(
                class.id.as_ref().map_or(MODULE_NODE, |id| id.name.as_str()),
                visitor,
            );
        }
        Declaration::TSNamespaceDeclaration(namespace) => {
            visitor.visit_ts_namespace_declaration(namespace);
            collect(namespace.id.name.as_str(), visitor);
        }
        _ => {
            visitor.visit_declaration(declaration);
            collect(MODULE_NODE, visitor);
        }
    }
}

fn with_components<T>(
    path: &str,
    source: &str,
    query: impl for<'a> FnOnce(&Components<'a>, &'a Program<'a>, &'a str) -> Result<T>,
) -> Result<T> {
    let allocator = Allocator::default();
    let program = allocator.alloc(parse(&allocator, source, path)?);
    with_component_program(program, source, query)
}

fn with_component_program<'a, T>(
    program: &'a Program<'a>,
    source: &'a str,
    query: impl for<'b> FnOnce(&Components<'b>, &'b Program<'b>, &'b str) -> Result<T>,
) -> Result<T> {
    let semantic = SemanticBuilder::new().build(program).semantic;
    query(
        &Components::new(program, semantic.scoping()),
        program,
        source,
    )
}

struct PropsOptions<'a> {
    resolve: bool,
    ignored_modules: &'a BTreeSet<String>,
}

fn props_for_key<'a>(
    project: &Project,
    path: &str,
    components: &Components<'a>,
    program: &'a Program<'a>,
    source: &'a str,
    key: Key,
    options: PropsOptions<'_>,
) -> Result<ComponentProps> {
    let binding = components.definitions[&key].binding;
    ensure!(
        components.is_component(key),
        "{binding:?} is not a JSX component"
    );
    let mut wrapper_type = None;
    let implementation = components.implementation(key, |call, wrapper| {
        let index = usize::from(matches!(wrapper, Wrapper::ForwardRef));
        if let Some(ty) = call
            .type_arguments
            .as_ref()
            .and_then(|arguments| arguments.params.get(index))
        {
            wrapper_type = Some(ty);
        }
    });
    let parameter = match implementation {
        Some(Implementation::Function(function)) => function.params.items.first(),
        Some(Implementation::Arrow(function)) => function.params.items.first(),
        _ => None,
    };
    let cast = match components.definitions[&key].value {
        Value::Expression(expression) => outermost_cast(expression),
        Value::Function(_) => None,
    };
    let mut props = collect_props(
        project,
        path,
        program,
        source,
        Signature {
            parameter,
            wrapper_type,
            cast,
        },
        options.ignored_modules,
    )?;
    if options.resolve {
        props.resolved = resolve_props(project, path, binding, props.type_span);
    }
    Ok(props)
}

/// Lists static members read from each namespace import, such as `Button`
/// in `<UI.Button />`, keyed by the namespace's local name.
pub(crate) fn namespace_members<'a>(
    program: &'a Program<'a>,
) -> HashMap<&'a str, BTreeSet<&'a str>> {
    let semantic = SemanticBuilder::new().build(program).semantic;
    let mut references = Symbols::new(semantic.scoping());
    references.visit_program(program);
    let mut members = HashMap::<_, BTreeSet<_>>::new();
    for statement in &program.body {
        let Statement::ImportDeclaration(import) = statement else {
            continue;
        };
        for specifier in import.specifiers.iter().flatten() {
            if let ImportDeclarationSpecifier::ImportNamespaceSpecifier(node) = specifier
                && !import.import_kind.is_type()
                && let Some(symbol) = node.local.symbol_id.get()
            {
                members.entry(node.local.name.as_str()).or_default().extend(
                    references
                        .members
                        .iter()
                        .filter(|(target, _)| *target == symbol)
                        .map(|(_, member)| *member),
                );
            }
        }
    }
    members
}

pub(crate) fn import_member_paths<'a>(
    program: &'a Program<'a>,
) -> HashMap<&'a str, BTreeSet<Vec<&'a str>>> {
    let semantic = SemanticBuilder::new().build(program).semantic;
    let imports = program
        .body
        .iter()
        .filter_map(|statement| match statement {
            Statement::ImportDeclaration(import) => Some(import),
            _ => None,
        })
        .flat_map(|import| import.specifiers.iter().flatten())
        .filter_map(|specifier| {
            let local = match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(node) => &node.local,
                ImportDeclarationSpecifier::ImportDefaultSpecifier(node) => &node.local,
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(node) => &node.local,
            };
            Some((local.symbol_id.get()?, local.name.as_str()))
        })
        .collect();
    let mut paths = ImportMemberPaths {
        scoping: semantic.scoping(),
        imports,
        paths: HashMap::new(),
    };
    paths.visit_program(program);
    paths.paths
}

struct ImportMemberPaths<'a, 'b> {
    scoping: &'b Scoping,
    imports: HashMap<SymbolId, &'a str>,
    paths: HashMap<&'a str, BTreeSet<Vec<&'a str>>>,
}

impl<'a> ImportMemberPaths<'a, '_> {
    fn add(&mut self, root: &IdentifierReference<'a>, mut members: Vec<&'a str>) {
        if let Some(reference) = root.reference_id.get()
            && let Some(symbol) = self.scoping.get_reference(reference).symbol_id()
            && let Some(&local) = self.imports.get(&symbol)
        {
            members.reverse();
            self.paths.entry(local).or_default().insert(members);
        }
    }

    /// Records each static key that an object pattern reads, such as
    /// `format` in `const { format: run } = tools`, including nested keys.
    fn add_pattern(
        &mut self,
        root: &IdentifierReference<'a>,
        pattern: &BindingPattern<'a>,
        path: &mut Vec<&'a str>,
    ) {
        let pattern = match pattern {
            BindingPattern::AssignmentPattern(assignment) => &assignment.left,
            pattern => pattern,
        };
        let BindingPattern::ObjectPattern(object) = pattern else {
            return;
        };
        for property in &object.properties {
            let Some(name) = static_key(&property.key, property.computed) else {
                continue;
            };
            path.push(name);
            self.add(root, path.iter().rev().copied().collect());
            self.add_pattern(root, &property.value, path);
            path.pop();
        }
    }

    /// Records each static key that a destructuring assignment reads, such
    /// as `format` in `({ format: run } = tools)`, including nested keys.
    fn add_assignment_target(
        &mut self,
        root: &IdentifierReference<'a>,
        object: &ObjectAssignmentTarget<'a>,
        path: &mut Vec<&'a str>,
    ) {
        for property in &object.properties {
            let (name, nested) = match property {
                AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(property) => {
                    (property.binding.name.as_str(), None)
                }
                AssignmentTargetProperty::AssignmentTargetPropertyProperty(property) => {
                    let Some(name) = static_key(&property.name, property.computed) else {
                        continue;
                    };
                    let nested = match &property.binding {
                        AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(target) => {
                            match &target.binding {
                                AssignmentTarget::ObjectAssignmentTarget(object) => Some(object),
                                _ => None,
                            }
                        }
                        AssignmentTargetMaybeDefault::ObjectAssignmentTarget(object) => {
                            Some(object)
                        }
                        _ => None,
                    };
                    (name, nested)
                }
            };
            path.push(name);
            self.add(root, path.iter().rev().copied().collect());
            if let Some(object) = nested {
                self.add_assignment_target(root, object, path);
            }
            path.pop();
        }
    }
}

fn static_key<'a>(key: &PropertyKey<'a>, computed: bool) -> Option<&'a str> {
    match key {
        PropertyKey::StaticIdentifier(key) if !computed => Some(key.name.as_str()),
        PropertyKey::StringLiteral(key) => key.value.as_str(),
        _ => None,
    }
}

/// The identifier at the root of a static member chain, and the members
/// read from it in order.
fn member_root<'a, 'b>(
    expression: &'b Expression<'a>,
) -> Option<(&'b IdentifierReference<'a>, Vec<&'a str>)> {
    let mut members = Vec::new();
    let mut object = expression.get_inner_expression();
    while let Expression::StaticMemberExpression(member) = object {
        members.push(member.property.name.as_str());
        object = member.object.get_inner_expression();
    }
    let Expression::Identifier(root) = object else {
        return None;
    };
    members.reverse();
    Some((root, members))
}

impl<'a> Visit<'a> for ImportMemberPaths<'a, '_> {
    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        if let Some((root, mut members)) = declarator.init.as_ref().and_then(member_root) {
            self.add_pattern(root, &declarator.id, &mut members);
        }
        walk::walk_variable_declarator(self, declarator);
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if assignment.operator == AssignmentOperator::Assign
            && let AssignmentTarget::ObjectAssignmentTarget(object) = &assignment.left
            && let Some((root, mut members)) = member_root(&assignment.right)
        {
            self.add_assignment_target(root, object, &mut members);
        }
        walk::walk_assignment_expression(self, assignment);
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        let mut members = vec![member.property.name.as_str()];
        let mut object = member.object.get_inner_expression();
        while let Expression::StaticMemberExpression(member) = object {
            members.push(member.property.name.as_str());
            object = member.object.get_inner_expression();
        }
        if let Expression::Identifier(root) = object {
            self.add(root, members);
        }
        walk::walk_static_member_expression(self, member);
    }

    fn visit_jsx_member_expression(&mut self, member: &JSXMemberExpression<'a>) {
        let mut members = vec![member.property.name.as_str()];
        let mut object = &member.object;
        while let JSXMemberExpressionObject::MemberExpression(member) = object {
            members.push(member.property.name.as_str());
            object = &member.object;
        }
        if let JSXMemberExpressionObject::IdentifierReference(root) = object {
            self.add(root, members);
        }
        walk::walk_jsx_member_expression(self, member);
    }

    fn visit_ts_qualified_name(&mut self, name: &TSQualifiedName<'a>) {
        let mut members = vec![name.right.name.as_str()];
        let mut left = &name.left;
        while let TSTypeName::QualifiedName(name) = left {
            members.push(name.right.name.as_str());
            left = &name.left;
        }
        if let TSTypeName::IdentifierReference(root) = left {
            self.add(root, members);
        }
        walk::walk_ts_qualified_name(self, name);
    }
}

#[derive(Clone, Copy)]
enum Selection<'a> {
    Binding(&'a str),
    Id(ComponentId),
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Key {
    Local(SymbolId),
    Default,
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Function(&'a Function<'a>),
    Expression(&'a Expression<'a>),
}

#[derive(Clone, Copy)]
enum Wrapper {
    React,
    Memo,
    ForwardRef,
    Lazy,
}

enum Implementation<'a> {
    Function(&'a Function<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
    Lazy,
}

fn outermost_cast<'a>(mut expression: &'a Expression<'a>) -> Option<&'a TSType<'a>> {
    loop {
        match expression {
            Expression::TSAsExpression(cast) => return Some(&cast.type_annotation),
            Expression::ParenthesizedExpression(parenthesized) => {
                expression = &parenthesized.expression;
            }
            Expression::TSSatisfiesExpression(satisfies) => expression = &satisfies.expression,
            Expression::TSNonNullExpression(non_null) => expression = &non_null.expression,
            _ => return None,
        }
    }
}

fn wrapper(name: &str) -> Option<Wrapper> {
    match name {
        "memo" => Some(Wrapper::Memo),
        "forwardRef" => Some(Wrapper::ForwardRef),
        "lazy" => Some(Wrapper::Lazy),
        "default" | "*" => Some(Wrapper::React),
        _ => None,
    }
}

struct Definition<'a> {
    binding: &'a str,
    span: oxc_span::Span,
    value: Value<'a>,
}

struct Components<'a> {
    scoping: &'a Scoping,
    definitions: HashMap<Key, Definition<'a>>,
    exports: HashMap<String, Key>,
    wrappers: HashMap<SymbolId, Wrapper>,
}

impl<'a> Components<'a> {
    fn new(program: &'a Program<'a>, scoping: &'a Scoping) -> Self {
        let mut components = Self {
            scoping,
            definitions: HashMap::new(),
            exports: HashMap::new(),
            wrappers: HashMap::new(),
        };
        for statement in &program.body {
            match statement {
                Statement::ExportDeclaration(node) => {
                    components.declaration(&node.declaration, true);
                }
                Statement::ExportNamedDeclaration(node) => {
                    for specifier in &node.specifiers {
                        if !is_type(node.export_kind, specifier.export_kind)
                            && let ModuleExportName::IdentifierReference(local) = &specifier.local
                            && let Some(symbol) = components.symbol(local)
                        {
                            components
                                .exports
                                .insert(specifier.exported.name().to_string(), Key::Local(symbol));
                        }
                    }
                }
                Statement::ExportDefaultDeclaration(node) => {
                    let declaration = &node.declaration;
                    match declaration {
                        ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                            components.function(function, true, true);
                        }
                        _ => {
                            if let Some(expression) = declaration.as_expression() {
                                let key = if let Expression::Identifier(reference) =
                                    expression.get_inner_expression()
                                    && let Some(symbol) = components.symbol(reference)
                                {
                                    Key::Local(symbol)
                                } else {
                                    components.definitions.insert(
                                        Key::Default,
                                        Definition {
                                            binding: "default",
                                            span: expression.span(),
                                            value: Value::Expression(expression),
                                        },
                                    );
                                    Key::Default
                                };
                                components.exports.insert("default".into(), key);
                            }
                        }
                    }
                }
                Statement::ImportDeclaration(node)
                    if node.source.value.as_str() == Some("react") =>
                {
                    for specifier in node.specifiers.iter().flatten() {
                        let (local, imported, kind) = import_binding(specifier);
                        if !is_type(node.import_kind, kind)
                            && let Some(wrapper) = wrapper(imported)
                            && let Some(symbol) =
                                scoping.get_binding(scoping.root_scope_id(), local.into())
                        {
                            components.wrappers.insert(symbol, wrapper);
                        }
                    }
                }
                _ => {
                    if let Some(declaration) = statement.as_declaration() {
                        components.declaration(declaration, false);
                    }
                }
            }
        }
        components
    }

    fn symbol(&self, reference: &IdentifierReference<'_>) -> Option<SymbolId> {
        self.scoping
            .get_reference(reference.reference_id.get()?)
            .symbol_id()
    }

    fn declaration(&mut self, declaration: &'a Declaration<'a>, exported: bool) {
        match declaration {
            Declaration::FunctionDeclaration(function) => self.function(function, exported, false),
            Declaration::VariableDeclaration(node) => {
                for declarator in &node.declarations {
                    if let BindingPattern::BindingIdentifier(id) = &declarator.id
                        && let Some(symbol) = id.symbol_id.get()
                        && let Some(init) = &declarator.init
                    {
                        let binding = id.name.as_str();
                        let key = Key::Local(symbol);
                        self.definitions.insert(
                            key,
                            Definition {
                                binding,
                                span: declarator.span,
                                value: Value::Expression(init),
                            },
                        );
                        if exported {
                            self.exports.insert(binding.into(), key);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn function(&mut self, function: &'a Function<'a>, exported: bool, default: bool) {
        let (key, binding) = if let Some(id) = &function.id
            && let Some(symbol) = id.symbol_id.get()
        {
            (Key::Local(symbol), id.name.as_str())
        } else if default {
            (Key::Default, "default")
        } else {
            return;
        };
        if function.body.is_none() {
            return;
        }
        self.definitions.insert(
            key,
            Definition {
                binding,
                span: function.span,
                value: Value::Function(function),
            },
        );
        if exported {
            self.exports
                .insert(if default { "default" } else { binding }.into(), key);
        }
    }

    fn call_wrapper(&self, call: &CallExpression<'_>) -> Option<Wrapper> {
        match call.callee.get_inner_expression() {
            Expression::Identifier(id) => self.wrappers.get(&self.symbol(id)?).copied(),
            Expression::StaticMemberExpression(member) => {
                let Expression::Identifier(id) = member.object.get_inner_expression() else {
                    return None;
                };
                if matches!(self.wrappers.get(&self.symbol(id)?), Some(Wrapper::React))
                    && matches!(
                        member.property.name.as_str(),
                        "memo" | "forwardRef" | "lazy"
                    )
                {
                    return wrapper(member.property.name.as_str());
                }
                None
            }
            _ => None,
        }
    }

    fn implementation(
        &self,
        key: Key,
        mut on_wrapper: impl FnMut(&'a CallExpression<'a>, Wrapper),
    ) -> Option<Implementation<'a>> {
        let mut seen = HashSet::new();
        let mut value = self.definitions[&key].value;
        let mut forwarded = false;
        loop {
            match value {
                Value::Function(function) => return Some(Implementation::Function(function)),
                Value::Expression(expression) => match expression.get_inner_expression() {
                    Expression::ArrowFunctionExpression(function) => {
                        return Some(Implementation::Arrow(function));
                    }
                    Expression::FunctionExpression(function) => {
                        return Some(Implementation::Function(function));
                    }
                    Expression::CallExpression(call) => match self.call_wrapper(call) {
                        Some(Wrapper::Lazy) => return Some(Implementation::Lazy),
                        Some(wrapper @ (Wrapper::Memo | Wrapper::ForwardRef)) => {
                            let argument =
                                call.arguments.first().and_then(Argument::as_expression)?;
                            on_wrapper(call, wrapper);
                            value = Value::Expression(argument);
                            forwarded = true;
                        }
                        _ => return None,
                    },
                    Expression::Identifier(id) if forwarded => {
                        let target = self
                            .symbol(id)
                            .map(Key::Local)
                            .filter(|target| *target != key && seen.insert(*target))?;
                        value = self.definitions.get(&target)?.value;
                    }
                    _ => return None,
                },
            }
        }
    }

    fn returns(&self, key: Key, mut render: impl FnMut(&Expression<'a>)) -> bool {
        let body = match self.implementation(key, |_, _| {}) {
            Some(Implementation::Function(function)) => function.body.as_deref(),
            Some(Implementation::Arrow(function)) => {
                if let Some(expression) = function.get_expression() {
                    render(expression);
                    return false;
                }
                function.body.as_function_body()
            }
            Some(Implementation::Lazy) => return true,
            None => return false,
        };
        if let Some(body) = body {
            Returns(&mut render).visit_function_body(body);
        }
        false
    }

    fn is_component(&self, key: Key) -> bool {
        let mut found = false;
        let lazy = self.returns(key, |expression| {
            visit_jsx(expression, &mut |_| found = true);
        });
        found || lazy
    }

    fn list(&self, source: &str, module: impl FnOnce() -> ModuleId) -> Vec<Component> {
        let mut pending: Vec<_> = self
            .exports
            .values()
            .copied()
            .filter(|key| self.definitions.contains_key(key) && self.is_component(*key))
            .collect();
        if pending.is_empty() {
            return Vec::new();
        }
        let module = module();
        let mut seen = HashSet::new();
        let mut rows = BTreeMap::new();
        while let Some(key) = pending.pop() {
            if !seen.insert(key) {
                continue;
            }
            let definition = &self.definitions[&key];
            if self.is_component(key) {
                rows.insert(
                    definition.binding,
                    Component {
                        id: ComponentId::new(module, definition.binding),
                        binding: definition.binding.into(),
                        span: span_at(source, definition.span),
                    },
                );
            }
            let mut references = References {
                components: self,
                pending: &mut pending,
            };
            definition.value.visit_references(&mut references);
        }
        rows.into_values().collect()
    }

    fn reference_graph(&self, program: &Program<'a>) -> ComponentGraph {
        let imports = self.imports(program);
        let mut definitions: HashMap<_, _> = self
            .definitions
            .iter()
            .map(|(&key, definition)| {
                let mut references = Symbols::new(self.scoping);
                definition.value.visit_references(&mut references);
                (
                    definition.binding.to_owned(),
                    GraphNode {
                        component: self.is_component(key),
                        references: self.edges(&imports, references),
                    },
                )
            })
            .collect();
        let mut references = Symbols::new(self.scoping);
        for statement in &program.body {
            if !statement.is_module_declaration() && !statement.is_declaration() {
                references.visit_statement(statement);
            }
        }
        definitions.insert(
            MODULE_NODE.to_owned(),
            GraphNode {
                component: false,
                references: self.edges(&imports, references),
            },
        );
        let default_binding = self
            .exports
            .get("default")
            .and_then(|key| self.definitions.get(key))
            .map(|definition| definition.binding.to_owned());
        ComponentGraph {
            definitions,
            default_binding,
        }
    }

    fn edges(
        &self,
        imports: &HashMap<SymbolId, ComponentReference>,
        references: Symbols<'a, '_>,
    ) -> Vec<ComponentReference> {
        let mut edges: Vec<_> = references
            .ids
            .into_iter()
            .filter_map(|symbol| {
                if let Some(target) = self.definitions.get(&Key::Local(symbol)) {
                    Some(ComponentReference::Local(target.binding.into()))
                } else {
                    imports
                        .get(&symbol)
                        .filter(|reference| !reference.is_namespace())
                        .cloned()
                }
            })
            .collect();
        edges.extend(
            references
                .members
                .into_iter()
                .filter_map(|(symbol, member)| match imports.get(&symbol)? {
                    ComponentReference::Imported { source, name } if name == "*" => {
                        Some(ComponentReference::Imported {
                            source: source.clone(),
                            name: member.into(),
                        })
                    }
                    _ => None,
                }),
        );
        edges.extend(
            references
                .dynamic_imports
                .into_iter()
                .map(|(source, name)| ComponentReference::Imported {
                    source: source.into(),
                    name: name.into(),
                }),
        );
        edges
    }

    fn imports(&self, program: &Program<'a>) -> HashMap<SymbolId, ComponentReference> {
        let mut imports = HashMap::new();
        for statement in &program.body {
            if let Statement::ImportDeclaration(import) = statement
                && let Some(source) = import.source.value.as_str()
            {
                for specifier in import.specifiers.iter().flatten() {
                    let (local, name, kind) = import_binding(specifier);
                    if !is_type(import.import_kind, kind)
                        && let Some(symbol) = self
                            .scoping
                            .get_binding(self.scoping.root_scope_id(), local.into())
                    {
                        imports.insert(
                            symbol,
                            ComponentReference::Imported {
                                source: source.into(),
                                name: name.into(),
                            },
                        );
                    }
                }
            }
        }
        imports
    }

    fn component_key(&self, selection: Selection<'_>) -> Result<Key> {
        let binding = match selection {
            Selection::Id(id) => {
                return self
                    .definitions
                    .iter()
                    .find_map(|(&key, definition)| {
                        id.matches_binding(definition.binding).then_some(key)
                    })
                    .with_context(|| format!("unknown component {id}"));
            }
            Selection::Binding(binding) => binding,
        };
        self.scoping
            .get_binding(self.scoping.root_scope_id(), binding.into())
            .map(Key::Local)
            .or_else(|| self.exports.get(binding).copied())
            .filter(|key| self.definitions.contains_key(key))
            .with_context(|| format!("unknown component {binding:?}"))
    }
}

impl<'a> Value<'a> {
    fn visit_references(self, visitor: &mut impl Visit<'a>) {
        match self {
            Self::Function(function) => {
                if let Some(body) = &function.body {
                    visitor.visit_function_body(body);
                }
            }
            Self::Expression(expression) => visitor.visit_expression(expression),
        }
    }
}

/// The graph node for a module's top-level statements. Its exports are added
/// while traversing, so re-exports resolve. An empty name cannot collide with a
/// binding.
pub(crate) const MODULE_NODE: &str = "";

struct ComponentGraph {
    definitions: HashMap<String, GraphNode>,
    default_binding: Option<String>,
}

/// A top-level definition. Non-component definitions pass dependency traces
/// through to the components they reference.
struct GraphNode {
    component: bool,
    references: Vec<ComponentReference>,
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ComponentReference {
    Local(String),
    Imported { source: String, name: String },
}

impl ComponentReference {
    fn is_namespace(&self) -> bool {
        matches!(self, Self::Imported { name, .. } if name == "*")
    }
}

struct ComponentDependencyContext<'a> {
    project: &'a Project,
    graphs: HashMap<String, ComponentGraph>,
    resolver: Resolver<'a>,
    exports: ExportReader<'a>,
    ignored_modules: &'a BTreeSet<String>,
}

impl ComponentDependencyContext<'_> {
    /// Lists the components reachable from a component at their shortest
    /// distance. Non-component definitions, such as component maps, route
    /// arrays, and unknown wrapper calls, pass the trace through to the
    /// components they reference without adding to the distance.
    fn rows(
        &mut self,
        path: &str,
        binding: &str,
        max_depth: Option<usize>,
    ) -> Result<Vec<((String, String), usize)>> {
        let start = (path.to_owned(), binding.to_owned());
        ensure!(
            self.graphs
                .get(path)
                .is_some_and(|graph| graph.definitions.contains_key(binding)),
            "unknown component {binding:?}"
        );
        let max_depth = max_depth.unwrap_or(usize::MAX);
        // Edges into a component cost one and edges into any other definition
        // cost zero. Every edge into a node has the same cost, so the first
        // visit of a node in this 0-1 breadth-first search is the shortest and
        // each definition expands at most once.
        let mut seen = HashSet::from([start.clone()]);
        let mut queue = VecDeque::from([(start, 0)]);
        let mut rows = Vec::new();
        while let Some((node, distance)) = queue.pop_front() {
            if distance >= max_depth {
                continue;
            }
            for target in self.neighbors(&node)? {
                if !seen.insert(target.clone()) {
                    continue;
                }
                if self.graphs[&target.0].definitions[&target.1].component {
                    rows.push((target.clone(), distance + 1));
                    queue.push_back((target, distance + 1));
                } else {
                    queue.push_front((target, distance));
                }
            }
        }
        rows.sort_unstable_by(|(a, da), (b, db)| da.cmp(db).then_with(|| a.cmp(b)));
        Ok(rows)
    }

    fn neighbors(&mut self, (path, binding): &(String, String)) -> Result<Vec<(String, String)>> {
        #[cfg(test)]
        tests::EXPANSIONS.set(tests::EXPANSIONS.get() + 1);
        let references = self
            .graphs
            .get(path)
            .context("missing component reference graph")?
            .definitions
            .get(binding)
            .context("missing component reference definition")?
            .references
            .clone();
        let mut neighbors = Vec::new();
        if binding == MODULE_NODE {
            let mut modules = vec![path.clone()];
            let mut expanded = HashSet::from([path.clone()]);
            while let Some(module) = modules.pop() {
                for export in self.exports.module_exports(&module)? {
                    match export {
                        ModuleExport::Value(name) => {
                            if let Some(target) = self.origin_node(&module, &name)? {
                                neighbors.push(target);
                            }
                        }
                        ModuleExport::Namespace(target) => {
                            if !self.ignored_modules.contains(&target)
                                && expanded.insert(target.clone())
                            {
                                modules.push(target);
                            }
                        }
                    }
                }
            }
        }
        for reference in references {
            match reference {
                ComponentReference::Local(binding) => {
                    neighbors.push((path.clone(), binding));
                }
                ComponentReference::Imported { source, name } => {
                    if let Some(target) = self.imported_node(path, &source, &name)? {
                        neighbors.push(target);
                    }
                }
            }
        }
        Ok(neighbors)
    }

    fn imported_node(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
    ) -> Result<Option<(String, String)>> {
        let Some(target) = self.resolver.resolve(path, source)? else {
            return Ok(None);
        };
        if self.ignored_modules.contains(&target)
            || target.split('/').any(|part| part == "node_modules")
            || self.project.module_file(&target).is_err()
        {
            return Ok(None);
        }
        self.origin_node(&target, name)
    }

    /// The graph node that defines export `name` of module `path`.
    fn origin_node(&mut self, path: &str, name: &str) -> Result<Option<(String, String)>> {
        let Some((target, name)) = self.exports.value_origin(path, name)? else {
            return Ok(None);
        };
        if self.ignored_modules.contains(&target)
            || target.split('/').any(|part| part == "node_modules")
        {
            return Ok(None);
        }
        if !self.graphs.contains_key(&target) {
            let graph = self
                .project
                .with_components(&target, |components, program, _| {
                    Ok(components.reference_graph(program))
                })?;
            self.graphs.insert(target.clone(), graph);
        }
        let graph = &self.graphs[&target];
        let binding = if name == "default" {
            graph.default_binding.clone().unwrap_or(name)
        } else {
            name
        };
        Ok(graph
            .definitions
            .contains_key(&binding)
            .then_some((target, binding)))
    }
}

#[derive(Default)]
pub(crate) struct ModuleJsxUsage {
    pub definitions: BTreeMap<String, Vec<JsxUse>>,
    /// JSX sites outside every component, keyed by the top-level binding that
    /// contains them, or [`MODULE_NODE`] for top-level statements.
    pub outside: BTreeMap<String, Vec<JsxUse>>,
    pub default_binding: Option<String>,
    pub styles: BTreeMap<String, Vec<StyleUse>>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct CssClass {
    pub path: String,
    pub name: String,
}

pub(crate) struct StyleUse {
    pub classes: BTreeSet<CssClass>,
    pub forwards_class_name: bool,
    /// Static declarations from a `style` object literal at this JSX site.
    pub inline: Vec<InlineStyle>,
    pub forwards_style: bool,
    pub intrinsic: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct InlineStyle {
    /// The CSS property name, such as `background-color` for `backgroundColor`.
    pub property: String,
    /// The CSS value React writes, or `None` when the value is not static.
    pub value: Option<String>,
    pub span: Span,
}

#[derive(Clone, Copy, PartialEq)]
enum ForwardedProp {
    Prop(SymbolId),
    Props(SymbolId),
}

impl<'a> Implementation<'a> {
    fn class_name_binding(&self, components: &Components<'a>) -> Option<ForwardedProp> {
        self.forwarded_prop_binding(components, "className")
    }

    fn style_binding(&self, components: &Components<'a>) -> Option<ForwardedProp> {
        self.forwarded_prop_binding(components, "style")
    }

    fn forwarded_prop_binding(
        &self,
        components: &Components<'a>,
        name: &str,
    ) -> Option<ForwardedProp> {
        let parameters = match self {
            Self::Function(function) => &function.params,
            Self::Arrow(function) => &function.params,
            Self::Lazy => return None,
        };
        let binding = forwarded_prop(parameters.items.first()?, name)?;
        let symbol = match binding {
            ForwardedProp::Prop(symbol) | ForwardedProp::Props(symbol) => symbol,
        };
        if components.scoping.symbol_is_mutated(symbol) {
            return None;
        }
        if matches!(binding, ForwardedProp::Props(_)) {
            let mut writes = PropWrites {
                components,
                symbol,
                name,
                found: false,
            };
            match self {
                Self::Function(function) => {
                    if let Some(body) = &function.body {
                        writes.visit_function_body(body);
                    }
                }
                Self::Arrow(function) => writes.visit_arrow_function_expression(function),
                Self::Lazy => return None,
            }
            if writes.found {
                return None;
            }
        }
        Some(binding)
    }
}

struct PropWrites<'a, 'b> {
    components: &'b Components<'a>,
    symbol: SymbolId,
    name: &'b str,
    found: bool,
}

impl PropWrites<'_, '_> {
    fn member_write(&mut self, member: Option<&MemberExpression<'_>>) {
        if let Some(member) = member
            && member
                .static_property_name()
                .is_none_or(|name| name == self.name)
            && let Expression::Identifier(reference) = member.object().get_inner_expression()
            && self.components.symbol(reference) == Some(self.symbol)
        {
            self.found = true;
        }
    }
}

impl<'a> Visit<'a> for PropWrites<'a, '_> {
    fn visit_simple_assignment_target(&mut self, target: &SimpleAssignmentTarget<'a>) {
        self.member_write(target.as_member_expression());
        walk::walk_simple_assignment_target(self, target);
    }

    fn visit_unary_expression(&mut self, expression: &UnaryExpression<'a>) {
        if expression.operator == UnaryOperator::Delete {
            self.member_write(
                expression
                    .argument
                    .get_inner_expression()
                    .as_member_expression(),
            );
        }
        walk::walk_unary_expression(self, expression);
    }
}

fn forwarded_prop(parameter: &FormalParameter<'_>, prop: &str) -> Option<ForwardedProp> {
    let identifier = |pattern: &BindingPattern<'_>| match pattern {
        BindingPattern::BindingIdentifier(binding) => binding.symbol_id.get(),
        BindingPattern::AssignmentPattern(assignment) => match &assignment.left {
            BindingPattern::BindingIdentifier(binding) => binding.symbol_id.get(),
            _ => None,
        },
        _ => None,
    };
    match &parameter.pattern {
        BindingPattern::ObjectPattern(pattern) => pattern.properties.iter().find_map(|property| {
            let name = property.key.static_name()?;
            if name == prop {
                identifier(&property.value).map(ForwardedProp::Prop)
            } else {
                None
            }
        }),
        pattern => identifier(pattern).map(ForwardedProp::Props),
    }
}

struct StyleUses<'a, 'b> {
    components: &'b Components<'a>,
    imports: &'b HashMap<SymbolId, ComponentReference>,
    directory: &'b str,
    source: &'a str,
    class_name: Option<ForwardedProp>,
    style: Option<ForwardedProp>,
    sites: Vec<StyleUse>,
}

impl StyleUses<'_, '_> {
    fn read_style(&self, expression: &Expression<'_>, site: &mut StyleUse) {
        match expression.get_inner_expression() {
            Expression::Identifier(reference) => {
                if let Some(symbol) = self.components.symbol(reference)
                    && self.style == Some(ForwardedProp::Prop(symbol))
                {
                    site.forwards_style = true;
                }
            }
            Expression::StaticMemberExpression(member) => {
                if member.property.name == "style"
                    && let Expression::Identifier(reference) = member.object.get_inner_expression()
                    && let Some(symbol) = self.components.symbol(reference)
                    && self.style == Some(ForwardedProp::Props(symbol))
                {
                    site.forwards_style = true;
                }
            }
            Expression::ObjectExpression(object) => {
                // Later properties win, and a spread or computed key can replace
                // any property before it.
                let mut seen = HashSet::new();
                for property in object.properties.iter().rev() {
                    let ObjectPropertyKind::ObjectProperty(property) = property else {
                        break;
                    };
                    if property.computed {
                        break;
                    }
                    let Some(name) = property.key.static_name() else {
                        break;
                    };
                    let Some(name) = name.as_str().map(str::to_owned) else {
                        break;
                    };
                    if !seen.insert(name.clone()) {
                        continue;
                    }
                    let Some(value) = inline_style_value(&name, &property.value) else {
                        continue;
                    };
                    site.inline.push(InlineStyle {
                        property: css_property_name(&name),
                        value,
                        span: span_at(self.source, property.span),
                    });
                }
                site.inline.reverse();
            }
            _ => {}
        }
    }

    fn read_expression(&self, expression: &Expression<'_>, site: &mut StyleUse) {
        let member = match expression.get_inner_expression() {
            Expression::StaticMemberExpression(member) => {
                Some((&member.object, member.property.name.as_str()))
            }
            Expression::ComputedMemberExpression(member) => {
                match member.expression.get_inner_expression() {
                    Expression::StringLiteral(name) => {
                        name.value.as_str().map(|name| (&member.object, name))
                    }
                    _ => None,
                }
            }
            Expression::Identifier(reference) => {
                if let Some(symbol) = self.components.symbol(reference)
                    && self.class_name == Some(ForwardedProp::Prop(symbol))
                {
                    site.forwards_class_name = true;
                }
                None
            }
            Expression::TemplateLiteral(template) => {
                for (index, expression) in template.expressions.iter().enumerate() {
                    let before = template.quasis[index].value.cooked;
                    let after = template.quasis[index + 1].value.cooked;
                    let left = before.and_then(|text| text.as_str()).is_some_and(|text| {
                        (text.is_empty() && index == 0) || text.ends_with(css_whitespace)
                    });
                    let right = after.and_then(|text| text.as_str()).is_some_and(|text| {
                        (text.is_empty() && index + 1 == template.expressions.len())
                            || text.starts_with(css_whitespace)
                    });
                    if left && right {
                        self.read_expression(expression, site);
                    }
                }
                None
            }
            Expression::LogicalExpression(expression)
                if matches!(
                    expression.operator,
                    LogicalOperator::Coalesce | LogicalOperator::Or
                ) =>
            {
                // Only the left expression can be attributed without modeling alternatives.
                self.read_expression(&expression.left, site);
                None
            }
            Expression::SequenceExpression(sequence) => {
                if let Some(last) = sequence.expressions.last() {
                    self.read_expression(last, site);
                }
                None
            }
            Expression::CallExpression(call) if !call.optional => {
                if let Expression::Identifier(reference) = call.callee.get_inner_expression()
                    && let Some(symbol) = self.components.symbol(reference)
                    && let Some(ComponentReference::Imported { source, name }) =
                        self.imports.get(&symbol)
                    && (source == "clsx" && matches!(name.as_str(), "default" | "clsx")
                        || source == "classnames" && name == "default")
                {
                    for argument in &call.arguments {
                        if let Some(expression) = argument.as_expression() {
                            self.read_expression(expression, site);
                        }
                    }
                }
                None
            }
            _ => None,
        };
        let Some((object, name)) = member else { return };
        let Expression::Identifier(reference) = object.get_inner_expression() else {
            return;
        };
        let Some(symbol) = self.components.symbol(reference) else {
            return;
        };
        if name == "className" && self.class_name == Some(ForwardedProp::Props(symbol)) {
            site.forwards_class_name = true;
        }
        if let Some(ComponentReference::Imported {
            source,
            name: imported,
        }) = self.imports.get(&symbol)
            && imported == "default"
            && (source.starts_with("./") || source.starts_with("../"))
            && source.ends_with(".module.css")
            && let Some(path) = normalize(self.directory, source)
        {
            site.classes.insert(CssClass {
                path,
                name: name.into(),
            });
        }
    }
}

impl<'a> Visit<'a> for StyleUses<'a, '_> {
    fn visit_sequence_expression(&mut self, sequence: &SequenceExpression<'a>) {
        if let Some(last) = sequence.expressions.last() {
            self.visit_expression(last);
        }
    }

    fn visit_jsx_opening_element(&mut self, opening: &JSXOpeningElement<'a>) {
        let intrinsic = matches!(opening.name, JSXElementName::Identifier(_));
        for item in &opening.attributes {
            if intrinsic
                && let JSXAttributeItem::Attribute(attribute) = item
                && let JSXAttributeName::Identifier(name) = &attribute.name
                && name
                    .name
                    .as_str()
                    .strip_prefix("on")
                    .and_then(|name| name.bytes().next())
                    .is_some_and(|first| first.is_ascii_uppercase())
            {
                continue;
            }
            self.visit_jsx_attribute_item(item);
        }
    }

    fn visit_jsx_element(&mut self, node: &JSXElement<'a>) {
        let opening = &node.opening_element;
        let mut site = StyleUse {
            classes: BTreeSet::new(),
            forwards_class_name: false,
            inline: Vec::new(),
            forwards_style: false,
            intrinsic: matches!(opening.name, JSXElementName::Identifier(_)),
            span: span_at(self.source, opening.span),
        };
        if let Some(expression) = last_attribute_expression(opening, "className") {
            self.read_expression(expression, &mut site);
        }
        if let Some(expression) = last_attribute_expression(opening, "style") {
            self.read_style(expression, &mut site);
        }
        if !site.classes.is_empty()
            || !site.inline.is_empty()
            || site.intrinsic && (site.forwards_class_name || site.forwards_style)
        {
            self.sites.push(site);
        }
        walk::walk_jsx_element(self, node);
    }
}

/// The expression of the attribute that sets `name` on the element, unless a
/// later spread can replace it.
fn last_attribute_expression<'b, 'a>(
    opening: &'b JSXOpeningElement<'a>,
    name: &str,
) -> Option<&'b Expression<'a>> {
    for item in opening.attributes.iter().rev() {
        let attribute = match item {
            JSXAttributeItem::Attribute(attribute) => attribute,
            JSXAttributeItem::SpreadAttribute(spread) => {
                if let Expression::ObjectExpression(object) = spread.argument.get_inner_expression()
                    && object.properties.iter().all(|property| {
                        matches!(property, ObjectPropertyKind::ObjectProperty(property)
                            if !property.computed && property.key.static_name().is_some_and(|key| key != name))
                    })
                {
                    continue;
                }
                return None;
            }
        };
        if !matches!(&attribute.name, JSXAttributeName::Identifier(identifier) if identifier.name == name)
        {
            continue;
        }
        return match &attribute.value {
            Some(JSXAttributeValue::ExpressionContainer(container)) => {
                container.expression.as_expression()
            }
            _ => None,
        };
    }
    None
}

/// React's CSS name for a `style` key: `backgroundColor` is `background-color`
/// and `msTransform` is `-ms-transform`. Custom properties keep their name.
fn css_property_name(key: &str) -> String {
    if key.starts_with("--") {
        return key.into();
    }
    let mut name = String::with_capacity(key.len() + 4);
    for character in key.chars() {
        if character.is_ascii_uppercase() {
            name.push('-');
            name.push(character.to_ascii_lowercase());
        } else {
            name.push(character);
        }
    }
    if name.starts_with("ms-") {
        name.insert(0, '-');
    }
    name
}

/// `None` when React does not set the property, such as for `null` or `false`.
/// `Some(None)` when the property is set to a value Query cannot read.
fn inline_style_value(key: &str, value: &Expression<'_>) -> Option<Option<String>> {
    let number = |value: f64| {
        if value == 0.0 || key.starts_with("--") || unitless_style(key) {
            format!("{value}")
        } else {
            format!("{value}px")
        }
    };
    Some(match value.get_inner_expression() {
        Expression::NullLiteral(_) | Expression::BooleanLiteral(_) => return None,
        Expression::Identifier(reference) if reference.name == "undefined" => return None,
        Expression::StringLiteral(text) => {
            let text = text.value.as_str()?.trim();
            if text.is_empty() {
                return None;
            }
            Some(text.into())
        }
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .and_then(|text| text.as_str())
            .map(|text| text.trim().to_string()),
        Expression::NumericLiteral(literal) => Some(number(literal.value)),
        Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::UnaryNegation => {
            match unary.argument.get_inner_expression() {
                Expression::NumericLiteral(literal) => Some(number(-literal.value)),
                _ => None,
            }
        }
        _ => None,
    })
}

/// Style keys that React does not suffix with `px` when given a number.
fn unitless_style(key: &str) -> bool {
    let key = ["Webkit", "ms", "Moz", "O"]
        .iter()
        .find_map(|prefix| {
            key.strip_prefix(prefix)
                .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
        })
        .map_or_else(
            || key.to_string(),
            |rest| {
                let mut chars = rest.chars();
                chars
                    .next()
                    .map(|first| first.to_ascii_lowercase().to_string() + chars.as_str())
                    .unwrap_or_default()
            },
        );
    matches!(
        key.as_str(),
        "animationIterationCount"
            | "aspectRatio"
            | "borderImageOutset"
            | "borderImageSlice"
            | "borderImageWidth"
            | "boxFlex"
            | "boxFlexGroup"
            | "boxOrdinalGroup"
            | "columnCount"
            | "columns"
            | "flex"
            | "flexGrow"
            | "flexPositive"
            | "flexShrink"
            | "flexNegative"
            | "flexOrder"
            | "gridArea"
            | "gridRow"
            | "gridRowEnd"
            | "gridRowSpan"
            | "gridRowStart"
            | "gridColumn"
            | "gridColumnEnd"
            | "gridColumnSpan"
            | "gridColumnStart"
            | "fontWeight"
            | "lineClamp"
            | "lineHeight"
            | "opacity"
            | "order"
            | "orphans"
            | "scale"
            | "tabSize"
            | "widows"
            | "zIndex"
            | "zoom"
            | "fillOpacity"
            | "floodOpacity"
            | "stopOpacity"
            | "strokeDasharray"
            | "strokeDashoffset"
            | "strokeMiterlimit"
            | "strokeOpacity"
            | "strokeWidth"
    )
}

fn css_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

#[derive(Default)]
struct PropBindings {
    named: HashMap<SymbolId, String>,
    object: Option<(SymbolId, BTreeSet<String>)>,
}

impl<'a> Implementation<'a> {
    fn prop_bindings(&self, components: &Components<'a>) -> PropBindings {
        let parameters = match self {
            Self::Function(function) => &function.params,
            Self::Arrow(function) => &function.params,
            Self::Lazy => return PropBindings::default(),
        };
        let Some(parameter) = parameters.items.first() else {
            return PropBindings::default();
        };
        let mut inputs = PropBindings::default();
        let mut excluded = BTreeSet::new();
        let object = match &parameter.pattern {
            BindingPattern::BindingIdentifier(binding) => binding.symbol_id.get(),
            BindingPattern::ObjectPattern(pattern) => {
                let mut static_keys = true;
                for property in &pattern.properties {
                    if let Some(name) = property.key.static_name()
                        && let Some(name) = name.as_str()
                    {
                        excluded.insert(name.into());
                        if let BindingPattern::BindingIdentifier(binding) = &property.value
                            && let Some(symbol) = binding.symbol_id.get()
                            && !components.scoping.symbol_is_mutated(symbol)
                        {
                            inputs.named.insert(symbol, name.into());
                        }
                    } else {
                        static_keys = false;
                    }
                }
                pattern.rest.as_ref().and_then(|rest| match &rest.argument {
                    BindingPattern::BindingIdentifier(binding) if static_keys => {
                        binding.symbol_id.get()
                    }
                    _ => None,
                })
            }
            _ => None,
        };
        if let Some(symbol) = object
            && !components.scoping.symbol_is_mutated(symbol)
        {
            let mut uses = PropObjectUses {
                components,
                symbol,
                opaque: false,
            };
            match self {
                Self::Function(function) => {
                    if let Some(body) = &function.body {
                        uses.visit_function_body(body);
                    }
                }
                Self::Arrow(function) => uses.visit_arrow_function_expression(function),
                Self::Lazy => {}
            }
            if !uses.opaque {
                inputs.object = Some((symbol, excluded));
            }
        }
        inputs
    }
}

struct PropObjectUses<'a, 'b> {
    components: &'b Components<'a>,
    symbol: SymbolId,
    opaque: bool,
}

impl PropObjectUses<'_, '_> {
    fn is_input(&self, expression: &Expression<'_>) -> bool {
        matches!(expression.get_inner_expression(), Expression::Identifier(reference)
            if self.components.symbol(reference) == Some(self.symbol))
    }

    fn is_input_method(&self, expression: &Expression<'_>) -> bool {
        let expression = expression.get_inner_expression();
        let member = match expression {
            Expression::ChainExpression(chain) => chain.expression.as_member_expression(),
            _ => expression.as_member_expression(),
        };
        member.is_some_and(|member| self.is_input(member.object()))
    }
}

impl<'a> Visit<'a> for PropObjectUses<'a, '_> {
    fn visit_identifier_reference(&mut self, reference: &IdentifierReference<'a>) {
        if self.components.symbol(reference) == Some(self.symbol) {
            self.opaque = true;
        }
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if !self.is_input(&member.object) {
            walk::walk_static_member_expression(self, member);
        }
    }

    fn visit_computed_member_expression(&mut self, member: &ComputedMemberExpression<'a>) {
        if self.is_input(&member.object) {
            self.visit_expression(&member.expression);
        } else {
            walk::walk_computed_member_expression(self, member);
        }
    }

    fn visit_jsx_spread_attribute(&mut self, attribute: &JSXSpreadAttribute<'a>) {
        if !self.is_input(&attribute.argument) {
            walk::walk_jsx_spread_attribute(self, attribute);
        }
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if self.is_input_method(&call.callee) {
            self.opaque = true;
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_tagged_template_expression(&mut self, template: &TaggedTemplateExpression<'a>) {
        if self.is_input_method(&template.tag) {
            self.opaque = true;
        }
        walk::walk_tagged_template_expression(self, template);
    }

    fn visit_simple_assignment_target(&mut self, target: &SimpleAssignmentTarget<'a>) {
        if target
            .as_member_expression()
            .is_some_and(|member| self.is_input(member.object()))
        {
            self.opaque = true;
        }
        walk::walk_simple_assignment_target(self, target);
    }

    fn visit_unary_expression(&mut self, expression: &UnaryExpression<'a>) {
        if expression.operator == UnaryOperator::Delete
            && expression
                .argument
                .get_inner_expression()
                .as_member_expression()
                .is_some_and(|member| self.is_input(member.object()))
        {
            self.opaque = true;
        }
        walk::walk_unary_expression(self, expression);
    }
}

/// A JSX render of a component. A project can have many sites and few
/// distinct names, so names are shared across a module's sites and the
/// rest of the tag is derived from `tag_name`.
#[derive(Clone)]
pub(crate) struct JsxUse {
    pub target: Arc<ComponentReference>,
    /// The tag as written, such as `ActionList.Item`.
    pub tag_name: Arc<str>,
    pub props: Arc<[Arc<str>]>,
    pub attributes: Arc<[PropAttribute]>,
    /// Attributes in source order, collected only when requested.
    pub jsx_attributes: Arc<[SiteAttribute]>,
    /// Start and end line and column of the opening element.
    position: [u32; 4],
    /// Length of the tag that names the target, such as `ActionList` in
    /// `ActionList.Item` or `UI.Button` in `UI.Button.Icon`.
    target_len: u32,
    pub spread: bool,
    /// Whether the site is outside every detected component.
    pub outside: bool,
}

impl JsxUse {
    /// The local name of the tag's root, such as `UI` in `<UI.Button>`.
    pub fn local_binding(&self) -> &str {
        self.tag_name
            .split_once('.')
            .map_or(&*self.tag_name, |(root, _)| root)
    }

    /// The target's name in the tag: the export for a namespace member such
    /// as `Button` in `<UI.Button>`, otherwise the local name.
    pub fn label(&self) -> &str {
        let target = &self.tag_name[..self.target_len as usize];
        target.split_once('.').map_or(target, |(_, export)| export)
    }

    /// Members read from the target in the tag, such as `Item` in
    /// `<ActionList.Item>`.
    pub fn member(&self) -> Option<&str> {
        self.tag_name.get(self.target_len as usize + 1..)
    }

    pub fn span(&self) -> Span {
        let [start_line, start_column, end_line, end_column] =
            self.position.map(|value| value as usize);
        Span {
            start: crate::Position {
                line: start_line,
                column: start_column,
            },
            end: crate::Position {
                line: end_line,
                column: end_column,
            },
        }
    }
}

/// State shared by the JSX visitors of one module.
#[derive(Default)]
struct SiteCache {
    /// Opening element offsets already recorded, so the outside pass skips
    /// them before building a site.
    seen: HashSet<u32>,
    names: HashSet<Arc<str>>,
    targets: HashSet<Arc<ComponentReference>>,
    props: HashSet<Arc<[Arc<str>]>>,
    attributes: HashSet<Arc<[PropAttribute]>>,
    no_site_attributes: Option<Arc<[SiteAttribute]>>,
}

impl SiteCache {
    fn name(&mut self, name: &str) -> Arc<str> {
        if let Some(name) = self.names.get(name) {
            return name.clone();
        }
        let name: Arc<str> = name.into();
        self.names.insert(name.clone());
        name
    }

    fn target(&mut self, target: ComponentReference) -> Arc<ComponentReference> {
        if let Some(target) = self.targets.get(&target) {
            return target.clone();
        }
        let target = Arc::new(target);
        self.targets.insert(target.clone());
        target
    }

    fn props(&mut self, props: Vec<Arc<str>>) -> Arc<[Arc<str>]> {
        if let Some(props) = self.props.get(props.as_slice()) {
            return props.clone();
        }
        let props: Arc<[Arc<str>]> = props.into();
        self.props.insert(props.clone());
        props
    }

    fn attributes(&mut self, attributes: Vec<PropAttribute>) -> Arc<[PropAttribute]> {
        if let Some(attributes) = self.attributes.get(attributes.as_slice()) {
            return attributes.clone();
        }
        let attributes: Arc<[PropAttribute]> = attributes.into();
        self.attributes.insert(attributes.clone());
        attributes
    }

    fn site_attributes(&mut self, attributes: Vec<SiteAttribute>) -> Arc<[SiteAttribute]> {
        if attributes.is_empty() {
            return self
                .no_site_attributes
                .get_or_insert_with(|| Arc::from([]))
                .clone();
        }
        attributes.into()
    }
}

struct JsxUses<'a, 'b> {
    components: &'b Components<'a>,
    imports: &'b HashMap<SymbolId, ComponentReference>,
    source: &'a str,
    positions: &'b SourceIndex,
    cache: &'b mut SiteCache,
    /// Skips elements in `seen` instead of recording them again.
    outside: bool,
    /// Collects attributes in source order.
    include_attributes: bool,
    sites: Vec<JsxUse>,
    inputs: Option<PropBindings>,
}

impl<'a> JsxUses<'a, '_> {
    fn input_object(&self, inputs: &PropBindings, expression: &Expression<'a>) -> bool {
        matches!(expression.get_inner_expression(), Expression::Identifier(reference)
        if inputs.object.as_ref().is_some_and(|(symbol, _)| {
            self.components.symbol(reference) == Some(*symbol)
        }))
    }

    fn prop_value(&self, inputs: &PropBindings, expression: &Expression<'a>) -> PropValue {
        let expression = expression.get_inner_expression();
        match expression {
            Expression::StringLiteral(literal) => {
                return literal
                    .value
                    .as_str()
                    .map_or(PropValue::Unknown, |text| PropValue::String(text.into()));
            }
            Expression::BooleanLiteral(_)
            | Expression::NumericLiteral(_)
            | Expression::BigIntLiteral(_)
            | Expression::NullLiteral(_)
            | Expression::JSXElement(_)
            | Expression::JSXFragment(_) => return PropValue::NonString,
            Expression::Identifier(reference) => {
                return self
                    .components
                    .symbol(reference)
                    .and_then(|symbol| inputs.named.get(&symbol))
                    .map_or(PropValue::Unknown, |name| PropValue::Forward(name.clone()));
            }
            _ => {}
        }
        if let Some(member) = expression.as_member_expression()
            && self.input_object(inputs, member.object())
            && let Some(name) = member.static_property_name()
            && let Some(name) = name.as_str()
            && let Some((_, excluded)) = &inputs.object
        {
            if excluded.contains(name) {
                return PropValue::NonString;
            }
            return PropValue::Forward(name.into());
        }
        PropValue::Unknown
    }

    fn children_value(
        &self,
        inputs: &PropBindings,
        children: &[JSXChild<'a>],
    ) -> Option<PropValue> {
        let mut values = children.iter().filter_map(|child| match child {
            JSXChild::Text(text) => jsx_text_value(text.value.as_str()).map(PropValue::String),
            JSXChild::ExpressionContainer(container) => container
                .expression
                .as_expression()
                .map(|expression| self.prop_value(inputs, expression)),
            JSXChild::Element(_) | JSXChild::Fragment(_) => Some(PropValue::NonString),
            JSXChild::Spread(_) => Some(PropValue::Unknown),
        });
        let first = values.next()?;
        if values.next().is_some() {
            return Some(PropValue::NonString);
        }
        Some(first)
    }

    fn target(&self, name: &JSXElementName<'a>) -> Option<JsxTarget> {
        match name {
            JSXElementName::IdentifierReference(reference) => {
                let symbol = self.components.symbol(reference)?;
                let target = if let Some(definition) =
                    self.components.definitions.get(&Key::Local(symbol))
                {
                    ComponentReference::Local(definition.binding.into())
                } else {
                    self.imports.get(&symbol)?.clone()
                };
                Some(JsxTarget {
                    target,
                    tag_name: reference.name.to_string(),
                    members_len: 0,
                })
            }
            JSXElementName::MemberExpression(member) => {
                let mut properties = vec![member.property.name.as_str()];
                let mut object = &member.object;
                while let JSXMemberExpressionObject::MemberExpression(member) = object {
                    properties.push(member.property.name.as_str());
                    object = &member.object;
                }
                let JSXMemberExpressionObject::IdentifierReference(reference) = object else {
                    return None;
                };
                properties.reverse();
                let symbol = self.components.symbol(reference)?;
                let ComponentReference::Imported { source, name } = self.imports.get(&symbol)?
                else {
                    return None;
                };
                // A namespace import reads the export first, as in `<UI.Button.Icon>`.
                let (name, members) = if name == "*" {
                    let (export, members) = properties.split_first()?;
                    ((*export).to_owned(), members)
                } else {
                    (name.clone(), properties.as_slice())
                };
                let mut tag_name = reference.name.to_string();
                for property in &properties {
                    tag_name.push('.');
                    tag_name.push_str(property);
                }
                Some(JsxTarget {
                    target: ComponentReference::Imported {
                        source: source.clone(),
                        name,
                    },
                    tag_name,
                    members_len: members.iter().map(|member| member.len() + 1).sum(),
                })
            }
            _ => None,
        }
    }
}

struct JsxTarget {
    target: ComponentReference,
    tag_name: String,
    /// Length of the members after the target, including their dots.
    members_len: usize,
}

impl<'a> Visit<'a> for JsxUses<'a, '_> {
    fn visit_jsx_element(&mut self, node: &JSXElement<'a>) {
        let offset = node.opening_element.span.start;
        if self.outside && self.cache.seen.contains(&offset) {
            walk::walk_jsx_element(self, node);
            return;
        }
        if let Some(JsxTarget {
            target,
            tag_name,
            members_len,
        }) = self.target(&node.opening_element.name)
        {
            let mut props = Vec::new();
            let mut spread = false;
            let mut attributes = Vec::new();
            let positions = self.positions;
            let jsx_attributes = if self.include_attributes {
                node.opening_element
                    .attributes
                    .iter()
                    .map(|attribute| {
                        let span = attribute.span();
                        SiteAttribute {
                            attribute: render_attribute(attribute, self.source),
                            span: positions.span(span.start as usize, span.end as usize),
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };
            for attribute in &node.opening_element.attributes {
                match attribute {
                    JSXAttributeItem::Attribute(attribute) => {
                        if let JSXAttributeName::Identifier(name) = &attribute.name {
                            props.push(self.cache.name(&name.name));
                            if let Some(inputs) = &self.inputs {
                                let value = match &attribute.value {
                                    Some(JSXAttributeValue::StringLiteral(literal)) => {
                                        literal.value.as_str().map_or(PropValue::Unknown, |text| {
                                            PropValue::String(text.into())
                                        })
                                    }
                                    Some(JSXAttributeValue::ExpressionContainer(container)) => {
                                        container
                                            .expression
                                            .as_expression()
                                            .map_or(PropValue::Unknown, |expression| {
                                                self.prop_value(inputs, expression)
                                            })
                                    }
                                    _ => PropValue::NonString,
                                };
                                attributes.push(PropAttribute::Named(name.name.to_string(), value));
                            }
                        }
                    }
                    JSXAttributeItem::SpreadAttribute(attribute) => {
                        spread = true;
                        if let Some(inputs) = &self.inputs {
                            let transfer = match &inputs.object {
                                Some((_, excluded))
                                    if self.input_object(inputs, &attribute.argument) =>
                                {
                                    PropAttribute::Spread(excluded.clone())
                                }
                                _ => PropAttribute::UnknownSpread,
                            };
                            attributes.push(transfer);
                        }
                    }
                }
            }
            if node.children.iter().any(|child| match child {
                JSXChild::Text(text) => !text.value.as_str().trim().is_empty(),
                JSXChild::ExpressionContainer(container) => {
                    container.expression.as_expression().is_some()
                }
                _ => true,
            }) {
                props.push(self.cache.name("children"));
            }
            if let Some(inputs) = &self.inputs
                && let Some(value) = self.children_value(inputs, &node.children)
            {
                attributes.push(PropAttribute::Named("children".into(), value));
            }
            let span = self.positions.span(
                node.opening_element.span.start as usize,
                node.opening_element.span.end as usize,
            );
            let position = [
                span.start.line,
                span.start.column,
                span.end.line,
                span.end.column,
            ]
            .map(|value| u32::try_from(value).unwrap_or(u32::MAX));
            self.sites.push(JsxUse {
                target: self.cache.target(target),
                target_len: u32::try_from(tag_name.len() - members_len).unwrap_or(u32::MAX),
                tag_name: self.cache.name(&tag_name),
                props: self.cache.props(props),
                spread,
                attributes: self.cache.attributes(attributes),
                jsx_attributes: self.cache.site_attributes(jsx_attributes),
                position,
                outside: self.outside,
            });
            self.cache.seen.insert(offset);
        }
        walk::walk_jsx_element(self, node);
    }
}

fn jsx_text_value(text: &str) -> Option<String> {
    let mut value = String::new();
    let mut lines = text.split(['\n', '\r']).enumerate().peekable();
    while let Some((index, mut line)) = lines.next() {
        // JSX removes indentation around line breaks, not spaces on the same line.
        if index > 0 {
            line = line.trim_start_matches([' ', '\t']);
        }
        if lines.peek().is_some() {
            line = line.trim_end_matches([' ', '\t']);
        }
        if !line.is_empty() {
            if !value.is_empty() {
                value.push(' ');
            }
            value.extend(line.chars().map(|character| match character {
                '\t' => ' ',
                character => character,
            }));
        }
    }
    (!value.is_empty()).then_some(value)
}

struct Symbols<'a, 'b> {
    scoping: &'b Scoping,
    ids: HashSet<SymbolId>,
    /// Static members read from a symbol, such as `Button` in `<UI.Button />`.
    members: HashSet<(SymbolId, &'a str)>,
    /// Literal `import()` targets and the export each one selects.
    dynamic_imports: HashSet<(&'a str, &'a str)>,
    /// Exports selected from `import()` calls, keyed by the call's span.
    selected_exports: HashMap<u32, &'a str>,
}

impl<'a, 'b> Symbols<'a, 'b> {
    fn new(scoping: &'b Scoping) -> Self {
        Self {
            scoping,
            ids: HashSet::new(),
            members: HashSet::new(),
            dynamic_imports: HashSet::new(),
            selected_exports: HashMap::new(),
        }
    }

    fn symbol(&self, reference: &IdentifierReference<'_>) -> Option<SymbolId> {
        self.scoping
            .get_reference(reference.reference_id.get()?)
            .symbol_id()
    }

    fn member(&mut self, object: &IdentifierReference<'a>, property: &'a str) {
        if let Some(symbol) = self.symbol(object) {
            self.members.insert((symbol, property));
        }
    }
}

impl<'a> Visit<'a> for Symbols<'a, '_> {
    fn visit_identifier_reference(&mut self, reference: &IdentifierReference<'a>) {
        if let Some(symbol) = self.symbol(reference) {
            self.ids.insert(symbol);
        }
    }

    fn visit_jsx_member_expression(&mut self, member: &JSXMemberExpression<'a>) {
        if let JSXMemberExpressionObject::IdentifierReference(object) = &member.object {
            self.member(object, member.property.name.as_str());
        }
        walk::walk_jsx_member_expression(self, member);
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if let Expression::Identifier(object) = &member.object {
            self.member(object, member.property.name.as_str());
        }
        walk::walk_static_member_expression(self, member);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        // `import('./x').then((m) => m.X)` or `.then((m) => ({ default: m.X }))`
        if let Expression::StaticMemberExpression(member) = call.callee.get_inner_expression()
            && member.property.name == "then"
            && let Expression::ImportExpression(import) = member.object.get_inner_expression()
            && let Some(name) = call
                .arguments
                .first()
                .and_then(Argument::as_expression)
                .and_then(selected_export)
        {
            self.selected_exports.insert(import.span.start, name);
        }
        // `lazyRouteComponent(() => import('./x'), 'X')`
        if let [importer, Argument::StringLiteral(name), ..] = call.arguments.as_slice()
            && let Some(name) = name.value.as_str()
            && let Some(import) = importer.as_expression().and_then(importer_target)
        {
            self.selected_exports.insert(import.span.start, name);
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_import_expression(&mut self, import: &ImportExpression<'a>) {
        if let Expression::StringLiteral(source) = import.source.get_inner_expression()
            && let Some(source) = source.value.as_str()
        {
            let name = self
                .selected_exports
                .get(&import.span.start)
                .copied()
                .unwrap_or("default");
            self.dynamic_imports.insert((source, name));
        }
        walk::walk_import_expression(self, import);
    }
}

/// Returns the `import()` that a loader such as `() => import('./x')` returns.
fn importer_target<'a, 'b>(expression: &'b Expression<'a>) -> Option<&'b ImportExpression<'a>> {
    let Expression::ArrowFunctionExpression(function) = expression.get_inner_expression() else {
        return None;
    };
    match function.get_expression()?.get_inner_expression() {
        Expression::ImportExpression(import) => Some(import),
        _ => None,
    }
}

/// Returns `X` from a module callback such as `(m) => m.X` or
/// `(m) => ({ default: m.X })`.
fn selected_export<'a>(callback: &Expression<'a>) -> Option<&'a str> {
    let Expression::ArrowFunctionExpression(function) = callback.get_inner_expression() else {
        return None;
    };
    let [parameter] = function.params.items.as_slice() else {
        return None;
    };
    let BindingPattern::BindingIdentifier(module) = &parameter.pattern else {
        return None;
    };
    let mut value = function.get_expression()?.get_inner_expression();
    if let Expression::ObjectExpression(object) = value {
        value = object
            .properties
            .iter()
            .find_map(|property| match property {
                ObjectPropertyKind::ObjectProperty(property)
                    if property.key.is_specific_static_name("default") =>
                {
                    Some(property.value.get_inner_expression())
                }
                _ => None,
            })?;
    }
    match value {
        Expression::StaticMemberExpression(member)
            if matches!(
                member.object.get_inner_expression(),
                Expression::Identifier(object) if object.name == module.name
            ) =>
        {
            Some(member.property.name.as_str())
        }
        _ => None,
    }
}

impl Components<'_> {
    fn render(&self, key: Key, source: &str) -> Result<Vec<RenderNode>> {
        let binding = self.definitions[&key].binding;
        let mut nodes = Vec::new();
        let lazy = self.returns(key, |expression| {
            append_trees(expression, source, &mut nodes);
        });
        ensure!(
            lazy || !nodes.is_empty(),
            "{binding:?} is not a JSX component"
        );
        Ok(nodes)
    }
}

struct References<'a, 'b> {
    components: &'b Components<'a>,
    pending: &'b mut Vec<Key>,
}

impl<'a> Visit<'a> for References<'a, '_> {
    fn visit_identifier_reference(&mut self, reference: &IdentifierReference<'a>) {
        if let Some(key) = self.components.symbol(reference).map(Key::Local)
            && self.components.definitions.contains_key(&key)
        {
            self.pending.push(key);
        }
    }
}

struct Returns<F>(F);

impl<'a, F: FnMut(&Expression<'a>)> Visit<'a> for Returns<F> {
    fn visit_return_statement(&mut self, statement: &ReturnStatement<'a>) {
        if let Some(argument) = &statement.argument {
            (self.0)(argument);
        }
    }

    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, _: &Class<'a>) {}
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        pub(super) static EXPANSIONS: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn component_dependencies_expand_shared_helpers_once() -> Result<()> {
        let project = Project::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/component-dependencies-shared-helpers"),
        )?;
        let module = project.module_id_for_path("input.tsx")?;
        EXPANSIONS.set(0);
        let rows =
            project.list_component_dependencies(&module, "T1", None, Pagination::default())?;

        assert_eq!(rows.rows.len(), 4);
        // T1, T2, T3, T4, T5, t1, t2, and t3 each expand at most once.
        assert!(EXPANSIONS.get() <= 8, "expanded {} times", EXPANSIONS.get());
        Ok(())
    }
}
