use std::{
    fs::File,
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use crate::manifest::Threads;

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub wall: Duration,
    pub peak_rss: u64,
}

/// Runs each step of a workload once, in order, in `cwd`. Wall time is the sum
/// across steps and peak RSS is the largest step's, since each step is its own
/// process. Stderr from every step is kept in `log` so a failing run can be
/// explained.
pub fn sample(
    binary: &Path,
    cwd: &Path,
    steps: &[Vec<String>],
    threads: Threads,
    log: &Path,
) -> Result<Sample> {
    let log_file = File::create(log)?;
    let mut total = Sample {
        wall: Duration::ZERO,
        peak_rss: 0,
    };
    for args in steps {
        let step = run(binary, cwd, args, threads, &log_file, log)?;
        total.wall += step.wall;
        total.peak_rss = total.peak_rss.max(step.peak_rss);
    }
    Ok(total)
}

fn run(
    binary: &Path,
    cwd: &Path,
    args: &[String],
    threads: Threads,
    log_file: &File,
    log: &Path,
) -> Result<Sample> {
    let mut command = Command::new(binary);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file.try_clone()?);
    match threads {
        Threads::Default => {
            command.env_remove("RAYON_NUM_THREADS");
        }
        Threads::Fixed(count) => {
            command.env("RAYON_NUM_THREADS", count.to_string());
        }
    }

    let start = Instant::now();
    let child = command
        .spawn()
        .with_context(|| format!("run {}", binary.display()))?;
    let (status, peak_rss) = wait(child.id())?;
    let wall = start.elapsed();
    ensure!(
        status.success(),
        "{} {} exited unsuccessfully; stderr is in {}",
        binary.display(),
        args.join(" "),
        log.display()
    );
    Ok(Sample { wall, peak_rss })
}

/// Reaps `pid` with `wait4`, returning its exit status and peak RSS in bytes.
/// `std::process::Child::wait` does not expose peak memory.
pub fn wait(pid: u32) -> Result<(ExitStatus, u64)> {
    let pid = libc::pid_t::try_from(pid)?;
    let mut status = 0;
    // SAFETY: `rusage` is plain data that `wait4` fills in.
    let mut usage = unsafe { std::mem::zeroed::<libc::rusage>() };
    loop {
        // SAFETY: both pointers refer to live, writable locals.
        let result = unsafe { libc::wait4(pid, &mut status, 0, &mut usage) };
        if result == pid {
            return Ok((ExitStatus::from_raw(status), peak_rss_bytes(&usage)));
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error).context("wait for benchmark process");
        }
    }
}

fn peak_rss_bytes(usage: &libc::rusage) -> u64 {
    let max_rss = u64::try_from(usage.ru_maxrss).unwrap_or(0);
    // macOS reports bytes, Linux reports KiB.
    if cfg!(target_os = "macos") {
        max_rss
    } else {
        max_rss * 1024
    }
}
