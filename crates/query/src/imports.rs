use anyhow::{Context, Result};
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use serde::Serialize;

use crate::{
    ListPage, ModuleId, Pagination, Project, Span,
    resolution::Resolver,
    syntax::{import_binding, is_type, parse, span_at},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub specifier: String,
    pub source: Option<ModuleId>,
    pub imported: String,
    pub import_kind: ImportKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportKind {
    Type,
    Value,
}

impl Project {
    /// Lists the module's static import bindings in source order.
    pub fn list_imports(
        &self,
        module: &ModuleId,
        pagination: Pagination,
    ) -> Result<ListPage<Import>> {
        let path = self.module_path(module)?;
        let source = self.read_module(&path)?;
        let allocator = Allocator::default();
        let mut resolver = Resolver::new(self);
        let mut rows = Vec::new();
        for statement in &parse(&allocator, &source, &path)?.body {
            let Statement::ImportDeclaration(node) = statement else {
                continue;
            };
            let Some(bindings) = node
                .specifiers
                .as_ref()
                .filter(|bindings| !bindings.is_empty())
            else {
                continue;
            };
            let specifier = node
                .source
                .value
                .as_str()
                .context("invalid import source")?;
            let target = resolver
                .resolve(&path, specifier)?
                .filter(|target| self.module_file(target).is_ok())
                .map(|target| self.remember_module(target));
            let span = span_at(&source, node.span);
            rows.extend(bindings.iter().map(|binding| {
                let (_, imported, kind) = import_binding(binding);
                Import {
                    specifier: specifier.to_owned(),
                    source: target,
                    imported: imported.to_owned(),
                    import_kind: if is_type(node.import_kind, kind) {
                        ImportKind::Type
                    } else {
                        ImportKind::Value
                    },
                    span,
                }
            }));
        }
        Ok(pagination.collect(rows.into_iter()))
    }
}
