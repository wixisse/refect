//! Bose BMAP noise control over RFCOMM.
//!
//! Profiles and payload layouts follow the MIT-licensed `bosectl` BMAP notes:
//! QC35 uses ANR [1.6], NC 700 uses CNC [1.5] with an ANC flag and notification
//! enable [9.2], QC45 / QuietComfort Headphones / QC Earbuds switch preset modes
//! through [31.3], and QC Ultra 2 / Ultra Earbuds 2 use AudioSettings [31.10].

use super::device::BtInfo;
use super::linux::RfcommSocket;
use super::{NoiseControl, NoiseMode};
use std::io;
use std::time::{Duration, Instant};

const OP_SET: u8 = 0;
const OP_GET: u8 = 1;
const OP_SETGET: u8 = 2;
const OP_STATUS: u8 = 3;
const OP_ERROR: u8 = 4;
const OP_START: u8 = 5;
const OP_RESULT: u8 = 6;
const OP_PROCESSING: u8 = 7;
const NC700_NOTIFY: [u8; 5] = [0x01, 0x00, 0x05, 0x02, 0x37];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// QC35 / QC35 II: ANR mode [1.6], 0 off, 1 high, 2 wind, 3 low.
    Anr,
    /// QC45, QuietComfort Headphones, QC Earbuds: preset mode [31.3], 0 quiet, 1 aware.
    Preset,
    /// NC 700: CNC [1.5] with ANC flag in bit 0 of the third byte.
    CncAncFlag,
    /// QC Ultra 2 family: AudioSettings [31.10], five-byte record.
    AudioSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub kind: Kind,
    pub channel: u8,
    pub init: bool,
    pub notify: bool,
}

impl Profile {
    fn modes(self) -> Vec<NoiseMode> {
        match self.kind {
            Kind::Anr => vec![NoiseMode::Off, NoiseMode::Anc],
            Kind::Preset => vec![NoiseMode::Anc, NoiseMode::Transparency],
            Kind::CncAncFlag | Kind::AudioSettings => {
                vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency]
            }
        }
    }
}

pub fn profile(info: &BtInfo) -> Option<Profile> {
    let product = info.product_id?;
    match product {
        0x400c | 0x4020 => Some(Profile { kind: Kind::Anr, channel: 8, init: true, notify: false }),
        0x4024 => Some(Profile { kind: Kind::CncAncFlag, channel: 8, init: false, notify: true }),
        0x4039 | 0x402f => Some(Profile { kind: Kind::Preset, channel: 8, init: true, notify: false }),
        0x4075 => Some(Profile { kind: Kind::Preset, channel: 8, init: false, notify: false }),
        0x4082 | 0x4083 | 0x4062 => Some(Profile { kind: Kind::AudioSettings, channel: 2, init: false, notify: false }),
        _ => None,
    }
}

pub fn packet(fblock: u8, func: u8, op: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    out.push(fblock);
    out.push(func);
    out.push(op);
    out.push(payload.len() as u8);
    out.extend_from_slice(payload);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub fblock: u8,
    pub func: u8,
    pub op: u8,
    pub payload: Vec<u8>,
}

/// Parses concatenated BMAP responses; returns the frames and any unused tail.
pub fn parse_frames(data: &[u8]) -> (Vec<Response>, Vec<u8>) {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 4 <= data.len() {
        let length = data[pos + 3] as usize;
        if pos + 4 + length > data.len() {
            break;
        }
        let op = data[pos + 2] & 0x0f;
        if op > OP_PROCESSING {
            pos += 1;
            continue;
        }
        out.push(Response {
            fblock: data[pos],
            func: data[pos + 1],
            op,
            payload: data[pos + 4..pos + 4 + length].to_vec(),
        });
        pos += 4 + length;
    }
    (out, data[pos..].to_vec())
}

struct Session {
    socket: RfcommSocket,
    pending: Vec<u8>,
}

