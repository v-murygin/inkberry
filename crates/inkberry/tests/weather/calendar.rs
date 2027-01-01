//! Weather in the theme `calendar`.

use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry::languages::LOCALES;
use inkberry::plugins::SIZES;
use inkberry_core::data::Sample;
use serde_json::{Value, json};

use crate::{
    berlin, falling, hours, html, problems_in_any_weather, request, request_for, with_hours,
};

const LANDSCAPE: (u32, u32) = SIZES[0];
const PORTRAIT: (u32, u32) = SIZES[1];
const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255; 3];

/// What stands between `before` and `after`, each time.
fn all_between<'a>(html: &'a str, before: &str, after: &str) -> Vec<&'a str> {
    let parts = html.split(before).skip(1);
    parts
        .map(|part| part.split_once(after).unwrap().0)
        .collect()
}

#[test]
fn the_sheet_shows_the_date_at_the_place() {
    let mut sample = berlin();
    sample.now = "2026-12-31T23:30:00Z".parse().unwrap();
    for (lang, weekday, month) in [("en", "Friday", "January"), ("ru", "Пятница", "января")]
    {
        for view in ["days", "hours"] {
            let html = html(&request_for(&sample, "calendar", view, lang, LANDSCAPE));
            for text in [weekday, "1", month] {
                assert!(html.contains(&format!(">{text}</div>")), "{text}");
            }
        }
    }
}

/// Every month, every day of the week and the widest numbers.
#[test]
fn every_date_fits_on_the_sheet() {
    let mut sample = berlin();
    let days = [30, 28, 29, 20, 26, 24, 23, 22, 25, 27, 8, 21];
    for (month, day) in (1..).zip(days) {
        let now = format!("2026-{month:02}-{day:02}T12:00:00Z");
        sample.now = now.parse().unwrap();
        for (lang, _) in LOCALES {
            let request = request_for(&sample, "calendar", "days", lang, LANDSCAPE);
            let surface = page_surface(&request);
            let rgba = draw(&html(&request), &surface, lang, true).unwrap().rgba;
            let (pixels, _) = rgba.as_chunks::<4>();
            let at = |x: usize, y: usize| pixels[y * 800 + x][..3].try_into().unwrap();
            // The strip is 62 px high and the sheet 269 px wide.
            for (rows, ground) in [(0..62, RED), (62..450, WHITE)] {
                for y in rows {
                    for x in (0..6).chain(263..269) {
                        let pixel: [u8; 3] = at(x, y);
                        assert_eq!(pixel, ground, "{lang} {} {x} {y}", sample.now);
                    }
                }
            }
            assert!((0..269).any(|x| at(x, 30) == WHITE), "white on red");
        }
    }
}

#[test]
fn the_days_share_one_scale() {
    let mut sample = berlin();
    let day = |date: u8, low: f64, high: f64| json!({ "date": format!("2026-12-{date}"), "code": 3, "low": low, "high": high });
    sample.data["weather"]["days"] = json!([
        day(29, -40.0, 40.0), // today has no row
        day(30, -10.0, 0.0),
        day(31, -5.0, 10.0),
    ]);
    let html = html(&request(&sample, "calendar", "days"));
    let bars = all_between(&html, "<div class=\"row\" style=\"", "\">");
    assert_eq!(
        bars,
        [
            "--x: 0.0%; --width: 50.0%; --zero: 100.0%",
            "--x: 25.0%; --width: 75.0%; --zero: 33.33333333333333%",
        ]
    );
}

#[test]
fn rain_and_snow_are_thick_on_the_ruler() {
    let sample = with_hours(|i| json!({ "code": ([3, 61, 75, 95, 45][i.min(4)]) }));
    let html = html(&request(&sample, "calendar", "days"));
    assert_eq!(html.matches("class=\"wet\"").count(), 3);
}

#[test]
fn the_hours_go_down_the_page() {
    for (size, last) in [(LANDSCAPE, "17:00"), (PORTRAIT, "21:00")] {
        let html = html(&request_for(&berlin(), "calendar", "hours", "en", size));
        let hours = all_between(&html, "<div class=\"hour\">", "</div>");
        assert_eq!(hours[..2], ["07:00", "09:00"]);
        assert_eq!(hours.last(), Some(&last));
    }
}

#[test]
fn a_row_stands_for_both_its_hours() {
    let rows = |sample: &Sample| {
        let html = html(&request(sample, "calendar", "hours"));
        let rows = all_between(&html, "<div class=\"hour\">", "<div class=\"curve");
        let is_wet = |row: &&str| row.contains("data-icon=\"rain\"");
        let wet = rows.iter().filter(|row| is_wet(row));
        let times: Vec<_> = wet.map(|row| row[..5].to_owned()).collect();
        (rows.len(), times, html.matches(">80%<").count())
    };
    let times = |times: &[&str]| times.iter().map(ToString::to_string).collect::<Vec<_>>();
    // Rows begin at 07:00.
    let mut sample = falling(61, &[8, 11]);
    assert_eq!(rows(&sample), (6, times(&["07:00", "11:00"]), 2));
    hours(&mut sample)[2]["wind_kmh"] = json!(63);
    assert!(html(&request(&sample, "calendar", "hours")).contains("<div class=\"wind\">63<"));
    hours(&mut sample).truncate(6); // the last one is 11:00
    assert_eq!(rows(&sample), (3, times(&["07:00", "11:00"]), 2));
}

#[test]
fn hours_have_rain_and_wind_only_if_the_data_have_them() {
    let classes = |sample: &Sample| {
        let html = html(&request(sample, "calendar", "hours"));
        let wind = html.contains("<div class=\"wind\">31<");
        (
            all_between(&html, "<div class=\"rows", "\">")[0].to_owned(),
            wind,
        )
    };
    let expect = |rain: Value, wind: Value, expected: (&str, bool)| {
        let sample = with_hours(|_| json!({ "rain_chance": rain, "wind_kmh": wind }));
        let (found, has_wind) = classes(&sample);
        assert_eq!((found.as_str(), has_wind), expected);
    };
    expect(json!(null), json!(null), ("", false));
    expect(json!(5), json!(null), ("", false));
    expect(json!(10), json!(null), (" with-rain", false));
    expect(json!(0), json!(31), (" with-wind", true));
    expect(json!(100), json!(31), (" with-rain with-wind", true));
}

#[test]
fn any_weather_fits() {
    assert_eq!(problems_in_any_weather("calendar"), [""; 0]);
}
