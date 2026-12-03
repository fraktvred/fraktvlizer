//! sACN (ANSI E1.31-2018, "Streaming ACN"): DMX lighting over UDP multicast. Builds the data and universe discovery
//! packets we send and reads the data packets we receive. Pure bytes, no sockets.
//!
//! A packet is three nested layers (root, framing, then DMP or discovery). Each layer starts with a 16-bit field
//! holding the flags 0x7 in its top nibble and, below them, the length in bytes from that field to the packet's end.
//! Every number is sent high byte first.
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

/// The UDP port every sACN receiver listens on.
pub(crate) const PORT: u16 = 5568;
/// Universe discovery packets go to this universe's multicast address (E1.31 section 9.3.1).
pub(crate) const DISCOVERY_UNIVERSE: u16 = 64214;

/// Preamble size 0x0010, postamble size 0, and the ACN packet identifier: the first 16 bytes of every packet.
const HEAD: [u8; 16] = *b"\x00\x10\x00\x00ASC-E1.17\x00\x00\x00";
const VECTOR_ROOT_DATA: u32 = 0x0000_0004;
const VECTOR_ROOT_EXTENDED: u32 = 0x0000_0008;
const VECTOR_FRAMING_DATA: u32 = 0x0000_0002;
const VECTOR_EXTENDED_DISCOVERY: u32 = 0x0000_0002;
const VECTOR_DISCOVERY_LIST: u32 = 0x0000_0001;
const VECTOR_DMP_SET_PROPERTY: u8 = 0x02;
/// DMP address and data type: 1-byte data, 2-byte addresses, a range of properties.
const ADDRESS_TYPE: u8 = 0xa1;
/// Options bits: the data is for a preview display only, and the source has stopped sending this universe.
const PREVIEW: u8 = 0x80;
const TERMINATED: u8 = 0x40;
/// What a universe holds.
const CHANNELS: usize = 512;
/// Where the framing layer and the DMP layer start, and where the channel data starts (after the START code).
const FRAMING_AT: usize = 38;
const DMP_AT: usize = 115;
const DATA_AT: usize = 126;
/// The discovery packet's universe list starts here.
const LIST_AT: usize = 120;
/// Universes one discovery page may list.
const PER_PAGE: usize = 512;
const HIGHEST_PRIORITY: u8 = 200;

/// The flags and length field of a layer starting at `at` in a packet `total` bytes long.
fn flags_length(at: usize, total: usize) -> [u8; 2] {
    (0x7000 | (total - at) as u16).to_be_bytes()
}

/// The source name field: 64 bytes, NUL padded. The spec wants it NUL terminated, so at most 63 bytes of name, cut
/// where a character starts so the bytes stay valid UTF-8.
fn name_field(name: &str) -> [u8; 64] {
    let name = &name.as_bytes()[..name.floor_char_boundary(63)];
    let mut field = [0; 64];
    field[..name.len()].copy_from_slice(name);
    field
}

/// The root layer, with its flags and length left for `finish`.
fn root(vector: u32, cid: [u8; 16]) -> Vec<u8> {
    let mut packet = HEAD.to_vec();
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(&vector.to_be_bytes());
    packet.extend_from_slice(&cid);
    packet
}

/// Writes the flags and length of the layers starting at `layers`, once the packet is whole.
fn finish(mut packet: Vec<u8>, layers: &[usize]) -> Vec<u8> {
    let total = packet.len();
    for &at in layers {
        packet[at..at + 2].copy_from_slice(&flags_length(at, total));
    }
    packet
}

/// One universe of channel levels (E1.31 sections 4.1, 5, 6.2, 7). `cid` names this source for good: keep it the same
/// across sends and restarts. `priority` 0..=200 (100 is the usual default; a receiver hearing two sources follows the
/// higher). `sequence` goes up by one per packet of this universe, wrapping, so receivers can drop late ones. Always
/// sends all 512 channels: shorter data is padded with zeros, longer is cut.
pub(crate) fn data_packet(cid: [u8; 16], source_name: &str, priority: u8, sequence: u8, universe: u16, data: &[u8]) -> Vec<u8> {
    let mut packet = root(VECTOR_ROOT_DATA, cid);
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(&VECTOR_FRAMING_DATA.to_be_bytes());
    packet.extend_from_slice(&name_field(source_name));
    packet.push(priority.min(HIGHEST_PRIORITY));
    packet.extend_from_slice(&[0, 0]); // synchronization address: none
    packet.push(sequence);
    packet.push(0); // options
    packet.extend_from_slice(&universe.to_be_bytes());
    packet.extend_from_slice(&[0, 0, VECTOR_DMP_SET_PROPERTY, ADDRESS_TYPE]);
    packet.extend_from_slice(&0u16.to_be_bytes()); // first property address
    packet.extend_from_slice(&1u16.to_be_bytes()); // address increment
    packet.extend_from_slice(&(1 + CHANNELS as u16).to_be_bytes()); // property value count: START code + channels
    packet.push(0); // START code: plain levels
    let data = &data[..data.len().min(CHANNELS)];
    packet.extend_from_slice(data);
    packet.resize(DATA_AT + CHANNELS, 0);
    finish(packet, &[16, FRAMING_AT, DMP_AT])
}

