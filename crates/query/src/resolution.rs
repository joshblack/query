use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::Path,
    rc::Rc,
};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::{
    Project,
    entrypoints::Targets,
    project::{Manifest, is_module, normalize, relative_id_path},
};

pub(crate) struct Resolver<'a> {
    project: &'a Project,
    configs: HashMap<String, Option<Rc<TsPaths>>>,
    node_modules: HashMap<String, bool>,
    real_directories: HashMap<String, String>,
    workspaces: HashMap<String, Option<(&'a str, &'a Manifest)>>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(project: &'a Project) -> Self {
        Self {
            project,
            configs: HashMap::new(),
            node_modules: HashMap::new(),
            real_directories: HashMap::new(),
            workspaces: HashMap::new(),
        }
    }

    pub(crate) fn resolve(&mut self, from: &str, specifier: &str) -> Result<Option<String>> {
        let project = self.project;
        if specifier.starts_with("./") || specifier.starts_with("../") {
            return Ok(normalize(parent(from), specifier).and_then(|candidate| {
                if is_declaration(from) {
                    resolve_declaration_file(project, &candidate)
                } else {
                    resolve_file(project, &candidate)
                }
            }));
        }
        if specifier.starts_with('/') || specifier.contains(['\\', ':', '#']) {
            return Ok(None);
        }
        let directory = parent(from);
        if let Some(file) = self
            .nearest_config(directory)?
            .and_then(|paths| paths.resolve(project, specifier))
        {
            return Ok(Some(file));
        }
        self.resolve_package(from, specifier)
    }

    fn nearest_config(&mut self, mut directory: &str) -> Result<Option<&TsPaths>> {
        let requested = directory;
        if !self.configs.contains_key(directory) {
            let mut visited = Vec::new();
            let config = loop {
                if let Some(config) = self.configs.get(directory) {
                    break config.clone();
                }
                visited.push(directory);
                if let Some(options) = read_compiler_options(self.project, directory)? {
                    // A config with an unusable base URL still stops the search.
                    break normalize(directory, options.base_url.as_deref().unwrap_or("."))
                        .map(|base| Rc::new(TsPaths { base, options }));
                }
                if directory == "." {
                    break None;
                }
                directory = parent(directory);
            };
            for directory in visited {
                self.configs.insert(directory.into(), config.clone());
            }
        }
        Ok(self.configs[requested].as_deref())
    }

    /// The project-relative real path of a directory inside an installed
    /// package. Like Node.js, dependencies of an installed package resolve
    /// from its real path, so a package linked into an isolated layout (such
    /// as pnpm's `node_modules/.pnpm`) finds its own dependencies.
    fn real_directory(&mut self, directory: &str) -> Result<String> {
        if !directory.split('/').any(|part| part == "node_modules") {
            return Ok(directory.to_owned());
        }
        if let Some(real) = self.real_directories.get(directory) {
            return Ok(real.clone());
        }
        let real = match self.project.root.join(directory).canonicalize() {
            Ok(path) => match path.strip_prefix(&self.project.root) {
                Ok(relative) if relative.as_os_str().is_empty() => ".".to_owned(),
                Ok(relative) => relative_id_path(relative)?,
                // A package outside the project keeps its linked path.
                Err(_) => directory.to_owned(),
            },
            Err(_) => directory.to_owned(),
        };
        self.real_directories.insert(directory.into(), real.clone());
        Ok(real)
    }

    fn resolve_package(&mut self, from: &str, specifier: &str) -> Result<Option<String>> {
        let split = if specifier.starts_with('@') {
            specifier.match_indices('/').nth(1).map(|(index, _)| index)
        } else {
            specifier.find('/')
        };
        let (name, subpath) = match split {
            Some(index) => (&specifier[..index], format!(".{}", &specifier[index..])),
            None => (specifier, ".".to_owned()),
        };
        if name.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Ok(None);
        }
        let start = self.real_directory(parent(from))?;
        let mut directory = start.as_str();
        loop {
            let has_node_modules = if let Some(&exists) = self.node_modules.get(directory) {
                exists
            } else {
                let exists = self
                    .project
                    .root
                    .join(directory)
                    .join("node_modules")
                    .is_dir();
                self.node_modules.insert(directory.into(), exists);
                exists
            };
            if has_node_modules
                && let package = join(directory, &format!("node_modules/{name}"))
                && self
                    .project
                    .root
                    .join(&package)
                    .join("package.json")
                    .is_file()
            {
                // A link to a workspace resolves to the workspace's own files.
                if let Some((workspace, manifest)) = self.project.installed_workspace(&package)? {
                    return Ok(resolve_package_module(
                        self.project,
                        workspace,
                        manifest,
                        &subpath,
                    ));
                }
                let manifest = self.project.read_manifest(&package)?;
                return Ok(resolve_package_module(
                    self.project,
                    &package,
                    &manifest,
                    &subpath,
                ));
            }
            if directory == "." {
                break;
            }
            directory = parent(directory);
        }
        let workspace = if let Some(&workspace) = self.workspaces.get(name) {
            workspace
        } else {
            let workspace = self.project.workspace_named(name)?;
            self.workspaces.insert(name.into(), workspace);
            workspace
        };
        Ok(workspace.and_then(|(directory, manifest)| {
            resolve_package_module(self.project, directory, manifest, &subpath)
        }))
    }
}

