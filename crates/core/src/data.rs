//! Data that the core fetches for plugins, in one form whatever the provider, and recorded samples of it.

use std::collections::BTreeMap;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::Map;
use crate::input::FITS;
use crate::job::Part;

mod air;
mod calendars;

pub use air::{Air, AirDay, AirHour, Pollen};
pub use calendars::{CalendarEvent, Calendars, MOST_EVENTS};

/// The kinds of shared data that a plugin can ask for with `uses`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shared {
    Weather,
    /// Beside the weather, which has its place.
    Air,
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
    pub gusts_kmh: Option<f64>,
    /// In degrees; 0 is north, 90 is east.
    pub wind_from: Option<f64>,
    /// At the height of the sea.
    pub pressure_hpa: Option<f64>,
    pub dew_point: Option<f64>,
    pub visibility_km: Option<f64>,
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
    /// The highest UV index of the day.
    pub uv: Option<f64>,
    pub sunrise: Option<Timestamp>,
    pub sunset: Option<Timestamp>,
}

/// How a photo is shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// With white paper on two sides.
    Whole,
    /// It fills the panel, which cuts off what does not fit.
    Fill,
    /// As somebody has placed it. It is kept as it was sent; `frame` limits it.
    Hand {
        /// The point of the photo in the middle of the panel, from 0 to 1.
        x: f64,
        y: f64,
        /// 1 fills the panel.
        size: f64,
    },
}

/// So many dots of the panel may show one of the photo. More looks coarse.
const COARSE: f64 = 1.5;

impl Fit {
    /// How a photo is shown until somebody chooses: it fills the panel if at most a quarter of it is
    /// lost. Both are width and height.
    pub fn usual(photo: (u32, u32), panel: (u32, u32)) -> Fit {
        let (kept, all) = kept(photo, panel);
        match 4 * kept >= 3 * all {
            true => Fit::Fill,
            false => Fit::Whole,
        }
    }

    /// Whether both look the same, but for the rounding of a phone that has made the photo smaller.
    pub fn is_idle(photo: (u32, u32), panel: (u32, u32)) -> bool {
        let (kept, all) = kept(photo, panel);
        100 * kept >= 99 * all
    }

    /// How much of a photo is lost when it fills the panel, in per cent.
    pub fn loss(photo: (u32, u32), panel: (u32, u32)) -> u32 {
        let (kept, all) = kept(photo, panel);
        (100.0 - 100.0 * kept as f64 / all as f64).round() as u32
    }

    /// What somebody has chosen for this photo, from the state of its screen.
    pub fn chosen(state: &Map, photo: &str) -> Option<Fit> {
        let fit = state.get(FITS)?.get(photo)?;
        serde_json::from_value(fit.clone())
            .ok()
            .filter(Fit::is_sound)
    }

    /// Whether its numbers are a place at all.
    pub fn is_sound(&self) -> bool {
        match self {
            Fit::Whole | Fit::Fill => true,
            Fit::Hand { x, y, size } => {
                let is_inside = |center: &f64| (0.0..=1.0).contains(center);
                is_inside(x) && is_inside(y) && size.is_finite() && *size > 0.0
            }
        }
    }

    /// The `size` with which a photo is drawn: never smaller than whole, and never coarse.
    pub fn size(self, photo: (u32, u32), panel: (u32, u32)) -> f64 {
        let (kept, all) = kept(photo, panel);
        let least = kept as f64 / all as f64;
        match self {
            Fit::Whole => least,
            Fit::Fill => 1.0,
            Fit::Hand { size, .. } => size.clamp(least, (COARSE / fill(photo, panel)).max(1.0)),
        }
    }

