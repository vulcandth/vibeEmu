//! User-editable adapter settings shared by the frontends.
use crate::{MobileAdapterDevice, MobileAddr, MobileConfig};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileSettings {
    pub mobile_device: MobileAdapterDevice,
    pub mobile_unmetered: bool,
    pub mobile_dns1: String,
    pub mobile_dns2: String,
    pub mobile_relay: String,
    pub mobile_p2p_port: u16,
}

impl Default for MobileSettings {
    fn default() -> Self {
        Self {
            mobile_device: MobileAdapterDevice::Blue,
            mobile_unmetered: false,
            mobile_dns1: String::new(),
            mobile_dns2: String::new(),
            mobile_relay: String::new(),
            mobile_p2p_port: 1027,
        }
    }
}

impl MobileSettings {
    /// Parse numeric IPv4/IPv6 addresses, optionally with a port.
    pub fn config(&self) -> Result<MobileConfig, &'static str> {
        if self.mobile_p2p_port == 0 {
            return Err("P2P port must be between 1 and 65535");
        }
        Ok(MobileConfig {
            device: self.mobile_device,
            unmetered: self.mobile_unmetered,
            dns1: endpoint(&self.mobile_dns1, 53).ok_or("Invalid primary DNS address")?,
            dns2: endpoint(&self.mobile_dns2, 53).ok_or("Invalid secondary DNS address")?,
            relay: endpoint(&self.mobile_relay, 31227).ok_or("Invalid relay address")?,
            p2p_port: Some(self.mobile_p2p_port),
            relay_token: None,
        })
    }
}

fn endpoint(input: &str, port: u16) -> Option<MobileAddr> {
    let input = input.trim();
    if input.is_empty() {
        return Some(MobileAddr::None);
    }
    let addr = input
        .parse::<SocketAddr>()
        .or_else(|_| input.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, port)))
        .ok()?;
    if addr.port() == 0 {
        return None;
    }
    Some(match addr.ip() {
        IpAddr::V4(ip) => MobileAddr::V4 {
            host: ip.octets(),
            port: addr.port(),
        },
        IpAddr::V6(ip) => MobileAddr::V6 {
            host: ip.octets(),
            port: addr.port(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_accept_explicit_or_default_ports_and_reject_invalid_input() {
        assert_eq!(endpoint("", 53), Some(MobileAddr::None));
        for (input, expected) in [
            ("127.0.0.1", "127.0.0.1:53"),
            ("::1", "[::1]:53"),
            ("[::1]:5353", "[::1]:5353"),
        ] {
            assert_eq!(
                endpoint(input, 53).unwrap().to_socket_addr(),
                Some(expected.parse().unwrap())
            );
        }
        assert_eq!(endpoint("127.0.0.1:0", 53), None);
        assert_eq!(endpoint("bad-address", 53), None);
    }
}
