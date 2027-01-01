//! The only way out to the network: allowed sites, and limits on size, time and type.

pub mod air;
pub mod caldav;
pub mod calendars;
pub mod device;
pub mod exchange;
pub mod holidays;
pub mod ical;
pub mod open_meteo;
pub mod places;
pub mod whereabouts;

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use inkberry_core::Map;
use inkberry_core::home::is_home;
use inkberry_core::i18n::Locale;
use inkberry_core::manifest::{Address, Format, Manifest, SettingKind, Source};
use inkberry_core::settings::{Fingerprint, Screen};
use rustls::crypto::{CryptoProvider, ring};
use serde_json::Value;
use ureq::config::Config;
use ureq::http::header::{ACCEPT_ENCODING, LOCATION, RETRY_AFTER};
use ureq::http::{Response, Uri};
use ureq::tls::TlsConfig;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{
    Connector, DefaultConnector, NextTimeout, RustlsConnector, TcpConnector,
};
use ureq::{Agent, Body, Error, RequestBuilder, Timeout};

use crate::job::units;
use crate::problems::{Cause, Kind};
use device::{Device, Stranger};
use exchange::{Answered, Exchange, Whom};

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

    /// How `Screen::trusted` names it.
    pub fn name(&self) -> String {
        format!("{}:{}", self.host, self.port)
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
    /// Those of `sites` that may lead to a device at home.
    pub at_home: Vec<Site>,
    pub format: Format,
    /// In bytes.
    pub largest: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchError {
    pub kind: ErrorKind,
    /// Names the site at most, never the rest of the address, which can hold a secret.
    pub text: String,
    /// How long the site asks to be left alone.
    pub retry_after: Option<Duration>,
    /// Its name is not known here, or no way leads to it. If the site exists, there is no internet.
    pub is_unreachable: bool,
    /// It has answered, but a person has to agree to its certificate first.
    pub stranger: Option<Stranger>,
}

/// A file that does not go through the memory.
pub struct Download<'a> {
    pub url: &'a str,
    /// Those that may be asked, also after a redirect. None of them may be at home.
    pub sites: &'a [Site],
    /// With a body it is a POST.
    pub body: Option<&'a [u8]>,
    pub headers: &'a [(&'a str, &'a str)],
    /// If not, a redirect is reported and not followed.
    pub follow: bool,
    /// In bytes.
    pub largest: u64,
    pub end: Instant,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Received {
    pub bytes: u64,
    /// The address of a redirect that was not followed.
    pub leads_to: Option<String>,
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
    /// A download was cut off.
    BeforeTheEnd,
    /// A download was still coming when its time was over.
    TooSlow,
    /// What came could not be written.
    NotSaved,
    /// A script asks for something that cannot be sent.
    Refused,
    /// All the rest.
    NoAnswer,
}

impl From<String> for FetchError {
    fn from(text: String) -> FetchError {
        FetchError::new(ErrorKind::NoAnswer, text)
    }
}

impl FetchError {
    pub fn new(kind: ErrorKind, text: impl Into<String>) -> FetchError {
        FetchError {
            kind,
            text: text.into(),
            retry_after: None,
            is_unreachable: false,
            stranger: None,
        }
    }
}

pub trait Fetch: Send + Sync {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError>;

    /// Writes what comes into `into`, as it comes.
    fn download(&self, _: &Download, _into: &mut dyn Write) -> Result<Received, FetchError> {
        Err("there are no downloads here".to_owned().into())
    }

    /// Sends what a script asks. A JPEG or PNG goes into `picture`.
    fn exchange(&self, _: &Exchange, _picture: &mut dyn Write) -> Result<Answered, FetchError> {
        Err("nothing can be sent here".to_owned().into())
    }
}

/// Which addresses a site may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Home,
    /// For tests.
    ThisComputerToo,
}

/// Where an address leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Nowhere,
    /// To this computer itself.
    Here,
    Home,
    Internet,
}

/// `own`: the address from which this computer would ask, see `own_for`.
pub fn where_is(address: IpAddr, own: Option<IpAddr>) -> Where {
    let address = address.to_canonical();
    let own = own.map(|own| own.to_canonical());
    if address.is_loopback() || own == Some(address) {
        return Where::Here;
    }
    if address.is_unspecified()
        || address.is_multicast()
        || address == IpAddr::V4(Ipv4Addr::BROADCAST)
    {
        return Where::Nowhere;
    }
    let is_beside = match (address, own) {
        // All devices of a network share the first half, also with addresses in the internet.
        (IpAddr::V6(v6), Some(IpAddr::V6(own))) => v6.segments()[..4] == own.segments()[..4],
        _ => false,
    };
    let host = match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    };
    match is_beside || is_home(&host) {
        true => Where::Home,
        false => Where::Internet,
    }
}

