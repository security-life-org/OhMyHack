//! Scope entries and actionable request targets.
//!
//! Scope matching is intentionally strict. A `domain` target matches one host
//! name exactly, never a subdomain or wildcard. CIDR entries match IP hosts
//! inside the network. Exclusions are evaluated first by the gate.

use crate::{EngagementError, invalid};
use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use std::{fmt, net::IpAddr, str::FromStr};
use url::{Host, Url};

/// Kinds of authorized scope entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    /// One exact DNS host name.
    Domain,
    /// One IP address.
    Ip,
    /// An IP network in CIDR notation.
    Cidr,
}

impl TargetKind {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Domain => "domain",
            Self::Ip => "ip",
            Self::Cidr => "cidr",
        }
    }
}

impl fmt::Display for TargetKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One normalized scope entry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// Entry kind.
    pub kind: TargetKind,
    /// Normalized value: lowercase host, canonical IP, or canonical CIDR.
    pub value: String,
}

impl Target {
    /// Parses and normalizes one scope entry.
    pub fn parse(kind: TargetKind, value: &str) -> Result<Self, EngagementError> {
        let raw = value.trim();
        if raw.is_empty() {
            return Err(invalid("target", "scope entry is empty"));
        }
        if raw.len() > 512 {
            return Err(invalid("target", "scope entry exceeds 512 bytes"));
        }
        if raw.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            return Err(invalid(
                "target",
                "scope entries cannot contain whitespace or control characters",
            ));
        }
        let value = match kind {
            TargetKind::Domain => normalize_domain(raw)?,
            TargetKind::Ip => raw
                .parse::<IpAddr>()
                .map_err(|_| invalid("target", "IP scope entry is not a valid address"))?
                .to_string(),
            TargetKind::Cidr => {
                let network = IpNet::from_str(raw)
                    .map_err(|_| invalid("target", "CIDR scope entry is not a valid network"))?;
                if network.prefix_len() == 0 {
                    return Err(invalid(
                        "target",
                        "a /0 scope entry would authorize the entire internet",
                    ));
                }
                network.to_string()
            }
        };
        Ok(Self { kind, value })
    }

    /// Parses a `kind:value` specification such as `domain:staging.example.com`.
    pub fn parse_spec(spec: &str) -> Result<Self, EngagementError> {
        let (kind, value) = spec.split_once(':').ok_or_else(|| {
            invalid(
                "target",
                "scope specification must use KIND:VALUE, for example domain:example.com",
            )
        })?;
        let kind = match kind {
            "domain" => TargetKind::Domain,
            "ip" => TargetKind::Ip,
            "cidr" => TargetKind::Cidr,
            other => {
                return Err(invalid(
                    "target",
                    format!("unknown scope kind `{other}`; use domain, ip, or cidr"),
                ));
            }
        };
        Self::parse(kind, value)
    }

    /// Human and JSON label, for example `cidr:10.0.0.0/24`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{}:{}", self.kind, self.value)
    }

    /// Whether this entry authorizes the given host.
    #[must_use]
    pub fn matches_host(&self, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        match self.kind {
            TargetKind::Domain => host == self.value,
            TargetKind::Ip => host
                .parse::<IpAddr>()
                .is_ok_and(|address| address.to_string() == self.value),
            TargetKind::Cidr => host.parse::<IpAddr>().is_ok_and(|address| {
                self.value
                    .parse::<IpNet>()
                    .is_ok_and(|network| network.contains(&address))
            }),
        }
    }
}

/// A concrete host an action would touch, extracted from operator input.
///
/// Scope covers hosts, not URL paths. The parsed target keeps the scheme and
/// port so an approval can be bound to the exact origin that was reviewed.
/// Equality compares the normalized origin, not the original spelling, so
/// `https://host` and `https://host:443` refer to the same target.
#[derive(Debug, Clone)]
pub struct RequestTarget {
    raw: String,
    host: String,
    port: Option<u16>,
    scheme: Option<String>,
}

