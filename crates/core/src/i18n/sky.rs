//! What the sky does, in words.

use std::iter;

use jiff::Timestamp;

use super::{Formats, NONE};
use crate::data::Weather;

/// The key of its text, the icon by day, the icon by night, the WMO weather codes.
const SKIES: [(&str, &str, &str, &[u8]); 11] = [
    ("clear", "sun", "moon", &[0]),
    ("mostly_clear", "sun", "moon", &[1]),
    ("partly_cloudy", "partly", "partly-night", &[2]),
    ("overcast", "cloud", "cloud", &[3]),
    ("fog", "fog", "fog", &[45, 48]),
    ("drizzle", "rain", "rain", &[51, 53, 55]),
    ("freezing_rain", "rain", "rain", &[56, 57, 66, 67]),
    ("rain", "rain", "rain", &[61, 63, 65]),
    ("showers", "rain", "rain", &[80, 81, 82]),
    ("snow", "snow", "snow", &[71, 73, 75, 77, 85, 86]),
    ("thunderstorm", "storm", "storm", &[95, 96, 97, 98, 99]),
];

fn find(code: u8) -> (&'static str, &'static str, &'static str) {
    let sky = SKIES.iter().find(|(.., codes)| codes.contains(&code));
    sky.map_or(("unknown", "cloud", "cloud"), |&(key, day, night, _)| {
        (key, day, night)
    })
}

/// The icon for a WMO weather code.
pub fn sky_icon(code: u8, is_day: bool) -> &'static str {
    let (_, day, night) = find(code);
    if is_day { day } else { night }
}

/// A word for the wind, and from how many km/h on. The limits are those of the scale of Beaufort.
const WINDS: [(f64, &str); 7] = [
    (89.0, "storm"),
    (62.0, "gale"),
    (39.0, "strong"),
    (29.0, "fresh"),
    (20.0, "moderate"),
    (1.0, "light"),
    (0.0, "calm"),
];
/// The same for the UV index, as the World Health Organization names it.
const UV: [(f64, &str); 5] = [
    (11.0, "extreme"),
    (8.0, "very_high"),
    (6.0, "high"),
    (3.0, "moderate"),
    (0.0, "low"),
];

