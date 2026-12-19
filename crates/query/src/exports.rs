use std::{
    cell::{Cell, LazyCell},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
};

use anyhow::{Context, Result};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Declaration, ExportDefaultDeclarationKind, Expression, ImportDeclarationSpecifier,
    ImportOrExportKind, Statement, TSNamespaceDeclarationBody,
};
use oxc_span::GetSpan;
use serde::Serialize;

use crate::{
    ListPage, ModuleId, Pagination, Project, Span,
    packages::parent,
    project::ModuleReader,
    resolution::Resolver,
    syntax::{InvalidModule, SourceIndex, import_binding, is_type, parse},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub binding: String,
    pub export_kind: ExportKind,
    pub span: Span,
    #[serde(skip)]
    pub path: String,
}

/// An export of a package entrypoint, which is listed even when its origin
/// can't be resolved so pages stay full.
#[derive(Debug, Serialize)]
#[serde(tag = "resolution", rename_all = "lowercase")]
pub enum PackageEntrypointExport {
    Resolved(Export),
    Unresolved(UnresolvedExport),
}

/// An export whose origin can't be resolved, such as a re-export of a name
/// the target module does not declare.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedExport {
    pub binding: String,
    /// Why the export can't be resolved.
    pub reason: String,
    /// Where the entrypoint declares the export.
    pub span: Span,
    #[serde(skip)]
    pub path: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportKind {
    Type,
    Value,
}

impl Project {
    /// Lists the module's named and default exports, sorted by binding.
    pub fn list_exports(
        &self,
        module: &ModuleId,
        pagination: Pagination,
    ) -> Result<ListPage<Export>> {
        list(self, &self.module_path(module)?, pagination)
    }
}

enum Binding {
    Declared(ExportKind),
    Local(String),
    Remote { source: String, name: String },
    TypeOnly(Box<Binding>),
    Namespace { source: String, kind: ExportKind },
}

#[derive(Clone, PartialEq, Eq)]
enum ExportOrigin {
    Binding(String, String),
    Namespace(String),
    Unresolved(String, String, String),
}

impl ExportOrigin {
    fn unresolved(path: &str, source: &str, name: &str) -> Self {
        // Built-ins are the same module wherever, and however, they are
        // imported.
        match builtin(source) {
            Some(module) => Self::Unresolved(String::new(), format!("node:{module}"), name.into()),
            None => Self::Unresolved(parent(path).into(), source.into(), name.into()),
        }
    }
}

