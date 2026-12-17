use std::collections::HashSet;

use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_span::GetSpan;
use serde::Serialize;

use crate::{
    Project, Span,
    resolution::Resolver,
    syntax::{import_binding, parse, span_at},
};

#[derive(Debug, Serialize)]
pub struct Prop {
    pub name: String,
    #[serde(rename = "type")]
    pub type_text: Option<String>,
    pub optional: Option<bool>,
    pub default: Option<String>,
    pub span: Span,
    #[serde(skip)]
    pub path: String,
}

pub(crate) fn collect_props(
    project: &Project,
    path: &str,
    program: &Program<'_>,
    source: &str,
    parameter: Option<&FormalParameter<'_>>,
    wrapper_type: Option<&TSType<'_>>,
) -> Result<Vec<Prop>> {
    let mut props = Props {
        project,
        resolver: Resolver::new(project),
        active: HashSet::new(),
        rows: Vec::new(),
    };
    if let Some(ty) = parameter
        .and_then(|param| param.type_annotation.as_ref())
        .map(|annotation| &annotation.type_annotation)
        .or(wrapper_type)
    {
        props.collect_type(
            &Module {
                path,
                source,
                program,
            },
            ty,
        )?;
    }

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
                    span: span_at(source, property.span),
                    path: path.to_owned(),
                });
            }
        }
    }
    Ok(props.rows)
}

struct Module<'a, 'ast> {
    path: &'a str,
    source: &'a str,
    program: &'a Program<'ast>,
}

struct Props<'a> {
    project: &'a Project,
    resolver: Resolver<'a>,
    active: HashSet<(String, String)>,
    rows: Vec<Prop>,
}

impl Props<'_> {
    fn collect_type(&mut self, module: &Module<'_, '_>, ty: &TSType<'_>) -> Result<()> {
        match ty {
            TSType::TSTypeLiteral(literal) => self.members(module, &literal.members),
            TSType::TSTypeReference(reference) => {
                self.collect_reference(module, &reference.type_name)?;
            }
            TSType::TSIntersectionType(intersection) => {
                for ty in &intersection.types {
                    self.collect_type(module, ty)?;
                }
            }
            TSType::TSParenthesizedType(parenthesized) => {
                self.collect_type(module, &parenthesized.type_annotation)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn collect_reference(&mut self, module: &Module<'_, '_>, name: &TSTypeName<'_>) -> Result<()> {
        if let TSTypeName::IdentifierReference(reference) = name {
            self.collect_named(module, reference.name.as_str(), false)?;
        }
        Ok(())
    }

    fn collect_named(
        &mut self,
        module: &Module<'_, '_>,
        name: &str,
        exported_only: bool,
    ) -> Result<()> {
        let key = (module.path.to_owned(), name.to_owned());
        if !self.active.insert(key.clone()) {
            return Ok(());
        }
        let result = self.collect_declaration(module, name, exported_only);
        self.active.remove(&key);
        result
    }

    fn collect_declaration(
        &mut self,
        module: &Module<'_, '_>,
        name: &str,
        exported_only: bool,
    ) -> Result<()> {
        for statement in &module.program.body {
            let declaration = match statement {
                Statement::ExportDeclaration(export) => Some(&export.declaration),
                Statement::ImportDeclaration(import) if !exported_only => {
                    for specifier in import.specifiers.iter().flatten() {
                        let (local, imported, _) = import_binding(specifier);
                        if local == name
                            && let Some(source) = import.source.value.as_str()
                        {
                            return self.collect_import(module.path, source, imported);
                        }
                    }
                    None
                }
                _ if !exported_only => statement.as_declaration(),
                _ => None,
            };
            match declaration {
                Some(Declaration::TSTypeAliasDeclaration(alias)) if alias.id.name == name => {
                    return self.collect_type(module, &alias.type_annotation);
                }
                Some(Declaration::TSInterfaceDeclaration(interface))
                    if interface.id.name == name =>
                {
                    for base in &interface.extends {
                        self.collect_reference(module, &base.type_name)?;
                    }
                    self.members(module, &interface.body.body);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn collect_import(&mut self, from: &str, specifier: &str, name: &str) -> Result<()> {
        if let Some(path) = self.resolver.resolve(from, specifier)? {
            let source = self.project.read_module(&path)?;
            let allocator = Allocator::default();
            let program = parse(&allocator, &source, &path)?;
            self.collect_named(
                &Module {
                    path: &path,
                    source: &source,
                    program: &program,
                },
                name,
                true,
            )?;
        }
        Ok(())
    }

    fn members(&mut self, module: &Module<'_, '_>, members: &[TSSignature<'_>]) {
        for member in members {
            let TSSignature::TSPropertySignature(property) = member else {
                continue;
            };
            let Some(name) = property.key.static_name() else {
                continue;
            };
            let Some(name) = name.as_str() else {
                continue;
            };
            let row = Prop {
                name: name.to_string(),
                type_text: property
                    .type_annotation
                    .as_ref()
                    .map(|ty| source_text(module.source, &ty.type_annotation)),
                optional: Some(property.optional),
                default: None,
                span: span_at(module.source, property.span),
                path: module.path.to_owned(),
            };
            if let Some(existing) = self.rows.iter_mut().find(|prop| prop.name == name) {
                *existing = row;
            } else {
                self.rows.push(row);
            }
        }
    }
}

fn source_text(source: &str, node: &impl GetSpan) -> String {
    let span = node.span();
    source[span.start as usize..span.end as usize].to_owned()
}
