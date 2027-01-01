//! Sony headphone noise control (MDR v1/v2 over RFCOMM SPP).
//!
//! Frame and command facts follow the MIT-licensed `sony-remote-control` notes
//! and the documented Sony MDR protocol: escaped `3E ... 3C` frames with an
//! additive checksum and per-data-frame ACKs.

use super::device::BtInfo;
use super::linux::{RfcommSocket, find_rfcomm_channel};
use super::{NoiseControl, NoiseMode};
use std::io;
use std::time::{Duration, Instant};

const UUID_V2: &str = "956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
const UUID_V1: &str = "96cc203e-5068-46ad-b32d-e316f5e069ba";

const START: u8 = 0x3e;
const END: u8 = 0x3c;
const ESCAPE: u8 = 0x3d;
const TYPE_DATA_MDR: u8 = 0x0c;
const TYPE_ACK: u8 = 0x01;
const QUIET: Duration = Duration::from_millis(220);
const REPLY_WAIT: Duration = Duration::from_millis(1300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    V1,
    V2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub kind: Kind,
    pub channel: u8,
}

impl Config {
    pub fn new(kind: Kind, channel: u8) -> Config {
        Config { kind, channel }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoiseState {
    pub mode: NoiseMode,
    pub level: u8,
    pub voice: bool,
}

fn escape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 4);
    for byte in data {
        match byte {
            0x3c => out.extend_from_slice(&[ESCAPE, 0x2c]),
            0x3d => out.extend_from_slice(&[ESCAPE, 0x2d]),
            0x3e => out.extend_from_slice(&[ESCAPE, 0x2e]),
            other => out.push(*other),
        }
    }
    out
}

fn unescape(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i] == ESCAPE {
            i += 1;
            let next = *data.get(i)?;
            out.push(match next {
                0x2c => 0x3c,
                0x2d => 0x3d,
                0x2e => 0x3e,
                _ => return None,
            });
        } else {
            out.push(data[i]);
        }
        i += 1;
    }
    Some(out)
}

pub fn pack(payload: &[u8], seq: u8, data_type: u8) -> Vec<u8> {
    let mut body = Vec::with_capacity(7 + payload.len());
    body.push(data_type);
    body.push(seq & 1);
    body.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    body.extend_from_slice(payload);
    let checksum = body.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    body.push(checksum);
    let mut frame = Vec::with_capacity(body.len() + 2);
    frame.push(START);
    frame.extend_from_slice(&escape(&body));
    frame.push(END);
    frame
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub data_type: u8,
    pub seq: u8,
    pub payload: Vec<u8>,
}

#[derive(Default)]
pub struct FrameParser {
    in_frame: bool,
    current: Vec<u8>,
}

impl FrameParser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Frame> {
        let mut out = Vec::new();
        for &byte in bytes {
            match byte {
                START => {
                    self.in_frame = true;
                    self.current.clear();
                }
                END if self.in_frame => {
                    self.in_frame = false;
                    if let Some(frame) = decode_frame(&self.current) {
                        out.push(frame);
                    }
                    self.current.clear();
                }
                _ if self.in_frame => self.current.push(byte),
                _ => {}
            }
        }
        out
    }
}

fn decode_frame(raw: &[u8]) -> Option<Frame> {
    let body = unescape(raw)?;
    if body.len() < 7 {
        return None;
    }
    let checksum = *body.last()?;
    let expected = body[..body.len() - 1]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    if checksum != expected {
        return None;
    }
    let data_type = body[0];
    let seq = body[1] & 1;
    let len = u32::from_be_bytes([body[2], body[3], body[4], body[5]]) as usize;
    let payload_end = 6usize.saturating_add(len);
    if payload_end > body.len() - 1 {
        return None;
    }
    Some(Frame { data_type, seq, payload: body[6..payload_end].to_vec() })
}

fn normalize_level(level: u8) -> u8 {
    level.clamp(1, 20)
}

/// Parses the MDR v2 ambient sound status payload (`67 17 ...`).
pub fn parse_v2(payload: &[u8]) -> Option<NoiseState> {
    if payload.len() < 7 || payload[0] != 0x67 || payload[1] != 0x17 {
        return None;
    }
    let on = payload[3] == 0x01;
    let ambient = payload[4] == 0x01;
    let mode = if !on {
        NoiseMode::Off
    } else if ambient {
        NoiseMode::Transparency
    } else {
        NoiseMode::Anc
    };
    Some(NoiseState {
        mode,
        level: normalize_level(payload[6]),
        voice: payload[5] == 0x01,
    })
}

/// Parses the MDR v1 ambient sound status payload (`67 02 ...`).
pub fn parse_v1(payload: &[u8]) -> Option<NoiseState> {
    if payload.len() < 8 || payload[0] != 0x67 || payload[1] != 0x02 {
        return None;
    }
    let effect = payload[2] == 0x01;
    let nc_value = payload[4];
    let asm_amount = payload[7].min(20);
    let mode = if !effect {
        NoiseMode::Off
    } else if nc_value != 0 && asm_amount == 0 {
        NoiseMode::Anc
    } else {
        NoiseMode::Transparency
    };
    Some(NoiseState {
        mode,
        level: normalize_level(if asm_amount == 0 { 12 } else { asm_amount }),
        voice: payload[6] == 0x01,
    })
}

