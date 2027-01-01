//! A request of a script: any method, headers and body, but only to those that the plugin may ask.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::time::Instant;

use inkberry_core::home::is_home;
use inkberry_core::load::Asked;
use inkberry_core::settings::Fingerprint;
use inkberry_core::sites::SiteName;
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response};
use ureq::{Body, RequestExt};

use super::device::{Stranger, unknown};
use super::{
    BUFFER, ErrorKind, FetchError, Live, NOT_PUBLIC, REDIRECTS, Site, at, join, location, reason,
};
use crate::photos::intake::is_picture;

/// For scripts, see `Exchange::largest`.
pub const LARGEST_ANSWER: usize = 1 << 20;
/// Of a JPEG or PNG.
pub const LARGEST_PICTURE: u64 = 10 << 20;
/// Of all headers of an answer together.
const LARGEST_HEADERS: usize = 32 << 10;

/// Whom a script may ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whom {
    /// `sites` of its manifest. None of them can be at home.
    pub named: Vec<SiteName>,
    /// The sites of the addresses that a person has typed. They may be at home.
    pub typed: Vec<Site>,
    /// `Screen::trusted`.
    pub trusted: BTreeMap<String, Fingerprint>,
}

pub struct Exchange<'a> {
    pub asked: &'a Asked,
    pub whom: &'a Whom,
    pub end: Instant,
    /// Of an answer that is not a picture, in bytes.
    pub largest: usize,
}

/// An answer, whatever its status is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    pub status: u16,
    /// After all redirects.
    pub url: String,
    /// Their names in lower case, each once.
    pub headers: Vec<(String, String)>,
    /// None: it is a picture and went into the file.
    pub body: Option<Vec<u8>>,
}

/// Who may set it is not the script: they would change where the request ends or whom it asks.
fn is_ours(name: &HeaderName) -> bool {
    const OURS: [&str; 11] = [
        "host",
        "content-length",
        "connection",
        "keep-alive",
        "transfer-encoding",
        "te",
        "trailer",
        "upgrade",
        "expect",
        "accept-encoding",
        "via",
    ];
    OURS.contains(&name.as_str()) || name.as_str().starts_with("proxy-")
}

/// What another site gets too after a redirect. All others can be a key.
fn is_harmless(name: &HeaderName) -> bool {
    let name = name.as_str();
    ["accept", "accept-language", "content-type", "user-agent"].contains(&name)
}

impl Whom {
    /// Whether a person has typed this site, or an address that may lead to it.
    pub fn has_typed(&self, site: &Site) -> bool {
        self.typed.iter().any(|its| leads_on(its, site))
    }

    /// The site of `url`, if it may be asked. `from` is where a redirect comes from.
    fn allows(&self, url: &str, from: Option<&Site>) -> Result<Site, FetchError> {
        let site = Site::of(url)?;
        let is_named = site.https
            && !is_home(&site.host)
            && self
                .named
                .iter()
                .any(|name| name.covers(&site.host, site.port));
        let is_typed = match from {
            None => self.typed.contains(&site),
            // Some devices do something as soon as they are asked, so no other site leads there.
            Some(from) => {
                let mut typed = self.typed.iter();
                let is_same = typed.any(|its| leads_on(its, from) && leads_on(its, &site));
                is_same && (site.https || !from.https)
            }
        };
        if is_named || is_typed {
            return Ok(site);
        }
        let text = match (site.https, is_home(&site.host)) {
            (_, true) => "a device at home, whose address nobody has typed",
            (false, _) => "only https is possible",
            _ => "not one of the plugin's `sites`",
        };
        // Without a redirect it is the script that is wrong, not the site.
        let kind = match from {
            None => ErrorKind::Refused,
            Some(_) => ErrorKind::OtherSite,
        };
        Err(FetchError::new(kind, format!("{}: {text}", site.host)))
    }
}

/// Whether a typed address may lead there: the same host, also with or without `www.`, and from http to
/// https.
fn leads_on(from: &Site, to: &Site) -> bool {
    let plain = |host: &str| host.strip_prefix("www.").unwrap_or(host).to_owned();
    let is_same_port = from.port == to.port || (from.port, to.port) == (80, 443);
    plain(&from.host) == plain(&to.host) && is_same_port && (to.https || !from.https)
}

