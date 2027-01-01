//! Linux Bluetooth sockets (RFCOMM / L2CAP) and minimal SDP channel discovery.

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const AF_BLUETOOTH: i32 = 31;
pub const BTPROTO_L2CAP: i32 = 0;
pub const BTPROTO_RFCOMM: i32 = 3;
const L2CAP_PSM_SDP: u16 = 0x0001;

#[repr(C)]
struct SockAddrL2 {
    l2_family: u16,
    l2_psm: u16,
    l2_bdaddr: [u8; 6],
    l2_cid: u16,
    l2_bdaddr_type: u8,
}

#[repr(C)]
struct SockAddrRc {
    rc_family: u16,
    rc_bdaddr: [u8; 6],
    rc_channel: u8,
}

fn parse_mac(addr: &str) -> Result<[u8; 6], String> {
    let parts: Vec<&str> = addr.trim().split(':').collect();
    if parts.len() != 6 {
        return Err(format!("Invalid Bluetooth address: {addr}"));
    }
    let mut bytes = [0u8; 6];
    for (i, part) in parts.iter().enumerate() {
        if part.len() != 2 {
            return Err(format!("Invalid Bluetooth address: {addr}"));
        }
        bytes[5 - i] =
            u8::from_str_radix(part, 16).map_err(|_| format!("Invalid Bluetooth address: {addr}"))?;
    }
    Ok(bytes)
}

fn timeout_value(duration: Duration) -> libc::timeval {
    libc::timeval {
        tv_sec: duration.as_secs() as _,
        tv_usec: duration.subsec_micros() as _,
    }
}

fn set_timeout(fd: i32, option: i32, duration: Duration) -> io::Result<()> {
    let value = timeout_value(duration);
    let result = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            option,
            &value as *const _ as *const c_void,
            size_of::<libc::timeval>() as libc::socklen_t,
        )
    };
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

fn send_all(fd: i32, data: &[u8]) -> io::Result<()> {
    let mut sent = 0;
    while sent < data.len() {
        let n = unsafe {
            libc::send(
                fd,
                data[sent..].as_ptr() as *const c_void,
                data.len() - sent,
                libc::MSG_NOSIGNAL,
            )
        };
        if n < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "connection closed"));
        }
        sent += n as usize;
    }
    Ok(())
}

fn recv_once(fd: i32, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut c_void, buf.len(), 0) };
        if n < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        return Ok(n as usize);
    }
}

fn set_blocking(fd: i32, blocking: bool) -> io::Result<()> {
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    let next = if blocking { flags & !libc::O_NONBLOCK } else { flags | libc::O_NONBLOCK };
    if unsafe { libc::fcntl(fd, libc::F_SETFL, next) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A connected L2CAP socket (SOCK_SEQPACKET).
pub struct L2capSocket {
    fd: OwnedFd,
}

impl L2capSocket {
    pub fn connect(mac: &str, psm: u16, timeout: Duration) -> Result<L2capSocket, String> {
        let bdaddr = parse_mac(mac)?;
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, BTPROTO_L2CAP) };
        if fd < 0 {
            return Err(format!("Could not open L2CAP socket: {}", io::Error::last_os_error()));
        }
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        set_timeout(fd, libc::SO_SNDTIMEO, timeout).map_err(|e| e.to_string())?;
        set_timeout(fd, libc::SO_RCVTIMEO, timeout).map_err(|e| e.to_string())?;
        let addr = SockAddrL2 {
            l2_family: AF_BLUETOOTH as u16,
            l2_psm: psm.to_le(),
            l2_bdaddr: bdaddr,
            l2_cid: 0,
            l2_bdaddr_type: 0,
        };
        let result = unsafe {
            libc::connect(
                fd,
                &addr as *const _ as *const libc::sockaddr,
                size_of::<SockAddrL2>() as libc::socklen_t,
            )
        };
        if result < 0 {
            return Err(format!(
                "L2CAP connect to {mac} PSM 0x{psm:04X} failed: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(L2capSocket { fd: owned })
    }

    pub fn send(&self, data: &[u8]) -> io::Result<()> {
        send_all(self.fd.as_raw_fd(), data)
    }

    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        recv_once(self.fd.as_raw_fd(), buf)
    }

    pub fn set_timeout(&self, duration: Duration) -> io::Result<()> {
        set_timeout(self.fd.as_raw_fd(), libc::SO_RCVTIMEO, duration)?;
        set_timeout(self.fd.as_raw_fd(), libc::SO_SNDTIMEO, duration)
    }

    pub fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        set_blocking(self.fd.as_raw_fd(), !on)
    }
}

/// A connected RFCOMM socket (SOCK_STREAM).
pub struct RfcommSocket {
    fd: OwnedFd,
}

impl RfcommSocket {
    pub fn connect(mac: &str, channel: u8, timeout: Duration) -> Result<RfcommSocket, String> {
        let bdaddr = parse_mac(mac)?;
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, BTPROTO_RFCOMM) };
        if fd < 0 {
            return Err(format!("Could not open RFCOMM socket: {}", io::Error::last_os_error()));
        }
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        set_timeout(fd, libc::SO_SNDTIMEO, timeout).map_err(|e| e.to_string())?;
        let addr = SockAddrRc {
            rc_family: AF_BLUETOOTH as u16,
            rc_bdaddr: bdaddr,
            rc_channel: channel,
        };
        let result = unsafe {
            libc::connect(
                fd,
                &addr as *const _ as *const libc::sockaddr,
                size_of::<SockAddrRc>() as libc::socklen_t,
            )
        };
        if result < 0 {
            return Err(format!(
                "RFCOMM connect to {mac} channel {channel} failed: {}",
                io::Error::last_os_error()
            ));
        }
        set_timeout(fd, libc::SO_RCVTIMEO, timeout).map_err(|e| e.to_string())?;
        Ok(RfcommSocket { fd: owned })
    }

    pub fn send(&self, data: &[u8]) -> io::Result<()> {
        send_all(self.fd.as_raw_fd(), data)
    }

    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        recv_once(self.fd.as_raw_fd(), buf)
    }

    pub fn set_timeout(&self, duration: Duration) -> io::Result<()> {
        set_timeout(self.fd.as_raw_fd(), libc::SO_RCVTIMEO, duration)?;
        set_timeout(self.fd.as_raw_fd(), libc::SO_SNDTIMEO, duration)
    }

}