    /// Where a photo lies: never beyond its edge, and in the middle where it is narrower than the
    /// panel. `js/place.js` counts the same way.
    pub fn frame(self, photo: (u32, u32), panel: (u32, u32)) -> Frame {
        let [w, h, wide, high] = [photo.0, photo.1, panel.0, panel.1].map(f64::from);
        let (x, y) = match self {
            Fit::Whole | Fit::Fill => (0.5, 0.5),
            Fit::Hand { x, y, .. } => (x, y),
        };
        let (fill, size) = (fill(photo, panel), self.size(photo, panel));
        let start = |center: f64, length: f64, panel: f64| {
            let half = panel / (2.0 * length);
            let center = match half < 0.5 {
                true => center.clamp(half, 1.0 - half),
                false => 0.5,
            };
            panel / 2.0 - center * length
        };
        let (width, height) = (w * fill * size, h * fill * size);
        Frame {
            left: start(x, width, wide),
            top: start(y, height, high),
            width,
            height,
        }
    }
}

/// How many dots of the panel show one of a photo that fills it.
fn fill(photo: (u32, u32), panel: (u32, u32)) -> f64 {
    let [w, h, wide, high] = [photo.0, photo.1, panel.0, panel.1].map(f64::from);
    (wide / w).max(high / h)
}

/// The part of a photo that is seen when it fills the panel, and all of it.
fn kept(photo: (u32, u32), panel: (u32, u32)) -> (u64, u64) {
    let one = u64::from(photo.0) * u64::from(panel.1);
    let other = u64::from(photo.1) * u64::from(panel.0);
    (one.min(other), one.max(other))
}

/// Where a photo lies on the panel, in dots from its left upper corner. The panel cuts off what is
/// outside.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The photo that is shown. Templates see it as `data.photos`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhotoFacts {
    pub name: String,
    /// In the order of adding, from 1.
    pub number: usize,
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub fit: Fit,
    pub frame: Frame,
}

impl PhotoFacts {
    /// `state`: that of its screen. `size` and `panel` are width and height.
    pub fn new(
        name: &str,
        (number, count): (usize, usize),
        size: (u32, u32),
        panel: (u32, u32),
        state: &Map,
    ) -> PhotoFacts {
        let fit = Fit::chosen(state, name).unwrap_or_else(|| Fit::usual(size, panel));
        PhotoFacts {
            name: name.to_owned(),
            number,
            count,
            width: size.0,
            height: size.1,
            fit,
            frame: fit.frame(size, panel),
        }
    }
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
    /// What texts of `data` and `state` are in other languages, by the language.
    #[serde(default)]
    pub words: BTreeMap<String, BTreeMap<String, String>>,
    /// The name of a picture beside it, for a plugin that shows photos.
    #[serde(default)]
    pub photo: Option<String>,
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

    #[test]
    fn a_photo_fills_the_panel_if_little_is_lost() {
        let panel = (800, 480);
        for (photo, fit) in [
            ((1600, 1200), Fit::Fill), // loses a fifth
            ((1250, 1000), Fit::Fill), // exactly a quarter
            ((1249, 1000), Fit::Whole),
            ((1000, 1000), Fit::Whole),
            ((1200, 1600), Fit::Whole),
            ((2000, 600), Fit::Whole),
        ] {
            assert_eq!(Fit::usual(photo, panel), fit, "{photo:?}");
            assert!(!Fit::is_idle(photo, panel), "{photo:?}");
        }
        assert_eq!(Fit::usual((1200, 1600), (480, 800)), Fit::Fill);
        assert_eq!(Fit::loss((1600, 1200), panel), 20);
        assert_eq!(Fit::loss((1242, 1608), panel), 54);
        for photo in [(800, 480), (1000, 601), (1500, 899)] {
            assert_eq!(Fit::usual(photo, panel), Fit::Fill);
            assert!(Fit::is_idle(photo, panel), "{photo:?}");
        }
    }

