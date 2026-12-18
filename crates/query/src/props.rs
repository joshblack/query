use std::collections::{BTreeSet, HashSet};

use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_span::GetSpan;
use serde::Serialize;

use crate::{
    ModuleId, Project, Span,
    insights::package_name,
    resolution::Resolver,
    resolved::ResolvedProps,
    syntax::{import_binding, parse, span_at},
};

/// The declared props of a component, with the type that supplies them.
#[derive(Debug, Serialize)]
pub struct ComponentProps {
    /// The props type, when the component declares one.
    #[serde(rename = "type")]
    pub props_type: Option<PropsType>,
    /// The outermost `as` cast applied to the component, if any.
    pub cast: Option<PropsType>,
    pub props: Vec<Prop>,
    /// Props computed by the TypeScript checker, or `null` when the module has no
    /// `tsconfig.json` or no props type.
    pub resolved: Option<ResolvedProps>,
    /// Byte range of the props type node in the component's module.
    #[serde(skip)]
    pub(crate) type_span: Option<(u32, u32)>,
}

#[derive(Debug, Serialize)]
pub struct Prop {
    pub name: String,
    #[serde(rename = "type")]
    pub type_text: Option<String>,
    pub optional: Option<bool>,
    pub default: Option<String>,
    pub jsdoc: Option<JsDoc>,
    pub span: Span,
    #[serde(skip)]
    pub path: String,
    /// Distinct member types, parenthesized for use in an intersection.
    #[serde(skip)]
    operands: Vec<String>,
}

/// A props type as written in source.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PropsType {
    /// A named type. `target` is the expanded declaration, or `null` when the
    /// declaration is external or could not be found.
    Reference {
        name: String,
        origin: Option<TypeOrigin>,
        arguments: Vec<PropsType>,
        target: Option<Box<PropsType>>,
    },
    Intersection {
        types: Vec<PropsType>,
    },
    Union {
        types: Vec<PropsType>,
    },
    /// An object type or interface. `props` lists the names it declares
    /// directly, and `extends` lists inherited interfaces.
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

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum TypeOrigin {
    Module { module: ModuleId },
    Package { package: String, export: String },
}

#[derive(Debug, Default, Serialize)]
pub struct JsDoc {
    pub description: Option<String>,
    pub deprecated: Option<Deprecated>,
    pub default: Option<String>,
    pub examples: Vec<String>,
    pub see: Vec<String>,
    /// Every block tag in source order, including the ones above.
    pub tags: Vec<JsDocTag>,
}

