use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::manifest::Threads;

pub struct Trace {
    path: PathBuf,
    origin: Instant,
    events: Vec<ChromeEvent>,
}

pub struct Event<'a> {
    pub name: &'a str,
    pub category: &'a str,
    pub workload: &'a str,
    pub binary: &'a Path,
    pub cwd: &'a Path,
    pub command: &'a [String],
    pub threads: Threads,
    pub pid: u32,
    pub start: Duration,
    pub duration: Duration,
}

#[derive(Serialize)]
struct TraceFile {
    #[serde(rename = "traceEvents")]
    events: Vec<ChromeEvent>,
    #[serde(rename = "displayTimeUnit")]
    display_time_unit: &'static str,
}

#[derive(Serialize)]
struct ChromeEvent {
    name: String,
    cat: String,
    ph: &'static str,
    ts: f64,
    dur: f64,
    pid: u32,
    tid: u32,
    args: EventArgs,
}

#[derive(Serialize)]
struct EventArgs {
    workload: String,
    binary: String,
    cwd: String,
    command: String,
    rayon_threads: String,
}

impl Trace {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            origin: Instant::now(),
            events: Vec::new(),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.origin.elapsed()
    }

    pub fn event(&mut self, event: Event<'_>) {
        self.events.push(ChromeEvent {
            name: event.name.to_owned(),
            cat: event.category.to_owned(),
            ph: "X",
            ts: micros(event.start),
            dur: micros(event.duration),
            pid: event.pid,
            tid: 1,
            args: EventArgs {
                workload: event.workload.to_owned(),
                binary: event.binary.display().to_string(),
                cwd: event.cwd.display().to_string(),
                command: event.command.join(" "),
                rayon_threads: match event.threads {
                    Threads::Default => "default".to_owned(),
                    Threads::Fixed(count) => count.to_string(),
                },
            },
        });
    }

    pub fn write(self) -> Result<()> {
        let file = File::create(&self.path)
            .with_context(|| format!("create trace file {}", self.path.display()))?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(
            &mut writer,
            &TraceFile {
                events: self.events,
                display_time_unit: "ms",
            },
        )
        .with_context(|| format!("write trace file {}", self.path.display()))?;
        writer
            .flush()
            .with_context(|| format!("flush trace file {}", self.path.display()))
    }
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000_000.0
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        num::NonZeroUsize,
        path::PathBuf,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    use super::Trace;
    use crate::manifest::Threads;

    #[test]
    fn writes_chrome_trace_duration_events() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("query-bench-trace-{suffix}.json"));
        let mut trace = Trace::new(path.clone());
        trace.event(super::Event {
            name: "query workspace list",
            category: "candidate",
            workload: "primer-react/workspaces",
            binary: PathBuf::from("target/benchmark/query").as_path(),
            cwd: PathBuf::from("/tmp/primer-react").as_path(),
            command: &["workspace".to_owned(), "list".to_owned()],
            threads: Threads::Fixed(NonZeroUsize::new(4).unwrap()),
            pid: 123,
            start: Duration::from_millis(12),
            duration: Duration::from_millis(34),
        });

        trace.write().unwrap();

        let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let event = &json["traceEvents"][0];
        assert_eq!(json["displayTimeUnit"], "ms");
        assert_eq!(event["name"], "query workspace list");
        assert_eq!(event["cat"], "candidate");
        assert_eq!(event["ph"], "X");
        assert_eq!(event["ts"], 12_000.0);
        assert_eq!(event["dur"], 34_000.0);
        assert_eq!(event["pid"], 123);
        assert_eq!(event["args"]["workload"], "primer-react/workspaces");
        assert_eq!(event["args"]["command"], "workspace list");
        assert_eq!(event["args"]["rayon_threads"], "4");

        fs::remove_file(path).unwrap();
    }
}
