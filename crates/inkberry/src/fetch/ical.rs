//! Fetches calendars in the iCalendar format (RFC 5545) and turns them into shared events.
//!
//! A feed comes from outside. Whatever is in it costs a limited amount of work and memory, and no
//! error repeats any of it, because calendars are private.

pub mod line;
mod rule;
pub mod windows;
mod zone;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::ops::Range;

use inkberry_core::data::{CalendarEvent, Calendars};
use inkberry_core::manifest::Format;
use inkberry_core::settings::{Calendar, Link};
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp, ToSpan};

use super::{ErrorKind, Fetch, FetchError, FetchRequest, Site};
use line::{Line, lines};
use rule::Rule;
use zone::Zones;

/// How far ahead events are shown: enough for the grids of this month and the next two.
pub const SHOWN_DAYS: i64 = 100;
/// How far ahead they are read. At midnight the new last day is there without another fetch.
pub const DAYS: i64 = SHOWN_DAYS + 1;
/// In bytes.
pub const LARGEST: usize = 8 << 20;

/// What a link leads to, before it is saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    /// What the calendar calls itself.
    pub name: Option<String>,
    /// In the order of `Calendars`.
    pub events: Vec<CalendarEvent>,
    /// The day on which the last event ended, if none is coming.
    pub last: Option<Date>,
}

/// Why a link leads to no calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    WebPage,
    NotACalendar,
    NotFound,
    Forbidden,
    TooLarge,
    /// The site has an error of its own, with this status.
    Status(u16),
    NoAnswer,
}

const MOST_LETTERS: usize = 200;
const DAY: SignedDuration = SignedDuration::from_hours(24);
const INSTANT: SignedDuration = SignedDuration::from_nanos(1);

/// The link's own site is the only one allowed, so a redirect to another host is refused.
pub fn request(link: &Link) -> Result<FetchRequest, String> {
    let site = Site::of(link.url())?;
    Ok(FetchRequest {
        url: link.url().to_owned(),
        sites: vec![site.clone()],
        at_home: vec![site], // a person has typed it
        format: Format::Calendar,
        largest: LARGEST,
    })
}

/// Fetches a link once, before it is saved.
pub fn try_link(
    fetch: &dyn Fetch,
    link: &Link,
    place: &TimeZone,
    now: Timestamp,
) -> Result<Trial, Fault> {
    let loaded = load(fetch, link, "", place, now);
    let (feed, events) = loaded.map_err(|(fault, _)| fault)?;
    let last = match events.is_empty() {
        true => last_day(&feed, place, now),
        false => None,
    };
    Ok(Trial {
        name: name(&feed),
        events,
        last,
    })
}

/// Why a link leads to no calendar, and the same in words that name its host at most.
pub type Broken = (Fault, String);

/// Fetches one calendar after another and says what went wrong with which, by its name. None if
/// nothing came at all.
pub fn fetch_all(
    fetch: &dyn Fetch,
    calendars: &[Calendar],
    place: &TimeZone,
    now: Timestamp,
) -> (Option<Calendars>, Vec<(String, Broken)>) {
    let mut problems = Vec::new();
    let mut found = Vec::new();
    for Calendar { name, link } in calendars {
        let events = match load(fetch, link, name, place, now) {
            Ok((_, events)) => Some(events),
            Err(broken) => {
                problems.push((name.clone(), broken));
                None
            }
        };
        found.push((name.clone(), events));
    }
    let is_any_there = problems.len() < calendars.len();
    let calendars = is_any_there.then(|| Calendars::new(found));
    (calendars, problems)
}

/// The feed and its coming events.
fn load(
    fetch: &dyn Fetch,
    link: &Link,
    calendar: &str,
    place: &TimeZone,
    now: Timestamp,
) -> Result<(Vec<u8>, Vec<CalendarEvent>), Broken> {
    let request = request(link).map_err(|text| (Fault::NoAnswer, text))?;
    let feed = fetch.fetch(&request).map_err(unanswered)?;
    let events = coming(&feed, calendar, place, now).map_err(|text| {
        let host = &request.sites[0].host;
        if feed.len() > LARGEST || is_calendar(&feed) {
            (Fault::TooLarge, format!("{host}: {text}"))
        } else if without_mark(&feed).trim_ascii_start().starts_with(b"<") {
            let text = format!("{host}: this is a web page, {PUBLISHED}");
            (Fault::WebPage, text)
        } else {
            (Fault::NotACalendar, format!("{host}: {text}, {PUBLISHED}"))
        }
    })?;
    Ok((feed, events))
}