#[derive(Debug, Serialize)]
pub struct Deprecated {
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct JsDocTag {
    pub tag: String,
    pub text: Option<String>,
}

/// React component types whose first type argument is the props type.
const COMPONENT_TYPES: [&str; 5] = [
    "FC",
    "FunctionComponent",
    "VFC",
    "ComponentType",
    "ForwardRefExoticComponent",
];

pub(crate) struct Signature<'a, 'ast> {
    pub parameter: Option<&'a FormalParameter<'ast>>,
    pub wrapper_type: Option<&'a TSType<'ast>>,
    pub cast: Option<&'a TSType<'ast>>,
}

pub(crate) fn collect_props(
    project: &Project,
    path: &str,
    program: &Program<'_>,
    source: &str,
    signature: Signature<'_, '_>,
    ignored_modules: &BTreeSet<String>,
) -> Result<ComponentProps> {
    let mut props = Props {
        project,
        resolver: Resolver::new(project),
        ignored_modules,
        active: HashSet::new(),
        type_parameters: Vec::new(),
        recording: 0,
        rows: Vec::new(),
    };
    let module = Module {
        path,
        source,
        program,
    };
    let parameter = signature.parameter;
    let mut cast_props = None;
    let cast = match signature.cast {
        Some(ty) => {
            props.recording += 1;
            let tree = props.build(&module, ty);
            props.recording -= 1;
            let tree = tree?;
            if is_component_type(&tree)
                && let TSType::TSTypeReference(reference) = ty.without_parenthesized()
            {
                cast_props = reference
                    .type_arguments
                    .as_ref()
                    .and_then(|arguments| arguments.params.first());
            }
            Some(tree)
        }
        None => None,
    };
    let type_node = cast_props.or_else(|| {
        parameter
            .and_then(|param| param.type_annotation.as_ref())
            .map(|annotation| &annotation.type_annotation)
            .or(signature.wrapper_type)
    });
    let props_type = match type_node {
        Some(ty) => Some(props.build(&module, ty)?),
        None => None,
    };

    if let Some(BindingPattern::ObjectPattern(pattern)) = parameter.map(|param| &param.pattern) {
        let has_members = !props.rows.is_empty();
        for property in &pattern.properties {
            let Some(name) = property.key.static_name() else {
                continue;
            };
            let Some(name) = name.as_str() else {
                continue;
            };
            let default = match &property.value {
                BindingPattern::AssignmentPattern(assignment) => {
                    Some(source_text(source, &assignment.right))
                }
                _ => None,
            };
            if let Some(prop) = props.rows.iter_mut().find(|prop| prop.name == name) {
                prop.default = default;
            } else if !has_members {
                props.rows.push(Prop {
                    name: name.to_string(),
                    type_text: None,
                    optional: default.as_ref().map(|_| true),
                    default,
                    jsdoc: None,
                    span: span_at(source, property.span),
                    path: path.to_owned(),
                    operands: Vec::new(),
                });
            }
        }
    }
    Ok(ComponentProps {
        props_type,
        cast,
        props: props.rows,
        resolved: None,
        type_span: type_node.map(|ty| (ty.span().start, ty.span().end)),
    })
}

fn is_component_type(tree: &PropsType) -> bool {
    matches!(
        tree,
        PropsType::Reference {
            origin: Some(TypeOrigin::Package { package, export }),
            ..
        } if package == "react" && COMPONENT_TYPES.contains(&export.as_str())
    )
}

struct Module<'a, 'ast> {
    path: &'a str,
    source: &'a str,
    program: &'a Program<'ast>,
}

enum Declared {
    Found { path: String, target: PropsType },
    Missing { path: String },
    Package { package: String, export: String },
    Unresolved,
}

struct Props<'a> {
    project: &'a Project,
    resolver: Resolver<'a>,
    ignored_modules: &'a BTreeSet<String>,
    active: HashSet<(String, String, bool)>,
    type_parameters: Vec<HashSet<String>>,
    /// Builds type trees without collecting props while positive.
    recording: usize,
    rows: Vec<Prop>,
}

