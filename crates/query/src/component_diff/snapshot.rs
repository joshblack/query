use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Component, Path},
    process::{Command, Stdio},
    str,
};

use anyhow::{Context, Result, bail, ensure};

pub(super) fn tempdir() -> io::Result<tempfile::TempDir> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
    }
    #[cfg(not(unix))]
    {
        tempfile::tempdir()
    }
}

fn git(repo: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .env("GIT_NO_LAZY_FETCH", "1")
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
}

fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = git(repo).args(args).output().context("run Git")?;
    ensure!(
        output.status.success(),
        "git {} failed ({}): {}",
        args[0],
        output.status,
        String::from_utf8_lossy(&output.stderr).trim_end()
    );
    Ok(output.stdout)
}

pub(super) fn git_text(repo: &Path, args: &[&str]) -> Result<String> {
    let mut text = String::from_utf8(git_bytes(repo, args)?)?;
    ensure!(text.pop() == Some('\n'), "expected a line from Git");
    Ok(text)
}

pub(super) fn default_base(repo: &Path) -> Result<String> {
    let remote = "refs/remotes/origin/main";
    let status = git(repo)
        .args(["show-ref", "--verify", "--quiet", remote])
        .status()
        .context("look up origin/main")?;
    match status.code() {
        Some(0) => Ok(remote.into()),
        Some(1) => Ok("refs/heads/main".into()),
        _ => bail!("look up origin/main: git show-ref failed ({status})"),
    }
}

pub(super) fn commit(repo: &Path, revision: &str) -> Result<String> {
    git_text(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ],
    )
    .with_context(|| format!("resolve Git commit {revision:?}"))
}

pub(super) fn materialize(
    repo: &Path,
    revision: &str,
    scope: &Path,
    destination: &Path,
) -> Result<()> {
    let segments = scope
        .components()
        .filter_map(|component| match component {
            Component::CurDir => None,
            Component::Normal(name) => Some(
                name.to_str()
                    .context("project root is not valid UTF-8")
                    .map(str::to_owned),
            ),
            _ => Some(Err(anyhow::anyhow!("invalid project root path"))),
        })
        .collect::<Result<Vec<_>>>()?;
    let scope = segments.join("/");
    let mut ancestor_ignores = Vec::new();
    for depth in 0..segments.len() {
        let ancestor = segments[..depth].join("/");
        for name in [".gitignore", ".ignore"] {
            ancestor_ignores.push(if ancestor.is_empty() {
                name.to_owned()
            } else {
                format!("{ancestor}/{name}")
            });
        }
    }
    let mut args = vec!["--literal-pathspecs", "ls-tree", "-r", "-z", revision, "--"];
    if !scope.is_empty() {
        args.push(&scope);
        args.extend(ancestor_ignores.iter().map(String::as_str));
    }
    let tree = git_bytes(repo, &args)?;
    fs::create_dir(destination)?;
    // Read raw blobs, without running checkout filters or following committed symlinks.
    let mut child = git(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("read Git blobs")?;
    let mut input = child.stdin.take().context("missing Git stdin")?;
    let mut output = BufReader::new(child.stdout.take().context("missing Git stdout")?);
    let result = write_tree(
        &tree,
        destination,
        &scope,
        &ancestor_ignores,
        &mut input,
        &mut output,
    );
    drop(input);
    drop(output);
    let status = child.wait()?;
    result.with_context(|| format!("materialize Git commit {revision}"))?;
    ensure!(status.success(), "git cat-file failed ({status})");
    Ok(())
}

fn write_tree(
    tree: &[u8],
    destination: &Path,
    scope: &str,
    ancestor_ignores: &[String],
    input: &mut impl Write,
    output: &mut impl BufRead,
) -> Result<()> {
    let mut header = String::new();
    for entry in tree
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        let tab = entry
            .iter()
            .position(|byte| *byte == b'\t')
            .context("invalid Git tree entry")?;
        let metadata = str::from_utf8(&entry[..tab])?;
        let Some(object) = metadata
            .strip_prefix("100644 blob ")
            .or_else(|| metadata.strip_prefix("100755 blob "))
        else {
            continue;
        };
        let name = &entry[tab + 1..];
        if !scope.is_empty()
            && !name
                .strip_prefix(scope.as_bytes())
                .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(b"/"))
            && !ancestor_ignores.iter().any(|path| path.as_bytes() == name)
        {
            continue;
        }
        let name = str::from_utf8(name).context("Git path is not UTF-8")?;
        let path = Path::new(name);
        ensure!(
            name.split('/').all(safe_segment),
            "unsupported Git path {name:?}"
        );
        let file = destination.join(path);
        fs::create_dir_all(file.parent().context("missing snapshot parent")?)?;
        let mut file =
            File::create_new(&file).with_context(|| format!("create snapshot file {name:?}"))?;

        writeln!(input, "{object}")?;
        header.clear();
        output.read_line(&mut header)?;
        let size: u64 = header
            .strip_prefix(object)
            .and_then(|header| header.strip_prefix(" blob "))
            .and_then(|header| header.strip_suffix('\n'))
            .with_context(|| format!("invalid Git blob header for {name:?}"))?
            .parse()?;
        let written = io::copy(&mut output.take(size), &mut file)?;
        let mut end = [0];
        output.read_exact(&mut end)?;
        ensure!(
            written == size && end == *b"\n",
            "incomplete Git blob for {name:?}"
        );
    }
    Ok(())
}

