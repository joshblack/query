use std::{fs::OpenOptions, io::Write, path::Path, process::Command};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::{
    manifest::{Case, Project, Source, Threads},
    measure::Sample,
};

pub struct Summary {
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

impl Summary {
    pub fn new(values: impl Iterator<Item = f64>) -> Self {
        let mut values = values.collect::<Vec<_>>();
        values.sort_by(f64::total_cmp);
        let mid = values.len() / 2;
        let median = if values.len() % 2 == 0 {
            (values[mid - 1] + values[mid]) / 2.0
        } else {
            values[mid]
        };
        Self {
            median,
            min: values[0],
            max: values[values.len() - 1],
        }
    }

    /// Range relative to the median.
    pub fn spread(&self) -> f64 {
        (self.max - self.min) / self.median
    }
}

#[derive(Serialize)]
pub struct Machine {
    pub os: &'static str,
    pub arch: &'static str,
    pub cpu: String,
    pub cpus: usize,
}

impl Machine {
    pub fn current() -> Self {
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            cpu: cpu_model().unwrap_or_else(|| "unknown".to_owned()),
            cpus: std::thread::available_parallelism().map_or(0, |count| count.get()),
        }
    }
}

fn cpu_model() -> Option<String> {
    if cfg!(target_os = "macos") {
        let output = Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()?;
        let model = String::from_utf8(output.stdout).ok()?;
        Some(model.trim().to_owned()).filter(|model| !model.is_empty())
    } else {
        let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        info.lines()
            .find_map(|line| line.strip_prefix("model name"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, model)| model.trim().to_owned())
    }
}

/// One line in the results log. The row describes the code in the commit
/// that adds it; `parent` is the commit that code is based on.
#[derive(Serialize)]
pub struct Row {
    parent: String,
    workload: String,
    threads: String,
    input: String,
    /// Single-command workloads keep `args`, so their rows stay comparable
    /// with earlier history. Multi-step workloads record `steps` instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    steps: Option<Vec<Vec<String>>>,
    runs: usize,
    machine: Machine,
    time_ms: Stats<f64>,
    peak_rss_bytes: Stats<u64>,
}

#[derive(Serialize)]
struct Stats<T> {
    median: T,
    min: T,
    max: T,
}

impl<T> Stats<T> {
    fn new(samples: &[Sample], value: fn(&Sample) -> f64, convert: fn(f64) -> T) -> Self {
        let summary = Summary::new(samples.iter().map(value));
        Self {
            median: convert(summary.median),
            min: convert(summary.min),
            max: convert(summary.max),
        }
    }
}

impl Row {
    pub fn new(parent: &str, project: &Project, case: &Case, samples: &[Sample]) -> Self {
        let input = match &project.source {
            Source::GitHub { repo, rev } => format!("{}@{}", repo.as_str(), rev.as_str()),
            Source::Generated(generator) => {
                format!("generated:{}@v{}", generator.as_str(), generator.version())
            }
        };
        Self {
            parent: parent.to_owned(),
            workload: case.workload.clone(),
            threads: match case.threads {
                Threads::Default => "default".to_owned(),
                Threads::Fixed(count) => count.to_string(),
            },
            input,
            args: (case.steps.len() == 1).then(|| case.steps[0].clone()),
            steps: (case.steps.len() > 1).then(|| case.steps.clone()),
            runs: samples.len(),
            machine: Machine::current(),
            time_ms: Stats::new(
                samples,
                |sample| sample.wall.as_secs_f64() * 1000.0,
                |ms| (ms * 10.0).round() / 10.0,
            ),
            peak_rss_bytes: Stats::new(
                samples,
                |sample| sample.peak_rss as f64,
                |bytes| bytes.round() as u64,
            ),
        }
    }
}

pub fn append(log: &Path, rows: &[Row]) -> Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .with_context(|| format!("open {}", log.display()))?;
    for row in rows {
        serde_json::to_writer(&mut file, row)?;
        file.write_all(b"\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Summary;

    #[test]
    fn summarizes_median_and_range() {
        let odd = Summary::new([3.0, 1.0, 2.0].into_iter());
        assert_eq!((odd.median, odd.min, odd.max), (2.0, 1.0, 3.0));
        let even = Summary::new([4.0, 1.0, 2.0, 3.0].into_iter());
        assert_eq!(even.median, 2.5);
    }
}
