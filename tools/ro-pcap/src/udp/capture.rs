//! Reading UDP datagrams and TCP segments over IPv4 from a pcapng capture.
//!
//! Format: pcapng (IETF draft-ietf-opsawg-pcapng). The prototype's `.pcap` files are pcapng too.
//! Frame numbers count every packet block (Enhanced, Simple and the obsolete Packet Block) of the
//! file from 1, as Wireshark numbers them, so `<file>#<frame>` points at the same packet there
//! and in the prototype's corpora.

use crate::ConvertError;
use crate::guard::{PCAPNG_SECTION_HEADER, refuse_secrets};
use std::net::{Ipv4Addr, SocketAddrV4};

/// pcapng Interface Description Block.
const BLOCK_INTERFACE: u32 = 0x0000_0001;
/// pcapng obsolete Packet Block.
const BLOCK_PACKET_OBSOLETE: u32 = 0x0000_0002;
/// pcapng Simple Packet Block.
const BLOCK_SIMPLE_PACKET: u32 = 0x0000_0003;
/// pcapng Enhanced Packet Block.
const BLOCK_ENHANCED_PACKET: u32 = 0x0000_0006;
/// pcapng byte-order magic of a little-endian section.
const BYTE_ORDER_MAGIC: u32 = 0x1a2b_3c4d;
/// Interface option `if_tsresol`.
const OPTION_TSRESOL: u16 = 9;
/// Default timestamp resolution: 10^-6 s.
const DEFAULT_TSRESOL: u8 = 6;

/// LINKTYPE_NULL (BSD loopback: 4-byte host-order address family).
const LINK_NULL: u16 = 0;
/// LINKTYPE_ETHERNET.
const LINK_ETHERNET: u16 = 1;
/// LINKTYPE_RAW (raw IP).
const LINK_RAW: u16 = 101;
/// LINKTYPE_IPV4.
const LINK_IPV4: u16 = 228;
/// BSD AF_INET in a LINKTYPE_NULL header.
const AF_INET: u32 = 2;
/// EtherType IPv4.
const ETHERTYPE_IPV4: u16 = 0x0800;
/// EtherType of an IEEE 802.1Q VLAN tag.
const ETHERTYPE_VLAN: u16 = 0x8100;
/// IP protocol number of UDP.
const IP_PROTO_UDP: u8 = 17;
/// IP protocol number of TCP.
const IP_PROTO_TCP: u8 = 6;
/// IPv4 "more fragments" flag and fragment offset bits.
const IPV4_FRAGMENT_MASK: u16 = 0x3fff;

/// One UDP datagram of a capture.
#[derive(Debug, Clone)]
pub(crate) struct Datagram {
    /// Wireshark frame number.
    pub(crate) frame: u64,
    /// Interface id within the capture.
    pub(crate) interface: u32,
    /// Capture time in nanoseconds since the Unix epoch.
    pub(crate) ts_ns: u128,
    pub(crate) src: SocketAddrV4,
    pub(crate) dst: SocketAddrV4,
    /// The UDP payload.
    pub(crate) payload: Vec<u8>,
    /// The capture holds fewer bytes than the packet had.
    pub(crate) truncated: bool,
}

