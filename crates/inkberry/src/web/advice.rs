//! What a link of a calendar says about itself. Nothing here asks the network.

use inkberry_core::settings::Link;

use crate::fetch::ical::Fault;

/// What people copy with an address.
const BEFORE: &[char] = &['<', '«', '“', '„', '"', '\'', '(', '['];
const BEHIND: &[char] = &['>', '»', '”', '“', '"', '\'', ')', ']', ',', ';', '.'];

/// The address in what was pasted, with `https` or `http`. None: there is none. `js/link.js` finds
/// the same.
pub fn address(text: &str) -> Option<String> {
    let mut ends = text.match_indices("://");
    let whole = ends.find_map(|(end, _)| {
        let before = text[..end].to_ascii_lowercase();
        let mut known = ["https", "http", "webcals", "webcal"].into_iter();
        let scheme = known.find(|scheme| before.ends_with(scheme))?;
        let rest = text[end + 3..].split(char::is_whitespace).next()?;
        (!rest.is_empty()).then_some((scheme, rest))
    });
    let (scheme, rest) = whole.unwrap_or(("https", text.trim().trim_start_matches(BEFORE)));
    let rest = rest.trim_end_matches(BEHIND);
    let site = rest.split(['/', '?', '#']).next()?;
    let is_right = match whole {
        Some(_) => !host_of(site).is_empty(),
        None => is_site(site) && !rest.contains(char::is_whitespace),
    };
    let scheme = if scheme == "http" { "http" } else { "https" };
    is_right.then(|| format!("{scheme}://{rest}"))
}

/// Whether a text is an address although it does not say so. Mail and a few words are none.
fn is_site(text: &str) -> bool {
    let (host, port) = text.split_once(':').unwrap_or((text, "0"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|its| its.is_ascii_digit());
    let end = host
        .rsplit_once('.')
        .and_then(|(_, end)| end.chars().next());
    end.is_some_and(|first| !first.is_ascii_digit()) && is_number(port) && !host.contains('@')
}

/// Without the name before it and the port behind it.
fn host_of(site: &str) -> &str {
    let host = site.rsplit('@').next().unwrap_or_default();
    host.split(':').next().unwrap_or_default()
}

/// The site and what follows it.
fn parts(link: &Link) -> (&str, &str) {
    let (_, rest) = link.url().split_once("://").unwrap_or_default();
    rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()))
}

/// Whether it is one of these sites, or one below them like "calendar.google.com".
fn is_of(host: &str, sites: &[&str]) -> bool {
    let host = host.to_ascii_lowercase();
    let mut before = sites.iter().filter_map(|site| host.strip_suffix(site));
    before.any(|before| before.is_empty() || before.ends_with('.'))
}

/// All that a page may show of a link.
pub fn host(link: &Link) -> &str {
    host_of(parts(link).0)
}

/// "Google", "Outlook", "iCloud", otherwise the host.
pub fn source(link: &Link) -> &str {
    let host = host(link);
    let known = [
        ("Google", &["google.com", "app.google"][..]),
        (
            "Outlook",
            &["live.com", "outlook.com", "office.com", "office365.com"],
        ),
        ("iCloud", &["icloud.com"]),
    ];
    let known = known.into_iter().find(|(_, sites)| is_of(host, sites));
    known.map_or(host, |(name, _)| name)
}

/// The key of the sentence that helps with this address, before it is tried or after it failed.
pub fn advice(link: &Link, fault: Option<&Fault>) -> Option<&'static str> {
    let (site, path) = parts(link);
    if site.contains('@') {
        return Some("forbidden"); // a link is no place for a name and a password
    }
    let its_own = match (source(link), fault) {
        ("Google", None) if !path.contains("/ical/") => Some("google"),
        ("Google", Some(Fault::NotFound)) if path.contains("/public/") => Some("google_public"),
        ("Outlook", None) if path.ends_with(".html") => Some("outlook"),
        ("Outlook", Some(Fault::WebPage)) => Some("outlook"),
        // The calendars themselves have sites like p01-caldav.icloud.com.
        ("iCloud", None) if ["icloud.com", "www.icloud.com"].contains(&host_of(site)) => {
            Some("icloud")
        }
        _ => None,
    };
    if its_own.is_some() {
        return its_own;
    }
    Some(match fault? {
        Fault::NoAnswer if link.url().starts_with("http://") => "http",
        Fault::NoAnswer | Fault::Stranger => "no_answer",
        Fault::Status(_) => "status",
        Fault::WebPage => "page",
        Fault::NotACalendar => "other",
        Fault::NotFound => "not_found",
        Fault::Forbidden | Fault::Digest => "forbidden",
        Fault::TooLarge => "too_large",
    })
}
