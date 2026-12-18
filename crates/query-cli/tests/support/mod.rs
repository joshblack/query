use std::{fs, path::Path, process::Command};

use anyhow::{Result, ensure};
use tempfile::TempDir;

fn git_local_environment() -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["rev-parse", "--local-env-vars"])
        .output()?;
    ensure!(
        output.status.success(),
        "git rev-parse --local-env-vars failed"
    );
    Ok(std::str::from_utf8(&output.stdout)?
        .lines()
        .map(str::to_owned)
        .collect())
}

fn clear_git_environment(command: &mut Command, names: &[String]) {
    for name in names {
        command.env_remove(name);
    }
}

pub fn isolated_test(name: &str) -> Result<bool> {
    let names = git_local_environment()?;
    if std::env::var_os("QUERY_TEST_GIT_ISOLATED").is_some()
        && names.iter().all(|name| std::env::var_os(name).is_none())
    {
        return Ok(false);
    }
    let mut command = Command::new(std::env::current_exe()?);
    clear_git_environment(&mut command, &names);
    let output = command
        .args(["--exact", name, "--nocapture"])
        .env("QUERY_TEST_GIT_ISOLATED", "1")
        .output()?;
    ensure!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("running 1 test"),
        "isolated test {name} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(true)
}

pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    clear_git_environment(&mut command, &git_local_environment()?);
    let output = command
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
