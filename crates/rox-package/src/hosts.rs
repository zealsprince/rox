//! The computers a sandboxed plugin may reach when its manifest lists them
//! (ADR 39 as amended 2026-11-28): `"sandbox": {"network": ["api.example.org"]}`.
//! This is the grammar, read at load, and the address classes the proxy
//! holds every connection to. What enforces the list is the proxy and the
//! plugin's own network namespace, both in `rox-plugins`. It lives here so
//! the catalog's client reads a listed host with the same grammar.
//!
//! An entry is a host, never a URL: a lowercase name of two labels or more,
//! a name under `*.` that stands for exactly one label more, or an IP
//! literal (IPv6 in brackets), with an optional `:port`, 443 unless written.
//! `http://` in front says the plugin speaks plain HTTP there, port 80
//! unless written, and the card says it's unencrypted. A literal in a
//! private range is allowed and worded as a computer on the user's own
//! network. Loopback, link-local, the cloud metadata address and every other
//! special range are refused, written or resolved.

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most entries a manifest lists. More than this is a plugin that wants
/// the network and should say so.
pub const MAX_HOSTS: usize = 32;

/// The refusals a plugin's row shows, newest last.
pub const REFUSALS_KEPT: usize = 8;

/// What a host name stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name {
    /// This name and no other.
    Exact(String),
    /// Any one label under this name: `*.cdn.example.org` holds
    /// `a.cdn.example.org` and neither `cdn.example.org` nor
    /// `a.b.cdn.example.org`.
    Wildcard(String),
    /// This address, as written.
    Ip(IpAddr),
}

/// One entry of a manifest's host list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The entry as the manifest wrote it, which the card shows.
    pub written: String,
    pub name: Name,
    pub port: u16,
    /// Written with `http://`: plain HTTP, forwarded as well as tunnelled.
    pub plain: bool,
}

/// Where an address leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Public,
    /// The user's own network: the RFC 1918 ranges, carrier-grade NAT and
    /// IPv6 unique-local and site-local addresses.
    Private,
    /// This machine, link-local (the cloud metadata address among them),
    /// multicast, broadcast, documentation, benchmarking and reserved
    /// ranges. Never reached through the proxy.
    Special,
}

impl Target {
    pub fn parse(text: &str) -> Result<Target, String> {
        let refuse = |why: &str| Err(format!("{text:?} {why}"));

        let (plain, rest) = match text.strip_prefix("http://") {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        if rest.contains("://") {
            return refuse("is a URL: write the host, and http:// only for plain HTTP");
        }
        if rest.is_empty()
            || rest
                .chars()
                .any(|c| "/?#@ \\".contains(c) || c.is_control())
        {
            return refuse("isn't a host and an optional port");
        }

        let (host, port) = match split_port(rest) {
            Ok(split) => split,
            Err(why) => return refuse(why),
        };
        let port = match port {
            Some(port) => port,
            None if plain => 80,
            None => 443,
        };

        let name = match host_literal(host) {
            Some(ip) if class(ip) == Class::Special => {
                return refuse(
                    "is this computer, a link-local or a reserved address, which a plugin never reaches",
                );
            }
            Some(ip) => Name::Ip(ip),
            None if host.starts_with('[') => return refuse("isn't an IPv6 address"),
            None => match host.strip_prefix("*.") {
                Some(parent) => {
                    if let Err(why) = check_name(parent) {
                        return refuse(&why);
                    }
                    Name::Wildcard(parent.to_string())
                }
                None => {
                    if let Err(why) = check_name(host) {
                        return refuse(&why);
                    }
                    Name::Exact(host.to_string())
                }
            },
        };

        Ok(Target {
            written: text.to_string(),
            name,
            port,
            plain,
        })
    }

    /// An IP literal on the user's own network, which the card words as
    /// that.
    pub fn private(&self) -> bool {
        matches!(self.name, Name::Ip(ip) if class(ip) == Class::Private)
    }

    pub fn wildcard(&self) -> bool {
        matches!(self.name, Name::Wildcard(_))
    }

    /// Whether a connection to `host`, as a client writes it in CONNECT or
    /// an absolute URL, and `port` is this entry's.
    pub fn matches(&self, host: &str, port: u16) -> bool {
        if port != self.port {
            return false;
        }

        let host = host.to_ascii_lowercase();
        match &self.name {
            Name::Exact(name) => host == *name,
            Name::Wildcard(parent) => host
                .strip_suffix(parent.as_str())
                .and_then(|head| head.strip_suffix('.'))
                .is_some_and(|label| check_label(label).is_ok()),
            Name::Ip(ip) => host_literal(&host) == Some(*ip),
        }
    }
}

/// A manifest's whole list, refused as a whole when one entry is.
pub fn parse_all(list: &[String]) -> Result<Vec<Target>, String> {
    if list.is_empty() {
        return Err("lists no host: name one, or leave network out".into());
    }
    if list.len() > MAX_HOSTS {
        return Err(format!("lists more than {MAX_HOSTS} hosts"));
    }

    let mut targets: Vec<Target> = Vec::with_capacity(list.len());
    for text in list {
        let target = Target::parse(text)?;
        if targets
            .iter()
            .any(|seen| seen.name == target.name && seen.port == target.port)
        {
            return Err(format!("{text:?} is listed twice"));
        }
        targets.push(target);
    }

    Ok(targets)
}

/// `host` and the port after it. A bare IPv6 address has colons of its own,
/// so it has to be in brackets.
fn split_port(text: &str) -> Result<(&str, Option<u16>), &'static str> {
    let (host, port) = match text.strip_prefix('[') {
        Some(inner) => {
            let close = inner.find(']').ok_or("has an unclosed [")?;
            let after = &inner[close + 1..];
            let port = match after {
                "" => None,
                _ => Some(after.strip_prefix(':').ok_or("has text after its ]")?),
            };
            (&text[..close + 2], port)
        }
        None => match text.matches(':').count() {
            0 => (text, None),
            1 => {
                let (host, port) = text.split_once(':').unwrap_or((text, ""));
                (host, Some(port))
            }
            _ => return Err("is an IPv6 address outside brackets"),
        },
    };

