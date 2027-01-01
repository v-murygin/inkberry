//! Asks a server for the calendars of an account (CalDAV, RFC 4791). It only reads.
//!
//! The password goes to the site that a person has typed, and to nobody else. Only iCloud leads to
//! other hosts: below `icloud.com`, if the account is one of iCloud.

use std::io;
use std::ops::Range;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use inkberry_core::load::Asked;
use inkberry_core::settings::{Account, Link};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use percent_encoding::percent_decode_str;

use super::device::Stranger;
use super::exchange::{Answered, Exchange, Whom};
use super::ical::{Broken, DAYS, Fault, LARGEST, unanswered};
use super::{ErrorKind, Fetch, FetchError, Site, join};

/// Where iCloud has all calendars.
pub const ICLOUD: &str = "https://caldav.icloud.com";
/// For everything that is asked until the calendars of an account are known. A page waits for it.
const PATIENCE: Duration = Duration::from_secs(45);
/// More calendars than this nobody can choose from.
const MOST: usize = 100;
/// Of an answer that is no calendar, in bytes.
const LARGEST_LIST: usize = 1 << 20;

const PROPERTIES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:resourcetype/><d:displayname/><d:current-user-principal/><c:calendar-home-set/><c:supported-calendar-component-set/></d:prop></d:propfind>"#;

/// One of the calendars of an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What the server calls it.
    pub name: String,
    pub address: Link,
}

#[derive(Clone, Debug)]
pub struct Listed {
    pub calendars: Vec<Found>,
    /// No: the address is that of one calendar, and the account may have others.
    pub is_all: bool,
}

/// Why there are no calendars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfound {
    pub fault: Fault,
    /// With `Fault::Stranger`.
    pub stranger: Option<Stranger>,
}

impl From<FetchError> for Unfound {
    fn from(error: FetchError) -> Unfound {
        Unfound {
            stranger: error.stranger.clone(),
            fault: unanswered(error).0,
        }
    }
}

impl From<Fault> for Unfound {
    fn from(fault: Fault) -> Unfound {
        let stranger = None;
        Unfound { fault, stranger }
    }
}

/// What a server says about one address.
#[derive(Default)]
struct Properties {
    address: String,
    name: String,
    is_calendar: bool,
    principal: Option<String>,
    home: Option<String>,
}

struct Server<'a> {
    fetch: &'a dyn Fetch,
    account: &'a Account,
    whom: Whom,
    end: Instant,
}

/// The calendars of an account. Its address can be that of the server, of a person or of one calendar.
pub fn find(fetch: &dyn Fetch, account: &Account) -> Result<Listed, Unfound> {
    let server = Server::new(fetch, account);
    let typed = account.address.url().to_owned();
    let known = join(&typed, "/.well-known/caldav").map_err(|_| Fault::NoAnswer)?;
    for address in [typed, known] {
        let its = server.properties(&address, "0")?.into_iter().next();
        let its = its.unwrap_or_default();
        if its.is_calendar {
            return Ok(Listed {
                calendars: found(vec![its]),
                is_all: false,
            });
        }
        let home = match (its.home, its.principal) {
            (None, Some(person)) => {
                let person = server.properties(&person, "0")?.into_iter().next();
                person.and_then(|its| its.home)
            }
            (home, _) => home,
        };
        if let Some(home) = home {
            let mut all = server.properties(&home, "1")?;
            all.retain(|its| its.is_calendar);
            if !all.is_empty() {
                return Ok(Listed {
                    calendars: found(all),
                    is_all: true,
                });
            }
        }
    }
    Err(Fault::NotFound.into())
}

fn found(all: Vec<Properties>) -> Vec<Found> {
    let found = all.into_iter().filter_map(|its| {
        let last = its.address.trim_end_matches('/').rsplit('/').next();
        let last = percent_decode_str(last.unwrap_or_default()).decode_utf8_lossy();
        let name = if its.name.is_empty() {
            &*last
        } else {
            &its.name
        };
        Some(Found {
            name: name.to_owned(),
            address: Link::new(&its.address).ok()?,
        })
    });
    found.take(MOST).collect()
}

