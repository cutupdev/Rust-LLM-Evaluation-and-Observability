use std::net::{IpAddr, ToSocketAddrs};

use url::Url;

use crate::SecurityError;

#[derive(Debug, Clone)]
pub struct SsrfPolicy {
    pub allow_local: bool,
    pub trusted_hosts: Vec<String>,
}

pub fn validate_provider_url(raw: &str, policy: &SsrfPolicy) -> Result<Url, SecurityError> {
    let url = Url::parse(raw).map_err(|err| SecurityError::Ssrf(err.to_string()))?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err(SecurityError::Ssrf(
            "only http and https are allowed".into(),
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| SecurityError::Ssrf("provider URL must include a host".into()))?;
    let trusted = policy
        .trusted_hosts
        .iter()
        .any(|item| item.eq_ignore_ascii_case(host));
    if !trusted {
        return Err(SecurityError::Ssrf(format!(
            "host {host} is not in the trusted provider allowlist"
        )));
    }

    let port = url.port_or_known_default().unwrap_or(80);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|err| SecurityError::Ssrf(format!("failed to resolve host: {err}")))?;
    for addr in addrs {
        if is_blocked_ip(addr.ip(), policy.allow_local) {
            return Err(SecurityError::Ssrf(format!(
                "resolved address {} is not allowed",
                addr.ip()
            )));
        }
    }
    Ok(url)
}

fn is_blocked_ip(ip: IpAddr, allow_local: bool) -> bool {
    if ip.is_loopback() {
        return !allow_local;
    }
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.octets()[0] == 169 && v4.octets()[1] == 254
        }
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local() || v6.is_unspecified(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_untrusted_host() {
        let policy = SsrfPolicy {
            allow_local: true,
            trusted_hosts: vec!["api.openai.com".into()],
        };
        let err = validate_provider_url("https://example.com/v1", &policy).unwrap_err();
        assert!(err.to_string().contains("allowlist"));
    }
}