/// The address from which this computer would ask another one: for one of its own the same. Nothing
/// is sent.
fn own_for(to: SocketAddr) -> Option<IpAddr> {
    let any: IpAddr = match to {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect(to).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// Plain `http` stays in the home network; with `https` the certificate proves the host. A device at
/// home is asked only if the site is in `FetchRequest::at_home`: otherwise its owner could lead the
/// name to any of them.
pub fn may_connect(https: bool, at_home: bool, place: Where, reach: Reach) -> bool {
    match place {
        Where::Nowhere => false,
        Where::Here => reach == Reach::ThisComputerToo,
        Where::Home => at_home,
        Where::Internet => https,
    }
}

const NOT_PUBLIC: &str = "not a public https site or a device in the home network";

/// Leaves only addresses that `may_connect` allows. `ureq` asks it for every request and connects
/// to nothing else, so a name cannot change its address in between.
#[derive(Debug)]
struct Guard {
    reach: Reach,
    at_home: bool,
    resolver: DefaultResolver,
}

impl Guard {
    fn new(reach: Reach, at_home: bool) -> Guard {
        Guard {
            reach,
            at_home,
            resolver: DefaultResolver::default(),
        }
    }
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
        let mut refused = Where::Nowhere;
        let found = self.resolver.resolve(uri, config, timeout);
        let found = found.map_err(|error| match error {
            Error::Io(_) => Error::HostNotFound, // each system has its own words for it
            error => error,
        })?;
        for address in found.iter() {
            let place = where_is(address.ip(), own_for(*address));
            match may_connect(https, self.at_home, place, self.reach) {
                true => allowed.push(*address),
                false => refused = place,
            }
        }
        if allowed.is_empty() {
            let reason = match refused {
                Where::Here => "leads to this computer itself, not to a device in the home network",
                Where::Home => {
                    "leads to a device in the home network, which only a person may name"
                }
                _ => NOT_PUBLIC,
            };
            return Err(Error::Other(reason.into()));
        }
        Ok(allowed)
    }
}

/// Fetches from the network.
pub struct Live {
    /// For sites, and for what may be at home.
    internet: Agent,
    home: Agent,
    config: Config,
    reach: Reach,
    limit: Duration,
}

/// What a site has answered at the end of all redirects.
struct Answer {
    url: String,
    host: String,
    response: Response<Body>,
}

impl Live {
    /// `limit` is for one fetch with all its redirects, and in a download for each time that nothing
    /// arrives.
    pub fn new(reach: Reach, limit: Duration) -> Live {
        let tls = TlsConfig::builder().unversioned_rustls_crypto_provider(Arc::new(crypto()));
        let config = Agent::config_builder()
            .tls_config(tls.build())
            .user_agent(concat!("inkberry/", env!("CARGO_PKG_VERSION")))
            .max_redirects(0) // `follow` does it
            .http_status_as_error(false)
            .proxy(None) // a proxy from the environment would go around `Guard`
            .max_idle_connections(0)
            .input_buffer_size(BUFFER)
            .output_buffer_size(BUFFER)
            .build();
        let agent = |at_home| {
            let guard = Guard::new(reach, at_home);
            Agent::with_parts(config.clone(), DefaultConnector::default(), guard)
        };
        Live {
            internet: agent(false),
            home: agent(true),
            config,
            reach,
            limit,
        }
    }

    /// For one request to an address that a person has typed. At home it may have this certificate.
    fn device(&self, trusted: Option<Fingerprint>) -> Agent {
        let reach = self.reach;
        let connector = TcpConnector::default()
            .chain(Device { trusted, reach })
            .chain(RustlsConnector::default());
        Agent::with_parts(self.config.clone(), connector, Guard::new(reach, true))
    }
}

/// Asks `url` and follows at most `most` redirects, see `redirected`. With 0 a redirect is an answer.
fn follow(
    url: &str,
    sites: &[Site],
    at_home: &[Site],
    most: usize,
    ask: impl Fn(&str, &Site) -> Result<Response<Body>, Error>,
) -> Result<Answer, FetchError> {
    let mut url = url.to_owned();
    let mut left = most;
    loop {
        let site = allowed(&url, sites)?;
        let response = ask(&url, &site).map_err(|error| at(&site.host, reason(error)))?;
        let Some(location) = location(&response).filter(|_| most > 0) else {
            let host = site.host;
            return Ok(Answer {
                url,
                host,
                response,
            });
        };
        if left == 0 {
            return Err(at(&site.host, "too many redirects".to_owned().into()));
        }
        left -= 1;
        let next = redirected(&url, location, sites, at_home);
        url = next.map_err(|error| at(&site.host, error))?;
    }
}

fn at(host: &str, error: FetchError) -> FetchError {
    FetchError {
        text: format!("{host}: {}", error.text),
        ..error
    }
}

fn allowed(url: &str, sites: &[Site]) -> Result<Site, FetchError> {
    let site = Site::of(url)?;
    match sites.contains(&site) {
        true => Ok(site),
        false => {
            let text = format!("{}: not one of the allowed sites", site.host);
            Err(FetchError::new(ErrorKind::OtherSite, text))
        }
    }
}

/// Where a redirect leads, if that is allowed. A site cannot send us to a device at home, although
/// the plugin may ask both: some devices do something as soon as they are asked.
pub fn redirected(
    from: &str,
    location: &str,
    sites: &[Site],
    at_home: &[Site],
) -> Result<String, FetchError> {
    let url = join(from, location)?;
    let (from, to) = (Site::of(from)?, allowed(&url, sites)?);
    let text = if from.https && !to.https {
        "a redirect from https to http"
    } else if at_home.contains(&to) && !at_home.contains(&from) {
        "a redirect to a device in the home network"
    } else {
        return Ok(url);
    };
    Err(FetchError::new(ErrorKind::OtherSite, text))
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
        let ask = |url: &str, site: &Site| {
            let agent = match request.at_home.contains(site) {
                true => &self.home,
                false => &self.internet,
            };
            let left = end.saturating_duration_since(Instant::now());
            let request = agent.get(url).config().timeout_global(Some(left));
            request.build().call()
        };
        let (url, sites) = (&request.url, &request.sites);
        let answer = follow(url, sites, &request.at_home, REDIRECTS, ask)?;
        content(answer.response, request).map_err(|error| at(&answer.host, error))
    }

    fn download(&self, asked: &Download, into: &mut dyn Write) -> Result<Received, FetchError> {
        self.load(asked, into).map_err(|error| match error.kind {
            ErrorKind::NoAnswer if Instant::now() >= asked.end => FetchError {
                kind: ErrorKind::TooSlow,
                ..error
            },
            _ => error,
        })
    }

    fn exchange(
        &self,
        exchange: &Exchange,
        picture: &mut dyn Write,
    ) -> Result<Answered, FetchError> {
        self.answer(exchange, picture)
    }
}

