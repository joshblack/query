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
    command.current_dir(repo).env("GIT_NO_LAZY_FETCH", "1");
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

pub(super) fn materialize(repo: &Path, revision: &str, destination: &Path) -> Result<()> {
    let tree = git_bytes(repo, &["ls-tree", "-r", "-z", revision])?;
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
    let result = write_tree(&tree, destination, &mut input, &mut output);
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
        let name = str::from_utf8(&entry[tab + 1..]).context("Git path is not UTF-8")?;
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

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn snapshot_directory_is_private() -> std::io::Result<()> {
        let directory = super::tempdir()?;
        assert_eq!(
            fs::metadata(directory.path())?.permissions().mode() & 0o077,
            0
        );
        Ok(())
    }
}
