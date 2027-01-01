//! What was fetched, and what a page gets of it.

use std::collections::BTreeMap;

use inkberry_core::Map;
use inkberry_core::app::{CALENDAR_MINUTES, Feed, Setup, air_of, feeds, weather_of};
use inkberry_core::data::{Air, Calendars, Shared, Weather};
use inkberry_core::manifest::Manifest;
use inkberry_core::schedule::Step;
use inkberry_core::settings::{Screen, Settings};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use serde_json::{Error, Value};

use super::json;
use crate::fetch::ical::SHOWN_DAYS;
use crate::pictures::Kept;
use crate::problems::{Cause, Kind};

/// The most values that the sources of a screen may have together. They stay in the memory, where each
/// takes about 64 bytes and an object as much as ten, and a picture needs several copies of them.
pub(super) const MOST_VALUES: usize = 30_000;
pub(super) const OBJECT: usize = 10;

pub(super) fn too_large() -> String {
    format!("too large: more than {MOST_VALUES} values")
}

/// How many values it counts as.
fn size(value: &Value) -> usize {
    match value {
        Value::String(text) => 1 + text.len() / 64,
        Value::Array(all) => 1 + all.iter().map(size).sum::<usize>(),
        Value::Object(all) => OBJECT + all.values().map(size).sum::<usize>(),
        _ => 1,
    }
}

/// The last good data that fit the setup.
#[derive(Clone, Default)]
pub(super) struct Data {
    /// By their feeds.
    pub weather: BTreeMap<Feed, Weather>,
    pub air: BTreeMap<Feed, Air>,
    pub calendars: Option<Calendars>,
    /// When each calendar arrived last, by its name.
    pub calendars_fetched: BTreeMap<String, Timestamp>,
    pub sources: BTreeMap<Feed, Value>,
    /// Those that `sources` name.
    pub pictures: BTreeMap<Feed, Vec<Kept>>,
    /// When they arrived.
    pub fetched: BTreeMap<Feed, Timestamp>,
}

impl Data {
    /// A calendar that is missing now keeps the events that it had.
    pub fn keep(&mut self, feed: &Feed, value: Value, now: Option<Timestamp>) -> Result<(), Cause> {
        let unreadable = |error: Error| Cause::new(Kind::Unreadable, error.to_string());
        match feed {
            Feed::Weather(_) => {
                let weather = serde_json::from_value(value).map_err(unreadable)?;
                self.weather.insert(feed.clone(), weather);
            }
            Feed::Air(_) => {
                let air = serde_json::from_value(value).map_err(unreadable)?;
                self.air.insert(feed.clone(), air);
            }
            Feed::Calendars => {
                let calendars: Calendars = serde_json::from_value(value).map_err(unreadable)?;
                let arrived = calendars.names.iter();
                let arrived = arrived.filter(|name| !calendars.missing.contains(name));
                self.calendars_fetched
                    .extend(arrived.filter_map(|name| Some((name.clone(), now?))));
                self.calendars = Some(match &self.calendars {
                    Some(earlier) => calendars.with_earlier(earlier),
                    None => calendars,
                });
            }
            Feed::Source { screen, .. } => {
                let is_beside = |other: &Feed| match other {
                    Feed::Source { screen: its, .. } => its == screen && other != feed,
                    _ => false,
                };
                let beside = self.sources.iter().filter(|(other, _)| is_beside(other));
                let beside: usize = beside.map(|(_, value)| size(value)).sum();
                if beside + size(&value) > MOST_VALUES {
                    return Err(Cause::new(Kind::Unreadable, too_large()));
                }
                self.sources.insert(feed.clone(), value);
            }
        }
        if let Some(now) = now {
            self.fetched.insert(feed.clone(), now);
        }
        Ok(())
    }

    /// With the pictures that the value names. Those of the last value go.
    pub fn keep_with(
        &mut self,
        feed: &Feed,
        value: Value,
        pictures: Vec<Kept>,
        now: Option<Timestamp>,
    ) -> Result<(), Cause> {
        self.keep(feed, value, now)?;
        match pictures.is_empty() {
            true => drop(self.pictures.remove(feed)),
            false => drop(self.pictures.insert(feed.clone(), pictures)),
        }
        Ok(())
    }

    /// Drops the others; they can be large.
    pub fn retain(&mut self, is_needed: impl Fn(&Feed) -> bool) {
        self.sources.retain(|feed, _| is_needed(feed));
        self.pictures.retain(|feed, _| is_needed(feed));
        self.weather.retain(|feed, _| is_needed(feed));
        self.air.retain(|feed, _| is_needed(feed));
        if !is_needed(&Feed::Calendars) {
            self.calendars = None;
            self.calendars_fetched.clear();
        }
        self.fetched.retain(|feed, _| is_needed(feed));
    }

    pub fn has(&self, feed: &Feed) -> bool {
        match feed {
            Feed::Weather(_) => self.weather.contains_key(feed),
            Feed::Air(_) => self.air.contains_key(feed),
            Feed::Calendars => self.calendars.is_some(),
            Feed::Source { .. } => self.sources.contains_key(feed),
        }
    }