fn bad(reason: &'static str) -> ConvertError {
    ConvertError::BadRecord {
        file: "capture",
        line: 0,
        reason,
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// One TCP segment with data of a capture.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    /// Wireshark frame number.
    pub(crate) frame: u64,
    pub(crate) src: SocketAddrV4,
    pub(crate) dst: SocketAddrV4,
    /// The sequence number of the first data byte.
    pub(crate) seq: u32,
    /// The TCP data.
    pub(crate) payload: Vec<u8>,
    /// The capture holds fewer bytes than the packet had.
    pub(crate) truncated: bool,
}

struct Interface {
    link: u16,
    tsresol: u8,
}

/// `if_tsresol` from the options of an Interface Description Block body.
fn tsresol(body: &[u8]) -> u8 {
    let mut at = 8usize;
    while let (Some(code), Some(len)) = (u16_at(body, at), u16_at(body, at + 2)) {
        if code == 0 {
            break;
        }
        let len = usize::from(len);
        if code == OPTION_TSRESOL
            && let Some(v) = body.get(at + 4)
        {
            return *v;
        }
        at = at + 4 + len.div_ceil(4) * 4;
    }
    DEFAULT_TSRESOL
}

/// Converts a raw timestamp to nanoseconds; `None` for a resolution finer than 1 ns that
/// would not fit.
fn to_ns(raw: u64, resol: u8) -> Option<u128> {
    let raw = u128::from(raw);
    if resol & 0x80 == 0 {
        let exp = u32::from(resol);
        if exp <= 9 {
            raw.checked_mul(10u128.checked_pow(9 - exp)?)
        } else {
            Some(raw / 10u128.checked_pow(exp - 9)?)
        }
    } else {
        let shift = u32::from(resol & 0x7f);
        Some(raw.checked_mul(1_000_000_000)? >> shift.min(127))
    }
}

/// The IPv4 packet inside a link-layer frame, if it is one.
fn ipv4_of(link: u16, frame: &[u8]) -> Option<&[u8]> {
    match link {
        LINK_ETHERNET => {
            let mut ether = be16(frame, 12)?;
            let mut at = 14;
            if ether == ETHERTYPE_VLAN {
                ether = be16(frame, 16)?;
                at = 18;
            }
            (ether == ETHERTYPE_IPV4).then(|| frame.get(at..)).flatten()
        }
        LINK_NULL => (u32_at(frame, 0)? == AF_INET)
            .then(|| frame.get(4..))
            .flatten(),
        LINK_RAW | LINK_IPV4 => Some(frame),
        _ => None,
    }
}

/// (source, destination, payload, payload complete) of a UDP datagram in an IPv4 packet.
fn udp_of(ip: &[u8]) -> Option<(SocketAddrV4, SocketAddrV4, &[u8], bool)> {
    let first = *ip.first()?;
    if first >> 4 != 4 || *ip.get(9)? != IP_PROTO_UDP {
        return None;
    }
    if be16(ip, 6)? & IPV4_FRAGMENT_MASK != 0 {
        return None;
    }
    let ihl = usize::from(first & 0x0f) * 4;
    let total = usize::from(be16(ip, 2)?);
    let addr = |at: usize| -> Option<Ipv4Addr> {
        let b: [u8; 4] = ip.get(at..at + 4)?.try_into().ok()?;
        Some(Ipv4Addr::from(b))
    };
    let src_port = be16(ip, ihl)?;
    let dst_port = be16(ip, ihl + 2)?;
    let udp_len = usize::from(be16(ip, ihl + 4)?);
    let start = ihl + 8;
    let end = ihl.checked_add(udp_len)?;
    if udp_len < 8 || end > total {
        return None;
    }
    let complete = ip.len() >= end;
    let payload = ip.get(start..end.min(ip.len()))?;
    Some((
        SocketAddrV4::new(addr(12)?, src_port),
        SocketAddrV4::new(addr(16)?, dst_port),
        payload,
        complete,
    ))
}

/// (source, destination, sequence number, data, data complete) of a TCP segment in an IPv4 packet.
fn tcp_of(ip: &[u8]) -> Option<(SocketAddrV4, SocketAddrV4, u32, &[u8], bool)> {
    let first = *ip.first()?;
    if first >> 4 != 4 || *ip.get(9)? != IP_PROTO_TCP {
        return None;
    }
    if be16(ip, 6)? & IPV4_FRAGMENT_MASK != 0 {
        return None;
    }
    let ihl = usize::from(first & 0x0f) * 4;
    let total = usize::from(be16(ip, 2)?);
    let addr = |at: usize| -> Option<Ipv4Addr> {
        let b: [u8; 4] = ip.get(at..at + 4)?.try_into().ok()?;
        Some(Ipv4Addr::from(b))
    };
    let src_port = be16(ip, ihl)?;
    let dst_port = be16(ip, ihl + 2)?;
    let seq = be32(ip, ihl + 4)?;
    let data_offset = usize::from(*ip.get(ihl + 12)? >> 4) * 4;
    let start = ihl.checked_add(data_offset)?;
    if data_offset < 20 || start > total {
        return None;
    }
    let complete = ip.len() >= total;
    let payload = ip.get(start..total.min(ip.len()))?;
    Some((
        SocketAddrV4::new(addr(12)?, src_port),
        SocketAddrV4::new(addr(16)?, dst_port),
        seq,
        payload,
        complete,
    ))
}

/// One IPv4 packet of a capture and where it is.
struct Ipv4Packet<'a> {
    frame: u64,
    interface: u32,
    ts_ns: u128,
    ip: &'a [u8],
    /// The capture holds fewer bytes than the packet had.
    short: bool,
}

