//! Reads this PC's packets and passes on those of connections opened by a
//! running Trove. A packet of any other program is dropped once its addresses
//! have been read.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetIpAddrTable, MIB_IPADDRROW_XP, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows_sys::Win32::Networking::WinSock::*;

use super::procs::{Running, Trove};
use crate::packet::{self, Flow, Segment};

pub enum Event {
    /// `at` counts from the Unix epoch.
    Packet { trove: Arc<Trove>, at: Duration, bytes: Vec<u8> },
    Tick,
    Stop,
}

struct Socket(SOCKET);

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { closesocket(self.0) };
    }
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() })) }
}

pub fn startup() -> io::Result<()> {
    let mut data = WSADATA::default();
    match unsafe { WSAStartup(0x0202, &mut data) } {
        0 => Ok(()),
        e => Err(io::Error::from_raw_os_error(e)),
    }
}

/// A socket that sees every IPv4 packet to and from this PC at `addr`.
fn open(addr: Ipv4Addr) -> io::Result<Socket> {
    unsafe {
        let raw = socket(i32::from(AF_INET), SOCK_RAW, IPPROTO_IP);
        if raw == INVALID_SOCKET {
            return Err(io::Error::from_raw_os_error(WSAGetLastError()));
        }
        let s = Socket(raw);
        for (option, value) in [(SO_RCVBUF, 32 * 1024 * 1024i32), (SO_RCVTIMEO, 500)] {
            check(setsockopt(s.0, SOL_SOCKET, option, (&raw const value).cast(), 4))?;
        }
        let mut local = SOCKADDR_IN { sin_family: AF_INET, ..Default::default() };
        local.sin_addr.S_un.S_addr = u32::from_ne_bytes(addr.octets());
        check(bind(s.0, (&raw const local).cast(), size_of::<SOCKADDR_IN>() as i32))?;
        // This PC's own packets, without putting the network card in promiscuous mode.
        let (level, mut n) = (RCVALL_IPLEVEL, 0);
        check(WSAIoctl(s.0, SIO_RCVALL, (&raw const level).cast(), 4, null_mut(), 0, &mut n, null_mut(), None))?;
        Ok(s)
    }
}

/// Trove's open connections, each with the sequence number it began with.
#[derive(Default)]
struct Connections(HashMap<Flow, (u32, Arc<Trove>)>);

impl Connections {
    /// The Trove a packet belongs to. `find` is asked once per new connection.
    fn trove(&mut self, addr: Ipv4Addr, s: &Segment, find: impl FnOnce(Flow) -> io::Result<Option<Arc<Trove>>>) -> io::Result<Option<Arc<Trove>>> {
        let incoming = *s.to.ip() == addr;
        let flow = if incoming { Flow { server: s.from, client: s.to } } else { Flow { server: s.to, client: s.from } };
        if s.opens && incoming && self.0.get(&flow).is_none_or(|(seq, _)| *seq != s.seq) {
            self.0.remove(&flow);
            if let Some(trove) = find(flow)? {
                self.0.insert(flow, (s.seq, trove));
            }
        }
        if self.0.get(&flow).is_some_and(|(_, t)| t.stopped()) {
            self.0.remove(&flow);
        }
        Ok(self.0.get(&flow).map(|(_, t)| t.clone()))
    }
}

/// Runs until `live` is cleared or the address goes away.
pub fn listen(addr: Ipv4Addr, running: Running, live: Arc<AtomicBool>, out: SyncSender<Event>) -> io::Result<()> {
    let socket = open(addr)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut connections = Connections::default();
    while live.load(Ordering::Relaxed) {
        let n = unsafe { recv(socket.0, buf.as_mut_ptr(), buf.len() as i32, 0) };
        if n < 0 {
            match unsafe { WSAGetLastError() } {
                WSAETIMEDOUT => continue,
                e => return Err(io::Error::from_raw_os_error(e)),
            }
        }
        let packet = &buf[..n as usize];
        let Some(segment) = packet::parse(packet) else { continue };
        let find = |flow| Ok(owner(flow)?.and_then(|pid| running.read().unwrap().get(&pid).cloned()));
        let Some(trove) = connections.trove(addr, &segment, find)? else { continue };
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        if out.send(Event::Packet { trove, at, bytes: packet.to_vec() }).is_err() {
            break;
        }
    }
    Ok(())
}

