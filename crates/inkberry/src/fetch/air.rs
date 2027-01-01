//! Turns the forecasts of Open-Meteo for the air into shared data.

use std::collections::BTreeMap;
use std::fmt::Display;

use inkberry_core::data::{Air, AirDay, AirHour, Place, Pollen};
use inkberry_core::manifest::Format;
use jiff::civil::Date;
use jiff::tz::Offset;
use serde::Deserialize;

use super::open_meteo::{instant, same_length};
use super::{FetchRequest, LARGEST, Site, escape_all};

/// The levels of an index, each with the last number that belongs to it; none lies above the last.
type Scale = [(f64, &'static str); 6];

/// That of the European Environment Agency, with the limits of Open-Meteo.
const EUROPEAN: Scale = [
    (20.0, "good"),
    (40.0, "fair"),
    (60.0, "moderate"),
    (80.0, "poor"),
    (100.0, "very_poor"),
    (f64::INFINITY, "extremely_poor"),
];
/// That of the EPA in the USA.
const AMERICAN: Scale = [
    (50.0, "good"),
    (100.0, "moderate"),
    (150.0, "sensitive"),
    (200.0, "unhealthy"),
    (300.0, "very_unhealthy"),
    (f64::INFINITY, "hazardous"),
];
/// From how many grains in a cubic metre the European Environment Agency calls it moderate and high.
const POLLEN: [(&str, f64, f64); 6] = [
    ("alder", 10.0, 100.0),
    ("birch", 10.0, 100.0),
    ("grass", 3.0, 50.0),
    ("mugwort", 10.0, 100.0),
    ("olive", 10.0, 100.0),
    ("ragweed", 3.0, 50.0),
];
/// What counts as Europe although the names of its time zones do not say so.
const EUROPEAN_TOO: [&str; 9] = [
    "Africa/Ceuta",
    "Arctic/Longyearbyen",
    "Asia/Famagusta",
    "Asia/Nicosia",
    "Atlantic/Azores",
    "Atlantic/Canary",
    "Atlantic/Faroe",
    "Atlantic/Madeira",
    "Atlantic/Reykjavik",
];

fn is_european(place: &Place) -> bool {
    let zone = place.time_zone.as_str();
    zone.starts_with("Europe/") || EUROPEAN_TOO.contains(&zone)
}

/// Asks for three days by the hour, with the index that is usual at the place.
pub fn request(place: &Place) -> FetchRequest {
    let index = match is_european(place) {
        true => "european_aqi",
        false => "us_aqi",
    };
    let url = format!(
        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={}&longitude={}\
        &timezone={}&timeformat=unixtime&hourly={index},pm2_5,pm10,ozone,nitrogen_dioxide,\
        alder_pollen,birch_pollen,grass_pollen,mugwort_pollen,olive_pollen,ragweed_pollen\
        &forecast_days=3",
        place.latitude,
        place.longitude,
        escape_all(&place.time_zone)
    );
    FetchRequest {
        sites: vec![Site::of(&url).expect("only its query varies, and that is escaped")],
        url,
        at_home: Vec::new(),
        format: Format::Json,
        largest: LARGEST,
    }
}

#[derive(Deserialize)]
struct Reply {
    utc_offset_seconds: i32,
    hourly: Hourly,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<Option<i64>>,
    #[serde(alias = "european_aqi", alias = "us_aqi")]
    index: Vec<Option<f64>>,
    pm2_5: Vec<Option<f64>>,
    pm10: Vec<Option<f64>>,
    ozone: Vec<Option<f64>>,
    nitrogen_dioxide: Vec<Option<f64>>,
    /// The pollen, by names like `birch_pollen`.
    #[serde(flatten)]
    others: BTreeMap<String, Vec<Option<f64>>>,
}

/// Leaves out hours without an index.
pub fn read(json: &[u8], place: &Place) -> Result<Air, String> {
    let reply: Reply = serde_json::from_slice(json).map_err(wrong)?;
    let offset = Offset::from_seconds(reply.utc_offset_seconds).map_err(wrong)?;
    let scale = match is_european(place) {
        true => EUROPEAN,
        false => AMERICAN,
    };
    let Hourly {
        time,
        index,
        pm2_5,
        pm10,
        ozone,
        nitrogen_dioxide,
        others,
    } = reply.hourly;
    let lists = [&index, &pm2_5, &pm10, &ozone, &nitrogen_dioxide].into_iter();
    let lengths: Vec<_> = lists.chain(others.values()).map(Vec::len).collect();
    same_length(time.len(), &lengths)?;

    let hour = |at: usize| {
        let index = index[at]?.round();
        let level = scale.iter().position(|(most, _)| index <= *most)?;
        Some(AirHour {
            time: instant(time[at])?,
            index,
            level: level + 1,
            word: scale[level].1.to_owned(),
            pm2_5: pm2_5[at],
            pm10: pm10[at],
            ozone: ozone[at],
            nitrogen_dioxide: nitrogen_dioxide[at],
        })
    };
    let mut days: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
    for (at, time) in time.iter().enumerate() {
        if let Some(time) = instant(*time) {
            days.entry(offset.to_datetime(time).date())
                .or_default()
                .push(at);
        }
    }
    let days = days.into_iter().map(|(date, hours)| AirDay {
        date,
        pollen: pollen(&others, &hours),
    });
    Ok(Air {
        credit: "Open-Meteo.com, CAMS ENSEMBLE".to_owned(),
        levels: scale.len(),
        hours: (0..time.len()).filter_map(hour).collect(),
        days: days.collect(),
    })
}

/// That of these hours, the worst first.
fn pollen(lists: &BTreeMap<String, Vec<Option<f64>>>, hours: &[usize]) -> Option<Vec<Pollen>> {
    let most = |kind: &str| {
        let list = lists.get(&format!("{kind}_pollen"))?;
        let numbers = hours.iter().filter_map(|&at| list[at]);
        numbers.reduce(f64::max)
    };
    let known = POLLEN
        .iter()
        .filter_map(|limits| Some((most(limits.0)?, limits)));
    let known: Vec<_> = known.collect();
    if known.is_empty() {
        return None;
    }
    // The word goes first, and then how near it is to what is high.
    let strength = |&(grains, &(_, moderate, high)): &(f64, &(&str, f64, f64))| {
        let limits = [moderate, high].into_iter();
        let passed = limits.filter(|limit| grains >= *limit).count();
        passed as f64 * 1e6 + grains / high
    };
    let mut there: Vec<_> = known.into_iter().filter(|its| its.0 >= 1.0).collect();
    there.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let there = there.into_iter().map(|(grains, &(kind, moderate, high))| {
        let word = match grains {
            _ if grains >= high => "high",
            _ if grains >= moderate => "moderate",
            _ => "low",
        };
        Pollen {
            kind: kind.to_owned(),
            grains,
            word: word.to_owned(),
        }
    });
    Some(there.collect())
}

fn wrong(reason: impl Display) -> String {
    format!("not a forecast for the air: {reason}")
}
