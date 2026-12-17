use std::{
    collections::{HashSet, VecDeque},
    hash::Hash,
};

use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use serde::Serialize;

use crate::{ListPage, ModuleId, Pagination, Project, resolution::Resolver, syntax::parse};

#[derive(Debug, Serialize)]
pub struct ModuleDependency {
    pub id: ModuleId,
    #[serde(skip)]
    pub path: String,
    pub degree: usize,
}

impl Project {
    /// Lists the unique static dependencies of a module at their shortest distance.
    pub fn list_dependencies(
        &self,
        module: &ModuleId,
        max_depth: Option<usize>,
        pagination: Pagination,
    ) -> Result<ListPage<ModuleDependency>> {
        let path = self.module_path(module)?;
        let mut resolver = Resolver::new(self);
        let mut rows = breadth_first(path, max_depth, |path| {
            let source = self.read_module(path)?;
            let allocator = Allocator::default();
            let mut edges = Vec::new();
            for statement in &parse(&allocator, &source, path)?.body {
                let specifier = match statement {
                    Statement::ImportDeclaration(node) => Some(&node.source),
                    Statement::ExportFromDeclaration(node) => Some(&node.source),
                    Statement::ExportAllDeclaration(node) => Some(&node.source),
                    _ => None,
                };
                if let Some(specifier) = specifier.and_then(|source| source.value.as_str())
                    && let Some(target) = resolver.resolve(path, specifier)?
                    && self.module_file(&target).is_ok()
                {
                    edges.push(target);
                }
            }
            Ok(edges)
        })?;
        rows.sort_unstable_by(|(a, da), (b, db)| da.cmp(db).then_with(|| a.cmp(b)));
        Ok(
            pagination.collect(rows.into_iter().map(|(path, degree)| ModuleDependency {
                id: self.module_id(&path),
                path,
                degree,
            })),
        )
    }
}

pub(crate) fn breadth_first<T: Clone + Eq + Hash>(
    start: T,
    max_depth: Option<usize>,
    mut neighbors: impl FnMut(&T) -> Result<Vec<T>>,
) -> Result<Vec<(T, usize)>> {
    let mut seen = HashSet::from([start.clone()]);
    let mut queue = VecDeque::from([(start, 0)]);
    let mut rows = Vec::new();
    while let Some((next, degree)) = queue.pop_front() {
        if degree < max_depth.unwrap_or(usize::MAX) {
            for neighbor in neighbors(&next)? {
                if seen.insert(neighbor.clone()) {
                    queue.push_back((neighbor, degree + 1));
                }
            }
        }
        if degree != 0 {
            rows.push((next, degree));
        }
    }
    Ok(rows)
}
