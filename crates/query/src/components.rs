use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::Visit;
use oxc_semantic::{ScopeFlags, Scoping, SemanticBuilder, SymbolId};
use oxc_span::GetSpan;
use rayon::prelude::*;
use serde::Serialize;

use crate::{
    ComponentId, ListPage, ModuleId, Pagination, Project, Span,
    props::{Prop, collect_props},
    render::{RenderNode, append_trees, visit_jsx},
    syntax::{InvalidModule, import_binding, is_type, parse, span_at},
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
        let paths: Vec<_> = self.module_files(".")?.into_iter().collect();
        let modules: Vec<_> = paths
            .into_par_iter()
            .map(|path| {
                self.components_at_path(&path, || self.module_id(&path))
                    .map(|components| (path, components))
            })
            .collect();
        let mut diagnostics = Vec::new();
        let mut rows = Vec::new();
        for module in modules {
            let (path, components) = match module {
                Err(error) if error.is::<InvalidModule>() => {
                    diagnostics.push(error.to_string());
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
        Ok(ProjectComponents {
            page: pagination.collect(rows.into_iter()),
            diagnostics,
        })
    }

    /// Lists the possible JSX trees returned by a component in the module.
    pub fn render(&self, module: &ModuleId, binding: &str) -> Result<Vec<RenderNode>> {
        self.render_selected(module, Selection::Binding(binding))
    }

    /// Lists the possible JSX trees returned by an opaque component ID.
    pub fn render_by_id(&self, id: &ComponentId) -> Result<Vec<RenderNode>> {
        self.render_selected(&id.module(), Selection::Id(*id))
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
    pub fn props(&self, module: &ModuleId, binding: &str) -> Result<Vec<Prop>> {
        self.props_selected(module, Selection::Binding(binding))
    }

    /// Gets the declared props and defaults for an opaque component ID.
    pub fn props_by_id(&self, id: &ComponentId) -> Result<Vec<Prop>> {
        self.props_selected(&id.module(), Selection::Id(*id))
    }

    fn props_selected(&self, module: &ModuleId, selection: Selection<'_>) -> Result<Vec<Prop>> {
        let path = self.module_path(module)?;
        self.with_components(&path, |components, program, source| {
            let key = components.component_key(selection)?;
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
            collect_props(self, &path, program, source, parameter, wrapper_type)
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

    fn with_components<T>(
        &self,
        path: &str,
        query: impl for<'a> FnOnce(&Components<'a>, &'a Program<'a>, &'a str) -> Result<T>,
    ) -> Result<T> {
        let source = self.read_module(path)?;
        let allocator = Allocator::default();
        let program = allocator.alloc(parse(&allocator, &source, path)?);
        let semantic = SemanticBuilder::new().build(program).semantic;
        query(
            &Components::new(program, semantic.scoping()),
            program,
            &source,
        )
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
            match definition.value {
                Value::Function(function) => {
                    if let Some(body) = &function.body {
                        references.visit_function_body(body);
                    }
                }
                Value::Expression(expression) => references.visit_expression(expression),
            }
        }
        rows.into_values().collect()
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