impl Live {
    fn load(&self, asked: &Download, into: &mut dyn Write) -> Result<Received, FetchError> {
        let ask = |url: &str, _: &Site| match asked.body {
            None => self.prepare(self.internet.get(url), asked).call(),
            Some(body) => self.prepare(self.internet.post(url), asked).send(body),
        };
        let most = if asked.follow { REDIRECTS } else { 0 };
        let answer = follow(asked.url, asked.sites, &[], most, ask)?;
        let received = match location(&answer.response) {
            Some(location) => join(&answer.url, location)
                .map_err(FetchError::from)
                .map(|url| Received {
                    bytes: 0,
                    leads_to: Some(url),
                }),
            None => save(answer.response, asked.largest, into),
        };
        received.map_err(|error| at(&answer.host, error))
    }

    fn prepare<B>(&self, request: RequestBuilder<B>, asked: &Download) -> RequestBuilder<B> {
        // A packed file is wanted as it is.
        let mut request = request.header(ACCEPT_ENCODING, "identity");
        for (name, value) in asked.headers {
            request = request.header(*name, *value);
        }
        let left = asked.end.saturating_duration_since(Instant::now());
        let request = request.config().timeout_global(Some(left));
        let request = request
            .timeout_resolve(Some(self.limit))
            .timeout_connect(Some(self.limit))
            .timeout_per_read(Some(self.limit));
        request.build()
    }
}

/// Counts what comes, whatever length the site has named.
fn save(
    mut response: Response<Body>,
    largest: u64,
    into: &mut dyn Write,
) -> Result<Received, FetchError> {
    refusal(&response)?;
    let mut reader = response.body_mut().as_reader();
    let mut buffer = vec![0; BUFFER];
    let mut bytes = 0;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => &buffer[..read],
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                let text = "the reply was cut off";
                return Err(FetchError::new(ErrorKind::BeforeTheEnd, text));
            }
            Err(error) => return Err(reason(error.into())),
        };
        bytes += read.len() as u64;
        if bytes > largest {
            return Err(reason(Error::BodyExceedsLimit(largest)));
        }
        let saved = into.write_all(read);
        saved.map_err(|error| FetchError::new(ErrorKind::NotSaved, error.to_string()))?;
    }
    Ok(Received {
        bytes,
        leads_to: None,
    })
}