impl PartialEq for RequestTarget {
    fn eq(&self, other: &Self) -> bool {
        self.host == other.host && self.port == other.port && self.scheme == other.scheme
    }
}

impl Eq for RequestTarget {}

impl RequestTarget {
    /// Parses a URL, `host:port`, IP address, or bare host name.
    pub fn parse(raw: &str) -> Result<Self, EngagementError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(invalid("target", "action target is empty"));
        }
        if raw.len() > 2048 {
            return Err(invalid("target", "action target exceeds 2048 bytes"));
        }
        if raw.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            return Err(invalid(
                "target",
                "action targets cannot contain whitespace or control characters",
            ));
        }

        if raw.contains("://") {
            let url = Url::parse(raw)
                .map_err(|error| invalid("target", format!("URL cannot be parsed: {error}")))?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err(invalid(
                    "target",
                    "only http and https action targets are supported",
                ));
            }
            if !url.username().is_empty() || url.password().is_some() {
                return Err(invalid(
                    "target",
                    "URLs with embedded credentials are not accepted",
                ));
            }
            let host = match url.host() {
                Some(Host::Domain(domain)) => normalize_domain(domain)?,
                Some(Host::Ipv4(address)) => address.to_string(),
                Some(Host::Ipv6(address)) => address.to_string(),
                None => return Err(invalid("target", "URL has no host")),
            };
            return Ok(Self {
                raw: raw.to_owned(),
                host,
                port: url.port_or_known_default(),
                scheme: Some(url.scheme().to_owned()),
            });
        }

        if raw.contains('/') || raw.contains('?') || raw.contains('#') {
            return Err(invalid(
                "target",
                "non-URL action targets cannot contain path, query, or fragment characters",
            ));
        }

        if let Some(rest) = raw.strip_prefix('[') {
            let (host, tail) = rest
                .split_once(']')
                .ok_or_else(|| invalid("target", "IPv6 target is missing a closing bracket"))?;
            let address = host
                .parse::<IpAddr>()
                .map_err(|_| invalid("target", "bracketed target is not a valid IP address"))?;
            let port = if tail.is_empty() {
                None
            } else {
                let port = tail
                    .strip_prefix(':')
                    .ok_or_else(|| invalid("target", "unexpected text after an IPv6 target"))?;
                Some(parse_port(port)?)
            };
            return Ok(Self {
                raw: raw.to_owned(),
                host: address.to_string(),
                port,
                scheme: None,
            });
        }

        if let Ok(address) = raw.parse::<IpAddr>() {
            return Ok(Self {
                raw: raw.to_owned(),
                host: address.to_string(),
                port: None,
                scheme: None,
            });
        }

        if let Some((host, port)) = raw.rsplit_once(':') {
            if host.contains(':') {
                return Err(invalid(
                    "target",
                    "ambiguous target; bracket IPv6 addresses and include a port explicitly",
                ));
            }
            return Ok(Self {
                raw: raw.to_owned(),
                host: normalize_domain(host)?,
                port: Some(parse_port(port)?),
                scheme: None,
            });
        }

        Ok(Self {
            raw: raw.to_owned(),
            host: normalize_domain(raw)?,
            port: None,
            scheme: None,
        })
    }

    /// Normalized host used for scope matching.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Explicit or scheme-default port, when known.
    #[must_use]
    pub const fn port(&self) -> Option<u16> {
        self.port
    }

    /// Explicit scheme, when the operator supplied a URL.
    #[must_use]
    pub fn scheme(&self) -> Option<&str> {
        self.scheme.as_deref()
    }

    /// Original operator input.
    #[must_use]
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Normalized origin suitable for logs and approval records.
    #[must_use]
    pub fn origin(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        match (&self.scheme, self.port) {
            (Some(scheme), Some(port)) => format!("{scheme}://{host}:{port}"),
            (Some(scheme), None) => format!("{scheme}://{host}"),
            (None, Some(port)) => format!("{host}:{port}"),
            (None, None) => host,
        }
    }
}

