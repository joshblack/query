use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};

use crate::manifest::{Project, Source};

/// Returns the extracted input for `project`, downloading it if needed.
pub fn fetch(cache: &Path, project: &Project) -> Result<PathBuf> {
    let Source::GitHub { repo, rev } = &project.source;
    let id = format!("{}-{}", project.name.replace('/', "-"), rev.as_str());
    let dir = cache.join("inputs").join(&id);
    if dir.is_dir() {
        return Ok(dir);
    }

    let downloads = cache.join("downloads");
    fs::create_dir_all(&downloads)?;
    let archive = downloads.join(format!("{id}.tar.gz"));
    if !archive.is_file() {
        eprintln!(
            "query-bench: downloading {}@{}",
            repo.as_str(),
            rev.as_str()
        );
        let partial = archive.with_extension("gz.part");
        let output = fs::File::create(&partial)?;
        let status = Command::new("gh")
            .args([
                "api",
                &format!("repos/{}/tarball/{}", repo.as_str(), rev.as_str()),
            ])
            .stdout(output)
            .status()
            .context("run gh (is the GitHub CLI installed?)")?;
        ensure!(
            status.success(),
            "gh could not download {}@{}",
            repo.as_str(),
            rev.as_str()
        );
        fs::rename(&partial, &archive)?;
    }

    eprintln!("query-bench: extracting {}", project.name);
    let staging = cache.join("inputs").join(format!("{id}.partial"));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    run(Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&staging)
        .arg("--strip-components=1"))?;
    // Query applies `.gitignore` only inside a Git repository, so an archive
    // needs an empty repository to be scanned like a real checkout.
    run(Command::new("git").args(["init", "--quiet"]).arg(&staging))?;
    fs::rename(&staging, &dir)?;
    fs::remove_file(&archive)?;
    Ok(dir)
}

pub fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("run {command:?}"))?;
    ensure!(status.success(), "{command:?} failed with {status}");
    Ok(())
}
