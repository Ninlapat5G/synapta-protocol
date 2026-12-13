//! Transport abstraction: how bytes get between two nodes.
//!
//! Handshake, links and routing use a [`Connection`], an async byte stream.

pub mod framing;
pub mod secure;
pub mod sim;
pub mod tcp;

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncWrite};

use crate::{BoxFuture, NodeId};

pub trait Connection: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Connection for T {}

pub type BoxedConnection = Box<dyn Connection>;

pub trait Listener: Send {
    fn accept(&mut self) -> BoxFuture<'_, io::Result<(BoxedConnection, SocketAddr)>>;
    fn local_addr(&self) -> SocketAddr;
}

pub trait Transport: Send + Sync + 'static {
    /// False when the transport knows there is no direct path to this peer.
    fn can_dial(&self, _addr: SocketAddr, _peer: Option<&NodeId>) -> bool {
        true
    }

    fn dial(&self, addr: SocketAddr) -> BoxFuture<'_, io::Result<BoxedConnection>>;
    fn bind(&self, addr: SocketAddr) -> BoxFuture<'_, io::Result<Box<dyn Listener>>>;
}

/// Which addresses a node may bind, dial and accept connections from.
#[derive(Debug, Clone)]
pub enum AddressPolicy {
    LoopbackOnly,
    Network(Arc<[Subnet]>),
}

impl AddressPolicy {
    pub fn network(ranges: &[String]) -> Result<Self, String> {
        if ranges.is_empty() {
            return Err("at least one CIDR is required".into());
        }
        let subnets = ranges
            .iter()
            .map(|range| Subnet::parse(range))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::Network(subnets.into()))
    }

    pub fn check(&self, addr: &SocketAddr) -> Result<(), String> {
        if addr.ip().is_loopback() {
            return Ok(());
        }
        match self {
            Self::LoopbackOnly => Err(format!("{addr} is not a loopback address (sandbox is loopback-only)")),
            Self::Network(subnets) => {
                check_unicast(addr)?;
                if subnets.iter().any(|subnet| subnet.contains(addr.ip())) {
                    Ok(())
                } else {
                    Err(format!("{addr} is outside network.allow"))
                }
            }
        }
    }

    /// A signed advert can describe a remote network that we can reach via a relay.
    pub(crate) fn check_advertised(&self, addr: &SocketAddr) -> Result<(), String> {
        if addr.port() == 0 {
            return Err(format!("{addr} has no dialable port"));
        }
        match self {
            Self::LoopbackOnly => self.check(addr),
            Self::Network(_) => check_unicast(addr),
        }
    }
}

fn check_unicast(addr: &SocketAddr) -> Result<(), String> {
    let ip = addr.ip();
    let unusable = match addr {
        SocketAddr::V4(addr) => addr.ip().octets()[0] == 0 || addr.ip().is_broadcast(),
        SocketAddr::V6(addr) => {
            addr.scope_id() != 0 || addr.ip().is_unicast_link_local() || addr.ip().to_ipv4_mapped().is_some()
        }
    };
    if unusable || ip.is_unspecified() || ip.is_multicast() {
        Err(format!("{addr} is not a supported unicast address"))
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Subnet {
    ip: IpAddr,
    prefix: u32,
}

impl Subnet {
    fn parse(range: &str) -> Result<Self, String> {
        let invalid = || format!("{range:?} must be a CIDR with prefix 1–32 (IPv4) or 1–128 (IPv6)");
        let (ip, prefix) = range.split_once('/').ok_or_else(invalid)?;
        let ip: IpAddr = ip.parse().map_err(|_| invalid())?;
        let prefix = prefix.parse().map_err(|_| invalid())?;
        let width = if ip.is_ipv4() { 32 } else { 128 };
        if !(1..=width).contains(&prefix) {
            return Err(invalid());
        }
        Ok(Self { ip, prefix })
    }

    fn contains(&self, ip: IpAddr) -> bool {
        match (self.ip, ip) {
            (IpAddr::V4(base), IpAddr::V4(ip)) => (u32::from(base) ^ u32::from(ip)) >> (32 - self.prefix) == 0,
            (IpAddr::V6(base), IpAddr::V6(ip)) => (u128::from(base) ^ u128::from(ip)) >> (128 - self.prefix) == 0,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_policy() {
        let policy = AddressPolicy::LoopbackOnly;
        for ok in ["127.0.0.1:1", "127.10.0.1:1", "[::1]:1"] {
            assert!(policy.check(&ok.parse().unwrap()).is_ok(), "{ok}");
        }
        for bad in ["0.0.0.0:1", "[::]:1", "192.168.1.5:1", "100.64.0.1:1", "8.8.8.8:53"] {
            assert!(policy.check(&bad.parse().unwrap()).is_err(), "{bad}");
        }
    }

    #[test]
    fn network_policy_matches_only_configured_ipv4_and_ipv6_ranges() {
        let policy = AddressPolicy::network(&[
            "192.168.3.0/24".into(),
            "26.0.0.7/32".into(),
            "fd7a:115c:a1e0::/48".into(),
        ])
        .unwrap();
        for ok in ["192.168.3.25:47322", "26.0.0.7:47322", "[fd7a:115c:a1e0::1]:47322"] {
            assert!(policy.check(&ok.parse().unwrap()).is_ok(), "{ok}");
        }
        for bad in [
            "192.168.4.1:47322",
            "26.0.0.8:47322",
            "[::ffff:192.168.3.25]:47322",
            "[::]:47322",
        ] {
            assert!(policy.check(&bad.parse().unwrap()).is_err(), "{bad}");
        }
        assert!(AddressPolicy::network(&["0.0.0.0/0".into()]).is_err());
        assert!(AddressPolicy::network(&["192.168.3.0/33".into()]).is_err());
    }
}