pub fn set_payload(kind: Kind, state: &NoiseState) -> Vec<u8> {
    let level = normalize_level(state.level);
    let enabled = if state.mode == NoiseMode::Off { 0x00 } else { 0x01 };
    let voice = if state.voice { 0x01 } else { 0x00 };
    match kind {
        Kind::V2 => vec![
            0x68,
            0x17,
            0x01,
            enabled,
            if state.mode == NoiseMode::Transparency { 0x01 } else { 0x00 },
            voice,
            level,
        ],
        Kind::V1 => vec![
            0x68,
            0x02,
            enabled,
            0x02,
            if state.mode == NoiseMode::Anc { 0x02 } else { 0x00 },
            0x01,
            voice,
            if state.mode == NoiseMode::Transparency { level } else { 0x00 },
        ],
    }
}

struct Client {
    socket: RfcommSocket,
    parser: FrameParser,
    seq: u8,
}

impl Client {
    fn open(mac: &str, config: Config) -> Result<Client, String> {
        let socket = RfcommSocket::connect(mac, config.channel, Duration::from_millis(1300))?;
        Ok(Client { socket, parser: FrameParser::default(), seq: 0 })
    }

    fn send(&self, payload: &[u8], data_type: u8, seq: u8) -> Result<(), String> {
        self.socket
            .send(&pack(payload, seq, data_type))
            .map_err(|e| format!("Could not talk to Sony headset: {e}"))
    }

    fn exchange(&mut self, payload: &[u8], wait: Duration) -> Result<Vec<Frame>, String> {
        let seq = self.seq;
        self.send(payload, TYPE_DATA_MDR, seq)?;
        self.seq ^= 1;
        let deadline = Instant::now() + wait;
        let mut frames = Vec::new();
        let mut seen: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut last_rx: Option<Instant> = None;
        let mut buffer = [0u8; 2048];
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            if let Some(last) = last_rx {
                if now.duration_since(last) >= QUIET {
                    break;
                }
            }
            let slice = QUIET.min(deadline.saturating_duration_since(now));
            self.socket.set_timeout(slice.max(Duration::from_millis(10))).map_err(|e| e.to_string())?;
            match self.socket.recv(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    last_rx = Some(Instant::now());
                    for frame in self.parser.feed(&buffer[..n]) {
                        if frame.data_type == TYPE_ACK {
                            continue;
                        }
                        // Data frames must be acknowledged with the flipped sequence bit.
                        let _ = self.send(&[], TYPE_ACK, frame.seq ^ 1);
                        let key = (frame.seq, frame.payload.clone());
                        if !seen.contains(&key) {
                            seen.push(key);
                            frames.push(frame);
                        }
                    }
                }
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    if last_rx.is_some() {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(format!("Sony headset connection failed: {error}")),
            }
        }
        Ok(frames)
    }

    fn query(&mut self, kind: Kind) -> Result<NoiseState, String> {
        let request: [u8; 2] = match kind {
            Kind::V2 => [0x66, 0x17],
            Kind::V1 => [0x66, 0x02],
        };
        let frames = self.exchange(&request, REPLY_WAIT)?;
        for frame in frames {
            let state = match kind {
                Kind::V2 => parse_v2(&frame.payload),
                Kind::V1 => parse_v1(&frame.payload),
            };
            if let Some(state) = state {
                return Ok(state);
            }
        }
        Err("Sony headset did not report its noise control state".into())
    }

    fn apply(&mut self, kind: Kind, mode: NoiseMode) -> Result<NoiseState, String> {
        let current = self.query(kind)?;
        let next = NoiseState { mode, ..current };
        self.exchange(&set_payload(kind, &next), Duration::from_millis(600))?;
        std::thread::sleep(Duration::from_millis(60));
        self.query(kind)
    }
}

pub fn resolve(mac: &str, info: &BtInfo) -> Option<Config> {
    let v2_known = info.has_uuid(UUID_V2);
    let v1_known = info.has_uuid(UUID_V1);
    let mut order = Vec::new();
    if v2_known || !v1_known {
        order.push((Kind::V2, UUID_V2));
    }
    if v1_known || !v2_known {
        order.push((Kind::V1, UUID_V1));
    }
    for (kind, uuid) in order {
        if let Some(channel) = find_rfcomm_channel(mac, uuid) {
            return Some(Config::new(kind, channel));
        }
    }
    // Some firmware does not expose SDP records until paired with a phone; try
    // the common Sony SPP channel and verify by querying noise state below.
    let text = info.searchable();
    let looks_v2 = v2_known
        || ["wh-1000xm5", "wh-1000xm6", "wf-1000xm5", "ult wear", "linkbuds s", "wh-ch720n"]
            .iter()
            .any(|key| text.contains(key));
    let kind = if v1_known || !looks_v2 { Kind::V1 } else { Kind::V2 };
    if looks_v2 || v1_known || ["wh-", "wf-", "1000x", "linkbuds", "ult wear"].iter().any(|key| text.contains(key)) {
        Some(Config::new(kind, 9))
    } else {
        None
    }
}