fn word(scale: &[(f64, &'static str)], value: f64) -> &'static str {
    let reached = scale.iter().find(|(from, _)| value.round() >= *from);
    reached.or(scale.last()).map_or("", |(_, word)| word)
}

/// How much of the moon is lit, from 0 to 1, and whether it grows.
pub fn moon(now: Timestamp) -> (f64, bool) {
    // Jean Meeus, "Astronomical Algorithms", chapter 48: the angles in degrees.
    let centuries = (now.as_second() - 946_728_000) as f64 / (36_525.0 * 86_400.0);
    let from_sun = 297.850 + 445_267.111_4 * centuries;
    let of_sun = 357.529 + 35_999.050_3 * centuries;
    let of_moon = 134.963 + 477_198.867_5 * centuries;
    let sin = |angle: f64| angle.to_radians().sin();
    let angle = from_sun + 6.289 * sin(of_moon) - 2.100 * sin(of_sun)
        + 1.274 * sin(2.0 * from_sun - of_moon)
        + 0.658 * sin(2.0 * from_sun);
    ((1.0 - angle.to_radians().cos()) / 2.0, sin(angle) > 0.0)
}

/// Hours in a row in which something falls.
struct Spell {
    start: Timestamp,
    /// The first dry hour, if the forecast goes so far.
    end: Option<Timestamp>,
    codes: Vec<u8>,
}

impl Formats {
    /// The icon that goes with [`Formats::headline`]: of what falls today, otherwise of the present
    /// sky.
    pub fn icon_today(&self, weather: &Weather, now: Timestamp) -> &'static str {
        let spells = self.spells_today(weather, now);
        let codes: Vec<_> = spells.iter().flat_map(|spell| &spell.codes).collect();
        if codes.is_empty() {
            return sky_icon(weather.now.code, weather.now.is_day);
        }
        match kind(&codes) {
            "thunderstorm" => "storm",
            "snow" => "snow",
            _ => "rain",
        }
    }

    /// The name of a WMO weather code.
    pub fn sky(&self, code: u8) -> String {
        self.text(&format!("sky.{}", find(code).0), NONE)
    }

    /// The wind in words: "Fresh wind".
    pub fn wind_word(&self, kmh: f64) -> String {
        self.text(&format!("wind.{}", word(&WINDS, kmh)), NONE)
    }

    /// What a UV index means: "very high".
    pub fn uv_word(&self, uv: f64) -> String {
        self.text(&format!("uv.{}", word(&UV, uv)), NONE)
    }

    /// Says when it rains or snows today, from `now` on. Without a forecast for the next hours it
    /// names the present sky.
    pub fn headline(&self, weather: &Weather, now: Timestamp) -> String {
        if !weather.hours.iter().any(|hour| hour.time > now) {
            return self.sky(weather.now.code);
        }
        let spells = self.spells_today(weather, now);
        let (Some(first), Some(last)) = (spells.first(), spells.last()) else {
            let is_frosty = weather.days.first().is_some_and(|day| day.high <= 0.0);
            let key = if is_frosty { "dry_in_frost" } else { "dry" };
            return self.text(&format!("headline.{key}"), NONE);
        };
        let today = self.local_date(now);

        let codes: Vec<_> = spells.iter().flat_map(|spell| &spell.codes).collect();
        let what = self.text(&format!("headline.{}", kind(&codes)), NONE);
        let is_past_today = last.end.is_none_or(|end| self.local_date(end) > today);
        let is_morning = self.zone.to_datetime(now).hour() < 12;
        let when = match (first.start == now, last.end) {
            (true, None) => "all_day",
            (true, Some(_)) if is_past_today && is_morning => "all_day",
            (true, Some(_)) => "until",
            (false, None) => "from",
            (false, Some(_)) => "from_to",
        };
        let often = if spells.len() > 1 { "_at_times" } else { "" };
        self.text(
            &format!("headline.{when}{often}"),
            [
                ("what", what),
                ("from", self.time(first.start)),
                (
                    "to",
                    last.end.map_or_else(String::new, |end| self.time(end)),
                ),
            ],
        )
    }

    /// The lowest temperature of the coming night, up to eight in the morning. None before sunset,
    /// when the high of the day still counts.
    pub fn low_tonight(&self, weather: &Weather, now: Timestamp) -> Option<f64> {
        let sunset = weather.days.first()?.sunset?;
        if now < sunset {
            return None;
        }
        let morning = self.local_date(now).tomorrow().ok()?.at(8, 0, 0, 0);
        let hours = weather.hours.iter().filter(|hour| hour.time > now);
        let tonight = hours.filter(|hour| self.zone.to_datetime(hour.time) <= morning);
        tonight.map(|hour| hour.temperature).reduce(f64::min)
    }

    /// The spells that begin before midnight. Only the codes count, never the chance of rain, so
    /// that the words agree with the icons.
    fn spells_today(&self, weather: &Weather, now: Timestamp) -> Vec<Spell> {
        let ahead = weather.hours.iter().filter(|hour| hour.time > now);
        let ahead = ahead.map(|hour| (hour.time, hour.code));
        let mut spells: Vec<Spell> = Vec::new();
        for (time, code) in iter::once((now, weather.now.code)).chain(ahead) {
            let open = spells.last_mut().filter(|spell| spell.end.is_none());
            match (open, code > 50) {
                (Some(spell), true) => spell.codes.push(code),
                (Some(spell), false) => spell.end = Some(time),
                (None, true) => spells.push(Spell {
                    start: time,
                    end: None,
                    codes: vec![code],
                }),
                (None, false) => {}
            }
        }
        let today = self.local_date(now);
        spells.retain(|spell| self.local_date(spell.start) == today);
        spells
    }
}

/// What is dangerous names the whole.
fn kind(codes: &[&u8]) -> &'static str {
    let has = |key| codes.iter().any(|&&code| find(code).0 == key);
    let rains = has("drizzle") || has("rain") || has("showers");
    match (has("thunderstorm"), has("freezing_rain"), has("snow")) {
        (true, ..) => "thunderstorm",
        (_, true, _) => "freezing_rain",
        (_, _, true) if rains => "rain_and_snow",
        (_, _, true) => "snow",
        _ => "rain",
    }
}
