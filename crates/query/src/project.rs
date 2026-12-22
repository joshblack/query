use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::{BufRead, BufReader},
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use anyhow::{Context, Result, ensure};
use globset::{GlobBuilder, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    ListPage, Pagination,
    id::{ModuleId, WorkspaceId},
};

#[derive(Debug, Serialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    /// Relative to the project root, with `/` separators. `.` is the root.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Deserialize)]
struct WorkspaceName {
    name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceModule {
    pub id: ModuleId,
    /// Relative to the project root, with `/` separators.
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct ModuleSource {
    pub path: String,
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDependency {
    pub name: String,
    pub kind: &'static str,
    pub specifier: String,
    pub workspace_id: Option<WorkspaceId>,
}

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Package {
    pub name: String,
    pub version: String,
}

/// A project rooted at one directory. Workspace and module IDs are opaque.
pub struct Project {
    pub(crate) root: PathBuf,
    snapshot_root: Option<PathBuf>,
    /// Manifests load on first use, so discovery only checks that they exist.
    workspaces: BTreeMap<String, OnceLock<Manifest>>,
    ids: HashMap<WorkspaceId, String>,
    module_paths: Mutex<HashMap<ModuleId, String>>,
}

pub(crate) struct ModuleReader<'a> {
    project: &'a Project,
    #[cfg(target_os = "linux")]
    can_open: bool,
}

impl<'a> ModuleReader<'a> {
    pub(crate) fn new(project: &'a Project) -> Self {
        #[cfg(target_os = "linux")]
        let can_open = {
            use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
            openat2(
                CWD,
                &project.root,
                OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
                ResolveFlags::NO_SYMLINKS,
            )
            .is_ok()
                && Path::new("/proc/self/fd").is_dir()
        };
        Self {
            project,
            #[cfg(target_os = "linux")]
            can_open,
        }
    }

    pub(crate) fn read(&self, path: &str) -> Result<String> {
        #[cfg(target_os = "linux")]
        if let Some(file) = self.read_beneath_root(path) {
            return file;
        }
        self.project.read_module(path)
    }

    /// Reads a resolver candidate, skipping paths that are not confined modules.
    pub(crate) fn read_resolved(&self, path: &str) -> Result<Option<String>> {
        #[cfg(target_os = "linux")]
        if let Some(file) = self.read_beneath_root(path) {
            return file.map(Some);
        }
        let Ok(file) = self.project.module_file(path) else {
            return Ok(None);
        };
        fs::read_to_string(file)
            .map(Some)
            .with_context(|| format!("read {path}"))
    }

    #[cfg(target_os = "linux")]
    fn read_beneath_root(&self, path: &str) -> Option<Result<String>> {
        use std::io::Read;

        let (mut file, capacity) = self.open_beneath_root(path)?;
        Some(
            (|| -> Result<String> {
                let mut source = String::new();
                source.try_reserve(capacity)?;
                file.read_to_string(&mut source)?;
                Ok(source)
            })()
            .with_context(|| format!("read {path}")),
        )
    }

    #[cfg(target_os = "linux")]
    fn open_beneath_root(&self, path: &str) -> Option<(fs::File, usize)> {
        use rustix::{
            fd::AsRawFd,
            fs::{CWD, Mode, OFlags, ResolveFlags, openat2},
        };

        let path = Path::new(path);
        if !self.can_open
            || !is_module(path)
            || !path
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return None;
        }
        // Keep canonicalization for symlinks, unsupported kernels, and errors
        // so those continue to use the normal resolution and diagnostics.
        let fd = openat2(
            CWD,
            self.project.root.join(path),
            OFlags::PATH | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS,
        )
        .ok()?;
        let file = fs::File::from(fd);
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() {
            return None;
        }
        let capacity = usize::try_from(metadata.len()).ok()?;
        // Reopen the verified inode, not the original path, so a replacement
        // cannot redirect the read or cause us to open a special file.
        let readable = fs::File::open(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()?;
        Some((readable, capacity))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Manifest {
    pub(crate) name: Option<String>,
    pub(crate) version: Option<String>,
    workspaces: WorkspacePatterns,
    dependencies: BTreeMap<String, String>,
    dev_dependencies: BTreeMap<String, String>,
    optional_dependencies: BTreeMap<String, String>,
    peer_dependencies: BTreeMap<String, String>,
    /// Kept in declaration order, since yarn uses the first matching entry.
    resolutions: serde_json::Map<String, Value>,
    #[serde(deserialize_with = "crate::entrypoints::deserialize_exports")]
    pub(crate) exports: Option<Value>,
    pub(crate) module: Option<String>,
    pub(crate) main: Option<String>,
}

impl Manifest {
    fn dependency_names(&self) -> HashSet<&str> {
        self.dependencies().map(|(name, _, _)| name).collect()
    }

    fn dependencies(&self) -> impl Iterator<Item = (&str, &'static str, &str)> {
        [
            ("dependencies", &self.dependencies),
            ("devDependencies", &self.dev_dependencies),
            ("optionalDependencies", &self.optional_dependencies),
            ("peerDependencies", &self.peer_dependencies),
        ]
        .into_iter()
        .flat_map(|(kind, declarations)| {
            declarations
                .iter()
                .map(move |(name, specifier)| (name.as_str(), kind, specifier.as_str()))
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum WorkspacePatterns {
    List(Vec<String>),
    Object { packages: Vec<String> },
}

impl Default for WorkspacePatterns {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl WorkspacePatterns {
    fn iter(&self) -> impl Iterator<Item = &str> {
        let patterns = match self {
            Self::List(patterns) | Self::Object { packages: patterns } => patterns,
        };
        patterns.iter().map(String::as_str)
    }
}

#[derive(Deserialize)]
struct PnpmWorkspace {
    #[serde(default)]
    packages: Vec<String>,
}

impl Project {
    /// Discover workspace manifests without scanning source modules.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        Self::open_with_boundary(root.as_ref(), None)
    }

    pub(crate) fn open_confined(
        root: impl AsRef<Path>,
        snapshot_root: impl AsRef<Path>,
    ) -> Result<Self> {
        Self::open_with_boundary(root.as_ref(), Some(snapshot_root.as_ref()))
    }

    fn open_with_boundary(root: &Path, snapshot_root: Option<&Path>) -> Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("resolve project root {}", root.display()))?;
        ensure!(root.is_dir(), "{} is not a directory", root.display());
        let snapshot_root = match snapshot_root {
            Some(snapshot_root) => {
                let snapshot_root = snapshot_root.canonicalize().with_context(|| {
                    format!("resolve snapshot root {}", snapshot_root.display())
                })?;
                ensure!(
                    root.starts_with(&snapshot_root),
                    "project root is outside snapshot root"
                );
                Some(snapshot_root)
            }
            None => None,
        };
        let confined = snapshot_root.is_some();
        let root_manifest: Option<Manifest> = read_optional(&root.join("package.json"), json)?;
        let pnpm: Option<PnpmWorkspace> = read_optional(&root.join("pnpm-workspace.yaml"), yaml)?;
        let mut includes = GlobSetBuilder::new();
        let mut excludes = GlobSetBuilder::new();
        let mut candidates = BTreeSet::new();
        let patterns = root_manifest
            .iter()
            .flat_map(|manifest| manifest.workspaces.iter())
            .chain(
                pnpm.iter()
                    .flat_map(|workspace| workspace.packages.iter().map(String::as_str)),
            );
        let patterns: Vec<_> = patterns
            .map(|pattern| {
                let (pattern, excluded) = match pattern.strip_prefix('!') {
                    Some(pattern) => (pattern, true),
                    None => (pattern, false),
                };
                let pattern = pattern
                    .strip_prefix("./")
                    .unwrap_or(pattern)
                    .trim_end_matches('/');
                (pattern.to_owned(), excluded)
            })
            .collect();
        if confined {
            for (pattern, _) in &patterns {
                ensure!(
                    confined_pattern(pattern),
                    "workspace pattern {pattern:?} escapes project root"
                );
            }
        }
        let patterns = patterns
            .into_iter()
            .map(|(pattern, excluded)| {
                let glob = GlobBuilder::new(&pattern).literal_separator(true).build()?;
                Ok((pattern, excluded, glob))
            })
            .collect::<Result<Vec<_>>>()?;
        for (pattern, excluded, glob) in patterns {
            if excluded {
                excludes.add(glob);
            } else {
                includes.add(glob);
                expand_pattern(&root, &pattern, &mut candidates, confined)?;
            }
        }
        let includes = includes.build()?;
        let excludes = excludes.build()?;
        let mut workspaces = BTreeMap::new();
        if let Some(manifest) = root_manifest {
            workspaces.insert(String::from("."), OnceLock::from(manifest));
        }
        for directory in candidates {
            let path = Path::new(&directory);
            let manifest = root.join(path).join("package.json");
            if includes.is_match(path)
                && !excludes.is_match(path)
                && (!confined
                    || (is_within_root(&root, &root.join(path))?
                        && is_within_root(&root, &manifest)?))
                && manifest.is_file()
            {
                workspaces.insert(directory, OnceLock::new());
            }
        }
        let ids = workspaces
            .keys()
            .map(|path| (WorkspaceId::from_path(path), path.clone()))
            .collect();
        Ok(Self {
            root,
            snapshot_root,
            workspaces,
            ids,
            module_paths: Mutex::default(),
        })
    }

    pub fn list_workspaces(&self, pagination: Pagination) -> Result<ListPage<Workspace>> {
        if pagination != Pagination::default() || self.workspaces.len() < 64 {
            return pagination.try_collect(self.workspaces());
        }
        let paths: Vec<_> = self.workspaces.keys().collect();
        let rows: Vec<_> = paths
            .into_par_iter()
            .map(|path| self.workspace_row(path))
            .collect();
        pagination.try_collect(rows.into_iter())
    }

    /// Iterates in path order, reading manifests only for the rows consumed.
    pub fn workspaces(&self) -> impl ExactSizeIterator<Item = Result<Workspace>> + '_ {
        self.workspaces.keys().map(|path| self.workspace_row(path))
    }

    /// Selects a workspace by ID, project-relative path, or unique manifest name.
    /// IDs and paths take precedence over names.
    pub fn lookup_workspace(&self, selector: &str) -> Result<Workspace> {
        if let Ok(id) = selector.parse() {
            let path = self
                .ids
                .get(&id)
                .with_context(|| format!("unknown workspace {id}"))?;
            return self.workspace_row(path);
        }
        if let Some(path) = normalize(".", selector)
            && self.workspaces.contains_key(&path)
        {
            return self.workspace_row(&path);
        }
        let mut matched = None;
        for workspace in self.list_workspaces(Pagination::default())?.rows {
            if workspace.name.as_deref() != Some(selector) {
                continue;
            }
            if let Some(previous) = &matched {
                let previous: &Workspace = previous;
                anyhow::bail!(
                    "ambiguous workspace name {selector:?}: {:?} and {:?}; use a path or ID",
                    previous.path,
                    workspace.path
                );
            }
            matched = Some(workspace);
        }
        matched.with_context(|| format!("unknown workspace {selector:?}"))
    }

    fn workspace_row(&self, path: &str) -> Result<Workspace> {
        let name = match self.workspaces[path].get() {
            Some(manifest) => manifest.name.clone(),
            None => {
                let file = self.root.join(path).join("package.json");
                let metadata: WorkspaceName = read_optional(&file, json)?
                    .with_context(|| format!("missing {}", file.display()))?;
                metadata.name
            }
        };
        Ok(Workspace {
            id: WorkspaceId::from_path(path),
            path: path.to_owned(),
            name,
        })
    }

    pub fn list_workspace_modules(
        &self,
        workspace: &WorkspaceId,
        pagination: Pagination,
    ) -> Result<ListPage<WorkspaceModule>> {
        let files = self.workspace_module_files(workspace)?;
        Ok(
            pagination.collect(files.into_iter().map(|path| WorkspaceModule {
                id: ModuleId::new(Some(*workspace), &path),
                path,
            })),
        )
    }

    /// Source modules owned by a workspace, excluding nested workspaces' files.
    pub(crate) fn workspace_module_files(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<BTreeSet<String>> {
        let (directory, _) = self.workspace(workspace)?;
        Ok(self
            .module_files(directory)?
            .into_iter()
            .filter(|file| self.owner(file) == Some(directory))
            .collect())
    }

    /// The nearest workspace directory that contains `file`.
    fn owner(&self, file: &str) -> Option<&str> {
        Path::new(file)
            .ancestors()
            .skip(1)
            .map(|ancestor| ancestor.to_str().filter(|s| !s.is_empty()).unwrap_or("."))
            .find_map(|ancestor| {
                self.workspaces
                    .get_key_value(ancestor)
                    .map(|(path, _)| path.as_str())
            })
    }

    pub(crate) fn module_id(&self, file: &str) -> ModuleId {
        let package = package_directory(file);
        let owner = package.as_deref().or_else(|| self.owner(file));
        ModuleId::new(owner.map(WorkspaceId::from_path), file)
    }

    /// Identifies an existing JS or TS file given its project-relative path.
    pub fn module_id_for_path(&self, path: &str) -> Result<ModuleId> {
        let path = normalize(".", path).with_context(|| format!("invalid module path {path:?}"))?;
        self.module_file(&path)?;
        Ok(self.remember_module(path))
    }

    /// Reads the source and project-relative path of a module.
    pub fn module_source(&self, module: &ModuleId) -> Result<ModuleSource> {
        let path = self.module_path(module)?;
        let source = self.read_module(&path)?;
        Ok(ModuleSource { path, source })
    }

    pub(crate) fn remember_module(&self, path: String) -> ModuleId {
        let id = self.module_id(&path);
        self.module_paths.lock().unwrap().insert(id, path);
        id
    }

    pub(crate) fn module_path(&self, module: &ModuleId) -> Result<String> {
        if let Some(path) = self.module_paths.lock().unwrap().get(module).cloned() {
            return Ok(path);
        }
        let workspace = module.workspace();
        let owner = workspace.map(|workspace| self.ids.get(&workspace).map(String::as_str));
        if let (Some(workspace), Some(None)) = (workspace, owner) {
            // Modules in installed packages use the package directory as
            // their workspace, which source discovery never visits.
            let directory = self
                .installed_package_directory(workspace)?
                .with_context(|| format!("unknown module {module}"))?;
            let discovered: HashMap<_, _> = self
                .export_target_files(&directory)?
                .into_iter()
                .map(|file| (self.module_id(&file), file))
                .collect();
            let result = discovered
                .get(module)
                .cloned()
                .with_context(|| format!("unknown module {module}"));
            self.module_paths.lock().unwrap().extend(discovered);
            return result;
        }
        let owner = owner.flatten();
        let directory = owner.unwrap_or(".");
        let mut discovered: HashMap<_, _> = self
            .module_files(directory)?
            .into_iter()
            .filter(|file| self.owner(file) == owner)
            .map(|file| (ModuleId::new(workspace, &file), file))
            .collect();
        // Entrypoints may identify modules hidden by ignore rules.
        if !discovered.contains_key(module)
            && let Some(file) = self
                .export_target_files(directory)?
                .into_iter()
                .find(|file| self.module_id(file) == *module)
        {
            discovered.insert(*module, file);
        }
        let result = discovered
            .get(module)
            .cloned()
            .with_context(|| format!("unknown module {module}"));
        self.module_paths.lock().unwrap().extend(discovered);
        result
    }

    /// Finds the `node_modules` package directory, under the root or a
    /// workspace, whose path hashes to `id`. Packages in pnpm's isolated
    /// store (`node_modules/.pnpm/<entry>/node_modules`) and its shared hoist
    /// directory (`node_modules/.pnpm/node_modules`) are searched after the
    /// linked tree, since dependencies of installed packages resolve from
    /// their real paths there.
    fn installed_package_directory(&self, id: WorkspaceId) -> Result<Option<String>> {
        let mut pending: Vec<_> = self
            .workspaces
            .keys()
            .map(String::as_str)
            .chain(["."])
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|directory| normalize(directory, "node_modules"))
            .collect();
        let mut stores = Vec::new();
        while let Some(modules) = pending.pop().or_else(|| stores.pop()) {
            for child in children(&self.root, &modules, false)? {
                if child.name == ".pnpm" && !child.symlink {
                    let store = join(&modules, &child.name);
                    for entry in children(&self.root, &store, false)? {
                        stores.push(join(&join(&store, &entry.name), "node_modules"));
                    }
                    // `children` skips `node_modules`, so pnpm's shared hoist
                    // directory is added explicitly.
                    stores.push(join(&store, "node_modules"));
                }
                if child.name.starts_with('.') {
                    continue;
                }
                let path = join(&modules, &child.name);
                let packages = if child.name.starts_with('@') {
                    children(&self.root, &path, false)?
                        .into_iter()
                        .map(|package| (join(&path, &package.name), package.symlink))
                        .collect()
                } else {
                    vec![(path, child.symlink)]
                };
                for (package, symlink) in packages {
                    if WorkspaceId::from_path(&package) == id {
                        return Ok(Some(package));
                    }
                    // Linked packages can point back into the project, so
                    // only nested installs in real directories are searched.
                    if !symlink {
                        pending.push(join(&package, "node_modules"));
                    }
                }
            }
        }
        Ok(None)
    }

    pub(crate) fn module_file(&self, path: &str) -> Result<PathBuf> {
        let file = self
            .root
            .join(path)
            .canonicalize()
            .with_context(|| format!("resolve {path}"))?;
        ensure!(
            file.starts_with(&self.root),
            "{path} is outside the project"
        );
        ensure!(
            is_module(Path::new(path)) && file.is_file(),
            "{path} is not a module"
        );
        Ok(file)
    }

    pub(crate) fn read_module(&self, path: &str) -> Result<String> {
        fs::read_to_string(self.module_file(path)?).with_context(|| format!("read {path}"))
    }

    pub(crate) fn module_files(&self, directory: &str) -> Result<BTreeSet<String>> {
        self.walk_modules(directory, true)
    }

    pub(crate) fn stylesheet_files(&self, directory: &str) -> Result<BTreeSet<String>> {
        self.walk_files(directory, true, |path| {
            matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("css" | "scss")
            )
        })
    }

    /// Package `exports` can point at build output that ignore files hide from
    /// source discovery, so expanding them uses no ignore rules.
    pub(crate) fn export_target_files(&self, directory: &str) -> Result<BTreeSet<String>> {
        self.walk_modules(directory, false)
    }

    fn walk_modules(&self, directory: &str, ignore_rules: bool) -> Result<BTreeSet<String>> {
        self.walk_files(directory, ignore_rules, is_module)
    }

    fn walk_files(
        &self,
        directory: &str,
        ignore_rules: bool,
        accept: fn(&Path) -> bool,
    ) -> Result<BTreeSet<String>> {
        let target = self.root.join(directory);
        let snapshot_root = self.snapshot_root.as_deref().filter(|_| ignore_rules);
        let mut builder = WalkBuilder::new(snapshot_root.unwrap_or(&target));
        builder.standard_filters(ignore_rules);
        if snapshot_root.is_some() {
            // Walk from the snapshot root to load committed ancestor rules only.
            builder
                .parents(false)
                .git_global(false)
                .git_exclude(false)
                .require_git(false);
        }
        let scope = snapshot_root.filter(|root| *root != target).map(|_| target);
        let walker = builder
            .filter_entry(move |entry| {
                let path = entry.path();
                let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
                if let Some(scope) = &scope
                    && !path.starts_with(scope)
                {
                    return is_dir && scope.starts_with(path);
                }
                if is_dir {
                    return !matches!(entry.file_name().to_str(), Some("node_modules" | ".git"));
                }
                accept(path)
            })
            .build();
        let mut files = BTreeSet::new();
        for entry in walker {
            let entry = entry?;
            if entry.file_type().is_some_and(|kind| kind.is_file()) {
                files.insert(relative_id_path(entry.path().strip_prefix(&self.root)?)?);
            }
        }
        Ok(files)
    }

    pub fn list_workspace_dependencies(
        &self,
        workspace: &WorkspaceId,
        pagination: Pagination,
    ) -> Result<ListPage<WorkspaceDependency>> {
        let (path, manifest) = self.workspace(workspace)?;
        let lockfile = self.lockfile(&manifest.dependency_names())?;
        let mut rows = Vec::new();
        for (name, kind, specifier) in manifest.dependencies() {
            let resolution =
                lockfile.resolve(path, manifest.name.as_deref(), name, kind, specifier);
            rows.push(WorkspaceDependency {
                name: name.into(),
                kind,
                specifier: specifier.into(),
                workspace_id: self
                    .linked_workspace(path, name, specifier, resolution)?
                    .map(WorkspaceId::from_path),
            });
        }
        rows.sort_by(|a, b| (&a.name, a.kind).cmp(&(&b.name, b.kind)));
        Ok(pagination.collect(rows.into_iter()))
    }

    pub fn list_packages(&self, pagination: Pagination) -> Result<ListPage<Package>> {
        let mut names = HashSet::new();
        for workspace in self.manifests() {
            names.extend(workspace?.1.dependency_names());
        }
        let lockfile = self.lockfile(&names)?;
        let mut packages = BTreeSet::new();
        for workspace in self.manifests() {
            let (path, manifest) = workspace?;
            for package in self.packages(path, manifest, &lockfile, None) {
                packages.insert(package?);
            }
        }
        Ok(pagination.collect(packages.into_iter()))
    }

    pub fn list_workspace_packages(
        &self,
        workspace: &WorkspaceId,
        pagination: Pagination,
    ) -> Result<ListPage<Package>> {
        let (path, manifest) = self.workspace(workspace)?;
        let lockfile = self.lockfile(&manifest.dependency_names())?;
        let packages = self
            .packages(path, manifest, &lockfile, None)
            .collect::<Result<BTreeSet<_>>>()?;
        Ok(pagination.collect(packages.into_iter()))
    }

    pub(crate) fn workspace(&self, workspace: &WorkspaceId) -> Result<(&str, &Manifest)> {
        let path = self
            .ids
            .get(workspace)
            .with_context(|| format!("unknown workspace {workspace}"))?;
        Ok((path, self.manifest(path)?))
    }

    fn manifest(&self, path: &str) -> Result<&Manifest> {
        let slot = &self.workspaces[path];
        if let Some(manifest) = slot.get() {
            return Ok(manifest);
        }
        let file = self.root.join(path).join("package.json");
        let manifest =
            read_optional(&file, json)?.with_context(|| format!("missing {}", file.display()))?;
        Ok(slot.get_or_init(|| manifest))
    }

    pub(crate) fn manifests(&self) -> impl Iterator<Item = Result<(&str, &Manifest)>> {
        self.workspaces
            .keys()
            .map(|path| Ok((path.as_str(), self.manifest(path)?)))
    }

    pub(crate) fn declaring_workspaces(
        &self,
        name: &str,
        version: &str,
    ) -> Result<BTreeSet<String>> {
        let lockfile = self.lockfile(&HashSet::from([name]))?;
        let mut workspaces = BTreeSet::new();
        for workspace in self.manifests() {
            let (path, manifest) = workspace?;
            for package in self.packages(path, manifest, &lockfile, Some(name)) {
                let package = package?;
                if package.name == name && package.version == version {
                    workspaces.insert(path.to_owned());
                    break;
                }
            }
        }
        Ok(workspaces)
    }

    fn packages<'a>(
        &'a self,
        path: &'a str,
        manifest: &'a Manifest,
        lockfile: &'a Lockfile,
        selected: Option<&'a str>,
    ) -> impl Iterator<Item = Result<Package>> + 'a {
        manifest
            .dependencies()
            .filter(move |(name, _, _)| selected.is_none_or(|selected| *name == selected))
            .filter_map(move |(name, kind, specifier)| {
                (|| {
                    let resolution =
                        lockfile.resolve(path, manifest.name.as_deref(), name, kind, specifier);
                    if matches!(resolution, Resolution::Link(_)) || is_local(specifier) {
                        return Ok(None);
                    }
                    let version = match resolution {
                        Resolution::Version(version) => version.to_owned(),
                        Resolution::Missing
                            if matches!(lockfile, Lockfile::Yarn(yarn) if !yarn.berry) =>
                        {
                            self.unlocked_workspace_version(name, specifier, true)?
                                .unwrap_or_else(|| specifier.to_owned())
                        }
                        _ => specifier.to_owned(),
                    };
                    Ok(Some(Package {
                        name: name.into(),
                        version,
                    }))
                })()
                .transpose()
            })
    }

    fn linked_workspace(
        &self,
        path: &str,
        name: &str,
        specifier: &str,
        resolution: Resolution<'_>,
    ) -> Result<Option<&str>> {
        let target = match resolution {
            Resolution::Link(Link::Root(target)) => normalize(".", target),
            Resolution::Link(Link::Relative(target)) => normalize(path, target),
            _ => specifier
                .strip_prefix("link:")
                .and_then(|target| normalize(path, target)),
        };
        let known = |target: &str| {
            self.workspaces
                .get_key_value(target)
                .map(|(path, _)| path.as_str())
        };
        if let Some(target) = target {
            return Ok(known(&target));
        }
        let Some(protocol) = specifier.strip_prefix("workspace:") else {
            return Ok(None);
        };
        if protocol.starts_with("./") || protocol.starts_with("../") {
            return Ok(normalize(path, protocol).and_then(|target| known(&target)));
        }
        let target_name = protocol.rsplit_once('@').map_or(name, |(alias, _)| alias);
        Ok(self.workspace_named(target_name)?.map(|(path, _)| path))
    }

    /// The workspace directories that contain `file`, nearest first.
    pub(crate) fn owners<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        Path::new(file)
            .ancestors()
            .skip(1)
            .map(|ancestor| ancestor.to_str().filter(|s| !s.is_empty()).unwrap_or("."))
            .filter_map(|ancestor| {
                self.workspaces
                    .get_key_value(ancestor)
                    .map(|(path, _)| path.as_str())
            })
    }

    /// The version of each dependency that `include` accepts, by declaring
    /// workspace. Versions match [`Project::list_packages`], and a dependency
    /// that links to a workspace has that workspace's manifest version.
    pub(crate) fn dependency_versions(
        &self,
        include: impl Fn(&str) -> bool,
    ) -> Result<HashMap<String, HashMap<String, String>>> {
        let mut names = HashSet::new();
        for workspace in self.manifests() {
            names.extend(
                workspace?
                    .1
                    .dependency_names()
                    .into_iter()
                    .filter(|name| include(name)),
            );
        }
        let lockfile = self.lockfile(&names)?;
        let mut versions = HashMap::new();
        for workspace in self.manifests() {
            let (path, manifest) = workspace?;
            let mut declared = HashMap::new();
            for (name, kind, specifier) in manifest.dependencies() {
                if !include(name) || declared.contains_key(name) {
                    continue;
                }
                let resolution =
                    lockfile.resolve(path, manifest.name.as_deref(), name, kind, specifier);
                let version = if matches!(resolution, Resolution::Link(_)) || is_local(specifier) {
                    match self.linked_workspace(path, name, specifier, resolution)? {
                        Some(target) => self.manifest(target)?.version.clone(),
                        None => None,
                    }
                } else if let Resolution::Version(version) = resolution {
                    Some(version.to_owned())
                } else if let Some(version) = self.unlocked_workspace_version(
                    name,
                    specifier,
                    matches!(&lockfile, Lockfile::Yarn(yarn) if !yarn.berry),
                )? {
                    Some(version)
                } else {
                    Some(specifier.to_owned())
                };
                if let Some(version) = version {
                    declared.insert(name.to_owned(), version);
                }
            }
            if !declared.is_empty() {
                versions.insert(path.to_owned(), declared);
            }
        }
        Ok(versions)
    }

    /// The manifest version of the workspace named `name`, for a dependency
    /// that the lockfile does not resolve. Package managers link a workspace
    /// whose version satisfies the declared range, such as `*`, so its
    /// version is a better answer than the range. A range that the workspace
    /// does not satisfy, or an alias (`npm:other@1`), refers to another copy.
    fn unlocked_workspace_version(
        &self,
        name: &str,
        specifier: &str,
        yarn_v1: bool,
    ) -> Result<Option<String>> {
        let Some(version) = self
            .workspace_named(name)?
            .and_then(|(_, manifest)| manifest.version.clone())
        else {
            return Ok(None);
        };
        let range = specifier.trim();
        let satisfied = (!yarn_v1 && matches!(range, "" | "*"))
            || nodejs_semver::Range::parse(if yarn_v1 && range.is_empty() {
                "*"
            } else {
                range
            })
            .ok()
            .zip(nodejs_semver::Version::parse(&version).ok())
            .is_some_and(|(range, version)| range.satisfies(&version));
        Ok(satisfied.then_some(version))
    }

    /// The workspace whose manifest declares `name`.
    pub(crate) fn workspace_named(&self, name: &str) -> Result<Option<(&str, &Manifest)>> {
        for workspace in self.manifests() {
            let (path, manifest) = workspace?;
            if manifest.name.as_deref() == Some(name) {
                return Ok(Some((path, manifest)));
            }
        }
        Ok(None)
    }

    /// The discovered workspace that an installed package directory links to.
    pub(crate) fn installed_workspace(&self, package: &str) -> Result<Option<(&str, &Manifest)>> {
        let Ok(target) = self.root.join(package).canonicalize() else {
            return Ok(None);
        };
        let Ok(relative) = target.strip_prefix(&self.root) else {
            return Ok(None);
        };
        let relative = relative_id_path(relative)?;
        let key = if relative.is_empty() { "." } else { &relative };
        match self.workspaces.get_key_value(key) {
            Some((path, _)) => Ok(Some((path, self.manifest(path)?))),
            None => Ok(None),
        }
    }

    /// Reads the manifest in a project-relative directory outside discovery,
    /// such as an installed package.
    pub(crate) fn read_manifest(&self, directory: &str) -> Result<Manifest> {
        let file = self.root.join(directory).join("package.json");
        read_optional(&file, json)?.with_context(|| format!("missing {}", file.display()))
    }

    /// Reads the project's lockfile. A yarn lockfile only keeps entries for
    /// `names`, since large monorepo lockfiles are mostly transitive packages.
    fn lockfile(&self, names: &HashSet<&str>) -> Result<Lockfile> {
        let pnpm = read_optional(&self.root.join("pnpm-lock.yaml"), PnpmLockfile::parse)?;
        if let Some(pnpm) = pnpm {
            return Ok(Lockfile::Pnpm(pnpm));
        }
        let npm = read_optional(&self.root.join("package-lock.json"), json)?;
        if let Some(npm) = npm {
            return Ok(Lockfile::Npm(npm));
        }
        let path = self.root.join("yarn.lock");
        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Lockfile::None);
            }
            Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        };
        let mut yarn = YarnLockfile::parse(BufReader::new(file), |name| names.contains(name))
            .with_context(|| format!("parse {}", path.display()))?;
        if let Some(root) = read_optional(&self.root.join("package.json"), json::<Manifest>)? {
            yarn.apply_root(root, |name| names.contains(name));
        }
        Ok(Lockfile::Yarn(yarn))
    }
}