/// The events of one calendar around the days that are shown, as one feed. Empty: there are none.
pub fn feed(
    fetch: &dyn Fetch,
    account: &Account,
    calendar: &Link,
    place: &TimeZone,
    now: Timestamp,
) -> Result<Vec<u8>, Broken> {
    // A day more on both sides: the server may count them in another time zone.
    let today = place.to_datetime(now).date();
    let stamp = |days: i64| {
        let day = today.saturating_add(days.days());
        day.strftime("%Y%m%dT000000Z").to_string()
    };
    let (from, to) = (stamp(-1), stamp(DAYS + 1));
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{from}" end="{to}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#
    );
    let server = Server::new(fetch, account);
    let host = Site::of(calendar.url()).map_or(String::new(), |site| site.host);
    let answered = server.ask(calendar.url(), "REPORT", "1", &body, LARGEST);
    let answered = answered.map_err(unanswered)?;
    match (refusal(&answered), answered.status, answered.body) {
        (Some(fault), ..) => Err((fault, format!("{host}: the sign-in is refused"))),
        (None, 207, Some(mut body)) => {
            join_files(&mut body);
            Ok(body)
        }
        (None, status, _) => {
            let status = FetchError::new(ErrorKind::Status(status), format!("status {status}"));
            let (fault, text) = unanswered(status);
            Err((fault, format!("{host}: {text}")))
        }
    }
}

/// Why the name or the password does not count. Some servers want a way to sign in that hides the
/// password and that nobody else uses any more.
fn refusal(answered: &Answered) -> Option<Fault> {
    if answered.status != 401 {
        return None;
    }
    let mut headers = answered.headers.iter();
    let ways = headers.find(|(name, _)| name == "www-authenticate");
    let ways = ways.map_or(String::new(), |(_, ways)| ways.to_ascii_lowercase());
    let is_digest = ways.contains("digest") && !ways.contains("basic");
    Some(if is_digest {
        Fault::Digest
    } else {
        Fault::Forbidden
    })
}

