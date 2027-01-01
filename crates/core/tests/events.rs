use inkberry_core::data::CalendarEvent;
use inkberry_core::i18n::{Formats, Locale};
use jiff::civil::{Date, date};

const EN: &str = include_str!("../../../locales/en.json");
const RU: &str = include_str!("../../../locales/ru.json");
const FR: &str = include_str!("../../../locales/fr.json");
const EN_CLDR: &str = include_str!("../../../locales/cldr/en.json");
const RU_CLDR: &str = include_str!("../../../locales/cldr/ru.json");
const FR_CLDR: &str = include_str!("../../../locales/cldr/fr.json");
/// A Tuesday.
const TODAY: Date = date(2026, 12, 29);

fn formats(lang: &str, twelve_hours: bool) -> Formats {
    let locale = Locale {
        lang: lang.to_owned(),
        region: None,
        time_zone: "Europe/Berlin".to_owned(),
        imperial: false,
        twelve_hours,
        place: None,
    };
    let layers = match lang {
        "en" => [EN, EN_CLDR],
        "fr" => [FR, FR_CLDR],
        _ => [RU, RU_CLDR],
    };
    let layers = layers.map(|json| (lang.to_owned(), json.to_owned()));
    Formats::new(&layers, &locale).unwrap()
}

/// Days of December 2026, of which the 32nd is 1 January.
fn day(day: i64) -> Date {
    date(2026, 12, 1) + jiff::Span::new().days(day - 1)
}

/// From one day to another, all day.
fn days(first: i64, last: i64) -> CalendarEvent {
    CalendarEvent {
        calendar: "Home".to_owned(),
        title: "Event".to_owned(),
        location: None,
        first: day(first),
        last: day(last),
        start: None,
        end: None,
    }
}

/// With its times in Berlin.
fn times(first: i64, start: &str, last: i64, end: &str) -> CalendarEvent {
    let at = |day: Date, time: &str| Some(format!("{day}T{time}:00+01:00").parse().unwrap());
    CalendarEvent {
        start: at(day(first), start),
        end: at(day(last), end),
        ..days(first, last)
    }
}

#[test]
fn events_have_a_day() {
    for (event, en, ru) in [
        (days(29, 29), "Today", "Сегодня"),
        (days(27, 33), "Today", "Сегодня"), // it has begun
        (days(30, 30), "Tomorrow", "Завтра"),
        (days(31, 33), "Thu 31 Dec", "Чт, 31 дек."),
        (days(32 + 14, 32 + 14), "Fri 15 Jan", "Пт, 15 янв."),
    ] {
        for (lang, expected) in [("en", en), ("ru", ru)] {
            let day = formats(lang, false).event_day(&event, TODAY);
            assert_eq!(day.replace('\u{a0}', " "), expected, "{event:?}");
        }
    }
}

#[test]
fn events_have_a_time() {
    let until_midnight = CalendarEvent {
        last: day(29),
        ..times(29, "20:00", 30, "00:00")
    };
    for (event, en, ru) in [
        (
            times(29, "09:00", 29, "10:00"),
            "09:00–10:00",
            "09:00–10:00",
        ),
        (times(30, "09:00", 30, "09:00"), "09:00", "09:00"),
        (until_midnight, "20:00–00:00", "20:00–00:00"),
        (
            times(31, "20:00", 32, "02:30"),
            "20:00–02:30",
            "20:00–02:30",
        ),
        // A day or more: the time of the end alone would be wrong.
        (
            times(29, "10:00", 30, "10:00"),
            "10:00–30 Dec",
            "10:00–30 дек.",
        ),
        (
            times(30, "10:00", 33, "09:00"),
            "10:00–2 Jan",
            "10:00–2 янв.",
        ),
        // It began on an earlier day.
        (times(28, "22:00", 29, "14:00"), "until 14:00", "до 14:00"),
        (times(28, "22:00", 33, "14:00"), "until 2 Jan", "до 2 янв."),
        (days(29, 29), "all day", "весь день"),
        (days(31, 33), "until 2 Jan", "до 2 янв."),
        (days(27, 33), "until 2 Jan", "до 2 янв."),
        (days(27, 29), "all day", "весь день"),
    ] {
        for (lang, expected) in [("en", en), ("ru", ru)] {
            let time = formats(lang, false).event_time(&event, TODAY);
            assert_eq!(time.replace('\u{a0}', " "), expected, "{event:?}");
        }
    }
    // Some languages say it in another way before a day than before a time.
    let time = |event: &CalendarEvent| {
        formats("fr", false)
            .event_time(event, TODAY)
            .replace('\u{a0}', " ")
    };
    assert_eq!(time(&times(28, "22:00", 29, "14:00")), "jusqu’à 14:00");
    assert_eq!(time(&days(27, 33)), "jusqu’au 2 janv.");
    let mut endless = times(30, "09:00", 30, "10:00");
    endless.end = None;
    assert_eq!(formats("en", false).event_time(&endless, TODAY), "09:00");
}

#[test]
fn both_ends_say_which_half_of_the_day_it_is() {
    for (event, expected) in [
        (times(29, "09:00", 29, "10:30"), "9 AM–10:30 AM"),
        (times(31, "20:00", 32, "02:30"), "8 PM–2:30 AM"),
        (times(28, "22:00", 29, "14:00"), "until 2 PM"),
        (times(29, "10:00", 30, "10:00"), "10 AM–30 Dec"),
        (days(29, 29), "all day"),
    ] {
        let time = formats("en", true).event_time(&event, TODAY);
        assert_eq!(time.replace(['\u{a0}', '\u{202f}'], " "), expected);
    }
}
