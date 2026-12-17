//! Opaque, stable IDs for project items.
//!
//! Each part is the xxHash3-64 of a project-relative key, written as 11
//! base64url characters. IDs for items inside a workspace start with the
//! workspace's hash, so a lookup only searches that workspace. Modules in an
//! installed package start with the hash of the package directory instead.

use std::{fmt, str::FromStr};

use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Serialize, Serializer};
use xxhash_rust::xxh3::xxh3_64;

const PART_LEN: usize = 11;

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Part([u8; 8]);

impl Part {
    fn hash(key: &str) -> Self {
        Self(xxh3_64(key.as_bytes()).to_be_bytes())
    }

    fn parse(text: &str) -> Option<Self> {
        if text.len() != PART_LEN {
            return None;
        }
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        Some(Self(bytes.try_into().ok()?))
    }

    fn write(self, out: &mut String) {
        URL_SAFE_NO_PAD.encode_string(self.0, out);
    }
}

/// Marks modules outside every workspace.
const NO_WORKSPACE: Part = Part([0; 8]);

/// Normalizes a project-relative directory so `./a/`, `a/`, and `a` agree,
/// and `""` or `./` is the root (`.`).
pub(crate) fn directory_key(path: &str) -> &str {
    let path = path
        .strip_prefix("./")
        .unwrap_or(path)
        .trim_end_matches('/');
    if path.is_empty() { "." } else { path }
}

fn parse_parts<const N: usize>(text: &str, prefix: &str) -> Option<[Part; N]> {
    let body = text.strip_prefix(prefix)?;
    if body.len() != N * PART_LEN || !body.is_ascii() {
        return None;
    }
    let mut parts = [NO_WORKSPACE; N];
    for (index, part) in parts.iter_mut().enumerate() {
        *part = Part::parse(&body[index * PART_LEN..(index + 1) * PART_LEN])?;
    }
    Some(parts)
}

fn format_parts(prefix: &str, parts: &[Part], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut out = String::with_capacity(prefix.len() + parts.len() * PART_LEN);
    out.push_str(prefix);
    for part in parts {
        part.write(&mut out);
    }
    f.write_str(&out)
}

macro_rules! id_traits {
    ($name:ident, $prefix:literal, $kind:literal, $count:literal, |$value:ident| $parts:expr, |$parsed:ident| $build:expr) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let $value = self;
                format_parts($prefix, &$parts, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }

        impl FromStr for $name {
            type Err = anyhow::Error;

            fn from_str(text: &str) -> Result<Self> {
                let $parsed = parse_parts::<$count>(text, $prefix)
                    .with_context(|| format!("expected a {} ID, got {text:?}", $kind))?;
                Ok($build)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }
    };
}

/// Identifies a workspace by its project-relative directory.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WorkspaceId(Part);

impl WorkspaceId {
    /// The ID of the workspace in `directory`, relative to the project root.
    pub fn from_path(directory: &str) -> Self {
        Self(Part::hash(directory_key(directory)))
    }
}

id_traits!(
    WorkspaceId,
    "w_",
    "workspace",
    1,
    |id| [id.0],
    |parts| Self(parts[0])
);

/// Identifies a module by its owning workspace and project-relative path.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ModuleId {
    workspace: Part,
    path: Part,
}

impl ModuleId {
    /// The ID of the module at `path`. `workspace` is the nearest workspace
    /// that contains it, if any. For a file in an installed package, it is
    /// the package directory, such as `node_modules/@scope/name`.
    pub fn new(workspace: Option<WorkspaceId>, path: &str) -> Self {
        Self {
            workspace: workspace.map_or(NO_WORKSPACE, |workspace| workspace.0),
            path: Part::hash(path),
        }
    }

    /// The workspace that owns this module, if any. For a module in an
    /// installed package, this identifies the package directory instead.
    pub fn workspace(&self) -> Option<WorkspaceId> {
        (self.workspace != NO_WORKSPACE).then_some(WorkspaceId(self.workspace))
    }
}

id_traits!(
    ModuleId,
    "m_",
    "module",
    2,
    |id| [id.workspace, id.path],
    |parts| Self {
        workspace: parts[0],
        path: parts[1],
    }
);

/// Identifies a component by its defining module and local binding.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ComponentId {
    module: ModuleId,
    binding: Part,
}

impl ComponentId {
    pub fn new(module: ModuleId, binding: &str) -> Self {
        Self {
            module,
            binding: Part::hash(binding),
        }
    }

    pub fn module(&self) -> ModuleId {
        self.module
    }

    pub(crate) fn matches_binding(&self, binding: &str) -> bool {
        self.binding == Part::hash(binding)
    }
}

id_traits!(
    ComponentId,
    "c_",
    "component",
    3,
    |id| [id.module.workspace, id.module.path, id.binding],
    |parts| Self {
        module: ModuleId {
            workspace: parts[0],
            path: parts[1],
        },
        binding: parts[2],
    }
);

/// Identifies a public entrypoint by its workspace and subpath (`.` or `./x`).
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct EntrypointId {
    workspace: WorkspaceId,
    subpath: Part,
}

impl EntrypointId {
    pub fn new(workspace: WorkspaceId, subpath: &str) -> Self {
        Self {
            workspace,
            subpath: Part::hash(subpath),
        }
    }

    pub fn workspace(&self) -> WorkspaceId {
        self.workspace
    }

    pub(crate) fn matches_subpath(&self, subpath: &str) -> bool {
        self.subpath == Part::hash(subpath)
    }
}

id_traits!(
    EntrypointId,
    "e_",
    "entrypoint",
    2,
    |id| [id.workspace.0, id.subpath],
    |parts| Self {
        workspace: WorkspaceId(parts[0]),
        subpath: parts[1],
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_other_kinds() -> Result<()> {
        let workspace = WorkspaceId::from_path("packages/a");
        let module = ModuleId::new(Some(workspace), "packages/a/index.ts");
        let component = ComponentId::new(module, "Button");
        let entrypoint = EntrypointId::new(workspace, "./feature");
        let text = module.to_string();
        assert_eq!(text.len(), 2 + 2 * PART_LEN);
        assert_eq!(&text[2..2 + PART_LEN], &workspace.to_string()[2..]);
        assert_eq!(text.parse::<ModuleId>()?, module);
        assert_eq!(component.to_string().parse::<ComponentId>()?, component);
        assert_eq!(component.module(), module);
        assert!(text.parse::<ComponentId>().is_err());
        assert_eq!(entrypoint.to_string().parse::<EntrypointId>()?, entrypoint);
        assert!(text.parse::<EntrypointId>().is_err());
        assert!("w_short".parse::<WorkspaceId>().is_err());
        Ok(())
    }

    #[test]
    fn normalizes_workspace_directories() {
        let root = WorkspaceId::from_path(".");
        assert_eq!(WorkspaceId::from_path(""), root);
        assert_eq!(WorkspaceId::from_path("./"), root);
        assert_eq!(WorkspaceId::from_path("./a/"), WorkspaceId::from_path("a"));
    }
}