struct TsPaths {
    base: String,
    options: CompilerOptions,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TsConfig {
    compiler_options: CompilerOptions,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CompilerOptions {
    base_url: Option<String>,
    paths: BTreeMap<String, Vec<String>>,
}

fn read_compiler_options(project: &Project, directory: &str) -> Result<Option<CompilerOptions>> {
    let path = project.root.join(directory).join("tsconfig.json");
    match fs::read_to_string(&path) {
        Ok(contents) => {
            let config: TsConfig =
                jsonc_parser::parse_to_serde_value(&contents, &Default::default())
                    .with_context(|| format!("parse {}", path.display()))?;
            Ok(Some(config.compiler_options))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

impl TsPaths {
    fn resolve(&self, project: &Project, specifier: &str) -> Option<String> {
        let paths = &self.options.paths;
        let matched = paths
            .get(specifier)
            .map(|targets| (targets, ""))
            .or_else(|| {
                paths
                    .iter()
                    .filter_map(|(pattern, targets)| {
                        let (prefix, suffix) = pattern.split_once('*')?;
                        let capture = specifier.strip_prefix(prefix)?.strip_suffix(suffix)?;
                        Some((prefix.len(), targets, capture))
                    })
                    .max_by_key(|(length, _, _)| *length)
                    .map(|(_, targets, capture)| (targets, capture))
            });
        if let Some((targets, capture)) = matched
            && let Some(file) = targets.iter().find_map(|target| {
                normalize(&self.base, &target.replace('*', capture))
                    .and_then(|candidate| resolve_file(project, &candidate))
            })
        {
            return Some(file);
        }
        self.options.base_url.as_ref()?;
        normalize(&self.base, specifier).and_then(|candidate| resolve_file(project, &candidate))
    }
}

fn resolve_file(project: &Project, candidate: &str) -> Option<String> {
    let exists = |path: &str| is_module(Path::new(path)) && project.root.join(path).is_file();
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

fn is_declaration(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

/// Resolves a relative import in a declaration file. Like TypeScript, a
/// `.js` specifier there names a TypeScript source or the `.d.ts` file next
/// to it before the JavaScript file, which doesn't carry the declared types.
fn resolve_declaration_file(project: &Project, candidate: &str) -> Option<String> {
    let substitutes: &[&str] = match candidate.rsplit_once('.') {
        Some((_, "js")) => &["ts", "tsx", "d.ts"],
        Some((_, "mjs")) => &["mts", "d.mts"],
        Some((_, "cjs")) => &["cts", "d.cts"],
        _ => &[],
    };
    if let Some((base, _)) = candidate.rsplit_once('.')
        && let Some(path) = substitutes
            .iter()
            .map(|extension| format!("{base}.{extension}"))
            .find(|path| project.root.join(path).is_file())
    {
        return Some(path);
    }
    resolve_file(project, candidate)
}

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

pub(crate) fn resolve_package_module(
    project: &Project,
    directory: &str,
    manifest: &Manifest,
    subpath: &str,
) -> Option<String> {
    let target = package_target(manifest, subpath)?;
    resolve_file(project, &normalize(directory, &target)?)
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