fn safe_segment(segment: &str) -> bool {
    if segment.eq_ignore_ascii_case(".git")
        || (cfg!(windows) && (segment.contains(['\\', ':']) || segment.ends_with(['.', ' '])))
    {
        return false;
    }
    matches!(Path::new(segment).components().next(), Some(Component::Normal(name)) if name == segment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn snapshot_directory_is_private() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let snapshot = tempdir()?;
        assert_eq!(
            fs::metadata(snapshot.path())?.permissions().mode() & 0o777,
            0o700
        );
        Ok(())
    }

    #[test]
    fn materializes_only_the_selected_project_and_ancestor_ignore_files() -> Result<()> {
        let repo = tempdir()?;
        fs::create_dir_all(repo.path().join("ui/nested"))?;
        fs::create_dir(repo.path().join("ui/.ignore"))?;
        fs::create_dir(repo.path().join("outside"))?;
        fs::write(repo.path().join(".gitignore"), "*.generated\n")?;
        fs::write(repo.path().join(".ignore"), "*.demo.tsx\n")?;
        fs::write(repo.path().join("ui/.ignore/Unrelated.tsx"), "not in scope")?;
        fs::write(repo.path().join("ui/.gitignore"), "*.fixture\n")?;
        fs::write(
            repo.path().join("ui/nested/Views.tsx"),
            "export const View = () => <div />;",
        )?;
        fs::write(repo.path().join("outside/Other.tsx"), "not in scope")?;
        git_bytes(repo.path(), &["init", "-b", "main"])?;
        git_bytes(repo.path(), &["add", "--all"])?;
        git_bytes(
            repo.path(),
            &[
                "-c",
                "user.name=Query Test",
                "-c",
                "user.email=query@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "-m",
                "Snapshot test",
            ],
        )?;
        let revision = git_text(repo.path(), &["rev-parse", "HEAD"])?;

        let snapshots = tempdir()?;
        let destination = snapshots.path().join("tree");
        materialize(repo.path(), &revision, Path::new("ui/nested"), &destination)?;
        assert!(destination.join(".gitignore").is_file());
        assert!(destination.join(".ignore").is_file());
        assert!(destination.join("ui/.gitignore").is_file());
        assert!(destination.join("ui/nested/Views.tsx").is_file());
        assert!(!destination.join("ui/.ignore").exists());
        assert!(!destination.join("outside/Other.tsx").exists());
        Ok(())
    }
}
