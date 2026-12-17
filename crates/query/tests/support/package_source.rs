use std::{
    fs,
    io::{self, Read},
    path::{Component, Path},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use serde::Deserialize;
use tempfile::TempDir;
use url::Url;

const NPM_REGISTRY: &str = "https://registry.npmjs.org/";
const MAX_DOWNLOAD: u64 = 32 * 1024 * 1024;
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;

#[derive(Default, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PackageSource {
    #[default]
    Installed,
    Registry {
        url: Option<String>,
    },
    Tarball {
        url: String,
    },
}

impl PackageSource {
    pub(super) fn validate(&self, package: &str, version: &str) -> Result<()> {
        self.url(package, version).map(|_| ())
    }

    fn url(&self, package: &str, version: &str) -> Result<Option<Url>> {
        if matches!(self, Self::Installed) {
            return Ok(None);
        }
        let valid_part = |part: &str| {
            !part.is_empty()
                && !part.starts_with(['.', '_'])
                && part.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
                })
        };
        let valid = if let Some(scoped) = package.strip_prefix('@') {
            scoped
                .split_once('/')
                .is_some_and(|(scope, name)| valid_part(scope) && valid_part(name))
        } else {
            valid_part(package)
        };
        ensure!(valid, "invalid npm package name {package:?}");
        semver::Version::parse(version).context("expected an exact npm package version")?;
        match self {
            Self::Installed => Ok(None),
            Self::Registry { url } => {
                let mut url = http_url(url.as_deref().unwrap_or(NPM_REGISTRY))?;
                ensure!(
                    url.query().is_none(),
                    "registry URL must not include a query"
                );
                url.path_segments_mut()
                    .map_err(|()| anyhow::anyhow!("invalid registry URL"))?
                    .pop_if_empty()
                    .push(package)
                    .push(version);
                Ok(Some(url))
            }
            Self::Tarball { url } => Ok(Some(http_url(url)?)),
        }
    }

    pub(super) fn prepare(&self, package: &str, version: &str) -> Result<Option<TempDir>> {
        let Some(mut url) = self.url(package, version)? else {
            return Ok(None);
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        if matches!(self, Self::Registry { .. }) {
            let metadata: RegistryVersion = serde_json::from_slice(&download(&agent, &url)?)
                .context("read registry version metadata")?;
            url = http_url(&metadata.dist.tarball)?;
        }
        let bytes = download(&agent, &url)?;
        let root = tempfile::tempdir()?;
        let destination = root.path().join("node_modules").join(package);
        fs::create_dir_all(&destination)?;
        unpack(&bytes, &destination).context("extract npm tarball")?;
        let manifest: PackageManifest = super::read_json(&destination.join("package.json"))?;
        ensure!(
            manifest.name == package && manifest.version == version,
            "expected package {package}@{version}, tarball contains {}@{}",
            manifest.name,
            manifest.version
        );
        Ok(Some(root))
    }
}

#[derive(Deserialize)]
struct RegistryVersion {
    dist: Distribution,
}

#[derive(Deserialize)]
struct Distribution {
    tarball: String,
}

#[derive(Deserialize)]
struct PackageManifest {
    name: String,
    version: String,
}

fn http_url(value: &str) -> Result<Url> {
    let url = Url::parse(value).context("invalid package source URL")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        "expected an HTTP(S) URL without credentials or a fragment"
    );
    Ok(url)
}

fn download(agent: &ureq::Agent, url: &Url) -> Result<Vec<u8>> {
    let result = agent.get(url.as_str()).call().and_then(|mut response| {
        response
            .body_mut()
            .with_config()
            .limit(MAX_DOWNLOAD)
            .read_to_vec()
    });
    result.with_context(|| format!("download {}", url.path()))
}

fn unpack(bytes: &[u8], destination: &Path) -> Result<()> {
    let decoder = GzDecoder::new(bytes).take(MAX_UNPACKED);
    let mut archive = tar::Archive::new(decoder);
    for (index, entry) in archive.entries()?.enumerate() {
        ensure!(index < 20_000, "npm tarball has too many entries");
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let mut parts = path.components();
        ensure!(
            parts.next() == Some(Component::Normal("package".as_ref())),
            "expected an npm tarball path under package/"
        );
        ensure!(
            parts.clone().all(|part| {
                matches!(part, Component::Normal(name) if !name.to_string_lossy().contains(['\\', ':']))
            }),
            "invalid npm tarball path: {}",
            path.display()
        );
        let target = destination.join(parts.as_path());
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(target)?;
        } else {
            ensure!(
                kind.is_file(),
                "expected a regular file: {}",
                path.display()
            );
            fs::create_dir_all(target.parent().context("missing archive parent")?)?;
            let mut file = fs::File::create_new(target)?;
            let size = io::copy(&mut entry, &mut file)?;
            ensure!(
                size == entry.size(),
                "incomplete tarball entry: {}",
                path.display()
            );
        }
    }
    ensure!(
        archive.into_inner().limit() > 0,
        "npm tarball exceeds extraction limit"
    );
    Ok(())
}

#[test]
fn downloaded_package_fixtures() -> Result<()> {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    use flate2::{Compression, write::GzEncoder};
    use serde_json::{Value, json};

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/package-entrypoint-types");
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    archive.append_dir_all("package", fixture.join("node_modules/@fixture/analysis"))?;
    let bytes = archive.into_inner()?.finish()?;
    let project = tempfile::tempdir()?;
    fs::copy(
        fixture.join("output.json"),
        project.path().join("output.json"),
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let tarball_url = format!("{base}/package.tgz");
    let metadata = serde_json::to_vec(&json!({"dist": {"tarball": tarball_url}}))?;
    let server = thread::spawn(move || -> Result<()> {
        for (path, body) in [
            ("/registry/@fixture%2Fanalysis/1.0.0", &metadata),
            ("/package.tgz", &bytes),
            ("/package.tgz", &bytes),
            ("/package.tgz", &bytes),
        ] {
            let (mut stream, _) = listener.accept()?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            stream.set_write_timeout(Some(Duration::from_secs(5)))?;
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line)?;
            let found = line
                .split_whitespace()
                .nth(1)
                .context("missing request path")?;
            ensure!(found == path, "expected GET {path}, got {line:?}");
            loop {
                line.clear();
                if reader.read_line(&mut line)? == 0 || line == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )?;
            stream.write_all(body)?;
        }
        Ok(())
    });

    let mut request: Value = super::read_json(&fixture.join("query.json"))?;
    let tarball = json!({"kind": "tarball", "url": tarball_url});
    for source in [
        json!({"kind": "registry", "url": format!("{base}/registry")}),
        tarball.clone(),
    ] {
        request["args"]["source"] = source;
        let (actual, expected) =
            super::run_query(project.path(), serde_json::from_value(request.clone())?)?;
        ensure!(actual == expected, "expected {expected}\ngot {actual}");
    }

    request["args"]["source"] = tarball;
    request["args"]["version"] = json!("2.0.0");
    let error = super::run_query(project.path(), serde_json::from_value(request)?)
        .expect_err("expected a version mismatch");
    ensure!(
        error
            .to_string()
            .contains("tarball contains @fixture/analysis@1.0.0"),
        "{error:#}"
    );
    server.join().expect("registry test server panicked")
}