impl Props<'_> {
    fn build(&mut self, module: &Module<'_, '_>, ty: &TSType<'_>) -> Result<PropsType> {
        Ok(match ty {
            TSType::TSTypeLiteral(literal) => PropsType::Object {
                extends: Vec::new(),
                props: self.members(module, &literal.members),
            },
            TSType::TSTypeReference(reference) => self.reference(module, reference)?,
            TSType::TSIntersectionType(intersection) => PropsType::Intersection {
                types: intersection
                    .types
                    .iter()
                    .map(|ty| self.build(module, ty))
                    .collect::<Result<_>>()?,
            },
            TSType::TSUnionType(union) => {
                self.recording += 1;
                let types = union
                    .types
                    .iter()
                    .map(|ty| self.build(module, ty))
                    .collect::<Result<_>>();
                self.recording -= 1;
                PropsType::Union { types: types? }
            }
            TSType::TSParenthesizedType(parenthesized) => {
                self.build(module, &parenthesized.type_annotation)?
            }
            TSType::TSLiteralType(_) => PropsType::Literal {
                text: source_text(module.source, ty),
            },
            _ => PropsType::Unknown {
                text: source_text(module.source, ty),
            },
        })
    }

    fn reference(
        &mut self,
        module: &Module<'_, '_>,
        reference: &TSTypeReference<'_>,
    ) -> Result<PropsType> {
        let name = source_text(module.source, &reference.type_name);
        let arguments = match &reference.type_arguments {
            Some(arguments) => {
                self.recording += 1;
                let built = arguments
                    .params
                    .iter()
                    .map(|ty| self.build(module, ty))
                    .collect::<Result<_>>();
                self.recording -= 1;
                built?
            }
            None => Vec::new(),
        };
        let declared = self.declared(module, &reference.type_name)?;
        let (origin, target) = match declared {
            Declared::Found { path, target } => (
                Some(TypeOrigin::Module {
                    module: self.project.remember_module(path),
                }),
                Some(Box::new(target)),
            ),
            Declared::Missing { path } => (
                Some(TypeOrigin::Module {
                    module: self.project.remember_module(path),
                }),
                None,
            ),
            Declared::Package { package, export } => {
                (Some(TypeOrigin::Package { package, export }), None)
            }
            Declared::Unresolved => (None, None),
        };
        Ok(PropsType::Reference {
            name,
            origin,
            arguments,
            target,
        })
    }

    fn declared(&mut self, module: &Module<'_, '_>, name: &TSTypeName<'_>) -> Result<Declared> {
        match name {
            TSTypeName::IdentifierReference(reference) => {
                let name = reference.name.as_str();
                // Type parameters are scoped to the declaration being expanded.
                if self
                    .type_parameters
                    .last()
                    .is_some_and(|parameters| parameters.contains(name))
                {
                    return Ok(Declared::Unresolved);
                }
                self.named(module, name, false)
            }
            TSTypeName::QualifiedName(qualified) => {
                let TSTypeName::IdentifierReference(namespace) = &qualified.left else {
                    return Ok(Declared::Unresolved);
                };
                match namespace_import(module.program, namespace.name.as_str()) {
                    Some(source) => self.import(module.path, source, qualified.right.name.as_str()),
                    None => Ok(Declared::Unresolved),
                }
            }
            TSTypeName::ThisExpression(_) => Ok(Declared::Unresolved),
        }
    }

    fn named(
        &mut self,
        module: &Module<'_, '_>,
        name: &str,
        exported_only: bool,
    ) -> Result<Declared> {
        let key = (module.path.to_owned(), name.to_owned(), exported_only);
        if !self.active.insert(key.clone()) {
            return Ok(Declared::Missing {
                path: module.path.to_owned(),
            });
        }
        let result = self.declaration(module, name, exported_only);
        self.active.remove(&key);
        result
    }

    fn declaration(
        &mut self,
        module: &Module<'_, '_>,
        name: &str,
        exported_only: bool,
    ) -> Result<Declared> {
        for statement in &module.program.body {
            let declaration = match statement {
                Statement::ExportDeclaration(export) => Some(&export.declaration),
                Statement::ExportNamedDeclaration(export) if exported_only => {
                    if let Some(specifier) = export
                        .specifiers
                        .iter()
                        .find(|specifier| specifier.exported.name() == name)
                    {
                        return self.named(module, specifier.local.name().as_str(), false);
                    }
                    None
                }
                Statement::ExportFromDeclaration(export) if exported_only => {
                    if let Some(specifier) = export
                        .specifiers
                        .iter()
                        .find(|specifier| specifier.exported.name() == name)
                        && let Some(source) = export.source.value.as_str()
                    {
                        return self.import(module.path, source, specifier.local.name().as_str());
                    }
                    None
                }
                Statement::ImportDeclaration(import) if !exported_only => {
                    for specifier in import.specifiers.iter().flatten() {
                        let (local, imported, _) = import_binding(specifier);
                        if local == name
                            && let Some(source) = import.source.value.as_str()
                        {
                            return self.import(module.path, source, imported);
                        }
                    }
                    None
                }
                _ if !exported_only => statement.as_declaration(),
                _ => None,
            };
            match declaration {
                Some(Declaration::TSTypeAliasDeclaration(alias)) if alias.id.name == name => {
                    self.type_parameters
                        .push(type_parameter_names(alias.type_parameters.as_deref()));
                    let target = self.build(module, &alias.type_annotation);
                    self.type_parameters.pop();
                    return Ok(Declared::Found {
                        path: module.path.to_owned(),
                        target: target?,
                    });
                }
                Some(Declaration::TSInterfaceDeclaration(interface))
                    if interface.id.name == name =>
                {
                    self.type_parameters
                        .push(type_parameter_names(interface.type_parameters.as_deref()));
                    let target = self.interface(module, interface);
                    self.type_parameters.pop();
                    return Ok(Declared::Found {
                        path: module.path.to_owned(),
                        target: target?,
                    });
                }
                _ => {}
            }
        }
        // Names that are neither declared nor imported locally are globals.
        Ok(if exported_only {
            Declared::Missing {
                path: module.path.to_owned(),
            }
        } else {
            Declared::Unresolved
        })
    }

    fn interface(
        &mut self,
        module: &Module<'_, '_>,
        interface: &TSInterfaceDeclaration<'_>,
    ) -> Result<PropsType> {
        let outer = std::mem::take(&mut self.rows);
        let mut extends = Vec::new();
        for base in &interface.extends {
            let declared = self.declared(module, &base.type_name)?;
            let ty = self.heritage(module, base, declared)?;
            extends.push(ty);
        }
        let mut inherited = std::mem::take(&mut self.rows);
        let props = self.members(module, &interface.body.body);
        // Own members override inherited ones instead of intersecting with them.
        for row in std::mem::replace(&mut self.rows, outer) {
            if let Some(existing) = inherited.iter_mut().find(|prop| prop.name == row.name) {
                *existing = row;
            } else {
                inherited.push(row);
            }
        }
        for row in inherited {
            self.add(row);
        }
        Ok(PropsType::Object { extends, props })
    }

    fn heritage(
        &mut self,
        module: &Module<'_, '_>,
        base: &TSInterfaceHeritage<'_>,
        declared: Declared,
    ) -> Result<PropsType> {
        let arguments = match &base.type_arguments {
            Some(arguments) => {
                self.recording += 1;
                let built = arguments
                    .params
                    .iter()
                    .map(|ty| self.build(module, ty))
                    .collect::<Result<_>>();
                self.recording -= 1;
                built?
            }
            None => Vec::new(),
        };
        let (origin, target) = match declared {
            Declared::Found { path, target } => (
                Some(TypeOrigin::Module {
                    module: self.project.remember_module(path),
                }),
                Some(Box::new(target)),
            ),
            Declared::Missing { path } => (
                Some(TypeOrigin::Module {
                    module: self.project.remember_module(path),
                }),
                None,
            ),
            Declared::Package { package, export } => {
                (Some(TypeOrigin::Package { package, export }), None)
            }
            Declared::Unresolved => (None, None),
        };
        Ok(PropsType::Reference {
            name: source_text(module.source, &base.type_name),
            origin,
            arguments,
            target,
        })
    }

    fn import(&mut self, from: &str, specifier: &str, name: &str) -> Result<Declared> {
        let path = self.resolver.resolve(from, specifier)?;
        if path
            .as_ref()
            .is_some_and(|path| self.ignored_modules.contains(path))
        {
            return Ok(Declared::Unresolved);
        }
        let external = path
            .as_deref()
            .is_none_or(|path| path.split('/').any(|segment| segment == "node_modules"));
        let Some(path) = path.filter(|_| !external) else {
            if specifier.starts_with('.') || specifier.starts_with('/') {
                return Ok(Declared::Unresolved);
            }
            return Ok(Declared::Package {
                package: package_name(specifier).to_owned(),
                export: name.to_owned(),
            });
        };
        let source = self.project.read_module(&path)?;
        let allocator = Allocator::default();
        let program = parse(&allocator, &source, &path)?;
        self.named(
            &Module {
                path: &path,
                source: &source,
                program: &program,
            },
            name,
            true,
        )
    }

    fn members(&mut self, module: &Module<'_, '_>, members: &[TSSignature<'_>]) -> Vec<String> {
        let mut names = Vec::new();
        for member in members {
            let (key, optional, span) = match member {
                TSSignature::TSPropertySignature(property) => {
                    (&property.key, property.optional, property.span)
                }
                TSSignature::TSMethodSignature(method)
                    if method.kind == TSMethodSignatureKind::Method =>
                {
                    (&method.key, method.optional, method.span)
                }
                _ => continue,
            };
            let Some(name) = key.static_name() else {
                continue;
            };
            let Some(name) = name.as_str() else {
                continue;
            };
            if !names.iter().any(|existing| existing == name) {
                names.push(name.to_string());
            }
            if self.recording > 0 {
                continue;
            }
            let (type_text, operand) = match member {
                TSSignature::TSPropertySignature(property) => {
                    match property.type_annotation.as_ref() {
                        Some(annotation) => {
                            let ty = &annotation.type_annotation;
                            let text = source_text(module.source, ty);
                            let operand = if matches!(
                                ty,
                                TSType::TSUnionType(_)
                                    | TSType::TSFunctionType(_)
                                    | TSType::TSConstructorType(_)
                                    | TSType::TSConditionalType(_)
                            ) {
                                format!("({text})")
                            } else {
                                text.clone()
                            };
                            (Some(text), Some(operand))
                        }
                        None => (None, None),
                    }
                }
                TSSignature::TSMethodSignature(method) => {
                    let text = method_type(module.source, method);
                    let operand = format!("({text})");
                    (Some(text), Some(operand))
                }
                _ => (None, None),
            };
            let row = Prop {
                name: name.to_string(),
                type_text,
                optional: Some(optional),
                default: None,
                jsdoc: jsdoc(module, span.start),
                span: span_at(module.source, span),
                path: module.path.to_owned(),
                operands: operand.into_iter().collect(),
            };
            self.add(row);
        }
        names
    }

    /// Adds a member with intersection semantics. A repeated member is
    /// optional only if every declaration is optional, and its type is the
    /// intersection of the distinct declared types.
    fn add(&mut self, row: Prop) {
        let Some(existing) = self.rows.iter_mut().find(|prop| prop.name == row.name) else {
            self.rows.push(row);
            return;
        };
        existing.optional = match (existing.optional, row.optional) {
            (Some(left), Some(right)) => Some(left && right),
            (left, right) => left.or(right),
        };
        for operand in row.operands {
            if !existing.operands.contains(&operand) {
                existing.operands.push(operand);
            }
        }
        if existing.operands.len() > 1 {
            existing.type_text = Some(existing.operands.join(" & "));
        } else if existing.type_text.is_none() {
            existing.type_text = row.type_text;
        }
        if existing.jsdoc.is_none() {
            existing.jsdoc = row.jsdoc;
        }
    }
}

