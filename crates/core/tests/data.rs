use inkberry_core::data::{Sample, Weather};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;

const BERLIN: &str = include_str!("../../../plugins/weather/samples/berlin.json");

/// 25 hours from 05:00Z on 29 December, measured at 05:15Z, and 6 days.
fn weather() -> Weather {
    let sample: Sample = serde_json::from_str(BERLIN).unwrap();
    serde_json::from_value(sample.data["weather"].clone()).unwrap()
}

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

fn cut(now: &str) -> Weather {
    weather().cut(at(now), &TimeZone::get("Europe/Berlin").unwrap())
}

fn first_day(weather: &Weather) -> (Date, usize) {
    (weather.days[0].date, weather.days.len())
}

#[test]
fn a_fresh_forecast_stays() {
    assert_eq!(cut("2026-12-29T05:15:00Z"), weather());
}

#[test]
fn seven_hours_later() {
    let weather = cut("2026-12-29T12:20:00Z");
    assert_eq!(weather.hours.len(), 18);
    assert_eq!(weather.hours[0].time, at("2026-12-29T12:00:00Z"));
    assert_eq!(weather.now, weather.hours[0]);
    assert_eq!((weather.now.temperature, weather.now.code), (7.8, 61));
    assert_eq!(first_day(&weather), (date(2026, 12, 29), 6));
}

#[test]
fn after_midnight() {
    let weather = cut("2026-12-29T23:30:00Z");
    assert_eq!(weather.hours.len(), 7);
    assert_eq!(weather.hours[0].time, at("2026-12-29T23:00:00Z"));
    assert_eq!(first_day(&weather), (date(2026, 12, 30), 5));
}

#[test]
fn after_the_last_hour() {
    let weather = cut("2026-12-30T06:00:00Z");
    assert!(weather.hours.is_empty());
    assert_eq!(weather.now.time, at("2026-12-30T05:00:00Z"));
    assert_eq!(weather.now.temperature, 6.9);
    assert_eq!(first_day(&weather), (date(2026, 12, 30), 5));
}

#[test]
fn after_the_last_day() {
    let weather = cut("2027-01-05T12:00:00Z");
    assert!(weather.hours.is_empty() && weather.days.is_empty());
    assert_eq!(weather.now, cut("2026-12-30T06:00:00Z").now);
}

#[test]
fn conditions_last_an_hour() {
    assert_eq!(cut("2026-12-29T06:15:00Z").now, weather().now);
    assert_eq!(cut("2026-12-29T06:16:00Z").now.temperature, 6.4);
}