/// Where receivers of a universe listen: 239.255 then the universe high byte first (E1.31 section 9.3.1).
pub(crate) fn multicast_address(universe: u16) -> Ipv4Addr {
    let [hi, lo] = universe.to_be_bytes();
    Ipv4Addr::new(239, 255, hi, lo)
}

/// Tells receivers which universes this source sends (E1.31 sections 4.3, 6.4, 8), sent to `DISCOVERY_UNIVERSE`
/// every 10 s. `page` counts from 0 to `last_page`; the list is sorted (the spec requires it) and holds at most 512
/// universes, so a source with more sends several pages and the caller splits them.
pub(crate) fn discovery_packet(cid: [u8; 16], source_name: &str, page: u8, last_page: u8, universes: &[u16]) -> Vec<u8> {
    let mut sorted = universes.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.truncate(PER_PAGE);
    let mut packet = root(VECTOR_ROOT_EXTENDED, cid);
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(&VECTOR_EXTENDED_DISCOVERY.to_be_bytes());
    packet.extend_from_slice(&name_field(source_name));
    packet.extend_from_slice(&[0; 4]); // reserved
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(&VECTOR_DISCOVERY_LIST.to_be_bytes());
    packet.extend_from_slice(&[page, last_page]);
    for universe in sorted {
        packet.extend_from_slice(&universe.to_be_bytes());
    }
    finish(packet, &[16, FRAMING_AT, LIST_AT - 8])
}

/// A universe of levels received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SacnDmx {
    /// The sending component: two desks on one universe tell apart by it.
    pub cid: [u8; 16],
    pub universe: u16,
    pub priority: u8,
    pub sequence: u8,
    /// The source has stopped sending this universe: let go of it, its levels are not to be shown.
    pub terminated: bool,
    pub data: Vec<u8>,
}

/// Reads a data packet whose START code is 0 (plain levels); None for anything else, or a count that runs past the
/// packet. A sender may send fewer than 512 channels; `data` holds what it sent.
///
/// Preview packets are for a console's preview screen, not the stage, so playing them would show a cue before it is
/// taken. A stream terminated packet says the source has stopped (E1.31 section 6.2.6): it comes back `terminated`,
/// for the receiver to let go of that source, never to show.
pub(crate) fn parse_data(packet: &[u8]) -> Option<SacnDmx> {
    let u32_at = |at: usize| u32::from_be_bytes(packet[at..at + 4].try_into().unwrap());
    let u16_at = |at: usize| u16::from_be_bytes([packet[at], packet[at + 1]]);
    if packet.len() < DATA_AT
        || packet[..16] != HEAD
        || u32_at(18) != VECTOR_ROOT_DATA
        || u32_at(40) != VECTOR_FRAMING_DATA
        || packet[117] != VECTOR_DMP_SET_PROPERTY
        || packet[118] != ADDRESS_TYPE
        || packet[125] != 0
        || packet[112] & PREVIEW != 0
    {
        return None;
    }
    let count = usize::from(u16_at(123)).checked_sub(1)?;
    let data = packet.get(DATA_AT..DATA_AT + count.min(CHANNELS))?;
    Some(SacnDmx {
        cid: packet[22..38].try_into().ok()?,
        universe: u16_at(113),
        priority: packet[108],
        sequence: packet[111],
        terminated: packet[112] & TERMINATED != 0,
        data: data.to_vec(),
    })
}

/// A source not heard from this long has gone (E1.31 section 6.7.1, network data loss).
const SOURCE_LOST: Duration = Duration::from_millis(2500);

/// One sender of a universe, as `Merge` keeps it.
struct Sender {
    cid: [u8; 16],
    priority: u8,
    sequence: u8,
    seen: Instant,
    levels: [u8; CHANNELS],
}

/// The sources of one universe, merged as E1.31 asks: the highest priority wins (a backup desk at a lower
/// priority takes over when the main one goes); between sources of the same priority the one already playing
/// stays, so two desks never flicker the lights between them.
#[derive(Default)]
pub(crate) struct Merge {
    senders: Vec<Sender>,
    playing: Option<[u8; 16]>,
}