/// Writes a method signature as the equivalent function type, such as
/// `<T>(value: T) => void`. A missing return type is `any`.
fn method_type(source: &str, method: &TSMethodSignature<'_>) -> String {
    let start = method
        .type_parameters
        .as_ref()
        .map_or(method.params.span.start, |parameters| parameters.span.start);
    let parameters = &source[start as usize..method.params.span.end as usize];
    let returns = method.return_type.as_ref().map_or_else(
        || "any".to_owned(),
        |ty| source_text(source, &ty.type_annotation),
    );
    format!("{parameters} => {returns}")
}

fn namespace_import<'a>(program: &'a Program<'_>, name: &str) -> Option<&'a str> {
    program.body.iter().find_map(|statement| {
        let Statement::ImportDeclaration(import) = statement else {
            return None;
        };
        import.specifiers.iter().flatten().find_map(|specifier| {
            match specifier {
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(namespace)
                    if namespace.local.name == name =>
                {
                    import.source.value.as_str()
                }
                // `import React from 'react'` exposes types like `React.FC` under
                // `esModuleInterop`.
                ImportDeclarationSpecifier::ImportDefaultSpecifier(default)
                    if default.local.name == name =>
                {
                    import.source.value.as_str()
                }
                _ => None,
            }
        })
    })
}

