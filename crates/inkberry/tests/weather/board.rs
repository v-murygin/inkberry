//! Weather's layout in the theme `board`.

use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry_core::data::Sample;
use serde_json::json;

use crate::{hours, html, problems_in_any_weather, request, with_hours};

const YELLOW: [u8; 3] = [255, 255, 0];

/// Dry, overcast and at 6 degrees all the time.
fn dry() -> Sample {
    with_hours(|_| json!({ "code": 3, "rain_chance": 5, "temperature": 6 }))
}

/// The elements of a class: whether they are marked, and their texts.
fn parts(html: &str, class: &str) -> Vec<(bool, Vec<String>)> {
    let start = format!("<div class=\"{class}");
    html.split(&start)
        .skip(1)
        .map(|part| {
            let (marked, inside) = part.split_once("\">").unwrap();
            let texts = inside.split('<').filter_map(|tag| {
                let text = tag.rsplit('>').next()?.trim();
                (!text.is_empty()).then(|| text.to_owned())
            });
            (marked == " on", texts.collect())
        })
        .collect()
}

/// The times of the marked elements.
fn marked(sample: &Sample, view: &str, class: &str) -> Vec<String> {
    let parts = parts(&html(&request(sample, "board", view)), class).into_iter();
    let marked = parts.filter(|(marked, _)| *marked);
    marked.map(|(_, texts)| texts[0].clone()).collect()
}

#[test]
fn the_hours_with_rain_are_marked_as_the_headline_says() {
    for (rain, headline, tiles, rows) in [
        (
            6..14,
            "Rain from 12:00 to 20:00",
            &["13:00", "16:00", "19:00"][..],
            7,
        ),
        (0..3, "Rain until 09:00", &["07:00"], 2),
        // Between two tiles.
        (5..7, "Rain from 11:00 to 13:00", &["10:00"], 2),
        (24..25, "No rain today", &["04:00"], 0),
        (0..0, "No rain today", &[], 0),
    ] {
        let mut sample = dry();
        for hour in &mut hours(&mut sample)[rain.clone()] {
            hour["code"] = json!(61);
            hour["rain_chance"] = json!(90);
        }
        if rain.start == 0 && !rain.is_empty() {
            sample.data["weather"]["now"]["code"] = json!(61);
        }
        assert!(
            html(&request(&sample, "board", "days")).contains(headline),
            "{headline}"
        );
        assert_eq!(marked(&sample, "days", "tile"), tiles, "{rain:?}");
        assert_eq!(marked(&sample, "hours", "row").len(), rows, "{rain:?}");
        let page = html(&request(&sample, "board", "days"));
        for (is_marked, texts) in parts(&page, "tile") {
            let texts: Vec<_> = texts.iter().map(String::as_str).take(3).collect();
            assert_eq!(is_marked, texts.contains(&"90%"), "{texts:?}");
        }
    }
}

#[test]
fn snow_and_storm_are_marked_and_fog_is_not() {
    for (code, count) in [(45, 0), (51, 12), (66, 12), (73, 12), (95, 12)] {
        let mut sample = dry();
        for hour in hours(&mut sample) {
            hour["code"] = json!(code);
        }
        assert_eq!(marked(&sample, "hours", "row").len(), count, "{code}");
    }
}

/// The number shows it already.
#[test]
fn the_present_hour_is_not_repeated() {
    for (view, class, count, second) in
        [("days", "tile", 8, "10:00"), ("hours", "row", 12, "08:00")]
    {
        let parts = parts(&html(&request(&dry(), "board", view)), class);
        assert_eq!(parts.len(), count);
        assert_eq!((&*parts[0].1[0], &*parts[1].1[0]), ("07:00", second));
    }
}

/// Without a chance of rain the tiles show the sky.
#[test]
fn a_dry_day_has_no_percentages() {
    let mut sample = dry();
    let tiles = |sample: &Sample| {
        let page = html(&request(sample, "board", "days"));
        let (_, tiles) = page.split_once("class=\"tiles\"").unwrap();
        tiles.split_once("</section>").unwrap().0.to_owned()
    };
    assert!(!tiles(&sample).contains('%'));
    assert_eq!(tiles(&sample).matches("data-icon=\"cloud\"").count(), 8);
    hours(&mut sample)[4]["rain_chance"] = json!(10);
    assert!(tiles(&sample).contains("5%") && !tiles(&sample).contains("data-icon"));
}

/// Neither do the hours, and otherwise only those with a chance worth naming have one.
#[test]
fn small_chances_are_left_out_of_the_hours() {
    let mut sample = dry();
    let percentages = |sample: &Sample| {
        let page = html(&request(sample, "board", "hours"));
        let (_, hours) = page.split_once("<section class=\"hours").unwrap();
        (hours.starts_with(" dry"), hours.matches('%').count())
    };
    assert_eq!(percentages(&sample), (true, 0));
    hours(&mut sample)[4]["rain_chance"] = json!(10);
    assert_eq!(percentages(&sample), (false, 1));
}

#[test]
fn hours_show_wind_if_the_data_have_it() {
    let mut sample = dry();
    for hour in hours(&mut sample) {
        hour["wind_kmh"] = json!(null);
    }
    let rows = |sample: &Sample| parts(&html(&request(sample, "board", "hours")), "row");
    assert!(
        rows(&sample)
            .iter()
            .all(|(_, texts)| texts[..] == texts[..2])
    );
    hours(&mut sample)[2]["wind_kmh"] = json!(33);
    let rows = rows(&sample);
    assert_eq!((&*rows[0].1[2], &*rows[1].1[2]), ("–", "33 km/h"));
}

/// On a dry day the only yellow is the number, at the top left.
#[test]
fn yellow_is_for_the_present_temperature_and_marked_hours() {
    let mut sample = dry();
    sample.data["weather"]["now"]["code"] = json!(0);
    sample.data["weather"]["now"]["is_day"] = json!(true);
    for view in ["days", "hours"] {
        let request = request(&sample, "board", view);
        let surface = page_surface(&request);
        let rgba = draw(&html(&request), &surface, "en", false).unwrap().rgba;
        let (pixels, _) = rgba.as_chunks::<4>();
        let yellow = pixels.iter().enumerate();
        let yellow = yellow.filter(|(_, pixel)| pixel[..3] == YELLOW);
        let places: Vec<_> = yellow.map(|(at, _)| at as u32).collect();
        assert!(places.len() > 3000, "{view}");
        for at in places {
            let (x, y) = (at % surface.width, at / surface.width);
            assert!(x < 180 && y < 225, "{view} {x} {y}");
        }
    }
}

#[test]
fn any_weather_fits() {
    assert_eq!(problems_in_any_weather("board"), [""; 0]);
}
