//! Bringing a large file from the web onto the disk: the pinned Chrome and
//! the speech models, each fetched once by the binary itself.
//!
//! One HTTPS GET, redirects followed, the body streamed straight into
//! `<dest>.part` and renamed when it is all there — a file that exists is
//! whole. TLS is rustls with the webpki roots, as for photo search.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// (host, path) of an https URL.
fn split(url: &str) -> Result<(String, String), String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| format!("only https is fetched, not {url}"))?;
    let (host, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains(['@', ' ']) {
        return Err(format!("no host in {url}"));
    }
    Ok((host.to_string(), path.to_string()))
}

/// Opens `url` and reads its answer's head: the status, the headers
/// (names lower-cased) and the stream standing at the body.
type Opened = (u16, Vec<(String, String)>, BufReader<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>);

fn open(url: &str) -> Result<Opened, String> {
    use std::net::ToSocketAddrs;
    let (host, path) = split(url)?;
    let (name, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().map_err(|_| format!("bad port in {url}"))?),
        None => (host.clone(), 443),
    };
    let address = (name.as_str(), port).to_socket_addrs().map_err(|e| format!("cannot resolve {name}: {e}"))?.next().ok_or_else(|| format!("no address for {name}"))?;
    let stream = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(15)).map_err(|e| format!("cannot connect to {name}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(60))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(15))).ok();
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    let server = rustls::pki_types::ServerName::try_from(name.clone()).map_err(|_| format!("{name} is not a server name"))?;
    let connection = rustls::ClientConnection::new(Arc::new(config), server).map_err(|e| format!("TLS: {e}"))?;
    let mut tls = rustls::StreamOwned::new(connection, stream);
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: screenwords/{}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n", crate::VERSION);
    tls.write_all(request.as_bytes()).and_then(|_| tls.flush()).map_err(|e| format!("cannot ask {name}: {e}"))?;
    let mut reader = BufReader::with_capacity(1 << 16, tls);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| format!("{name} did not answer: {e}"))?;
    let status: u16 = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| format!("{name} answered with something that is not HTTP"))?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(|e| format!("{name}: {e}"))? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    Ok((status, headers, reader))
}

/// Fetches `url` into `dest` and returns the file's size. `progress(done,
/// total)` is called as the bytes arrive (total is 0 when the server does not
/// say). A `dest` that already exists is left as it is.
pub fn download(url: &str, dest: &Path, progress: &dyn Fn(u64, u64)) -> Result<u64, String> {
    if let Ok(meta) = std::fs::metadata(dest) {
        return Ok(meta.len());
    }
    let mut current = url.to_string();
    for _ in 0..6 {
        let (status, headers, mut body) = open(&current)?;
        let header = |name: &str| headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        if (300..400).contains(&status) {
            let location = header("location").ok_or_else(|| format!("{current}: a redirect to nowhere"))?;
            current = if location.starts_with("https://") {
                location.to_string()
            } else {
                let (host, _) = split(&current)?;
                format!("https://{host}{}{location}", if location.starts_with('/') { "" } else { "/" })
            };
            continue;
        }
        if status != 200 {
            return Err(format!("{current}: HTTP {status}"));
        }
        if header("transfer-encoding").is_some_and(|t| t.to_lowercase().contains("chunked")) {
            return Err(format!("{current}: the server sends the file in chunks, which is not read here"));
        }
        let total: u64 = header("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let part = dest.with_extension(format!("{}part", dest.extension().and_then(|e| e.to_str()).map(|e| format!("{e}.")).unwrap_or_default()));
        let mut file = std::fs::File::create(&part).map_err(|e| format!("cannot write {}: {e}", part.display()))?;
        let mut buffer = vec![0u8; 1 << 16];
        let (mut done, mut told) = (0u64, 0u64);
        let fetched = loop {
            match body.read(&mut buffer) {
                Ok(0) => break Ok(()),
                Ok(n) => {
                    if let Err(e) = file.write_all(&buffer[..n]) {
                        break Err(format!("cannot write {}: {e}", part.display()));
                    }
                    done += n as u64;
                    if done - told >= 4 << 20 {
                        told = done;
                        progress(done, total);
                    }
                }
                // A server that hangs up without the TLS goodbye has still sent the file when its length is right.
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && (total == 0 || done == total) => break Ok(()),
                Err(e) => break Err(format!("{current}: the download broke off at {done} of {total} bytes: {e}")),
            }
        };
        drop(file);
        if let Err(e) = fetched.and_then(|_| if total > 0 && done != total { Err(format!("{current}: {done} of {total} bytes arrived")) } else { Ok(()) }) {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        progress(done, total);
        std::fs::rename(&part, dest).map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        return Ok(done);
    }
    Err(format!("{url}: too many redirects"))
}

/// Where this user's fetched programs and models are kept: SCREENWORDS_HOME,
/// else `.screenwords` in the home folder.
pub fn home() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("SCREENWORDS_HOME").filter(|d| !d.is_empty()) {
        return dir.into();
    }
    let user = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    user.join(".screenwords")
}

/// A progress line for a terminal: megabytes done, and of how many.
pub fn say_progress(what: &str) -> impl Fn(u64, u64) + '_ {
    move |done, total| {
        if total > 0 {
            eprintln!("{what}: {} of {} MB", done >> 20, total >> 20);
        } else {
            eprintln!("{what}: {} MB", done >> 20);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_addresses_are_split() {
        assert_eq!(split("https://example.com/a/b?c=1").unwrap(), ("example.com".into(), "/a/b?c=1".into()));
        assert_eq!(split("https://example.com").unwrap(), ("example.com".into(), "/".into()));
        assert!(split("http://example.com/x").is_err());
        assert!(split("https:///x").is_err());
    }

    #[test]
    fn a_file_that_is_there_is_not_fetched_again() {
        let dir = crate::chrome::temp_dir("sw-fetch-").unwrap();
        let file = dir.join("model.onnx");
        std::fs::write(&file, b"whole").unwrap();
        assert_eq!(download("https://nowhere.invalid/model.onnx", &file, &|_, _| {}).unwrap(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