fn type_parameter_names(parameters: Option<&TSTypeParameterDeclaration<'_>>) -> HashSet<String> {
    parameters
        .map(|parameters| {
            parameters
                .params
                .iter()
                .map(|parameter| parameter.name.name.to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn jsdoc(module: &Module<'_, '_>, start: u32) -> Option<JsDoc> {
    let comment = module
        .program
        .comments
        .iter()
        .rfind(|comment| comment.attached_to == start && comment.is_jsdoc())?;
    let content = comment.content_span();
    Some(parse_jsdoc(
        &module.source[content.start as usize..content.end as usize],
    ))
}

fn parse_jsdoc(content: &str) -> JsDoc {
    let content = content.strip_prefix('*').unwrap_or(content);
    let lines = content.lines().map(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix('*').unwrap_or(line);
        line.strip_prefix(' ').unwrap_or(line).trim_end()
    });
    let mut description = Vec::new();
    let mut tags: Vec<(String, Vec<&str>)> = Vec::new();
    for line in lines {
        if let Some(tag) = line.strip_prefix('@') {
            let (name, text) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            tags.push((name.to_owned(), vec![text.trim_start()]));
        } else if let Some((_, text)) = tags.last_mut() {
            text.push(line);
        } else {
            description.push(line);
        }
    }
    let mut doc = JsDoc {
        description: block_text(&description),
        ..JsDoc::default()
    };
    for (tag, text) in tags {
        let text = block_text(&text);
        match tag.as_str() {
            "deprecated" if doc.deprecated.is_none() => {
                doc.deprecated = Some(Deprecated {
                    message: text.clone(),
                });
            }
            "default" | "defaultValue" if doc.default.is_none() => {
                doc.default.clone_from(&text);
            }
            "example" => doc.examples.extend(text.clone()),
            "see" => doc.see.extend(text.clone()),
            _ => {}
        }
        doc.tags.push(JsDocTag { tag, text });
    }
    doc
}

fn block_text(lines: &[&str]) -> Option<String> {
    let text = lines.join("\n");
    let text = text.trim_matches('\n').trim_end();
    (!text.is_empty()).then(|| text.to_owned())
}

fn source_text(source: &str, node: &impl GetSpan) -> String {
    let span = node.span();
    source[span.start as usize..span.end as usize].to_owned()
}