    /// Adds what `other` has of this feed.
    pub fn copy(&mut self, feed: &Feed, other: &Data) {
        match feed {
            Feed::Weather(_) => {
                let weather = other.weather.get(feed);
                self.weather
                    .extend(weather.map(|weather| (feed.clone(), weather.clone())));
            }
            Feed::Air(_) => {
                let air = other.air.get(feed);
                self.air.extend(air.map(|air| (feed.clone(), air.clone())));
            }
            Feed::Calendars => {
                self.calendars.clone_from(&other.calendars);
                self.calendars_fetched.clone_from(&other.calendars_fetched);
            }
            Feed::Source { .. } => {
                let source = other.sources.get(feed);
                self.sources
                    .extend(source.map(|source| (feed.clone(), source.clone())));
                let pictures = other.pictures.get(feed);
                self.pictures
                    .extend(pictures.map(|its| (feed.clone(), its.clone())));
            }
        }
        let fetched = other.fetched.get(feed);
        self.fetched
            .extend(fetched.map(|&fetched| (feed.clone(), fetched)));
    }

    /// Only what the plugin asks for, and of weather and calendars only what is not over. A calendar
    /// is missing if it has never arrived or is old: one failure is not worth a refresh.
    pub fn of(&self, setup: &Setup, screen: &Screen, manifest: &Manifest, now: Timestamp) -> Map {
        let mut data = Map::new();
        let uses = |shared| manifest.uses.contains(&shared);
        let zone = setup.zone_of(screen, manifest);
        let weather = self.weather.get(&weather_of(screen));
        if let Some(weather) = weather.filter(|_| uses(Shared::Weather)) {
            let weather = weather.clone().cut(now, &zone);
            data.insert("weather".to_owned(), json(&weather));
        }
        let air = self.air.get(&air_of(screen));
        if let Some(air) = air.filter(|_| uses(Shared::Air)) {
            let air = air.clone().cut(now, &zone);
            data.insert("air".to_owned(), json(&air));
        }
        if uses(Shared::Calendars) {
            let calendars = self.calendars.clone().unwrap_or_else(|| {
                let names = setup.settings.calendars.iter();
                Calendars::new(names.map(|its| (its.name.clone(), None)).collect())
            });
            let mut calendars = current(calendars, now, &zone);
            calendars.missing.retain(|name| {
                let fetched = self.calendars_fetched.get(name);
                fetched.is_none_or(|&fetched| is_old(fetched, CALENDAR_MINUTES, now))
            });
            data.insert("calendars".to_owned(), json(&calendars));
        }
        let place = setup.settings.place_of(screen);
        if let Some(place) = place.filter(|_| uses(Shared::Place)) {
            data.insert("place".to_owned(), json(place));
        }
        for source in &manifest.sources {
            let feed = Feed::Source {
                screen: screen.id.clone(),
                name: source.name.clone(),
            };
            let Some(value) = self.sources.get(&feed) else {
                continue;
            };
            let value = match source.is_calendar() {
                true => coming(value, now, &zone),
                false => value.clone(),
            };
            data.insert(source.name.clone(), value);
        }
        data
    }

    /// Those that the data of a screen name, each once.
    pub fn pictures_of(&self, screen: &str) -> Vec<Kept> {
        let of_screen =
            |feed: &Feed| matches!(feed, Feed::Source { screen: its, .. } if its == screen);
        let all = self.pictures.iter().filter(|(feed, _)| of_screen(feed));
        let mut all: Vec<_> = all.flat_map(|(_, its)| its).cloned().collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all.dedup();
        all
    }

    /// The calendars without what is over, if that is known.
    pub fn coming_events(&self, now: Option<Timestamp>, zone: &TimeZone) -> Calendars {
        let calendars = self.calendars.clone().unwrap_or_default();
        match now {
            Some(now) => current(calendars, now, zone),
            None => calendars,
        }
    }

    /// When the oldest of the screen's old data were fetched. Air does not count: it is a forecast for
    /// three days, and most pages of a plugin that uses it do not show it.
    pub fn old_since(
        &self,
        settings: &Settings,
        screen: &Screen,
        manifest: &Manifest,
        now: Timestamp,
    ) -> Option<Timestamp> {
        let feeds = feeds(settings, screen, manifest).into_iter();
        let feeds = feeds.filter(|(feed, _)| !matches!(feed, Feed::Air(_)));
        let old = feeds.filter_map(|(feed, minutes)| {
            let fetched = *self.fetched.get(&feed)?;
            is_old(fetched, minutes, now).then_some(fetched)
        });
        old.min()
    }
}

/// Data are old when more than two of their intervals have passed since they were fetched.
fn is_old(fetched: Timestamp, minutes: u32, now: Timestamp) -> bool {
    now.duration_since(fetched) > SignedDuration::from_mins(2 * i64::from(minutes))
}

/// Without the events that are over or too far ahead.
fn current(calendars: Calendars, now: Timestamp, zone: &TimeZone) -> Calendars {
    let mut calendars = calendars.cut(now, zone);
    let today = zone.to_datetime(now).date();
    let end = today.saturating_add(SHOWN_DAYS.days());
    calendars.events.retain(|event| event.first < end);
    calendars
}

/// The same for the events of a plugin's own source.
fn coming(events: &Value, now: Timestamp, zone: &TimeZone) -> Value {
    let calendars = Calendars {
        events: serde_json::from_value(events.clone()).unwrap_or_default(),
        ..Calendars::default()
    };
    json(&current(calendars, now, zone).events)
}

/// The step of a picture of this screen.
pub(super) fn step(setup: &Setup, screen: &Screen, manifest: &Manifest, now: Timestamp) -> Step {
    let zone = setup.zone_of(screen, manifest);
    Step::at(now, &zone, manifest.update_minutes)
}