/// Adds directories that may match `pattern`. Each wildcard segment lists one
/// directory, so discovery does not walk subtrees the pattern cannot reach.
fn expand_pattern(
    root: &Path,
    pattern: &str,
    candidates: &mut BTreeSet<String>,
    confined: bool,
) -> Result<()> {
    let mut directories = vec![String::new()];
    for segment in pattern.split('/').filter(|segment| !segment.is_empty()) {
        let mut next = Vec::new();
        if segment == "**" || segment.contains(['{', '[', '\\']) {
            // These can match any depth or span separators; the full glob filters later.
            for directory in &directories {
                descendants(root, directory, &mut next, confined)?;
            }
            candidates.extend(next);
            return Ok(());
        }
        if segment.contains(['*', '?']) {
            let matcher = GlobBuilder::new(segment)
                .literal_separator(true)
                .build()?
                .compile_matcher();
            for directory in &directories {
                for child in children(root, directory, confined)? {
                    if !child.name.starts_with('.') && matcher.is_match(&child.name) {
                        next.push(join(directory, &child.name));
                    }
                }
            }
        } else {
            for directory in &directories {
                let child = join(directory, segment);
                let path = root.join(&child);
                if (!confined || is_within_root(root, &path)?) && path.is_dir() {
                    next.push(child);
                }
            }
        }
        directories = next;
    }
    candidates.extend(
        directories
            .into_iter()
            .filter(|directory| !directory.is_empty()),
    );
    Ok(())
}