fn location(response: &Response<Body>) -> Option<&str> {
    let location = response.headers().get(LOCATION);
    let location = location.filter(|_| response.status().is_redirection())?;
    str::from_utf8(location.as_bytes()).ok()
}

/// Anything but a success is one.
fn refusal(response: &Response<Body>) -> Result<(), FetchError> {
    if response.status().is_success() {
        return Ok(());
    }
    let status = response.status().as_u16();
    let pause = response.headers().get(RETRY_AFTER);
    // It can also be a date, which none of our hosts sends.
    let pause = pause.and_then(|pause| pause.to_str().ok()?.parse().ok());
    Err(FetchError {
        retry_after: pause.map(Duration::from_secs),
        ..FetchError::new(ErrorKind::Status(status), format!("status {status}"))
    })
}

fn content(mut response: Response<Body>, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
    refusal(&response)?;
    let body = response.body_mut();
    if !body
        .mime_type()
        .is_none_or(|kind| fits(request.format, kind))
    {
        let text = "a reply of another type than expected";
        return Err(FetchError::new(ErrorKind::OtherType, text));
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
    use io::ErrorKind::{HostUnreachable, NetworkDown, NetworkUnreachable};
    let mut kind = ErrorKind::NoAnswer;
    let is_unreachable = match &error {
        Error::HostNotFound | Error::Timeout(Timeout::Resolve) => true,
        Error::Io(error) => matches!(
            error.kind(),
            HostUnreachable | NetworkDown | NetworkUnreachable
        ),
        _ => false,
    };
    let text = match error {
        Error::Timeout(_) => "took too long".to_owned(),
        Error::HostNotFound => "not found".to_owned(),
        Error::BodyExceedsLimit(limit) => {
            kind = ErrorKind::TooLarge;
            format!("the reply is larger than {limit} bytes")
        }
        Error::Io(error) => error.to_string(),
        Error::Rustls(error) => error.to_string(),
        Error::Other(error) => error.to_string(), // from `Guard`
        // Some of these quote the address.
        _ => "not a proper reply".to_owned(),
    };
    FetchError {
        is_unreachable,
        ..FetchError::new(kind, text)
    }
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

/// A key as it is, and as scripts and services write it: in an address, in a form, in JSON, and as
/// Python shows a text.
pub(crate) fn spellings(key: &str) -> Vec<String> {
    let keeping = |others: &[u8]| {
        escape(key, |byte| {
            byte.is_ascii_alphanumeric() || others.contains(&byte)
        })
    };
    let json = serde_json::Value::from(key).to_string();
    let json = &json[1..json.len() - 1];
    let ascii = |text: &str, write: fn(char) -> String| -> String {
        let write = |c: char| if c.is_ascii() { c.into() } else { write(c) };
        text.chars().map(write).collect()
    };
    let has_both = key.contains('\'') && key.contains('"');
    let shown = key.replace('\\', r"\\");
    let shown = if has_both {
        shown.replace('\'', r"\'")
    } else {
        shown
    };
    let bytes = |c: char| {
        let bytes = c.to_string().into_bytes().into_iter();
        bytes.map(|byte| format!(r"\x{byte:02x}")).collect()
    };
    let units = |c: char| {
        let units = c.encode_utf16(&mut [0; 2]).to_vec().into_iter();
        units.map(|unit| format!(r"\u{unit:04x}")).collect()
    };
    vec![
        key.to_owned(),
        escape_all(key),
        escape_all(key).replace("%20", "+"),
        keeping(b"-._*").replace("%20", "+"), // `URLSearchParams`
        keeping(b"-._~!'()*"),                // `encodeURIComponent`
        keeping(b"-._~!'()*;/?:@&=+$,#"),     // `encodeURI`
        escape(key, |byte| {
            byte.is_ascii_graphic() && !b"\"<>#".contains(&byte)
        }),
        keeping(b"-._~/"),                  // `quote`
        keeping(b"-._~%/:?[]@!$&'()*+,;="), // our `fetch` in Python
        json.to_owned(),
        ascii(json, units),
        ascii(&shown, bytes),
        shown,
    ]
}

/// The request for the plugin's source `name`, with the settings and secrets of its screen and those of
/// the panel in its address. All addresses of the plugin are allowed sites.
pub fn for_source(
    manifest: &Manifest,
    name: &str,
    screen: &Screen,
    locale: &Locale,
) -> Result<FetchRequest, Cause> {
    let values = Values::of(manifest, screen, locale);
    let unknown = || Cause::new(Kind::Mistake, format!("no address is called `{name}`"));
    let source = find(manifest, name).and_then(Source::address);
    let source = source.ok_or_else(unknown)?;
    let url = values.fill(source).map_err(|key| {
        let text = format!("setting `{key}` is empty or not the name of a host");
        Cause::new(Kind::Setting, text)
    })?;
    let addresses = || manifest.sources.iter().filter_map(Source::address);
    // Another source may have no address yet, because its setting is empty.
    let site = |other| Site::of(&values.fill(other).ok()?).ok();
    let at_home = addresses().filter(|other| other.is_at_home());
    Ok(FetchRequest {
        url,
        sites: addresses().filter_map(site).collect(),
        at_home: at_home.filter_map(site).collect(),
        format: source.format,
        largest: LARGEST,
    })
}

/// Whom the scripts of the plugin may ask with the settings of this screen.
pub fn for_script(manifest: &Manifest, screen: &Screen) -> Whom {
    let settings = manifest.settings_with(&screen.settings);
    let addresses = manifest.settings.iter();
    let addresses = addresses.filter(|its| its.kind == SettingKind::Address);
    let typed = addresses.filter_map(|its| Site::of(settings[&its.key].as_str()?).ok());
    Whom {
        named: manifest.sites.clone(),
        typed: typed.collect(),
        trusted: screen.trusted.clone(),
    }
}

/// The setting without which the plugin's source `name` has no address, or its script cannot ask.
pub(crate) fn unfilled(
    manifest: &Manifest,
    name: &str,
    screen: &Screen,
    locale: &Locale,
) -> Option<String> {
    let source = find(manifest, name)?;
    let values = Values::of(manifest, screen, locale);
    if let Some(address) = source.address() {
        return values.fill(address).err();
    }
    let is_empty = |key: &String| {
        let value = values.settings[key].as_str();
        value.is_none_or(|value| value.trim().is_empty())
    };
    let settings = manifest.settings.iter().filter(|its| !its.optional);
    let mut settings = settings.filter(|its| its.applies(&values.settings));
    let empty = settings.find(|its| match its.kind {
        SettingKind::Secret => !screen.secrets.contains_key(&its.key),
        SettingKind::Address => is_empty(&its.key),
        SettingKind::Text => its.prefill.is_some() && is_empty(&its.key),
        _ => false,
    });
    empty.map(|setting| setting.key.clone())
}

fn find<'a>(manifest: &'a Manifest, name: &str) -> Option<&'a Source> {
    manifest.sources.iter().find(|source| source.name == name)
}