/// Node.js built-in modules that are also available without `node:`.
const BUILTINS: &[&str] = &[
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "domain",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "inspector/promises",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "timers",
    "timers/promises",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

fn builtin(source: &str) -> Option<&str> {
    source
        .strip_prefix("node:")
        .or_else(|| BUILTINS.contains(&source).then_some(source))
}

#[derive(Clone)]
enum ExportResolution {
    /// An inspected module does not export the name.
    Missing,
    /// The name leads to a module that cannot be inspected.
    Unknown,
    Found(ExportOrigin),
    Ambiguous,
}

enum Inspection {
    Module(Rc<Module>),
    /// A skipped module, or one that fails to parse.
    Uninspectable,
    /// A resolver candidate that is not a module confined to the project.
    Rejected,
}

/// State for one top-level export resolution.
#[derive(Default)]
struct ExportLookup {
    active: HashSet<(String, String)>,
    /// Results in this lookup that a cycle cutoff influenced. Reusing them
    /// keeps each module and name to one resolution per lookup.
    partial: HashMap<(String, String), ExportResolution>,
}

#[derive(Default)]
struct Module {
    locals: HashMap<String, Binding>,
    named: BTreeMap<String, (Binding, oxc_span::Span)>,
    /// Sources of `export * from`, and whether each is `export type *`. They
    /// resolve named lookups but are not listed as the module's own exports.
    stars: Vec<(String, bool)>,
    /// The binding that `export default` creates: the declaration's name for
    /// a named function or class, otherwise a binding of its own.
    default_binding: Option<String>,
}

/// An export that a module dependency traversal starts from.
pub(crate) enum ModuleExport {
    /// A named or default export.
    Value(String),
    /// A namespace export of the module at this path.
    Namespace(String),
}

/// The binding name ES modules give `export default <expression>`.
const DEFAULT_BINDING: &str = "*default*";

impl Module {
    fn add_declaration(&mut self, declaration: &Declaration<'_>, exported: bool) {
        let mut add = |name: &str, kind, span| {
            // A type and a value with the same name merge. The value decides
            // the kind and the span, whatever the declaration order.
            if kind == ExportKind::Type
                && matches!(
                    self.locals.get(name),
                    Some(Binding::Declared(ExportKind::Value))
                )
            {
                return;
            }
            self.locals.insert(name.into(), Binding::Declared(kind));
            if exported {
                self.named
                    .insert(name.into(), (Binding::Declared(kind), span));
            }
        };
        match declaration {
            Declaration::VariableDeclaration(node) => {
                for declarator in &node.declarations {
                    for identifier in declarator.id.get_binding_identifiers() {
                        add(identifier.name.as_str(), ExportKind::Value, node.span);
                    }
                }
            }
            Declaration::FunctionDeclaration(node) => {
                if let Some(identifier) = &node.id {
                    add(identifier.name.as_str(), ExportKind::Value, node.span);
                }
            }
            Declaration::ClassDeclaration(node) => {
                if let Some(identifier) = &node.id {
                    add(identifier.name.as_str(), ExportKind::Value, node.span);
                }
            }
            Declaration::TSTypeAliasDeclaration(node) => {
                add(node.id.name.as_str(), ExportKind::Type, node.span);
            }
            Declaration::TSInterfaceDeclaration(node) => {
                add(node.id.name.as_str(), ExportKind::Type, node.span);
            }
            Declaration::TSEnumDeclaration(node) => {
                add(node.id.name.as_str(), ExportKind::Value, node.span);
            }
            Declaration::TSNamespaceDeclaration(node) => {
                let kind = if namespace_has_values(&node.body) {
                    ExportKind::Value
                } else {
                    ExportKind::Type
                };
                add(node.id.name.as_str(), kind, node.span);
            }
            _ => {}
        }
    }

    fn parse(source: &str, path: &str) -> Result<Self> {
        let allocator = Allocator::default();
        let mut module = Self::default();
        for statement in &parse(&allocator, source, path)?.body {
            match statement {
                Statement::ExportDeclaration(node) => {
                    module.add_declaration(&node.declaration, true);
                }
                Statement::ExportNamedDeclaration(node) => {
                    for specifier in &node.specifiers {
                        let binding = Binding::Local(specifier.local.name().to_string());
                        let binding = if is_type(node.export_kind, specifier.export_kind) {
                            Binding::TypeOnly(Box::new(binding))
                        } else {
                            binding
                        };
                        module.named.insert(
                            specifier.exported.name().to_string(),
                            (binding, specifier.span),
                        );
                    }
                }
                Statement::ExportFromDeclaration(node) => {
                    for specifier in &node.specifiers {
                        let binding = Binding::Remote {
                            source: node
                                .source
                                .value
                                .as_str()
                                .context("invalid export source")?
                                .into(),
                            name: specifier.local.name().to_string(),
                        };
                        let binding = if is_type(node.export_kind, specifier.export_kind) {
                            Binding::TypeOnly(Box::new(binding))
                        } else {
                            binding
                        };
                        module.named.insert(
                            specifier.exported.name().to_string(),
                            (binding, specifier.span),
                        );
                    }
                }
                Statement::ExportDefaultDeclaration(node) => {
                    let local = match &node.declaration {
                        ExportDefaultDeclarationKind::FunctionDeclaration(function) => function
                            .id
                            .as_ref()
                            .map(|id| (id.name.as_str(), ExportKind::Value)),
                        ExportDefaultDeclarationKind::ClassDeclaration(class) => class
                            .id
                            .as_ref()
                            .map(|id| (id.name.as_str(), ExportKind::Value)),
                        ExportDefaultDeclarationKind::TSInterfaceDeclaration(interface) => {
                            Some((interface.id.name.as_str(), ExportKind::Type))
                        }
                        _ => None,
                    };
                    if let Some((name, kind)) = local {
                        module
                            .locals
                            .entry(name.into())
                            .or_insert(Binding::Declared(kind));
                    }
                    module.default_binding =
                        Some(local.map_or(DEFAULT_BINDING, |(name, _)| name).to_owned());
                    let binding = match &node.declaration {
                        ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {
                            Binding::Declared(ExportKind::Type)
                        }
                        declaration => match declaration
                            .as_expression()
                            .map(Expression::get_inner_expression)
                        {
                            Some(Expression::Identifier(identifier)) => {
                                Binding::Local(identifier.name.to_string())
                            }
                            _ => Binding::Declared(ExportKind::Value),
                        },
                    };
                    module
                        .named
                        .insert("default".into(), (binding, node.declaration.span()));
                }
                Statement::ExportAllDeclaration(node) => {
                    let kind =
                        (node.export_kind == ImportOrExportKind::Type).then_some(ExportKind::Type);
                    if let Some(name) = &node.exported {
                        module.named.insert(
                            name.name().to_string(),
                            (
                                Binding::Namespace {
                                    source: node
                                        .source
                                        .value
                                        .as_str()
                                        .context("invalid export source")?
                                        .into(),
                                    kind: kind.unwrap_or(ExportKind::Value),
                                },
                                node.span,
                            ),
                        );
                    } else {
                        module.stars.push((
                            node.source
                                .value
                                .as_str()
                                .context("invalid export source")?
                                .into(),
                            kind.is_some(),
                        ));
                    }
                }
                Statement::ImportDeclaration(node) => {
                    for specifier in node.specifiers.iter().flatten() {
                        let (local, imported, kind) = import_binding(specifier);
                        let source = node
                            .source
                            .value
                            .as_str()
                            .context("invalid import source")?
                            .to_owned();
                        let binding = if matches!(
                            specifier,
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(_)
                        ) {
                            Binding::Namespace {
                                source,
                                kind: ExportKind::Value,
                            }
                        } else {
                            Binding::Remote {
                                source,
                                name: imported.to_owned(),
                            }
                        };
                        let binding = if is_type(node.import_kind, kind) {
                            Binding::TypeOnly(Box::new(binding))
                        } else {
                            binding
                        };
                        module.locals.insert(local.into(), binding);
                    }
                }
                statement => {
                    if let Some(declaration) = statement.as_declaration() {
                        module.add_declaration(declaration, false);
                    }
                }
            }
        }
        Ok(module)
    }
}

/// Whether a namespace creates a runtime object. Namespaces that hold only
/// types are types themselves.
fn namespace_has_values(body: &TSNamespaceDeclarationBody<'_>) -> bool {
    match body {
        TSNamespaceDeclarationBody::TSNamespaceDeclaration(node) => {
            namespace_has_values(&node.body)
        }
        TSNamespaceDeclarationBody::TSModuleBlock(block) => {
            block.body.iter().any(|statement| match statement {
                Statement::ExportDeclaration(node) => declaration_has_values(&node.declaration),
                Statement::EmptyStatement(_) => false,
                statement => statement
                    .as_declaration()
                    .is_none_or(declaration_has_values),
            })
        }
    }
}

fn declaration_has_values(declaration: &Declaration<'_>) -> bool {
    match declaration {
        Declaration::TSTypeAliasDeclaration(_) | Declaration::TSInterfaceDeclaration(_) => false,
        Declaration::TSNamespaceDeclaration(node) => namespace_has_values(&node.body),
        _ => true,
    }
}

pub(crate) struct ExportReader<'a> {
    resolver: Resolver<'a>,
    reader: ModuleReader<'a>,
    modules: HashMap<String, Rc<Module>>,
    origin_paths: HashMap<String, HashMap<String, Option<String>>>,
    ignored_modules: Option<&'a BTreeSet<String>>,
    /// Completed export resolutions that no cycle cutoff influenced.
    export_origins: HashMap<(String, String), ExportResolution>,
    /// How many lookups have ended at a cycle so far.
    cycle_cutoffs: usize,
    /// Whether type-only and namespace exports must resolve their targets
    /// before their kind is reported.
    validate_targets: bool,
}

