//! Samsung Galaxy Buds noise control over RFCOMM.
//!
//! Frame format: `FD <len_lo> <len_hi> <msg_id> <payload> <crc16_lo> <crc16_hi> DD`.
//! The length field's low 10 bits count msg_id, payload and the two CRC bytes;
//! CRC-16/XMODEM covers msg_id and payload. The Buds report current noise mode
//! in the extended status frame (`0x61`), and noise control is set with `0x79`.

use super::device::BtInfo;
use super::linux::{RfcommSocket, find_rfcomm_channel};
use super::{NoiseControl, NoiseMode};
use std::io;
use std::time::{Duration, Instant};

const UUID: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";
const SOM: u8 = 0xfd;
const EOM: u8 = 0xdd;
const LENGTH_MASK: usize = 0x3ff;
const MIN_INNER: usize = 3;
const MIN_FRAME: usize = 7;
const MSG_EXTENDED_STATUS: u8 = 0x61;
const MSG_SET_NOISE: u8 = 0x79;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub channel: u8,
}

pub fn crc16_xmodem(bytes: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in bytes {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub msg_id: u8,
    pub payload: Vec<u8>,
    pub response: bool,
}

pub fn encode(msg_id: u8, payload: &[u8], response: bool) -> Vec<u8> {
    let inner = 1 + payload.len() + 2;
    let length = (inner as u16 & LENGTH_MASK as u16) | if response { 0x1000 } else { 0 };
    let mut out = Vec::with_capacity(4 + inner);
    out.push(SOM);
    out.extend_from_slice(&length.to_le_bytes());
    out.push(msg_id);
    out.extend_from_slice(payload);
    let crc = crc16_xmodem(&out[3..]);
    out.extend_from_slice(&crc.to_le_bytes());
    out.push(EOM);
    out
}

pub fn decode(bytes: &[u8]) -> Option<Frame> {
    if bytes.len() < MIN_FRAME || bytes[0] != SOM {
        return None;
    }
    let raw_len = u16::from_le_bytes([bytes[1], bytes[2]]);
    let length = raw_len as usize & LENGTH_MASK;
    if length < MIN_INNER || bytes.len() != 4 + length || bytes[3 + length] != EOM {
        return None;
    }
    let crc_offset = 1 + length;
    let actual = u16::from_le_bytes([bytes[crc_offset], bytes[crc_offset + 1]]);
    if actual != crc16_xmodem(&bytes[3..3 + length - 2]) {
        return None;
    }
    Some(Frame {
        msg_id: bytes[3],
        payload: bytes[4..crc_offset].to_vec(),
        response: raw_len & 0x1000 != 0,
    })
}

#[derive(Default)]
pub struct Deframer {
    buffer: Vec<u8>,
}

impl Deframer {
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Frame> {
        self.buffer.extend_from_slice(chunk);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buffer.iter().position(|byte| *byte == SOM) else {
                self.buffer.clear();
                break;
            };
            if start > 0 {
                self.buffer.drain(..start);
            }
            if self.buffer.len() < 3 {
                break;
            }
            let raw_len = u16::from_le_bytes([self.buffer[1], self.buffer[2]]);
            let length = raw_len as usize & LENGTH_MASK;
            if length < MIN_INNER {
                self.buffer.drain(..1);
                continue;
            }
            let total = 4 + length;
            if self.buffer.len() < total {
                break;
            }
            if self.buffer[3 + length] != EOM {
                self.buffer.drain(..1);
                continue;
            }
            if let Some(frame) = decode(&self.buffer[..total]) {
                out.push(frame);
                self.buffer.drain(..total);
            } else {
                self.buffer.drain(..1);
            }
        }
        out
    }
}

fn mode_from_byte(byte: u8) -> Option<NoiseMode> {
    match byte {
        0x00 => Some(NoiseMode::Off),
        0x01 => Some(NoiseMode::Anc),
        0x02 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn mode_byte(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(0x00),
        NoiseMode::Anc => Some(0x01),
        NoiseMode::Transparency => Some(0x02),
        NoiseMode::Adaptive => None,
    }
}

/// Extracts the current noise mode from an extended status (`0x61`) payload.
pub fn mode_from_status(payload: &[u8]) -> Option<NoiseMode> {
    payload
        .get(10)
        .copied()
        .filter(|mode| *mode <= 2)
        .or_else(|| payload.get(11).copied().filter(|mode| *mode <= 2))
        .and_then(mode_from_byte)
}

fn has_noise_control(info: &BtInfo) -> bool {
    let name = info.display_name().trim().to_ascii_lowercase();
    // The original Galaxy Buds and Buds+ have no active noise cancellation.
    if name.contains("buds+") || name == "galaxy buds" || name == "galaxy buds (2019)" {
        return false;
    }
    true
}

pub fn resolve(mac: &str, info: &BtInfo) -> Option<Config> {
    if !has_noise_control(info) {
        return None;
    }
    let channel = find_rfcomm_channel(mac, UUID)?;
    if (1..=30).contains(&channel) {
        Some(Config { channel })
    } else {
        None
    }
}

fn control(name: &str, mode: NoiseMode) -> NoiseControl {
    NoiseControl {
        device: name.to_string(),
        family: "Galaxy Buds",
        modes: vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency],
        mode,
    }
}

