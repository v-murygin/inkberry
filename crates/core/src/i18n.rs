//! Texts, dates, numbers and units in the chosen language.

use icu_locale_core::LanguageIdentifier;
use icu_plurals::{PluralCategory, PluralRules};
use jiff::Timestamp;
use jiff::civil::{Date, Time, Weekday};
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Map;
use crate::data::Place;

mod events;
mod sky;

pub use sky::{moon, sky_icon};

const MILES_PER_KM: f64 = 0.621371;
/// For a text without placeholders.
const NONE: [(&str, String); 0] = [];

/// What the user chose for language, place and units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Locale {
    pub lang: String,
    /// Like "DE".
    pub region: Option<String>,
    pub time_zone: String,
    pub imperial: bool,
    /// Whether the clock counts to 12, with words like "AM" and "PM".
    pub twelve_hours: bool,
    pub place: Option<Place>,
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
    /// Takes pairs of language and JSON. A text comes from the first of them that has it.
    pub fn new(layers: &[(String, String)]) -> Result<Texts, String> {
        let layers = layers
            .iter()
            .map(|(lang, json)| Layer::new(lang, json))
            .collect::<Result<_, _>>()?;
        Ok(Texts { layers })
    }

    /// The text for a key like `weekdays.1`. A whole number named `count` chooses the plural form;
    /// without one it is `other`, which is also that of fractions.
    pub fn get(&self, key: &str, vars: &Map) -> Option<String> {
        let count = vars.get("count").and_then(Value::as_i64);
        let text = self
            .layers
            .iter()
            .find_map(|layer| layer.find(key, count))?;
        Some(fill(text, vars))
    }

    /// "18:30" or "6:30 PM", and "6 PM" at the full hour, which is as wide as "18:00". No line
    /// breaks in it.
    pub fn clock(&self, time: Time, twelve_hours: bool) -> String {
        let (hour, minute) = (time.hour(), format!("{:02}", time.minute()));
        if !twelve_hours {
            return format!("{hour:02}:{minute}");
        }
        let period = if hour < 12 { "am" } else { "pm" };
        let period = self.get(&format!("periods.{period}"), &Map::new());
        let key = if time.minute() == 0 {
            "hour_12"
        } else {
            "time_12"
        };
        let vars = [
            ("hour", ((hour + 11) % 12 + 1).to_string()),
            ("minute", minute),
            ("period", period.unwrap_or_default()),
        ];
        let vars = vars.map(|(name, value)| (name.to_owned(), value.into()));
        self.get(key, &Map::from_iter(vars)).unwrap_or_default()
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
            .or_else(|| self.text(&format!("{key}_other")))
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

/// The plural forms that a file of texts lacks although it has the form `other`, by key: "weeks"
/// lacks "few" and "many". `other` takes their place.
pub fn missing_forms(lang: &str, json: &str) -> Result<Vec<(String, Vec<&'static str>)>, String> {
    let layer = Layer::new(lang, json)?;
    let forms: Vec<_> = layer.plurals.categories().map(suffix).collect();
    let mut missing = Vec::new();
    let mut open = vec![(String::new(), &layer.texts)];
    while let Some((path, texts)) = open.pop() {
        for (key, value) in texts {
            if let Value::Object(inner) = value {
                open.push((format!("{path}{key}."), inner));
            } else if let Some(stem) = key.strip_suffix("_other") {
                let is_missing = |form: &&str| !texts.contains_key(&format!("{stem}_{form}"));
                let lacks: Vec<_> = forms.iter().copied().filter(is_missing).collect();
                if !lacks.is_empty() {
                    missing.push((format!("{path}{stem}"), lacks));
                }
            }
        }
    }
    Ok(missing)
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

/// In capitals. Turkish has an i with a dot and one without, each in both sizes.
pub fn upper(text: &str, lang: &str) -> String {
    match has_dotless_i(lang) {
        true => text.replace('i', "İ").to_uppercase(),
        false => text.to_uppercase(),
    }
}

/// In small letters.
pub fn lower(text: &str, lang: &str) -> String {
    match has_dotless_i(lang) {
        true => text.replace('İ', "i").replace('I', "ı").to_lowercase(),
        false => text.to_lowercase(),
    }
}

/// The key by which names are sorted: whether in capitals or not, and a letter with an accent beside
/// the same one without. That is not the order of a dictionary in every language, and Chinese is in
/// that of Unicode: more would need the tables of a collation.
pub fn by_letters(name: &str, lang: &str) -> (String, String) {
    let lower = lower(name, lang);
    let plain = lower.chars().map(|letter| match letter {
        'à'..='å' | 'ą' => 'a',
        'ç' | 'ć' => 'c',
        'è'..='ë' | 'ę' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' => 'n',
        'ò'..='ö' => 'o',
        'ś' | 'ş' => 's',
        'ù'..='ü' => 'u',
        'ź' | 'ż' => 'z',
        'ё' => 'е',
        letter => letter,
    });
    (plain.collect(), lower)
}

fn has_dotless_i(lang: &str) -> bool {
    lang == "tr" || lang.starts_with("tr-")
}

/// The day on which a week begins, from the week data of CLDR 49. Monday if the region, a code like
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
    twelve_hours: bool,
}

impl Formats {
    /// Takes the program's own texts and those of `locales/cldr/`, in the same order as
    /// [`Texts::new`].
    pub fn new(layers: &[(String, String)], locale: &Locale) -> Result<Formats, String> {
        Ok(Formats {
            texts: Texts::new(layers)?,
            zone: zone(&locale.time_zone)?,
            imperial: locale.imperial,
            twelve_hours: locale.twelve_hours,
        })
    }

    /// The date in the locale's time zone.
    pub fn local_date(&self, at: Timestamp) -> Date {
        self.zone.to_datetime(at).date()
    }

    /// The time of day in the locale's time zone.
    pub fn time(&self, at: Timestamp) -> String {
        self.clock(self.zone.to_datetime(at).time())
    }

    /// See [`Texts::clock`].
    pub fn clock(&self, time: Time) -> String {
        self.texts.clock(time, self.twelve_hours)
    }

    pub fn full_date(&self, date: Date) -> String {
        self.date(date, self.weekday_long(date))
    }

    /// The full date with the short name of the day.
    pub fn short_date(&self, date: Date) -> String {
        self.date(date, self.weekday_dated(date))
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

    /// The day with the name of the month.
    pub fn long_date(&self, date: Date) -> String {
        self.text(
            "date_long",
            [("day", date.day().to_string()), ("month", self.month(date))],
        )
    }

    /// Like `long_date`, for a day of another year.
    pub fn date_with_year(&self, date: Date) -> String {
        self.text(
            "date_year",
            [
                ("day", date.day().to_string()),
                ("month", self.month(date)),
                ("year", date.year().to_string()),
            ],
        )
    }

    /// The day of the week and of the month, for a day that is near.
    pub fn weekday_day(&self, date: Date) -> String {
        self.text(
            "weekday_day",
            [
                ("weekday", self.weekday_dated(date)),
                ("day", date.day().to_string()),
            ],
        )
    }

    /// Like `weekday_day`, with the short name of the month.
    pub fn weekday_day_month(&self, date: Date) -> String {
        self.text(
            "weekday_day_month",
            [
                ("weekday", self.weekday_dated(date)),
                ("day", date.day().to_string()),
                ("month", self.month_short(date)),
            ],
        )
    }

    /// Some languages write its short name in another way beside a day of the month.
    fn weekday_dated(&self, date: Date) -> String {
        let weekday = date.weekday().to_monday_one_offset();
        self.text(&format!("weekdays_dated.{weekday}"), NONE)
    }

    pub fn weekday_long(&self, date: Date) -> String {
        let weekday = date.weekday().to_monday_one_offset();
        self.text(&format!("weekdays.{weekday}"), NONE)
    }

    /// The name of the month as it stands after the day.
    pub fn month(&self, date: Date) -> String {
        self.text(&format!("months.{}", date.month()), NONE)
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
                    self.text(&format!("months_alone.{}", date.month()), NONE),
                ),
                ("year", date.year().to_string()),
            ],
        )
    }

    fn month_short(&self, date: Date) -> String {
        self.text(&format!("months_short.{}", date.month()), NONE)
    }

    /// The mark of old data: when they were fetched, with the date.
    pub fn data_from(&self, at: Timestamp) -> String {
        let date = self.day_month(self.local_date(at));
        self.text("data_from", [("date", date), ("time", self.time(at))])
    }

    /// The short name of the day, where it stands alone.
    pub fn weekday(&self, date: Date) -> String {
        let weekday = date.weekday().to_monday_one_offset();
        self.text(&format!("weekdays_short.{weekday}"), NONE)
    }

    pub fn number(&self, value: f64, digits: usize) -> String {
        // `format!` alone would round a half to the even neighbour.
        let scale = 10_f64.powi(digits as i32);
        let rounded = (value * scale).round() / scale;
        let sign = if rounded < 0.0 { "\u{2212}" } else { "" };
        let decimal = self.text("decimal", NONE);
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

    /// `unit` is `kmh`, `mph`, `ms`, or `units` for the one that goes with the degrees. None: any
    /// other.
    pub fn speed(&self, kmh: f64, unit: &str) -> Option<String> {
        let unit = match unit {
            "units" if self.imperial => "mph",
            "units" => "kmh",
            unit => unit,
        };
        let (key, value) = match unit {
            "kmh" => ("speed_metric", kmh),
            "mph" => ("speed_imperial", kmh * MILES_PER_KM),
            "ms" => ("speed_ms", kmh / 3.6),
            _ => return None,
        };
        Some(self.measure(key, value, 0))
    }

    /// What has fallen, from millimetres.
    pub fn rain(&self, mm: f64) -> String {
        match self.imperial {
            true => match mm / 25.4 {
                inches @ 0.005..0.995 => self.measure("rain_imperial", inches, 2),
                inches @ 0.995.. => self.measure("rain_imperial", inches, 1),
                _ => self.measure("rain_imperial", 0.0, 0),
            },
            false if (0.05..0.95).contains(&mm) => self.measure("rain_metric", mm, 1),
            false => self.measure("rain_metric", mm, 0),
        }
    }

    pub fn distance(&self, km: f64) -> String {
        let (key, value) = match self.imperial {
            true => ("distance_imperial", km * MILES_PER_KM),
            false => ("distance_metric", km),
        };
        self.measure(key, value, if value < 9.95 { 1 } else { 0 })
    }

    pub fn pressure(&self, hpa: f64) -> String {
        match self.imperial {
            true => self.measure("pressure_imperial", hpa / 33.8639, 2),
            false => self.measure("pressure_metric", hpa, 0),
        }
    }

    fn measure(&self, key: &str, value: f64, digits: usize) -> String {
        // Polish has a word for miles in each of its plural forms.
        let count = (digits == 0).then(|| value.round() as i64);
        let vars = [
            ("value", self.number(value, digits).into()),
            ("count", Value::from(count)),
        ];
        self.text(key, vars)
    }

    /// The nearest of 8 directions; 0° is north, 90° is east.
    pub fn compass(&self, degrees: f64) -> String {
        let direction = (degrees / 45.0).round().rem_euclid(8.0) as u8;
        self.text(&format!("compass.{direction}"), NONE)
    }

    /// The items side by side, like "Rain, snow, fog".
    pub fn list(&self, items: &[String]) -> String {
        items.join(&self.text("list", NONE))
    }

    /// The items as part of a sentence, like "rain, snow and fog".
    pub fn list_with_and(&self, items: &[String]) -> String {
        match items {
            [first @ .., last] if !first.is_empty() => {
                format!("{}{}{last}", self.list(first), self.text("list_end", NONE))
            }
            _ => self.list(items),
        }
    }

    fn text<const N: usize>(&self, key: &str, vars: [(&str, impl Into<Value>); N]) -> String {
        let vars = vars
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.into()))
            .collect();
        self.texts.get(key, &vars).unwrap_or_else(|| key.to_owned())
    }
}