fn parse_port(value: &str) -> Result<u16, EngagementError> {
    value
        .parse::<u16>()
        .map_err(|_| invalid("target", "port must be an integer between 1 and 65535"))
        .and_then(|port| {
            if port == 0 {
                Err(invalid("target", "port must be between 1 and 65535"))
            } else {
                Ok(port)
            }
        })
}

fn normalize_domain(value: &str) -> Result<String, EngagementError> {
    let value = value.trim_end_matches('.');
    if value.is_empty() || value.len() > 253 {
        return Err(invalid(
            "target",
            "domain must contain between 1 and 253 characters",
        ));
    }
    if value
        .chars()
        .any(|ch| matches!(ch, '/' | ':' | '@' | '*' | '?' | '_' | '#'))
    {
        return Err(invalid(
            "target",
            "domain contains a character that is not valid in a host name",
        ));
    }
    let lower = value.to_ascii_lowercase();
    for label in lower.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(invalid(
                "target",
                "each domain label must contain between 1 and 63 characters",
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(invalid(
                "target",
                "domain labels cannot start or end with a hyphen",
            ));
        }
        if !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(invalid(
                "target",
                "domain labels can only contain ASCII letters, digits, and hyphens",
            ));
        }
    }
    Ok(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_scope_is_exact_and_case_insensitive() {
        let target = Target::parse(TargetKind::Domain, "Staging.Example.COM.").unwrap();
        assert_eq!(target.value, "staging.example.com");
        assert!(target.matches_host("STAGING.example.com"));
        assert!(!target.matches_host("api.staging.example.com"));
        assert!(!target.matches_host("example.com"));
    }

    #[test]
    fn ip_and_cidr_scope_match_only_addresses() {
        let network = Target::parse(TargetKind::Cidr, "10.10.0.0/24").unwrap();
        assert!(network.matches_host("10.10.0.42"));
        assert!(!network.matches_host("10.10.1.42"));
        assert!(!network.matches_host("staging.example.com"));
        let address = Target::parse(TargetKind::Ip, "2001:db8::1").unwrap();
        assert!(address.matches_host("2001:0db8::1"));
    }

    #[test]
    fn scope_rejects_wildcards_and_the_entire_internet() {
        assert!(Target::parse(TargetKind::Domain, "*.example.com").is_err());
        assert!(Target::parse(TargetKind::Cidr, "0.0.0.0/0").is_err());
        assert!(Target::parse(TargetKind::Cidr, "10.0.0.0/33").is_err());
    }

    #[test]
    fn request_target_extracts_origin_without_paths() {
        let target = RequestTarget::parse("https://staging.example.com:8443/login?x=1").unwrap();
        assert_eq!(target.host(), "staging.example.com");
        assert_eq!(target.port(), Some(8443));
        assert_eq!(target.origin(), "https://staging.example.com:8443");
        assert_eq!(target.scheme(), Some("https"));
    }

    #[test]
    fn request_target_handles_ports_and_ipv6() {
        assert_eq!(
            RequestTarget::parse("staging.example.com:8080")
                .unwrap()
                .origin(),
            "staging.example.com:8080"
        );
        assert_eq!(
            RequestTarget::parse("[2001:db8::1]:443").unwrap().origin(),
            "[2001:db8::1]:443"
        );
        assert_eq!(
            RequestTarget::parse("https://host.example").unwrap(),
            RequestTarget::parse("https://host.example:443").unwrap()
        );
        assert_ne!(
            RequestTarget::parse("https://host.example").unwrap(),
            RequestTarget::parse("http://host.example").unwrap()
        );
        assert!(RequestTarget::parse("https://user:pass@example.com").is_err());
        assert!(RequestTarget::parse("10.0.0.0/24").is_err());
    }
}