impl Server<'_> {
    fn new<'a>(fetch: &'a dyn Fetch, account: &'a Account) -> Server<'a> {
        let typed = Site::of(account.address.url()).ok();
        let is_icloud = typed
            .as_ref()
            .is_some_and(|site| site.https && site.host.ends_with(".icloud.com"));
        let named = is_icloud.then(|| "*.icloud.com".parse().expect("this is the name of a site"));
        Server {
            fetch,
            account,
            whom: Whom {
                named: named.into_iter().collect(),
                typed: typed.into_iter().collect(),
                trusted: account.trusted.clone(),
            },
            end: Instant::now() + PATIENCE,
        }
    }

    fn ask(
        &self,
        url: &str,
        method: &str,
        depth: &str,
        body: &str,
        largest: usize,
    ) -> Result<Answered, FetchError> {
        let Account { user, password, .. } = self.account;
        let sign_in = STANDARD.encode(format!("{user}:{}", password.reveal()));
        let headers = [
            ("authorization", format!("Basic {sign_in}")),
            ("depth", depth.to_owned()),
            ("content-type", "application/xml; charset=utf-8".to_owned()),
        ];
        let asked = Asked {
            url: url.to_owned(),
            method: method.to_owned(),
            headers: headers
                .map(|(name, value)| (name.to_owned(), value))
                .to_vec(),
            body: Some(body.as_bytes().to_vec()),
        };
        let exchange = Exchange {
            asked: &asked,
            whom: &self.whom,
            end: self.end,
            largest,
        };
        self.fetch.exchange(&exchange, &mut io::sink())
    }

    /// Of an address, and with the depth 1 also of all in it. Nothing: there are no calendars.
    fn properties(&self, url: &str, depth: &str) -> Result<Vec<Properties>, Unfound> {
        let answered = match self.ask(url, "PROPFIND", depth, PROPERTIES, LARGEST_LIST) {
            // It leads to a site that must not get the password. Another address may not.
            Err(error) if error.kind == ErrorKind::OtherSite => return Ok(Vec::new()),
            answered => answered?,
        };
        if let Some(fault) = refusal(&answered) {
            return Err(fault.into());
        }
        match (answered.status, answered.body) {
            (207, Some(xml)) => Ok(elements(&xml, "response")
                .into_iter()
                .filter_map(|response| self.read(&xml[response], &answered.url))
                .collect()),
            // 501 is a server that knows no calendars there.
            (status @ 500.., _) if status != 501 => Err(Fault::Status(status).into()),
            _ => Ok(Vec::new()),
        }
    }

    fn read(&self, response: &[u8], base: &str) -> Option<Properties> {
        let mut its = Properties {
            address: self.link(response, base)?,
            ..Properties::default()
        };
        for part in elements(response, "propstat") {
            let part = &response[part];
            if !first(part, "status").is_some_and(|status| text(status).contains(" 200")) {
                continue;
            }
            if let Some(name) = first(part, "displayname") {
                its.name = text(name);
            }
            if let Some(kind) = first(part, "resourcetype") {
                its.is_calendar = first(kind, "calendar").is_some();
            }
            let leads = |name| self.link(first(part, name)?, base);
            its.principal = leads("current-user-principal").or(its.principal);
            its.home = leads("calendar-home-set").or(its.home);
            // One for tasks alone has no events.
            if let Some(kinds) = first(part, "supported-calendar-component-set") {
                let kinds = String::from_utf8_lossy(kinds);
                its.is_calendar &= !kinds.contains("name=") || kinds.contains("VEVENT");
            }
        }
        Some(its)
    }

    /// The address in the first `href`. A server behind another one often does not know its own name,
    /// so only its path counts, except with iCloud.
    fn link(&self, xml: &[u8], base: &str) -> Option<String> {
        let whole = join(base, &text(first(xml, "href")?)).ok()?;
        let site = Site::of(&whole).ok()?;
        let mut named = self.whom.named.iter();
        if site.https && named.any(|name| name.covers(&site.host, site.port)) {
            return Some(whole);
        }
        let (_, rest) = whole.split_once("://")?;
        let typed = self.account.address.url();
        join(typed, rest.find('/').map_or("/", |path| &rest[path..])).ok()
    }
}

/// Puts the files of a report in the place of its XML, one after the other.
fn join_files(xml: &mut Vec<u8>) {
    let files = elements(xml, "calendar-data");
    let mut end = 0;
    for file in files {
        end = plain(xml, file, end);
        xml[end] = b'\n'; // the end of the element was at least here
        end += 1;
    }
    xml.truncate(end);
}

/// What stands between the tags of each element with this name, whatever its prefix is. Those within
/// another one of the name do not count.
fn elements(xml: &[u8], name: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let (mut at, mut depth, mut start) = (0, 0_usize, 0);
    while let Some(tag) = place_of(xml, at, b"<") {
        let rest = &xml[tag..];
        let end = match rest {
            [b'<', b'!', b'-', b'-', ..] => place_of(xml, tag, b"-->").map(|end| end + 3),
            [b'<', b'!', b'[', ..] => place_of(xml, tag, b"]]>").map(|end| end + 3),
            _ => end_of_tag(xml, tag),
        };
        let Some(end) = end else {
            break; // it was cut off
        };
        at = end;
        let inner = &xml[tag + 1..end - 1];
        let (closes, inner) = match inner.strip_prefix(b"/") {
            Some(inner) => (true, inner),
            None => (false, inner),
        };
        let is_end = |byte: &u8| byte.is_ascii_whitespace() || *byte == b'/';
        let its = &inner[..inner.iter().position(is_end).unwrap_or(inner.len())];
        let its = its.rsplit(|byte| *byte == b':').next().unwrap_or_default();
        if its != name.as_bytes() {
            continue;
        }
        match (closes, inner.ends_with(b"/")) {
            (false, true) if depth == 0 => found.push(end - 1..end - 1),
            (false, true) => {}
            (false, false) => {
                if depth == 0 {
                    start = end;
                }
                depth += 1;
            }
            (true, _) => {
                if depth == 1 {
                    found.push(start..tag);
                }
                depth = depth.saturating_sub(1);
            }
        }
    }
    found
}