/// Every UDP-over-IPv4 datagram of a pcapng file, in file order.
///
/// # Errors
/// `ForbiddenInput` for a file that is not pcapng or holds decryption secrets; `BadRecord` for
/// a big-endian section or a malformed block.
pub(crate) fn read_datagrams(bytes: &[u8]) -> Result<Vec<Datagram>, ConvertError> {
    let mut out = Vec::new();
    walk_ipv4(bytes, |packet| {
        let Some((src, dst, payload, complete)) = udp_of(packet.ip) else {
            return;
        };
        out.push(Datagram {
            frame: packet.frame,
            interface: packet.interface,
            ts_ns: packet.ts_ns,
            src,
            dst,
            payload: payload.to_vec(),
            truncated: !complete || packet.short,
        });
    })?;
    Ok(out)
}

/// Every TCP-over-IPv4 segment with data of a pcapng file, in file order.
///
/// # Errors
/// As [`read_datagrams`].
pub(crate) fn read_segments(bytes: &[u8]) -> Result<Vec<Segment>, ConvertError> {
    let mut out = Vec::new();
    walk_ipv4(bytes, |packet| {
        let Some((src, dst, seq, payload, complete)) = tcp_of(packet.ip) else {
            return;
        };
        if payload.is_empty() {
            return;
        }
        out.push(Segment {
            frame: packet.frame,
            src,
            dst,
            seq,
            payload: payload.to_vec(),
            truncated: !complete || packet.short,
        });
    })?;
    Ok(out)
}

