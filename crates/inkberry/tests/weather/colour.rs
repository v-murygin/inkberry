//! Weather in the theme `colour`: the large field and its picture follow the weather.

use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry::languages::LOCALES;
use inkberry::plugins::SIZES;
use inkberry_core::data::Sample;
use serde_json::json;

use crate::{
    at_times, berlin, falling, hours, html, problems_in_any_weather, request, request_for,
    with_hours,
};

/// Dry and overcast from the next hour on.
fn dry() -> Sample {
    with_hours(|_| json!({ "code": 3, "rain_chance": 0 }))
}

/// The weather code now, whether it is day, the code at noon.
#[test]
fn the_field_follows_the_weather() {
    for (now, is_day, noon, field, picture) in [
        (0, true, 0, "sun", "sun"),
        (2, true, 3, "sun", "partly"),
        (3, true, 3, "grey", "cloud"),
        (45, true, 3, "grey", "fog"),
        (0, false, 0, "night", "moon"),
        (2, false, 3, "night", "partly-night"),
        (3, false, 3, "night", "cloud"),
        (45, false, 3, "night", "fog"),
        (0, true, 61, "rain", "rain"),
        (0, false, 80, "rain", "rain"),
        (3, true, 73, "rain", "snow"),
        (0, true, 95, "night", "storm"),
    ] {
        let mut sample = dry();
        let current = &mut sample.data["weather"]["now"];
        (current["code"], current["is_day"]) = (json!(now), json!(is_day));
        hours(&mut sample)[6]["code"] = json!(noon);
        for view in ["days", "hours"] {
            let html = html(&request(&sample, "colour", view));
            for text in [
                format!("<body class=\"is-{view} {field}"),
                format!("data-picture=\"{picture}\""),
            ] {
                assert!(html.contains(&text), "{now} {is_day} {noon}: {text}");
            }
        }
    }
}

#[test]
fn the_field_of_the_air_follows_its_level() {
    let mut sample = berlin();
    for (level, field) in [
        (1, "clean"),
        (2, "clean"),
        (3, "sun"),
        (4, "bad"),
        (6, "bad"),
    ] {
        sample.data["air"]["hours"][0]["level"] = json!(level);
        let html = html(&request(&sample, "colour", "air"));
        assert!(
            html.contains(&format!("<body class=\"is-air {field}\"")),
            "{level}"
        );
    }
}

#[test]
fn the_hours_show_the_chance_of_rain_or_the_temperature() {
    let mut sample = dry();
    let page = html(&request(&sample, "colour", "hours"));
    assert_eq!(page.matches("class=\"hour\"").count(), 12);
    assert_eq!(page.matches("class=\"bar warm\"").count(), 12);
    assert!(!page.contains(">Wed<"));

    hours(&mut sample)[6]["rain_chance"] = json!(80);
    let page = html(&request(&sample, "colour", "hours"));
    assert_eq!(page.matches("class=\"bar long\"").count(), 1);
    assert!(page.contains("<span>80%</span>") && !page.contains("class=\"bar warm\""));

    for hour in hours(&mut sample) {
        hour["rain_chance"] = json!(null);
        hour["temperature"] = json!(-12);
    }
    let page = html(&request(&sample, "colour", "hours"));
    assert_eq!(page.matches("class=\"bar cold\"").count(), 12);
}

#[test]
fn a_step_stands_for_all_its_hours() {
    let bars = |sample: &Sample, size| {
        let page = html(&request_for(sample, "colour", "days", "en", size));
        let bars = page.split("<div class=\"bar ").skip(1);
        let bars = bars.map(|bar| bar.starts_with("long"));
        bars.collect::<Vec<_>>()
    };
    let (yes, no) = (true, false);
    // Steps begin at 07:00.
    let evening = falling(61, &[7, 21]);
    let expected = [yes, no, no, no, yes, no, no, no];
    assert_eq!(bars(&evening, SIZES[0]), expected);
    assert_eq!(bars(&evening, SIZES[1]), [yes, no, no, yes, no, no]);

    let mut unlikely = falling(73, &[12]);
    for hour in hours(&mut unlikely) {
        hour["rain_chance"] = json!(null);
    }
    let page = html(&request(&unlikely, "colour", "days"));
    let (_, steps) = page.split_once("class=\"hours").unwrap();
    let (steps, _) = steps.split_once("class=\"days").unwrap();
    assert_eq!(steps.matches("data-icon=\"snow\"").count(), 1);
}

/// A headline of two lines makes the field higher, but takes no more than that from the chart.
#[test]
fn long_headlines_leave_room_for_the_chart() {
    let blue = |[r, g, b, _]: &[u8; 4]| (*r, *g, *b) == (0, 0, 255);
    for sample in [falling(95, &[15, 16, 19]), falling(95, &[15, 16, 17])] {
        for (lang, _) in LOCALES {
            for (size, view) in [(SIZES[0], "days"), (SIZES[0], "hours"), (SIZES[1], "days")] {
                let request = request_for(&sample, "colour", view, lang, size);
                let surface = page_surface(&request);
                let rgba = draw(&html(&request), &surface, lang, false).unwrap().rgba;
                let (pixels, _) = rgba.as_chunks::<4>();
                let rows = pixels.chunks(surface.width as usize);
                // Wider than the drops of all small icons together.
                let height = rows.filter(|row| row.iter().filter(|p| blue(p)).count() > 60);
                let height = height.count();
                assert!(height >= 30, "{lang} {size:?} {view}: {height}");
            }
        }
    }
    let html = html(&request_for(&at_times(), "colour", "days", "ru", SIZES[0]));
    assert!(
        html.contains(">Дождь временами до 21:00<")
            && !html.contains("<body class=\"is-days rain crowded")
    );
}

#[test]
fn any_weather_fits() {
    assert_eq!(problems_in_any_weather("colour"), [""; 0]);
}