impl Live {
    pub(super) fn answer(
        &self,
        exchange: &Exchange,
        picture: &mut dyn Write,
    ) -> Result<Answered, FetchError> {
        let Exchange {
            asked,
            whom,
            end,
            largest,
        } = *exchange;
        let mistake = |text: String| FetchError::new(ErrorKind::Refused, text);
        let method = Method::from_bytes(asked.method.as_bytes());
        let mut method = method.map_err(|_| mistake(format!("no method: {}", asked.method)))?;
        if [Method::CONNECT, Method::TRACE].contains(&method) {
            return Err(mistake(format!("{method} is not possible")));
        }
        let mut headers = headers(&asked.headers).map_err(mistake)?;
        let mut body = asked.body.as_deref();
        let mut url = asked.url.clone();
        let mut site = whom.allows(&url, None)?;
        for _ in 0..=REDIRECTS {
            let sent = self.send(&url, &site, whom, (&method, &headers, body), end);
            let response = match sent {
                // Many still give out addresses with http.
                Err(error) if error.text == NOT_PUBLIC && !site.https && site.port == 80 => {
                    url = url.replacen("http://", "https://", 1);
                    site = whom.allows(&url, Some(&site))?;
                    continue;
                }
                sent => sent.map_err(|error| at(&site.host, error))?,
            };
            let Some(location) = location(&response) else {
                let answered = read(response, url, largest, picture);
                return answered.map_err(|error| at(&site.host, error));
            };
            let next = join(&url, location).map_err(|error| at(&site.host, error.into()))?;
            let to = whom.allows(&next, Some(&site)).map_err(|error| {
                at(
                    &site.host,
                    FetchError {
                        text: format!("a redirect to {}", error.text),
                        ..error
                    },
                )
            })?;
            let status = response.status().as_u16();
            let is_get = [Method::GET, Method::HEAD].contains(&method);
            if status == 303 && !is_get || [301, 302].contains(&status) && method == Method::POST {
                (method, body) = (Method::GET, None);
                headers.remove("content-type");
            }
            if to.host != site.host || to.port != site.port && !(to.https && !site.https) {
                if body.is_some() {
                    let text = format!("a redirect to {}, which must not get the body", to.host);
                    let error = FetchError::new(ErrorKind::OtherSite, text);
                    return Err(at(&site.host, error));
                }
                let names: Vec<_> = headers.keys().cloned().collect();
                for name in names.iter().filter(|name| !is_harmless(name)) {
                    headers.remove(name);
                }
            }
            (url, site) = (next, to);
        }
        Err(at(&site.host, "too many redirects".to_owned().into()))
    }

    fn send(
        &self,
        url: &str,
        site: &Site,
        whom: &Whom,
        (method, headers, body): (&Method, &HeaderMap, Option<&[u8]>),
        end: Instant,
    ) -> Result<Response<Body>, FetchError> {
        let agent = &match whom.has_typed(site) {
            true => self.device(whom.trusted.get(&site.name()).copied()),
            false => self.internet.clone(),
        };
        let mut request = Request::builder().method(method).uri(url);
        *request.headers_mut().expect("the address was read above") = headers.clone();
        let failed = |_| FetchError::from("not a valid address".to_owned());
        let left = end.saturating_duration_since(Instant::now());
        let limit = left.min(self.limit);
        // Without a length some sites refuse them.
        let has_body = [Method::POST, Method::PUT, Method::PATCH].contains(method);
        let sent = match body.or(has_body.then_some(&[])) {
            Some(body) => {
                let request = request.body(body).map_err(failed)?;
                let request = request.with_agent(agent).configure();
                request
                    .timeout_global(Some(limit))
                    .allow_non_standard_methods(true)
                    .run()
            }
            None => {
                let request = request.body(()).map_err(failed)?;
                let request = request.with_agent(agent).configure();
                request
                    .timeout_global(Some(limit))
                    .allow_non_standard_methods(true)
                    .run()
            }
        };
        sent.map_err(|error| match unknown(&error) {
            Some(its) => FetchError {
                stranger: Some(Stranger {
                    site: site.clone(),
                    fingerprint: its.0,
                }),
                ..FetchError::new(ErrorKind::NoAnswer, its.to_string())
            },
            None => reason(error),
        })
    }
}

