//! Time zones by the many names that programs give them.

use std::collections::HashMap;
use std::mem;

use inkberry_core::i18n;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

use super::line::{Line, lines};
use super::rule::Rule;
use super::{When, Work, find, windows};

pub struct Zones {
    place: TimeZone,
    known: HashMap<String, TimeZone>,
}

/// A zone that the feed itself describes. It changes its clocks by the latest rules only.
#[derive(Default)]
struct Definition {
    name: String,
    standard: Option<Part>,
    daylight: Option<Part>,
}

struct Part {
    since: DateTime,
    /// The offset as POSIX writes it, where west is positive.
    offset: String,
    /// When it begins each year, in the form `M3.5.0/02:00:00`.
    change: Option<String>,
}

impl Zones {
    pub(super) fn read(
        feed: &[u8],
        place: &TimeZone,
        today: Date,
        work: &mut Work,
    ) -> Result<Zones, String> {
        let mut zones = Zones {
            place: place.clone(),
            known: HashMap::new(),
        };
        let mut definition = None;
        let mut part = Vec::new();
        for line in lines(feed) {
            if line.is("BEGIN") {
                part.clear();
                if line.value() == "VTIMEZONE" {
                    definition = Some(Definition::default());
                }
                continue;
            }
            let Some(zone) = &mut definition else {
                continue;
            };
            if line.is("TZID") {
                zone.name = cleaned(&line.value());
            } else if line.is("DTSTART") || line.is("TZOFFSETTO") || line.is("RRULE") {
                part.push(line);
            } else if line.is("END") {
                // Taken out, so that a second end does not read the lines again.
                let part = mem::take(&mut part);
                match &*line.value() {
                    "STANDARD" => latest(&mut zone.standard, Part::read(&part, today)),
                    "DAYLIGHT" => latest(&mut zone.daylight, Part::read(&part, today)),
                    _ => {
                        work.take(Work::LARGE)?;
                        let own = zone.zone();
                        let name = mem::take(&mut zone.name);
                        definition = None;
                        zones.learn(name, own);
                    }
                }
            }
        }
        Ok(zones)
    }

    /// The zone of the place if nobody knows this one.
    pub(super) fn get(&mut self, name: &str, work: &mut Work) -> Result<TimeZone, String> {
        let name = cleaned(name);
        if let Some(zone) = self.known.get(&name) {
            return Ok(zone.clone());
        }
        work.take(Work::LARGE)?;
        Ok(self.learn(name, None))
    }

    /// The feed's own description counts only for a name that nobody else knows.
    fn learn(&mut self, name: String, own: Option<TimeZone>) -> TimeZone {
        let zone = named(&name).or(own).unwrap_or_else(|| self.place.clone());
        self.known.insert(name, zone.clone());
        zone
    }
}

/// Some programs write `\,` for a comma in the description, but not where the name is used.
fn cleaned(name: &str) -> String {
    name.replace('\\', "")
}

/// Knows IANA names, Windows names, and IANA names after something else, such as
/// `/example.org/Europe/London`.
fn named(name: &str) -> Option<TimeZone> {
    let zone = |name: &str| i18n::zone(name).ok();
    let ends = name.rmatch_indices('/').skip(1).take(2);
    zone(name)
        .or_else(|| zone(windows::iana(name)?))
        .or_else(|| {
            let mut ends = ends.map(|(slash, _)| &name[slash + 1..]);
            ends.find_map(zone)
        })
}

fn latest(known: &mut Option<Part>, part: Option<Part>) {
    if let Some(part) = part
        && known.as_ref().is_none_or(|known| known.since <= part.since)
    {
        *known = Some(part);
    }
}

impl Definition {
    fn zone(&self) -> Option<TimeZone> {
        let rules = match (&self.standard, &self.daylight) {
            (
                Some(Part {
                    offset,
                    change: Some(end),
                    ..
                }),
                Some(Part {
                    offset: summer,
                    change: Some(start),
                    ..
                }),
            ) => format!("<std>{offset}<dst>{summer},{start},{end}"),
            (Some(only), _) | (None, Some(only)) => format!("<std>{}", only.offset),
            (None, None) => return None,
        };
        TimeZone::posix(&rules).ok()
    }
}

impl Part {
    fn read(lines: &[Line], today: Date) -> Option<Part> {
        let start = When::read(&find(lines, "DTSTART")?.value(), &TimeZone::UTC)?;
        let change = find(lines, "RRULE")
            .and_then(|line| Rule::read(&line.value(), &start))
            .and_then(|rule| rule.yearly_change(today))
            .map(|(month, week, weekday)| {
                let weekday = weekday.to_sunday_zero_offset();
                format!("M{month}.{week}.{weekday}/{}", start.local.time())
            });
        Some(Part {
            since: start.local,
            offset: posix_offset(&find(lines, "TZOFFSETTO")?.value())?,
            change,
        })
    }
}

/// Turns `+0100` into `-01:00`.
fn posix_offset(text: &str) -> Option<String> {
    let (sign, digits) = match text.split_at_checked(1)? {
        ("+", digits) => ('-', digits),
        ("-", digits) => ('+', digits),
        _ => return None,
    };
    let (hours, minutes) = digits.split_at_checked(2)?;
    let minutes = minutes.get(..2)?;
    Some(format!("{sign}{hours}:{minutes}"))
}
