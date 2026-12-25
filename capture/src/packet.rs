//! The addresses of one IPv4 TCP packet.

use std::net::{Ipv4Addr, SocketAddrV4};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Flow {
    pub server: SocketAddrV4,
    pub client: SocketAddrV4,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Segment {
    pub from: SocketAddrV4,
    pub to: SocketAddrV4,
    pub seq: u32,
    /// The server's answer to a new connection.
    pub opens: bool,
}

const SYN: u8 = 2;
const ACK: u8 = 16;

pub fn parse(packet: &[u8]) -> Option<Segment> {
    let be16 = |b: &[u8], at: usize| Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?));
    if packet.first()? >> 4 != 4 || *packet.get(9)? != 6 || be16(packet, 6)? & 0x3FFF != 0 {
        return None;
    }
    let addr = |at: usize| Some(Ipv4Addr::from(<[u8; 4]>::try_from(packet.get(at..at + 4)?).ok()?));
    let tcp = packet.get(usize::from(packet[0] & 15).max(5) * 4..)?;
    Some(Segment {
        from: SocketAddrV4::new(addr(12)?, be16(tcp, 0)?),
        to: SocketAddrV4::new(addr(16)?, be16(tcp, 2)?),
        seq: u32::from_be_bytes(tcp.get(4..8)?.try_into().ok()?),
        opens: *tcp.get(13)? & (SYN | ACK) == SYN | ACK,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn build(from: SocketAddrV4, to: SocketAddrV4, seq: u32, flags: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 40];
        p[0] = 0x45;
        p[2..4].copy_from_slice(&((40 + payload.len()) as u16).to_be_bytes());
        p[9] = 6;
        p[12..16].copy_from_slice(&from.ip().octets());
        p[16..20].copy_from_slice(&to.ip().octets());
        p[20..22].copy_from_slice(&from.port().to_be_bytes());
        p[22..24].copy_from_slice(&to.port().to_be_bytes());
        p[24..28].copy_from_slice(&seq.to_be_bytes());
        p[32] = 5 << 4;
        p[33] = flags;
        p.extend_from_slice(payload);
        p
    }

    #[test]
    fn reads_tcp_and_nothing_else() {
        let (from, to) = ("203.0.113.5:37006".parse().unwrap(), "192.168.1.2:50000".parse().unwrap());
        let p = build(from, to, 7, ACK, b"abc");
        assert_eq!(parse(&p), Some(Segment { from, to, seq: 7, opens: false }));
        assert!(parse(&build(from, to, 7, SYN | ACK, b"")).unwrap().opens);
        assert!(!parse(&build(from, to, 7, SYN, b"")).unwrap().opens);

        let mut udp = p.clone();
        udp[9] = 17;
        assert_eq!(parse(&udp), None);
        let mut fragment = p.clone();
        fragment[7] = 1;
        assert_eq!(parse(&fragment), None);
        for n in 0..34 {
            assert_eq!(parse(&p[..n]), None);
        }
    }
}