    let port = match port {
        None => None,
        Some(digits) => {
            let valid = !digits.is_empty()
                && digits.len() <= 5
                && digits.bytes().all(|b| b.is_ascii_digit());
            match digits.parse::<u16>() {
                Ok(port) if valid && port > 0 => Some(port),
                _ => return Err("has a port outside 1 to 65535"),
            }
        }
    };

    Ok((host, port))
}

/// An IPv4 literal, or an IPv6 one in brackets.
fn host_literal(host: &str) -> Option<IpAddr> {
    match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(inner) => inner.parse::<Ipv6Addr>().ok().map(IpAddr::V6),
        None => host.parse::<Ipv4Addr>().ok().map(IpAddr::V4),
    }
}

/// A name the card can show as written and a resolver reads one way: ASCII
/// lowercase labels (an international name in its `xn--` form), two at
/// least, the last not all digits, never this machine's own.
fn check_name(name: &str) -> Result<(), String> {
    if name.len() > 253 {
        return Err("is longer than a host name can be".into());
    }
    if name.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err("has capitals: write it in lowercase".into());
    }

    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 {
        return Err("names a single label: write the whole name".into());
    }
    for label in &labels {
        check_label(label)?;
    }
    if labels
        .last()
        .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("isn't a host name or an IPv4 address".into());
    }
    if name == "localhost" || name.ends_with(".localhost") {
        return Err("is this computer, which a plugin never reaches".into());
    }

    Ok(())
}

fn check_label(label: &str) -> Result<(), String> {
    let fits = !label.is_empty()
        && label.len() <= 63
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-');

    match fits {
        true => Ok(()),
        false => Err("has a label that isn't letters, digits and inner hyphens".into()),
    }
}

/// Where `ip` leads. An IPv6 address that holds an IPv4 one (mapped, NAT64,
/// 6to4) leads where that one does.
pub fn class(ip: IpAddr) -> Class {
    match ip {
        IpAddr::V4(ip) => class_v4(ip),
        IpAddr::V6(ip) => class_v6(ip),
    }
}

fn class_v4(ip: Ipv4Addr) -> Class {
    let [a, b, c, _] = ip.octets();

    let special = a == 0
        || a == 127
        || (a == 169 && b == 254)
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b & 0xfe) == 18)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 224;
    if special {
        return Class::Special;
    }

    let private = a == 10
        || (a == 172 && (b & 0xf0) == 16)
        || (a == 192 && b == 168)
        || (a == 100 && (b & 0xc0) == 64);
    match private {
        true => Class::Private,
        false => Class::Public,
    }
}

