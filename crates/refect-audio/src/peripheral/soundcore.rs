//! Anker Soundcore noise control over RFCOMM.
//!
//! Framing, checksums and the sound-modes command follow the MIT-licensed
//! `soundcore-linux` protocol notes, live-verified on Soundcore Q20i (A3004).

use super::device::BtInfo;
use super::linux::{RfcommSocket, find_rfcomm_channel};
use super::{NoiseControl, NoiseMode};
use std::io;
use std::time::{Duration, Instant};

const VENDOR_UUID: &str = "0cf12d31-fac3-4553-bd80-d6832e7b3004";
const OUTBOUND_HEADER: [u8; 5] = [0x08, 0xee, 0x00, 0x00, 0x00];
const INBOUND_HEADER: [u8; 5] = [0x09, 0xff, 0x00, 0x00, 0x01];
const MIN_PACKET: usize = 10;
const MAX_PACKET: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub channel: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SoundModes {
    ambient: u8,
    nc_mode: u8,
    trans_mode: u8,
    custom: u8,
}

fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

pub fn encode(group: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let total = OUTBOUND_HEADER.len() + 2 + 2 + payload.len() + 1;
    let mut packet = Vec::with_capacity(total);
    packet.extend_from_slice(&OUTBOUND_HEADER);
    packet.push(group);
    packet.push(id);
    packet.extend_from_slice(&(total as u16).to_le_bytes());
    packet.extend_from_slice(payload);
    let sum = checksum(&packet);
    packet.push(sum);
    packet
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inbound {
    pub group: u8,
    pub id: u8,
    pub body: Vec<u8>,
}

impl Inbound {
    fn command(&self) -> (u8, u8) {
        (self.group, self.id)
    }
}

#[derive(Default)]
pub struct Deframer {
    buffer: Vec<u8>,
}

impl Deframer {
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Inbound> {
        self.buffer.extend_from_slice(chunk);
        if self.buffer.len() > MAX_PACKET * 4 {
            let excess = self.buffer.len() - MAX_PACKET * 4;
            self.buffer.drain(..excess);
        }
        let mut out = Vec::new();
        while self.buffer.len() >= INBOUND_HEADER.len() {
            let Some(offset) = find_subslice(&self.buffer, &INBOUND_HEADER) else {
                let keep = INBOUND_HEADER.len() - 1;
                if self.buffer.len() > keep {
                    let excess = self.buffer.len() - keep;
                    self.buffer.drain(..excess);
                }
                break;
            };
            if offset > 0 {
                self.buffer.drain(..offset);
            }
            if self.buffer.len() < MIN_PACKET {
                break;
            }
            let total = u16::from_le_bytes([self.buffer[7], self.buffer[8]]) as usize;
            if !(MIN_PACKET..=MAX_PACKET).contains(&total) {
                self.buffer.drain(..1);
                continue;
            }
            if self.buffer.len() < total {
                break;
            }
            let packet = self.buffer[..total].to_vec();
            if checksum(&packet[..total - 1]) != packet[total - 1] {
                self.buffer.drain(..1);
                continue;
            }
            self.buffer.drain(..total);
            out.push(Inbound {
                group: packet[5],
                id: packet[6],
                body: packet[9..total - 1].to_vec(),
            });
        }
        out
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn parse_modes(body: &[u8]) -> Option<SoundModes> {
    if body.len() < 4 {
        return None;
    }
    let ambient = body[0];
    if ambient > 2 {
        return None;
    }
    Some(SoundModes { ambient, nc_mode: body[1], trans_mode: body[2], custom: body[3] })
}

fn parse_state(body: &[u8]) -> Option<SoundModes> {
    if body.len() < 39 {
        return None;
    }
    parse_modes(&body[35..39])
}

fn mode_from_ambient(ambient: u8) -> Option<NoiseMode> {
    match ambient {
        0 => Some(NoiseMode::Anc),
        1 => Some(NoiseMode::Transparency),
        2 => Some(NoiseMode::Off),
        _ => None,
    }
}

fn ambient_from_mode(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Anc => Some(0),
        NoiseMode::Transparency => Some(1),
        NoiseMode::Off => Some(2),
        NoiseMode::Adaptive => None,
    }
}

struct Session {
    socket: RfcommSocket,
    deframer: Deframer,
}

impl Session {
    fn open(mac: &str, channel: u8) -> Result<Session, String> {
        let socket = RfcommSocket::connect(mac, channel, Duration::from_millis(1200))?;
        Ok(Session { socket, deframer: Deframer::default() })
    }

    fn send(&self, group: u8, id: u8, payload: &[u8]) -> Result<(), String> {
        self.socket
            .send(&encode(group, id, payload))
            .map_err(|e| format!("Could not talk to Soundcore headset: {e}"))
    }

    fn wait_for(&mut self, command: (u8, u8), timeout: Duration) -> Result<Option<Inbound>, String> {
        let deadline = Instant::now() + timeout;
        let mut buffer = [0u8; 1024];
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let slice = (deadline - now).min(Duration::from_millis(200)).max(Duration::from_millis(10));
            self.socket.set_timeout(slice).map_err(|e| e.to_string())?;
            match self.socket.recv(&mut buffer) {
                Ok(0) => return Err("Soundcore headset closed the control channel".into()),
                Ok(n) => {
                    for packet in self.deframer.feed(&buffer[..n]) {
                        if packet.command() == command {
                            return Ok(Some(packet));
                        }
                    }
                }
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(format!("Soundcore headset connection failed: {error}")),
            }
        }
    }

    fn request_modes(&mut self) -> Result<SoundModes, String> {
        self.send(0x01, 0x01, &[])?;
        let packet = self
            .wait_for((0x01, 0x01), Duration::from_millis(1200))?
            .ok_or("Soundcore headset did not report its noise control state")?;
        parse_state(&packet.body).ok_or_else(|| "Soundcore headset answered with an unknown state layout".to_string())
    }

    fn set_modes(&mut self, modes: SoundModes) -> Result<(), String> {
        let payload = [modes.ambient, modes.nc_mode, modes.trans_mode, modes.custom];
        self.send(0x06, 0x81, &payload)?;
        self.wait_for((0x06, 0x81), Duration::from_millis(1000))?
            .ok_or_else(|| "Soundcore headset did not confirm the noise mode change.".to_string())?;
        Ok(())
    }
}

fn probe_channel(mac: &str, channel: u8) -> Option<bool> {
    let socket = RfcommSocket::connect(mac, channel, Duration::from_millis(350)).ok()?;
    let mut session = Session { socket, deframer: Deframer::default() };
    session.send(0x01, 0x01, &[]).ok()?;
    match session.wait_for((0x01, 0x01), Duration::from_millis(800)) {
        Ok(Some(packet)) => Some(parse_state(&packet.body).is_some()),
        _ => Some(false),
    }
}

pub fn resolve(mac: &str, _info: &BtInfo) -> Option<Config> {
    if let Some(channel) = find_rfcomm_channel(mac, VENDOR_UUID) {
        if (1..=30).contains(&channel) && probe_channel(mac, channel) == Some(true) {
            return Some(Config { channel });
        }
    }
    let mut candidates = vec![6u8, 2];
    candidates.extend((1..=20u8).filter(|channel| *channel != 6 && *channel != 2));
    for channel in candidates {
        if probe_channel(mac, channel) == Some(true) {
            return Some(Config { channel });
        }
    }
    None
}

fn control(name: &str, modes: SoundModes) -> Result<NoiseControl, String> {
    let mode = mode_from_ambient(modes.ambient).ok_or("Soundcore headset reported an unknown noise mode")?;
    Ok(NoiseControl {
        device: name.to_string(),
        family: "Soundcore",
        modes: vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency],
        mode,
    })
}