/// The events of the next [`DAYS`] that are not over, in the order of `Calendars` and as many as it
/// holds.
pub fn coming(
    feed: &[u8],
    calendar: &str,
    place: &TimeZone,
    now: Timestamp,
) -> Result<Vec<CalendarEvent>, String> {
    let today = place.to_datetime(now).date();
    let days = today..today.saturating_add(DAYS.days());
    let events = Calendars {
        events: read(feed, calendar, place, days)?,
        ..Calendars::default()
    };
    let events = events.cut(now, place).events;
    let mut events = Calendars::new(vec![(calendar.to_owned(), Some(events))]).events;
    events.shrink_to_fit(); // a full calendar has room for twenty times as many
    Ok(events)
}

const PUBLISHED: &str = "check that the calendar is still published";

fn unanswered(FetchError { kind, text, .. }: FetchError) -> Broken {
    let fault = match kind {
        ErrorKind::Status(404 | 410) => Fault::NotFound,
        ErrorKind::Status(401 | 403) => Fault::Forbidden,
        // Who is not signed in is often sent to another site.
        ErrorKind::Refused | ErrorKind::OtherType | ErrorKind::OtherSite => Fault::WebPage,
        ErrorKind::TooLarge => Fault::TooLarge,
        ErrorKind::Status(status) => Fault::Status(status),
        ErrorKind::BeforeTheEnd
        | ErrorKind::TooSlow
        | ErrorKind::NotSaved
        | ErrorKind::NoAnswer => Fault::NoAnswer,
    };
    match kind {
        ErrorKind::TooLarge | ErrorKind::NoAnswer => (fault, text),
        _ => (fault, format!("{text}, {PUBLISHED}")),
    }
}

/// The day on which the last event ended that is over, within a hundred years.
fn last_day(feed: &[u8], place: &TimeZone, now: Timestamp) -> Option<Date> {
    let tomorrow = place.to_datetime(now).date().saturating_add(1.day());
    // Step by step, because all events of a long life can be too much work.
    [1, 10, 100].into_iter().find_map(|years| {
        let days = tomorrow.saturating_sub(years.years())..tomorrow;
        let events = read(feed, "", place, days).ok()?;
        events.iter().map(|event| event.last).max()
    })
}

/// The name that the calendar gives itself: `X-WR-CALNAME`, otherwise `NAME`.
pub fn name(feed: &[u8]) -> Option<String> {
    ["X-WR-CALNAME", "NAME"].into_iter().find_map(|name| {
        let mut depth = 0_usize;
        let own = lines(without_mark(feed)).filter(|line| {
            if line.is("BEGIN") {
                depth += 1;
            } else if line.is("END") {
                depth = depth.saturating_sub(1);
            }
            depth == 1 && line.is(name)
        });
        own.map(|line| plain(&line.value()))
            .find(|name| !name.is_empty())
    })
}

/// Without the byte order mark that some programs write.
fn without_mark(feed: &[u8]) -> &[u8] {
    feed.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(feed)
}

fn is_calendar(feed: &[u8]) -> bool {
    lines(without_mark(feed)).any(|line| line.is("BEGIN") && line.value() == "VCALENDAR")
}

