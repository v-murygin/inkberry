//! Texts, dates, numbers and units in the chosen language.

use icu_locale_core::LanguageIdentifier;
use icu_plurals::{PluralCategory, PluralRules};
use jiff::Timestamp;
use jiff::civil::{Date, Weekday};
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Map;

mod events;
mod sky;

pub use sky::sky_icon;

const MILES_PER_KM: f64 = 0.621371;

/// What the user chose for language, place and units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locale {
    pub lang: String,
    /// Like "DE".
    pub region: Option<String>,
    pub time_zone: String,
    pub imperial: bool,
}

/// Texts of one plugin or of the program, in i18next v4 style.
pub struct Texts {
    layers: Vec<Layer>,
}

struct Layer {
    plurals: PluralRules,
    texts: Map,
}

impl Texts {
    /// Takes pairs of language and JSON: the chosen language first, English last.
    pub fn new(layers: &[(String, String)]) -> Result<Texts, String> {
        let layers = layers
            .iter()
            .map(|(lang, json)| Layer::new(lang, json))
            .collect::<Result<_, _>>()?;
        Ok(Texts { layers })
    }

    /// The text for a key like `weekdays.1`. A whole number named `count` chooses the plural form.
    pub fn get(&self, key: &str, vars: &Map) -> Option<String> {
        let count = vars.get("count").and_then(Value::as_i64);
        let text = self
            .layers
            .iter()
            .find_map(|layer| layer.find(key, count))?;
        Some(fill(text, vars))
    }
}

impl Layer {
    fn new(lang: &str, json: &str) -> Result<Layer, String> {
        let id: LanguageIdentifier = lang
            .parse()
            .map_err(|error| format!("language `{lang}`: {error}"))?;
        let plurals = PluralRules::try_new_cardinal(id.into())
            .map_err(|error| format!("plural forms of `{lang}`: {error}"))?;
        let texts =
            serde_json::from_str(json).map_err(|error| format!("texts of `{lang}`: {error}"))?;
        Ok(Layer { plurals, texts })
    }

    fn find(&self, key: &str, count: Option<i64>) -> Option<&str> {
        count
            .and_then(|count| {
                let form = suffix(self.plurals.category_for(count));
                self.text(&format!("{key}_{form}"))
                    .or_else(|| self.text(&format!("{key}_other")))
            })
            .or_else(|| self.text(key))
    }

    fn text(&self, key: &str) -> Option<&str> {
        let mut names = key.split('.');
        let first = self.texts.get(names.next()?)?;
        names
            .try_fold(first, |value, name| value.get(name))?
            .as_str()
    }
}

fn suffix(category: PluralCategory) -> &'static str {
    match category {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

/// Replaces every `{{name}}` that has a value.
fn fill(text: &str, vars: &Map) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let Some((name, tail)) = after.split_once("}}") else {
            break;
        };
        filled.push_str(before);
        match vars.get(name.trim()) {
            Some(Value::String(value)) => filled.push_str(value),
            Some(value) => filled.push_str(&value.to_string()),
            None => filled.extend(["{{", name, "}}"]),
        }
        rest = tail;
    }
    filled + rest
}

/// The time zone of this name, from the system or, if it does not know it, from `jiff`'s own list.
pub fn zone(name: &str) -> Result<TimeZone, String> {
    TimeZone::get(name)
        .or_else(|error| TimeZoneDatabase::bundled().get(name).map_err(|_| error))
        .map_err(|error| format!("time zone `{name}`: {error}"))
}

/// The day on which a week begins, from the week data of CLDR 48. Monday if the region, a code like
/// "DE", is unknown.
pub fn first_weekday(region: Option<&str>) -> Weekday {
    match region.unwrap_or_default() {
        "MV" => Weekday::Friday,
        "AF" | "BH" | "DJ" | "DZ" | "EG" | "IQ" | "IR" | "JO" | "KW" | "LY" | "OM" | "QA"
        | "SD" | "SY" => Weekday::Saturday,
        "AG" | "AS" | "BD" | "BR" | "BS" | "BT" | "BW" | "BZ" | "CA" | "CO" | "DM" | "DO"
        | "ET" | "GT" | "GU" | "HK" | "HN" | "ID" | "IL" | "IN" | "IS" | "JM" | "JP" | "KE"
        | "KH" | "KR" | "LA" | "MH" | "MM" | "MO" | "MT" | "MX" | "MZ" | "NI" | "NP" | "PA"
        | "PE" | "PH" | "PK" | "PR" | "PT" | "PY" | "SA" | "SG" | "SV" | "TH" | "TT" | "TW"
        | "UM" | "US" | "VE" | "VI" | "WS" | "YE" | "ZA" | "ZW" => Weekday::Sunday,
        _ => Weekday::Monday,
    }
}

