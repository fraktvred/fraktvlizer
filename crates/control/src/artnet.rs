//! Art-Net 4: DMX lighting over UDP. Builds the packets we send (ArtDmx, ArtSync, ArtPoll) and reads the ones we
//! receive (ArtDmx, ArtPollReply). Pure bytes, no sockets.
//!
//! Every packet starts with the id "Art-Net\0" and a 16-bit opcode sent low byte first; most then carry the protocol
//! version (14) high byte first. A DMX universe is named by a 15-bit port address: Net (7 bits), Sub-Net (4 bits) and
//! Universe (4 bits), the last two together called SubUni.

/// The UDP port every Art-Net node listens and sends on.
pub(crate) const PORT: u16 = 6454;

const ID: &[u8; 8] = b"Art-Net\0";
const VERSION: u16 = 14;
const OP_POLL: u16 = 0x2000;
const OP_POLL_REPLY: u16 = 0x2100;
const OP_DMX: u16 = 0x5000;
const OP_SYNC: u16 = 0x5200;
/// Bytes before the channel data in an ArtDmx.
const DMX_HEADER: usize = 18;
/// What a universe holds.
const CHANNELS: usize = 512;
/// The full ArtPollReply is 239 bytes; older nodes stop after the MAC address at 207, and we read nothing past 194.
const POLL_REPLY_MIN: usize = 207;

/// The id, the opcode and the protocol version: the head of every packet we send.
fn head(op: u16) -> Vec<u8> {
    let mut packet = ID.to_vec();
    packet.extend_from_slice(&op.to_le_bytes());
    packet.extend_from_slice(&VERSION.to_be_bytes());
    packet
}

/// Whether `packet` is an Art-Net packet with this opcode.
fn is(packet: &[u8], op: u16) -> bool {
    packet.len() >= 10 && packet[..8] == ID[..] && packet[8..10] == op.to_le_bytes()
}

/// One universe of channel levels. `sequence` 1..=255 lets a node put packets that crossed on the network back in
/// order; 0 turns that off. `port` is the 15-bit port address (higher bits are dropped).
pub(crate) fn art_dmx(sequence: u8, port: u16, data: &[u8]) -> Vec<u8> {
    let data = &data[..data.len().min(CHANNELS)];
    // The length must be even and at least 2: nodes may drop a packet that breaks that.
    let length = data.len().max(2).next_multiple_of(2);
    let mut packet = head(OP_DMX);
    packet.extend_from_slice(&[sequence, 0, port as u8, (port >> 8) as u8 & 0x7f]);
    packet.extend_from_slice(&(length as u16).to_be_bytes());
    packet.extend_from_slice(data);
    packet.resize(DMX_HEADER + length, 0);
    packet
}

/// Tells every node to show the ArtDmx it holds now, so universes sent one after another change in the same frame.
/// A node that has seen one ArtSync waits for the next before showing new data, so keep sending it once started.
pub(crate) fn art_sync() -> Vec<u8> {
    let mut packet = head(OP_SYNC);
    packet.extend_from_slice(&[0, 0]); // Aux1, Aux2
    packet
}

/// Asks every node on the network to answer with an ArtPollReply. Flags 0: answer only polls, not every change;
/// DiagPriority 0: no diagnostics wanted. The 14-byte form: Art-Net 4 nodes read missing fields as zero, and its
/// target port range is off without them, so every node answers, and Art-Net 3 nodes understand it too.
pub(crate) fn art_poll() -> Vec<u8> {
    let mut packet = head(OP_POLL);
    packet.extend_from_slice(&[0, 0]); // Flags, DiagPriority
    packet
}

/// A universe of levels received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dmx {
    pub(crate) port: u16,
    pub(crate) sequence: u8,
    pub(crate) data: Vec<u8>,
}

/// Reads an ArtDmx; None for anything else or one whose length runs past the packet.
pub(crate) fn parse_dmx(packet: &[u8]) -> Option<Dmx> {
    if !is(packet, OP_DMX) || packet.len() < DMX_HEADER {
        return None;
    }
    let length = u16::from_be_bytes([packet[16], packet[17]]) as usize;
    let data = packet.get(DMX_HEADER..DMX_HEADER + length.min(CHANNELS))?;
    Some(Dmx { port: u16::from(packet[15] & 0x7f) << 8 | u16::from(packet[14]), sequence: packet[12], data: data.to_vec() })
}

/// A node that answered a poll: where it is, what it is called, and which universes it can play and send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub ip: [u8; 4],
    pub name: String,
    /// Port addresses it turns into DMX on its outputs (what we send it).
    pub ports_out: Vec<u16>,
    /// Port addresses it sends onto the network from its DMX inputs.
    pub ports_in: Vec<u16>,
}

