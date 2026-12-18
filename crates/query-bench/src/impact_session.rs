use std::{
    io::{BufRead, BufReader, Read, Write},
    num::NonZeroUsize,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use serde_json::Value;

use crate::{measure, results::Summary};

#[derive(clap::Args)]
pub struct Args {
    /// Prebuilt benchmark-profile Query executable.
    #[arg(long)]
    binary: PathBuf,

    /// Checkout to analyze.
    #[arg(long)]
    root: PathBuf,

    /// Limit matching to this package or public import specifier.
    #[arg(long)]
    package: Option<String>,

    /// Measured sessions after one warmup.
    #[arg(long, default_value = "3")]
    runs: NonZeroUsize,

    /// At least two component selectors, queried in order.
    #[arg(required = true, num_args = 2..)]
    selectors: Vec<String>,
}

impl Args {
    pub fn run(self) -> Result<()> {
        ensure!(
            self.selectors
                .iter()
                .all(|selector| !selector.is_empty() && !selector.contains(['\n', '\r'])),
            "each selector must occupy one nonempty line"
        );

        let expected = self
            .command("list-many")
            .arg("--")
            .args(&self.selectors)
            .output()
            .context("run component impact list-many")?;
        ensure!(
            expected.status.success(),
            "component impact list-many failed ({}): {}",
            expected.status,
            String::from_utf8_lossy(&expected.stderr)
        );
        let pages: Vec<Value> =
            serde_json::from_slice(&expected.stdout).context("decode list-many pages")?;
        ensure!(
            pages.len() == self.selectors.len(),
            "expected one list-many page per selector"
        );
        let totals = pages
            .iter()
            .map(|page| {
                page.get("totalRows")
                    .and_then(Value::as_u64)
                    .context("expected totalRows in list-many page")
            })
            .collect::<Result<Vec<_>>>()?;

        let mut first = Vec::new();
        let mut followups = Vec::new();
        let mut rss = Vec::new();
        for run in 0..=self.runs.get() {
            let (responses, peak_rss, warnings) = sample(self.command("session"), &self.selectors)?;
            ensure!(
                responses.pages == pages && warnings == expected.stderr,
                "live session pages or diagnostics did not match a fresh batch"
            );
            if run != 0 {
                first.push(responses.times[0].as_secs_f64());
                followups.extend(
                    responses.times[1..]
                        .iter()
                        .map(|time| time.as_secs_f64() * 1_000.0),
                );
                rss.push(peak_rss as f64 / (1024.0 * 1024.0));
            }
        }
        println!("Matching affected-component totals: {totals:?}");
        describe("First response (s)", first);
        describe("Subsequent responses (ms)", followups);
        describe("Session peak RSS (MiB)", rss);
        Ok(())
    }

    fn command(&self, subcommand: &str) -> Command {
        let mut command = Command::new(&self.binary);
        command.arg("--root").arg(&self.root).args([
            "component",
            "impact",
            subcommand,
            "--page",
            "1",
            "--per-page",
            "25",
        ]);
        if let Some(package) = &self.package {
            command.args(["--package", package]);
        }
        command
    }
}

fn describe(label: &str, values: Vec<f64>) {
    let summary = Summary::new(values.into_iter());
    println!(
        "{label}: {:.3} [{:.3}..{:.3}]",
        summary.median, summary.min, summary.max
    );
}

struct Responses {
    times: Vec<Duration>,
    pages: Vec<Value>,
}

fn sample(mut command: Command, selectors: &[String]) -> Result<(Responses, u64, Vec<u8>)> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = command.spawn().context("start component impact session")?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    let (responses, (status, peak_rss), warnings) = thread::scope(|scope| {
        // Drain diagnostics while exchanging requests so a full pipe cannot block the child.
        let reader = scope.spawn(move || {
            let mut warnings = Vec::new();
            stderr.read_to_end(&mut warnings).map(|_| warnings)
        });
        let responses = exchange(
            child.stdin.take().expect("piped stdin"),
            BufReader::new(child.stdout.take().expect("piped stdout")),
            selectors,
            start,
        );
        let status = measure::wait(child.id())?;
        let warnings = reader
            .join()
            .map_err(|_| anyhow!("session stderr reader panicked"))?
            .context("read session stderr")?;
        Ok::<_, anyhow::Error>((responses, status, warnings))
    })?;
    ensure!(
        status.success(),
        "component impact session failed ({status}): {}",
        String::from_utf8_lossy(&warnings)
    );
    Ok((responses?, peak_rss, warnings))
}

fn exchange(
    mut input: impl Write,
    mut output: impl BufRead,
    selectors: &[String],
    session_start: Instant,
) -> Result<Responses> {
    let mut times = Vec::with_capacity(selectors.len());
    let mut pages = Vec::with_capacity(selectors.len());
    let mut line = String::new();
    for (index, selector) in selectors.iter().enumerate() {
        let start = if index == 0 {
            session_start
        } else {
            Instant::now()
        };
        writeln!(input, "{selector}").with_context(|| format!("send selector {selector:?}"))?;
        input
            .flush()
            .with_context(|| format!("flush selector {selector:?}"))?;
        line.clear();
        ensure!(
            output
                .read_line(&mut line)
                .with_context(|| format!("read response for {selector:?}"))?
                > 0,
            "no response for {selector:?}"
        );
        times.push(start.elapsed());
        pages.push(
            serde_json::from_str(&line)
                .with_context(|| format!("decode response for {selector:?}"))?,
        );
    }
    drop(input);
    line.clear();
    ensure!(
        output.read_line(&mut line)? == 0,
        "unexpected extra session response"
    );
    Ok(Responses { times, pages })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchanges_one_page_per_selector_in_order() {
        let selectors = ["Button".into(), "Link".into()];
        let mut input = Vec::new();
        let responses = exchange(
            &mut input,
            &b"{\"totalRows\":2}\n{\"totalRows\":1}\n"[..],
            &selectors,
            Instant::now(),
        )
        .unwrap();
        assert_eq!(input, b"Button\nLink\n");
        assert_eq!(
            responses.pages,
            [
                serde_json::json!({"totalRows": 2}),
                serde_json::json!({"totalRows": 1})
            ]
        );
    }

    #[test]
    fn rejects_missing_or_extra_responses() {
        let selectors = ["Button".into(), "Link".into()];
        for (output, expected) in [
            (&b"{}\n"[..], "no response for \"Link\""),
            (&b"{}\n{}\n{}\n"[..], "unexpected extra session response"),
        ] {
            let result = exchange(std::io::sink(), output, &selectors, Instant::now());
            assert_eq!(result.err().unwrap().to_string(), expected);
        }
    }
}