    #[test]
    fn a_choice_for_a_photo_is_found() {
        let state = json!({ "fits": { "1.png": "whole", "2.png": "fill", "3.png": 5 } });
        let state = state.as_object().unwrap();
        assert_eq!(Fit::chosen(state, "1.png"), Some(Fit::Whole));
        assert_eq!(Fit::chosen(state, "2.png"), Some(Fit::Fill));
        for photo in ["3.png", "4.png"] {
            assert_eq!(Fit::chosen(state, photo), None);
        }
        let strange = json!({ "fits": "whole" });
        assert_eq!(Fit::chosen(strange.as_object().unwrap(), "1.png"), None);
        assert_eq!(Fit::chosen(&Map::new(), "1.png"), None);
    }

    fn by_hand(x: f64, y: f64, size: f64) -> Fit {
        Fit::Hand { x, y, size }
    }

    #[test]
    fn a_place_by_hand_is_kept_beside_the_older_choices() {
        let state = json!({ "fits": {
            "1.png": "whole",
            "2.png": { "hand": { "x": 0.25, "y": 1, "size": 1.5 } },
            "3.png": { "hand": { "x": 1.01, "y": 0.5, "size": 1 } },
            "4.png": { "hand": { "x": 0.5, "y": 0.5 } },
        } });
        let state = state.as_object().unwrap();
        assert_eq!(Fit::chosen(state, "1.png"), Some(Fit::Whole));
        assert_eq!(Fit::chosen(state, "2.png"), Some(by_hand(0.25, 1.0, 1.5)));
        assert_eq!(Fit::chosen(state, "3.png"), None);
        assert_eq!(Fit::chosen(state, "4.png"), None);
    }

    #[test]
    fn only_a_real_place_is_sound() {
        for place in [by_hand(0.0, 1.0, 0.001), by_hand(1.0, 0.0, 1e9), Fit::Whole] {
            assert!(place.is_sound(), "{place:?}");
        }
        let (nan, endless) = (f64::NAN, f64::INFINITY);
        for wrong in [nan, endless, -endless, -0.001, 1.001] {
            assert!(!by_hand(wrong, 0.5, 1.0).is_sound(), "x {wrong}");
            assert!(!by_hand(0.5, wrong, 1.0).is_sound(), "y {wrong}");
        }
        for wrong in [nan, endless, 0.0, -1.0] {
            assert!(!by_hand(0.5, 0.5, wrong).is_sound(), "size {wrong}");
        }
    }

    #[test]
    fn a_photo_lies_where_its_choice_says() {
        let panel = (800, 480);
        for (photo, fit, expected) in [
            ((600, 400), Fit::Fill, [0.0, -26.667, 800.0, 533.333]),
            ((600, 400), Fit::Whole, [40.0, 0.0, 720.0, 480.0]),
            ((300, 400), Fit::Whole, [220.0, 0.0, 360.0, 480.0]),
            // Twice as large, its left upper corner in that of the panel.
            (
                (1600, 960),
                by_hand(0.0, 0.0, 2.0),
                [0.0, 0.0, 1600.0, 960.0],
            ),
            (
                (1600, 960),
                by_hand(0.4, 0.7, 2.0),
                [-240.0, -432.0, 1600.0, 960.0],
            ),
            // Narrower than the panel: it stays in the middle there.
            (
                (600, 400),
                by_hand(0.1, 0.5, 0.95),
                [20.0, -13.333, 760.0, 506.667],
            ),
            // Not smaller than whole, and a dot of the photo at most 1.5 of the panel.
            (
                (600, 400),
                by_hand(0.1, 0.1, 0.1),
                [40.0, 0.0, 720.0, 480.0],
            ),
            (
                (1600, 960),
                by_hand(1.0, 1.0, 9.0),
                [-1600.0, -960.0, 2400.0, 1440.0],
            ),
            // One that is small already fills the panel, but gets no larger.
            ((400, 240), by_hand(1.0, 1.0, 9.0), [0.0, 0.0, 800.0, 480.0]),
        ] {
            let frame = fit.frame(photo, panel);
            let found = [frame.left, frame.top, frame.width, frame.height];
            let is_close = found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.001);
            assert!(is_close, "{photo:?} {fit:?}: {found:?}");
        }
    }
}
