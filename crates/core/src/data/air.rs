//! The quality of the air and its pollen.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// A forecast by the index that is usual at the place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Air {
    /// The names of the providers, which every page with their data must show.
    pub credit: String,
    /// How many levels the index has.
    pub levels: usize,
    pub hours: Vec<AirHour>,
    pub days: Vec<AirDay>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirHour {
    pub time: Timestamp,
    /// The higher, the worse.
    pub index: f64,
    /// 1 is the best.
    pub level: usize,
    /// The level as a key, like `very_poor`.
    pub word: String,
    /// In micrograms per cubic metre, like those below.
    pub pm2_5: Option<f64>,
    pub pm10: Option<f64>,
    pub ozone: Option<f64>,
    pub nitrogen_dioxide: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirDay {
    pub date: Date,
    /// What is in the air, the worst first. None: nothing is known there, as outside Europe.
    pub pollen: Option<Vec<Pollen>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pollen {
    /// Like `birch`.
    pub kind: String,
    /// The most in an hour of the day, in a cubic metre.
    pub grains: f64,
    /// `low`, `moderate` or `high`.
    pub word: String,
}

impl Air {
    /// Leaves out what is over at `now`.
    pub fn cut(mut self, now: Timestamp, zone: &TimeZone) -> Air {
        self.hours
            .retain(|hour| now.duration_since(hour.time) < SignedDuration::from_hours(1));
        let today = zone.to_datetime(now).date();
        self.days.retain(|day| day.date >= today);
        self
    }
}
