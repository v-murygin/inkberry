//! The only way out to the network: allowed sites, and limits on size, time and type.

pub mod ical;
pub mod open_meteo;
pub mod places;
pub mod whereabouts;

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use inkberry_core::Map;
use inkberry_core::i18n::Locale;
use inkberry_core::manifest::{Format, Manifest, Source};
use rustls::crypto::{CryptoProvider, ring};
use ureq::config::Config;
use ureq::http::header::LOCATION;
use ureq::http::{Response, Uri};
use ureq::tls::TlsConfig;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Body, Error};

use crate::job::units;
use crate::problems::{Cause, Kind};

/// For one fetch with all its redirects.
pub const TIME_LIMIT: Duration = Duration::from_secs(20);
/// In bytes.
pub const LARGEST: usize = 1 << 20;
const REDIRECTS: usize = 5;
const BUFFER: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub https: bool,
    /// In lower case.
    pub host: String,
    pub port: u16,
}

impl Site {
    /// The site of an `http` or `https` address.
    pub fn of(url: &str) -> Result<Site, String> {
        let uri = parse(url)?;
        let https = uri.scheme_str() == Some("https");
        Ok(Site {
            https,
            host: uri.host().unwrap_or_default().to_ascii_lowercase(),
            port: uri.port_u16().unwrap_or(if https { 443 } else { 80 }),
        })
    }
}

/// `ureq` reads addresses with the same parser, so both see the same host.
fn parse(url: &str) -> Result<Uri, String> {
    let uri = url.parse::<Uri>().ok().filter(|uri| {
        matches!(uri.scheme_str(), Some("http" | "https"))
            && uri.host().is_some_and(|host| !host.is_empty())
            // A name before the host makes one site look like another.
            && uri.authority().is_some_and(|authority| !authority.as_str().contains('@'))
    });
    uri.ok_or_else(|| "not a valid http or https address".to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchRequest {
    pub url: String,
    /// Those that may be asked, also after a redirect.
    pub sites: Vec<Site>,
    pub format: Format,
    /// In bytes.
    pub largest: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchError {
    pub kind: ErrorKind,
    /// Names the site at most, never the rest of the address, which can hold a secret.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The site answers with this status.
    Status(u16),
    /// A reply of another type than expected.
    OtherType,
    TooLarge,
    /// A redirect to a site that is not allowed.
    OtherSite,
    /// All the rest.
    NoAnswer,
}

impl From<String> for FetchError {
    fn from(text: String) -> FetchError {
        let kind = ErrorKind::NoAnswer;
        FetchError { kind, text }
    }
}

pub trait Fetch: Send + Sync {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError>;
}

/// Which addresses a site may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Home,
    /// For tests.
    ThisComputerToo,
}

/// Plain `http` stays in the home network; with `https` the certificate proves the host.
pub fn may_connect(https: bool, address: IpAddr, reach: Reach) -> bool {
    let address = address.to_canonical();
    if address.is_loopback() {
        return reach == Reach::ThisComputerToo;
    }
    let nowhere = address.is_unspecified()
        || address.is_multicast()
        || address == IpAddr::V4(Ipv4Addr::BROADCAST);
    let home = match address {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
    };
    !nowhere && (https || home)
}

/// Leaves only addresses that `may_connect` allows. `ureq` asks it for every request and connects
/// to nothing else, so a name cannot change its address in between.
#[derive(Debug)]
struct Guard {
    reach: Reach,
    resolver: DefaultResolver,
}

impl Resolver for Guard {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let https = uri.scheme_str() == Some("https");
        let mut allowed = self.empty();
        for address in self.resolver.resolve(uri, config, timeout)?.iter() {
            if may_connect(https, address.ip(), self.reach) {
                allowed.push(*address);
            }
        }
        if allowed.is_empty() {
            let reason = "not a public https site or a device in the home network";
            return Err(Error::Other(reason.into()));
        }
        Ok(allowed)
    }
}

/// Fetches from the network.
pub struct Live {
    agent: Agent,
    limit: Duration,
}

impl Live {
    /// `limit` is for one fetch with all its redirects.
    pub fn new(reach: Reach, limit: Duration) -> Live {
        let tls = TlsConfig::builder().unversioned_rustls_crypto_provider(Arc::new(crypto()));
        let config = Agent::config_builder()
            .tls_config(tls.build())
            .user_agent(concat!("inkberry/", env!("CARGO_PKG_VERSION")))
            .max_redirects(0) // `fetch` follows them itself
            .http_status_as_error(false)
            .proxy(None) // a proxy from the environment would go around `Guard`
            .max_idle_connections(0)
            .input_buffer_size(BUFFER)
            .output_buffer_size(BUFFER)
            .build();
        let guard = Guard {
            reach,
            resolver: DefaultResolver::default(),
        };
        Live {
            agent: Agent::with_parts(config, DefaultConnector::default(), guard),
            limit,
        }
    }

    fn get(&self, url: &str, end: Instant) -> Result<Response<Body>, Error> {
        let left = end.saturating_duration_since(Instant::now());
        let request = self.agent.get(url).config().timeout_global(Some(left));
        request.build().call()
    }
}

#[expect(
    deprecated,
    reason = "it lacks only post-quantum key exchange; the default one needs a large C build for each board"
)]
fn crypto() -> CryptoProvider {
    ring::default_provider()
}

