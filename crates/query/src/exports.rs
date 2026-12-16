use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::Path,
    rc::Rc,
};

use anyhow::{Context, Result, bail, ensure};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Declaration, ExportDefaultDeclarationKind, ImportDeclarationSpecifier, ImportOrExportKind,
    Statement, TSNamespaceDeclarationBody,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use serde::Serialize;

use crate::{
    Project,
    entrypoints::Targets,
    project::{Manifest, normalize},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub binding: String,
    pub export_kind: ExportKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportKind {
    Type,
    Value,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

enum Binding {
    Declared(ExportKind),
    Local(String),
    Remote { source: String, name: String },
}

#[derive(Default)]
struct Module {
    locals: HashMap<String, Binding>,
    named: BTreeMap<String, (Binding, Span)>,
    /// Sources of `export * from`, and whether each is `export type *`. They
    /// resolve named lookups but are not listed as the module's own exports.
    stars: Vec<(String, bool)>,
}

impl Module {
    fn add_declaration(&mut self, declaration: &Declaration<'_>, source: &str, exported: bool) {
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
                self.named.insert(
                    name.into(),
                    (Binding::Declared(kind), span_at(source, span)),
                );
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
        let source_type =
            SourceType::from_path(path).map_err(|error| anyhow::anyhow!("{error}"))?;
        let parsed = Parser::new(&allocator, source, source_type).parse();
        if let Some(error) = parsed.diagnostics.first() {
            bail!("Invalid module {path}: {error}");
        }
        let mut module = Self::default();
        for statement in &parsed.program.body {
            match statement {
                Statement::ExportDeclaration(node) => {
                    module.add_declaration(&node.declaration, source, true);
                }
                Statement::ExportNamedDeclaration(node) => {
                    for specifier in &node.specifiers {
                        let binding = if is_type(node.export_kind, specifier.export_kind) {
                            Binding::Declared(ExportKind::Type)
                        } else {
                            Binding::Local(specifier.local.name().to_string())
                        };
                        module.named.insert(
                            specifier.exported.name().to_string(),
                            (binding, span_at(source, specifier.span)),
                        );
                    }
                }
                Statement::ExportFromDeclaration(node) => {
                    for specifier in &node.specifiers {
                        let binding = if is_type(node.export_kind, specifier.export_kind) {
                            Binding::Declared(ExportKind::Type)
                        } else {
                            Binding::Remote {
                                source: node
                                    .source
                                    .value
                                    .as_str()
                                    .context("invalid export source")?
                                    .into(),
                                name: specifier.local.name().to_string(),
                            }
                        };
                        module.named.insert(
                            specifier.exported.name().to_string(),
                            (binding, span_at(source, specifier.span)),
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
                    let binding = match &node.declaration {
                        ExportDefaultDeclarationKind::Identifier(identifier) => {
                            Binding::Local(identifier.name.to_string())
                        }
                        ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {
                            Binding::Declared(ExportKind::Type)
                        }
                        _ => Binding::Declared(ExportKind::Value),
                    };
                    module.named.insert(
                        "default".into(),
                        (binding, span_at(source, node.declaration.span())),
                    );
                }
                Statement::ExportAllDeclaration(node) => {
                    let kind =
                        (node.export_kind == ImportOrExportKind::Type).then_some(ExportKind::Type);
                    let span = span_at(source, node.span);
                    if let Some(name) = &node.exported {
                        module.named.insert(
                            name.name().to_string(),
                            (Binding::Declared(kind.unwrap_or(ExportKind::Value)), span),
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
                        let (local, imported, kind) = match specifier {
                            ImportDeclarationSpecifier::ImportSpecifier(node) => (
                                node.local.name.as_str(),
                                node.imported.name().to_string(),
                                node.import_kind,
                            ),
                            ImportDeclarationSpecifier::ImportDefaultSpecifier(node) => (
                                node.local.name.as_str(),
                                "default".into(),
                                ImportOrExportKind::Value,
                            ),
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(node) => (
                                node.local.name.as_str(),
                                "*".into(),
                                ImportOrExportKind::Value,
                            ),
                        };
                        let binding = if is_type(node.import_kind, kind) {
                            Binding::Declared(ExportKind::Type)
                        } else if imported == "*" {
                            Binding::Declared(ExportKind::Value)
                        } else {
                            Binding::Remote {
                                source: node
                                    .source
                                    .value
                                    .as_str()
                                    .context("invalid import source")?
                                    .into(),
                                name: imported,
                            }
                        };
                        module.locals.insert(local.into(), binding);
                    }
                }
                statement => {
                    if let Some(declaration) = statement.as_declaration() {
                        module.add_declaration(declaration, source, false);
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

fn is_type(first: ImportOrExportKind, second: ImportOrExportKind) -> bool {
    first == ImportOrExportKind::Type || second == ImportOrExportKind::Type
}

struct ExportReader<'a> {
    project: &'a Project,
    modules: HashMap<String, Rc<Module>>,
}

impl ExportReader<'_> {
    fn module(&mut self, path: &str) -> Result<Rc<Module>> {
        if let Some(module) = self.modules.get(path) {
            return Ok(Rc::clone(module));
        }
        let file = self.project.root.join(path);
        let resolved = file
            .canonicalize()
            .with_context(|| format!("resolve {path}"))?;
        ensure!(
            resolved.starts_with(&self.project.root),
            "{path} is outside the project"
        );
        let source = fs::read_to_string(&resolved).with_context(|| format!("read {path}"))?;
        let module = Rc::new(Module::parse(&source, path)?);
        self.modules.insert(path.into(), Rc::clone(&module));
        Ok(module)
    }

    fn resolve(&self, from: &str, specifier: &str) -> Result<String> {
        let unresolved = || format!("Cannot resolve {specifier:?} from {from}");
        let candidate = if specifier.starts_with("./") || specifier.starts_with("../") {
            normalize(parent(from), specifier)
        } else {
            self.resolve_package(from, specifier)?
        };
        candidate
            .and_then(|candidate| self.resolve_file(&candidate))
            .with_context(unresolved)
    }

    /// Resolves `name` or `name/subpath` to the file its manifest names. It
    /// looks in `node_modules` from the importing module upward, then in
    /// workspaces by package name, so it works before dependencies install.
    fn resolve_package(&self, from: &str, specifier: &str) -> Result<Option<String>> {
        let split = if specifier.starts_with('@') {
            specifier.match_indices('/').nth(1).map(|(index, _)| index)
        } else {
            specifier.find('/')
        };
        let (name, subpath) = match split {
            Some(index) => (&specifier[..index], format!(".{}", &specifier[index..])),
            None => (specifier, ".".to_owned()),
        };
        if name.is_empty() || name.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Ok(None);
        }
        let mut directory = parent(from);
        loop {
            let package = join(directory, &format!("node_modules/{name}"));
            if self
                .project
                .root
                .join(&package)
                .join("package.json")
                .is_file()
            {
                let manifest = self.project.read_manifest(&package)?;
                return Ok(package_target(&manifest, &subpath)
                    .and_then(|target| normalize(&package, &target)));
            }
            if directory == "." {
                break;
            }
            directory = parent(directory);
        }
        Ok(self
            .project
            .workspace_named(name)?
            .and_then(|(directory, manifest)| {
                package_target(manifest, &subpath).and_then(|target| normalize(directory, &target))
            }))
    }

    fn resolve_file(&self, candidate: &str) -> Option<String> {
        let exists = |path: &str| {
            self.project.root.join(path).is_file() && crate::project::is_module(Path::new(path))
        };
        if exists(candidate) {
            return Some(candidate.to_owned());
        }
        if let Some((base, extension)) = candidate.rsplit_once('.') {
            let alternatives: &[&str] = match extension {
                "js" => &["ts", "tsx", "d.ts", "jsx"],
                "mjs" => &["mts", "d.mts"],
                "cjs" => &["cts", "d.cts"],
                _ => &[],
            };
            for extension in alternatives {
                let path = format!("{base}.{extension}");
                if exists(&path) {
                    return Some(path);
                }
            }
        }
        for stem in [candidate.to_owned(), format!("{candidate}/index")] {
            for extension in ["ts", "tsx", "d.ts", "js", "jsx", "mts", "cts", "mjs", "cjs"] {
                let path = format!("{stem}.{extension}");
                if exists(&path) {
                    return Some(path);
                }
            }
        }
        None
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

/// The target `subpath` maps to in a package manifest, relative to the package.
fn package_target(manifest: &Manifest, subpath: &str) -> Option<String> {
    if manifest.exports.is_none() && subpath != "." {
        return Some(subpath.to_owned());
    }
    match Targets::from_manifest(manifest).find(subpath) {
        Some((target, _)) => target,
        None if manifest.exports.is_none() => Some("./index".to_owned()),
        None => None,
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(parent, _)| parent)
}

fn join(directory: &str, child: &str) -> String {
    if directory == "." {
        child.to_owned()
    } else {
        format!("{directory}/{child}")
    }
}

pub(crate) fn list(project: &Project, path: &str) -> Result<Vec<Export>> {
    let mut reader = ExportReader {
        project,
        modules: HashMap::new(),
    };
    let module = reader.module(path)?;
    let mut active = HashSet::new();
    module
        .named
        .iter()
        .map(|(binding, (_, span))| {
            Ok(Export {
                binding: binding.clone(),
                export_kind: reader.export_kind(path, binding, &mut active)?,
                span: *span,
            })
        })
        .collect()
}

fn span_at(source: &str, span: oxc_span::Span) -> Span {
    let position = |offset: u32| {
        let prefix = &source[..offset as usize];
        let (lines, last) = prefix.rsplit_once('\n').unwrap_or(("", prefix));
        Position {
            line: if last.len() == prefix.len() {
                1
            } else {
                lines.bytes().filter(|byte| *byte == b'\n').count() + 2
            },
            column: last.encode_utf16().count() + 1,
        }
    };
    Span {
        start: position(span.start),
        end: position(span.end),
    }
}
