//! Sends due captures and deletes each one the server confirms.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::spool::Spool;

pub const URL: &str = "https://api.aallyn.net/v1/btt/captures";

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Saved,
    /// This capture was turned down; others may still go through.
    Refused(u16),
}

/// An error means the server can't take captures right now.
fn send(agent: &ureq::Agent, url: &str, gz: &[u8]) -> Result<Answer> {
    let mut response = agent
        .post(url)
        .header("Content-Type", "application/gzip")
        .header("User-Agent", concat!("BetterTroveTools-Capture/", env!("BTT_VERSION")))
        .send(gz)?;
    let status = response.status().as_u16();
    if matches!(status, 400 | 413 | 422) {
        return Ok(Answer::Refused(status));
    }
    ensure!((200..300).contains(&status), "the server answered {status}");
    let body: Value = serde_json::from_str(&response.body_mut().read_to_string()?)?;
    ensure!(body["sha256"].as_str() == Some(&hex::encode(Sha256::digest(gz))), "the server did not confirm the capture");
    Ok(Answer::Saved)
}

/// Sends every due capture of the users `allowed` still accepts, asked again
/// before each one. A capture is deleted only once the server has saved it.
pub fn run(spool: &Spool, url: &str, now: i64, allowed: impl Fn(&str) -> bool, log: impl Fn(&str)) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    for sid in spool.users() {
        for path in spool.due(&sid, now) {
            if !allowed(&sid) {
                break;
            }
            let Some(gz) = read(&path)? else { continue };
            match send(&agent, url, &gz)? {
                Answer::Saved => remove(&path)?,
                Answer::Refused(status) => log(&format!("a capture was refused with {status}")),
            }
        }
    }
    Ok(())
}

/// `None` when the opt out deleted it meanwhile.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    use super::*;
    use crate::spool::HOLD_SECONDS;

    const SID: &str = "S-1-5-21-1";

    /// Answers one request per entry with a status, and the body's digest if asked to.
    fn server(answers: Vec<(u16, bool)>) -> (String, std::thread::JoinHandle<usize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/btt/captures", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let mut served = 0;
            for (status, confirm) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut r = BufReader::new(stream);
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let sha = if confirm { hex::encode(Sha256::digest(&body)) } else { String::new() };
                let json = format!("{{\"sha256\":\"{sha}\"}}");
                write!(r.get_mut(), "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}", json.len()).unwrap();
                served += 1;
            }
            served
        });
        (url, thread)
    }

    fn spool(files: &[&str]) -> (tempfile::TempDir, Spool, Vec<PathBuf>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(SID)).unwrap();
        let paths: Vec<_> = files.iter().map(|f| dir.path().join(SID).join(format!("{f}.pcap.gz"))).collect();
        paths.iter().for_each(|p| std::fs::write(p, p.to_str().unwrap()).unwrap());
        let spool = Spool(dir.path().into());
        (dir, spool, paths)
    }

    #[test]
    fn deletes_only_what_the_server_saved() {
        let (_dir, spool, p) = spool(&["1-a", "2-b", "3-c", "99999-d"]);
        let (url, server) = server(vec![(201, true), (400, false), (201, true)]);
        run(&spool, &url, HOLD_SECONDS + 10, |_| true, |_| ()).unwrap();
        assert_eq!(server.join().unwrap(), 3);
        assert_eq!(p.iter().map(|p| p.exists()).collect::<Vec<_>>(), [false, true, false, true]);
    }

    #[test]
    fn keeps_everything_when_not_confirmed() {
        for answer in [(503, false), (429, false), (201, false), (302, true)] {
            let (_dir, spool, p) = spool(&["1-a", "2-b"]);
            let (url, server) = server(vec![answer]);
            assert!(run(&spool, &url, HOLD_SECONDS + 10, |_| true, |_| ()).is_err());
            assert_eq!(server.join().unwrap(), 1);
            assert!(p.iter().all(|p| p.exists()));
        }
    }

    #[test]
    fn sends_nothing_without_permission() {
        let (_dir, spool, p) = spool(&["1-a"]);
        run(&spool, "http://127.0.0.1:9/", HOLD_SECONDS + 10, |_| false, |_| ()).unwrap();
        assert!(p[0].exists());
    }
}
