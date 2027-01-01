//! Turns forecasts of Open-Meteo into shared weather.

use std::fmt::Display;

use inkberry_core::data::{Conditions, Day, Place, Weather};
use inkberry_core::manifest::Format;
use jiff::Timestamp;
use jiff::tz::Offset;
use serde::Deserialize;

use super::{FetchRequest, LARGEST, Site, escape_all};

/// Asks for the current conditions, 48 hours and 7 days in metric units.
pub fn request(place: &Place) -> FetchRequest {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&timezone={}\
        &timeformat=unixtime\
        &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,\
        wind_direction_10m,wind_gusts_10m,precipitation,weather_code,is_day,pressure_msl,\
        dew_point_2m,visibility\
        &hourly=temperature_2m,precipitation_probability,precipitation,weather_code,is_day,\
        wind_speed_10m,pressure_msl\
        &forecast_hours=48\
        &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,\
        precipitation_sum,uv_index_max,sunrise,sunset&forecast_days=7",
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
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    time: i64,
    temperature_2m: f64,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    wind_speed_10m: Option<f64>,
    wind_direction_10m: Option<f64>,
    wind_gusts_10m: Option<f64>,
    precipitation: Option<f64>,
    weather_code: u8,
    is_day: u8,
    pressure_msl: Option<f64>,
    dew_point_2m: Option<f64>,
    /// In metres.
    visibility: Option<f64>,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<Option<i64>>,
    temperature_2m: Vec<Option<f64>>,
    precipitation_probability: Vec<Option<f64>>,
    precipitation: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    is_day: Vec<Option<u8>>,
    wind_speed_10m: Vec<Option<f64>>,
    pressure_msl: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<Option<i64>>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<f64>>,
    precipitation_sum: Vec<Option<f64>>,
    uv_index_max: Vec<Option<f64>>,
    sunrise: Vec<Option<i64>>,
    sunset: Vec<Option<i64>>,
}

/// Leaves out hours and days without a value that every page needs.
pub fn read(json: &[u8], place: &Place) -> Result<Weather, String> {
    let reply: Reply = serde_json::from_slice(json).map_err(wrong)?;
    let offset = Offset::from_seconds(reply.utc_offset_seconds).map_err(wrong)?;
    let current = reply.current;
    Ok(Weather {
        place: place.name.clone(),
        credit: "Open-Meteo.com".to_owned(),
        now: Conditions {
            time: Timestamp::from_second(current.time).map_err(wrong)?,
            code: current.weather_code,
            is_day: current.is_day != 0,
            temperature: current.temperature_2m,
            feels_like: current.apparent_temperature,
            humidity: current.relative_humidity_2m,
            wind_kmh: current.wind_speed_10m,
            gusts_kmh: current.wind_gusts_10m,
            wind_from: current.wind_direction_10m,
            pressure_hpa: current.pressure_msl,
            dew_point: current.dew_point_2m,
            visibility_km: current.visibility.map(|metres| metres / 1000.0),
            rain_chance: reply
                .hourly
                .precipitation_probability
                .first()
                .copied()
                .flatten(),
            rain_mm: current.precipitation,
        },
        hours: hours(&reply.hourly)?,
        days: days(&reply.daily, offset)?,
    })
}

fn wrong(reason: impl Display) -> String {
    format!("not a forecast: {reason}")
}

fn hours(hourly: &Hourly) -> Result<Vec<Conditions>, String> {
    let count = hourly.time.len();
    same_length(
        count,
        &[
            hourly.temperature_2m.len(),
            hourly.precipitation_probability.len(),
            hourly.precipitation.len(),
            hourly.weather_code.len(),
            hourly.is_day.len(),
            hourly.wind_speed_10m.len(),
            hourly.pressure_msl.len(),
        ],
    )?;
    let hour = |at: usize| {
        Some(Conditions {
            time: instant(hourly.time[at])?,
            code: hourly.weather_code[at]?,
            is_day: hourly.is_day[at]? != 0,
            temperature: hourly.temperature_2m[at]?,
            feels_like: None,
            humidity: None,
            wind_kmh: hourly.wind_speed_10m[at],
            gusts_kmh: None,
            wind_from: None,
            pressure_hpa: hourly.pressure_msl[at],
            dew_point: None,
            visibility_km: None,
            rain_chance: hourly.precipitation_probability[at],
            rain_mm: hourly.precipitation[at],
        })
    };
    Ok((0..count).filter_map(hour).collect())
}

fn days(daily: &Daily, offset: Offset) -> Result<Vec<Day>, String> {
    let count = daily.time.len();
    same_length(
        count,
        &[
            daily.weather_code.len(),
            daily.temperature_2m_max.len(),
            daily.temperature_2m_min.len(),
            daily.precipitation_probability_max.len(),
            daily.precipitation_sum.len(),
            daily.uv_index_max.len(),
            daily.sunrise.len(),
            daily.sunset.len(),
        ],
    )?;
    let day = |at: usize| {
        // In the polar night and the polar day, the day's own start stands for the sunrise.
        let has_sunrise = daily.sunrise[at] != daily.time[at];
        let sun = |time| instant(time).filter(|_| has_sunrise);
        Some(Day {
            // Midnight at today's offset, also after a clock change.
            date: offset.to_datetime(instant(daily.time[at])?).date(),
            code: daily.weather_code[at]?,
            high: daily.temperature_2m_max[at]?,
            low: daily.temperature_2m_min[at]?,
            rain_chance: daily.precipitation_probability_max[at],
            rain_mm: daily.precipitation_sum[at],
            uv: daily.uv_index_max[at],
            sunrise: sun(daily.sunrise[at]),
            sunset: sun(daily.sunset[at]),
        })
    };
    Ok((0..count).filter_map(day).collect())
}

pub(super) fn same_length(count: usize, others: &[usize]) -> Result<(), String> {
    match others.iter().all(|&other| other == count) {
        true => Ok(()),
        false => Err(wrong("lists of different length")),
    }
}

pub(super) fn instant(seconds: Option<i64>) -> Option<Timestamp> {
    Timestamp::from_second(seconds?).ok()
}