/// Reads an ArtPollReply. A node with more than four ports answers with several replies (one per BindIndex), each
/// read on its own here.
pub(crate) fn parse_poll_reply(packet: &[u8]) -> Option<Node> {
    if !is(packet, OP_POLL_REPLY) || packet.len() < POLL_REPLY_MIN {
        return None;
    }
    let text = |bytes: &[u8]| {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).trim().to_string()
    };
    let long = text(&packet[44..108]);
    let name = if long.is_empty() { text(&packet[26..44]) } else { long };
    // The upper bits of a port address are shared by the node's ports; each port adds its own Universe nibble.
    let base = u16::from(packet[18] & 0x7f) << 8 | u16::from(packet[19] & 0x0f) << 4;
    let ports = usize::from(packet[173]).min(4);
    let (mut ports_out, mut ports_in) = (Vec::new(), Vec::new());
    for i in 0..ports {
        let kind = packet[174 + i];
        if kind & 0x80 != 0 {
            ports_out.push(base | u16::from(packet[190 + i] & 0x0f));
        }
        if kind & 0x40 != 0 {
            ports_in.push(base | u16::from(packet[186 + i] & 0x0f));
        }
    }
    Some(Node { ip: packet[10..14].try_into().ok()?, name, ports_out, ports_in })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const HEAD: [u8; 8] = [b'A', b'r', b't', b'-', b'N', b'e', b't', 0];

    #[test]
    fn art_dmx_golden_bytes() {
        let mut want = HEAD.to_vec();
        want.extend_from_slice(&[0x00, 0x50, 0, 14, 7, 0, 0x23, 0x01, 0, 4, 255, 0, 128, 0]);
        assert_eq!(art_dmx(7, 0x0123, &[255, 0, 128]), want);
    }

    #[test]
    fn sync_and_poll_golden_bytes() {
        let mut sync = HEAD.to_vec();
        sync.extend_from_slice(&[0x00, 0x52, 0, 14, 0, 0]);
        assert_eq!(art_sync(), sync);
        let mut poll = HEAD.to_vec();
        poll.extend_from_slice(&[0x00, 0x20, 0, 14, 0, 0]);
        assert_eq!(art_poll(), poll);
    }

    #[test]
    fn dmx_round_trips() {
        for port in [0, 1, 0x0f, 0x10, 0x0123, 0x7f00, 0x7fff] {
            let data: Vec<u8> = (0..=255).collect();
            let back = parse_dmx(&art_dmx(9, port, &data)).unwrap();
            assert_eq!(back, Dmx { port, sequence: 9, data });
        }
    }

    #[test]
    fn dmx_rejects_what_is_not_a_good_art_dmx() {
        let good = art_dmx(1, 3, &[1, 2, 3, 4]);
        let mut wrong_id = good.clone();
        wrong_id[0] = b'X';
        assert_eq!(parse_dmx(&wrong_id), None);
        let mut wrong_op = good.clone();
        wrong_op[9] = 0x52;
        assert_eq!(parse_dmx(&wrong_op), None);
        let mut too_long = good.clone();
        too_long[17] = 6;
        assert_eq!(parse_dmx(&too_long), None);
        assert_eq!(parse_dmx(&good[..10]), None);
    }

    #[test]
    fn dmx_pads_and_truncates() {
        let empty = art_dmx(0, 0, &[]);
        assert_eq!(empty.len(), DMX_HEADER + 2);
        assert_eq!(&empty[16..], &[0, 2, 0, 0]);
        let long = art_dmx(0, 0, &[7; 600]);
        assert_eq!(long.len(), DMX_HEADER + 512);
        assert_eq!(&long[16..18], &[2, 0]);
    }

    /// A node at 2.0.0.10 with one output (port 0:0:1) and one input (0:0:2); dmx.rs's tests send it too.
    pub(crate) fn reply() -> Vec<u8> {
        let mut packet = vec![0; 239];
        packet[..8].copy_from_slice(&HEAD);
        packet[8..10].copy_from_slice(&[0x00, 0x21]);
        packet[10..14].copy_from_slice(&[2, 0, 0, 10]);
        packet[26..30].copy_from_slice(b"Node");
        packet[44..54].copy_from_slice(b"DMX-Node 4");
        packet[173] = 2;
        packet[174] = 0x80; // port 1 outputs DMX
        packet[175] = 0x40; // port 2 takes DMX in
        packet[187] = 2; // SwIn of port 2
        packet[190] = 1; // SwOut of port 1
        packet
    }

    #[test]
    fn poll_reply_reads_a_node() {
        let want = Node { ip: [2, 0, 0, 10], name: "DMX-Node 4".into(), ports_out: vec![1], ports_in: vec![2] };
        assert_eq!(parse_poll_reply(&reply()), Some(want));
        assert_eq!(parse_poll_reply(&reply()[..207]).map(|n| n.ports_out), Some(vec![1]));
        assert_eq!(parse_poll_reply(&reply()[..100]), None);
    }

    #[test]
    fn poll_reply_falls_back_to_the_short_name_and_uses_net_and_sub_net() {
        let mut packet = reply();
        packet[44..108].fill(0);
        packet[18] = 0x81; // Net 1, the top bit is not part of it
        packet[19] = 0x32; // Sub-Net 2, the high nibble is not part of it
        let node = parse_poll_reply(&packet).unwrap();
        assert_eq!(node.name, "Node");
        assert_eq!(node.ports_out, vec![0x0121]);
        assert_eq!(node.ports_in, vec![0x0122]);
    }
}