/// Dates, numbers and units in one language.
pub struct Formats {
    texts: Texts,
    zone: TimeZone,
    imperial: bool,
}

impl Formats {
    /// Takes the program's own texts, in the same order as [`Texts::new`].
    pub fn new(layers: &[(String, String)], locale: &Locale) -> Result<Formats, String> {
        Ok(Formats {
            texts: Texts::new(layers)?,
            zone: zone(&locale.time_zone)?,
            imperial: locale.imperial,
        })
    }

    /// The date in the locale's time zone.
    pub fn local_date(&self, at: Timestamp) -> Date {
        self.zone.to_datetime(at).date()
    }

    /// The time of day in the locale's time zone, in 24 hours.
    pub fn time(&self, at: Timestamp) -> String {
        let local = self.zone.to_datetime(at);
        format!("{:02}:{:02}", local.hour(), local.minute())
    }

    pub fn full_date(&self, date: Date) -> String {
        self.date(date, self.weekday_long(date))
    }

    /// The full date with the short name of the day.
    pub fn short_date(&self, date: Date) -> String {
        self.date(date, self.weekday(date))
    }

    fn date(&self, date: Date, weekday: String) -> String {
        self.text(
            "date_full",
            [
                ("weekday", weekday),
                ("day", date.day().to_string()),
                ("month", self.month(date)),
            ],
        )
    }

    pub fn weekday_long(&self, date: Date) -> String {
        let weekday = date.weekday().to_monday_one_offset();
        self.text(&format!("weekdays.{weekday}"), [])
    }

    /// The name of the month as it stands after the day.
    pub fn month(&self, date: Date) -> String {
        self.text(&format!("months.{}", date.month()), [])
    }

    /// The day with the short name of the month.
    pub fn day_month(&self, date: Date) -> String {
        self.text(
            "day_month",
            [
                ("day", date.day().to_string()),
                ("month", self.month_short(date)),
            ],
        )
    }

    /// The month as a heading, with its year.
    pub fn month_year(&self, date: Date) -> String {
        self.text(
            "month_year",
            [
                (
                    "month",
                    self.text(&format!("months_alone.{}", date.month()), []),
                ),
                ("year", date.year().to_string()),
            ],
        )
    }

    fn month_short(&self, date: Date) -> String {
        self.text(&format!("months_short.{}", date.month()), [])
    }

    /// The mark of old data: when they were fetched, with the date.
    pub fn data_from(&self, at: Timestamp) -> String {
        let date = self.local_date(at);
        self.text(
            "data_from",
            [
                ("day", date.day().to_string()),
                ("month", self.month_short(date)),
                ("time", self.time(at)),
            ],
        )
    }

    /// The short name of the day.
    pub fn weekday(&self, date: Date) -> String {
        let weekday = date.weekday().to_monday_one_offset();
        self.text(&format!("weekdays_short.{weekday}"), [])
    }

    pub fn number(&self, value: f64, digits: usize) -> String {
        // `format!` alone would round a half to the even neighbour.
        let scale = 10_f64.powi(digits as i32);
        let rounded = (value * scale).round() / scale;
        let sign = if rounded < 0.0 { "\u{2212}" } else { "" };
        let decimal = self.text("decimal", []);
        let figures = format!("{:.digits$}", rounded.abs()).replace('.', &decimal);
        format!("{sign}{figures}")
    }

    pub fn degrees(&self, celsius: f64) -> String {
        let value = if self.imperial {
            celsius * 1.8 + 32.0
        } else {
            celsius
        };
        format!("{}°", self.number(value, 0))
    }

    pub fn speed(&self, kmh: f64) -> String {
        let (key, value) = if self.imperial {
            ("speed_imperial", kmh * MILES_PER_KM)
        } else {
            ("speed_metric", kmh)
        };
        self.text(key, [("value", self.number(value, 0))])
    }

    /// The nearest of 8 directions; 0° is north, 90° is east.
    pub fn compass(&self, degrees: f64) -> String {
        let direction = (degrees / 45.0).round().rem_euclid(8.0) as u8;
        self.text(&format!("compass.{direction}"), [])
    }

    fn text<const N: usize>(&self, key: &str, vars: [(&str, String); N]) -> String {
        let vars = vars
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.into()))
            .collect();
        self.texts.get(key, &vars).unwrap_or_else(|| key.to_owned())
    }
}