/// The events that touch the local days from `days.start` up to `days.end`, which is not included,
/// in any order. Entries with the same days, times and title are one.
pub fn read(
    feed: &[u8],
    calendar: &str,
    place: &TimeZone,
    days: Range<Date>,
) -> Result<Vec<CalendarEvent>, String> {
    if feed.len() > LARGEST {
        return Err(format!("this calendar is larger than {} MB", LARGEST >> 20));
    }
    let feed = without_mark(feed);
    if !is_calendar(feed) {
        return Err("this is not a calendar".to_owned());
    }
    let mut work = Work(Work::MOST);
    let mut reader = Reader {
        zones: Zones::read(feed, place, days.start, &mut work)?,
        calendar,
        place,
        days,
        work,
        series: Vec::new(),
        replaced: HashMap::new(),
        events: Vec::new(),
    };
    reader.read(feed)?;
    for series in mem::take(&mut reader.series) {
        reader.repeat(series)?;
    }
    let mut events = reader.events;
    // Of the same entries, the first one stays: one with a location.
    let same = |event: &CalendarEvent| (event.first, event.last, event.start, event.end);
    events.sort_unstable_by(|a, b| {
        let order = same(a).cmp(&same(b)).then_with(|| a.title.cmp(&b.title));
        order.then_with(|| b.location.cmp(&a.location))
    });
    events.dedup_by(|a, b| same(a) == same(b) && a.title == b.title);
    Ok(events)
}

/// What a feed may still ask for.
struct Work(usize);

impl Work {
    const MOST: usize = 10_000_000;
    /// For a day that a rule looks at, and again for each of its conditions.
    const SMALL: usize = 1;
    /// For a day that is taken out of a series.
    const MEDIUM: usize = 10;
    /// For an event that is shown or a time zone that is looked up.
    const LARGE: usize = 500;

    fn take(&mut self, amount: usize) -> Result<(), String> {
        let left = self.0.checked_sub(amount);
        self.0 = left.ok_or("this calendar is too much work")?;
        Ok(())
    }
}

/// A date or a time as a feed gives it.
#[derive(Clone)]
struct When {
    local: DateTime,
    /// None: a date.
    zone: Option<TimeZone>,
}

/// What tells the days of a series apart.
#[derive(PartialEq, Eq, Hash)]
enum Moment {
    Day(Date),
    At(Timestamp),
}

struct Event {
    title: String,
    location: Option<String>,
    start: When,
    length: SignedDuration,
}

struct Series {
    uid: String,
    event: Event,
    rule: Option<Rule>,
    added: Vec<When>,
    removed: Vec<When>,
}

struct Reader<'a> {
    zones: Zones,
    calendar: &'a str,
    place: &'a TimeZone,
    days: Range<Date>,
    work: Work,
    series: Vec<Series>,
    /// Days of a series that have an event of their own, by its `UID`.
    replaced: HashMap<String, Vec<When>>,
    events: Vec<CalendarEvent>,
}

