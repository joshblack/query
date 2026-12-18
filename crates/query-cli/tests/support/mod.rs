use std::{fs, path::Path, process::Command};

use anyhow::{Result, ensure};
use tempfile::TempDir;

pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Query Test",
            "-c",
            "user.email=query@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.hooksPath=.git/query-test-hooks",
        ])
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

fn copy(source: &Path, destination: &Path) -> Result<()> {
    for entry in source.read_dir()? {
        let entry = entry?;
        let path = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&path)?;
            copy(&entry.path(), &path)?;
        } else {
            fs::copy(entry.path(), path)?;
        }
    }
    Ok(())
}

pub fn git_fixture(fixture: &Path) -> Result<TempDir> {
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    git(root, &["init", "-b", "main"])?;
    copy(&fixture.join("base"), root)?;
    git(root, &["add", "--all"])?;
    git(root, &["commit", "-m", "Base fixture"])?;
    git(root, &["checkout", "-b", "topic"])?;
    git(root, &["rm", "-r", "--", "."])?;
    copy(&fixture.join("head"), root)?;
    git(root, &["add", "--all"])?;
    git(root, &["commit", "-m", "Head fixture"])?;
    Ok(repo)
}