/// Runs a system command, killing it if it overruns its time limit.
pub fn run_command(command: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(command)
        .args(args)
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

/// Finds the RFCOMM channel for a 128-bit service UUID through an SDP query.
pub fn find_rfcomm_channel(mac: &str, uuid: &str) -> Option<u8> {
    let mut raw = [0u8; 16];
    let hex: Vec<u8> = uuid.bytes().filter(|b| *b != b'-').collect();
    if hex.len() != 32 {
        return None;
    }
    for i in 0..16 {
        let pair = std::str::from_utf8(&hex[i * 2..i * 2 + 2]).ok()?;
        raw[i] = u8::from_str_radix(pair, 16).ok()?;
    }
    let socket = L2capSocket::connect(mac, L2CAP_PSM_SDP, Duration::from_millis(1500)).ok()?;
    socket.set_timeout(Duration::from_millis(1500)).ok()?;
    socket.send(&sdp_query(&raw)).ok()?;
    let mut response = [0u8; 4096];
    let mut total = 0usize;
    loop {
        match socket.recv(&mut response[total..]) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                if total >= response.len() || parse_rfcomm_channel(&response[..total]).is_some() {
                    break;
                }
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock || error.kind() == io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    parse_rfcomm_channel(&response[..total])
}

/// ServiceSearchAttributeRequest (PDU 0x06) for ProtocolDescriptorList of one 128-bit UUID.
fn sdp_query(uuid: &[u8; 16]) -> Vec<u8> {
    let mut params = Vec::with_capacity(32);
    // ServiceSearchPattern: DES { UUID128 }
    params.extend_from_slice(&[0x35, 0x11, 0x1c]);
    params.extend_from_slice(uuid);
    // MaximumAttributeByteCount
    params.extend_from_slice(&[0xff, 0xff]);
    // AttributeIDList: DES { ProtocolDescriptorList (0x0004) }
    params.extend_from_slice(&[0x35, 0x03, 0x09, 0x00, 0x04]);
    // ContinuationState: none
    params.push(0x00);
    let mut pdu = Vec::with_capacity(5 + params.len());
    pdu.push(0x06);
    pdu.extend_from_slice(&0x0001u16.to_be_bytes());
    pdu.extend_from_slice(&(params.len() as u16).to_be_bytes());
    pdu.extend_from_slice(&params);
    pdu
}

/// Extracts the RFCOMM server channel from an SDP ServiceSearchAttributeResponse.
pub fn parse_rfcomm_channel(pdu: &[u8]) -> Option<u8> {
    if pdu.len() < 5 || pdu[0] != 0x07 {
        return None;
    }
    let param_len = u16::from_be_bytes([pdu[3], pdu[4]]) as usize;
    let end = (5 + param_len).min(pdu.len());
    if end <= 5 {
        return None;
    }
    let body = &pdu[5..end];
    for i in 0..body.len() {
        // UUID16 0x0003 (RFCOMM), then uint8 channel.
        if i + 4 < body.len()
            && body[i] == 0x19
            && body[i + 1] == 0x00
            && body[i + 2] == 0x03
            && body[i + 3] == 0x08
        {
            let channel = body[i + 4];
            if (1..=30).contains(&channel) {
                return Some(channel);
            }
        }
        // UUID128 base ending in 0003-0000-1000-8000-00805F9B34FB, then uint8 channel.
        if i + 18 < body.len()
            && body[i] == 0x1c
            && body[i + 1..i + 5] == [0x00, 0x00, 0x00, 0x03]
            && body[i + 17] == 0x08
        {
            let channel = body[i + 18];
            if (1..=30).contains(&channel) {
                return Some(channel);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rfcomm_channel_from_sdp_response() {
        let attrs: &[u8] = &[
            0x35, 0x15, 0x35, 0x13, 0x09, 0x00, 0x04, 0x35, 0x0c, 0x35, 0x03, 0x19, 0x01, 0x00, 0x35, 0x05, 0x19,
            0x00, 0x03, 0x08, 0x09,
        ];
        let mut pdu = vec![0x07, 0x00, 0x01];
        let param_len = (2 + attrs.len() + 1) as u16;
        pdu.extend_from_slice(&param_len.to_be_bytes());
        pdu.extend_from_slice(&(attrs.len() as u16).to_be_bytes());
        pdu.extend_from_slice(attrs);
        pdu.push(0x00);
        assert_eq!(parse_rfcomm_channel(&pdu), Some(9));
    }

    #[test]
    fn sdp_query_shape() {
        let uuid = [0xabu8; 16];
        let pdu = sdp_query(&uuid);
        assert_eq!(pdu[0], 0x06);
        assert_eq!(&pdu[1..3], &[0x00, 0x01]);
        let len = u16::from_be_bytes([pdu[3], pdu[4]]) as usize;
        assert_eq!(pdu.len(), 5 + len);
        assert_eq!(&pdu[8..24], &uuid);
    }

}