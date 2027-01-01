//! Weather in every theme; what only one of them has is in the module of its name.

mod board;
mod calendar;
mod colour;

use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry::job::template::fill;
use inkberry::languages::LOCALES;
use inkberry::plugins::{Plugin, SIZES, open, sample_request};
use inkberry::themes;
use inkberry_core::data::{Sample, Weather};
use inkberry_core::image::Palette;
use inkberry_core::job::JobRequest;
use serde_json::{Value, json};

const COLD: &str = include_str!("../data/weather-cold.json");
/// Upright panels that are shorter than 480×800: 3 to 4, and the shortest there is.
const SHORT: [(u32, u32); 2] = [(300, 400), (480, 600)];
const VIEWS: [&str; 4] = ["days", "hours", "air", "details"];
const PALETTES: [Palette; 2] = [Palette::Spectra6, Palette::Mono];

/// It is 06:15. The first hour is the present one, 06:00.
fn berlin() -> Sample {
    let plugin = open("weather").unwrap();
    let (name, json) = &plugin.samples[0];
    assert_eq!(name, "berlin");
    serde_json::from_str(json).unwrap()
}

fn cold() -> Sample {
    serde_json::from_str(COLD).unwrap()
}

/// `sample` with the values of `change` in its weather.
fn with(mut sample: Sample, change: Value) -> Sample {
    let weather = sample.data["weather"].as_object_mut().unwrap();
    weather.extend(change.as_object().unwrap().clone());
    sample
}

/// Berlin with other hours: `change` gets the number of each.
fn with_hours(change: impl Fn(usize) -> Value) -> Sample {
    let mut sample = berlin();
    for (i, hour) in hours(&mut sample).iter_mut().enumerate() {
        let hour = hour.as_object_mut().unwrap();
        hour.extend(change(i).as_object().unwrap().clone());
    }
    sample
}

/// Berlin at 09:15, when it rains until 21:00 with pauses. Its headline is the longest that has one line.
fn at_times() -> Sample {
    let mut sample = with_hours(|i| {
        let is_wet = [3, 4, 5, 9, 10, 14].contains(&i); // 09:00 is the first hour that is left
        json!({ "code": if is_wet { 61 } else { 3 }, "rain_chance": if is_wet { 75 } else { 35 } })
    });
    hours(&mut sample).drain(..3);
    sample.now = "2026-12-29T08:15:00Z".parse().unwrap();
    sample.data["weather"]["now"]["code"] = json!(61);
    sample
}

/// Dry and overcast, apart from something with this code in the hours that start at `times`.
fn falling(code: u8, times: &[usize]) -> Sample {
    with_hours(|i| match times.contains(&(i + 6)) {
        true => json!({ "code": code, "rain_chance": 80 }),
        false => json!({ "code": 3, "rain_chance": 5 }),
    })
}

fn hours(sample: &mut Sample) -> &mut Vec<Value> {
    sample.data["weather"]["hours"].as_array_mut().unwrap()
}

/// Asks for a picture in colour, in landscape and in English.
fn request(sample: &Sample, theme: &str, view: &str) -> JobRequest {
    request_for(sample, theme, view, "en", SIZES[0])
}

fn request_for(
    sample: &Sample,
    theme: &str,
    view: &str,
    lang: &str,
    size: (u32, u32),
) -> JobRequest {
    let plugin = open("weather").unwrap();
    let request = sample_request(&plugin, sample, theme, lang, size, Palette::Spectra6);
    JobRequest {
        view: Some(view.to_owned()),
        ..request
    }
}

