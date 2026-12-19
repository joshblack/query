use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use oxc_span::GetSpan;
use rayon::prelude::*;
use serde::Serialize;

use crate::{
    ComponentId, ImpactEvidence, ImportKind, ModuleId, Project, SiteAttribute, Span,
    components::ComponentReference,
    insights::package_name,
    package_usage::package_subpath,
    packages::{parent, validate_name},
    project::ModuleReader,
    syntax::{InvalidModule, SourceIndex, import_binding, is_type, parse},
};

/// Every import and JSX site of a set of packages, from one project analysis.
#[derive(Debug, Serialize)]
pub struct PackageUsage {
    pub imports: Vec<PackageUsageImport>,
    pub sites: Vec<PackageUsageSite>,
    /// Problems the query skipped over, such as modules that failed to parse.
    #[serde(skip)]
    pub diagnostics: Vec<String>,
}

/// One binding of an import declaration whose source is a matching package.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageUsageImport {
    pub module_id: ModuleId,
    /// Project-relative path of the importing module.
    pub path: String,
    pub package: String,
    /// The package version this module uses, or `None` when it is unknown.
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

/// A JSX site that renders a binding imported from a matching package.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageUsageSite {
    pub id: ComponentId,
    pub module_id: ModuleId,
    pub path: String,
    /// The component, or top-level binding outside components, that contains the site.
    pub binding: String,
    pub package: String,
    pub version: Option<String>,
    pub subpath: String,
    /// The rendered export, such as `Button` for `<UI.Button>`.
    pub imported: String,
    pub local_name: String,
    /// The JSX tag as written, such as `ActionList.Item` or `UI.Button`.
    pub tag_name: String,
    pub evidence: ImpactEvidence,
    pub span: Span,
    /// JSX attributes passed at this site, in source order.
    pub attributes: Vec<SiteAttribute>,
}

struct Packages {
    globs: GlobSet,
    /// Literal text every matching module contains, unless a pattern starts
    /// with a wildcard.
    prefixes: Option<Vec<String>>,
}

impl Packages {
    fn new(patterns: &[impl AsRef<str>]) -> Result<Self> {
        ensure!(
            !patterns.is_empty(),
            "expected at least one package pattern"
        );
        let mut globs = GlobSetBuilder::new();
        let mut prefixes = Some(Vec::new());
        for pattern in patterns {
            let pattern = pattern.as_ref();
            ensure!(!pattern.is_empty(), "expected a package pattern");
            globs.add(
                GlobBuilder::new(pattern)
                    .literal_separator(true)
                    .build()
                    .with_context(|| format!("invalid package pattern {pattern:?}"))?,
            );
            let prefix = &pattern[..pattern
                .find(['*', '?', '[', '{', '\\'])
                .unwrap_or(pattern.len())];
            if prefix.is_empty() {
                prefixes = None;
            } else if let Some(prefixes) = &mut prefixes {
                prefixes.push(prefix.to_owned());
            }
        }
        Ok(Self {
            globs: globs.build()?,
            prefixes,
        })
    }

    /// The package name and subpath of a matching import source.
    fn matches<'a>(&self, specifier: &'a str) -> Option<(&'a str, String)> {
        let package = package_name(specifier);
        if validate_name(package).is_err() || !self.globs.is_match(package) {
            return None;
        }
        Some((package, package_subpath(package, specifier)?))
    }

    /// Whether a module's source might import a matching package. A string
    /// escape such as `"\u0040scope/name"` can spell a matching specifier
    /// without its literal prefix, so those modules are always parsed.
    fn may_match(&self, source: &str) -> bool {
        self.prefixes.as_ref().is_none_or(|prefixes| {
            source.contains("\\u")
                || source.contains("\\x")
                || prefixes
                    .iter()
                    .any(|prefix| source.contains(prefix.as_str()))
        })
    }
}

#[derive(Default)]
struct ModuleUsage {
    imports: Vec<ImportUse>,
    sites: Vec<SiteUse>,
}

struct ImportUse {
    package: String,
    subpath: String,
    imported: String,
    local_name: String,
    import_kind: ImportKind,
    span: Span,
}