impl Reader<'_> {
    fn read(&mut self, feed: &[u8]) -> Result<(), String> {
        let mut event = None;
        let mut inner = 0_usize;
        for line in lines(feed) {
            if line.is("BEGIN") {
                if line.value() == "VEVENT" {
                    event = Some(Vec::new());
                    inner = 0;
                } else {
                    inner += 1;
                }
            } else if line.is("END") {
                if line.value() != "VEVENT" {
                    inner = inner.saturating_sub(1);
                } else if let Some(lines) = event.take() {
                    self.event(&lines)?;
                }
            } else if let Some(lines) = &mut event
                && inner == 0
                && NAMES.iter().any(|name| line.is(name))
            {
                lines.push(line);
            }
        }
        Ok(())
    }

    /// Keeps an event if it can be read.
    fn event(&mut self, lines: &[Line]) -> Result<(), String> {
        let text = |name| find(lines, name).map(|line| line.value().into_owned());
        let uid = || text("UID").unwrap_or_default();
        let replaces = self.when(lines, "RECURRENCE-ID")?;
        if let Some(day) = &replaces {
            self.replaced.entry(uid()).or_default().push(day.clone());
        }
        if text("STATUS").is_some_and(|status| status == "CANCELLED") {
            return Ok(());
        }
        let Some(mut start) = self.when(lines, "DTSTART")? else {
            return Ok(());
        };
        let length = self.length(lines, &start)?;
        let marked = text("X-MICROSOFT-CDO-ALLDAYEVENT").is_some_and(|marked| marked == "TRUE");
        if marked && start.local.time() == Time::midnight() {
            start.zone = None;
        }
        let event = Event {
            title: text("SUMMARY").map(|text| plain(&text)).unwrap_or_default(),
            location: text("LOCATION").and_then(|text| without_links(&plain(&text))),
            start,
            length,
        };
        let rule = text("RRULE");
        let added = self.all(lines, "RDATE")?;
        if replaces.is_some() || (rule.is_none() && added.is_empty()) {
            return self.show(&event, event.start.clone());
        }
        let removed = self.all(lines, "EXDATE")?;
        self.series.push(Series {
            uid: uid(),
            rule: rule.and_then(|rule| Rule::read(&rule, &event.start)),
            added,
            removed,
            event,
        });
        Ok(())
    }

    /// Zero if the event has no end or one before its start.
    fn length(&mut self, lines: &[Line], start: &When) -> Result<SignedDuration, String> {
        let end = match self.when(lines, "DTEND")? {
            Some(end) => Some(end.seen_from(start)),
            None => find(lines, "DURATION")
                .and_then(|line| line.value().trim().parse::<Span>().ok())
                .and_then(|span| start.local.checked_add(span).ok()),
        };
        let length = end.map(|end| end.duration_since(start.local));
        Ok(length.unwrap_or_default().max(SignedDuration::ZERO))
    }

    fn when(&mut self, lines: &[Line], name: &str) -> Result<Option<When>, String> {
        let mut found = Vec::new();
        if let Some(line) = find(lines, name) {
            self.read_times(line, &mut found)?;
        }
        Ok(found.into_iter().next())
    }

    fn all(&mut self, lines: &[Line], name: &str) -> Result<Vec<When>, String> {
        let mut found = Vec::new();
        for line in lines.iter().filter(|line| line.is(name)) {
            self.read_times(line, &mut found)?;
        }
        Ok(found)
    }

    /// Leaves out what is not a time.
    fn read_times(&mut self, line: &Line, found: &mut Vec<When>) -> Result<(), String> {
        let zone = match line.parameter("TZID") {
            Some(name) => self.zones.get(&name, &mut self.work)?,
            None => self.place.clone(),
        };
        let value = line.value();
        // Of a period, which has a slash, only the start counts.
        let times = value.split(',').filter_map(|text| text.split('/').next());
        found.extend(times.filter_map(|text| When::read(text.trim(), &zone)));
        Ok(())
    }

    fn repeat(&mut self, series: Series) -> Result<(), String> {
        let Series { event, .. } = &series;
        let replaced = self
            .replaced
            .get(&series.uid)
            .map_or(&[][..], Vec::as_slice);
        self.work
            .take(Work::MEDIUM * (series.removed.len() + replaced.len()))?;
        let gone = series.removed.iter().chain(replaced);
        let mut gone: HashSet<Moment> = gone.map(|day| event.start.moment_of(day)).collect();
        let first = event.start.local.date();
        let days = match &series.rule {
            Some(rule) => rule.days(first, self.nearby(event.length), &mut self.work)?,
            None => vec![first],
        };
        let ruled = days.into_iter().map(|day| event.start.on(day));
        let added = series.added.iter().map(|when| event.start.like(when));
        for start in ruled.chain(added) {
            let moment = event.start.moment_of(&start);
            if !gone.contains(&Moment::Day(start.local.date())) && gone.insert(moment) {
                self.show(event, start)?;
            }
        }
        Ok(())
    }

    /// The days on which an event of this length can begin, in any time zone, to touch those asked
    /// for.
    fn nearby(&self, length: SignedDuration) -> Range<Date> {
        let before = length + 2 * DAY;
        self.days.start.saturating_sub(before)..self.days.end.saturating_add(2 * DAY)
    }

    fn show(&mut self, event: &Event, start: When) -> Result<(), String> {
        if let Some(event) = self.placed(event, &start) {
            self.work.take(Work::LARGE)?;
            self.events.push(event);
        }
        Ok(())
    }

    /// The event as it is when it begins at `start`, if it touches the days asked for.
    fn placed(&self, event: &Event, start: &When) -> Option<CalendarEvent> {
        let end = start.local.saturating_add(event.length);
        let (first, last, times) = match &start.zone {
            None => {
                let last = end.saturating_sub(INSTANT).max(start.local);
                (start.local.date(), last.date(), None)
            }
            Some(zone) => {
                let start = timestamp(zone, start.local);
                let end = timestamp(zone, end).max(start);
                let last = end.checked_sub(INSTANT).ok()?.max(start);
                let day = |time| self.place.to_datetime(time).date();
                // Where clocks go back over midnight, the last day can come before the first.
                (day(start), day(last).max(day(start)), Some((start, end)))
            }
        };
        let seen = first < self.days.end && last >= self.days.start;
        seen.then(|| CalendarEvent {
            calendar: self.calendar.to_owned(),
            title: event.title.clone(),
            location: event.location.clone(),
            first,
            last,
            start: times.map(|(start, _)| start),
            end: times.map(|(_, end)| end),
        })
    }
}

