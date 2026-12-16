use std::{
    fs,
    io::BufRead,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

use crate::inputs::run;

pub const DEFAULT_BASELINE: &str = "HEAD";

pub struct Binary {
    pub label: String,
    pub path: PathBuf,
}

/// Builds the Query CLI from the working copy, including uncommitted changes.
pub fn candidate(repo: &Path) -> Result<Binary> {
    let head = head(repo)?;
    Ok(Binary {
        label: format!("working copy (on {})", &head[..12]),
        path: build(repo, repo, None)?,
    })
}

/// The commit the working copy is based on. In a jj checkout this is `@-`.
pub fn head(repo: &Path) -> Result<String> {
    git(repo, &["rev-parse", "HEAD"])
}

/// Builds the Query CLI at `rev`. Builds are cached by commit.
pub fn baseline(repo: &Path, cache: &Path, rev: &str) -> Result<Binary> {
    let sha = git(
        repo,
        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
    )
    .with_context(|| format!("resolve baseline {rev:?}"))?;
    let label = format!("{rev} ({})", &sha[..12]);
    let dir = cache.join("builds").join(&sha);
    let path = dir.join("query");
    if path.is_file() {
        return Ok(Binary { label, path });
    }

    eprintln!("query-bench: building baseline {label}");
    let source = dir.join("src");
    if source.exists() {
        fs::remove_dir_all(&source)?;
    }
    fs::create_dir_all(&source)?;
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", &sha])
        .current_dir(repo)
        .stdout(Stdio::piped())
        .spawn()
        .context("run git archive")?;
    let stdout = archive.stdout.take().context("capture git archive")?;
    run(Command::new("tar")
        .args(["-xf", "-", "-C"])
        .arg(&source)
        .stdin(stdout))?;
    ensure!(archive.wait()?.success(), "git archive {sha} failed");

    let built = build(repo, &source, Some(&cache.join("builds/target")))?;
    fs::copy(&built, &path)?;
    fs::remove_dir_all(&source)?;
    Ok(Binary { label, path })
}

/// Builds `workspace` with Cargo started from `repo`, so both binaries use the
/// same toolchain and the baseline's own `mise.toml` is never loaded.
fn build(repo: &Path, workspace: &Path, target_dir: Option<&Path>) -> Result<PathBuf> {
    let mut command = Command::new("cargo");
    command
        .args([
            "build",
            "--profile",
            "benchmark",
            "--package",
            "query-cli",
            "--bin",
            "query",
            "--quiet",
            "--message-format=json-render-diagnostics",
        ])
        .arg("--manifest-path")
        .arg(workspace.join("Cargo.toml"))
        .current_dir(repo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    if let Some(dir) = target_dir {
        command.arg("--target-dir").arg(dir);
    }
    let mut child = command.spawn().context("run cargo build")?;
    let stdout = child.stdout.take().context("capture cargo output")?;

    #[derive(Deserialize)]
    struct Message {
        reason: String,
        target: Option<Target>,
        executable: Option<PathBuf>,
    }
    #[derive(Deserialize)]
    struct Target {
        name: String,
    }

    let mut executable = None;
    for line in std::io::BufReader::new(stdout).lines() {
        let Ok(message) = serde_json::from_str::<Message>(&line?) else {
            continue;
        };
        if message.reason == "compiler-artifact"
            && message.target.is_some_and(|target| target.name == "query")
        {
            executable = message.executable.or(executable);
        }
    }
    let status = child.wait()?;
    ensure!(
        status.success(),
        "cargo build failed in {}",
        workspace.display()
    );
    match executable {
        Some(path) => Ok(path),
        None => bail!("cargo build did not report a query executable"),
    }
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .stdin(Stdio::null())
        .output()
        .context("run git")?;
    ensure!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
