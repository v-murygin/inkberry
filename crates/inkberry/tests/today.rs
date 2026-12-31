//! Today in every theme. Every event here is invented.

#[path = "common/events.rs"]
mod events;

use std::path::Path;

use events::{calendars, days, hour, later, times, words};
use inkberry::job::draw::draw;
use inkberry::job::template::fill;
use inkberry::job::{page_surface, run_job};
use inkberry::languages::{LOCALES, layers};
use inkberry::plugins::{SIZES, open, own, sample_request};
use inkberry::themes;
use inkberry_core::Map;
use inkberry_core::data::{CalendarEvent, Calendars, MOST_EVENTS, Sample, Weather};
use inkberry_core::i18n::zone;
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Part};
use inkberry_core::settings::Screen;
use serde_json::{Value, json};

const VIEWS: [&str; 2] = ["today", "tomorrow"];

/// It is ten past eight, on Tuesday 29 December.
fn morning() -> Sample {
    sample("morning")
}

/// The same day at half past six in the evening.
fn evening() -> Sample {
    sample("evening")
}

fn sample(wanted: &str) -> Sample {
    let samples = open("today").unwrap().samples.into_iter();
    let mut samples = samples.filter(|(name, _)| name == wanted);
    serde_json::from_str(&samples.next().unwrap().1).unwrap()
}

/// The sample at another time, without what is over by then.
fn at(mut sample: Sample, now: &str) -> Sample {
    sample.now = now.parse().unwrap();
    let zone = zone(&sample.time_zone).unwrap();
    let weather: Weather = read(&sample, "weather");
    let calendars: Calendars = read(&sample, "calendars");
    sample.data["weather"] = json!(weather.cut(sample.now, &zone));
    sample.data["calendars"] = json!(calendars.cut(sample.now, &zone));
    sample
}

fn read<T: serde::de::DeserializeOwned>(sample: &Sample, name: &str) -> T {
    serde_json::from_value(sample.data[name].clone()).unwrap()
}

fn with(mut sample: Sample, calendars: &Calendars) -> Sample {
    sample.data["calendars"] = json!(calendars);
    sample.words.clear();
    sample
}

fn without(mut sample: Sample, data: &str) -> Sample {
    sample.data.remove(data).unwrap();
    sample
}

/// In every theme and language, in landscape and in colour.
fn in_every_theme(sample: &Sample, view: &str) -> Vec<JobRequest> {
    let plugin = open("today").unwrap();
    let mut requests = Vec::new();
    for theme in themes::names() {
        for (lang, _) in LOCALES {
            let palette = Palette::Spectra6;
            let request = sample_request(&plugin, sample, theme, lang, SIZES[0], palette);
            requests.push(JobRequest {
                view: Some(view.to_owned()),
                ..request
            });
        }
    }
    requests
}

/// Also at every size and with and without the line of labels, which take room from each other.
fn everywhere(sample: &Sample, view: &str) -> Vec<JobRequest> {
    let mut requests = Vec::new();
    for (width, height) in SIZES {
        for mut request in in_every_theme(sample, view) {
            (request.surface.width, request.surface.height) = (width, height);
            requests.push(request.clone());
            request.line.clear();
            requests.push(request);
        }
    }
    requests
}