pub fn query(mac: &str, config: &Config, name: &str) -> Result<NoiseControl, String> {
    let mut session = Session::open(mac, config.channel)?;
    let modes = session.request_modes()?;
    control(name, modes)
}

pub fn set_mode(mac: &str, config: &Config, name: &str, mode: NoiseMode) -> Result<NoiseControl, String> {
    let ambient = ambient_from_mode(mode).ok_or("This Soundcore headset does not offer that noise mode.")?;
    let mut session = Session::open(mac, config.channel)?;
    let mut modes = session.request_modes()?;
    modes.ambient = ambient;
    session.set_modes(modes)?;
    control(name, modes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_inbound(group: u8, id: u8, body: &[u8]) -> Vec<u8> {
        let total = INBOUND_HEADER.len() + 2 + 2 + body.len() + 1;
        let mut packet = Vec::new();
        packet.extend_from_slice(&INBOUND_HEADER);
        packet.push(group);
        packet.push(id);
        packet.extend_from_slice(&(total as u16).to_le_bytes());
        packet.extend_from_slice(body);
        let sum = checksum(&packet);
        packet.push(sum);
        packet
    }

    #[test]
    fn encodes_outbound_frame() {
        let packet = encode(0x01, 0x01, &[]);
        assert_eq!(packet, vec![0x08, 0xee, 0x00, 0x00, 0x00, 0x01, 0x01, 0x0a, 0x00, 0x02]);
        let set = encode(0x06, 0x81, &[0, 0, 0, 0]);
        assert_eq!(&set[..7], &[0x08, 0xee, 0x00, 0x00, 0x00, 0x06, 0x81]);
        assert_eq!(u16::from_le_bytes([set[7], set[8]]) as usize, set.len());
        assert_eq!(checksum(&set[..set.len() - 1]), *set.last().unwrap());
    }

    #[test]
    fn deframes_split_and_bad_checksum() {
        let one = sample_inbound(0x01, 0x01, &[1, 2, 3]);
        let mut bad = sample_inbound(0x06, 0x01, &[4, 5]);
        let last = bad.len() - 1;
        bad[last] ^= 0xff;
        let mut deframer = Deframer::default();
        assert!(deframer.feed(&[0, 7, 9]).is_empty());
        assert!(deframer.feed(&one[..5]).is_empty());
        let packets = deframer.feed(&one[5..]);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].group, 0x01);
        assert_eq!(packets[0].body, vec![1, 2, 3]);
        assert!(deframer.feed(&bad).is_empty());
        let mut good = sample_inbound(0x01, 0x01, &[9]);
        good.extend_from_slice(&bad);
        let packets = deframer.feed(&good);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].body, vec![9]);
    }

    #[test]
    fn parses_state_sound_modes() {
        let mut body = vec![0u8; 61];
        body[35] = 1; // transparency
        body[36] = 0;
        body[37] = 1; // vocal
        body[38] = 0;
        let modes = parse_state(&body).unwrap();
        assert_eq!(mode_from_ambient(modes.ambient), Some(NoiseMode::Transparency));
        assert_eq!(modes.trans_mode, 1);
        assert!(parse_state(&body[..38]).is_none());
        body[35] = 9;
        assert!(parse_state(&body).is_none());
    }
}