fn class_v6(ip: Ipv6Addr) -> Class {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return class_v4(v4);
    }

    let s = ip.segments();
    let embedded = |hi: u16, lo: u16| class_v4(Ipv4Addr::from(((hi as u32) << 16) | lo as u32));

    match s {
        // NAT64's well-known prefix holds the IPv4 address it reaches.
        [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => embedded(hi, lo),
        // 6to4 holds its relay's IPv4 address.
        [0x2002, hi, lo, ..] => embedded(hi, lo),
        // Teredo, documentation and ORCHID tunnel or name nothing to reach.
        [0x2001, 0, ..] | [0x2001, 0xdb8, ..] => Class::Special,
        [0x2001, second, ..] if (0x10..0x30).contains(&second) => Class::Special,
        [first, ..] if (first & 0xfe00) == 0xfc00 => Class::Private,
        [first, ..] if (first & 0xffc0) == 0xfec0 => Class::Private,
        // Global unicast is 2000::/3; the rest is this machine, link-local,
        // multicast, the old compatible form or unassigned.
        [first, ..] if (first & 0xe000) == 0x2000 => Class::Public,
        _ => Class::Special,
    }
}

/// Why a connection was turned away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// No entry in the manifest names this host and port.
    Undeclared,
    /// Plain HTTP to an entry written without `http://`.
    NotPlain,
    /// The name resolves to the user's own network or this machine only.
    Resolves(Class),
    /// The name doesn't resolve.
    Unresolved(String),
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::Undeclared => write!(f, "its manifest doesn't list it"),
            Why::NotPlain => write!(f, "its manifest lists it for HTTPS, not plain HTTP"),
            Why::Resolves(Class::Private) => {
                write!(f, "it resolves to an address on your own network")
            }
            Why::Resolves(_) => write!(f, "it resolves to this computer or a reserved address"),
            Why::Unresolved(e) => write!(f, "it doesn't resolve: {e}"),
        }
    }
}

/// One refusal, for the plugin's row and its author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// `host:port` as the plugin asked for it.
    pub target: String,
    pub why: Why,
}

/// What a plugin tried and was refused, kept across its restarts so the
/// row still says it after a crash.
#[derive(Default)]
pub struct Refusals {
    seen: Mutex<VecDeque<Refusal>>,
}

/// Bumped on every new refusal, so a page that reads plugin state redraws.
static REFUSED: AtomicU64 = AtomicU64::new(0);

pub fn refusals_generation() -> u64 {
    REFUSED.load(Ordering::Relaxed)
}