impl Merge {
    /// Take one packet of the universe; returns the levels to play and their priority when they change hands or the
    /// playing source sent new ones.
    pub(crate) fn take(&mut self, packet: &SacnDmx, now: Instant) -> Option<([u8; CHANNELS], u8)> {
        self.senders.retain(|sender| now.duration_since(sender.seen) < SOURCE_LOST && !(packet.terminated && sender.cid == packet.cid));
        let mut fresh = false;
        if !packet.terminated {
            let mut levels = [0; CHANNELS];
            levels[..packet.data.len()].copy_from_slice(&packet.data);
            match self.senders.iter_mut().find(|sender| sender.cid == packet.cid) {
                // a packet up to 19 behind the last is a late one the network reordered (E1.31 section 6.7.2:
                // dropped when new - last is at most 0 and above -20)
                Some(sender) if (-19..=0).contains(&(packet.sequence.wrapping_sub(sender.sequence) as i8)) => return None,
                Some(sender) => {
                    (sender.priority, sender.sequence, sender.seen, sender.levels) = (packet.priority, packet.sequence, now, levels);
                    fresh = true;
                }
                None => {
                    self.senders.push(Sender { cid: packet.cid, priority: packet.priority, sequence: packet.sequence, seen: now, levels });
                    fresh = true;
                }
            }
        }
        let highest = self.senders.iter().map(|sender| sender.priority).max()?;
        let stays = self.playing.filter(|cid| self.senders.iter().any(|s| s.cid == *cid && s.priority == highest));
        let winner = stays.or_else(|| self.senders.iter().find(|sender| sender.priority == highest).map(|sender| sender.cid))?;
        let handed = self.playing != Some(winner);
        self.playing = Some(winner);
        let sender = self.senders.iter().find(|sender| sender.cid == winner)?;
        (handed || (fresh && winner == packet.cid)).then_some((sender.levels, sender.priority))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CID: [u8; 16] = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f];

    fn name(text: &str) -> Vec<u8> {
        let mut field = text.as_bytes().to_vec();
        field.resize(64, 0);
        field
    }

    #[test]
    fn data_packet_golden_bytes() {
        let mut want = vec![0x00, 0x10, 0x00, 0x00];
        want.extend_from_slice(b"ASC-E1.17\0\0\0");
        want.extend_from_slice(&[0x72, 0x6e]); // 0x7000 | 622
        want.extend_from_slice(&[0, 0, 0, 4]);
        want.extend_from_slice(&CID);
        want.extend_from_slice(&[0x72, 0x58]); // 0x7000 | 600
        want.extend_from_slice(&[0, 0, 0, 2]);
        want.extend_from_slice(&name("Fraktvlizer"));
        want.extend_from_slice(&[100, 0, 0, 42, 0, 0x01, 0x23]); // priority, sync, sequence, options, universe
        want.extend_from_slice(&[0x72, 0x0b]); // 0x7000 | 523
        want.extend_from_slice(&[0x02, 0xa1, 0, 0, 0, 1, 0x02, 0x01, 0]);
        want.extend_from_slice(&[255, 0, 128]);
        want.resize(638, 0);
        assert_eq!(data_packet(CID, "Fraktvlizer", 100, 42, 0x0123, &[255, 0, 128]), want);
    }

    #[test]
    fn data_packet_clamps_priority_and_cuts_data() {
        let packet = data_packet(CID, "", 255, 0, 1, &[9; 600]);
        assert_eq!(packet.len(), 638);
        assert_eq!(packet[108], 200);
        assert_eq!(packet[637], 9);
    }

    #[test]
    fn discovery_golden_bytes() {
        let mut want = vec![0x00, 0x10, 0x00, 0x00];
        want.extend_from_slice(b"ASC-E1.17\0\0\0");
        want.extend_from_slice(&[0x70, 0x6e]); // 0x7000 | 110
        want.extend_from_slice(&[0, 0, 0, 8]);
        want.extend_from_slice(&CID);
        want.extend_from_slice(&[0x70, 0x58]); // 0x7000 | 88
        want.extend_from_slice(&[0, 0, 0, 2]);
        want.extend_from_slice(&name("Fraktvlizer"));
        want.extend_from_slice(&[0, 0, 0, 0]);
        want.extend_from_slice(&[0x70, 0x0e]); // 0x7000 | 14
        want.extend_from_slice(&[0, 0, 0, 1]);
        want.extend_from_slice(&[0, 1]); // page 0 of 0..=1
        want.extend_from_slice(&[0, 1, 0, 2, 0x12, 0x34]);
        assert_eq!(discovery_packet(CID, "Fraktvlizer", 0, 1, &[0x1234, 2, 1, 2]), want);
    }