/// Calls `visit` with every IPv4 packet of a pcapng file, in file order.
fn walk_ipv4(bytes: &[u8], mut visit: impl FnMut(Ipv4Packet<'_>)) -> Result<(), ConvertError> {
    refuse_secrets(bytes)?;
    let mut interfaces: Vec<Interface> = Vec::new();
    let mut frame = 0u64;
    let mut at = 0usize;
    while at < bytes.len() {
        let kind = u32_at(bytes, at).ok_or_else(|| bad("truncated block"))?;
        let len = usize::try_from(u32_at(bytes, at + 4).ok_or_else(|| bad("truncated block"))?)
            .map_err(|_| bad("block length"))?;
        let body = bytes
            .get(at + 8..at + len.saturating_sub(4))
            .ok_or_else(|| bad("truncated block"))?;
        if len < 12 {
            return Err(bad("block length"));
        }
        // Advance before the block is looked at, so that no branch can skip it.
        at += len;
        match kind {
            PCAPNG_SECTION_HEADER => {
                if u32_at(body, 0) != Some(BYTE_ORDER_MAGIC) {
                    return Err(bad("only little-endian pcapng sections are read"));
                }
                interfaces.clear();
            }
            BLOCK_INTERFACE => interfaces.push(Interface {
                link: u16_at(body, 0).ok_or_else(|| bad("interface block"))?,
                tsresol: tsresol(body),
            }),
            BLOCK_SIMPLE_PACKET | BLOCK_PACKET_OBSOLETE => frame += 1,
            BLOCK_ENHANCED_PACKET => {
                frame += 1;
                let field = |i: usize| u32_at(body, i * 4).ok_or_else(|| bad("packet block"));
                let interface = field(0)?;
                let raw_ts = (u64::from(field(1)?) << 32) | u64::from(field(2)?);
                let captured = usize::try_from(field(3)?).map_err(|_| bad("packet block"))?;
                let original = usize::try_from(field(4)?).map_err(|_| bad("packet block"))?;
                let data = body
                    .get(20..20 + captured)
                    .ok_or_else(|| bad("packet block data"))?;
                let iface = usize::try_from(interface)
                    .ok()
                    .and_then(|i| interfaces.get(i))
                    .ok_or_else(|| bad("packet of an undeclared interface"))?;
                let Some(ip) = ipv4_of(iface.link, data) else {
                    continue;
                };
                visit(Ipv4Packet {
                    frame,
                    interface,
                    ts_ns: to_ns(raw_ts, iface.tsresol).ok_or_else(|| bad("timestamp"))?,
                    ip,
                    short: captured < original,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(kind: u32, body: &[u8]) -> Vec<u8> {
        let len = u32::try_from(12 + body.len()).unwrap();
        let mut out = kind.to_le_bytes().to_vec();
        out.extend(len.to_le_bytes());
        out.extend(body);
        out.extend(len.to_le_bytes());
        out
    }

    fn epb(data: &[u8], ts: u32) -> Vec<u8> {
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend(0u32.to_le_bytes());
        body.extend(ts.to_le_bytes());
        let n = u32::try_from(data.len()).unwrap();
        body.extend(n.to_le_bytes());
        body.extend(n.to_le_bytes());
        body.extend(data);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
        block(BLOCK_ENHANCED_PACKET, &body)
    }

    #[test]
    fn packets_that_are_not_udp_are_counted_as_frames_and_skipped() {
        let mut shb = BYTE_ORDER_MAGIC.to_le_bytes().to_vec();
        shb.extend([1, 0, 0, 0]);
        shb.extend((-1i64).to_le_bytes());
        let mut file = block(PCAPNG_SECTION_HEADER, &shb);
        let mut idb = LINK_RAW.to_le_bytes().to_vec();
        idb.extend([0, 0, 0, 0, 0, 0]);
        file.extend(block(BLOCK_INTERFACE, &idb));
        file.extend(epb(&[0x60, 0, 0, 0], 1)); // IPv6: skipped
        let mut ip = vec![
            0x45, 0, 0, 30, 0, 0, 0, 0, 64, 17, 0, 0, 10, 0, 0, 1, 1, 2, 3, 4,
        ];
        ip.extend([0x1b, 0x58, 0x07, 0xd0, 0, 10, 0, 0, 0xaa, 0xbb]);
        file.extend(epb(&ip, 2));
        let datagrams = read_datagrams(&file).unwrap();
        assert_eq!(datagrams.len(), 1);
        assert_eq!(datagrams[0].frame, 2);
        assert_eq!(datagrams[0].ts_ns, 2_000);
        assert_eq!(datagrams[0].payload, [0xaa, 0xbb]);
    }

    #[test]
    fn timestamps_of_every_resolution_become_nanoseconds() {
        assert_eq!(to_ns(5, 6), Some(5_000));
        assert_eq!(to_ns(5, 9), Some(5));
        assert_eq!(to_ns(5_000, 12), Some(5));
        assert_eq!(to_ns(3, 0x81), Some(1_500_000_000));
    }

    #[test]
    fn ethernet_vlan_null_and_raw_frames_yield_ipv4() {
        let ip = [0x45u8, 0, 0, 0];
        let mut eth = vec![0u8; 12];
        eth.extend([0x08, 0x00]);
        eth.extend(ip);
        assert_eq!(ipv4_of(LINK_ETHERNET, &eth), Some(&ip[..]));
        let mut vlan = vec![0u8; 12];
        vlan.extend([0x81, 0x00, 0, 1, 0x08, 0x00]);
        vlan.extend(ip);
        assert_eq!(ipv4_of(LINK_ETHERNET, &vlan), Some(&ip[..]));
        let mut null = AF_INET.to_le_bytes().to_vec();
        null.extend(ip);
        assert_eq!(ipv4_of(LINK_NULL, &null), Some(&ip[..]));
        assert_eq!(ipv4_of(LINK_RAW, &ip), Some(&ip[..]));
        assert_eq!(ipv4_of(147, &ip), None);
    }

    #[test]
    fn udp_payload_is_cut_at_the_udp_length_and_fragments_are_skipped() {
        let mut ip = vec![
            0x45, 0, 0, 31, 0, 0, 0, 0, 64, 17, 0, 0, 10, 0, 0, 1, 1, 2, 3, 4,
        ];
        ip.extend([0x1b, 0x58, 0x07, 0xd0, 0, 11, 0, 0, 0xaa, 0xbb, 0xcc]);
        let (src, dst, payload, complete) = udp_of(&ip).unwrap();
        assert_eq!(src, SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 1), 7000));
        assert_eq!(dst.port(), 2000);
        assert_eq!(payload, [0xaa, 0xbb, 0xcc]);
        assert!(complete);
        ip[6] = 0x20; // more fragments
        assert!(udp_of(&ip).is_none());
    }
}
