//! Lines such as `DTSTART;TZID=Europe/Berlin:20261229T090000`.

use std::borrow::Cow;
use std::iter;

/// One line as it stands in the feed, where a long one is folded: it goes on after a line break
/// and a space or tab.
#[derive(Clone, Copy)]
pub struct Line<'a>(&'a [u8]);

pub fn lines(feed: &[u8]) -> impl Iterator<Item = Line<'_>> {
    let mut rest = feed;
    iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = 0;
        loop {
            let after = rest[end..].iter().position(|&byte| byte == b'\n');
            end = after.map_or(rest.len(), |after| end + after + 1);
            if !matches!(rest.get(end), Some(b' ' | b'\t')) {
                break;
            }
        }
        let (line, next) = rest.split_at(end);
        rest = next;
        Some(Line(line.trim_ascii_end()))
    })
}

impl<'a> Line<'a> {
    pub fn is(self, name: &str) -> bool {
        self.0
            .split_at_checked(name.len())
            .is_some_and(|(start, rest)| {
                start.eq_ignore_ascii_case(name.as_bytes())
                    && matches!(rest.first(), Some(b':' | b';'))
            })
    }

    /// What stands after the first colon outside quotes.
    pub fn value(self) -> Cow<'a, str> {
        let colon = outside_quotes(self.0, b':');
        unfolded(colon.map_or(b"", |colon| &self.0[colon + 1..]))
    }

    pub fn parameter(self, name: &str) -> Option<String> {
        let mut rest = &self.0[..outside_quotes(self.0, b':')?];
        while let Some(at) = outside_quotes(rest, b';') {
            rest = &rest[at + 1..];
            let end = outside_quotes(rest, b';').unwrap_or(rest.len());
            let part = unfolded(&rest[..end]);
            if let Some((key, value)) = part.split_once('=')
                && key.eq_ignore_ascii_case(name)
            {
                return Some(value.trim_matches('"').to_owned());
            }
        }
        None
    }
}

fn outside_quotes(text: &[u8], sign: u8) -> Option<usize> {
    let mut quoted = false;
    text.iter().position(|&byte| {
        quoted ^= byte == b'"';
        !quoted && byte == sign
    })
}

/// A fold may stand in the middle of a letter, so it is taken out before the bytes become text.
fn unfolded(text: &[u8]) -> Cow<'_, str> {
    if !text.contains(&b'\n') {
        return String::from_utf8_lossy(text);
    }
    let whole: Vec<u8> = text
        .split_inclusive(|&byte| byte == b'\n')
        .enumerate()
        .flat_map(|(at, part)| {
            let part = if at == 0 { part } else { &part[1..] };
            let part = part.strip_suffix(b"\n").unwrap_or(part);
            part.strip_suffix(b"\r").unwrap_or(part)
        })
        .copied()
        .collect();
    Cow::Owned(String::from_utf8_lossy(&whole).into_owned())
}
