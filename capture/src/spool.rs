//! Captures waiting on disk, one folder per Windows user:
//! `<root>/<sid>/<captured_at>-<digest>.pcap.gz`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::{write::GzEncoder, Compression};
use sha2::{Digest, Sha256};

/// How long a capture stays on this PC before it is sent: as long as the login
/// ticket in it can work.
pub const HOLD_SECONDS: i64 = 48 * 60 * 60;
/// When this much is waiting, the oldest captures are dropped.
const MAX_WAITING: u64 = 2 * 1024 * 1024 * 1024;
/// Well under TroveAPI's 8 MB limit for one capture.
const MAX_BATCH: usize = 4 * 1024 * 1024;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// One user's packets not yet written, as a pcap file of raw IP packets.
pub struct Batch {
    since: i64,
    gz: GzEncoder<Vec<u8>>,
}

impl Batch {
    pub fn new(now: i64) -> Self {
        const RAW_IP: u32 = 101;
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        for word in [0xA1B2_C3D4, 0x0004_0002, 0, 0, 0x4_0000, RAW_IP] {
            gz.write_all(&u32::to_le_bytes(word)).expect("writes to memory");
        }
        Batch { since: now, gz }
    }

    pub fn add(&mut self, at: Duration, packet: &[u8]) {
        let len = packet.len() as u32;
        for word in [at.as_secs() as u32, at.subsec_micros(), len, len] {
            self.gz.write_all(&word.to_le_bytes()).expect("writes to memory");
        }
        self.gz.write_all(packet).expect("writes to memory");
    }

    /// Ten minutes or 4 MB.
    pub fn is_ready(&self, now: i64) -> bool {
        self.gz.get_ref().len() > MAX_BATCH || !(0..600).contains(&(now - self.since))
    }
}

#[derive(Clone)]
pub struct Spool(pub PathBuf);

impl Spool {
    /// The hold starts here, so it covers the newest packet too. Returns how many
    /// older captures were dropped to make room.
    pub fn write(&self, sid: &str, batch: Batch, now: i64) -> std::io::Result<usize> {
        let gz = batch.gz.finish()?;
        let dir = self.0.join(sid);
        std::fs::create_dir_all(&dir)?;
        let name = format!("{now}-{}.pcap.gz", &hex::encode(Sha256::digest(&gz))[..16]);
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, gz)?;
        std::fs::rename(part, dir.join(name))?;
        self.trim(MAX_WAITING)
    }

    /// Users with captures waiting.
    pub fn users(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(&self.0) else { return Vec::new() };
        dir.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("S-1-")).collect()
    }

    /// One user's captures, oldest first.
    fn waiting(&self, sid: &str) -> Vec<(i64, PathBuf)> {
        let Ok(dir) = std::fs::read_dir(self.0.join(sid)) else { return Vec::new() };
        let mut out: Vec<_> = dir.flatten().filter_map(|e| Some((captured_at(&e.path())?, e.path()))).collect();
        out.sort();
        out
    }

    pub fn due(&self, sid: &str, now: i64) -> Vec<PathBuf> {
        self.waiting(sid).into_iter().filter(|(at, _)| now - at >= HOLD_SECONDS).map(|(_, p)| p).collect()
    }

    pub fn purge(&self, sid: &str) -> std::io::Result<()> {
        match std::fs::remove_dir_all(self.0.join(sid)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn trim(&self, max: u64) -> std::io::Result<usize> {
        let mut all: Vec<_> = self.users().iter().flat_map(|sid| self.waiting(sid)).collect();
        all.sort();
        let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        let mut total: u64 = all.iter().map(|(_, p)| size(p)).sum();
        let mut dropped = 0;
        for (_, path) in all {
            if total <= max {
                break;
            }
            total -= size(&path);
            std::fs::remove_file(path)?;
            dropped += 1;
        }
        Ok(dropped)
    }
}

fn captured_at(path: &Path) -> Option<i64> {
    let name = path.file_name()?.to_str()?;
    name.strip_suffix(".pcap.gz")?.split_once('-')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    const SID: &str = "S-1-5-21-1";

    fn batch(packet: &[u8]) -> Batch {
        let mut b = Batch::new(100);
        b.add(Duration::new(100, 5_000), packet);
        b
    }

    #[test]
    fn writes_pcap() {
        let mut b = batch(b"abc");
        b.add(Duration::from_secs(101), b"");
        assert!(!b.is_ready(699) && b.is_ready(700) && b.is_ready(0));
        let mut got = Vec::new();
        flate2::read::GzDecoder::new(&b.gz.finish().unwrap()[..]).read_to_end(&mut got).unwrap();
        let head = b"\xd4\xc3\xb2\xa1\x02\0\x04\0\0\0\0\0\0\0\0\0\0\0\x04\0\x65\0\0\0";
        let first = b"\x64\0\0\0\x05\0\0\0\x03\0\0\0\x03\0\0\0abc";
        let second = b"\x65\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
        assert_eq!(got, [&head[..], first, second].concat());
    }

    #[test]
    fn holds_a_capture_and_purges_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let spool = Spool(dir.path().into());
        spool.write(SID, batch(b"a"), 2000).unwrap();
        assert_eq!(spool.users(), [SID]);
        assert!(spool.due(SID, 2000 + HOLD_SECONDS - 1).is_empty());
        assert_eq!(spool.due(SID, 2000 + HOLD_SECONDS).len(), 1);
        spool.purge(SID).unwrap();
        spool.purge(SID).unwrap();
        assert!(spool.users().is_empty());
    }

    #[test]
    fn drops_the_oldest_when_full() {
        let dir = tempfile::tempdir().unwrap();
        let spool = Spool(dir.path().into());
        for at in [30, 10, 20i64] {
            assert_eq!(spool.write(SID, batch(&at.to_le_bytes()), at).unwrap(), 0);
        }
        let one = std::fs::metadata(&spool.waiting(SID)[0].1).unwrap().len();
        assert_eq!(spool.trim(one * 5 / 2).unwrap(), 1);
        assert_eq!(spool.waiting(SID).iter().map(|(at, _)| *at).collect::<Vec<_>>(), [20, 30]);
    }
}
