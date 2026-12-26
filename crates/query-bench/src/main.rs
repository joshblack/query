mod binaries;
mod impact_session;
mod inputs;
mod manifest;
mod measure;
mod results;
mod trace;

use std::{
    fs,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};

use crate::{
    binaries::Binary,
    manifest::{Case, Manifest},
    measure::Sample,
    results::Summary,
};

/// End-to-end benchmarks for the Query CLI against pinned real-world projects.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Path to the workload manifest.
    #[arg(long, default_value_os_t = repo_root().join("benchmarks/workloads.toml"))]
    manifest: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List benchmark cases.
    List,
    /// Download and extract benchmark inputs.
    Fetch {
        /// Only fetch inputs for these workloads or projects.
        #[arg(long)]
        only: Vec<String>,
    },
    /// Measure first and follow-up responses in a live component impact session.
    ImpactSession(impact_session::Args),
    /// Compare the working copy against a baseline revision.
    Check {
        /// Revision to compare against.
        #[arg(long, default_value = binaries::DEFAULT_BASELINE)]
        baseline: String,

        /// Only run these workloads, or every workload for these projects.
        #[arg(long)]
        only: Vec<String>,

        /// Measured runs per binary, after one warmup run each.
        #[arg(long, default_value = "5")]
        runs: NonZeroUsize,

        /// Flag a regression when the candidate median is this many percent
        /// above the baseline median.
        #[arg(long, default_value = "20")]
        threshold: f64,

        /// Write measured process runs as a Chrome trace event file.
        #[arg(long)]
        trace: Option<PathBuf>,
    },
    /// Measure the working copy and append the results to the results log.
    Record {
        /// Only run these workloads, or every workload for these projects.
        #[arg(long)]
        only: Vec<String>,

        /// Measured runs, after one warmup run.
        #[arg(long, default_value = "5")]
        runs: NonZeroUsize,

        /// Path to the results log.
        #[arg(long, default_value_os_t = repo_root().join("benchmarks/results.jsonl"))]
        log: PathBuf,

        /// Write measured process runs as a Chrome trace event file.
        #[arg(long)]
        trace: Option<PathBuf>,
    },
}

fn repo_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}

/// Downloads, extracted inputs, and cached baseline builds. Ignored by Git.
fn cache_dir() -> PathBuf {
    repo_root().join(".bench")
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(Verdict::Pass) => ExitCode::SUCCESS,
        Ok(Verdict::Regressed) => ExitCode::from(1),
        Err(error) => {
            eprintln!("query-bench: {error:#}");
            ExitCode::from(2)
        }
    }
}

enum Verdict {
    Pass,
    Regressed,
}

fn run(cli: Cli) -> Result<Verdict> {
    let load_manifest = || Manifest::load(&cli.manifest);
    match cli.command {
        Command::List => {
            let manifest = load_manifest()?;
            for case in &manifest.cases {
                println!(
                    "{}\t{}\t{}",
                    case.name,
                    manifest.projects[case.project].name,
                    commands(case)
                );
            }
            Ok(Verdict::Pass)
        }
        Command::Fetch { only } => {
            let manifest = load_manifest()?;
            for project in selected_projects(&select(&manifest, &only)?) {
                let project = &manifest.projects[project];
                let dir = inputs::fetch(&cache_dir(), project)?;
                println!("{}\t{}", project.name, dir.display());
            }
            Ok(Verdict::Pass)
        }
        Command::ImpactSession(args) => {
            args.run()?;
            Ok(Verdict::Pass)
        }
        Command::Check {
            baseline,
            only,
            runs,
            threshold,
            trace,
        } => {
            ensure!(
                threshold.is_finite() && threshold > 0.0,
                "expected a positive --threshold"
            );
            let manifest = load_manifest()?;
            let cases = select(&manifest, &only)?;
            let mut trace = trace.map(trace::Trace::new);
            let result = check(
                &manifest,
                &cases,
                &baseline,
                runs.get(),
                threshold,
                trace.as_mut(),
            );
            if let Some(trace) = trace {
                trace.write()?;
            }
            result
        }
        Command::Record {
            only,
            runs,
            log,
            trace,
        } => {
            let manifest = load_manifest()?;
            let cases = select(&manifest, &only)?;
            let mut trace = trace.map(trace::Trace::new);
            let result = record(&manifest, &cases, runs.get(), &log, trace.as_mut());
            if let Some(trace) = trace {
                trace.write()?;
            }
            result.map(|()| Verdict::Pass)
        }
    }
}

