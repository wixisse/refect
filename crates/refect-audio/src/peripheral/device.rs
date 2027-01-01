//! BlueZ device identity and output-name helpers.

use super::linux;
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct BtInfo {
    pub address: String,
    pub name: String,
    pub alias: String,
    pub connected: bool,
    pub icon: String,
    pub uuids: Vec<String>,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
}

impl BtInfo {
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            self.name.trim().to_string()
        } else if !self.alias.trim().is_empty() {
            self.alias.trim().to_string()
        } else {
            self.address.clone()
        }
    }

    pub fn has_uuid(&self, uuid: &str) -> bool {
        self.uuids.iter().any(|found| found.eq_ignore_ascii_case(uuid))
    }

    pub fn searchable(&self) -> String {
        format!("{} {} {}", self.name, self.alias, self.icon).to_ascii_lowercase()
    }
}

/// Extracts the Bluetooth MAC address from a PipeWire Bluetooth sink name.
pub fn mac_from_output_name(name: &str) -> Option<String> {
    let rest = name.split_once("bluez_output.").map(|(_, rest)| rest)?;
    let token = rest.split('.').next()?;
    let parts: Vec<&str> = token.split(['_', '-', ':']).collect();
    if parts.len() < 6 {
        return None;
    }
    let mut out = Vec::with_capacity(6);
    for part in &parts[..6] {
        if part.len() != 2 || !part.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        out.push(part.to_ascii_uppercase());
    }
    Some(out.join(":"))
}

pub fn info_for(mac: &str) -> Option<BtInfo> {
    let text = linux::run_command("bluetoothctl", &["info", mac], Duration::from_secs(2))?;
    Some(parse_info(mac, &text))
}

pub fn parse_info(address: &str, text: &str) -> BtInfo {
    let mut info = BtInfo { address: address.to_ascii_uppercase(), ..BtInfo::default() };
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "Name" => info.name = value.to_string(),
            "Alias" => info.alias = value.to_string(),
            "Icon" => info.icon = value.to_ascii_lowercase(),
            "Connected" => info.connected = value.eq_ignore_ascii_case("yes"),
            "UUID" => {
                if let Some(uuid) = extract_uuid(value) {
                    info.uuids.push(uuid.to_ascii_lowercase());
                }
            }
            "Modalias" => {
                if let Some((vendor, product)) = parse_modalias(value) {
                    info.vendor_id = Some(vendor);
                    info.product_id = Some(product);
                }
            }
            _ => {}
        }
    }
    info
}

fn extract_uuid(value: &str) -> Option<String> {
    let start = value.find('(').map_or(0, |i| i + 1);
    let end = value.find(')').unwrap_or(value.len());
    let candidate = value.get(start..end)?.trim();
    if candidate.len() == 36 && candidate.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        Some(candidate.to_string())
    } else if candidate.len() == 36 {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn parse_modalias(value: &str) -> Option<(u16, u16)> {
    let rest = value.strip_prefix("bluetooth:")?;
    let v_at = rest.find('v')?;
    let vendor = u16::from_str_radix(rest.get(v_at + 1..v_at + 5)?, 16).ok()?;
    let p_at = rest[v_at + 5..].find('p')? + v_at + 5;
    let product = u16::from_str_radix(rest.get(p_at + 1..p_at + 5)?, 16).ok()?;
    Some((vendor, product))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_pipewire_bluetooth_mac() {
        assert_eq!(mac_from_output_name("bluez_output.AC_80_0A_12_34_56.1").as_deref(), Some("AC:80:0A:12:34:56"));
        assert_eq!(mac_from_output_name("bluez_output.aa-bb-cc-dd-ee-ff.a2dp-sink").as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        assert_eq!(mac_from_output_name("alsa_output.pci-0000_00_1f.3.analog-stereo"), None);
    }

    #[test]
    fn parses_bluetoothctl_info() {
        let sample = r#"Device AA:BB:CC:DD:EE:FF (public)
	Name: WH-1000XM5
	Alias: WH-1000XM5
	Class: 0x00240404
	Icon: audio-headphones
	Paired: yes
	Connected: yes
	UUID: Audio Sink                (0000110b-0000-1000-8000-00805f9b34fb)
	UUID: Vendor specific           (956c7b26-d49a-4ba8-b03f-b17d393cb6e2)
	Modalias: bluetooth:v001Dp1200d0200
"#;
        let info = parse_info("aa:bb:cc:dd:ee:ff", sample);
        assert_eq!(info.address, "AA:BB:CC:DD:EE:FF");
        assert_eq!(info.name, "WH-1000XM5");
        assert!(info.connected);
        assert_eq!(info.icon, "audio-headphones");
        assert!(info.has_uuid("956c7b26-d49a-4ba8-b03f-b17d393cb6e2"));
        assert!(info.has_uuid("0000110B-0000-1000-8000-00805F9B34FB"));
        assert_eq!(info.vendor_id, Some(0x001d));
        assert_eq!(info.product_id, Some(0x1200));
    }
}