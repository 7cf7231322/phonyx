//! Native equivalents of WebpackTarball and DevCompanion for Phonyx's Rust modules.
//! The companion is deliberately read-only and bound to loopback.

use anyhow::{Context, Result, bail};
use serde_json::json;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn sources(repo: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for root in [
        repo.join("app/src"),
        repo.join("crates"),
        repo.join("xtask/src"),
    ] {
        walk(&root, &mut files)?;
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "app/Cargo.toml",
        "xtask/Cargo.toml",
        "PLUGINS.md",
    ] {
        let path = repo.join(file);
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn walk(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(path).with_context(|| format!("reading {}", path.display()))? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            walk(&entry.path(), files)?;
        } else if kind.is_file()
            && matches!(
                entry.path().extension().and_then(|x| x.to_str()),
                Some("rs" | "toml")
            )
        {
            files.push(entry.path());
        }
    }
    Ok(())
}

pub(crate) fn export(repo: &Path, output: &str) -> Result<()> {
    let output = Path::new(output);
    if output.exists() {
        bail!("output already exists: {}", output.display());
    }
    let file = File::create(output).with_context(|| format!("creating {}", output.display()))?;
    let mut archive = tar::Builder::new(file);
    for path in sources(repo)? {
        let name = path.strip_prefix(repo)?;
        archive.append_path_with_name(&path, name)?;
    }
    archive.finish()?;
    println!("Wrote {}", output.display());
    Ok(())
}

fn module_inventory(repo: &Path) -> Result<serde_json::Value> {
    let paths = sources(repo)?
        .into_iter()
        .filter_map(|path| {
            path.strip_prefix(repo)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .collect::<Vec<_>>();
    Ok(json!({"application": "Phonyx", "kind": "native-rust-modules", "files": paths}))
}

fn reply(mut stream: TcpStream, repo: &Path) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut request = [0u8; 8192];
    let size = stream.read(&mut request)?;
    let line = String::from_utf8_lossy(&request[..size]);
    let route = line.lines().next().unwrap_or("");
    let trusted_host = line.lines().any(|header| {
        header.eq_ignore_ascii_case("Host: 127.0.0.1:8485")
            || header.eq_ignore_ascii_case("Host: localhost:8485")
    });
    let (status, body) = match (trusted_host, route) {
        (false, _) => ("403 Forbidden", json!({"error": "localhost host required"})),
        (true, "GET /status HTTP/1.1" | "GET /status HTTP/1.0") => (
            "200 OK",
            json!({"application": "Phonyx", "service": "native-companion", "read_only": true}),
        ),
        (true, "GET /modules HTTP/1.1" | "GET /modules HTTP/1.0") => {
            ("200 OK", module_inventory(repo)?)
        }
        _ => ("404 Not Found", json!({"error": "unknown read-only route"})),
    };
    let bytes = serde_json::to_vec(&body)?;
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(&bytes)?;
    Ok(())
}

pub(crate) fn companion(repo: &Path) -> Result<()> {
    let listener =
        TcpListener::bind("127.0.0.1:8485").context("binding native companion to loopback")?;
    println!("Phonyx native companion: http://127.0.0.1:8485/status and /modules");
    for connection in listener.incoming() {
        match connection {
            Ok(stream) => {
                if let Err(error) = reply(stream, repo) {
                    eprintln!("companion request: {error:#}");
                }
            }
            Err(error) => eprintln!("companion accept: {error}"),
        }
    }
    Ok(())
}