/// Where import resolution stops instead of following an import to its defining module.
#[derive(Clone, Copy)]
enum Stop<'a> {
    Never,
    /// At installed packages, and at unresolved imports of declared packages.
    Packages(&'a dyn Fn(&str) -> bool),
    /// At installed packages. Sets `matched` when an accepted lookup passes through an
    /// import of `export` from exactly `specifier`.
    Specifier {
        specifier: &'a str,
        export: &'a str,
        matched: &'a Cell<bool>,
    },
}

impl Stop<'_> {
    fn is_destination(&self, source: &str, name: &str) -> bool {
        matches!(self, Stop::Specifier { specifier, export, .. } if *specifier == source && *export == name)
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ValueOrigin {
    Module(String, String),
    Package(String, String),
}

impl ExportReader<'_> {
    pub(crate) fn new(project: &Project) -> ExportReader<'_> {
        ExportReader {
            resolver: Resolver::new(project),
            reader: ModuleReader::new(project),
            modules: HashMap::new(),
            origin_paths: HashMap::new(),
            ignored_modules: None,
            export_origins: HashMap::new(),
            cycle_cutoffs: 0,
            validate_targets: false,
        }
    }

    pub(crate) fn new_ignoring<'a>(
        project: &'a Project,
        ignored_modules: &'a BTreeSet<String>,
    ) -> ExportReader<'a> {
        ExportReader {
            resolver: Resolver::new(project),
            reader: ModuleReader::new(project),
            modules: HashMap::new(),
            origin_paths: HashMap::new(),
            ignored_modules: Some(ignored_modules),
            export_origins: HashMap::new(),
            cycle_cutoffs: 0,
            validate_targets: false,
        }
    }

    pub(crate) fn has_explicit_export(&mut self, path: &str, name: &str) -> Result<bool> {
        Ok(self.module(path)?.named.contains_key(name))
    }

    pub(crate) fn has_explicit_value_export(&mut self, path: &str, name: &str) -> Result<bool> {
        Ok(self.has_explicit_export(path, name)?
            && self.export_kind(path, name, &mut HashSet::new())? == ExportKind::Value)
    }

    /// Whether `path` exports `name`. A name that is confirmed ambiguous or
    /// missing is not exported. An explicit export whose source cannot be
    /// inspected still counts.
    pub(crate) fn has_export(&mut self, path: &str, name: &str) -> Result<bool> {
        Ok(
            match self.export_origin(path, name, &mut ExportLookup::default())? {
                ExportResolution::Found(_) => true,
                ExportResolution::Ambiguous | ExportResolution::Missing => false,
                ExportResolution::Unknown => self.has_explicit_export(path, name)?,
            },
        )
    }

    /// Whether `barrel` exports `name` as the same binding that `source`
    /// exports, so an `export * from source` in `barrel` forwards it.
    pub(crate) fn star_forwards(&mut self, barrel: &str, source: &str, name: &str) -> Result<bool> {
        let ExportResolution::Found(forwarded) =
            self.export_origin(barrel, name, &mut ExportLookup::default())?
        else {
            return Ok(false);
        };
        Ok(matches!(
            self.export_origin(source, name, &mut ExportLookup::default())?,
            ExportResolution::Found(origin) if origin == forwarded
        ))
    }

    fn export_origin(
        &mut self,
        path: &str,
        name: &str,
        lookup: &mut ExportLookup,
    ) -> Result<ExportResolution> {
        let key = (path.to_owned(), name.to_owned());
        if let Some(resolution) = self.export_origins.get(&key) {
            return Ok(resolution.clone());
        }
        if let Some(resolution) = lookup.partial.get(&key) {
            self.cycle_cutoffs += 1;
            return Ok(resolution.clone());
        }
        if !lookup.active.insert(key.clone()) {
            self.cycle_cutoffs += 1;
            return Ok(ExportResolution::Missing);
        }
        let cutoffs = self.cycle_cutoffs;
        let result = self.own_export_origin(path, name, lookup);
        lookup.active.remove(&key);
        // A result shaped by a cycle cutoff depends on the lookup in
        // progress, so only share results that saw none across lookups.
        if let Ok(resolution) = &result {
            if self.cycle_cutoffs == cutoffs {
                self.export_origins.insert(key, resolution.clone());
            } else {
                lookup.partial.insert(key, resolution.clone());
            }
        }
        result
    }

    /// Parses a module for export resolution. Modules that the caller
    /// skipped, that are not confined to the project, or that fail to parse
    /// cannot be inspected.
    fn inspect(&mut self, path: &str) -> Result<Inspection> {
        if self
            .ignored_modules
            .is_some_and(|ignored| ignored.contains(path))
        {
            return Ok(Inspection::Uninspectable);
        }
        if let Some(module) = self.modules.get(path) {
            return Ok(Inspection::Module(Rc::clone(module)));
        }
        let Some(source) = self.reader.read_resolved(path)? else {
            return Ok(Inspection::Rejected);
        };
        match self.parse_module(path, &source) {
            Ok(module) => Ok(Inspection::Module(module)),
            Err(error) if error.is::<InvalidModule>() => Ok(Inspection::Uninspectable),
            Err(error) => Err(error),
        }
    }

    fn rejected(&mut self, path: &str) -> Result<bool> {
        Ok(matches!(self.inspect(path)?, Inspection::Rejected))
    }

    fn own_export_origin(
        &mut self,
        path: &str,
        name: &str,
        lookup: &mut ExportLookup,
    ) -> Result<ExportResolution> {
        let module = match self.inspect(path)? {
            Inspection::Module(module) => module,
            Inspection::Uninspectable => return Ok(ExportResolution::Unknown),
            // Discovery skips these candidates too, so they export nothing.
            Inspection::Rejected => return Ok(ExportResolution::Missing),
        };
        if name == "default"
            && let Some(binding) = &module.default_binding
        {
            return Ok(ExportResolution::Found(ExportOrigin::Binding(
                path.into(),
                binding.clone(),
            )));
        }
        if let Some((binding, _)) = module.named.get(name) {
            let mut binding = binding;
            let mut name = name;
            let mut local = false;
            loop {
                match binding {
                    Binding::TypeOnly(inner) => binding = inner,
                    Binding::Local(target) => {
                        name = target;
                        local = true;
                        if let Some(target) = module.locals.get(target) {
                            binding = target;
                        } else {
                            break;
                        }
                    }
                    Binding::Declared(_) => break,
                    // `import * as ns` creates a binding in this module, so
                    // each module that exports one exports a distinct binding.
                    Binding::Namespace { .. } if local => break,
                    Binding::Namespace { source, .. } => {
                        return Ok(match self.resolver.resolve(path, source)? {
                            Some(target) if self.rejected(&target)? => ExportResolution::Missing,
                            Some(target) => {
                                ExportResolution::Found(ExportOrigin::Namespace(target))
                            }
                            None if is_relative(source) => ExportResolution::Missing,
                            None => {
                                ExportResolution::Found(ExportOrigin::unresolved(path, source, "*"))
                            }
                        });
                    }
                    Binding::Remote { source, name } => {
                        return Ok(match self.resolver.resolve(path, source)? {
                            Some(target) => match self.export_origin(&target, name, lookup)? {
                                // A source that cannot be inspected, or a
                                // CommonJS file or package declaration that
                                // can export through forms this reader does
                                // not read, is the binding's origin as far as
                                // we can tell.
                                ExportResolution::Unknown => ExportResolution::Found(
                                    ExportOrigin::Binding(target, name.clone()),
                                ),
                                ExportResolution::Missing
                                    if target.split('/').any(|part| part == "node_modules")
                                        || (target.ends_with(".cjs")
                                            && !self.rejected(&target)?) =>
                                {
                                    ExportResolution::Found(ExportOrigin::Binding(
                                        target,
                                        name.clone(),
                                    ))
                                }
                                resolution => resolution,
                            },
                            // Discovery skips relative paths that do not
                            // resolve inside the project too.
                            None if is_relative(source) => ExportResolution::Missing,
                            None => ExportResolution::Found(ExportOrigin::unresolved(
                                path, source, name,
                            )),
                        });
                    }
                }
            }
            return Ok(ExportResolution::Found(ExportOrigin::Binding(
                path.into(),
                name.into(),
            )));
        }
        let mut origin = None;
        let mut unknown = false;
        if name != "default" {
            for (source, _) in &module.stars {
                let Some(target) = self.resolver.resolve(path, source)? else {
                    continue;
                };
                match self.export_origin(&target, name, lookup)? {
                    ExportResolution::Missing => {}
                    ExportResolution::Unknown => unknown = true,
                    ExportResolution::Ambiguous => return Ok(ExportResolution::Ambiguous),
                    ExportResolution::Found(found) => {
                        if origin.as_ref().is_some_and(|existing| existing != &found) {
                            return Ok(ExportResolution::Ambiguous);
                        }
                        origin = Some(found);
                    }
                }
            }
        }
        Ok(match origin {
            Some(origin) => ExportResolution::Found(origin),
            None if unknown => ExportResolution::Unknown,
            None => ExportResolution::Missing,
        })
    }

    pub(crate) fn value_origin(
        &mut self,
        path: &str,
        name: &str,
    ) -> Result<Option<(String, String)>> {
        Ok(self
            .find_value_origin(path, name, Stop::Never, &mut HashSet::new())?
            .and_then(|origin| match origin {
                ValueOrigin::Module(path, name) => Some((path, name)),
                ValueOrigin::Package(_, _) => None,
            }))
    }

    /// The exports of a module, including names reached through `export * from`.
    /// Namespace exports resolve to the project module they expose.
    pub(crate) fn module_exports(&mut self, path: &str) -> Result<Vec<ModuleExport>> {
        let mut names = BTreeSet::new();
        self.collect_export_names(path, &mut HashSet::new(), &mut names)?;
        let mut exports = Vec::new();
        for name in names {
            match self.runtime_export_origin(path, &name, &mut HashSet::new())? {
                Some(ExportOrigin::Namespace(target)) => {
                    if !target.split('/').any(|part| part == "node_modules") {
                        exports.push(ModuleExport::Namespace(target));
                    }
                }
                _ => exports.push(ModuleExport::Value(name)),
            }
        }
        Ok(exports)
    }

    fn collect_export_names(
        &mut self,
        path: &str,
        visited: &mut HashSet<String>,
        names: &mut BTreeSet<String>,
    ) -> Result<()> {
        if !visited.insert(path.to_owned()) {
            return Ok(());
        }
        let module = self.module(path)?;
        names.extend(module.named.keys().cloned());
        for (source, type_only) in &module.stars {
            if *type_only {
                continue;
            }
            let Some(target) = self.project_module(path, source)? else {
                continue;
            };
            // `export * from` does not re-export the default export.
            let mut star_names = BTreeSet::new();
            self.collect_export_names(&target, visited, &mut star_names)?;
            star_names.remove("default");
            names.extend(star_names);
        }
        Ok(())
    }

    /// Resolves runtime exports for component traversal. An exported namespace
    /// import points to the module it exposes, not the local import binding.
    fn runtime_export_origin(
        &mut self,
        path: &str,
        name: &str,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ExportOrigin>> {
        let key = (path.to_owned(), name.to_owned());
        if !active.insert(key.clone()) {
            return Ok(None);
        }
        let result = self.own_runtime_export_origin(path, name, active);
        active.remove(&key);
        result
    }

    fn own_runtime_export_origin(
        &mut self,
        path: &str,
        name: &str,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ExportOrigin>> {
        let module = self.module(path)?;
        if let Some((binding, _)) = module.named.get(name) {
            let (local, binding) = match binding {
                Binding::Local(local) => (local.as_str(), module.locals.get(local)),
                binding => (name, Some(binding)),
            };
            return match binding {
                Some(Binding::Namespace {
                    source,
                    kind: ExportKind::Value,
                }) => Ok(self
                    .resolve_source(path, source)?
                    .map(ExportOrigin::Namespace)),
                Some(Binding::Remote { source, name }) => {
                    match self.resolve_source(path, source)? {
                        Some(target) => self.runtime_export_origin(&target, name, active),
                        None => Ok(None),
                    }
                }
                Some(Binding::Declared(ExportKind::Value)) => Ok(Some(ExportOrigin::Binding(
                    path.to_owned(),
                    local.to_owned(),
                ))),
                _ => Ok(None),
            };
        }
        if name == "default" {
            return Ok(None);
        }
        let mut origin = None;
        for (source, type_only) in &module.stars {
            if *type_only {
                continue;
            }
            let Some(target) = self.resolve_source(path, source)? else {
                continue;
            };
            if let Some(found) = self.runtime_export_origin(&target, name, active)? {
                if origin.as_ref().is_some_and(|existing| existing != &found) {
                    return Ok(None);
                }
                origin = Some(found);
            }
        }
        Ok(origin)
    }

    /// The parsed module that `source` resolves to from `path`, including
    /// installed packages but not ignored modules.
    fn resolve_source(&mut self, path: &str, source: &str) -> Result<Option<String>> {
        let Some(target) = self.resolver.resolve(path, source)? else {
            return Ok(None);
        };
        if self
            .ignored_modules
            .is_some_and(|ignored| ignored.contains(&target))
        {
            return Ok(None);
        }
        if !self.modules.contains_key(&target) {
            let Some(source) = self.reader.read_resolved(&target)? else {
                return Ok(None);
            };
            self.parse_module(&target, &source)?;
        }
        Ok(Some(target))
    }

    /// The project module that `source` resolves to from `path`, outside
    /// installed packages and ignored modules.
    fn project_module(&mut self, path: &str, source: &str) -> Result<Option<String>> {
        let Some(target) = self.resolver.resolve(path, source)? else {
            return Ok(None);
        };
        if target.split('/').any(|part| part == "node_modules")
            || self
                .ignored_modules
                .is_some_and(|ignored| ignored.contains(&target))
        {
            return Ok(None);
        }
        if !self.modules.contains_key(&target) {
            let Some(source) = self.reader.read_resolved(&target)? else {
                return Ok(None);
            };
            self.parse_module(&target, &source)?;
        }
        Ok(Some(target))
    }

    pub(crate) fn import_usage_origin(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
        is_declared_package: &dyn Fn(&str) -> bool,
    ) -> Result<Option<ValueOrigin>> {
        self.import_origin(
            path,
            source,
            name,
            Stop::Packages(is_declared_package),
            &mut HashSet::new(),
        )
    }

    /// Like `import_usage_origin`, but the origin is `export` from `specifier` when the
    /// import reaches an import of `export` from exactly `specifier`, including a
    /// re-export in a barrel, even when that import resolves to project source.
    pub(crate) fn import_specifier_origin(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
        specifier: &str,
        export: &str,
    ) -> Result<Option<ValueOrigin>> {
        let matched = Cell::new(false);
        let stop = Stop::Specifier {
            specifier,
            export,
            matched: &matched,
        };
        let origin = self.import_origin(path, source, name, stop, &mut HashSet::new())?;
        Ok(if origin.is_some() && matched.get() {
            Some(ValueOrigin::Package(specifier.into(), export.into()))
        } else {
            origin
        })
    }

    /// The module that defines an imported value, following imports into installed packages.
    pub(crate) fn import_value_origin(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
    ) -> Result<Option<ValueOrigin>> {
        self.import_origin(path, source, name, Stop::Never, &mut HashSet::new())
    }

    fn import_origin(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
        stop: Stop<'_>,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ValueOrigin>> {
        let Stop::Specifier { matched, .. } = stop else {
            return self.resolve_import_origin(path, source, name, stop, active);
        };
        let before = matched.get();
        // Resolution continues past the destination import, so star re-exports still
        // compare the defining modules when checking for ambiguity.
        let origin = self.resolve_import_origin(path, source, name, stop, active)?;
        if stop.is_destination(source, name) {
            matched.set(true);
            // The destination identifies the origin when it resolves no further, such
            // as a re-export from a package that is not installed.
            return Ok(origin.or_else(|| Some(ValueOrigin::Package(source.into(), name.into()))));
        }
        if origin.is_none() {
            // A rejected lookup, such as an ambiguous star export, leaves no match behind.
            matched.set(before);
        }
        Ok(origin)
    }

    fn resolve_import_origin(
        &mut self,
        path: &str,
        source: &str,
        name: &str,
        stop: Stop<'_>,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ValueOrigin>> {
        // All bindings imported from a source in this directory resolve to the
        // same file, even when following different paths through a barrel.
        let paths = self.origin_paths.entry(parent(path).into()).or_default();
        let target = if let Some(target) = paths.get(source) {
            target.clone()
        } else {
            let target = self.resolver.resolve(path, source)?;
            paths.insert(source.into(), target.clone());
            target
        };
        if !matches!(stop, Stop::Never)
            && (target
                .as_deref()
                .is_some_and(|target| target.split('/').any(|part| part == "node_modules"))
                || (target.is_none()
                    && matches!(stop, Stop::Packages(is_declared_package) if is_declared_package(source))))
        {
            return Ok(Some(ValueOrigin::Package(source.into(), name.into())));
        }
        if let Some(target) = target
            && !self
                .ignored_modules
                .is_some_and(|ignored| ignored.contains(&target))
        {
            if !self.modules.contains_key(&target) {
                let Some(source) = self.reader.read_resolved(&target)? else {
                    return Ok(None);
                };
                self.parse_module(&target, &source)?;
            }
            return self.find_value_origin(&target, name, stop, active);
        }
        Ok(None)
    }

    fn find_value_origin(
        &mut self,
        path: &str,
        name: &str,
        stop: Stop<'_>,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ValueOrigin>> {
        let key = (path.to_owned(), name.to_owned());
        if !active.insert(key.clone()) {
            return Ok(None);
        }
        let result = self.own_value_origin(path, name, stop, active);
        active.remove(&key);
        result
    }

    fn own_value_origin(
        &mut self,
        path: &str,
        name: &str,
        stop: Stop<'_>,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ValueOrigin>> {
        let module = self.module(path)?;
        if let Some((binding, _)) = module.named.get(name) {
            let (name, binding) = if let Binding::Local(local) = binding {
                (local.as_str(), module.locals.get(local))
            } else {
                (name, Some(binding))
            };
            return match binding {
                Some(
                    Binding::Declared(ExportKind::Value)
                    | Binding::Namespace {
                        kind: ExportKind::Value,
                        ..
                    },
                ) => Ok(Some(ValueOrigin::Module(path.to_owned(), name.to_owned()))),
                Some(Binding::Remote { source, name }) => {
                    self.import_origin(path, source, name, stop, active)
                }
                _ => Ok(None),
            };
        }
        if name != "default" {
            let mut origin = None;
            for (source, type_only) in &module.stars {
                if !type_only
                    && let Some(found) = self.import_origin(path, source, name, stop, active)?
                {
                    if origin.as_ref().is_some_and(|existing| existing != &found) {
                        return Ok(None);
                    }
                    origin = Some(found);
                }
            }
            return Ok(origin);
        }
        Ok(None)
    }

    fn module(&mut self, path: &str) -> Result<Rc<Module>> {
        if let Some(module) = self.modules.get(path) {
            return Ok(Rc::clone(module));
        }
        let source = self.reader.read(path)?;
        self.parse_module(path, &source)
    }

    fn parse_module(&mut self, path: &str, source: &str) -> Result<Rc<Module>> {
        let module = Rc::new(Module::parse(source, path)?);
        self.modules.insert(path.into(), Rc::clone(&module));
        Ok(module)
    }

    fn resolve(&mut self, from: &str, specifier: &str) -> Result<String> {
        self.resolver
            .resolve(from, specifier)?
            .with_context(|| format!("Cannot resolve {specifier:?} from {from}"))
    }

    fn kind(
        &mut self,
        path: &str,
        module: &Module,
        binding: &Binding,
        active: &mut HashSet<(String, String)>,
    ) -> Result<ExportKind> {
        match binding {
            Binding::Declared(kind) => Ok(*kind),
            Binding::Namespace { source, kind } => {
                if self.validate_targets && builtin(source).is_none() {
                    self.resolve(path, source)?;
                }
                Ok(*kind)
            }
            Binding::TypeOnly(inner) => {
                if self.validate_targets {
                    self.kind(path, module, inner, active)?;
                }
                Ok(ExportKind::Type)
            }
            Binding::Local(name) => {
                let binding = module
                    .locals
                    .get(name)
                    .with_context(|| format!("cannot resolve binding {name:?} in {path}"))?;
                self.kind(path, module, binding, active)
            }
            Binding::Remote { source, name } => {
                let target = self.resolve(path, source)?;
                self.export_kind(&target, name, active)
            }
        }
    }

    fn export_kind(
        &mut self,
        path: &str,
        name: &str,
        active: &mut HashSet<(String, String)>,
    ) -> Result<ExportKind> {
        self.find_export(path, name, active)?
            .with_context(|| format!("cannot resolve export {name:?} in {path}"))
    }

    /// The kind of `name` exported by `path`, or `None` when no named export
    /// or `export *` source provides it. A lookup already in progress returns
    /// `None`, so export cycles end instead of recursing.
    fn find_export(
        &mut self,
        path: &str,
        name: &str,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ExportKind>> {
        let key = (path.to_owned(), name.to_owned());
        if !active.insert(key.clone()) {
            return Ok(None);
        }
        let found = self.find_own_export(path, name, active);
        active.remove(&key);
        found
    }

    fn find_own_export(
        &mut self,
        path: &str,
        name: &str,
        active: &mut HashSet<(String, String)>,
    ) -> Result<Option<ExportKind>> {
        let module = self.module(path)?;
        if let Some((reference, _)) = module.named.get(name) {
            return self.kind(path, &module, reference, active).map(Some);
        }
        // `export *` never forwards a default export.
        if name == "default" {
            return Ok(None);
        }
        for (source, type_only) in &module.stars {
            let target = self.resolve(path, source)?;
            if let Some(kind) = self.find_export(&target, name, active)? {
                return Ok(Some(if *type_only { ExportKind::Type } else { kind }));
            }
        }
        Ok(None)
    }
}

pub(crate) fn list(
    project: &Project,
    path: &str,
    pagination: Pagination,
) -> Result<ListPage<Export>> {
    let mut reader = ExportReader::new(project);
    let source = project.read_module(path)?;
    let module = reader.parse_module(path, &source)?;
    let positions = LazyCell::new(|| SourceIndex::new(&source));
    let mut active = HashSet::new();
    pagination.try_collect(module.named.iter().map(|(binding, (_, span))| {
        Ok(Export {
            binding: binding.clone(),
            export_kind: reader.export_kind(path, binding, &mut active)?,
            span: positions.span(span.start as usize, span.end as usize),
            path: path.to_owned(),
        })
    }))
}

/// Lists the module's exports like [`list`], but lists exports whose kind
/// can't be resolved as unresolved rows and also describes each one in the
/// returned diagnostics. Type-only and namespace re-exports must resolve
/// their targets too. Only the page's exports are resolved.
pub(crate) fn list_with_unresolved(
    project: &Project,
    path: &str,
    pagination: Pagination,
) -> Result<(ListPage<PackageEntrypointExport>, Vec<String>)> {
    let mut reader = ExportReader::new(project);
    reader.validate_targets = true;
    let source = project.read_module(path)?;
    let module = reader.parse_module(path, &source)?;
    let positions = LazyCell::new(|| SourceIndex::new(&source));
    let mut active = HashSet::new();
    let mut diagnostics = Vec::new();
    // Skip before resolving, so only the page's exports are resolved.
    let rows = pagination
        .apply(module.named.iter())
        .map(|(binding, (_, span))| {
            let span = positions.span(span.start as usize, span.end as usize);
            match reader.export_kind(path, binding, &mut active) {
                Ok(export_kind) => PackageEntrypointExport::Resolved(Export {
                    binding: binding.clone(),
                    export_kind,
                    span,
                    path: path.to_owned(),
                }),
                Err(error) => {
                    let reason = format!("{error:#}");
                    diagnostics.push(format!("Export {binding:?}: {reason}"));
                    PackageEntrypointExport::Unresolved(UnresolvedExport {
                        binding: binding.clone(),
                        reason,
                        span,
                        path: path.to_owned(),
                    })
                }
            }
        })
        .collect();
    let page = ListPage {
        rows,
        total_rows: module.named.len(),
    };
    Ok((page, diagnostics))
}

fn is_relative(specifier: &str) -> bool {
    specifier.starts_with("./") || specifier.starts_with("../") || specifier.starts_with('/')
}
