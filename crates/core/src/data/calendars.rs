//! The events of the user's calendars.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

pub const MOST_EVENTS: usize = 1000;

/// The events of all calendars, as seen in the time zone of the place. Templates see it as
/// `data.calendars`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Calendars {
    /// Every calendar of the user, also one without events.
    pub names: Vec<String>,
    /// Those that could not be fetched. Their events are missing or come from an earlier fetch; a
    /// page hears of the latter only when they are old.
    pub missing: Vec<String>,
    /// Repeats are expanded. Sorted by first day, all-day events first, then by start and title.
    pub events: Vec<CalendarEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalendarEvent {
    /// The name of its calendar.
    pub calendar: String,
    /// Empty if it has none that can be read.
    pub title: String,
    pub location: Option<String>,
    /// The local days that it touches.
    pub first: Date,
    pub last: Date,
    /// None: all day.
    pub start: Option<Timestamp>,
    pub end: Option<Timestamp>,
}

impl Calendars {
    /// One entry for each calendar; no events: it could not be fetched. Keeps the first
    /// [`MOST_EVENTS`].
    pub fn new(calendars: Vec<(String, Option<Vec<CalendarEvent>>)>) -> Calendars {
        let mut all = Calendars::default();
        for (name, events) in calendars {
            match events {
                Some(events) => all.events.extend(events),
                None => all.missing.push(name.clone()),
            }
            all.names.push(name);
        }
        all.in_order()
    }

    /// Takes the events of the missing calendars from an earlier fetch.
    pub fn with_earlier(mut self, earlier: &Calendars) -> Calendars {
        let missing = |event: &&CalendarEvent| self.missing.contains(&event.calendar);
        let events = earlier.events.iter().filter(missing).cloned();
        self.events.extend(events);
        self.in_order()
    }

    /// Leaves out what is over at `now`.
    pub fn cut(mut self, now: Timestamp, zone: &TimeZone) -> Calendars {
        let today = zone.to_datetime(now).date();
        self.events.retain(|event| match event.start {
            None => event.last >= today,
            Some(start) => start >= now || event.end.is_some_and(|end| end > now),
        });
        self
    }

    /// Only the calendars with these names, or all without any. An event that is in several of them
    /// stands once, with its location if one of them has it.
    pub fn only(mut self, names: &[String]) -> Calendars {
        let is_chosen = |name: &String| names.is_empty() || names.contains(name);
        self.names.retain(is_chosen);
        self.missing.retain(is_chosen);
        let mut places = HashMap::new();
        let mut events: Vec<CalendarEvent> = Vec::new();
        for event in self.events {
            if !is_chosen(&event.calendar) {
                continue;
            }
            let days = (event.first, event.last);
            match places.entry((days, event.start, event.end, event.title.clone())) {
                Entry::Vacant(place) => {
                    place.insert(events.len());
                    events.push(event);
                }
                Entry::Occupied(place) => {
                    let same = &mut events[*place.get()];
                    same.location = same.location.take().or(event.location);
                }
            }
        }
        Calendars { events, ..self }
    }

    fn in_order(mut self) -> Calendars {
        self.events.sort_by(|a, b| a.rank().cmp(&b.rank()));
        self.events.truncate(MOST_EVENTS);
        self
    }
}

impl CalendarEvent {
    /// Holds every field, so that the same events in another order are not a change.
    fn rank(&self) -> impl Ord {
        (
            (self.first, self.start, &self.title),
            (&self.calendar, self.last, self.end, &self.location),
        )
    }
}