impl Fetch for Live {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let end = Instant::now() + self.limit;
        let mut url = request.url.clone();
        let mut host = String::new();
        for _ in 0..=REDIRECTS {
            let site = Site::of(&url)?;
            host = site.host.clone();
            let explain = |error: FetchError| FetchError {
                text: format!("{host}: {}", error.text),
                ..error
            };
            if !request.sites.contains(&site) {
                return Err(explain(FetchError {
                    kind: ErrorKind::OtherSite,
                    text: "not one of the allowed sites".to_owned(),
                }));
            }
            let response = self.get(&url, end).map_err(|e| explain(reason(e)))?;
            match location(&response) {
                Some(location) => {
                    url = join(&url, location).map_err(|text| explain(text.into()))?;
                }
                None => return content(response, request).map_err(explain),
            }
        }
        Err(format!("{host}: too many redirects").into())
    }
}

fn location(response: &Response<Body>) -> Option<&str> {
    let location = response.headers().get(LOCATION);
    let location = location.filter(|_| response.status().is_redirection())?;
    str::from_utf8(location.as_bytes()).ok()
}

fn content(mut response: Response<Body>, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(FetchError {
            kind: ErrorKind::Status(status),
            text: format!("status {status}"),
        });
    }
    let body = response.body_mut();
    if !body
        .mime_type()
        .is_none_or(|kind| fits(request.format, kind))
    {
        return Err(FetchError {
            kind: ErrorKind::OtherType,
            text: "a reply of another type than expected".to_owned(),
        });
    }
    let body = body.with_config().limit(request.largest as u64);
    body.read_to_vec().map_err(reason)
}

fn fits(format: Format, kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    match format {
        Format::Json => kind.contains("json") || kind == "text/plain",
        Format::Text => kind.starts_with("text/") || kind.contains("json"),
        Format::Calendar => matches!(
            kind.as_str(),
            "text/calendar" | "text/plain" | "application/octet-stream"
        ),
    }
}

fn reason(error: Error) -> FetchError {
    let text = match error {
        Error::Timeout(_) => "took too long".to_owned(),
        Error::HostNotFound => "not found".to_owned(),
        Error::BodyExceedsLimit(limit) => {
            return FetchError {
                kind: ErrorKind::TooLarge,
                text: format!("the reply is larger than {limit} bytes"),
            };
        }
        Error::Io(error) => error.to_string(),
        Error::Rustls(error) => error.to_string(),
        Error::Other(error) => error.to_string(), // from `Guard`
        // Some of these quote the address.
        _ => "not a proper reply".to_owned(),
    };
    text.into()
}