/// The HTML as one reads it, without the characters that only stop a line from breaking.
fn html(request: &JobRequest) -> String {
    let filled = fill(request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html.replace("&#x2f;", "/").replace('\u{2060}', "")
}

/// Fills and draws the page and gives everything that went wrong.
fn problems(request: &JobRequest) -> Vec<String> {
    let filled = fill(request, &Value::Null).unwrap();
    let surface = page_surface(request);
    let picture = draw(&filled.html, &surface, &request.locale.lang, true).unwrap();
    [filled.problems, picture.problems].concat()
}

/// The page in every theme, and `template.html` in those that have a layout: it stands in for the layout in a theme
/// that is added later.
fn in_every_layout(request: &JobRequest) -> Vec<JobRequest> {
    let weather = open("weather").unwrap();
    let without_layouts = Plugin {
        layouts: Vec::new(),
        ..weather.clone()
    };
    let lang = &request.locale.lang;
    let with = |plugin: &Plugin, theme: &str| JobRequest {
        plugin: plugin.text(lang, theme),
        theme: theme.to_owned(),
        ..request.clone()
    };
    let layouts = weather.layouts.iter();
    let stand_ins = layouts.map(|(theme, _)| with(&without_layouts, theme));
    let themes = themes::names().into_iter();
    themes
        .map(|theme| with(&weather, theme))
        .chain(stand_ins)
        .collect()
}

/// The request in each view, as it is and with a line of labels; air and details only with it, where there is less room.
fn in_every_view(request: &JobRequest) -> Vec<JobRequest> {
    let line = [Vec::new(), vec![("A".to_owned(), "Next".to_owned())]];
    let with = |view: &str, line| JobRequest {
        view: Some(view.to_owned()),
        line,
        ..request.clone()
    };
    VIEWS
        .iter()
        .flat_map(|view| {
            let skipped = if ["air", "details"].contains(view) {
                1
            } else {
                0
            };
            let lines = line.iter().skip(skipped);
            lines
                .map(|line| with(view, line.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every view but the air, which changes little with the weather.
fn has_wind(request: &JobRequest) -> bool {
    request.view.as_deref() != Some("air")
}

/// Every layout, size, palette and language, in every view.
fn everywhere(sample: &Sample) -> Vec<JobRequest> {
    let mut requests = Vec::new();
    for size in SIZES {
        for palette in PALETTES {
            for (lang, _) in LOCALES {
                let mut request = request_for(sample, "colour", "days", lang, size);
                request.surface.palette = palette;
                requests.extend(in_every_layout(&request).iter().flat_map(in_every_view));
            }
        }
    }
    requests
}

/// Draws every kind of weather at every size, in every language and view, and gives everything that went wrong.
fn problems_in_any_weather(theme: &str) -> Vec<String> {
    let mut found = Vec::new();
    // The kind, its code, the temperature now and its change each hour, the chance of rain, the wind.
    for (name, code, temperature, step, rain, wind) in [
        ("sun", 0, 26.0, -0.5, json!(null), 8),
        ("frost", 1, -12.0, -0.5, json!(0), 14),
        ("clouds", 3, -12.0, -0.4, json!(100), 104),
        ("heat with showers", 80, 38.0, 0.1, json!(100), 104),
        ("snow at zero", 73, -2.4, -0.2, json!(100), 104),
        ("snow in frost", 73, -31.0, -0.5, json!(100), 45),
        ("storm", 95, 31.0, -0.5, json!(95), 118),
        ("freezing rain", 66, -28.0, 1.2, json!(80), 60),
        ("the coldest", 67, -38.0, 0.0, json!(100), 104),
    ] {
        // At times, which makes the longest headline.
        let mut sample = with_hours(|i| {
            json!({
                "code": if i % 4 == 2 { code } else { 3 }, "temperature": temperature + step * i as f64,
                "rain_chance": rain, "wind_kmh": wind
            })
        });
        let weather = &mut sample.data["weather"];
        weather["place"] = json!("Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch");
        weather["now"]["temperature"] = json!(temperature);
        weather["now"]["feels_like"] = json!(temperature - 13.0);
        weather["now"]["wind_kmh"] = json!(wind);
        for day in weather["days"].as_array_mut().unwrap() {
            (day["code"], day["high"]) = (json!(code), json!(temperature));
            day["low"] = json!(temperature - 9.0);
        }
        // Later in the day, or already now.
        for (now, is_day, imperial) in [(3, false, false), (code, true, true)] {
            sample.data["weather"]["now"]["code"] = json!(now);
            sample.data["weather"]["now"]["is_day"] = json!(is_day);
            for size in SIZES {
                for (lang, _) in LOCALES {
                    let mut request = request_for(&sample, theme, "days", lang, size);
                    request.locale.imperial = imperial;
                    for request in in_every_view(&request).iter().filter(|its| has_wind(its)) {
                        let (view, labels) = (request.view.as_ref().unwrap(), request.line.len());
                        let problems = problems(request).into_iter();
                        found.extend(problems.map(|text| {
                            format!("{name} {now} {size:?} {lang} {view} {labels}: {text}")
                        }));
                    }
                }
            }
        }
    }
    found
}

#[test]
fn short_upright_pages_are_whole() {
    let mut found = Vec::new();
    for (name, sample) in [
        ("berlin", berlin()),
        ("cold", cold()),
        ("at times", at_times()),
    ] {
        for size in SHORT {
            for lang in ["en", "ru", "de"] {
                let request = request_for(&sample, "colour", "days", lang, size);
                for request in in_every_layout(&request).iter().flat_map(in_every_view) {
                    let (file, view) = (&request.plugin.file, request.view.as_ref().unwrap());
                    let problems = problems(&request).into_iter();
                    found.extend(problems.map(|text| {
                        let labels = request.line.len();
                        format!("{name} {size:?} {lang} {file} {view} {labels}: {text}")
                    }));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn every_page_says_it_in_both_languages() {
    assert_eq!(open("weather").unwrap().manifest.views, VIEWS);
    for (lang, weekday, texts) in [
        (
            "en",
            "Wed",
            [
                "Rain from 12:00 to 20:00",
                "Weather data by Open-Meteo.com", // the licence of the data asks for it
                "Feels like",
                "Wind",
                ">19 km/h<",
            ],
        ),
        (
            "ru",
            "Ср",
            [
                "Дождь с 12:00 до 20:00",
                "Погода: Open-Meteo.com",
                "Ощущается",
                "Ветер",
                ">19 км/ч<",
            ],
        ),
    ] {
        for request in in_every_layout(&request_for(&berlin(), "colour", "days", lang, SIZES[0])) {
            for view in ["days", "hours"] {
                let mut request = request.clone();
                request.view = Some(view.to_owned());
                let (page, theme) = (html(&request), &request.theme);
                for text in [">Berlin<", ">6°<", ">2°<"].iter().chain(&texts) {
                    assert!(page.contains(text), "{theme} {view} {text}");
                }
                let has_days = page.contains(&format!(">{weekday}<")) && page.contains(">9°<");
                assert_eq!(has_days, view == "days", "{theme} {view}");
            }
        }
    }
}

#[test]
fn air_and_details_have_a_large_fact_of_their_own() {
    for request in in_every_layout(&request(&berlin(), "colour", "air")) {
        let page = html(&request);
        for text in ["Fair", "24", "UV index", "Alder", "PM2.5"] {
            assert!(page.contains(&format!(">{text}<")), "{text}");
        }
        assert!(page.contains("Weather data by Open-Meteo.com, CAMS ENSEMBLE"));
    }
    for request in in_every_layout(&request(&berlin(), "colour", "details")) {
        let page = html(&request);
        for text in [
            ">19<",
            "Light wind",
            ">34<",
            "1009 hPa",
            "82%",
            "14 km",
            "15:59",
        ] {
            assert!(page.contains(text), "{text}");
        }
    }
}

/// South of the equator it is lit on the other side. A page without a place shows it as in the north.
#[test]
fn the_moon_is_lit_as_one_sees_it_there() {
    let (wanes, grows) = ("2026-12-29T05:15:00Z", "2027-01-13T10:00:00Z");
    for (latitude, now, is_turned) in [
        (Some(52.52), wanes, true),
        (Some(52.52), grows, false),
        (Some(-33.87), wanes, false),
        (Some(-33.87), grows, true),
        (None, wanes, true),
        (None, grows, false),
    ] {
        let mut sample = berlin();
        if let Some(latitude) = latitude {
            let place = json!({ "latitude": latitude });
            sample.data.insert("place".to_owned(), place);
        }
        for mut request in in_every_layout(&request(&sample, "colour", "details")) {
            request.now = now.parse().unwrap();
            let moon = "<g transform=\"rotate(180 50 50)\"><circle";
            let file = &request.plugin.file;
            assert_eq!(
                html(&request).contains(moon),
                is_turned,
                "{file} {latitude:?} {now}"
            );
        }
    }
}

/// The hours of a forecast, which replace old conditions, do not have it.
#[test]
fn an_unknown_humidity_has_no_percent() {
    let mut sample = berlin();
    sample.data["weather"]["now"]["humidity"] = json!(null);
    for request in in_every_layout(&request(&sample, "colour", "details")) {
        let page = html(&request);
        assert!(
            page.contains('–') && !page.contains("–%"),
            "{}",
            request.plugin.file
        );
    }
}

/// The request for the air can fail alone, and pollen is known only in Europe.
#[test]
fn the_air_page_does_without_its_data() {
    let mut without_pollen = berlin();
    without_pollen.data["air"]["days"][0]["pollen"] = json!(null);
    let mut without_air = berlin();
    without_air.data.remove("air");
    for (sample, has_word) in [(without_pollen, true), (without_air, false)] {
        for (size, lang) in [(SIZES[0], "en"), (SIZES[1], "ru"), (SIZES[0], "ru")] {
            let request = request_for(&sample, "colour", "air", lang, size);
            for request in in_every_layout(&request) {
                let page = html(&request);
                assert_eq!(problems(&request), [""; 0], "{}", request.plugin.file);
                assert_eq!(page.contains("PM2.5"), has_word);
                assert!(!page.contains("Alder") && !page.contains("Pollen"));
                assert!(lang != "en" || page.contains("No data on the air yet") != has_word);
            }
        }
    }
}

/// The amount stands beside the chance, in the units of the panel; a few drops are not worth a number.
#[test]
fn days_show_how_much_it_rains() {
    let mut sample = berlin();
    sample.data["weather"]["days"][2]["rain_mm"] = json!(0.1);
    for size in [SIZES[0], SIZES[1]] {
        for mut request in in_every_layout(&request_for(&sample, "colour", "days", "en", size)) {
            let page = html(&request);
            assert!(page.contains("7 mm") && !page.contains("0.1 mm"));
            request.locale.imperial = true;
            assert!(html(&request).contains("0.28″"));
        }
    }
}

/// A screen can have °F of its own, too, and the choice counts there as well.
#[test]
fn the_wind_has_the_unit_that_was_chosen() {
    for (unit, celsius, fahrenheit) in [
        (None, "19 km/h", "12 mph"),
        (Some("units"), "19 km/h", "12 mph"),
        (Some("kmh"), "19 km/h", "19 km/h"),
        (Some("mph"), "12 mph", "12 mph"),
        (Some("ms"), "5 m/s", "5 m/s"),
    ] {
        let mut sample = with_hours(|_| json!({ "wind_kmh": 19.1 }));
        let unit = unit.map(|unit| ("speed".to_owned(), json!(unit)));
        sample.settings.extend(unit);
        for (imperial, expected) in [(false, celsius), (true, fahrenheit)] {
            let request = request(&sample, "colour", "days");
            let requests = in_every_layout(&request);
            let requests = requests.iter().flat_map(in_every_view);
            for mut request in requests.filter(has_wind) {
                request.locale.imperial = imperial;
                let (file, page) = (&request.plugin.file, html(&request));
                let units = ["km/h", "mph", "m/s"].map(|unit| page.matches(unit).count());
                let (number, unit) = expected.split_once(' ').unwrap();

                let texts = [format!(">{expected}<"), format!(">{number}<")];
                assert!(
                    texts.iter().any(|text| page.contains(text)),
                    "{file} {expected}"
                );
                let count = page.matches(unit).count();
                assert!(count > 0, "{file} {expected}");
                assert_eq!(count, units.iter().sum::<usize>(), "{file} {expected}");
            }
        }
    }
}

#[test]
fn the_largest_picture_agrees_with_the_headline() {
    let sample = falling(95, &[15, 16]);
    for request in in_every_layout(&request(&sample, "colour", "days")) {
        for view in ["days", "hours"] {
            let mut request = request.clone();
            request.view = Some(view.to_owned());
            let page = html(&request);
            let (_, first) = page.split_once("-icon=\"").unwrap();
            let picture = page.split_once("data-picture=\"");
            let name = picture.map_or(first, |(_, name)| name);
            assert!(name.starts_with("storm\""), "{}", request.plugin.file);
        }
    }
}

/// Then the high of the day is over.
#[test]
fn after_sunset_the_low_of_the_night_counts() {
    let mut sample = with_hours(|i| json!({ "temperature": -3.0 - i as f64 }));
    for (now, en, value) in [
        ("2026-12-29T14:58:00Z", "Up to", ">8°<"),
        ("2026-12-29T15:00:00Z", "Night low", ">−27°<"), // until 06:00, where the hours end
    ] {
        sample.now = now.parse().unwrap();
        for theme in ["colour", "board"] {
            let page = html(&request(&sample, theme, "days"));
            assert!(page.contains(en) && page.contains(value), "{theme} {now}");
        }
    }
}

#[test]
fn themes_without_a_layout_get_the_template() {
    let weather = open("weather").unwrap();
    let files = themes::names().into_iter();
    let files: Vec<_> = files.map(|theme| weather.text("en", theme).file).collect();
    let expected = ["themes/calendar.html", "template.html", "themes/board.html"];
    assert_eq!(files, expected);
}

#[test]
fn fewer_hours_make_a_shorter_list() {
    let mut sample = berlin();
    hours(&mut sample).truncate(8);
    for (theme, icons) in [
        ("colour", 7),
        ("calendar", 1 + 4), // every second hour
        ("board", 1 + 7),
    ] {
        let page = html(&request(&sample, theme, "hours"));
        assert_eq!(page.matches("data-icon=").count(), icons, "{theme}");
    }
}

#[test]
fn samples_have_the_form_of_shared_weather() {
    for mut sample in [berlin(), cold()] {
        let weather = sample.data.remove("weather").unwrap();
        let weather: Weather = serde_json::from_value(weather).unwrap();
        assert_eq!((weather.hours.len(), weather.days.len()), (25, 6));
    }
}

#[test]
fn fetching_again_changes_nothing() {
    let first = berlin();
    let mut second = first.clone();
    second.now = "2026-12-29T05:45:00Z".parse().unwrap();
    second.data["weather"]["now"]["time"] = json!("2026-12-29T05:45:00Z");
    let pages = |sample| {
        let layouts = in_every_layout(&request(sample, "colour", "days"));
        let views = layouts.iter().flat_map(in_every_view);
        views.map(|request| html(&request)).collect::<Vec<_>>()
    };
    assert_eq!(pages(&second), pages(&first));
}

#[test]
fn every_weather_code_has_an_icon_and_a_text() {
    for (codes, day, night, en, ru) in [
        (&[0][..], "sun", "moon", "Clear", "Ясно"),
        (&[1], "sun", "moon", "Mostly clear", "Преимущественно ясно"),
        (
            &[2],
            "partly",
            "partly-night",
            "Partly cloudy",
            "Переменная облачность",
        ),
        (&[3], "cloud", "cloud", "Overcast", "Пасмурно"),
        (&[45, 48], "fog", "fog", "Fog", "Туман"),
        (&[51, 53, 55], "rain", "rain", "Drizzle", "Морось"),
        (
            &[56, 57, 66, 67],
            "rain",
            "rain",
            "Freezing rain",
            "Ледяной дождь",
        ),
        (&[61, 63, 65], "rain", "rain", "Rain", "Дождь"),
        (
            &[80, 81, 82],
            "rain",
            "rain",
            "Showers",
            "Кратковременный дождь",
        ),
        (&[71, 73, 75, 77, 85, 86], "snow", "snow", "Snow", "Снег"),
        (
            &[95, 96, 97, 98, 99],
            "storm",
            "storm",
            "Thunderstorm",
            "Гроза",
        ),
        (&[42], "cloud", "cloud", "Unknown", "Неизвестно"),
    ] {
        for code in codes {
            for (is_day, icon) in [(true, day), (false, night)] {
                let now = json!({ "time": "2026-12-29T05:15:00Z", "code": code, "is_day": is_day, "temperature": 1 });
                let sample = with(berlin(), json!({ "now": now, "hours": [], "days": [] }));
                for (lang, text) in [("en", en), ("ru", ru)] {
                    for theme in themes::names() {
                        let page = html(&request_for(&sample, theme, "days", lang, SIZES[0]));
                        // Also `data-picture`.
                        for text in [format!("=\"{icon}\""), format!(">{text}<")] {
                            assert!(page.contains(&text), "{theme} {code} {text}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn black_and_white_pages_use_no_colour() {
    let requests = SIZES.map(|size| {
        let mut request = request_for(&berlin(), "colour", "days", "en", size);
        request.surface.palette = Palette::Mono;
        request
    });
    let requests = requests.iter().flat_map(in_every_layout);
    for request in requests.flat_map(|request| in_every_view(&request)) {
        let html = fill(&request, &Value::Null).unwrap().html;
        let surface = page_surface(&request);
        let rgba = draw(&html, &surface, "en", false).unwrap().rgba;
        let (pixels, _) = rgba.as_chunks::<4>();
        assert!(
            pixels.iter().all(|&[r, g, b, _]| r == g && g == b),
            "{surface:?} {} {:?}",
            request.plugin.file,
            request.view
        );
    }
}

#[test]
fn missing_values_leave_gaps_not_errors() {
    let now =
        json!({ "time": "2026-12-29T05:15:00Z", "code": 3, "is_day": true, "temperature": 6.3 });
    let none = with(berlin(), json!({ "now": now, "hours": [], "days": [] }));
    let day = json!({ "date": "2026-12-29", "code": 3, "high": 8, "low": 6 });
    let one = with(
        berlin(),
        json!({ "now": now, "hours": [now], "days": [day] }),
    );
    for sample in [none, one] {
        for request in everywhere(&sample) {
            let (file, html) = (&request.plugin.file, html(&request));
            assert_eq!(problems(&request), [""; 0], "{file} {:?}", request.surface);
            assert!(html.contains('–'), "{file}");
            for word in ["None", "null", "NaN"] {
                assert!(!html.contains(word), "{file} {word}");
            }
        }
    }
}

#[test]
fn wide_temperatures_fit_beside_the_icon() {
    for size in [SIZES[0], SIZES[1]] {
        let mut request = request_for(&cold(), "colour", "days", "ru", size);
        request.locale.imperial = true;
        for shown in (-76..=-10).chain(100..=130) {
            let celsius = f64::from(shown - 32) / 1.8;
            request.data["weather"]["now"]["temperature"] = json!(celsius);
            for request in in_every_layout(&request) {
                let file = &request.plugin.file;
                assert_eq!(problems(&request), [""; 0], "{file} {shown} {size:?}");
            }
        }
    }
}

#[test]
fn nothing_runs_off_the_page() {
    let mut hot = cold();
    hot.data["weather"]["now"]["temperature"] = json!(40.0);
    let mut imperial = [everywhere(&cold()), everywhere(&hot)].concat();
    for request in &mut imperial {
        request.locale.imperial = true;
    }
    // The words for miles are the longest.
    let mut miles = cold();
    miles.settings.insert("speed".to_owned(), json!("mph"));
    let samples = [cold(), at_times(), miles];
    let requests = [samples.iter().flat_map(everywhere).collect(), imperial].concat();
    let requests = requests.into_iter().filter(has_wind);
    for request in requests.chain(everywhere(&berlin())) {
        let (surface, locale, view) = (page_surface(&request), &request.locale, &request.view);
        assert_eq!(
            problems(&request),
            [""; 0],
            "{} {surface:?} {locale:?} {view:?}",
            request.plugin.file
        );
    }
}

/// All that flies, and that nothing does.
#[test]
fn the_air_page_names_the_pollen() {
    let all = [
        ("grass", "Grasses", "high"),
        ("birch", "Birch", "moderate"),
        ("olive", "Olive", "moderate"),
        ("alder", "Alder", "low"),
        ("mugwort", "Mugwort", "low"),
        ("ragweed", "Ragweed", "low"),
    ];
    for count in 0..=all.len() {
        let mut sample = berlin();
        let flies = all[..count].iter();
        let pollen =
            flies.map(|(kind, _, word)| json!({ "kind": kind, "grains": 5, "word": word }));
        sample.data["air"]["days"][0]["pollen"] = pollen.collect();
        for size in [SIZES[0], SIZES[1]] {
            for request in in_every_layout(&request_for(&sample, "colour", "air", "en", size)) {
                let (page, file) = (html(&request), &request.plugin.file);
                assert_eq!(problems(&request), [""; 0], "{file} {count} {size:?}");
                let places: Vec<_> = all.iter().filter_map(|its| page.find(its.1)).collect();
                assert_eq!(places.len(), count, "{file}");
                assert!(places.is_sorted(), "{file}");
                assert_eq!(page.contains(">none<"), count == 0, "{file}");
            }
        }
    }
}

/// With a UV index, pollen and numbers that need the most room, and the longest name of a place.
#[test]
fn every_word_for_the_air_fits() {
    let mut sample = berlin();
    let pollen = |kind: &str| json!({ "kind": kind, "grains": 1234, "word": "moderate" });
    let kinds = ["ragweed", "mugwort", "birch", "grass", "alder", "olive"];
    sample.data["air"]["days"][0]["pollen"] = json!(kinds.map(pollen));
    sample.data["weather"]["days"][0]["uv"] = json!(8.2);
    sample.data["weather"]["place"] =
        json!("Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch");
    for (level, word) in [
        (1, "good"),
        (2, "fair"),
        (3, "moderate"),
        (4, "poor"),
        (5, "very_poor"),
        (6, "extremely_poor"),
        (3, "sensitive"),
        (4, "unhealthy"),
        (5, "very_unhealthy"),
        (6, "hazardous"),
    ] {
        let hour = &mut sample.data["air"]["hours"][0];
        (hour["index"], hour["level"], hour["word"]) = (json!(312), json!(level), json!(word));
        (hour["pm2_5"], hour["pm10"], hour["ozone"]) = (json!(1108), json!(1164), json!(318));
        for size in [SIZES[0], SIZES[1], SHORT[0]] {
            for (lang, _) in LOCALES {
                let request = request_for(&sample, "colour", "air", lang, size);
                for request in in_every_layout(&request) {
                    let file = &request.plugin.file;
                    assert_eq!(problems(&request), [""; 0], "{file} {word} {size:?} {lang}");
                }
            }
        }
    }
}
