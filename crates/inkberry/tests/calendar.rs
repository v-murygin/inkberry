//! Calendar in every theme. Every event here is invented.

#[path = "common/events.rs"]
mod events;

use std::path::Path;

use events::{calendars, day, days, hour, later, times, words};
use inkberry::fetch::ical;
use inkberry::job::draw::draw;
use inkberry::job::template::fill;
use inkberry::job::{page_surface, run_job};
use inkberry::languages::{LOCALES, layers};
use inkberry::plugins::{SIZES, open, own, sample_request};
use inkberry::themes;
use inkberry_core::Map;
use inkberry_core::data::{CalendarEvent, Calendars, MOST_EVENTS, Sample};
use inkberry_core::i18n::zone;
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Part};
use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::{Value, json};

const PALETTES: [Palette; 2] = [Palette::Spectra6, Palette::Mono];
/// In Berlin it is ten past eight, on a Tuesday.
const NOW: &str = "2026-12-29T07:10:00Z";

/// `count` events, three on each day.
fn many(count: i64) -> Vec<CalendarEvent> {
    let events = (0..count).map(|n| hour(&format!("Number {n:03}"), later(n / 3)));
    events.collect()
}

/// A sample with these calendars. `month`: not the agenda.
fn sample(calendars: &Calendars, month: bool) -> Sample {
    let map = |value: Value| value.as_object().unwrap().clone();
    Sample {
        now: NOW.parse().unwrap(),
        time_zone: "Europe/Berlin".to_owned(),
        data: map(json!({ "calendars": calendars })),
        settings: map(json!({ "show": if month { "month" } else { "list" } })),
        state: Map::new(),
        words: Default::default(),
        photo: None,
        parts: Vec::new(),
    }
}

fn samples() -> Vec<Sample> {
    let samples = open("calendar").unwrap().samples.into_iter();
    samples
        .map(|(_, json)| serde_json::from_str(&json).unwrap())
        .collect()
}

/// In every theme and language, in landscape and in colour.
fn in_every_theme(sample: &Sample) -> Vec<JobRequest> {
    let plugin = open("calendar").unwrap();
    let mut requests = Vec::new();
    for theme in themes::names() {
        for (lang, _) in LOCALES {
            let palette = Palette::Spectra6;
            requests.push(sample_request(
                &plugin, sample, theme, lang, SIZES[0], palette,
            ));
        }
    }
    requests
}

/// The languages whose words the tests know. That the others say the same is tested in crates/core.
fn is_known(request: &JobRequest) -> bool {
    matches!(request.locale.lang.as_str(), "en" | "ru")
}

/// A text of the plugin in the language of the request, written as `words` gives it.
fn text(request: &JobRequest, key: &str) -> String {
    let (_, texts) = &request.plugin.texts[0];
    let texts: Value = serde_json::from_str(texts).unwrap();
    let text = texts[key].as_str().unwrap().split_whitespace();
    text.collect::<Vec<_>>().join(" ")
}

/// Also at every size and in black and white.
fn everywhere(sample: &Sample) -> Vec<JobRequest> {
    let mut requests = Vec::new();
    for (width, height) in SIZES {
        for palette in PALETTES {
            for mut request in in_every_theme(sample) {
                (request.surface.width, request.surface.height) = (width, height);
                request.surface.palette = palette;
                requests.push(request);
            }
        }
    }
    requests
}

/// The request for each of its pages.
fn pages(request: &JobRequest) -> Vec<JobRequest> {
    let pages = fill(request, &Value::Null).unwrap().pages;
    let page = |page| JobRequest {
        page,
        ..request.clone()
    };
    (0..pages).map(page).collect()
}

