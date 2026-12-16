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
    Statement,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use serde::Serialize;

use crate::{Project, project::normalize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub binding: String,
    pub export_kind: ExportKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Serialize)]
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
}

impl Module {
    fn add_declaration(&mut self, declaration: &Declaration<'_>, source: &str, exported: bool) {
        let mut add = |name: &str, kind, span| {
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
        let candidate = (specifier.starts_with("./") || specifier.starts_with("../"))
            .then(|| {
                normalize(
                    from.rsplit_once('/').map_or(".", |(parent, _)| parent),
                    specifier,
                )
            })
            .flatten()
            .with_context(|| format!("Cannot resolve {specifier:?} from {from}"))?;
        let exists = |path: &str| {
            self.project.root.join(path).is_file() && crate::project::is_module(Path::new(path))
        };
        if exists(&candidate) {
            return Ok(candidate);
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
                    return Ok(path);
                }
            }
        }
        for stem in [candidate.clone(), format!("{candidate}/index")] {
            for extension in ["ts", "tsx", "d.ts", "js", "jsx", "mts", "cts", "mjs", "cjs"] {
                let path = format!("{stem}.{extension}");
                if exists(&path) {
                    return Ok(path);
                }
            }
        }
        bail!("Cannot resolve {specifier:?} from {from}");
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
        let key = (path.to_owned(), name.to_owned());
        ensure!(
            active.insert(key.clone()),
            "cyclic export {name:?} in {path}"
        );
        let module = self.module(path)?;
        let (reference, _) = module
            .named
            .get(name)
            .with_context(|| format!("cannot resolve export {name:?} in {path}"))?;
        let kind = self.kind(path, &module, reference, active);
        active.remove(&key);
        kind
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