pub fn query(mac: &str, config: &Config, name: &str) -> Result<NoiseControl, String> {
    let mut client = Client::open(mac, *config)?;
    let state = client.query(config.kind)?;
    Ok(NoiseControl {
        device: name.to_string(),
        family: "Sony",
        modes: vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency],
        mode: state.mode,
    })
}

pub fn set_mode(mac: &str, config: &Config, name: &str, mode: NoiseMode) -> Result<NoiseControl, String> {
    if !matches!(mode, NoiseMode::Off | NoiseMode::Anc | NoiseMode::Transparency) {
        return Err("This Sony headset does not offer that noise mode.".into());
    }
    let mut client = Client::open(mac, *config)?;
    let state = client.apply(config.kind, mode)?;
    Ok(NoiseControl {
        device: name.to_string(),
        family: "Sony",
        modes: vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency],
        mode: state.mode,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_and_unpacks_escaped_frame() {
        let raw = pack(&[0x66, 0x17], 0, TYPE_DATA_MDR);
        assert_eq!(raw[0], START);
        assert_eq!(*raw.last().unwrap(), END);
        // Magic payload bytes are escaped: none of 3c/3d/3e appear inside.
        let body = &raw[1..raw.len() - 1];
        let mut i = 0;
        while i < body.len() {
            let byte = body[i];
            if byte == ESCAPE {
                assert!(matches!(body[i + 1], 0x2c | 0x2d | 0x2e));
                i += 2;
            } else {
                assert!(!matches!(byte, START | END | ESCAPE));
                i += 1;
            }
        }
        let mut parser = FrameParser::default();
        let frames = parser.feed(&raw);
        assert_eq!(frames, vec![Frame { data_type: TYPE_DATA_MDR, seq: 0, payload: vec![0x66, 0x17] }]);
    }

    #[test]
    fn parser_handles_split_and_garbage() {
        let raw = pack(&[0x66, 0x17], 1, TYPE_DATA_MDR);
        let mut parser = FrameParser::default();
        assert!(parser.feed(&[0x00, 0x7f]).is_empty());
        assert!(parser.feed(&raw[..4]).is_empty());
        assert_eq!(parser.feed(&raw[4..]).len(), 1);
    }

    #[test]
    fn parses_v2_noise_state() {
        let state = parse_v2(&[0x67, 0x17, 0x01, 0x01, 0x01, 0x00, 0x0e]).unwrap();
        assert_eq!(state.mode, NoiseMode::Transparency);
        assert_eq!(state.level, 14);
        assert!(!state.voice);
        let off = parse_v2(&[0x67, 0x17, 0x01, 0x00, 0x00, 0x01, 0x05]).unwrap();
        assert_eq!(off.mode, NoiseMode::Off);
        let anc = parse_v2(&[0x67, 0x17, 0x01, 0x01, 0x00, 0x00, 0x00]).unwrap();
        assert_eq!(anc.mode, NoiseMode::Anc);
        assert_eq!(anc.level, 1);
    }

    #[test]
    fn parses_v1_noise_state() {
        let anc = parse_v1(&[0x67, 0x02, 0x01, 0x02, 0x02, 0x01, 0x00, 0x00]).unwrap();
        assert_eq!(anc.mode, NoiseMode::Anc);
        let trans = parse_v1(&[0x67, 0x02, 0x01, 0x02, 0x00, 0x01, 0x00, 0x0c]).unwrap();
        assert_eq!(trans.mode, NoiseMode::Transparency);
        assert_eq!(trans.level, 12);
        let off = parse_v1(&[0x67, 0x02, 0x00, 0x02, 0x00, 0x01, 0x00, 0x00]).unwrap();
        assert_eq!(off.mode, NoiseMode::Off);
    }

    #[test]
    fn builds_set_payloads() {
        let base = NoiseState { mode: NoiseMode::Anc, level: 12, voice: false };
        assert_eq!(set_payload(Kind::V2, &base), vec![0x68, 0x17, 0x01, 0x01, 0x00, 0x00, 0x0c]);
        let trans = NoiseState { mode: NoiseMode::Transparency, level: 15, voice: false };
        assert_eq!(set_payload(Kind::V2, &trans), vec![0x68, 0x17, 0x01, 0x01, 0x01, 0x00, 0x0f]);
        let off = NoiseState { mode: NoiseMode::Off, level: 12, voice: false };
        assert_eq!(set_payload(Kind::V2, &off), vec![0x68, 0x17, 0x01, 0x00, 0x00, 0x00, 0x0c]);
        assert_eq!(set_payload(Kind::V1, &trans), vec![0x68, 0x02, 0x01, 0x02, 0x00, 0x01, 0x00, 0x0f]);
    }
}