fn select<'a>(manifest: &'a Manifest, only: &[String]) -> Result<Vec<&'a Case>> {
    if only.is_empty() {
        return Ok(manifest.cases.iter().collect());
    }
    for name in only {
        ensure!(
            manifest
                .cases
                .iter()
                .any(|case| matches(manifest, case, name)),
            "no workload or project named {name:?}; run `query-bench list`"
        );
    }
    Ok(manifest
        .cases
        .iter()
        .filter(|case| only.iter().any(|name| matches(manifest, case, name)))
        .collect())
}

fn matches(manifest: &Manifest, case: &Case, name: &str) -> bool {
    case.workload == name || manifest.projects[case.project].name == name
}

fn selected_projects(cases: &[&Case]) -> Vec<usize> {
    let mut projects = cases.iter().map(|case| case.project).collect::<Vec<_>>();
    projects.sort_unstable();
    projects.dedup();
    projects
}

/// Extracted input directories, indexed by project.
fn fetch_inputs(manifest: &Manifest, cases: &[&Case]) -> Result<Vec<PathBuf>> {
    let mut dirs = vec![PathBuf::new(); manifest.projects.len()];
    for project in selected_projects(cases) {
        dirs[project] = inputs::fetch(&cache_dir(), &manifest.projects[project])?;
    }
    Ok(dirs)
}

struct Runner {
    logs: PathBuf,
}

impl Runner {
    fn new() -> Result<Self> {
        let logs = cache_dir().join("logs");
        fs::create_dir_all(&logs)?;
        Ok(Self { logs })
    }

    fn sample(
        &self,
        binary: &Binary,
        which: &str,
        case: &Case,
        dir: &Path,
        trace: Option<&mut trace::Trace>,
    ) -> Result<Sample> {
        let log = self
            .logs
            .join(format!("{}.{which}.stderr", slug(&case.name)));
        measure::sample(
            &binary.path,
            dir,
            &case.steps,
            case.threads,
            &log,
            measure::TraceContext {
                workload: &case.name,
                category: which,
                trace,
            },
        )
    }
}

fn print_header(lines: &[(&str, &str)], runs: usize) {
    for (name, value) in lines {
        println!("{:<10} {value}", format!("{name}:"));
    }
    let machine = results::Machine::current();
    println!(
        "{:<10} {} {} ({}), {} CPUs; {runs} runs after 1 warmup",
        "machine:", machine.os, machine.arch, machine.cpu, machine.cpus
    );
}

fn print_case(manifest: &Manifest, case: &Case) {
    println!();
    println!(
        "{} ({}: {})",
        case.name,
        manifest.projects[case.project].name,
        commands(case)
    );
}

fn commands(case: &Case) -> String {
    case.steps
        .iter()
        .map(|args| format!("query {}", args.join(" ")))
        .collect::<Vec<_>>()
        .join("; ")
}

fn check(
    manifest: &Manifest,
    cases: &[&Case],
    baseline: &str,
    runs: usize,
    threshold: f64,
    mut trace: Option<&mut trace::Trace>,
) -> Result<Verdict> {
    let repo = repo_root();
    let dirs = fetch_inputs(manifest, cases)?;
    let base = binaries::baseline(&repo, &cache_dir(), baseline)?;
    let candidate = binaries::candidate(&repo)?;
    let runner = Runner::new()?;

    print_header(
        &[
            ("baseline", &base.label),
            ("candidate", &candidate.label),
            (
                "threshold",
                &format!("+{threshold}% (and at least 10ms or 1MiB)"),
            ),
        ],
        runs,
    );

    let mut regressed = false;
    for case in cases {
        eprintln!("query-bench: running {}", case.name);
        let dir = &dirs[case.project];
        // A baseline that cannot run this workload, for example because the
        // command does not exist yet, makes the workload new rather than
        // unmeasured.
        let base_runs = match runner.sample(&base, "baseline", case, dir, trace.as_deref_mut()) {
            Ok(_) => true,
            Err(error) => {
                eprintln!("query-bench: baseline cannot run {}: {error:#}", case.name);
                false
            }
        };
        runner.sample(&candidate, "candidate", case, dir, trace.as_deref_mut())?;

        let mut base_samples = Vec::with_capacity(runs);
        let mut candidate_samples = Vec::with_capacity(runs);
        // Alternate the order so drift, such as thermal throttling, affects
        // both binaries evenly.
        for run in 0..runs {
            if base_runs && run % 2 == 0 {
                base_samples.push(runner.sample(
                    &base,
                    "baseline",
                    case,
                    dir,
                    trace.as_deref_mut(),
                )?);
            }
            candidate_samples.push(runner.sample(
                &candidate,
                "candidate",
                case,
                dir,
                trace.as_deref_mut(),
            )?);
            if base_runs && run % 2 == 1 {
                base_samples.push(runner.sample(
                    &base,
                    "baseline",
                    case,
                    dir,
                    trace.as_deref_mut(),
                )?);
            }
        }

        print_case(manifest, case);
        for metric in &METRICS {
            let candidate = Summary::new(candidate_samples.iter().map(metric.value));
            if !base_runs {
                println!(
                    "  {:<9} {:>24}  ->  {:>24}  {:>8}  new",
                    metric.name,
                    "-",
                    display(&candidate, metric.format),
                    ""
                );
                continue;
            }
            let base = Summary::new(base_samples.iter().map(metric.value));
            let change = candidate.median - base.median;
            let delta = change / base.median * 100.0;
            let significant = change.abs() >= metric.floor;
            let mut verdict = if significant && delta > threshold {
                regressed = true;
                "REGRESSION"
            } else if significant && delta < -threshold {
                "improved"
            } else {
                "ok"
            }
            .to_owned();
            if base.spread() * 100.0 > threshold && base.max - base.min >= metric.floor {
                verdict.push_str(" (noisy baseline)");
            }
            println!(
                "  {:<9} {:>24}  ->  {:>24}  {delta:>+7.1}%  {verdict}",
                metric.name,
                display(&base, metric.format),
                display(&candidate, metric.format),
            );
        }
    }

    println!();
    if regressed {
        println!(
            "Result: regression above +{threshold}%. Rerun the flagged workload with `--only` before treating it as real."
        );
        Ok(Verdict::Regressed)
    } else {
        println!("Result: no regression above +{threshold}%.");
        Ok(Verdict::Pass)
    }
}