/// The address that a redirect from `base` to `location` means, without its fragment.
pub fn join(base: &str, location: &str) -> Result<String, String> {
    let base = parse(base)?;
    let location = location.split('#').next().unwrap_or_default();
    let location = escape(location, |byte| byte.is_ascii_graphic());
    let scheme = base.scheme_str().unwrap_or_default();
    let joined = if has_scheme(&location) {
        location
    } else if location.starts_with("//") {
        format!("{scheme}:{location}")
    } else {
        let authority = base.authority().map_or("", |authority| authority.as_str());
        let query = location.find('?').unwrap_or(location.len());
        let (path, query) = location.split_at(query);
        let path = join_paths(base.path(), path);
        format!("{scheme}://{authority}{path}{query}")
    };
    parse(&joined)?;
    Ok(joined)
}

fn has_scheme(location: &str) -> bool {
    let end = location.find([':', '/', '?']);
    end.is_some_and(|end| location[end..].starts_with(':'))
}

fn join_paths(base: &str, path: &str) -> String {
    let folder = &base[..base.rfind('/').map_or(0, |slash| slash + 1)];
    let path = match path {
        "" => base.to_owned(),
        _ if path.starts_with('/') => path.to_owned(),
        _ => format!("{folder}{path}"),
    };
    let mut parts = Vec::new();
    for part in path.split('/').skip(1) {
        match part {
            "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    if path.ends_with("/.") || path.ends_with("/..") {
        parts.push("");
    }
    format!("/{}", parts.join("/"))
}

/// Writes every byte that is not to be kept as `%` and its number.
fn escape(text: &str, keep: impl Fn(u8) -> bool) -> String {
    let escape = |byte| match keep(byte) {
        true => char::from(byte).to_string(),
        false => format!("%{byte:02X}"),
    };
    text.bytes().map(escape).collect()
}

/// For a value inside an address.
pub(crate) fn escape_all(value: &str) -> String {
    escape(value, |byte| {
        byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
    })
}

/// The request for the plugin's source `name`, with the chosen settings and those of the panel in its
/// address. All sources of the plugin are allowed sites.
pub fn for_source(
    manifest: &Manifest,
    name: &str,
    settings: &Map,
    locale: &Locale,
) -> Result<FetchRequest, Cause> {
    let settings = manifest.settings_with(settings);
    let sources = &manifest.sources;
    let source = sources.iter().find(|source| source.name == name);
    let unknown = || Cause::new(Kind::Mistake, format!("no source is called `{name}`"));
    let source = source.ok_or_else(unknown)?;
    let url = address(source, &settings, locale).map_err(|key| {
        let text = format!("setting `{key}` is empty or not the name of a host");
        Cause::new(Kind::Setting, text)
    })?;
    // Another source may have no address yet, because its setting is empty.
    let filled = sources
        .iter()
        .flat_map(|other| address(other, &settings, locale));
    Ok(FetchRequest {
        url,
        sites: filled.flat_map(|url| Site::of(&url)).collect(),
        format: source.format,
        largest: LARGEST,
    })
}

/// The setting without which the plugin's source `name` has no address.
pub(crate) fn unfilled(
    manifest: &Manifest,
    name: &str,
    settings: &Map,
    locale: &Locale,
) -> Option<String> {
    let source = manifest.sources.iter().find(|source| source.name == name)?;
    address(source, &manifest.settings_with(settings), locale).err()
}

/// Or the key of the setting that is empty or does not fit.
fn address(source: &Source, settings: &Map, locale: &Locale) -> Result<String, String> {
    source.fill_url(|before, key| {
        match key {
            "panel.language" => return Ok(escape_all(&locale.lang)),
            "panel.units" => return Ok(units(locale).to_owned()),
            _ => {}
        }
        let value = &settings[key]; // the manifest has no address without its settings
        let value = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        let after_scheme = before.split_once("://").map_or("", |(_, after)| after);
        if value.is_empty() {
            Err(key.to_owned())
        } else if after_scheme.contains(['/', '?', '#']) {
            Ok(escape_all(&value))
        } else if is_host(&value) {
            Ok(value)
        } else {
            Err(key.to_owned())
        }
    })
}

/// Also a part of a host, or a host with its port.
fn is_host(value: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b".-:".contains(&byte);
    !value.is_empty() && value.bytes().all(allowed)
}
