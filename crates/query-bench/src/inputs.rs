use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};

use crate::manifest::{Generator, Project, Repo, Rev, Source};

/// Returns the prepared input for `project`, downloading or generating it if
/// needed.
pub fn fetch(cache: &Path, project: &Project) -> Result<PathBuf> {
    match &project.source {
        Source::GitHub { repo, rev } => fetch_github(cache, project, repo, rev),
        Source::Generated(generator) => generate(cache, project, *generator),
    }
}

fn generate(cache: &Path, project: &Project, generator: Generator) -> Result<PathBuf> {
    let id = format!(
        "{}-{}-v{}",
        project.name.replace('/', "-"),
        generator.as_str(),
        generator.version()
    );
    let dir = cache.join("inputs").join(&id);
    if dir.is_dir() {
        ensure_diff_revisions(&dir)?;
        return Ok(dir);
    }

    eprintln!("query-bench: generating {}", project.name);
    let staging = cache.join("inputs").join(format!("{id}.partial"));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    match generator {
        Generator::InstalledIcons => installed_icons(&staging)?,
    }
    run_git(&staging, &["init", "--quiet"])?;
    ensure_diff_revisions(&staging)?;
    fs::rename(&staging, &dir)?;
    Ok(dir)
}

/// The number of icons in the generated `@bench/icons` package.
const ICONS: usize = 2000;

/// A project that installs `@bench/icons@1.0.0`, whose root entrypoint
/// re-exports one module per icon, like `@mui/icons-material`.
fn installed_icons(root: &Path) -> Result<()> {
    let package = root.join("node_modules/@bench/icons");
    fs::create_dir_all(package.join("utils"))?;
    fs::write(
        root.join("package.json"),
        "{\n  \"name\": \"bench\",\n  \"private\": true,\n  \"dependencies\": {\n    \"@bench/icons\": \"1.0.0\"\n  }\n}\n",
    )?;
    fs::write(
        package.join("package.json"),
        "{\n  \"name\": \"@bench/icons\",\n  \"version\": \"1.0.0\",\n  \"exports\": {\n    \".\": \"./index.js\",\n    \"./*\": \"./*.js\"\n  }\n}\n",
    )?;
    fs::write(
        package.join("utils/createSvgIcon.js"),
        "export default function createSvgIcon(path, name) {\n  return { path, name }\n}\n",
    )?;
    let mut index = String::new();
    for icon in 0..ICONS {
        let name = format!("Icon{icon:04}");
        index.push_str(&format!(
            "export {{ default as {name} }} from './{name}.js'\n"
        ));
        fs::write(
            package.join(format!("{name}.js")),
            format!(
                "import createSvgIcon from './utils/createSvgIcon.js'\n\nexport default createSvgIcon('M{icon} 0h24v24H0z', '{name}')\n"
            ),
        )?;
    }
    fs::write(package.join("index.js"), index)?;
    Ok(())
}

fn fetch_github(cache: &Path, project: &Project, repo: &Repo, rev: &Rev) -> Result<PathBuf> {
    let id = format!("{}-{}", project.name.replace('/', "-"), rev.as_str());
    let dir = cache.join("inputs").join(&id);
    if dir.is_dir() {
        ensure_diff_revisions(&dir)?;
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
    run_git(&staging, &["init", "--quiet"])?;
    ensure_diff_revisions(&staging)?;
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

fn ensure_diff_revisions(root: &Path) -> Result<()> {
    let head = git_output(root, &["rev-parse", "--verify", "HEAD"])?;
    if !head.status.success() {
        run_git(root, &["add", "--force", "--all"])?;
        run_git(
            root,
            &[
                "-c",
                "user.name=Query Benchmark",
                "-c",
                "user.email=query-bench@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "--quiet",
                "-m",
                "Pinned benchmark input",
            ],
        )?;
    }

    let parent = git_output(root, &["rev-parse", "--verify", "HEAD^"])?;
    if !parent.status.success() {
        run_git(
            root,
            &[
                "-c",
                "user.name=Query Benchmark",
                "-c",
                "user.email=query-bench@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "Stable component diff head",
            ],
        )?;
    }
    Ok(())
}

fn run_git(root: &Path, args: &[&str]) -> Result<()> {
    let output = git_output(root, args)?;
    ensure!(
        output.status.success(),
        "git {args:?} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim_end()
    );
    Ok(())
}

fn git_output(root: &Path, args: &[&str]) -> Result<std::process::Output> {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_NAMESPACE")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_CEILING_DIRECTORIES")
        .env_remove("GIT_DISCOVERY_ACROSS_FILESYSTEM");
    command
        .output()
        .with_context(|| format!("run git {args:?}"))
}