fn html(request: &JobRequest) -> String {
    let filled = fill(request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html.replace('\u{2060}', "")
}

/// Draws the page and gives everything that went wrong.
fn problems(request: &JobRequest) -> Vec<String> {
    let surface = page_surface(request);
    let picture = draw(&html(request), &surface, &request.locale.lang, true).unwrap();
    picture.problems
}

fn assert_everything_fits(sample: &Sample, view: &str, what: &str) {
    for request in &everywhere(sample, view) {
        let about = format!(
            "{what}: {view} {} {:?} {}",
            request.theme,
            page_surface(request),
            request.locale.lang
        );
        assert_eq!(problems(request), [""; 0], "{about}");
        let html = html(request);
        for word in ["None", "null", "NaN", "undefined"] {
            assert!(!html.contains(word), "{about}: {word}");
        }
    }
}

/// What the page says has these texts in English and in Russian, and the others in no language.
fn assert_says(sample: &Sample, view: &str, en: &[&str], ru: &[&str], not: &[&str]) {
    for request in in_every_theme(sample, view) {
        let words = words(&html(&request));
        let expected = match request.locale.lang.as_str() {
            "en" => en,
            "ru" => ru,
            _ => &[],
        };
        for text in expected {
            assert!(words.contains(text), "{} {text}\n{words}", request.theme);
        }
        for text in not {
            assert!(!words.contains(text), "{} {text}\n{words}", request.theme);
        }
    }
}

/// Those of `names` that stand on the page, in its order.
fn titles(html: &str, names: &[&str]) -> Vec<String> {
    let words = words(html);
    let mut found: Vec<_> = names
        .iter()
        .filter_map(|name| Some((words.find(&format!("| {name} |"))?, name.to_string())))
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn samples_have_the_form_of_shared_data() {
    for sample in [morning(), evening()] {
        let ahead = at(sample.clone(), &sample.now.to_string());
        let weather: Weather = read(&sample, "weather");
        assert_eq!(weather, read(&ahead, "weather"), "nothing in it is over");
        let calendars: Calendars = read(&sample, "calendars");
        assert_eq!(calendars, read(&ahead, "calendars"));
        let nothing = Calendars {
            missing: calendars.names.clone(),
            ..Calendars::default()
        };
        let sorted = nothing.with_earlier(&calendars);
        assert_eq!(calendars.events, sorted.events, "it is in order");
    }
}

#[test]
fn today_in_words() {
    assert_says(
        &morning(),
        "today",
        &[
            "| Tuesday",
            "29",
            "December |",
            "| 7° |",
            "| Rain from 12:00 to 20:00 |",
            "High 8°",
            "Low 6°",
            "Rain 85%",
            "09:00",
            "12:00",
            "15:00",
            "18:00",
            "21:00",
            "| 10:00–10:45 | Dentist | Kantstraße 12 |",
            "| until 2 Jan | School holidays |",
            "| Tomorrow",
            "| 09:30–11:00 | Planning for January | Room 3 |",
            "| Weather data by Open-Meteo.com |",
        ],
        &[
            "| Вторник",
            "29",
            "декабря |",
            "| 7° |",
            "| Дождь с 12:00 до 20:00 |",
            "Макс. 8°",
            "Мин. 6°",
            "Осадки 85%",
            "09:00",
            "21:00",
            "| 10:00–10:45 | Стоматолог | Kantstraße 12 |",
            "| до 2 янв. | Каникулы |",
            "| Завтра",
            "| Погода: Open-Meteo.com |",
        ],
        &["00:00", "03:00", "Sunrise", "Восход"],
    );
}

#[test]
fn tomorrow_in_words() {
    assert_says(
        &evening(),
        "tomorrow",
        &[
            "| Tomorrow",
            "Wednesday",
            "30",
            "December |",
            "| Partly cloudy |",
            "High 4°",
            "Low −1°",
            "Rain 5%",
            "Sunrise 08:17",
            "Sunset 16:00",
            "| 09:30–11:00 | Planning for January | Room 3 |",
            "| 20:15–22:30 | Cinema with friends | Potsdamer Platz |",
            "| until 2 Jan | School holidays |",
            "| Weather data by Open-Meteo.com |",
        ],
        &[
            "| Завтра",
            "30",
            "декабря |",
            "| Переменная облачность |",
            "Макс. 4°",
            "Мин. −1°",
            "Осадки 5%",
            "Восход 08:17",
            "Закат 16:00",
            "| 09:30–11:00 | Планы на январь | Кабинет 3 |",
            "| Погода: Open-Meteo.com |",
        ],
        &["Dinner", "New Year", "Brunch", "Tuesday", "Вторник", "7°"],
    );
}

/// Until midnight there are at most five steps, and each stands for all its hours.
#[test]
fn hours_until_midnight() {
    for (now, expected) in [
        (
            "2026-12-29T07:10:00Z",
            ["09", "12", "15", "18", "21"].as_slice(),
        ),
        ("2026-12-29T17:10:00Z", &["19", "20", "21", "22", "23"]),
        ("2026-12-29T16:10:00Z", &["18", "20", "22"]),
        ("2026-12-29T21:10:00Z", &["23"]),
        ("2026-12-29T22:10:00Z", &[]),
    ] {
        for request in in_every_theme(&at(morning(), now), "today") {
            let html = html(&request);
            let hours = html.split("class=\"time\">").skip(1);
            let hours: Vec<_> = hours.map(|hour| &hour[..2]).collect();
            assert_eq!(hours, expected, "{} {now}", request.theme);
        }
    }
    // It rains from 14:00 to 15:00 only: in the step that begins at 12:00.
    let mut sample = morning();
    let hours = sample.data["weather"]["hours"].as_array_mut().unwrap();
    for (n, hour) in hours.iter_mut().enumerate() {
        hour["code"] = json!(if n == 6 { 61 } else { 3 });
    }
    for request in in_every_theme(&sample, "today") {
        let html = html(&request);
        let (_, step) = html.split_once("class=\"time\">12:00").unwrap();
        let (_, icon) = step.split_once("data-icon=\"").unwrap();
        assert!(icon.starts_with("rain\""), "{}", request.theme);
        assert_eq!(html.matches("data-icon=\"rain\"").count(), 2); // and beside the headline
    }
}

#[test]
fn the_last_hour_of_the_day() {
    let sample = at(morning(), "2026-12-29T22:40:00Z");
    assert_everything_fits(&sample, "today", "23:40");
    assert_says(&sample, "today", &["Tomorrow"], &["Завтра"], &["Dentist"]);
}

/// The first appointments of the day, then what lasts, then the days after it.
#[test]
fn appointments_come_first() {
    let events = vec![
        times("Night train", later(-1), "22:00", later(0), "09:30"),
        days("Holidays", later(-2), later(4)),
        days("Birthday", later(0), later(0)),
        hour("Dentist", later(0)),
        hour("Lunch", later(1)),
    ];
    let sample = with(morning(), &calendars(events));
    let names = ["Dentist", "Birthday", "Holidays", "Night train", "Lunch"];
    for request in in_every_theme(&without(sample.clone(), "weather"), "today") {
        let expected = ["Dentist", "Holidays", "Night train", "Birthday", "Lunch"];
        let expected = expected.map(str::to_owned);
        assert_eq!(titles(&html(&request), &names), expected);
    }
    for request in in_every_theme(&sample, "tomorrow") {
        assert_eq!(titles(&html(&request), &names), ["Lunch", "Holidays"]);
    }
}

/// The number of those of the day that do not fit.
fn more(html: &str) -> usize {
    let more = html.split_once("class=\"more\">+");
    more.map_or(0, |(_, more)| {
        more.split_once('<').unwrap().0.parse().unwrap()
    })
}

/// None of the day is left out in silence; those of later days are not counted.
#[test]
fn what_does_not_fit_is_counted() {
    for (view, day) in [("today", 0), ("tomorrow", 1)] {
        for count in 1..=10 {
            let names: Vec<_> = (0..count).map(|n| format!("Number {n}")).collect();
            let mut events: Vec<_> = names.iter().map(|name| hour(name, later(day))).collect();
            events.extend((2..20).map(|n| hour("Later", later(n))));
            for request in everywhere(&with(morning(), &calendars(events)), view) {
                let html = html(&request);
                let names: Vec<_> = names.iter().map(String::as_str).collect();
                let shown = titles(&html, &names).len();
                assert!(shown >= count.min(3), "{} {shown}", request.theme);
                assert_eq!(shown + more(&html), count, "{} {view}", request.theme);
            }
        }
    }
}

/// Neither on the page nor in the number of those that do not fit.
#[test]
fn an_event_in_two_calendars_stands_once() {
    let names: Vec<_> = (0..9).map(|n| format!("Number {n}")).collect();
    let entries = |calendar: &str| {
        let events = names.iter().map(|name| CalendarEvent {
            calendar: calendar.to_owned(),
            ..hour(name, later(0))
        });
        (calendar.to_owned(), Some(events.collect()))
    };
    let calendars = Calendars::new(vec![entries("Home"), entries("Work")]);
    for request in everywhere(&with(morning(), &calendars), "today") {
        let html = html(&request);
        let words = words(&html);
        let shown = words.matches("Number ").count();
        let each: Vec<_> = names.iter().map(String::as_str).collect();
        assert_eq!(titles(&html, &each).len(), shown, "{words}");
        assert_eq!(shown + more(&html), names.len(), "{words}");
    }
}

#[test]
fn parts_can_be_missing() {
    let (weather, credit) = (["High", "Макс."], ["Weather data", "Погода"]);
    let nothing = ["Nothing planned", "Планов нет"];
    let date = |view| if view == "today" { "29" } else { "30" };
    for view in VIEWS {
        let sample = without(morning(), "weather");
        assert_everything_fits(&sample, view, "no weather");
        let (en, ru) = ("Planning for January", "Планы на январь");
        let (en, ru) = ([date(view), en], [date(view), ru]);
        assert_says(&sample, view, &en, &ru, &[weather, credit].concat());

        for sample in [
            without(morning(), "calendars"),
            with(morning(), &Calendars::default()),
        ] {
            assert_everything_fits(&sample, view, "no calendars");
            let expected = |n: usize| [date(view), weather[n], credit[n]];
            assert_says(&sample, view, &expected(0), &expected(1), &nothing);
        }

        for sample in [morning(), without(morning(), "weather")] {
            let sample = with(sample, &calendars(Vec::new()));
            assert_everything_fits(&sample, view, "no events");
            assert_says(&sample, view, &nothing[..1], &nothing[1..], &[]);

            let unread = Calendars::new(vec![("Work".to_owned(), None)]);
            let sample = with(sample, &unread);
            assert_everything_fits(&sample, view, "no data of calendars");
            let (en, ru) = ("| No current data: Work |", "| Нет свежих данных: Work |");
            assert_says(&sample, view, &[en], &[ru], &nothing);

            let mut some = calendars(vec![hour("Dentist", later(0)), hour("Lunch", later(1))]);
            some.names.push("Work".to_owned());
            some.missing.push("Work".to_owned());
            let sample = with(sample, &some);
            assert_everything_fits(&sample, view, "a missing calendar");
            assert_says(&sample, view, &[en, "Lunch"], &[ru, "Lunch"], &nothing);
        }

        let mut neither = morning();
        neither.data.clear();
        assert_everything_fits(&neither, view, "neither");
        let not = [weather, credit, nothing].concat();
        assert_says(&neither, view, &[date(view)], &[date(view)], &not);
    }

    let mut without_sun = morning();
    for day in without_sun.data["weather"]["days"].as_array_mut().unwrap() {
        (day["sunrise"], day["sunset"], day["rain_chance"]) = Default::default();
    }
    assert_everything_fits(&without_sun, "tomorrow", "no sun");
    let not = ["Sunrise", "Восход", "Sunset", "Закат", "Rain 90%"];
    assert_says(&without_sun, "tomorrow", &["High 9°"], &["Макс. 9°"], &not);

    let mut ends_today = morning();
    let days = ends_today.data["weather"]["days"].as_array_mut().unwrap();
    days.truncate(1);
    assert_everything_fits(&ends_today, "tomorrow", "the forecast ends today");
    let not = [weather, credit].concat();
    let (en, ru) = (["Planning for January"], ["Планы на январь"]);
    assert_says(&ends_today, "tomorrow", &en, &ru, &not);

    let mut only_now = morning();
    (
        only_now.data["weather"]["days"],
        only_now.data["weather"]["hours"],
    ) = (json!([]), json!([]));
    assert_everything_fits(&only_now, "today", "only the present");
    assert_says(&only_now, "today", &["7°"], &["7°"], &weather);
}

#[test]
fn a_missing_calendar_is_named_once() {
    for (day, view) in [(0, "today"), (0, "tomorrow"), (1, "tomorrow")] {
        let mut calendars = calendars(vec![hour("Dentist", later(day))]);
        calendars.names.push("Work".to_owned());
        calendars.missing.push("Work".to_owned());
        for request in in_every_theme(&with(morning(), &calendars), view) {
            let words = words(&html(&request));
            assert_eq!(
                words.matches("Work").count(),
                1,
                "{} {words}",
                request.theme
            );
        }
    }
}

#[test]
fn nothing_runs_off_the_page() {
    for sample in [morning(), evening()] {
        for view in VIEWS {
            assert_everything_fits(&sample, view, "sample");
        }
    }
    let long = "W".repeat(200);
    let words = "Кратковременная командировка ".repeat(7);
    // The longest names of days and months, and two wide digits.
    let dates = ["2026-09-23T04:00:00Z", "2026-02-22T04:00:00Z"];
    for (title, count) in [(&long, 1), (&words, 2), (&words, 3), (&long, 10)] {
        let event = |n: i64| CalendarEvent {
            location: Some(title.clone()),
            ..match n % 3 {
                0 => times(title, later(0), "20:00", later(1), "23:30"),
                1 => times(title, later(1), "20:00", later(14), "23:30"),
                _ => days(title, later(-1), later(40)),
            }
        };
        let mut calendars = calendars((0..count).map(event).collect());
        for name in [&long[..40], "Работа", "Birthdays and anniversaries"] {
            calendars.names.push(name.to_owned());
            calendars.missing.push(name.to_owned());
        }
        for view in VIEWS {
            let sample = with(morning(), &calendars);
            assert_everything_fits(&sample, view, "long titles");
            for now in dates {
                let mut sample = without(sample.clone(), "weather");
                sample.now = now.parse().unwrap();
                assert_everything_fits(&sample, view, "a long date");
            }
        }
    }
}

/// The widest temperatures beside the longest headlines.
#[test]
fn any_weather_fits() {
    // Snow, freezing rain, a storm and showers, at times.
    for (code, temperature) in [(73, -38.0), (66, -28.0), (95, 40.0), (80, -0.4)] {
        let mut sample = morning();
        let weather = &mut sample.data["weather"];
        weather["now"]["temperature"] = json!(temperature);
        for (n, hour) in weather["hours"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            hour["code"] = json!(if n % 4 == 2 { code } else { 3 });
            (hour["temperature"], hour["rain_chance"]) = (json!(temperature), json!(100));
        }
        for day in weather["days"].as_array_mut().unwrap() {
            (day["code"], day["rain_chance"]) = (json!(code), json!(100));
            (day["high"], day["low"]) = (json!(temperature), json!(temperature - 9.0));
        }
        for sample in [sample.clone(), without(sample, "calendars")] {
            for view in VIEWS {
                for mut request in everywhere(&sample, view) {
                    for imperial in [false, true] {
                        request.locale.imperial = imperial;
                        let (theme, lang) = (&request.theme, &request.locale.lang);
                        let about = format!("{code} {view} {theme} {lang} {:?}", request.surface);
                        assert_eq!(problems(&request), [""; 0], "{about}");
                    }
                }
            }
        }
    }
}

#[test]
fn from_the_evening_on_it_shows_tomorrow() {
    let manifest = open("today").unwrap().manifest;
    for (settings, time, view) in [
        (json!({}), "17:59", "today"),
        (json!({}), "18:00", "tomorrow"),
        (json!({ "evening": false }), "18:00", "today"),
    ] {
        let screen = Screen {
            settings: settings.as_object().unwrap().clone(),
            ..Screen::default()
        };
        let first = manifest.first_view(&screen, time.parse().unwrap());
        assert_eq!(first, Some(view), "{settings} {time}");
    }
}

#[test]
fn only_the_chosen_calendars() {
    let of = |name: &str, title: &str| CalendarEvent {
        calendar: name.to_owned(),
        ..hour(title, later(0))
    };
    let calendars = Calendars {
        names: ["Home", "Work"].map(str::to_owned).into(),
        missing: vec!["Work".to_owned()],
        events: vec![of("Home", "Dentist"), of("Work", "Report")],
    };
    let mut sample = with(morning(), &calendars);
    for (chosen, home, work) in [
        (&[][..], true, true),
        (&["Work"], false, true),
        (&["Home"], true, false),
    ] {
        sample.settings.insert("calendar".to_owned(), json!(chosen));
        let fact = if home { "Dentist" } else { "Report" };
        assert_eq!(summary(&sample, "en"), ("10:00".into(), fact.into()));
        for request in in_every_theme(&sample, "today") {
            let words = words(&html(&request));
            assert_eq!(words.contains("Dentist"), home, "{chosen:?} {words}");
            assert_eq!(words.contains("Report"), work, "{chosen:?} {words}");
            let words = words.replace('：', ": ");
            assert_eq!(words.contains(": Work |"), work, "{chosen:?} {words}");
        }
    }
    // One that was removed is like none at all.
    sample
        .settings
        .insert("calendar".to_owned(), json!(["Club"]));
    assert_eq!(summary(&sample, "en").0, "7°");
    let not = ["Dentist", "Report", "Nothing planned", "Планов нет"];
    assert_says(&sample, "today", &["29"], &["29"], &not);
}

#[test]
fn black_and_white_pages_use_no_colour() {
    for sample in [morning(), evening()] {
        for view in VIEWS {
            for mut request in everywhere(&sample, view) {
                request.surface.palette = Palette::Mono;
                assert_eq!(problems(&request), [""; 0]);
                let surface = page_surface(&request);
                let rgba = draw(&html(&request), &surface, "en", false).unwrap().rgba;
                let (pixels, _) = rgba.as_chunks::<4>();
                let is_grey = |&[r, g, b, _]: &[u8; 4]| r == g && g == b;
                assert!(pixels.iter().all(is_grey), "{}", request.theme);
            }
        }
    }
}

/// As many events as there can be, in a job with its limits.
#[test]
fn a_full_calendar_can_be_drawn() {
    let events = (0..MOST_EVENTS as i64).map(|n| hour(&format!("Number {n:03}"), later(n / 11)));
    let sample = with(morning(), &calendars(events.collect()));
    for view in VIEWS {
        for request in in_every_theme(&sample, view) {
            let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
            let (reply, _) = run_job(program, &request).unwrap();
            assert_eq!(reply.width, SIZES[0].0);
        }
    }
    assert_eq!(summary(&sample, "en").0, "10:00");
}

/// What Home says about the screen: the main fact and the rest.
fn summary(sample: &Sample, lang: &str) -> (String, String) {
    let plugin = open("today").unwrap();
    let home = &own()[0];
    let part = Part {
        title: "Today".to_owned(),
        button: None,
        presses: 1,
        summary: plugin.summary.clone(),
        texts: layers(&plugin.texts, lang),
        settings: plugin.manifest.settings_with(&sample.settings),
        state: Map::new(),
        data: sample.data.clone(),
        place: None,
        time_zone: None,
        imperial: None,
    };
    let mut request = sample_request(home, sample, "colour", lang, SIZES[0], Palette::Spectra6);
    request.parts = vec![part];
    request.plugin.template = "{{ tiles[0].fact }}\n{{ tiles[0].rest }}".to_owned();
    request.plugin.file = "tiles.txt".to_owned();
    let text = html(&request);
    let (fact, rest) = text.split_once('\n').unwrap();
    (fact.to_owned(), rest.to_owned())
}

#[test]
fn home_names_the_next_appointment_or_the_weather() {
    let holidays = days("Holidays", later(-2), later(4));
    let tomorrow = hour("Lunch", later(1));
    let with_events = |events: &[CalendarEvent]| with(morning(), &calendars(events.to_vec()));
    let rain = ("7°", "Rain from 12:00 to 20:00", "Дождь с 12:00 до 20:00");
    for (sample, (fact, en, ru)) in [
        (morning(), ("10:00", "Dentist", "Dentist")),
        (
            with_events(&[hour("", later(0))]),
            ("10:00", "Busy", "Занято"),
        ),
        (with_events(&[holidays, tomorrow]), rain),
        (without(morning(), "calendars"), rain),
        (
            with(without(morning(), "weather"), &Calendars::default()),
            ("", "", ""),
        ),
    ] {
        for (lang, rest) in [("en", en), ("ru", ru)] {
            assert_eq!(summary(&sample, lang), (fact.to_owned(), rest.to_owned()));
        }
    }
}
