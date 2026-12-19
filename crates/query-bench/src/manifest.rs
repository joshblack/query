use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    num::NonZeroUsize,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

/// The projects and workloads to benchmark. Owning a `Manifest` means every
/// name is unique, every workload refers to a known project, and every
/// revision is a full commit SHA.
#[derive(Debug)]
pub struct Manifest {
    pub projects: Vec<Project>,
    pub cases: Vec<Case>,
}

#[derive(Debug)]
pub struct Project {
    pub name: String,
    pub source: Source,
}

#[derive(Debug)]
pub enum Source {
    GitHub { repo: Repo, rev: Rev },
    Generated(Generator),
}

/// A deterministic input for a shape that no pinned project has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generator {
    /// A project with one installed package whose root entrypoint re-exports
    /// thousands of icon modules, like `@mui/icons-material`.
    InstalledIcons,
}

impl Generator {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "installed-icons" => Ok(Self::InstalledIcons),
            _ => bail!("unknown generator {value:?}; expected \"installed-icons\""),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::InstalledIcons => "installed-icons",
        }
    }

    /// Bump when the generated files change, so earlier results and cached
    /// inputs are not compared with the new shape.
    pub fn version(self) -> u32 {
        match self {
            Self::InstalledIcons => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Repo(String);

#[derive(Debug, Clone)]
pub struct Rev(String);

/// One workload at one thread count. Workloads with several `threads` values
/// expand into several cases.
#[derive(Debug)]
pub struct Case {
    pub name: String,
    pub workload: String,
    pub project: usize,
    /// Commands to run in order against the same input, without `query`.
    /// A one-step workload measures a single command; several steps simulate
    /// a session of related queries.
    pub steps: Vec<Vec<String>>,
    pub threads: Threads,
    /// Defined in the ignored local manifest. Results for local cases stay
    /// out of tracked files.
    pub local: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Threads {
    Default,
    Fixed(NonZeroUsize),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    #[serde(default, rename = "project")]
    projects: Vec<RawProject>,
    #[serde(default, rename = "workload")]
    workloads: Vec<RawWorkload>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProject {
    name: String,
    #[serde(default)]
    github: Option<String>,
    #[serde(default)]
    rev: Option<String>,
    #[serde(default)]
    generate: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWorkload {
    name: String,
    project: String,
    #[serde(default)]
    args: Option<Vec<String>>,
    #[serde(default)]
    steps: Option<Vec<Vec<String>>>,
    #[serde(default)]
    threads: Vec<NonZeroUsize>,
    #[serde(skip)]
    local: bool,
}

impl Manifest {
    /// Loads `path` and, if it exists, the ignored local manifest next to it
    /// (`workloads.toml` -> `workloads.local.toml`). Local entries can refer
    /// to projects in either file, and names must be unique across both.
    pub fn load(path: &Path) -> Result<Self> {
        let read = |path: &Path| -> Result<RawManifest> {
            let contents = std::fs::read_to_string(path)
                .with_context(|| format!("read {}", path.display()))?;
            toml::from_str(&contents).with_context(|| format!("parse {}", path.display()))
        };
        let mut raw = read(path)?;
        let local = local_path(path);
        if local.is_file() {
            let local = read(&local)?;
            raw.projects.extend(local.projects);
            raw.workloads
                .extend(local.workloads.into_iter().map(|workload| RawWorkload {
                    local: true,
                    ..workload
                }));
        }
        Self::from_raw(raw)
    }

    #[cfg(test)]
    fn parse(contents: &str) -> Result<Self> {
        Self::from_raw(toml::from_str(contents)?)
    }

    fn from_raw(raw: RawManifest) -> Result<Self> {
        ensure!(!raw.workloads.is_empty(), "expected at least one workload");

        let mut indexes = BTreeMap::new();
        let mut projects = Vec::with_capacity(raw.projects.len());
        for project in raw.projects {
            let name = parse_name(&project.name)?;
            let source = match (project.github, project.rev, project.generate) {
                (Some(github), Some(rev), None) => Source::GitHub {
                    repo: Repo::parse(&github).with_context(|| format!("project {name:?}"))?,
                    rev: Rev::parse(&rev).with_context(|| format!("project {name:?}"))?,
                },
                (None, None, Some(generator)) => Source::Generated(
                    Generator::parse(&generator).with_context(|| format!("project {name:?}"))?,
                ),
                _ => bail!("project {name:?} expected either `github` and `rev`, or `generate`"),
            };
            ensure!(
                indexes.insert(name.clone(), projects.len()).is_none(),
                "duplicate project {name:?}"
            );
            projects.push(Project { name, source });
        }

        let mut workloads = BTreeSet::new();
        let mut cases = Vec::new();
        for workload in raw.workloads {
            let name = parse_name(&workload.name)?;
            ensure!(
                workloads.insert(name.clone()),
                "duplicate workload {name:?}"
            );
            let Some(&project) = indexes.get(&workload.project) else {
                bail!(
                    "workload {name:?} refers to unknown project {:?}",
                    workload.project
                );
            };
            let steps = match (workload.args, workload.steps) {
                (Some(args), None) => vec![args],
                (None, Some(steps)) => {
                    ensure!(
                        !steps.is_empty(),
                        "workload {name:?} expected at least one step"
                    );
                    steps
                }
                _ => bail!("workload {name:?} expected exactly one of `args` or `steps`"),
            };
            ensure!(
                steps.iter().all(|args| !args.is_empty()),
                "workload {name:?} expected at least one argument"
            );

            let threads = if workload.threads.is_empty() {
                vec![Threads::Default]
            } else {
                let unique = workload
                    .threads
                    .iter()
                    .copied()
                    .map(Threads::Fixed)
                    .collect::<BTreeSet<_>>();
                ensure!(
                    unique.len() == workload.threads.len(),
                    "workload {name:?} has duplicate thread counts"
                );
                unique.into_iter().collect()
            };

            for threads in threads {
                cases.push(Case {
                    name: match threads {
                        Threads::Default => name.clone(),
                        Threads::Fixed(count) => format!("{name} (threads={count})"),
                    },
                    workload: name.clone(),
                    project,
                    steps: steps.clone(),
                    threads,
                    local: workload.local,
                });
            }
        }

        Ok(Self { projects, cases })
    }
}

pub fn local_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}.local.{extension}"))
}

fn parse_name(name: &str) -> Result<String> {
    ensure!(
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/')),
        "expected a name using letters, digits, '-', '_', '.', or '/', got {name:?}"
    );
    Ok(name.to_owned())
}

impl Repo {
    fn parse(value: &str) -> Result<Self> {
        let valid = value.split_once('/').is_some_and(|(owner, name)| {
            [owner, name].iter().all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        });
        ensure!(valid, "expected github = \"owner/name\", got {value:?}");
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Rev {
    fn parse(value: &str) -> Result<Self> {
        ensure!(
            value.len() == 40
                && value
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "expected rev to be a full 40-character commit SHA, got {value:?}"
        );
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Threads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => f.write_str("default"),
            Self::Fixed(count) => write!(f, "{count}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "3a87b767beab6427e343327fd8f1e93a6b6f1111";

    fn manifest(workloads: &str) -> Result<Manifest> {
        Manifest::parse(&format!(
            "[[project]]\nname = \"p\"\ngithub = \"o/r\"\nrev = \"{SHA}\"\n{workloads}"
        ))
    }

    #[test]
    fn expands_thread_counts_into_cases() -> Result<()> {
        let manifest = manifest(
            "[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\nthreads = [8, 1]\n",
        )?;
        let names = manifest
            .cases
            .iter()
            .map(|case| case.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["w (threads=1)", "w (threads=8)"]);
        Ok(())
    }

    #[test]
    fn parses_steps_in_order() -> Result<()> {
        let manifest = manifest(
            "[[workload]]\nname = \"w\"\nproject = \"p\"\nsteps = [[\"b\"], [\"a\", \"x\"]]\n",
        )?;
        assert_eq!(manifest.cases[0].steps, [vec!["b"], vec!["a", "x"]]);
        Ok(())
    }

    #[test]
    fn rejects_invalid_workloads() {
        let cases = [
            (
                "[[workload]]\nname = \"w\"\nproject = \"missing\"\nargs = [\"x\"]\n",
                "unknown project",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = []\n",
                "at least one argument",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\n[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"y\"]\n",
                "duplicate workload",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\nthreads = [2, 2]\n",
                "duplicate thread counts",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\nsteps = [[\"y\"]]\n",
                "exactly one of `args` or `steps`",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nsteps = []\n",
                "at least one step",
            ),
            (
                "[[workload]]\nname = \"w\"\nproject = \"p\"\nsteps = [[\"x\"], []]\n",
                "at least one argument",
            ),
        ];
        for (input, expected) in cases {
            let error = format!("{:#}", manifest(input).unwrap_err());
            assert!(error.contains(expected), "{expected:?} not in {error:?}");
        }
    }

    #[test]
    fn merges_the_local_manifest() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("query-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("workloads.toml");
        std::fs::write(
            &path,
            format!(
                "[[project]]\nname = \"p\"\ngithub = \"o/r\"\nrev = \"{SHA}\"\n[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\n"
            ),
        )?;
        std::fs::write(
            local_path(&path),
            "[[workload]]\nname = \"private\"\nproject = \"p\"\nargs = [\"y\"]\n",
        )?;
        let manifest = Manifest::load(&path);
        std::fs::remove_dir_all(&dir)?;
        let local = manifest?
            .cases
            .iter()
            .map(|case| (case.name.clone(), case.local))
            .collect::<Vec<_>>();
        assert_eq!(
            local,
            [("w".to_owned(), false), ("private".to_owned(), true)]
        );
        Ok(())
    }

    #[test]
    fn rejects_abbreviated_revisions() {
        let error = Manifest::parse(
            "[[project]]\nname = \"p\"\ngithub = \"o/r\"\nrev = \"main\"\n[[workload]]\nname = \"w\"\nproject = \"p\"\nargs = [\"x\"]\n",
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("40-character commit SHA"));
    }

    #[test]
    fn parses_generated_projects() -> Result<()> {
        let manifest = Manifest::parse(
            "[[project]]\nname = \"g\"\ngenerate = \"installed-icons\"\n[[workload]]\nname = \"w\"\nproject = \"g\"\nargs = [\"x\"]\n",
        )?;
        assert!(matches!(
            manifest.projects[0].source,
            Source::Generated(Generator::InstalledIcons)
        ));
        for project in [
            format!("github = \"o/r\"\nrev = \"{SHA}\"\ngenerate = \"installed-icons\""),
            "github = \"o/r\"".to_owned(),
        ] {
            let error = Manifest::parse(&format!(
                "[[project]]\nname = \"g\"\n{project}\n[[workload]]\nname = \"w\"\nproject = \"g\"\nargs = [\"x\"]\n"
            ))
            .unwrap_err();
            assert!(format!("{error:#}").contains("either `github` and `rev`, or `generate`"));
        }
        Ok(())
    }
}