/// What stands in the addresses of a plugin.
struct Values<'a> {
    manifest: &'a Manifest,
    screen: &'a Screen,
    settings: Map,
    locale: &'a Locale,
}

impl<'a> Values<'a> {
    fn of(manifest: &'a Manifest, screen: &'a Screen, locale: &'a Locale) -> Values<'a> {
        Values {
            manifest,
            screen,
            settings: manifest.settings_with(&screen.settings),
            locale,
        }
    }

    /// Or the key of the setting that is empty or does not fit.
    fn fill(&self, address: &Address) -> Result<String, String> {
        address.fill_url(|before, key| {
            match key {
                "panel.language" => return Ok(escape_all(&self.locale.lang)),
                "panel.units" => return Ok(units(self.locale).to_owned()),
                _ => {}
            }
            if self
                .manifest
                .secrets()
                .any(|its| its.key == key && (its.optional || !its.applies(&self.settings)))
            {
                let secret = self.screen.secrets.get(key);
                return Ok(secret.map_or_else(String::new, |its| escape_all(its.reveal())));
            }
            let value = match self.screen.secrets.get(key) {
                Some(secret) => secret.reveal().to_owned(),
                None => match self.settings.get(key) {
                    Some(Value::String(value)) => value.clone(),
                    Some(value) => value.to_string(),
                    None => String::new(), // a secret that nobody has typed
                },
            };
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
}

/// Also a part of a host, or a host with its port.
fn is_host(value: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b".-:".contains(&byte);
    !value.is_empty() && value.bytes().all(allowed)
}