fn html(request: &JobRequest) -> String {
    let filled = fill(request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html
}

/// The words of all pages.
fn all_words(request: &JobRequest) -> String {
    let pages = pages(request).into_iter();
    pages.map(|page| words(&html(&page))).collect()
}

/// Draws the page and gives everything that went wrong.
fn problems(request: &JobRequest) -> Vec<String> {
    let surface = page_surface(request);
    let html = html(request);
    let picture = draw(&html, &surface, &request.locale.lang, true).unwrap();
    picture.problems
}

fn assert_everything_fits(sample: &Sample, what: &str) {
    // Black and white differ in nothing but the colours, so the samples are enough for them.
    let is_drawn = |r: &JobRequest| r.surface.palette == Palette::Spectra6 || what == "sample";
    for request in everywhere(sample).into_iter().filter(is_drawn) {
        for page in pages(&request) {
            assert_eq!(
                problems(&page),
                [""; 0],
                "{what}: {} {:?} {} {}",
                page.theme,
                page.surface,
                page.locale.lang,
                page.page
            );
        }
    }
}

/// The words in the cell of each day of a month, in order.
fn cells(html: &str) -> Vec<(Date, String)> {
    let cells = html.split("data-day=\"").skip(1);
    cells
        .map(|cell| {
            let (date, rest) = cell.split_once('"').unwrap();
            let (cell, _) = rest.split_once("<!--/day-->").unwrap();
            (day(date), words(&format!("<body {cell}")))
        })
        .collect()
}

/// The cell of `date` on a page of the month.
fn cell(request: &JobRequest, date: Date) -> String {
    let cells = cells(&html(request)).into_iter();
    let mut cells = cells.filter(|(day, _)| *day == date);
    let (_, words) = cells.next().unwrap();
    assert!(cells.next().is_none());
    words
}

#[test]
fn samples_have_the_form_of_shared_calendars() {
    for mut sample in samples() {
        let data = sample.data.remove("calendars").unwrap();
        let calendars: Calendars = serde_json::from_value(data.clone()).unwrap();
        assert_eq!(serde_json::to_value(&calendars).unwrap(), data);
        let zone = zone(&sample.time_zone).unwrap();
        let ahead = calendars.clone().cut(sample.now, &zone);
        assert_eq!(calendars, ahead, "nothing in it is over");
        let nothing = Calendars {
            missing: calendars.names.clone(),
            ..Calendars::default()
        };
        let sorted = nothing.with_earlier(&calendars);
        assert_eq!(calendars.events, sorted.events, "it is in order");
    }
}

#[test]
fn the_agenda_in_words() {
    let mut dentist = times("Dentist", later(0), "09:00", later(0), "10:00");
    dentist.location = Some("Room 12".to_owned());
    let events = vec![
        times("Night train", later(-1), "22:00", later(0), "09:30"),
        days("Holidays", later(-2), later(4)),
        dentist,
        times("Dinner", later(0), "19:00", later(0), "21:00"),
        times("Party", later(1), "20:00", later(2), "02:00"),
        days("New year", later(3), later(3)),
        days("Fair", later(10), later(12)),
    ];
    let sample = sample(&calendars(events), false);
    for request in in_every_theme(&sample).into_iter().filter(is_known) {
        let words = all_words(&request);
        let expected = match request.locale.lang.as_str() {
            "en" => [
                "| Today | until 2 Jan | Holidays |",
                "| until 09:30 | Night train |",
                "| 09:00–10:00 | Dentist | Room 12 |",
                "| 19:00–21:00 | Dinner |",
                "| Tomorrow | 20:00–02:00 | Party |",
                "| Fri 1 Jan | all day | New year |",
                "| Fri 8 Jan | until 10 Jan | Fair |",
                "| Tuesday 29 December |",
            ],
            _ => [
                "| Сегодня | до 2 янв. | Holidays |",
                "| до 09:30 | Night train |",
                "| 09:00–10:00 | Dentist | Room 12 |",
                "| 19:00–21:00 | Dinner |",
                "| Завтра | 20:00–02:00 | Party |",
                "| Пт, 1 янв. | весь день | New year |",
                "| Пт, 8 янв. | до 10 янв. | Fair |",
                "| Вторник, 29 декабря |",
            ],
        };
        for text in expected {
            // The sheet of the day has the date in three parts.
            let text = match (request.theme.as_str(), text) {
                ("calendar", "| Tuesday 29 December |") => "| Tuesday | 29 | December |",
                ("calendar", "| Вторник, 29 декабря |") => {
                    "| Вторник | 29 | декабря |"
                }
                _ => text,
            };
            assert!(words.contains(text), "{} {text}\n{words}", request.theme);
        }
    }
}

/// On each page it says once which day it is, where the day begins.
#[test]
fn every_event_stands_on_one_page() {
    for count in 1..=20 {
        let events = many(count);
        for request in everywhere(&sample(&calendars(events.clone()), false)) {
            let pages: Vec<_> = pages(&request).iter().map(|p| words(&html(p))).collect();
            for event in &events {
                let title = format!("| {} |", event.title);
                let found = pages.iter().filter(|page| page.contains(&title));
                let is_next = event == &events[0] && request.theme != "calendar";
                let expected = if is_next { pages.len() } else { 1 };
                assert_eq!(found.count(), expected, "{} {title}", request.theme);
            }
            for (n, page) in pages.iter().enumerate() {
                let number = format!("| {}/{} |", n + 1, pages.len());
                assert_eq!(page.contains(&number), pages.len() > 1, "{page}");
            }
        }
    }
}

/// An appointment of today is what the page begins with, not the holidays that last for days.
#[test]
fn the_next_event_comes_first() {
    let events = vec![
        days("Holidays", later(-2), later(4)),
        hour("Dentist", later(0)),
        hour("Lunch", later(1)),
    ];
    for request in in_every_theme(&sample(&calendars(events), false)) {
        let words = words(&html(&request));
        let place = |title| words.find(title).unwrap();
        let is_first = place("Dentist") < place("Holidays");
        assert_eq!(is_first, request.theme != "calendar", "{words}");
    }
}

#[test]
fn nothing_runs_off_the_page() {
    for sample in samples() {
        assert_everything_fits(&sample, "sample");
    }
    let long = "W".repeat(200);
    let words = "Кратковременная командировка ".repeat(7);
    // 23 September is a Wednesday, and every date has two digits.
    let widest: Timestamp = "2026-09-23T04:00:00Z".parse().unwrap();
    // Enough for a second page, or for more than fits on each day.
    for (month, all) in [(false, 9), (true, 60)] {
        for (title, count) in [(&long, 1), (&words, 3), (&long, 4), (&words, all)] {
            let event = |n: i64| CalendarEvent {
                location: Some(title.clone()),
                ..match n % 4 {
                    0 => times(title, later(n / 3), "20:00", later(n / 3 + 1), "23:30"),
                    1 => days(title, later(n / 3), later(n / 3 + 40)),
                    2 => hour(title, later(n / 3)),
                    _ => days(title, later(n / 3), later(n / 3)),
                }
            };
            let events: Vec<_> = (0..count).map(event).collect();
            let mut sample = sample(&calendars(events), month);
            assert_everything_fits(&sample, "long titles");
            sample.now = widest;
            assert_everything_fits(&sample, "a long date");
        }
        let missing = [&long[..40], "Работа", "Birthdays and anniversaries"];
        for events in [Vec::new(), many(1), many(3), many(all)] {
            let mut calendars = calendars(events);
            for name in missing {
                calendars.names.push(name.to_owned());
                calendars.missing.push(name.to_owned());
            }
            assert_everything_fits(&sample(&calendars, month), "missing calendars");
        }
    }
}

#[test]
fn titles_stay_readable() {
    let feed = |titles: &[&str]| {
        let events = titles.iter().enumerate().map(|(n, title)| {
            format!(
                "BEGIN:VEVENT\r\nUID:{n}\r\nDTSTART:20261229T1{n}0000Z\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n"
            )
        });
        let events: String = events.collect();
        format!("BEGIN:VCALENDAR\r\n{events}END:VCALENDAR\r\n")
    };
    let read = |titles: &[&str]| {
        let (berlin, ahead) = (zone("Europe/Berlin").unwrap(), later(0)..later(9));
        let events = ical::read(feed(titles).as_bytes(), "Home", &berlin, ahead).unwrap();
        calendars(events)
    };
    let odd = read(&["<b>&", "🎂", "🎂 Anna", "생일"]);
    for request in in_every_theme(&sample(&odd, false)) {
        let words = all_words(&request);
        let busy = text(&request, "busy");
        for text in [
            "| 11:00 | <b>& |".to_owned(),
            format!("| 12:00 | {busy} |"),
            "| 13:00 | 🎂 Anna |".to_owned(),
        ] {
            assert!(words.contains(&text), "{text}\n{words}");
        }
    }
    // What the font lacks is left out when the page is drawn.
    let plain = read(&["<b>&", "", "Anna", "Dots"]);
    for month in [false, true] {
        let (odd, plain) = (sample(&odd, month), sample(&plain, month));
        for (odd, plain) in in_every_theme(&odd).iter().zip(in_every_theme(&plain)) {
            let picture = |request: &JobRequest| {
                let html = html(request).replace(">Dots<", ">…<");
                draw(&html, &page_surface(request), "en", false)
                    .unwrap()
                    .rgba
            };
            assert!(picture(odd) == picture(&plain), "{}", odd.theme);
        }
    }
}

#[test]
fn one_calendar_only() {
    let of = |name: &str, title: &str| CalendarEvent {
        calendar: name.to_owned(),
        ..hour(title, later(0))
    };
    let calendars = Calendars {
        names: ["Home", "Work", "Club"].map(str::to_owned).into(),
        missing: vec!["Work".to_owned(), "Club".to_owned()],
        events: vec![of("Home", "Dentist"), of("Work", "Report")],
    };
    for month in [false, true] {
        let mut sample = sample(&calendars, month);
        for (chosen, titles, missing) in [
            (&[][..], [true, true], "Work, Club"),
            (&["Work"], [false, true], "Work"),
            (&["Home"], [true, false], ""),
            (&["Club", "Home"], [true, false], "Club"),
            (&["Work", "Home"], [true, true], "Work"),
        ] {
            sample.settings.insert("calendar".to_owned(), json!(chosen));
            for request in in_every_theme(&sample) {
                let words = words(&html(&request)).replace("Work、", "Work, ");
                let found = ["Dentist", "Report"].map(|title| words.contains(title));
                assert_eq!(found, titles, "{chosen:?} {words}");
                let note = text(&request, "missing");
                let (start, _) = note.split_once("{{names}}").unwrap();
                assert_eq!(words.contains(start), !missing.is_empty(), "{words}");
                let note = format!("| {} |", note.replace("{{names}}", missing));
                assert!(
                    missing.is_empty() || words.contains(&note),
                    "{chosen:?} {words}"
                );
            }
        }
    }
}

#[test]
fn an_event_in_two_calendars_stands_once() {
    let entries = |calendar: &str| {
        let events = [hour("Dentist", later(0)), days("Fair", later(1), later(1))];
        let events = events.map(|event| CalendarEvent {
            calendar: calendar.to_owned(),
            ..event
        });
        (calendar.to_owned(), Some(events.to_vec()))
    };
    let calendars = Calendars::new(vec![entries("Home"), entries("Work")]);
    for month in [false, true] {
        let mut sample = sample(&calendars, month);
        for chosen in [&[][..], &["Work"], &["Home", "Work"]] {
            sample.settings.insert("calendar".to_owned(), json!(chosen));
            for request in in_every_theme(&sample) {
                let words = words(&html(&request));
                let count = ["Dentist", "Fair"].map(|title| words.matches(title).count());
                assert_eq!(count, [1, 1], "{chosen:?} {} {words}", request.theme);
            }
        }
    }
}

#[test]
fn without_calendars_there_is_nothing_to_show() {
    let empty = |sample: &Sample| {
        let requests = in_every_theme(sample).into_iter();
        let html: Vec<_> = requests.map(|request| html(&request)).collect();
        let is_empty = |html: &String| html.trim().is_empty();
        assert!(html.iter().all(is_empty) || !html.iter().any(is_empty));
        html.iter().all(is_empty)
    };
    for month in [false, true] {
        assert!(empty(&sample(&Calendars::default(), month)));
        let mut removed = sample(&calendars(many(3)), month);
        removed
            .settings
            .insert("calendar".to_owned(), json!(["Club"]));
        assert!(empty(&removed));
        let mut before_the_first_data = removed;
        before_the_first_data.data.clear();
        assert!(empty(&before_the_first_data));
        assert!(!empty(&sample(&calendars(Vec::new()), month)));
    }
    for request in in_every_theme(&sample(&calendars(Vec::new()), false)) {
        let words = words(&html(&request));
        let nothing = format!("| {} |", text(&request, "nothing"));
        assert!(words.contains(&nothing), "{words}");
    }
}

/// Nobody knows what is planned in a calendar that has never been read.
#[test]
fn without_any_data_nothing_is_said_about_plans() {
    let unread = Calendars::new(vec![("Home".to_owned(), None)]);
    for request in in_every_theme(&sample(&unread, false)) {
        let words = words(&html(&request));
        let note = text(&request, "missing").replace("{{names}}", "Home");
        assert!(words.contains(&format!("| {note} |")), "{words}");
        assert!(!words.contains(&text(&request, "nothing")), "{words}");
    }
}

#[test]
fn the_month_in_cells() {
    let mut events = vec![days("Holidays", later(-2), later(4))];
    events.extend((0..9).map(|n| hour(&format!("Full {n}"), later(2))));
    events.push(hour("Skiing", later(20)));
    let sample = sample(&calendars(events), true);
    for request in everywhere(&sample) {
        let pages = pages(&request);
        let first = html(&pages[0]);
        let dates: Vec<_> = cells(&first).into_iter().map(|(date, _)| date).collect();
        assert_eq!(dates.len(), 35);
        assert_eq!(dates[0], day("2026-11-30")); // a Monday
        for (days, is_there) in [(-2..0, false), (0..5, true), (5..6, false)] {
            for n in days {
                let cell = cell(&pages[0], later(n));
                assert_eq!(cell.contains("| Holidays |"), is_there, "{n} {cell}");
            }
        }
        // Ten events in all, of which some are only counted.
        let full = cell(&pages[0], later(2));
        let titles = full.matches("Full").count() + full.matches("Holidays").count();
        let (_, rest) = full.split_once('+').unwrap();
        let rest = rest.split_once(' ').unwrap().0.parse::<usize>().unwrap();
        assert!(titles >= 1 && titles + rest == 10, "{full}");

        let months = match request.locale.lang.as_str() {
            "en" => ["| December 2026 |", "| January 2027 |", "| February 2027 |"],
            "ru" => [
                "| Декабрь 2026 г. |",
                "| Январь 2027 г. |",
                "| Февраль 2027 г. |",
            ],
            _ => ["2026", "2027", "2027"],
        };
        assert_eq!(pages.len(), 3);
        for (n, (page, month)) in pages.iter().zip(months).enumerate() {
            let words = words(&html(page));
            assert!(words.contains(month), "{words}");
            assert!(words.contains(&format!("| {}/3 |", n + 1)), "{words}");
            assert_eq!(words.contains("Skiing"), n == 1, "{words}");
        }
        assert!(cell(&pages[1], later(20)).contains("| Skiing |"));

        let mut american = request.clone();
        american.locale.region = Some("US".to_owned());
        assert_eq!(cells(&html(&american))[0].0, day("2026-11-29"));
    }
}

/// Two words can take two lines, but a word that is too long for its day is cut in the first.
#[test]
fn a_month_breaks_no_word() {
    let of = |title: &str| sample(&calendars(vec![hour(title, later(1))]), true);
    let (short, long) = (of("A"), "Dampfschifffahrtsgesellschaft");
    for (title, lines) in [
        (long, 1),
        (&*format!("{long}en"), 1),
        ("Konzert Konzert Konzert", 2),
    ] {
        for (before, after) in everywhere(&short).iter().zip(everywhere(&of(title))) {
            let surface = page_surface(before);
            let drawn = [before, &after].map(|request| {
                let picture = draw(&html(request), &surface, "en", true).unwrap();
                assert_eq!(picture.problems, [""; 0]);
                picture.rgba.as_chunks::<4>().0.to_vec()
            });
            let (width, height) = (surface.width as usize, surface.height as usize);
            let changed = (0..drawn[0].len()).filter(|&at| drawn[0][at] != drawn[1][at]);
            let rows: Vec<_> = changed.map(|at| at / width).collect();
            let rem = match height > width {
                true => width as f64 / 48.0,
                false => (width as f64 / 80.0).min(height as f64 / 45.0),
            };
            let high = (rows.iter().max().unwrap() - rows.iter().min().unwrap()) as f64 / rem;
            assert_eq!(
                high > 2.0,
                lines == 2,
                "{title}: {high} rem in {}",
                after.theme
            );
        }
    }
}

/// Otherwise "+1" and the 31 of the next day read as "+131".
#[test]
fn the_rest_of_a_day_stands_apart_from_the_next_day() {
    let full = |count| {
        let events = (0..count).map(|n| hour(&format!("Full {n}"), later(1)));
        sample(&calendars(events.collect()), true)
    };
    // 9 and 10 events differ in nothing but the number of the rest.
    for (before, after) in everywhere(&full(9)).iter().zip(everywhere(&full(10))) {
        let surface = page_surface(before);
        let drawn = [before, &after].map(|request| {
            let picture = draw(&html(request), &surface, "en", true).unwrap();
            assert_eq!(picture.problems, [""; 0]);
            picture.rgba.as_chunks::<4>().0.to_vec()
        });
        let width = surface.width as usize;
        let changed = (0..drawn[0].len()).filter(|&at| drawn[0][at] != drawn[1][at]);
        let changed: Vec<_> = changed.map(|at| (at % width, at / width)).collect();
        let right = changed.iter().map(|(x, _)| *x).max().unwrap();
        let (top, bottom) = (changed[0].1, changed[changed.len() - 1].1);
        let is_blank = |x: &usize| {
            let row = |y| drawn[1][y * width + x];
            (top..=bottom).all(|y| row(y) == row(top))
        };
        let gap = (right + 3..width).take_while(is_blank).count();
        assert!(gap >= 10, "{} {surface:?}: {gap} px", before.theme);
    }
}

#[test]
fn black_and_white_pages_use_no_colour() {
    for sample in samples() {
        for request in everywhere(&sample) {
            if request.surface.palette != Palette::Mono {
                continue;
            }
            let rgba = draw(&html(&request), &page_surface(&request), "en", false)
                .unwrap()
                .rgba;
            let (pixels, _) = rgba.as_chunks::<4>();
            let is_grey = |&[r, g, b, _]: &[u8; 4]| r == g && g == b;
            assert!(pixels.iter().all(is_grey), "{}", request.theme);
        }
    }
}

/// As many events as there can be, in a job with its limits.
#[test]
fn a_full_calendar_can_be_drawn() {
    let count = MOST_EVENTS as i64;
    let events = (0..count).map(|n| hour(&format!("Number {n:03}"), later(n / 11)));
    let calendars = calendars(events.collect());
    for month in [false, true] {
        for mut request in in_every_theme(&sample(&calendars, month)) {
            request.page = 1;
            let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
            let (reply, _) = run_job(program, &request).unwrap();
            assert_eq!((reply.width, reply.page), (SIZES[0].0, 1));
        }
    }
    let (fact, rest) = summary(&sample(&calendars, false), "en");
    assert_eq!((fact.as_str(), rest.as_str()), ("10:00", "Number 000"));
}

/// What Home says about the screen: the main fact and the rest.
fn summary(sample: &Sample, lang: &str) -> (String, String) {
    let plugin = open("calendar").unwrap();
    let home = &own()[0];
    let part = Part {
        title: "Calendar".to_owned(),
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
fn home_names_the_next_event() {
    let holidays = days("Holidays", later(-2), later(4));
    for (events, en, ru) in [
        (
            vec![holidays.clone(), hour("Dentist", later(0))],
            ("10:00", "Dentist"),
            ("10:00", "Dentist"),
        ),
        (
            vec![holidays, hour("Dentist", later(1))],
            ("Today", "Holidays"),
            ("Сегодня", "Holidays"),
        ),
        (
            vec![hour("Dentist", later(1))],
            ("Wed", "10:00 Dentist"),
            ("Ср", "10:00 Dentist"),
        ),
        (
            vec![days("Fair", later(6), later(8))],
            ("Mon", "Fair"),
            ("Пн", "Fair"),
        ),
        // Which Tuesday would not be clear.
        (
            vec![hour("", later(7))],
            ("5 Jan", "10:00 Busy"),
            ("5 янв.", "10:00 Занято"),
        ),
        (vec![], ("Nothing planned", ""), ("Планов нет", "")),
    ] {
        let sample = sample(&calendars(events), false);
        for (lang, (fact, rest)) in [("en", en), ("ru", ru)] {
            assert_eq!(summary(&sample, lang), (fact.to_owned(), rest.to_owned()));
        }
    }
    let of_another = CalendarEvent {
        calendar: "Work".to_owned(),
        ..hour("Report", later(0))
    };
    let two = Calendars {
        names: vec!["Home".to_owned(), "Work".to_owned()],
        missing: Vec::new(),
        events: vec![of_another, hour("Dentist", later(1))],
    };
    let mut chosen = sample(&two, false);
    chosen
        .settings
        .insert("calendar".to_owned(), json!(["Home"]));
    assert_eq!(summary(&chosen, "en").0, "Wed");
    let nothing = (String::new(), String::new());
    assert_eq!(
        summary(&sample(&Calendars::default(), false), "en"),
        nothing
    );
}