fn headers(asked: &[(String, String)]) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    for (name, value) in asked {
        let quoted = name.escape_debug();
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| format!("`{quoted}` is no name of a header"))?;
        if is_ours(&name) {
            return Err(format!("the program itself sets the header `{name}`"));
        }
        // Without the value, which can be a key.
        let mut value = HeaderValue::from_str(value)
            .map_err(|_| format!("the header `{name}` has letters that cannot be sent"))?;
        value.set_sensitive(true);
        headers.insert(name, value);
    }
    Ok(headers)
}

/// The first bytes say whether it is a picture, because many sites name a wrong type.
fn read(
    mut response: Response<Body>,
    url: String,
    largest: usize,
    picture: &mut dyn Write,
) -> Result<Answered, FetchError> {
    let mut headers: Vec<(String, String)> = Vec::new();
    for (name, value) in response.headers() {
        let value = String::from_utf8_lossy(value.as_bytes());
        match headers.iter_mut().find(|(its, _)| its == name.as_str()) {
            Some((_, all)) => *all = format!("{all}, {value}"),
            None => headers.push((name.as_str().to_owned(), value.into_owned())),
        }
    }
    if headers
        .iter()
        .map(|(name, value)| name.len() + value.len())
        .sum::<usize>()
        > LARGEST_HEADERS
    {
        return Err(FetchError::new(ErrorKind::TooLarge, "too many headers"));
    }
    let status = response.status().as_u16();
    let mut reader = response.body_mut().as_reader();
    let broken = |error: io::Error| match error.kind() {
        io::ErrorKind::UnexpectedEof => {
            FetchError::new(ErrorKind::BeforeTheEnd, "the reply was cut off")
        }
        _ => reason(error.into()),
    };
    let mut body = Vec::new();
    let first = BUFFER as u64;
    (&mut reader)
        .take(first)
        .read_to_end(&mut body)
        .map_err(broken)?;
    let is_picture = is_picture(&body);
    let largest = match is_picture {
        true => LARGEST_PICTURE,
        false => largest as u64,
    };
    let mut rest = reader.take(largest + 1 - body.len() as u64);
    let length = if is_picture {
        let not_saved = |error: io::Error| FetchError::new(ErrorKind::NotSaved, error.to_string());
        picture.write_all(&body).map_err(not_saved)?;
        let mut length = body.len() as u64;
        let mut buffer = vec![0; BUFFER];
        loop {
            let read = rest.read(&mut buffer).map_err(broken)?;
            if read == 0 {
                break length;
            }
            picture.write_all(&buffer[..read]).map_err(not_saved)?;
            length += read as u64;
        }
    } else {
        rest.read_to_end(&mut body).map_err(broken)?;
        body.len() as u64
    };
    if length > largest {
        return Err(reason(ureq::Error::BodyExceedsLimit(largest)));
    }
    Ok(Answered {
        status,
        url,
        headers,
        body: (!is_picture).then_some(body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// People type an address without `www.` or with http, and the site leads them on, perhaps twice.
    #[test]
    fn a_typed_address_leads_on_to_itself_alone() {
        let leads = |typed: &str, from: &str, to: &str| {
            let whom = Whom {
                named: Vec::new(),
                typed: vec![Site::of(typed).unwrap()],
                trusted: BTreeMap::new(),
            };
            let from = Site::of(from).unwrap();
            whom.allows(to, Some(&from)).is_ok()
        };
        let (typed, www) = ("http://example.com/feed", "https://www.example.com/feed");
        for (from, to) in [
            (typed, "https://example.com/feed"),
            (typed, www),
            ("https://example.com/feed", www),
            (www, "https://www.example.com/feed/"),
            (www, "https://example.com/feed/"),
        ] {
            assert!(leads(typed, from, to), "{from} to {to}");
        }
        for (from, to) in [
            (www, typed), // back to where others can listen
            (typed, "https://example.org/"),
            (typed, "https://a.example.com/"),
            (typed, "https://example.com:8443/"),
            (typed, "http://192.168.1.1/"),
            ("https://example.org/", "https://example.com/"),
        ] {
            assert!(!leads(typed, from, to), "{from} to {to}");
        }
        assert!(leads("http://nas/", "https://nas/", "https://nas/login"));
        assert!(!leads(
            "http://nas:5000/",
            "http://nas:5000/",
            "http://nas/"
        ));
    }
}
