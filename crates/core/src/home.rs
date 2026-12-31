//! Which hosts are at home, and which host an address of a source asks.

use std::net::IpAddr;

/// Endings that only home networks use.
pub const HOME_ENDINGS: [&str; 5] = [".local", ".lan", ".home", ".home.arpa", ".internal"];

/// Whether a host can only be at home: a private address, a name without a dot, an ending for home.
/// This computer counts too; the fetch refuses it.
pub fn is_home(host: &str) -> bool {
    if let Some(address) = address(host) {
        return match address.to_canonical() {
            IpAddr::V4(v4) => {
                let [first, second, ..] = v4.octets();
                let is_shared = first == 100 && (64..128).contains(&second);
                v4.is_private() || v4.is_link_local() || v4.is_loopback() || is_shared
            }
            IpAddr::V6(v6) => {
                v6.is_unique_local() || v6.is_unicast_link_local() || v6.is_loopback()
            }
        };
    }
    let host = host.to_ascii_lowercase();
    let is_name = |name: &str| !name.is_empty() && !name.contains(['[', ']', ':']);
    let inside = HOME_ENDINGS.iter().find_map(|end| host.strip_suffix(end));
    match inside {
        Some(name) => is_name(name),
        None => is_name(&host) && !host.contains('.') && !is_number(&host),
    }
}

/// An address as a URL writes it, with brackets for one of IPv6.
fn address(host: &str) -> Option<IpAddr> {
    match host.strip_prefix('[') {
        Some(rest) => rest.strip_suffix(']')?.parse().ok().map(IpAddr::V6),
        None => host.parse().ok().map(IpAddr::V4),
    }
}

/// `134744072` and `0x08080808` are other ways to write 8.8.8.8.
pub(crate) fn is_number(host: &str) -> bool {
    host.starts_with("0x") || host.bytes().all(|byte| byte.is_ascii_digit())
}

/// The host of an address of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host<'a> {
    Fixed(&'a str),
    /// The key of the setting that is all of it.
    Typed(&'a str),
}

/// The longest address that a person can type.
pub const LONGEST_TYPED: usize = 1000;

/// An address as a person types it, perhaps without `https://`, made whole; at home it gets `http://`.
/// None if it is no address that can be asked.
pub fn whole(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let url = match typed.split_once("://") {
        Some((scheme, rest)) => format!("{}://{rest}", scheme.to_ascii_lowercase()),
        None => {
            let host = typed.split('/').next().unwrap_or_default();
            let name = host.split(':').next().unwrap_or_default();
            let scheme = if is_home(name) { "http" } else { "https" };
            format!("{scheme}://{typed}")
        }
    };
    is_whole(&url).then_some(url)
}

/// Whether it is a complete address with a host in it. Nothing at home is needed for `https`.
pub fn is_whole(url: &str) -> bool {
    let is_visible = url.bytes().all(|byte| byte.is_ascii_graphic());
    is_visible
        && url.len() <= LONGEST_TYPED
        && !url.contains("{{")
        && matches!(host_of(url), Ok(Host::Fixed(_)))
}

/// Reads the host, with nothing in it that could be read in two ways.
pub fn host_of(url: &str) -> Result<Host<'_>, String> {
    let after = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let after = after.ok_or("the address does not start with https:// or http://")?;
    let place = after.split_once('/').map_or(after, |(place, _)| place);
    let (host, rest) = match place.strip_prefix("{{") {
        Some(typed) => {
            let (key, rest) = typed
                .split_once("}}")
                .ok_or("the host has `{{` without `}}`")?;
            (Host::Typed(key.trim()), rest)
        }
        None => {
            let is_v6 = place.starts_with('[');
            let end = match is_v6 {
                true => place.find(']').map(|end| end + 1),
                false => place.find(':'),
            };
            let (host, rest) = place.split_at(end.unwrap_or(place.len()));
            let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b".-".contains(&byte);
            let is_host = match is_v6 {
                true => address(host).is_some(),
                false => !host.is_empty() && host.bytes().all(is_plain),
            };
            if !is_host {
                return Err("the host is not made of a-z, 0-9, . and -".to_owned());
            }
            (Host::Fixed(host), rest)
        }
    };
    let is_port =
        |port: &str| port.bytes().all(|byte| byte.is_ascii_digit()) && port.parse::<u16>().is_ok();
    match rest.is_empty() || rest.strip_prefix(':').is_some_and(is_port) {
        true => Ok(host),
        false => Err("after the host comes only a port, like :8080".to_owned()),
    }
}