impl Refusals {
    /// Newest last, one per target.
    pub fn list(&self) -> Vec<Refusal> {
        self.seen
            .lock()
            .map(|seen| seen.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn note(&self, refusal: Refusal) {
        let Ok(mut seen) = self.seen.lock() else {
            return;
        };

        seen.retain(|old| old.target != refusal.target);
        if seen.len() == REFUSALS_KEPT {
            seen.pop_front();
        }
        seen.push_back(refusal);
        REFUSED.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Target {
        Target::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_host_takes_443_and_http_takes_80_unless_written() {
        let api = parsed("api.example.org");
        assert_eq!(api.name, Name::Exact("api.example.org".into()));
        assert_eq!((api.port, api.plain), (443, false));

        assert_eq!(parsed("api.example.org:8443").port, 8443);

        let radio = parsed("http://radio.example.net");
        assert_eq!((radio.port, radio.plain), (80, true));
        assert_eq!(parsed("http://radio.example.net:8000").port, 8000);
        assert_eq!(radio.written, "http://radio.example.net");
    }

    #[test]
    fn a_wildcard_stands_for_one_label_and_no_more() {
        let cdn = parsed("*.cdn.example.org");
        assert!(cdn.wildcard());

        assert!(cdn.matches("ia801.cdn.example.org", 443));
        assert!(
            cdn.matches("IA801.CDN.example.org", 443),
            "names are caseless"
        );
        assert!(!cdn.matches("cdn.example.org", 443), "not the parent");
        assert!(!cdn.matches("a.b.cdn.example.org", 443), "not two labels");
        assert!(!cdn.matches("evilcdn.example.org", 443));
        assert!(!cdn.matches("a.cdn.example.org.evil.net", 443));
        assert!(
            !cdn.matches("ia801.cdn.example.org", 80),
            "not another port"
        );
        assert!(!cdn.matches("-x.cdn.example.org", 443));
    }

    #[test]
    fn only_the_name_and_port_written_match() {
        let api = parsed("api.example.org");
        assert!(api.matches("api.example.org", 443));
        assert!(!api.matches("api.example.org", 80));
        assert!(!api.matches("www.api.example.org", 443));
        assert!(
            !api.matches("api.example.org.", 443),
            "a trailing dot is another spelling"
        );
    }

    #[test]
    fn an_ip_literal_is_shown_and_matched_as_written() {
        let public = parsed("203.0.114.7:8000");
        assert_eq!(public.name, Name::Ip("203.0.114.7".parse().unwrap()));
        assert!(public.matches("203.0.114.7", 8000));
        assert!(!public.private());

        let nas = parsed("192.168.1.20:8000");
        assert!(nas.private(), "a computer on the user's own network");
        let v6 = parsed("[2001:4860::8888]");
        assert!(v6.matches("[2001:4860::8888]", 443));
        assert!(parsed("[fd00::1]:9000").private());
    }

    #[test]
    fn this_machine_link_local_and_reserved_ranges_are_refused() {
        for text in [
            "127.0.0.1",
            "127.1.2.3:80",
            "169.254.169.254",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.2.1",
            "[::1]",
            "[::]",
            "[fe80::1]",
            "[ff02::1]",
            "[::ffff:127.0.0.1]",
            "[::ffff:169.254.169.254]",
            "[64:ff9b::7f00:1]",
            "[2002:7f00:1::]",
            "[2001:db8::1]",
            "localhost",
            "api.localhost",
        ] {
            assert!(Target::parse(text).is_err(), "{text} was let through");
        }
    }

    #[test]
    fn anything_but_a_host_and_a_port_is_refused() {
        for text in [
            "",
            "https://api.example.org",
            "ftp://api.example.org",
            "api.example.org/path",
            "user@api.example.org",
            "api.example.org:0",
            "api.example.org:65536",
            "api.example.org:",
            "api.example.org:+80",
            "api.example.org:4 43",
            "Api.Example.org",
            "example",
            "*.org",
            "*",
            "*.*.example.org",
            "a.*.example.org",
            "-a.example.org",
            "a..example.org",
            "api.example.org.",
            "1.2.3",
            "2001:db8::1",
            "[2001:4860::8888",
            "[2001:4860::8888]x",
            "[not-v6]",
            "exa mple.org",
            "ünicode.example.org",
        ] {
            assert!(Target::parse(text).is_err(), "{text:?} was let through");
        }
    }

    #[test]
    fn a_list_is_one_to_thirty_two_hosts_each_once() {
        assert!(parse_all(&[]).is_err());

        let two = [
            "api.example.org".to_string(),
            "*.cdn.example.org".to_string(),
        ];
        assert_eq!(parse_all(&two).unwrap().len(), 2);

        let twice = [
            "api.example.org".to_string(),
            "api.example.org:443".to_string(),
        ];
        assert!(parse_all(&twice).is_err(), "the same host and port twice");

        let many: Vec<String> = (0..=MAX_HOSTS)
            .map(|n| format!("h{n}.example.org"))
            .collect();
        assert!(parse_all(&many).is_err());
        assert!(parse_all(&many[..MAX_HOSTS]).is_ok());
    }

    #[test]
    fn addresses_are_public_private_or_never_reached() {
        let of = |text: &str| class(text.parse().unwrap());

        for public in [
            "93.184.215.14",
            "8.8.8.8",
            "2606:4700::1111",
            "[::ffff:1.1.1.1]",
        ] {
            let text = public.trim_start_matches('[').trim_end_matches(']');
            assert_eq!(of(text), Class::Public, "{public}");
        }
        for private in [
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "100.64.0.1",
            "fd12::1",
            "::ffff:192.168.0.1",
        ] {
            assert_eq!(of(private), Class::Private, "{private}");
        }
        for special in [
            "127.0.0.1",
            "169.254.169.254",
            "0.1.2.3",
            "198.18.0.1",
            "240.0.0.1",
            "::1",
            "fe80::1",
            "ff02::1",
            "64:ff9b::a9fe:a9fe",
            "2002:a9fe:a9fe::",
            "2001::1",
            "::127.0.0.1",
        ] {
            assert_eq!(of(special), Class::Special, "{special}");
        }

        // Next to a range, not in it.
        assert_eq!(of("172.32.0.1"), Class::Public);
        assert_eq!(of("100.128.0.1"), Class::Public);
        assert_eq!(
            of("64:ff9b::808:808"),
            Class::Public,
            "NAT64 to a public address"
        );
    }
}