fn first<'a>(xml: &'a [u8], name: &str) -> Option<&'a [u8]> {
    elements(xml, name).into_iter().next().map(|its| &xml[its])
}

fn place_of(text: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    let mut windows = text.get(from..)?.windows(what.len());
    windows.position(|its| its == what).map(|at| from + at)
}

/// Behind the `>` of a tag. One in quotes does not end it.
fn end_of_tag(xml: &[u8], tag: usize) -> Option<usize> {
    let mut quote = None;
    for (at, byte) in xml.iter().enumerate().skip(tag) {
        match (quote, byte) {
            (None, b'>') => return Some(at + 1),
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(open), byte) if open == byte => quote = None,
            _ => {}
        }
    }
    None
}

fn text(xml: &[u8]) -> String {
    let mut text = xml.to_vec();
    let end = plain(&mut text, 0..xml.len(), 0);
    String::from_utf8_lossy(&text[..end]).trim().to_owned()
}

/// Writes the text of this piece of XML to `to`, which is not behind it, and gives its end. A text is
/// never longer than its XML.
fn plain(xml: &mut [u8], piece: Range<usize>, mut to: usize) -> usize {
    const OPEN: &[u8] = b"<![CDATA[";
    let (mut at, end) = (piece.start, piece.end);
    while at < end {
        let rest = &xml[at..end];
        let (length, skipped) = if rest.starts_with(OPEN) {
            let inner = at + OPEN.len();
            let close = place_of(&xml[..end], inner, b"]]>").unwrap_or(end);
            xml.copy_within(inner..close, to);
            (close - inner, (close + 3).min(end) - at)
        } else if let Some((letter, skipped)) = entity(rest) {
            (letter.encode_utf8(&mut xml[to..]).len(), skipped)
        } else {
            xml[to] = rest[0];
            (1, 1)
        };
        to += length;
        at += skipped;
    }
    to
}

/// The letter that `&amp;` or `&#228;` means, and the length of that.
fn entity(text: &[u8]) -> Option<(char, usize)> {
    let name = text.strip_prefix(b"&")?;
    let end = name.iter().take(10).position(|byte| *byte == b';')?;
    let letter = match str::from_utf8(&name[..end]).ok()? {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        number => {
            let number = number.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(number) => u32::from_str_radix(number, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?)?
        }
    };
    Some((letter, end + 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_taken_out_of_their_xml() {
        let xml = "<?xml version=\"1.0\"?><!-- <calendar-data>no</calendar-data> -->\
            <D:multistatus xmlns:D=\"DAV:\" a='>'><D:response><D:href>/a</D:href>\
            <C:calendar-data content-type=\"text/calendar\">A&#13;\nB &amp;amp; &#xE4;&#x1F600; &nix; ä</C:calendar-data>\
            </D:response><x:calendar-data><![CDATA[C <b> ]] &amp;]]>!</x:calendar-data>\
            <calendar-data/><calendar-data>cut of";
        let mut files = xml.as_bytes().to_vec();
        join_files(&mut files);
        let files = String::from_utf8(files).unwrap();
        assert_eq!(files, "A\r\nB &amp; ä😀 &nix; ä\nC <b> ]] &amp;!\n\n");
    }
}
