//! Enttec DMX USB Pro (widget API 1.44): DMX out of a USB serial port. Builds the messages we write and reads the
//! widget's serial number reply. Pure bytes, no serial port.
//!
//! Every message is 0x7E, a label (what it is), the data length low byte first, the data, then 0xE7.
// shortcut: telling an Enttec apart by its serial number is unused until the device list asks; drop the allow then
#![allow(dead_code)]

const START: u8 = 0x7e;
const END: u8 = 0xe7;
const LABEL_SEND_DMX: u8 = 6;
const LABEL_SERIAL: u8 = 10;
/// The widget refuses a DMX packet with fewer than 24 or more than 512 channels.
const MIN_CHANNELS: usize = 24;
const CHANNELS: usize = 512;

fn message(label: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![START, label];
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out.push(END);
    out
}

/// "Output Only Send DMX Packet Request": the widget sends these levels on its DMX output until the next one. Sends
/// the channels given, padded with zeros to 24 and cut at 512.
pub(crate) fn send_dmx(data: &[u8]) -> Vec<u8> {
    let mut dmx = vec![0]; // START code: plain levels
    dmx.extend_from_slice(&data[..data.len().min(CHANNELS)]);
    dmx.resize(dmx.len().max(1 + MIN_CHANNELS), 0);
    message(LABEL_SEND_DMX, &dmx)
}

/// "Get Widget Serial Number Request": asked of a serial port to find out whether an Enttec answers there.
pub(crate) fn get_serial() -> Vec<u8> {
    message(LABEL_SERIAL, &[])
}

/// Reads the reply to `get_serial`: 4 bytes of BCD, low byte first, so 0x78 0x56 0x34 0x12 is serial 12345678. None
/// for anything else, including a nibble above 9: another device that happened to answer.
pub(crate) fn parse_serial(reply: &[u8]) -> Option<u32> {
    let [START, LABEL_SERIAL, 4, 0, b0, b1, b2, b3, END] = *reply else {
        return None;
    };
    u32::from_le_bytes([b0, b1, b2, b3]).to_be_bytes().iter().try_fold(0u32, |serial, &byte| {
        let (hi, lo) = (byte >> 4, byte & 0x0f);
        (hi <= 9 && lo <= 9).then(|| serial * 100 + u32::from(hi) * 10 + u32::from(lo))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_channels_are_padded_to_24() {
        let mut want = vec![0x7e, 6, 25, 0, 0, 255, 0, 128];
        want.extend_from_slice(&[0; 21]);
        want.push(0xe7);
        assert_eq!(send_dmx(&[255, 0, 128]), want);
    }

    #[test]
    fn a_full_universe() {
        let packet = send_dmx(&[7; 512]);
        assert_eq!(packet.len(), 4 + 513 + 1);
        assert_eq!(&packet[..5], &[0x7e, 6, 0x01, 0x02, 0]);
        assert_eq!(packet[516], 7);
        assert_eq!(packet[517], 0xe7);
    }

    #[test]
    fn more_than_512_is_cut() {
        assert_eq!(send_dmx(&[7; 600]), send_dmx(&[7; 512]));
    }

    #[test]
    fn serial_request_and_reply() {
        assert_eq!(get_serial(), vec![0x7e, 10, 0, 0, 0xe7]);
        assert_eq!(parse_serial(&[0x7e, 10, 4, 0, 0x78, 0x56, 0x34, 0x12, 0xe7]), Some(12345678));
        assert_eq!(parse_serial(&[0x7e, 10, 4, 0, 0x01, 0, 0, 0, 0xe7]), Some(1));
        assert_eq!(parse_serial(&[0x7e, 10, 4, 0, 0x7a, 0x56, 0x34, 0x12, 0xe7]), None);
        assert_eq!(parse_serial(&[0x7e, 6, 4, 0, 0x78, 0x56, 0x34, 0x12, 0xe7]), None);
        assert_eq!(parse_serial(&[0x7e, 10, 4, 0, 0x78, 0x56, 0x34, 0x12]), None);
    }
}