fn confined_pattern(pattern: &str) -> bool {
    Path::new(pattern)
        .components()
        .all(|component| matches!(component, Component::CurDir | Component::Normal(_)))
}

fn is_within_root(root: &Path, path: &Path) -> Result<bool> {
    match path.canonicalize() {
        Ok(path) => Ok(path.starts_with(root)),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error).with_context(|| format!("resolve {}", path.display())),
    }
}

struct Child {
    name: String,
    symlink: bool,
}

fn children(root: &Path, directory: &str, confined: bool) -> Result<Vec<Child>> {
    let path = root.join(directory);
    if confined && !is_within_root(root, &path)? {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(&path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if confined && kind.is_symlink() && !is_within_root(root, &entry.path())? {
            continue;
        }
        let is_dir = kind.is_dir() || (kind.is_symlink() && entry.path().is_dir());
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if is_dir && name != "node_modules" {
            names.push(Child {
                name,
                symlink: kind.is_symlink(),
            });
        }
    }
    Ok(names)
}

fn descendants(root: &Path, directory: &str, out: &mut Vec<String>, confined: bool) -> Result<()> {
    if !directory.is_empty() {
        out.push(directory.to_owned());
    }
    for child in children(root, directory, confined)? {
        if child.name.starts_with('.') {
            continue;
        }
        let path = join(directory, &child.name);
        // Following directory symlinks during recursion can loop forever, so
        // a symlink can match a pattern but is never searched.
        if child.symlink {
            out.push(path);
        } else {
            descendants(root, &path, out, confined)?;
        }
    }
    Ok(())
}

fn join(directory: &str, child: &str) -> String {
    if directory.is_empty() {
        child.to_owned()
    } else {
        format!("{directory}/{child}")
    }
}

/// Declarations that point at code in this project instead of the registry.
fn is_local(specifier: &str) -> bool {
    specifier.starts_with("workspace:") || specifier.starts_with("link:")
}

/// The innermost installed package directory that contains `file`, such as
/// `node_modules/@scope/name`.
fn package_directory(file: &str) -> Option<String> {
    let parts: Vec<_> = file.split('/').collect();
    let index = parts.iter().rposition(|part| *part == "node_modules")?;
    let length = if parts.get(index + 1)?.starts_with('@') {
        3
    } else {
        2
    };
    (parts.len() > index + length).then(|| parts[..index + length].join("/"))
}

pub(crate) fn is_module(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("js" | "jsx" | "cjs" | "mjs" | "ts" | "tsx" | "cts" | "mts")
    )
}

