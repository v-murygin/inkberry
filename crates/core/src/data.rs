//! Data that the core fetches for plugins, in one form whatever the provider, and recorded samples of it.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::Map;
use crate::job::Part;

mod calendars;

pub use calendars::{CalendarEvent, Calendars, MOST_EVENTS};

/// The kinds of shared data that a plugin can ask for with `uses`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shared {
    Weather,
    Calendars,
    Photos,
    Place,
}

/// The place that all plugins share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub time_zone: String,
}

/// A forecast in metric units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub place: String,
    /// The name of the provider, which every page with its data must show.
    pub credit: String,
    pub now: Conditions,
    pub hours: Vec<Conditions>,
    pub days: Vec<Day>,
}

impl Weather {
    /// Leaves out what is over at `now`. Conditions older than an hour give way to those of the
    /// current hour, or of the last known one.
    pub fn cut(mut self, now: Timestamp, zone: &TimeZone) -> Weather {
        const HOUR: SignedDuration = SignedDuration::from_hours(1);
        let age = |time| now.duration_since(time);
        if age(self.now.time) > HOUR
            && let Some(last) = self.hours.iter().rfind(|hour| hour.time <= now)
            && last.time > self.now.time
        {
            self.now = last.clone();
        }
        self.hours.retain(|hour| age(hour.time) < HOUR);
        let today = zone.to_datetime(now).date();
        self.days.retain(|day| day.date >= today);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conditions {
    pub time: Timestamp,
    /// The WMO weather code.
    pub code: u8,
    pub is_day: bool,
    pub temperature: f64,
    pub feels_like: Option<f64>,
    /// In percent, like `rain_chance`.
    pub humidity: Option<f64>,
    pub wind_kmh: Option<f64>,
    /// In degrees; 0 is north, 90 is east.
    pub wind_from: Option<f64>,
    pub rain_chance: Option<f64>,
    pub rain_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub date: Date,
    pub code: u8,
    pub high: f64,
    pub low: f64,
    pub rain_chance: Option<f64>,
    pub rain_mm: Option<f64>,
    pub sunrise: Option<Timestamp>,
    pub sunset: Option<Timestamp>,
}

/// A file in a plugin's `samples/`: what a page is drawn from without network or clock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub now: Timestamp,
    pub time_zone: String,
    pub data: Map,
    #[serde(default)]
    pub settings: Map,
    #[serde(default)]
    pub state: Map,
    /// The screens on Home, with a `t:` in front of titles from their own texts.
    #[serde(default)]
    pub parts: Vec<Part>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn values_that_the_provider_leaves_out_are_none() {
        let weather: Weather = serde_json::from_value(json!({
            "place": "Berlin",
            "credit": "Somebody",
            "now": {
                "time": "2026-12-29T05:15:00Z", "code": 3, "is_day": false, "temperature": -6,
                "feels_like": null, "humidity": 82
            },
            "hours": [],
            "days": []
        }))
        .unwrap();
        assert_eq!(weather.now.temperature, -6.0);
        assert_eq!(weather.now.feels_like, None);
        assert_eq!(weather.now.humidity, Some(82.0));
        assert_eq!(weather.now.wind_kmh, None);
        assert!(weather.hours.is_empty() && weather.days.is_empty());
    }

    #[test]
    fn a_day_without_sunrise_is_read() {
        let day: Day = serde_json::from_value(json!({
            "date": "2026-12-29", "code": 71, "high": -20.5, "low": -31, "sunrise": null
        }))
        .unwrap();
        assert_eq!(day.date, jiff::civil::date(2026, 12, 29));
        assert_eq!((day.sunrise, day.sunset), (None, None));
    }

    #[test]
    fn times_are_written_in_utc() {
        let sample = json!({
            "now": "2026-12-29T06:15:00+01:00", "time_zone": "Europe/Berlin", "data": {}
        });
        let sample: Sample = serde_json::from_value(sample).unwrap();
        assert!(sample.settings.is_empty() && sample.state.is_empty());
        assert_eq!(
            serde_json::to_value(sample.now).unwrap(),
            "2026-12-29T05:15:00Z"
        );
    }
}