struct Session {
    socket: RfcommSocket,
    deframer: Deframer,
}

impl Session {
    fn open(mac: &str, channel: u8) -> Result<Session, String> {
        let socket = RfcommSocket::connect(mac, channel, Duration::from_millis(1300))?;
        Ok(Session { socket, deframer: Deframer::default() })
    }

    fn read_status(&mut self, timeout: Duration) -> Result<NoiseMode, String> {
        let deadline = Instant::now() + timeout;
        let mut buffer = [0u8; 1024];
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err("Galaxy Buds did not report their noise control state.".into());
            }
            let slice = (deadline - now).min(Duration::from_millis(200)).max(Duration::from_millis(10));
            self.socket.set_timeout(slice).map_err(|e| e.to_string())?;
            match self.socket.recv(&mut buffer) {
                Ok(0) => return Err("Galaxy Buds closed the control channel".into()),
                Ok(n) => {
                    for frame in self.deframer.feed(&buffer[..n]) {
                        if frame.msg_id == MSG_EXTENDED_STATUS {
                            if let Some(mode) = mode_from_status(&frame.payload) {
                                return Ok(mode);
                            }
                        }
                    }
                }
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(format!("Galaxy Buds connection failed: {error}")),
            }
        }
    }

    fn send_noise(&self, mode: NoiseMode) -> Result<(), String> {
        let byte = mode_byte(mode).ok_or("Galaxy Buds do not offer that noise mode.")?;
        self.socket
            .send(&encode(MSG_SET_NOISE, &[byte], false))
            .map_err(|e| format!("Could not talk to Galaxy Buds: {e}"))
    }
}

pub fn query(mac: &str, config: &Config, name: &str) -> Result<NoiseControl, String> {
    let mut session = Session::open(mac, config.channel)?;
    let mode = session.read_status(Duration::from_millis(1600))?;
    Ok(control(name, mode))
}

pub fn set_mode(mac: &str, config: &Config, name: &str, mode: NoiseMode) -> Result<NoiseControl, String> {
    if mode_byte(mode).is_none() {
        return Err("Galaxy Buds do not offer that noise mode.".into());
    }
    let mut session = Session::open(mac, config.channel)?;
    let _ = session.read_status(Duration::from_millis(1600))?;
    session.send_noise(mode)?;
    std::thread::sleep(Duration::from_millis(80));
    let actual = session.read_status(Duration::from_millis(700)).unwrap_or(mode);
    Ok(control(name, actual))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip() {
        let raw = encode(MSG_SET_NOISE, &[0x01], false);
        assert_eq!(raw[0], SOM);
        assert_eq!(*raw.last().unwrap(), EOM);
        let decoded = decode(&raw).unwrap();
        assert_eq!(decoded, Frame { msg_id: MSG_SET_NOISE, payload: vec![1], response: false });
        let response = encode(MSG_EXTENDED_STATUS, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2], true);
        assert!(decode(&response).unwrap().response);
    }

    #[test]
    fn deframer_handles_split_and_noise() {
        let raw = encode(MSG_EXTENDED_STATUS, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1], false);
        let mut deframer = Deframer::default();
        assert!(deframer.feed(&[0x00, 0x42]).is_empty());
        assert!(deframer.feed(&raw[..5]).is_empty());
        let frames = deframer.feed(&raw[5..]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].msg_id, MSG_EXTENDED_STATUS);
        assert_eq!(mode_from_status(&frames[0].payload), Some(NoiseMode::Anc));
    }

    #[test]
    fn status_mode_fallback_byte() {
        let mut payload = vec![0u8; 12];
        payload[10] = 3;
        payload[11] = 2;
        assert_eq!(mode_from_status(&payload), Some(NoiseMode::Transparency));
        payload[11] = 9;
        assert_eq!(mode_from_status(&payload), None);
    }

    #[test]
    fn rejects_non_anc_galaxy_buds() {
        let info = |name: &str| BtInfo { name: name.into(), ..BtInfo::default() };
        assert!(!has_noise_control(&info("Galaxy Buds+")));
        assert!(!has_noise_control(&info("Galaxy Buds")));
        assert!(!has_noise_control(&BtInfo { name: "Galaxy Buds".into(), alias: "My Buds".into(), ..BtInfo::default() }));
        assert!(has_noise_control(&info("Galaxy Buds2 Pro")));
        assert!(has_noise_control(&info("Galaxy Buds3 Pro")));
    }
}