pub(crate) fn relative_id_path(path: &Path) -> Result<String> {
    Ok(path
        .iter()
        .map(|part| part.to_str().context("project path is not UTF-8"))
        .collect::<Result<Vec<_>>>()?
        .join("/"))
}

pub(crate) fn normalize(directory: &str, target: &str) -> Option<String> {
    if target.starts_with('/') || target.contains(['\\', ':', '#']) {
        return None;
    }
    let mut parts = Vec::new();
    for part in directory.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

fn read_optional<T>(path: &Path, parse: impl FnOnce(&str) -> Result<T>) -> Result<Option<T>> {
    match fs::read_to_string(path) {
        Ok(source) => parse(&source)
            .map(Some)
            .with_context(|| format!("parse {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

fn json<T: DeserializeOwned>(source: &str) -> Result<T> {
    Ok(serde_json::from_str(source)?)
}

fn yaml<T: DeserializeOwned>(source: &str) -> Result<T> {
    Ok(serde_yaml_ng::from_str(source)?)
}

enum Lockfile {
    None,
    Npm(NpmLockfile),
    Pnpm(PnpmLockfile),
    Yarn(YarnLockfile),
}

#[derive(Deserialize)]
struct NpmLockfile {
    #[serde(default)]
    packages: BTreeMap<String, NpmPackage>,
}

#[derive(Deserialize)]
struct NpmPackage {
    version: Option<String>,
    resolved: Option<String>,
    #[serde(default)]
    link: bool,
}

#[derive(Deserialize)]
struct PnpmLockfile {
    #[serde(default)]
    importers: BTreeMap<String, PnpmImporter>,
}

impl PnpmLockfile {
    fn parse(source: &str) -> Result<Self> {
        let mut documents = serde_yaml_ng::Deserializer::from_str(source);
        let first = documents.next().context("missing pnpm lockfile document")?;
        // The optional first document records config dependencies and pnpm
        // itself. Only the last document describes the project's dependencies.
        if let Some(project) = documents.next() {
            serde::de::IgnoredAny::deserialize(first)?;
            let lockfile = Self::deserialize(project)?;
            ensure!(
                documents.next().is_none(),
                "expected at most two pnpm lockfile documents"
            );
            Ok(lockfile)
        } else {
            Ok(Self::deserialize(first)?)
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PnpmImporter {
    dependencies: BTreeMap<String, PnpmDependency>,
    dev_dependencies: BTreeMap<String, PnpmDependency>,
    optional_dependencies: BTreeMap<String, PnpmDependency>,
    peer_dependencies: BTreeMap<String, PnpmDependency>,
}

impl PnpmImporter {
    fn dependency(&self, name: &str, kind: &str) -> Option<&PnpmDependency> {
        let dependencies = match kind {
            "dependencies" => &self.dependencies,
            "devDependencies" => &self.dev_dependencies,
            "optionalDependencies" => &self.optional_dependencies,
            "peerDependencies" => &self.peer_dependencies,
            _ => return None,
        };
        dependencies.get(name)
    }
}

#[derive(Deserialize)]
struct PnpmDependency {
    version: String,
}

/// Maps each yarn descriptor, such as `react@^19.0.0` (v1) or
/// `react@npm:^19.0.0` (berry), to the package it resolves to.
struct YarnLockfile {
    descriptors: HashMap<String, usize>,
    packages: Vec<YarnPackage>,
    workspace_names: HashMap<String, String>,
    /// Root manifest `resolutions`, which change the descriptor a dependency
    /// is locked under.
    overrides: Vec<YarnOverride>,
    /// The root workspace's package name, which berry uses for its locator.
    root: String,
    /// Berry rewrites descriptors for overrides and binds relative ones to a
    /// workspace; yarn v1 keeps the declared descriptor.
    berry: bool,
}

/// A root `resolutions` entry such as `mod`, `mod@^1.0.0`, or `app/mod`.
struct YarnOverride {
    /// The dependent package name, for `from/name` patterns.
    from: Option<String>,
    /// The dependent package range, for `from@range/name` patterns.
    from_range: Option<String>,
    name: String,
    range: Option<String>,
    reference: String,
}

impl YarnOverride {
    /// Parses a pattern with the `[from[@range]/]name[@range]` grammar yarn
    /// uses. Glob patterns such as `**/name` are not valid and are skipped.
    fn parse(pattern: &str, reference: &str) -> Option<Self> {
        let (first, rest) = specifier(pattern)?;
        let (from, (name, range)) = match rest.strip_prefix('/') {
            Some(rest) => {
                let (descriptor, rest) = specifier(rest)?;
                if !rest.is_empty() {
                    return None;
                }
                (Some(first), descriptor)
            }
            None if rest.is_empty() => (None, first),
            None => return None,
        };
        let (from, from_range) = from.unzip();
        Some(Self {
            from: from.map(str::to_owned),
            from_range: from_range.flatten().map(str::to_owned),
            name: name.to_owned(),
            range: range.map(str::to_owned),
            reference: reference.to_owned(),
        })
    }

    fn applies(&self, dependent: Option<(&str, &str)>, name: &str, specifier: &str) -> bool {
        if self.name != name {
            return false;
        }
        if let Some(range) = &self.range
            && normalize_range(range) != normalize_range(specifier)
        {
            return false;
        }
        let Some(from) = &self.from else {
            return true;
        };
        dependent.is_some_and(|(dependent, path)| {
            dependent == from
                && self
                    .from_range
                    .as_ref()
                    .is_none_or(|range| *range == format!("workspace:{path}"))
        })
    }
}

#[derive(Default)]
struct YarnPackage {
    version: String,
    /// The root-relative directory of a berry `workspace:` resolution.
    workspace: Option<String>,
}

impl YarnLockfile {
    /// Reads yarn v1 and berry lockfiles line by line. Both write one entry
    /// per unindented key and its fields with a two-space indent, so this
    /// avoids building a YAML tree for large berry lockfiles.
    fn parse(source: impl BufRead, wanted: impl Fn(&str) -> bool) -> Result<Self> {
        let mut lockfile = Self {
            descriptors: HashMap::new(),
            packages: Vec::new(),
            workspace_names: HashMap::new(),
            overrides: Vec::new(),
            // Berry's name for an unnamed root workspace.
            root: "root-workspace-0b6124".to_owned(),
            berry: false,
        };
        let mut entry = false;
        let mut workspace_entry = false;
        let mut berry = false;
        for line in source.lines() {
            let line = line?;
            let line = line.as_str();
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            if !line.starts_with(' ') {
                let key = line
                    .strip_suffix(':')
                    .with_context(|| format!("expected a yarn lockfile entry, found {line:?}"))?;
                let index = lockfile.packages.len();
                entry = false;
                workspace_entry = false;
                berry |= key == "__metadata";
                for descriptor in descriptors(key, berry) {
                    let name = descriptor_name(descriptor);
                    workspace_entry |= berry
                        && name.is_some_and(|name| {
                            descriptor[name.len()..].starts_with("@workspace:")
                        });
                    if name.is_some_and(&wanted) {
                        lockfile.descriptors.insert(descriptor.to_owned(), index);
                        entry = true;
                    }
                }
                if entry {
                    lockfile.packages.push(YarnPackage::default());
                }
                continue;
            }
            if !entry && !workspace_entry {
                continue;
            }
            // Entry fields use two spaces; nested fields, such as an entry's
            // dependencies, use more.
            let Some(field) = line
                .strip_prefix("  ")
                .filter(|field| !field.starts_with(' '))
            else {
                continue;
            };
            let (name, value) = match field.split_once(": ") {
                Some((name, value)) => (name, value),
                None => field.split_once(' ').unwrap_or((field, "")),
            };
            let value = unquote(value.trim());
            if workspace_entry
                && name == "resolution"
                && let Some((workspace, path)) = value.split_once("@workspace:")
            {
                lockfile
                    .workspace_names
                    .insert(path.to_owned(), workspace.to_owned());
            }
            let Some(package) = lockfile.packages.last_mut().filter(|_| entry) else {
                continue;
            };
            match name {
                "version" => value.clone_into(&mut package.version),
                "resolution" => {
                    package.workspace = value
                        .split_once("@workspace:")
                        .map(|(_, path)| path.to_owned());
                }
                _ => {}
            }
        }
        lockfile.berry = berry;
        Ok(lockfile)
    }

    /// Reads the root workspace name and `resolutions` for `wanted` packages.
    /// Yarn v1 locks the declared descriptor even when a `resolutions` entry
    /// applies, and skips them for root dependencies, so only berry uses them.
    fn apply_root(&mut self, root: Manifest, wanted: impl Fn(&str) -> bool) {
        if !self.berry {
            return;
        }
        if let Some(name) = root.name {
            self.root = name;
        }
        self.overrides = root
            .resolutions
            .iter()
            .filter_map(|(pattern, reference)| YarnOverride::parse(pattern, reference.as_str()?))
            .filter(|resolution| wanted(&resolution.name))
            .collect();
    }

    /// Finds the package for a dependency declared by `dependent`, a
    /// workspace's package name and path.
    fn package(
        &self,
        path: &str,
        dependent: Option<&str>,
        name: &str,
        specifier: &str,
    ) -> Option<&YarnPackage> {
        let workspace = if path == "." {
            Some(
                self.workspace_names
                    .get(path)
                    .map_or(self.root.as_str(), String::as_str),
            )
        } else {
            dependent.or_else(|| self.workspace_names.get(path).map(String::as_str))
        };
        // Berry locks an overridden dependency under the override's range,
        // bound to the root workspace.
        let overridden = self
            .overrides
            .iter()
            .find(|resolution| {
                resolution.applies(
                    dependent.map(|dependent| (dependent, path)),
                    name,
                    specifier,
                )
            })
            .map(|resolution| {
                (
                    resolution.reference.as_str(),
                    Some((
                        self.workspace_names
                            .get(".")
                            .map_or(self.root.as_str(), String::as_str),
                        ".",
                    )),
                )
            });
        overridden
            .into_iter()
            .chain([(specifier, workspace.map(|workspace| (workspace, path)))])
            .find_map(|(specifier, locator)| {
                self.descriptors
                    .get(&format!("{name}@{specifier}"))
                    // Berry writes registry ranges with an explicit `npm:`
                    // protocol.
                    .or_else(|| self.descriptors.get(&format!("{name}@npm:{specifier}")))
                    .or_else(|| {
                        let range = bind_range(specifier, locator?)?;
                        self.descriptors.get(&format!("{name}@{range}"))
                    })
            })
            .map(|&index| &self.packages[index])
            .filter(|package| !package.version.is_empty() || package.workspace.is_some())
    }
}

/// Berry binds `file:`, `patch:`, `portal:` and `link:` ranges, including bare
/// relative paths, to the workspace that declares them, such as
/// `file:./mod.tgz::locator=root%40workspace%3A.`.
fn bind_range(range: &str, (workspace, path): (&str, &str)) -> Option<String> {
    let range = if ["file:", "patch:", "portal:", "link:"]
        .iter()
        .any(|prefix| range.starts_with(prefix))
    {
        range.to_owned()
    } else if ["./", "../", "/"]
        .iter()
        .any(|prefix| range.starts_with(prefix))
    {
        format!("file:{range}")
    } else {
        return None;
    };
    let locator = encode_component(&format!("{workspace}@workspace:{path}"));
    Some(format!("{range}::locator={locator}"))
}

/// Percent-encodes like JavaScript's `encodeURIComponent`, which berry uses
/// for range parameters.
fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Splits a lockfile key into descriptors. Yarn v1 quotes each descriptor
/// that needs it, so a quoted descriptor may contain commas, such as a
/// tarball URL. Berry quotes the whole key and joins descriptors with `, `.
fn descriptors(key: &str, berry: bool) -> Vec<&str> {
    let mut descriptors = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (index, character) in key.char_indices() {
        match character {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                descriptors.push(&key[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    descriptors.push(&key[start..]);
    descriptors
        .into_iter()
        .map(|descriptor| unquote(descriptor.trim()))
        .flat_map(|descriptor| {
            let parts: Vec<&str> = if berry {
                descriptor.split(", ").collect()
            } else {
                vec![descriptor]
            };
            parts
        })
        .collect()
}

/// Reads one `name[@range]` specifier of a resolution pattern and returns
/// the rest of the pattern.
fn specifier(pattern: &str) -> Option<((&str, Option<&str>), &str)> {
    let name_end = if let Some(scoped) = pattern.strip_prefix('@') {
        let slash = scoped.find('/')? + 2;
        slash
            + pattern[slash..]
                .find(['/', '@'])
                .unwrap_or(pattern.len() - slash)
    } else {
        pattern.find(['/', '@']).unwrap_or(pattern.len())
    };
    let name = &pattern[..name_end];
    if name.is_empty() || name.ends_with('/') || name.contains('*') {
        return None;
    }
    let rest = &pattern[name_end..];
    let Some(range) = rest.strip_prefix('@') else {
        return Some(((name, None), rest));
    };
    let range_end = range.find('/').unwrap_or(range.len());
    if range_end == 0 {
        return None;
    }
    Some(((name, Some(&range[..range_end])), &range[range_end..]))
}

/// Adds the `npm:` protocol yarn gives registry ranges and tags.
fn normalize_range(range: &str) -> std::borrow::Cow<'_, str> {
    let path = ["./", "../", "/", "~/"]
        .iter()
        .any(|prefix| range.starts_with(prefix));
    if path || range.contains(':') {
        range.into()
    } else {
        format!("npm:{range}").into()
    }
}

/// The package name in a descriptor such as `@scope/name@npm:^1.0.0`.
fn descriptor_name(descriptor: &str) -> Option<&str> {
    let at = descriptor.get(1..)?.find('@')? + 1;
    Some(&descriptor[..at])
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value)
}

enum Link<'a> {
    Root(&'a str),
    Relative(&'a str),
}

enum Resolution<'a> {
    Missing,
    Link(Link<'a>),
    Version(&'a str),
}

impl Lockfile {
    /// Resolves a dependency of the workspace at `path`. `dependent` is the
    /// workspace's package name, which yarn `resolutions` may match.
    fn resolve(
        &self,
        path: &str,
        dependent: Option<&str>,
        name: &str,
        kind: &str,
        specifier: &str,
    ) -> Resolution<'_> {
        match self {
            Self::None => Resolution::Missing,
            Self::Yarn(lockfile) => match lockfile.package(path, dependent, name, specifier) {
                Some(YarnPackage {
                    workspace: Some(target),
                    ..
                }) => Resolution::Link(Link::Root(target)),
                Some(package) => Resolution::Version(&package.version),
                None => Resolution::Missing,
            },
            Self::Npm(lockfile) => {
                let path = if path == "." { "" } else { path };
                let mut directory = path;
                loop {
                    let key = if directory.is_empty() {
                        format!("node_modules/{name}")
                    } else {
                        format!("{directory}/node_modules/{name}")
                    };
                    if let Some(package) = lockfile.packages.get(&key) {
                        return if package.link {
                            package
                                .resolved
                                .as_deref()
                                .map_or(Resolution::Missing, |target| {
                                    Resolution::Link(Link::Root(target))
                                })
                        } else {
                            package
                                .version
                                .as_deref()
                                .map_or(Resolution::Missing, Resolution::Version)
                        };
                    }

                    if directory.is_empty() {
                        return Resolution::Missing;
                    }
                    directory = directory.rsplit_once('/').map_or("", |(parent, _)| parent);
                }
            }
            Self::Pnpm(lockfile) => {
                let version = lockfile
                    .importers
                    .get(path)
                    .and_then(|importer| importer.dependency(name, kind))
                    .map(|dependency| dependency.version.as_str());
                match version {
                    Some(version) => match version.strip_prefix("link:") {
                        Some(target) => Resolution::Link(Link::Relative(target)),
                        None => Resolution::Version(version.split('(').next().unwrap_or(version)),
                    },
                    None => Resolution::Missing,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn module_reader_preserves_symlink_boundaries() -> Result<()> {
        use std::{os::unix::fs::symlink, time::SystemTime};

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let fixture = std::env::temp_dir().join(format!(
            "query-module-reader-{}-{}",
            std::process::id(),
            SystemTime::UNIX_EPOCH.elapsed()?.as_nanos()
        ));
        fs::create_dir(&fixture)?;
        let fixture = Fixture(fixture);
        let root = fixture.0.join("project");
        fs::create_dir(&root)?;
        fs::write(root.join("module.ts"), "export const value = 1;")?;
        fs::write(fixture.0.join("outside.ts"), "export const value = 2;")?;
        symlink("module.ts", root.join("alias.ts"))?;
        symlink("../outside.ts", root.join("outside.ts"))?;
        let project = Project::open(root)?;
        let reader = ModuleReader::new(&project);

        assert_eq!(reader.read("module.ts")?, "export const value = 1;");
        assert_eq!(reader.read("alias.ts")?, "export const value = 1;");
        assert_eq!(
            reader.read("outside.ts").unwrap_err().to_string(),
            "outside.ts is outside the project"
        );
        fs::rename(&project.root, fixture.0.join("old-project"))?;
        symlink(&fixture.0, &project.root)?;
        assert_eq!(
            reader.read("outside.ts").unwrap_err().to_string(),
            "outside.ts is outside the project"
        );
        Ok(())
    }

    #[test]
    fn confined_open_rejects_escaping_workspace_patterns_without_changing_open() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let project_root = directory.path().join("project");
        let sibling = directory.path().join("sibling");
        fs::create_dir_all(project_root.join("packages/inside"))?;
        fs::create_dir_all(&sibling)?;
        fs::write(
            project_root.join("package.json"),
            r#"{"workspaces":["packages/*","../sibling"]}"#,
        )?;
        fs::write(project_root.join("packages/inside/package.json"), "{}")?;
        fs::write(sibling.join("package.json"), "{}")?;

        let project = Project::open(&project_root)?;
        let paths = project
            .workspaces()
            .map(|workspace| workspace.map(|workspace| workspace.path))
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(paths, [".", "../sibling", "packages/inside"]);

        let error = match Project::open_confined(&project_root, &project_root) {
            Ok(_) => anyhow::bail!("confined open accepted an escaping workspace pattern"),
            Err(error) => error,
        };
        assert!(
            error
                .to_string()
                .contains("workspace pattern \"../sibling\" escapes project root")
        );
        Ok(())
    }

    #[test]
    fn multi_document_pnpm_lockfile_uses_project_dependencies() -> Result<()> {
        let source = "\
---
lockfileVersion: '9.0'
importers:
  .:
    configDependencies: {}
    packageManagerDependencies:
      pnpm: {specifier: 12.26.0, version: 12.26.0}
---
lockfileVersion: '9.0'
importers:
  .:
    dependencies:
      react: {specifier: ^19.0.0, version: 19.2.0}
      shared: {specifier: 'workspace:*', version: 'link:packages/shared'}
";
        let lockfile = Lockfile::Pnpm(PnpmLockfile::parse(source)?);
        assert!(matches!(
            lockfile.resolve(".", None, "react", "dependencies", "^19.0.0"),
            Resolution::Version("19.2.0")
        ));
        assert!(matches!(
            lockfile.resolve(".", None, "shared", "dependencies", "workspace:*"),
            Resolution::Link(Link::Relative("packages/shared"))
        ));
        assert!(matches!(
            lockfile.resolve(".", None, "pnpm", "dependencies", "12.26.0"),
            Resolution::Missing
        ));
        assert!(PnpmLockfile::parse(&format!("{source}---\n{{}}\n")).is_err());
        Ok(())
    }

    #[test]
    fn yarn_v1_scoped_queries_leave_unneeded_manifests_unread() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"]}"#,
        )?;
        for workspace in ["app", "empty", "broken"] {
            fs::create_dir_all(root.join("packages").join(workspace))?;
        }
        fs::write(
            root.join("packages/app/package.json"),
            r#"{"name":"app","dependencies":{"mod":"^1.0.0"}}"#,
        )?;
        fs::write(root.join("packages/empty/package.json"), "{}")?;
        fs::write(root.join("packages/broken/package.json"), "{")?;
        fs::write(
            root.join("yarn.lock"),
            "# yarn lockfile v1\nmod@^1.0.0:\n  version \"1.2.3\"\n",
        )?;
        let project = Project::open(root)?;

        for (path, expected) in [
            (
                "packages/app",
                vec![Package {
                    name: "mod".into(),
                    version: "1.2.3".into(),
                }],
            ),
            ("packages/empty", vec![]),
        ] {
            let workspace = WorkspaceId::from_path(path);
            let packages = project.list_workspace_packages(&workspace, Pagination::default())?;
            assert_eq!(packages.rows, expected);
            let dependencies =
                project.list_workspace_dependencies(&workspace, Pagination::default())?;
            assert_eq!(dependencies.rows.len(), expected.len());
            assert!(
                dependencies
                    .rows
                    .iter()
                    .all(|row| row.workspace_id.is_none())
            );
        }
        assert!(project.workspaces["packages/broken"].get().is_none());
        Ok(())
    }

    #[test]
    fn yarn_v1_scoped_packages_load_workspace_versions_when_unresolved() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"]}"#,
        )?;
        for workspace in ["app", "shared"] {
            fs::create_dir_all(root.join("packages").join(workspace))?;
        }
        fs::write(
            root.join("packages/app/package.json"),
            r#"{"name":"app","dependencies":{"shared":"^1.0.0"}}"#,
        )?;
        fs::write(root.join("packages/shared/package.json"), "{")?;
        fs::write(root.join("yarn.lock"), "# yarn lockfile v1\n")?;
        let workspace = WorkspaceId::from_path("packages/app");
        let project = Project::open(root)?;
        assert_eq!(
            project
                .list_workspace_dependencies(&workspace, Pagination::default())?
                .rows
                .len(),
            1
        );
        assert!(
            project
                .list_workspace_packages(&workspace, Pagination::default())
                .is_err()
        );

        fs::write(
            root.join("packages/shared/package.json"),
            r#"{"name":"shared","version":"1.2.3"}"#,
        )?;
        let packages = project.list_workspace_packages(&workspace, Pagination::default())?;
        assert_eq!(
            packages.rows,
            [Package {
                name: "shared".into(),
                version: "1.2.3".into(),
            }]
        );
        Ok(())
    }

    #[test]
    fn yarn_v1_selected_packages_skip_unrelated_workspace_fallbacks() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"]}"#,
        )?;
        for workspace in ["app", "broken"] {
            fs::create_dir_all(root.join("packages").join(workspace))?;
        }
        fs::write(
            root.join("packages/app/package.json"),
            r#"{"dependencies":{"unrelated":"^1.0.0","target":"^2.0.0"}}"#,
        )?;
        fs::write(root.join("packages/broken/package.json"), "{")?;
        fs::write(
            root.join("yarn.lock"),
            "# yarn lockfile v1\nunrelated@^1.0.0:\n  version \"1.1.0\"\ntarget@^2.0.0:\n  version \"2.2.0\"\n",
        )?;
        let project = Project::open(root)?;
        let manifest = project.manifest("packages/app")?;
        let lockfile = project.lockfile(&HashSet::from(["target"]))?;
        let selected = project
            .packages("packages/app", manifest, &lockfile, Some("target"))
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(
            selected,
            [Package {
                name: "target".into(),
                version: "2.2.0".into(),
            }]
        );
        assert!(project.workspaces["packages/broken"].get().is_none());
        assert!(
            project
                .packages("packages/app", manifest, &lockfile, None)
                .collect::<Result<Vec<_>>>()
                .is_err()
        );

        fs::write(
            root.join("packages/broken/package.json"),
            r#"{"name":"unrelated","version":"1.0.0"}"#,
        )?;
        assert_eq!(
            project.declaring_workspaces("target", "2.2.0")?,
            BTreeSet::from(["packages/app".to_owned()])
        );
        let packages = project.list_workspace_packages(
            &WorkspaceId::from_path("packages/app"),
            Pagination::default(),
        )?;
        assert_eq!(
            packages.rows,
            [
                Package {
                    name: "target".into(),
                    version: "2.2.0".into(),
                },
                Package {
                    name: "unrelated".into(),
                    version: "1.1.0".into(),
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn yarn_v1_workspace_fallback_requires_semver_compatible_ranges() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        fs::write(
            root.join("package.json"),
            r#"{"workspaces":["packages/*"]}"#,
        )?;
        for workspace in ["app", "stable", "prerelease", "invalid"] {
            fs::create_dir_all(root.join("packages").join(workspace))?;
        }
        fs::write(
            root.join("packages/app/package.json"),
            r#"{"dependencies":{"stable":"*","prerelease":"*","invalid":"*"}}"#,
        )?;
        fs::write(
            root.join("packages/stable/package.json"),
            r#"{"name":"stable","version":"1.2.3"}"#,
        )?;
        fs::write(
            root.join("packages/prerelease/package.json"),
            r#"{"name":"prerelease","version":"1.2.3-beta.1"}"#,
        )?;
        fs::write(
            root.join("packages/invalid/package.json"),
            r#"{"name":"invalid","version":"not-a-version"}"#,
        )?;
        fs::write(root.join("yarn.lock"), "# yarn lockfile v1\n")?;
        let project = Project::open(root)?;

        for range in ["", "*"] {
            assert_eq!(
                project.unlocked_workspace_version("stable", range, true)?,
                Some("1.2.3".to_owned())
            );
            assert_eq!(
                project.unlocked_workspace_version("prerelease", range, true)?,
                None
            );
            assert_eq!(
                project.unlocked_workspace_version("invalid", range, true)?,
                None
            );
        }
        assert_eq!(
            project.unlocked_workspace_version("prerelease", "^1.2.3-beta.1", true)?,
            Some("1.2.3-beta.1".to_owned())
        );
        let packages = project.list_workspace_packages(
            &WorkspaceId::from_path("packages/app"),
            Pagination::default(),
        )?;
        assert_eq!(
            packages.rows,
            [
                Package {
                    name: "invalid".into(),
                    version: "*".into(),
                },
                Package {
                    name: "prerelease".into(),
                    version: "*".into(),
                },
                Package {
                    name: "stable".into(),
                    version: "1.2.3".into(),
                },
            ]
        );
        let versions = project.dependency_versions(|_| true)?;
        assert_eq!(versions["packages/app"]["stable"], "1.2.3");
        assert_eq!(versions["packages/app"]["prerelease"], "*");
        assert_eq!(versions["packages/app"]["invalid"], "*");
        Ok(())
    }

    #[test]
    fn yarn_v1_lockfile_resolves_each_descriptor() -> Result<()> {
        let source = r#"# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# yarn lockfile v1


"@primer/react@^37.0.0", "@primer/react@^37.1.0":
  version "37.2.0"
  resolved "https://registry.yarnpkg.com/@primer/react/-/react-37.2.0.tgz"
  dependencies:
    version "^1.0.0"

react@^19.0.0:
  version "19.2.0"
"#;
        let lockfile = Lockfile::Yarn(YarnLockfile::parse(source.as_bytes(), |_| true)?);
        for range in ["^37.0.0", "^37.1.0"] {
            assert!(matches!(
                lockfile.resolve(".", None, "@primer/react", "dependencies", range),
                Resolution::Version("37.2.0")
            ));
        }
        assert!(matches!(
            lockfile.resolve(".", None, "react", "dependencies", "^19.0.0"),
            Resolution::Version("19.2.0")
        ));
        assert!(matches!(
            lockfile.resolve(".", None, "react", "dependencies", "^18.0.0"),
            Resolution::Missing
        ));
        Ok(())
    }

    #[test]
    fn yarn_berry_lockfile_resolves_ranges_and_workspaces() -> Result<()> {
        let source = r#"# This file is generated by running "yarn install" inside your project.
# Manual changes might be lost - proceed with caution!

__metadata:
  version: 8
  cacheKey: 10c0

"@primer/react@npm:^37.0.0, @primer/react@npm:^37.1.0":
  version: 37.3.0
  resolution: "@primer/react@npm:37.3.0"
  languageName: node
  linkType: hard

"shared@workspace:^, shared@workspace:packages/shared":
  version: 0.0.0-use.local
  resolution: "shared@workspace:packages/shared"
  languageName: unknown
  linkType: soft
"#;
        let lockfile = Lockfile::Yarn(YarnLockfile::parse(source.as_bytes(), |_| true)?);
        for range in ["^37.0.0", "^37.1.0", "npm:^37.0.0"] {
            assert!(matches!(
                lockfile.resolve(".", None, "@primer/react", "dependencies", range),
                Resolution::Version("37.3.0")
            ));
        }
        assert!(matches!(
            lockfile.resolve(
                "packages/app",
                None,
                "shared",
                "dependencies",
                "workspace:^"
            ),
            Resolution::Link(Link::Root("packages/shared"))
        ));
        Ok(())
    }

    #[test]
    fn yarn_lockfile_keys_keep_commas_inside_quoted_descriptors() {
        assert_eq!(
            descriptors(r#""a@https://x.test/a.tgz?t=1,2", a@^1.0.0"#, false),
            ["a@https://x.test/a.tgz?t=1,2", "a@^1.0.0"]
        );
        assert_eq!(
            descriptors(r#""a@npm:^1.0.0, a@npm:^1.1.0""#, true),
            ["a@npm:^1.0.0", "a@npm:^1.1.0"]
        );
        assert_eq!(
            descriptors(r#""a@https://x.test/a.tgz?t=1,2, a@npm:^1.0.0""#, true),
            ["a@https://x.test/a.tgz?t=1,2", "a@npm:^1.0.0"]
        );
    }

    #[test]
    fn yarn_resolutions_match_berry_patterns() {
        let applies = |pattern: &str, dependent, name, specifier| {
            YarnOverride::parse(pattern, "1.0.0")
                .is_some_and(|resolution| resolution.applies(dependent, name, specifier))
        };
        assert!(applies("@scope/mod", None, "@scope/mod", "^1.0.0"));
        assert!(applies(
            "@scope/mod@^1.0.0",
            None,
            "@scope/mod",
            "npm:^1.0.0"
        ));
        assert!(!applies("@scope/mod@^2.0.0", None, "@scope/mod", "^1.0.0"));
        assert!(applies(
            "@scope/app/mod",
            Some(("@scope/app", "app")),
            "mod",
            "^1.0.0"
        ));
        assert!(!applies(
            "@scope/app/mod",
            Some(("other", "other")),
            "mod",
            "^1.0.0"
        ));
        assert!(!applies("@scope/app/mod", None, "mod", "^1.0.0"));
        assert!(applies(
            "root@workspace:./mod",
            Some(("root", ".")),
            "mod",
            "^1.0.0"
        ));
        assert!(YarnOverride::parse("**/mod", "1.0.0").is_none());
    }

    #[test]
    fn yarn_v1_lockfile_ignores_root_resolutions() -> Result<()> {
        let source = r#"# yarn lockfile v1


mod@2.0.0:
  version "2.0.0"

mod@^1.0.0:
  version "1.5.0"
"#;
        let mut yarn = YarnLockfile::parse(source.as_bytes(), |_| true)?;
        yarn.apply_root(
            serde_json::from_str(r#"{"resolutions":{"mod":"2.0.0"}}"#)?,
            |_| true,
        );
        assert!(matches!(
            Lockfile::Yarn(yarn).resolve(".", None, "mod", "dependencies", "^1.0.0"),
            Resolution::Version("1.5.0")
        ));
        Ok(())
    }

    #[test]
    fn yarn_berry_lockfile_resolves_bound_patch_ranges() -> Result<()> {
        let source = r#"__metadata:
  version: 8

"mod@patch:mod@npm%3A1.0.0#./mod.patch::locator=root%40workspace%3A.":
  version: 1.0.0

"other@patch:other@npm%3A2.0.0#./other.patch::locator=root%40workspace%3A.":
  version: 2.0.0
"#;
        let mut yarn = YarnLockfile::parse(source.as_bytes(), |_| true)?;
        yarn.apply_root(
            serde_json::from_str(
                r#"{"name":"root","resolutions":{"other":"patch:other@npm%3A2.0.0#./other.patch"}}"#,
            )?,
            |_| true,
        );
        let lockfile = Lockfile::Yarn(yarn);
        assert!(matches!(
            lockfile.resolve(
                ".",
                Some("root"),
                "mod",
                "dependencies",
                "patch:mod@npm%3A1.0.0#./mod.patch"
            ),
            Resolution::Version("1.0.0")
        ));
        assert!(matches!(
            lockfile.resolve(
                "packages/app",
                Some("app"),
                "other",
                "dependencies",
                "^2.0.0"
            ),
            Resolution::Version("2.0.0")
        ));
        Ok(())
    }

    #[test]
    fn yarn_resolutions_use_the_first_match_in_declaration_order() -> Result<()> {
        let source = r#"__metadata:
  version: 8

"mod@npm:1.2.0":
  version: 1.2.0

"mod@npm:2.0.0":
  version: 2.0.0
"#;
        let mut yarn = YarnLockfile::parse(source.as_bytes(), |_| true)?;
        yarn.apply_root(
            serde_json::from_str(r#"{"resolutions":{"mod@^1.0.0":"1.2.0","mod":"2.0.0"}}"#)?,
            |_| true,
        );
        let lockfile = Lockfile::Yarn(yarn);
        assert!(matches!(
            lockfile.resolve(".", None, "mod", "dependencies", "^1.0.0"),
            Resolution::Version("1.2.0")
        ));
        assert!(matches!(
            lockfile.resolve(".", None, "mod", "dependencies", "^3.0.0"),
            Resolution::Version("2.0.0")
        ));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn confined_open_does_not_follow_external_workspace_symlinks() -> Result<()> {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir()?;
        let project_root = directory.path().join("project");
        let outside = directory.path().join("outside");
        fs::create_dir_all(&project_root)?;
        fs::create_dir_all(outside.join("nested"))?;
        fs::write(outside.join("nested/package.json"), "{}")?;
        fs::write(
            project_root.join("package.json"),
            r#"{"workspaces":["link/*"]}"#,
        )?;
        symlink(&outside, project_root.join("link"))?;

        let project = Project::open_confined(&project_root, &project_root)?;
        let paths = project
            .workspaces()
            .map(|workspace| workspace.map(|workspace| workspace.path))
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(paths, ["."]);
        Ok(())
    }
}
