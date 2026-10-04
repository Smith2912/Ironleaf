use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Keep both status listeners local when the configured address is loopback.
pub(super) fn status_bind_ips(address: IpAddr) -> (Ipv4Addr, Ipv6Addr) {
    match address {
        IpAddr::V4(ip) => (
            ip,
            if ip.is_loopback() {
                Ipv6Addr::LOCALHOST
            } else {
                Ipv6Addr::UNSPECIFIED
            },
        ),
        IpAddr::V6(ip) => (
            if ip.is_loopback() {
                Ipv4Addr::LOCALHOST
            } else {
                Ipv4Addr::UNSPECIFIED
            },
            ip,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_loopback_keeps_both_listeners_local() {
        for ip in [Ipv4Addr::LOCALHOST, Ipv4Addr::new(127, 0, 0, 2)] {
            let (ipv4, ipv6) = status_bind_ips(ip.into());
            assert_eq!(ipv4, ip);
            assert!(ipv4.is_loopback() && ipv6.is_loopback());
        }
    }

    #[test]
    fn ipv6_loopback_keeps_both_listeners_local() {
        let (ipv4, ipv6) = status_bind_ips(Ipv6Addr::LOCALHOST.into());
        assert!(ipv4.is_loopback() && ipv6.is_loopback());
    }

    #[test]
    fn wildcard_ipv4_retains_dual_stack_behavior() {
        let (ipv4, ipv6) = status_bind_ips(Ipv4Addr::UNSPECIFIED.into());
        assert!(ipv4.is_unspecified() && ipv6.is_unspecified());
    }

    #[test]
    fn explicit_ipv6_is_retained() {
        let ip = Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1);
        let (ipv4, ipv6) = status_bind_ips(ip.into());
        assert!(ipv4.is_unspecified());
        assert_eq!(ipv6, ip);
    }
}