struct SiteUse {
    binding: String,
    package: String,
    subpath: String,
    imported: String,
    local_name: String,
    tag_name: String,
    outside: bool,
    span: Span,
    attributes: Vec<SiteAttribute>,
}

impl Project {
    /// Lists every import binding and JSX site of the packages whose names
    /// match `packages`, such as `@primer/*`, with one project analysis.
    pub fn list_package_usage(&self, packages: &[impl AsRef<str>]) -> Result<PackageUsage> {
        let packages = Packages::new(packages)?;
        let paths: Vec<_> = self.module_files(".")?.into_iter().collect();
        let reader = ModuleReader::new(self);
        let parsed: Vec<_> = paths
            .par_iter()
            .map(|path| module_usage(&reader, path, &packages))
            .collect();

        let declared = self.dependency_versions(|name| packages.globs.is_match(name))?;
        let mut versions = Versions {
            project: self,
            declared,
            installed: HashMap::new(),
            workspaces: None,
        };
        let mut usage = PackageUsage {
            imports: Vec::new(),
            sites: Vec::new(),
            diagnostics: Vec::new(),
        };
        for (path, parsed) in paths.iter().zip(parsed) {
            let module = match parsed {
                Err(error) if error.is::<InvalidModule>() => {
                    usage.diagnostics.push(error.to_string());
                    continue;
                }
                parsed => parsed?,
            };
            if module.imports.is_empty() {
                continue;
            }
            let module_id = self.module_id(path);
            for import in module.imports {
                usage.imports.push(PackageUsageImport {
                    module_id,
                    path: path.clone(),
                    version: versions.version(path, &import.package)?,
                    package: import.package,
                    subpath: import.subpath,
                    imported: import.imported,
                    local_name: import.local_name,
                    import_kind: import.import_kind,
                    span: import.span,
                });
            }
            for site in module.sites {
                usage.sites.push(PackageUsageSite {
                    id: ComponentId::new(module_id, &site.binding),
                    module_id,
                    path: path.clone(),
                    binding: site.binding,
                    version: versions.version(path, &site.package)?,
                    package: site.package,
                    subpath: site.subpath,
                    imported: site.imported,
                    local_name: site.local_name,
                    tag_name: site.tag_name,
                    evidence: if site.outside {
                        ImpactEvidence::OutsideComponent
                    } else {
                        ImpactEvidence::DirectRender
                    },
                    span: site.span,
                    attributes: site.attributes,
                });
            }
        }
        Ok(usage)
    }
}

fn module_usage(reader: &ModuleReader<'_>, path: &str, packages: &Packages) -> Result<ModuleUsage> {
    let source = &reader.read(path)?;
    if !packages.may_match(source) {
        return Ok(ModuleUsage::default());
    }
    let allocator = Allocator::default();
    let program = &*allocator.alloc(parse(&allocator, source, path)?);
    let mut positions = None;
    let mut imports = Vec::new();
    let mut renders = false;
    for statement in &program.body {
        let Statement::ImportDeclaration(node) = statement else {
            continue;
        };
        let Some((package, subpath)) = node
            .source
            .value
            .as_str()
            .and_then(|specifier| packages.matches(specifier))
        else {
            continue;
        };
        let positions = positions.get_or_insert_with(|| SourceIndex::new(source));
        for binding in node.specifiers.iter().flatten() {
            let (local, imported, kind) = import_binding(binding);
            let import_kind = if is_type(node.import_kind, kind) {
                ImportKind::Type
            } else {
                renders = true;
                ImportKind::Value
            };
            let span = binding.span();
            imports.push(ImportUse {
                package: package.to_owned(),
                subpath: subpath.clone(),
                imported: imported.to_owned(),
                local_name: local.to_owned(),
                import_kind,
                span: positions.span(span.start as usize, span.end as usize),
            });
        }
    }
    if !renders {
        return Ok(ModuleUsage {
            imports,
            sites: Vec::new(),
        });
    }

    let jsx = Project::jsx_usage_in_program(program, source, path, false, false, true, true)?;
    let mut sites = Vec::new();
    for (binding, uses) in jsx.definitions.into_iter().chain(jsx.outside) {
        for site in uses {
            let ComponentReference::Imported {
                source: specifier,
                name,
            } = &*site.target
            else {
                continue;
            };
            let Some((package, subpath)) = packages.matches(specifier) else {
                continue;
            };
            sites.push(SiteUse {
                binding: binding.clone(),
                package: package.to_owned(),
                subpath,
                imported: name.clone(),
                local_name: site.label().to_owned(),
                tag_name: site.tag_name.to_string(),
                outside: site.outside,
                span: site.span(),
                attributes: site.jsx_attributes.to_vec(),
            });
        }
    }
    // A site inside nested components belongs to each of them, so keep one
    // row, preferring a component over an outside owner.
    sites.sort_by(|a, b| {
        (
            a.span.start.line,
            a.span.start.column,
            a.outside,
            &a.binding,
        )
            .cmp(&(
                b.span.start.line,
                b.span.start.column,
                b.outside,
                &b.binding,
            ))
    });
    sites.dedup_by(|a, b| {
        (a.span.start.line, a.span.start.column) == (b.span.start.line, b.span.start.column)
    });
    Ok(ModuleUsage { imports, sites })
}