fn record(
    manifest: &Manifest,
    cases: &[&Case],
    runs: usize,
    log: &Path,
    mut trace: Option<&mut trace::Trace>,
) -> Result<()> {
    let repo = repo_root();
    let dirs = fetch_inputs(manifest, cases)?;
    let candidate = binaries::candidate(&repo)?;
    let parent = binaries::head(&repo)?;
    let runner = Runner::new()?;
    print_header(&[("candidate", &candidate.label)], runs);

    let mut rows = Vec::with_capacity(cases.len());
    let mut local_rows = Vec::new();
    for case in cases {
        eprintln!("query-bench: running {}", case.name);
        let dir = &dirs[case.project];
        runner.sample(&candidate, "candidate", case, dir, trace.as_deref_mut())?;
        let samples = (0..runs)
            .map(|_| runner.sample(&candidate, "candidate", case, dir, trace.as_deref_mut()))
            .collect::<Result<Vec<_>>>()?;

        print_case(manifest, case);
        for metric in &METRICS {
            let summary = Summary::new(samples.iter().map(metric.value));
            println!(
                "  {:<9} {:>24}",
                metric.name,
                display(&summary, metric.format)
            );
        }
        let row = results::Row::new(&parent, &manifest.projects[case.project], case, &samples);
        if case.local {
            local_rows.push(row);
        } else {
            rows.push(row);
        }
    }

    println!();
    let display_path = |path: &Path| {
        path.strip_prefix(&repo)
            .unwrap_or(path)
            .display()
            .to_string()
    };
    if !rows.is_empty() {
        results::append(log, &rows)?;
        println!(
            "Appended {} rows to {}. Commit them with the change they measure.",
            rows.len(),
            display_path(log)
        );
    }
    if !local_rows.is_empty() {
        let local_log = manifest::local_path(log);
        results::append(&local_log, &local_rows)?;
        println!(
            "Appended {} local rows to {} (ignored by Git).",
            local_rows.len(),
            display_path(&local_log)
        );
    }
    Ok(())
}

struct Metric {
    name: &'static str,
    value: fn(&Sample) -> f64,
    format: fn(f64) -> String,
    /// Smallest absolute change that can count as a regression or an
    /// improvement. Keeps jitter in very short runs from crossing the
    /// percentage threshold.
    floor: f64,
}

const METRICS: [Metric; 2] = [
    Metric {
        name: "time",
        value: |sample| sample.wall.as_secs_f64(),
        format: format_duration,
        floor: 0.010,
    },
    Metric {
        name: "peak rss",
        value: |sample| sample.peak_rss as f64,
        format: format_bytes,
        floor: 1024.0 * 1024.0,
    },
];

fn display(summary: &Summary, format: fn(f64) -> String) -> String {
    format!(
        "{} [{}..{}]",
        format(summary.median),
        format(summary.min),
        format(summary.max)
    )
}

fn format_duration(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{:.0}ms", seconds * 1000.0)
    } else {
        format!("{seconds:.2}s")
    }
}

fn format_bytes(bytes: f64) -> String {
    format!("{:.0}MiB", bytes / 1024.0 / 1024.0)
}

fn slug(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