    #[test]
    fn discovery_lists_at_most_512() {
        let universes: Vec<u16> = (1..=600).collect();
        assert_eq!(discovery_packet(CID, "", 0, 0, &universes).len(), LIST_AT + 2 * 512);
    }

    #[test]
    fn data_round_trips() {
        let data: Vec<u8> = (0..=255).cycle().take(512).collect();
        let back = parse_data(&data_packet(CID, "x", 150, 7, 63999, &data)).unwrap();
        assert_eq!(back, SacnDmx { cid: CID, universe: 63999, priority: 150, sequence: 7, terminated: false, data });
    }

    #[test]
    fn parse_reads_a_short_universe() {
        let mut packet = data_packet(CID, "x", 100, 0, 1, &[1, 2, 3]);
        packet[123..125].copy_from_slice(&4u16.to_be_bytes());
        packet.truncate(DATA_AT + 3);
        assert_eq!(parse_data(&packet).unwrap().data, vec![1, 2, 3]);
        packet.truncate(DATA_AT + 2);
        assert_eq!(parse_data(&packet), None);
    }

    #[test]
    fn parse_rejects_what_is_not_plain_levels() {
        let good = data_packet(CID, "x", 100, 0, 1, &[1, 2, 3]);
        assert!(parse_data(&good).is_some());
        let mut wrong_id = good.clone();
        wrong_id[4] = b'X';
        assert_eq!(parse_data(&wrong_id), None);
        let mut wrong_vector = good.clone();
        wrong_vector[21] = 8;
        assert_eq!(parse_data(&wrong_vector), None);
        let mut preview = good.clone();
        preview[112] = PREVIEW;
        assert_eq!(parse_data(&preview), None);
        // a terminated stream is read, to let go of its source
        let mut terminated = good.clone();
        terminated[112] = TERMINATED;
        assert!(parse_data(&terminated).unwrap().terminated);
        let mut start_code = good.clone();
        start_code[125] = 0xdd; // per-channel priority, not levels
        assert_eq!(parse_data(&start_code), None);
        assert_eq!(parse_data(&good[..100]), None);
    }

    #[test]
    fn source_name_is_cut_at_a_character() {
        let long = "ä".repeat(40); // 80 bytes, 2 each
        let packet = data_packet(CID, &long, 100, 0, 1, &[]);
        let field = &packet[44..108];
        assert_eq!(&field[..62], "ä".repeat(31).as_bytes());
        assert_eq!(&field[62..], &[0, 0]);
        let exact = "a".repeat(70);
        assert_eq!(&data_packet(CID, &exact, 100, 0, 1, &[])[44..108], &name(&"a".repeat(63))[..]);
    }

    #[test]
    fn multicast_addresses() {
        assert_eq!(multicast_address(1), Ipv4Addr::new(239, 255, 0, 1));
        assert_eq!(multicast_address(0x1234), Ipv4Addr::new(239, 255, 0x12, 0x34));
    }

    /// D1: the highest priority plays; the same priority keeps the one playing; a source that stops or goes
    /// quiet hands over; a late packet is dropped.
    #[test]
    fn the_highest_priority_source_plays_and_hands_over() {
        let (main, backup) = ([1; 16], [2; 16]);
        let packet =
            |cid, priority, sequence, level: u8| SacnDmx { cid, universe: 1, priority, sequence, terminated: false, data: vec![level; 4] };
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut merge = Merge::default();
        let first = |taken: Option<([u8; CHANNELS], u8)>| taken.map(|(levels, priority)| (levels[0], priority));
        assert_eq!(first(merge.take(&packet(backup, 50, 1, 10), at(0))), Some((10, 50)), "the only source plays");
        assert_eq!(first(merge.take(&packet(main, 100, 1, 200), at(10))), Some((200, 100)), "a higher one takes over");
        assert_eq!(merge.take(&packet(backup, 50, 2, 11), at(20)), None, "the lower one is not played");
        assert_eq!(first(merge.take(&packet(main, 100, 2, 201), at(30))), Some((201, 100)));
        assert_eq!(merge.take(&packet(main, 100, 1, 199), at(40)), None, "a late packet is dropped");
        let other = [3; 16];
        assert_eq!(merge.take(&packet(other, 100, 1, 99), at(50)), None, "the same priority keeps the one playing");
        // the main desk stops: the other at its priority takes over
        let stop = SacnDmx { terminated: true, ..packet(main, 100, 3, 0) };
        assert_eq!(first(merge.take(&stop, at(60))), Some((99, 100)));
        // it goes quiet: past the loss timeout the backup is all that's left
        assert_eq!(first(merge.take(&packet(backup, 50, 3, 12), at(3000))), Some((12, 50)));
    }
}