/// Resolves the package version a module uses: the installed version nearest
/// to the module, then the version its nearest declaring workspace resolves
/// from the lockfile, then the version of a workspace with the package's name.
struct Versions<'a> {
    project: &'a Project,
    declared: HashMap<String, HashMap<String, String>>,
    installed: HashMap<(String, String), Option<String>>,
    workspaces: Option<HashMap<String, Option<String>>>,
}

impl Versions<'_> {
    fn version(&mut self, path: &str, package: &str) -> Result<Option<String>> {
        if let Some(version) = self.installed(parent(path), package)? {
            return Ok(Some(version));
        }
        if let Some(version) = self
            .project
            .owners(path)
            .find_map(|owner| self.declared.get(owner)?.get(package))
        {
            return Ok(Some(version.clone()));
        }
        if self.workspaces.is_none() {
            let mut workspaces = HashMap::new();
            for workspace in self.project.manifests() {
                let (_, manifest) = workspace?;
                if let Some(name) = &manifest.name {
                    workspaces
                        .entry(name.clone())
                        .or_insert_with(|| manifest.version.clone());
                }
            }
            self.workspaces = Some(workspaces);
        }
        Ok(self
            .workspaces
            .as_ref()
            .and_then(|workspaces| workspaces.get(package).cloned().flatten()))
    }

    /// The version installed in `directory` or the nearest parent with the
    /// package in `node_modules`.
    fn installed(&mut self, directory: &str, package: &str) -> Result<Option<String>> {
        let mut pending = Vec::new();
        let mut current = directory;
        let found = loop {
            let key = (current.to_owned(), package.to_owned());
            if let Some(version) = self.installed.get(&key) {
                break version.clone();
            }
            if let Some((_, manifest)) = self.project.package_in(current, package)? {
                pending.push(key);
                break manifest.version;
            }
            pending.push(key);
            if current == "." {
                break None;
            }
            current = parent(current);
        };
        for key in pending {
            self.installed.insert(key, found.clone());
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn caches_the_directory_that_has_the_installed_package() -> Result<()> {
        let root = tempfile::tempdir()?;
        fs::write(root.path().join("package.json"), "{}")?;
        let package = root.path().join("node_modules/@fixture/ui");
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("package.json"),
            r#"{"name":"@fixture/ui","version":"1.0.0"}"#,
        )?;
        let project = Project::open(root.path())?;
        let mut versions = Versions {
            project: &project,
            declared: HashMap::new(),
            installed: HashMap::new(),
            workspaces: None,
        };
        assert_eq!(
            versions.version("a.tsx", "@fixture/ui")?.as_deref(),
            Some("1.0.0")
        );
        assert_eq!(
            versions
                .installed
                .get(&(".".to_owned(), "@fixture/ui".to_owned())),
            Some(&Some("1.0.0".to_owned()))
        );
        Ok(())
    }
}