impl Session {
    fn open(mac: &str, profile: Profile) -> Result<Session, String> {
        let mut candidates = vec![profile.channel];
        for candidate in [2u8, 8, 9] {
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
        let mut last_error = String::from("Could not connect to Bose headset.");
        for (index, channel) in candidates.into_iter().enumerate() {
            match RfcommSocket::connect(mac, channel, Duration::from_millis(1200)) {
                Ok(socket) => {
                    let mut session = Session { socket, pending: Vec::new() };
                    if index == 0 || session.verify() {
                        session.start(profile)?;
                        return Ok(session);
                    }
                }
                Err(error) => last_error = error,
            }
        }
        Err(last_error)
    }

    fn verify(&mut self) -> bool {
        self.request(0, 5, OP_GET, &[], Duration::from_millis(900))
            .is_ok_and(|response| response.op != OP_ERROR && !response.payload.is_empty())
    }

    fn start(&mut self, profile: Profile) -> Result<(), String> {
        if profile.notify {
            let _ = self.request(9, 2, OP_SETGET, &NC700_NOTIFY, Duration::from_millis(500));
        }
        if profile.init {
            let _ = self.request(0, 1, OP_GET, &[], Duration::from_millis(350));
        }
        Ok(())
    }

    fn send(&self, data: &[u8]) -> Result<(), String> {
        self.socket
            .send(data)
            .map_err(|e| format!("Could not talk to Bose headset: {e}"))
    }

    fn read_chunk(&mut self, timeout: Duration, buffer: &mut [u8]) -> Result<usize, String> {
        self.socket
            .set_timeout(timeout.max(Duration::from_millis(10)))
            .map_err(|e| e.to_string())?;
        match self.socket.recv(buffer) {
            Ok(n) => Ok(n),
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(0),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(0),
            Err(error) => Err(format!("Bose headset connection failed: {error}")),
        }
    }

    fn request(&mut self, fblock: u8, func: u8, op: u8, payload: &[u8], timeout: Duration) -> Result<Response, String> {
        // Drop stale bytes before sending a fresh request.
        let mut scratch = [0u8; 1024];
        for _ in 0..16 {
            match self.read_chunk(Duration::from_millis(10), &mut scratch) {
                Ok(0) => break,
                Ok(_) => {}
                Err(error) => return Err(error),
            }
        }
        self.pending.clear();
        let mut frame = packet(fblock, func, op, payload);
        // Some firmware echoes the sequence bit in the opcode; harmless for requests.
        frame[2] = op;
        self.send(&frame)?;
        let deadline = Instant::now() + timeout;
        let mut buffer = [0u8; 1024];
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err("Bose headset did not answer.".into());
            }
            let wait = (deadline - now).min(Duration::from_millis(180)).max(Duration::from_millis(10));
            let n = match self.read_chunk(wait, &mut buffer) {
                Ok(n) => n,
                Err(error) => return Err(error),
            };
            if n > 0 {
                self.pending.extend_from_slice(&buffer[..n]);
                let (frames, rest) = parse_frames(&self.pending);
                self.pending = rest;
                for response in frames {
                    if response.fblock == fblock && response.func == func {
                        if response.op == OP_ERROR {
                            let code = response.payload.first().copied().unwrap_or(0);
                            return Err(format!("Bose headset refused the request (error {code})."));
                        }
                        if matches!(response.op, OP_STATUS | OP_RESULT | OP_PROCESSING | OP_SET | OP_SETGET) {
                            return Ok(response);
                        }
                    }
                }
            }
        }
    }

    fn query(&mut self, profile: Profile) -> Result<NoiseState, String> {
        let state = match profile.kind {
            Kind::Anr => {
                let response = self.request(1, 6, OP_GET, &[], Duration::from_millis(900))?;
                let value = *response.payload.first().ok_or("Bose headset sent an empty ANR reply")?;
                NoiseState { mode: if value == 0 { NoiseMode::Off } else { NoiseMode::Anc }, cnc: 0, anc_on: value != 0 }
            }
            Kind::Preset => {
                let response = self.request(31, 3, OP_GET, &[], Duration::from_millis(900))?;
                let index = *response.payload.first().ok_or("Bose headset sent an empty mode reply")?;
                NoiseState {
                    mode: if index == 1 { NoiseMode::Transparency } else { NoiseMode::Anc },
                    cnc: if index == 0 { 0 } else { 10 },
                    anc_on: true,
                }
            }
            Kind::CncAncFlag => {
                let response = self.request(1, 5, OP_GET, &[], Duration::from_millis(900))?;
                if response.payload.len() < 3 {
                    return Err("Bose headset sent a short CNC reply.".into());
                }
                let cnc = response.payload[1];
                let anc_on = response.payload[2] & 1 != 0;
                NoiseState {
                    mode: if !anc_on {
                        NoiseMode::Off
                    } else if cnc >= 5 {
                        NoiseMode::Transparency
                    } else {
                        NoiseMode::Anc
                    },
                    cnc,
                    anc_on,
                }
            }
            Kind::AudioSettings => {
                let response = self.request(31, 10, OP_GET, &[], Duration::from_millis(900))?;
                if response.payload.len() < 5 {
                    return Err("Bose headset sent a short AudioSettings reply.".into());
                }
                let cnc = response.payload[0];
                let anc_on = response.payload[4] != 0;
                NoiseState {
                    mode: if !anc_on {
                        NoiseMode::Off
                    } else if cnc >= 5 {
                        NoiseMode::Transparency
                    } else {
                        NoiseMode::Anc
                    },
                    cnc,
                    anc_on,
                }
            }
        };
        Ok(state)
    }

    fn apply(&mut self, profile: Profile, mode: NoiseMode) -> Result<(), String> {
        match profile.kind {
            Kind::Anr => {
                let value = if mode == NoiseMode::Off { 0u8 } else { 1u8 };
                self.request(1, 6, OP_SETGET, &[value], Duration::from_millis(1000))?;
            }
            Kind::Preset => {
                let index = match mode {
                    NoiseMode::Anc => 0u8,
                    NoiseMode::Transparency => 1u8,
                    _ => return Err("This Bose headset does not offer that noise mode.".into()),
                };
                self.request(31, 3, OP_START, &[index, 0], Duration::from_millis(1400))?;
            }
            Kind::CncAncFlag => {
                let current = self.query(profile)?;
                let (step, flag) = match mode {
                    NoiseMode::Off => (current.cnc, 0u8),
                    NoiseMode::Anc => (0u8, 1u8),
                    NoiseMode::Transparency => (10u8, 1u8),
                    NoiseMode::Adaptive => return Err("This Bose headset does not offer that noise mode.".into()),
                };
                if flag == 1 && !current.anc_on {
                    // Turning ANC on recalls the remembered preset; write the step again.
                    self.request(1, 5, OP_SETGET, &[step, 1], Duration::from_millis(1000))?;
                    self.request(1, 5, OP_SETGET, &[step, 1], Duration::from_millis(1000))?;
                } else {
                    self.request(1, 5, OP_SETGET, &[step, flag], Duration::from_millis(1000))?;
                }
            }
            Kind::AudioSettings => {
                let response = self.request(31, 10, OP_GET, &[], Duration::from_millis(900))?;
                if response.payload.len() < 5 {
                    return Err("Bose headset sent a short AudioSettings reply.".into());
                }
                let mut settings = response.payload;
                settings.truncate(5);
                match mode {
                    NoiseMode::Off => {
                        settings[4] = 0;
                    }
                    NoiseMode::Anc => {
                        settings[0] = 0;
                        settings[4] = 1;
                    }
                    NoiseMode::Transparency => {
                        settings[0] = 10;
                        settings[4] = 1;
                    }
                    NoiseMode::Adaptive => return Err("This Bose headset does not offer that noise mode.".into()),
                }
                self.request(31, 10, OP_SETGET, &settings, Duration::from_millis(1000))?;
            }
        }
        std::thread::sleep(Duration::from_millis(120));
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
struct NoiseState {
    mode: NoiseMode,
    cnc: u8,
    anc_on: bool,
}

fn control(profile: Profile, state: NoiseState, name: &str) -> NoiseControl {
    NoiseControl {
        device: name.to_string(),
        family: "Bose",
        modes: profile.modes(),
        mode: state.mode,
    }
}

pub fn query(mac: &str, profile: &Profile, name: &str) -> Result<NoiseControl, String> {
    let mut session = Session::open(mac, *profile)?;
    let state = session.query(*profile)?;
    Ok(control(*profile, state, name))
}

pub fn set_mode(mac: &str, profile: &Profile, name: &str, mode: NoiseMode) -> Result<NoiseControl, String> {
    if !profile.modes().contains(&mode) {
        return Err("This Bose headset does not offer that noise mode.".into());
    }
    let mut session = Session::open(mac, *profile)?;
    session.apply(*profile, mode)?;
    let state = session.query(*profile).unwrap_or(NoiseState { mode, cnc: 0, anc_on: mode != NoiseMode::Off });
    Ok(control(*profile, state, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(product: u16) -> BtInfo {
        BtInfo { product_id: Some(product), ..BtInfo::default() }
    }

    #[test]
    fn maps_known_product_ids() {
        assert_eq!(profile(&info(0x4020)).unwrap().kind, Kind::Anr);
        assert_eq!(profile(&info(0x4024)).unwrap().kind, Kind::CncAncFlag);
        assert!(profile(&info(0x4024)).unwrap().notify);
        assert_eq!(profile(&info(0x402f)).unwrap().kind, Kind::Preset);
        assert_eq!(profile(&info(0x4082)).unwrap().kind, Kind::AudioSettings);
        assert_eq!(profile(&info(0x4082)).unwrap().channel, 2);
        assert_eq!(profile(&info(0x4062)).unwrap().kind, Kind::AudioSettings);
        assert!(profile(&info(0x4068)).is_none());
        assert!(profile(&BtInfo::default()).is_none());
    }

    #[test]
    fn packet_and_response_round_trip() {
        assert_eq!(packet(2, 2, OP_GET, &[]), vec![2, 2, 1, 0]);
        let data = vec![31, 3, OP_RESULT, 1, 0, 31, 10, OP_STATUS, 2, 4, 9];
        let (frames, rest) = parse_frames(&data);
        assert!(rest.is_empty());
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], Response { fblock: 31, func: 3, op: OP_RESULT, payload: vec![0] });
        assert_eq!(frames[1].payload, vec![4, 9]);
    }

    #[test]
    fn parse_frames_keeps_partial_tail() {
        let data = vec![31, 3, OP_RESULT, 1, 0, 31, 10];
        let (frames, rest) = parse_frames(&data);
        assert_eq!(frames.len(), 1);
        assert_eq!(rest, vec![31, 10]);
    }

    #[test]
    fn parse_frames_masks_response_flags() {
        let data = vec![1, 5, 0x43, 2, 0x0a, 0x01];
        let (frames, rest) = parse_frames(&data);
        assert!(rest.is_empty());
        assert_eq!(frames[0].op, OP_STATUS);
        assert_eq!(frames[0].payload, vec![0x0a, 0x01]);
    }

    #[test]
    fn profile_modes_match_hardware() {
        assert_eq!(profile(&info(0x4020)).unwrap().modes(), vec![NoiseMode::Off, NoiseMode::Anc]);
        assert_eq!(profile(&info(0x4039)).unwrap().modes(), vec![NoiseMode::Anc, NoiseMode::Transparency]);
        assert_eq!(
            profile(&info(0x4082)).unwrap().modes(),
            vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency]
        );
    }
}