/// Fills a table whose size Windows reports, as 32-bit words.
fn table(mut fill: impl FnMut(*mut core::ffi::c_void, &mut u32) -> u32) -> io::Result<Vec<u32>> {
    let mut buf = vec![0u32; 4096];
    loop {
        let mut size = (buf.len() * 4) as u32;
        match fill(buf.as_mut_ptr().cast(), &mut size) {
            NO_ERROR => return Ok(buf),
            ERROR_INSUFFICIENT_BUFFER => buf.resize(size as usize / 4 + 1024, 0),
            e => return Err(io::Error::from_raw_os_error(e as i32)),
        }
    }
}

/// The rows after a table's leading count. Every row type used is made of words.
fn rows<T: Copy>(table: &[u32]) -> Vec<T> {
    let words = size_of::<T>() / 4;
    assert_eq!(align_of::<T>(), 4);
    table[1..].chunks_exact(words).take(table[0] as usize).map(|r| unsafe { r.as_ptr().cast::<T>().read() }).collect()
}

fn addr(ip: u32, port: u32) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::from(ip.to_ne_bytes()), u16::from_be(port as u16))
}

/// The process that opened a connection.
fn owner(flow: Flow) -> io::Result<Option<u32>> {
    let t = table(|p, size| unsafe { GetExtendedTcpTable(p, size, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_ALL, 0) })?;
    let owner = rows::<MIB_TCPROW_OWNER_PID>(&t)
        .into_iter()
        .find(|r| addr(r.dwLocalAddr, r.dwLocalPort) == flow.client && addr(r.dwRemoteAddr, r.dwRemotePort) == flow.server);
    Ok(owner.map(|r| r.dwOwningPid))
}

/// This PC's IPv4 addresses, without loopback.
pub fn addresses() -> io::Result<Vec<Ipv4Addr>> {
    let t = table(|p, size| unsafe { GetIpAddrTable(p.cast(), size, 0) })?;
    let all = rows::<MIB_IPADDRROW_XP>(&t).into_iter().map(|r| Ipv4Addr::from(r.dwAddr.to_ne_bytes()));
    Ok(all.filter(|a| !a.is_loopback() && !a.is_unspecified()).collect())
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};

    use super::*;

    fn v4(a: std::net::SocketAddr) -> SocketAddrV4 {
        match a {
            std::net::SocketAddr::V4(a) => a,
            _ => panic!("not IPv4"),
        }
    }

    #[test]
    fn passes_on_both_directions_of_troves_connections_only() {
        let (server, client) = ("203.0.113.5:6560".parse().unwrap(), "192.168.1.2:50000".parse().unwrap());
        let addr = Ipv4Addr::new(192, 168, 1, 2);
        let trove = Arc::new(Trove::new("S-1-5-21-0".into()));
        let segment = |from, to, seq, opens| Segment { from, to, seq, opens };
        let mut c = Connections::default();
        let mut seen = |s: Segment, found: Option<Option<&Arc<Trove>>>| {
            c.trove(addr, &s, |flow| {
                assert_eq!(flow, Flow { server, client });
                Ok(found.expect("asked again").cloned())
            })
            .unwrap()
            .is_some()
        };

        assert!(!seen(segment(server, client, 5, false), None));
        assert!(!seen(segment(server, client, 1, true), Some(None)));
        assert!(!seen(segment(client, server, 5, false), None));
        assert!(seen(segment(server, client, 2, true), Some(Some(&trove))));
        assert!(seen(segment(server, client, 2, true), None));
        assert!(seen(segment(server, client, 3, false), None) && seen(segment(client, server, 9, false), None));
        // The same ports, reused by another program.
        assert!(!seen(segment(server, client, 70, true), Some(None)));
        assert!(!seen(segment(client, server, 9, false), None));
        assert!(seen(segment(server, client, 90, true), Some(Some(&trove))));
        trove.stop();
        assert!(!seen(segment(server, client, 91, false), None));
    }

    #[test]
    fn finds_the_program_behind_a_connection() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let flow = Flow { server: v4(client.peer_addr().unwrap()), client: v4(client.local_addr().unwrap()) };
        assert_eq!(owner(flow).unwrap(), Some(std::process::id()));
        assert_eq!(owner(Flow { server: "203.0.113.5:1".parse().unwrap(), ..flow }).unwrap(), None);
        assert!(!addresses().unwrap().contains(&Ipv4Addr::LOCALHOST));
    }
}