impl When {
    /// Reads `20261229`, `20261229T090000` or `20261229T090000Z`, of which only the last has a time
    /// zone of its own.
    fn read(text: &str, zone: &TimeZone) -> Option<When> {
        if !text.contains('T') {
            let day: Date = text.parse().ok()?;
            return Some(When {
                local: day.to_datetime(Time::midnight()),
                zone: None,
            });
        }
        let (text, zone) = match text.strip_suffix('Z') {
            Some(text) => (text, &TimeZone::UTC),
            None => (text, zone),
        };
        Some(When {
            local: text.parse().ok()?,
            zone: Some(zone.clone()),
        })
    }

    /// The same time on another day.
    fn on(&self, day: Date) -> When {
        When {
            local: day.to_datetime(self.local.time()),
            zone: self.zone.clone(),
        }
    }

    /// `other`, as a date if this is one, and with a time if this has one.
    fn like(&self, other: &When) -> When {
        match (&self.zone, &other.zone) {
            (Some(_), Some(_)) => other.clone(),
            _ => self.on(other.local.date()),
        }
    }

    /// The local time in the zone of `other`.
    fn seen_from(&self, other: &When) -> DateTime {
        match (&self.zone, &other.zone) {
            (Some(own), Some(zone)) => zone.to_datetime(timestamp(own, self.local)),
            _ => self.local,
        }
    }

    /// What identifies `day` in a series that begins here.
    fn moment_of(&self, day: &When) -> Moment {
        match (&self.zone, &day.zone) {
            (Some(_), Some(zone)) => Moment::At(timestamp(zone, day.local)),
            _ => Moment::Day(day.local.date()),
        }
    }
}

/// Some programs write the last day of the year 9999 for "without end". It lies just outside of what
/// a timestamp can hold, so the nearest one is taken.
fn timestamp(zone: &TimeZone, local: DateTime) -> Timestamp {
    let nearest = if local.year() > 0 {
        Timestamp::MAX
    } else {
        Timestamp::MIN
    };
    zone.to_timestamp(local).unwrap_or(nearest)
}

/// The lines of an event that matter here.
const NAMES: [&str; 12] = [
    "UID",
    "DTSTART",
    "DTEND",
    "DURATION",
    "SUMMARY",
    "LOCATION",
    "STATUS",
    "RRULE",
    "RDATE",
    "EXDATE",
    "RECURRENCE-ID",
    "X-MICROSOFT-CDO-ALLDAYEVENT",
];

fn find<'a, 'b>(lines: &'b [Line<'a>], name: &str) -> Option<&'b Line<'a>> {
    lines.iter().find(|line| line.is(name))
}

/// A location is often the link of a video call, which nobody can follow on a wall and which can hold
/// a password. None if nothing else is left.
fn without_links(location: &str) -> Option<String> {
    let words = location.split(' ').filter(|word| !word.contains("://"));
    let words: Vec<_> = words.collect();
    let text = words.join(" ");
    let text = text.trim_end_matches([' ', ',', ';']);
    let is_readable = text.contains(char::is_alphanumeric);
    is_readable.then(|| text.to_owned())
}

/// The text on one line and not too long. Empty if it has neither a letter nor a digit.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut letters = text.chars();
    let mut count = 0;
    while count < MOST_LETTERS
        && let Some(letter) = letters.next()
    {
        let letter = match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') | None => ' ',
                Some(escaped) => escaped,
            },
            letter if letter.is_control() => ' ',
            letter => letter,
        };
        if letter != ' ' || !(plain.is_empty() || plain.ends_with(' ')) {
            plain.push(letter);
            count += 1;
        }
    }
    if !plain.contains(char::is_alphanumeric) {
        return String::new();
    }
    plain.truncate(plain.trim_end().len());
    plain
}
