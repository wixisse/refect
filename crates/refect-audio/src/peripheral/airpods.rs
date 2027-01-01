//! Apple Accessory Protocol (AAP) over L2CAP PSM 0x1001 for AirPods noise control.
//!
//! Wire facts are documented by the open LibrePods / Cymba protocol notes:
//! handshake, features, notifications, device information (`0x1D`) and the
//! listening-mode setting (`0x09` / `0x0D`). Capabilities are gated on the
//! reported model number so non-ANC AirPods never show the controls.

use super::device::BtInfo;
use super::linux::L2capSocket;
use super::{NoiseControl, NoiseMode};
use std::io;
use std::time::{Duration, Instant};

const AAP_PSM: u16 = 0x1001;
const HANDSHAKE: [u8; 16] = [
    0x00, 0x00, 0x04, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
const REQUEST_NOTIFICATIONS: [u8; 10] = [0x04, 0x00, 0x04, 0x00, 0x0f, 0x00, 0xff, 0xff, 0xff, 0xff];
const SET_FEATURES: [u8; 14] = [0x04, 0x00, 0x04, 0x00, 0x4d, 0x00, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
const REQUEST_KEYS: [u8; 8] = [0x04, 0x00, 0x04, 0x00, 0x30, 0x00, 0x05, 0x00];
const ALLOW_OFF: [u8; 11] = [0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x34, 0x01, 0x00, 0x00, 0x00];
const PENDING_ACK: Duration = Duration::from_millis(1600);

pub fn mode_byte(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(0x01),
        NoiseMode::Anc => Some(0x02),
        NoiseMode::Transparency => Some(0x03),
        NoiseMode::Adaptive => Some(0x04),
    }
}

pub fn mode_from_byte(byte: u8) -> Option<NoiseMode> {
    match byte {
        0x01 => Some(NoiseMode::Off),
        0x02 => Some(NoiseMode::Anc),
        0x03 => Some(NoiseMode::Transparency),
        0x04 => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

pub fn mode_packet(mode: NoiseMode) -> [u8; 11] {
    [
        0x04,
        0x00,
        0x04,
        0x00,
        0x09,
        0x00,
        0x0d,
        mode_byte(mode).unwrap_or(0x01),
        0x00,
        0x00,
        0x00,
    ]
}

/// Modes a model number supports; None for models without noise control or unknown models.
pub fn modes_for_model(model: &str) -> Option<Vec<NoiseMode>> {
    let model = model.trim().to_ascii_uppercase();
    const ANC_TRANSPARENCY: &[NoiseMode] = &[NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency];
    const ALL: &[NoiseMode] = &[NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive];
    match model.as_str() {
        // AirPods Pro (1st gen) and AirPods Max 1 (Lightning / USB-C 2024)
        "A2083" | "A2084" | "A2096" | "A3184" => Some(ANC_TRANSPARENCY.to_vec()),
        // AirPods Pro 2 (Lightning / USB-C), AirPods Pro 3
        "A2698" | "A2699" | "A2931" | "A3047" | "A3048" | "A3049" | "A3063" | "A3064" | "A3065" | "A3122" => {
            Some(ALL.to_vec())
        }
        // AirPods 4 with ANC, AirPods 5 (both models) and AirPods Max 2
        "A3055" | "A3056" | "A3057" | "A3531" | "A3532" | "A3533" | "A3439" | "A3440" | "A3441" | "A3454" => {
            Some(ALL.to_vec())
        }
        _ => None,
    }
}

/// Beats model IDs advertised in the Bluetooth modalias; only ANC-capable models are listed.
pub fn beats_modes(info: &BtInfo, fallback_name: &str) -> Option<Vec<NoiseMode>> {
    const ANC_TRANSPARENCY: &[NoiseMode] = &[NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency];
    if let Some(product) = info.product_id {
        match product {
            0x2017 | 0x2012 | 0x2016 | 0x2011 | 0x200c | 0x202f => return Some(ANC_TRANSPARENCY.to_vec()),
            0x2009 => return Some(vec![NoiseMode::Off, NoiseMode::Anc]),
            _ => {}
        }
    }
    let text = format!("{} {}", fallback_name, info.searchable()).to_ascii_lowercase();
    if [
        "beats studio pro",
        "beats fit pro",
        "beats studio buds",
        "beats solo pro",
        "powerbeats fit",
    ]
    .iter()
    .any(|name| text.contains(name))
    {
        Some(ANC_TRANSPARENCY.to_vec())
    } else if text.contains("beats studio3") || text.contains("beats studio 3") {
        Some(vec![NoiseMode::Off, NoiseMode::Anc])
    } else {
        None
    }
}

/// Parses the `0x1D` device information packet: name, model number, manufacturer.
pub fn parse_metadata(packet: &[u8]) -> Option<(String, String, String)> {
    const PREFIX: [u8; 5] = [0x04, 0x00, 0x04, 0x00, 0x1d];
    if packet.len() < 14 || packet[..5] != PREFIX {
        return None;
    }
    // Header is 11 bytes on packets seen in the wild; the first three fields are
    // NUL-terminated name, model identifier and manufacturer.
    let header = if packet.len() > 11 && packet[9] == 0x04 && packet[10] == 0x00 { 11 } else { 5 };
    let fields: Vec<&[u8]> = packet[header..].split(|byte| *byte == 0).collect();
    if fields.len() < 2 {
        return None;
    }
    let text = |field: &[u8]| String::from_utf8_lossy(field).trim().to_string();
    let name = text(fields[0]);
    let model = text(fields[1]);
    let manufacturer = fields.get(2).map(|field| text(field)).unwrap_or_default();
    if model.len() < 4 || !model.starts_with('A') || !model[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((name, model, manufacturer))
}

/// Parses a listening-mode setting or notification packet.
pub fn parse_mode_packet(packet: &[u8]) -> Option<NoiseMode> {
    if packet.len() >= 8 && packet[..7] == [0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x0d] {
        mode_from_byte(packet[7])
    } else {
        None
    }
}

pub struct Session {
    socket: L2capSocket,
    name: String,
    family: &'static str,
    modes: Vec<NoiseMode>,
    mode: NoiseMode,
    pending: Option<(NoiseMode, Instant)>,
}

impl Session {
    pub fn control(&self) -> NoiseControl {
        NoiseControl {
            device: self.name.clone(),
            family: self.family,
            modes: self.modes.clone(),
            mode: self.mode,
        }
    }

    pub fn set_mode(&mut self, mode: NoiseMode) -> Result<NoiseControl, String> {
        if !self.modes.contains(&mode) {
            return Err("These AirPods do not offer that noise mode.".into());
        }
        // AirPods Pro 2/3 need the "Allow Off" setting immediately before Off.
        if mode == NoiseMode::Off {
            self.socket
                .send(&ALLOW_OFF)
                .map_err(|e| format!("Could not send to AirPods: {e}"))?;
        }
        self.socket
            .send(&mode_packet(mode))
            .map_err(|e| format!("Could not send to AirPods: {e}"))?;
        self.mode = mode;
        self.pending = Some((mode, Instant::now() + PENDING_ACK));
        Ok(self.control())
    }

    /// Reads pending notifications, ten times a second at most. Err means the link closed.
    pub fn poll(&mut self) -> Result<bool, String> {
        let mut changed = false;
        let mut buffer = [0u8; 2048];
        loop {
            match self.socket.recv(&mut buffer) {
                Ok(0) => return Err("AirPods closed the control channel".into()),
                Ok(n) => {
                    if self.apply_packet(&buffer[..n]) {
                        changed = true;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(format!("AirPods control channel closed: {error}")),
            }
        }
        if let Some((_, deadline)) = self.pending {
            if Instant::now() >= deadline {
                self.pending = None;
            }
        }
        Ok(changed)
    }

    fn apply_packet(&mut self, packet: &[u8]) -> bool {
        let Some(mode) = parse_mode_packet(packet) else { return false };
        let now = Instant::now();
        if let Some((wanted, deadline)) = self.pending {
            if now < deadline && mode != wanted {
                // Late reports of the previous mode arrive around a change; ignore them.
                return false;
            }
            self.pending = None;
        }
        if self.modes.contains(&mode) && self.mode != mode {
            self.mode = mode;
            return true;
        }
        false
    }
}

pub fn connect(mac: &str, fallback_name: &str, info: &BtInfo) -> Result<Session, String> {
    let beats = beats_modes(info, fallback_name);
    let socket = L2capSocket::connect(mac, AAP_PSM, Duration::from_secs(2))?;
    socket
        .set_timeout(Duration::from_millis(250))
        .map_err(|e| format!("Could not configure AirPods socket: {e}"))?;
    socket.send(&HANDSHAKE).map_err(|e| format!("Could not send AirPods handshake: {e}"))?;

    let mut buffer = [0u8; 2048];
    let handshake_deadline = Instant::now() + Duration::from_secs(3);
    let mut answered = false;
    while Instant::now() < handshake_deadline {
        match socket.recv(&mut buffer) {
            Ok(0) => return Err("AirPods closed the control channel".into()),
            Ok(n) if buffer[..n].starts_with(&[0x01, 0x00, 0x04, 0x00]) => {
                answered = true;
                break;
            }
            Ok(_) => {}
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(format!("AirPods handshake failed: {error}")),
        }
    }
    if !answered {
        return Err("AirPods did not answer the handshake".into());
    }

    for packet in [&REQUEST_NOTIFICATIONS[..], &SET_FEATURES[..], &REQUEST_KEYS[..]] {
        socket
            .send(packet)
            .map_err(|e| format!("Could not configure AirPods: {e}"))?;
    }

    let mut metadata: Option<(String, String)> = None;
    let mut initial_mode: Option<NoiseMode> = None;
    let dump_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < dump_deadline && (initial_mode.is_none() || (metadata.is_none() && beats.is_none())) {
        match socket.recv(&mut buffer) {
            Ok(0) => return Err("AirPods closed the control channel".into()),
            Ok(n) => {
                let packet = &buffer[..n];
                if let Some((name, model, _)) = parse_metadata(packet) {
                    metadata = Some((name, model));
                }
                if let Some(mode) = parse_mode_packet(packet) {
                    initial_mode = Some(mode);
                }
            }
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(format!("AirPods startup failed: {error}")),
        }
    }
    let (reported_name, metadata_modes) = match metadata {
        Some((name, model)) => (Some(name), modes_for_model(&model)),
        None => (None, None),
    };
    let looks_beats = beats.is_some() || info.searchable().contains("beats");
    let (modes, family) = if let Some(found) = metadata_modes {
        if looks_beats {
            (beats.unwrap_or(found), "Beats")
        } else {
            (found, "AirPods")
        }
    } else if let Some(found) = beats {
        (found, "Beats")
    } else {
        return Err("This headset does not support noise control".into());
    };
    let mode = initial_mode.filter(|mode| modes.contains(mode)).unwrap_or(modes[0]);
    socket
        .set_nonblocking(true)
        .map_err(|e| format!("Could not keep AirPods connected: {e}"))?;
    let name = reported_name.filter(|name| !name.is_empty()).unwrap_or_else(|| fallback_name.to_string());
    Ok(Session {
        socket,
        name,
        family,
        modes,
        mode,
        pending: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_control_packet_layout() {
        assert_eq!(mode_packet(NoiseMode::Anc), [0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x0d, 0x02, 0x00, 0x00, 0x00]);
        assert_eq!(mode_packet(NoiseMode::Transparency)[7], 0x03);
        assert_eq!(mode_packet(NoiseMode::Adaptive)[7], 0x04);
        assert_eq!(mode_packet(NoiseMode::Off)[7], 0x01);
    }

    #[test]
    fn parses_mode_packet() {
        assert_eq!(parse_mode_packet(&[0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x0d, 0x04, 0, 0, 0]), Some(NoiseMode::Adaptive));
        assert_eq!(parse_mode_packet(&[0x04, 0x00, 0x04, 0x00, 0x09, 0x00, 0x28, 0x01, 0, 0, 0]), None);
        assert_eq!(parse_mode_packet(&[0x04, 0x00, 0x04, 0x00, 0x4b, 0x00, 0x02, 0x00, 0x01, 0x09]), None);
    }

    #[test]
    fn parses_device_information() {
        let mut packet = vec![0x04, 0x00, 0x04, 0x00, 0x1d, 0x00, 0x02, 0x00, 0x00, 0x04, 0x00];
        packet.extend_from_slice(b"AirPods Pro\0A3048\0Apple Inc.\0");
        assert_eq!(
            parse_metadata(&packet),
            Some(("AirPods Pro".into(), "A3048".into(), "Apple Inc.".into()))
        );
    }

    #[test]
    fn capabilities_gate_on_model() {
        assert_eq!(
            modes_for_model("A2084"),
            Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency])
        );
        assert_eq!(
            modes_for_model("A3048"),
            Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive])
        );
        assert_eq!(
            modes_for_model("a3064"),
            Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive])
        );
        assert_eq!(modes_for_model("A2031"), None);
        assert_eq!(modes_for_model("A2032"), None);
        assert_eq!(modes_for_model("A3531"), Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive]));
        assert_eq!(modes_for_model("A3454"), Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive]));
        assert_eq!(modes_for_model("A3053"), None);
        assert_eq!(modes_for_model("unknown"), None);
    }

    #[test]
    fn beats_capabilities_gate_on_model() {
        let info = |product: u16| BtInfo { vendor_id: Some(0x004c), product_id: Some(product), ..BtInfo::default() };
        assert_eq!(
            beats_modes(&info(0x2017), "Beats Studio Pro"),
            Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency])
        );
        assert_eq!(beats_modes(&info(0x2009), "Beats Studio3"), Some(vec![NoiseMode::Off, NoiseMode::Anc]));
        assert_eq!(beats_modes(&info(0x2025), "Beats Solo4"), None);
        assert_eq!(
            beats_modes(&BtInfo { name: "Beats Fit Pro".into(), ..BtInfo::default() }, "Beats Fit Pro"),
            Some(vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency])
        );
        assert_eq!(beats_modes(&BtInfo { name: "Beats Flex".into(), ..BtInfo::default() }, "Beats Flex"), None);
    }

    #[test]
    fn parses_mode_aliases() {
        assert_eq!(NoiseMode::parse("anc"), Some(NoiseMode::Anc));
        assert_eq!(NoiseMode::parse("transparency"), Some(NoiseMode::Transparency));
        assert_eq!(NoiseMode::parse("off"), Some(NoiseMode::Off));
        assert_eq!(NoiseMode::parse("adaptive"), Some(NoiseMode::Adaptive));
        assert_eq!(NoiseMode::parse("loud"), None);
    }

}