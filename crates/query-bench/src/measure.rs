use std::{
    fs::File,
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use crate::{manifest::Threads, trace::Trace};

pub struct TraceContext<'a> {
    pub workload: &'a str,
    pub category: &'a str,
    pub trace: Option<&'a mut Trace>,
}

impl TraceContext<'_> {
    fn elapsed(&self) -> Option<Duration> {
        self.trace.as_ref().map(|trace| trace.elapsed())
    }

    fn record(&mut self, event: crate::trace::Event<'_>) {
        if let Some(trace) = self.trace.as_deref_mut() {
            trace.event(event);
        }
    }
}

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
    mut trace: TraceContext<'_>,
) -> Result<Sample> {
    let log_file = File::create(log)?;
    let mut total = Sample {
        wall: Duration::ZERO,
        peak_rss: 0,
    };
    for args in steps {
        let step = run(binary, cwd, args, threads, &log_file, log, &mut trace)?;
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
    trace: &mut TraceContext<'_>,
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
    let trace_start = trace.elapsed();
    let child = command
        .spawn()
        .with_context(|| format!("run {}", binary.display()))?;
    let pid = child.id();
    let (status, peak_rss) = wait(pid)?;
    let wall = start.elapsed();
    if let Some(start) = trace_start {
        trace.record(crate::trace::Event {
            name: &format!("query {}", args.join(" ")),
            category: trace.category,
            workload: trace.workload,
            binary,
            cwd,
            command: args,
            threads,
            pid,
            start,
            duration: wall,
        });
    }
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

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{TraceContext, sample};
    use crate::{manifest::Threads, trace::Trace};

    #[test]
    fn samples_query_runs_into_trace_events() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let trace_path = std::env::temp_dir().join(format!("query-bench-sample-{suffix}.json"));
        let log_path = std::env::temp_dir().join(format!("query-bench-sample-{suffix}.log"));
        let mut trace = Trace::new(trace_path.clone());
        let measured = sample(
            Path::new("/usr/bin/true"),
            Path::new("/tmp"),
            &[vec![]],
            Threads::Default,
            &log_path,
            TraceContext {
                workload: "test/workload",
                category: "candidate",
                trace: Some(&mut trace),
            },
        )
        .unwrap();
        trace.write().unwrap();

        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(&trace_path).unwrap()).unwrap();
        let event = &json["traceEvents"][0];
        assert_eq!(json["traceEvents"].as_array().unwrap().len(), 1);
        assert_eq!(event["cat"], "candidate");
        assert_eq!(event["args"]["workload"], "test/workload");
        assert_eq!(event["args"]["rayon_threads"], "default");
        assert!(event["dur"].as_f64().unwrap() >= measured.wall.as_secs_f64() * 1_000_000.0);

        fs::remove_file(trace_path).unwrap();
        fs::remove_file(log_path).unwrap();
    }
}
