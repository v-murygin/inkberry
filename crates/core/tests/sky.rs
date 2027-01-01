use inkberry_core::data::{Conditions, Day, Weather};
use inkberry_core::i18n::{Formats, Locale, moon, sky_icon};
use jiff::{SignedDuration, Timestamp};

const EN: &str = include_str!("../../../locales/en.json");
const RU: &str = include_str!("../../../locales/ru.json");
const EN_CLDR: &str = include_str!("../../../locales/cldr/en.json");
const RU_CLDR: &str = include_str!("../../../locales/cldr/ru.json");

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
        _ => [RU, RU_CLDR],
    };
    let layers = layers.map(|json| (lang.to_owned(), json.to_owned()));
    Formats::new(&layers, &locale).unwrap()
}

/// A quarter past `hour` in Berlin on one day in winter.
fn now(hour: i64) -> Timestamp {
    let midnight: Timestamp = "2026-12-28T23:00:00Z".parse().unwrap();
    midnight + SignedDuration::from_mins(hour * 60 + 15)
}

fn conditions(time: Timestamp, code: u8) -> Conditions {
    Conditions {
        time,
        code,
        is_day: true,
        temperature: 5.0,
        feels_like: None,
        humidity: None,
        wind_kmh: None,
        gusts_kmh: None,
        wind_from: None,
        pressure_hpa: None,
        dew_point: None,
        visibility_km: None,
        rain_chance: None,
        rain_mm: None,
    }
}

/// The day of `now`, on which the sun sets at 16:00.
fn day(high: f64) -> Day {
    Day {
        date: "2026-12-29".parse().unwrap(),
        code: 3,
        high,
        low: -20.0,
        rain_chance: None,
        rain_mm: None,
        uv: None,
        sunrise: None,
        sunset: Some("2026-12-29T15:00:00Z".parse().unwrap()),
    }
}

/// A forecast of 24 hours from `hour` on, overcast apart from `spells`: first hour, hour after the
/// last, code. Hours count on after midnight.
fn weather(hour: i64, spells: &[(i64, i64, u8)]) -> Weather {
    let code = |hour| {
        let spell = spells
            .iter()
            .find(|(from, to, _)| (*from..*to).contains(&hour));
        spell.map_or(3, |&(.., code)| code)
    };
    let time = |hour| now(hour) - SignedDuration::from_mins(15);
    Weather {
        place: "Berlin".to_owned(),
        credit: "Nobody".to_owned(),
        now: conditions(now(hour), code(hour)),
        hours: (hour..hour + 24)
            .map(|hour| conditions(time(hour), code(hour)))
            .collect(),
        days: Vec::new(),
    }
}

#[test]
fn the_headline_says_when_it_rains() {
    type Case = (
        &'static str,
        i64,
        &'static [(i64, i64, u8)],
        &'static str,
        &'static str,
    );
    let cases: [Case; 18] = [
        (
            "later",
            7,
            &[(12, 20, 61)],
            "Rain from 12:00 to 20:00",
            "Дождь с 12:00 до 20:00",
        ),
        (
            "later, past midnight",
            7,
            &[(20, 27, 61)],
            "Rain from 20:00 to 03:00",
            "Дождь с 20:00 до 03:00",
        ),
        (
            "later, no end",
            7,
            &[(20, 40, 61)],
            "Rain from 20:00",
            "Дождь с 20:00",
        ),
        (
            "now",
            7,
            &[(5, 15, 71)],
            "Snow until 15:00",
            "Снег до 15:00",
        ),
        (
            "only this hour",
            7,
            &[(7, 8, 61)],
            "Rain until 08:00",
            "Дождь до 08:00",
        ),
        (
            "now, no end",
            13,
            &[(12, 40, 61)],
            "Rain all day",
            "Дождь весь день",
        ),
        (
            "from morning to night",
            7,
            &[(6, 26, 61)],
            "Rain all day",
            "Дождь весь день",
        ),
        (
            "until midnight",
            13,
            &[(6, 24, 61)],
            "Rain until 00:00",
            "Дождь до 00:00",
        ),
        (
            "in the evening until night",
            21,
            &[(19, 26, 61)],
            "Rain until 02:00",
            "Дождь до 02:00",
        ),
        (
            "twice",
            7,
            &[(12, 14, 61), (17, 19, 61)],
            "Rain at times, 12:00–\u{2060}19:00",
            "Дождь временами, 12:00–\u{2060}19:00",
        ),
        (
            "now and again",
            7,
            &[(6, 9, 61), (17, 19, 61)],
            "Rain at times until 19:00",
            "Дождь временами до 19:00",
        ),
        (
            "again, no end",
            7,
            &[(9, 10, 61), (20, 40, 61)],
            "Rain at times from 09:00",
            "Дождь временами с 09:00",
        ),
        (
            "now and again, no end",
            7,
            &[(6, 9, 61), (20, 40, 61)],
            "Rain at times all day",
            "Дождь временами весь день",
        ),
        ("never", 7, &[], "No rain today", "Сегодня без осадков"),
        (
            "after midnight",
            7,
            &[(24, 27, 61)],
            "No rain today",
            "Сегодня без осадков",
        ),
        (
            "again after midnight",
            7,
            &[(12, 14, 61), (25, 27, 61)],
            "Rain from 12:00 to 14:00",
            "Дождь с 12:00 до 14:00",
        ),
        (
            "over",
            7,
            &[(1, 7, 61)],
            "No rain today",
            "Сегодня без осадков",
        ),
        (
            "late",
            23,
            &[(24, 27, 61)],
            "No rain today",
            "Сегодня без осадков",
        ),
    ];
    for (name, hour, spells, en, ru) in cases {
        let weather = weather(hour, spells);
        assert_eq!(
            formats("en", false).headline(&weather, now(hour)),
            en,
            "{name}"
        );
        assert_eq!(
            formats("ru", false).headline(&weather, now(hour)),
            ru,
            "{name}"
        );
        let icon = match en.split_once(' ').unwrap().0 {
            "Rain" => "rain",
            "Snow" => "snow",
            _ => "cloud",
        };
        assert_eq!(
            formats("en", false).icon_today(&weather, now(hour)),
            icon,
            "{name}"
        );
    }
}

#[test]
fn the_headline_counts_to_12_too() {
    for (spells, expected) in [
        ([(12, 20, 61)], "Rain from 12 PM to 8 PM"),
        ([(20, 27, 61)], "Rain from 8 PM to 3 AM"),
    ] {
        let headline = formats("en", true).headline(&weather(7, &spells), now(7));
        assert_eq!(headline.replace('\u{202f}', " "), expected);
    }
}

#[test]
fn the_headline_names_what_falls() {
    for (codes, en, ru) in [
        ([51, 80], "Rain", "Дождь"),
        ([71, 86], "Snow", "Снег"),
        ([61, 73], "Rain and snow", "Дождь и снег"),
        ([61, 67], "Freezing rain", "Ледяной дождь"),
        ([66, 95], "Thunderstorm", "Гроза"),
    ] {
        let weather = weather(7, &[(12, 13, codes[0]), (13, 15, codes[1])]);
        let headline = formats("en", false).headline(&weather, now(7));
        assert_eq!(headline, format!("{en} from 12:00 to 15:00"));
        let headline = formats("ru", false).headline(&weather, now(7));
        assert_eq!(headline, format!("{ru} с 12:00 до 15:00"));
    }
}

/// Nobody waits for rain then.
#[test]
fn a_dry_day_in_frost_is_one_without_snow() {
    let mut weather = weather(7, &[]);
    for (high, en) in [(0.0, "No snow today"), (0.1, "No rain today")] {
        weather.days = vec![day(high)];
        assert_eq!(formats("en", false).headline(&weather, now(7)), en);
        let ru = formats("ru", false).headline(&weather, now(7));
        assert_eq!(ru, "Сегодня без осадков");
    }
}

#[test]
fn the_night_begins_at_sunset_and_ends_at_eight() {
    let tonight = |weather: &Weather, hour| formats("en", false).low_tonight(weather, now(hour));
    let mut weather = weather(15, &[]);
    for (hour, conditions) in (15..).zip(&mut weather.hours) {
        conditions.temperature = f64::from(40 - hour); // it goes on getting colder, to 1 degree
    }
    assert_eq!(tonight(&weather, 16), None, "no sunset");
    weather.days = vec![day(5.0)];
    assert_eq!(tonight(&weather, 15), None, "the sun is up");
    assert_eq!(tonight(&weather, 16), Some(8.0));
    weather.hours.truncate(1);
    assert_eq!(tonight(&weather, 16), None, "no hours");
}

#[test]
fn the_icon_of_today_agrees_with_the_headline() {
    let icon = |weather: &Weather| formats("en", false).icon_today(weather, now(7));
    for (codes, expected) in [
        ([51, 80], "rain"),
        ([71, 86], "snow"),
        ([61, 73], "rain"),
        ([61, 67], "rain"),
        ([66, 95], "storm"),
    ] {
        let weather = weather(7, &[(12, 13, codes[0]), (13, 15, codes[1])]);
        assert_eq!(icon(&weather), expected, "{codes:?}");
    }
    let mut dry = weather(7, &[(7, 8, 2), (24, 27, 61)]);
    assert_eq!(icon(&dry), "partly");
    dry.now.is_day = false;
    assert_eq!(icon(&dry), "partly-night");
}

/// Words and icons come from the same code, so a chance can neither add rain nor take it away.
#[test]
fn the_chance_of_rain_does_not_count() {
    for (chance, spells, expected) in [
        (Some(90.0), &[][..], "No rain today"),
        (Some(0.0), &[(12, 14, 61)], "Rain from 12:00 to 14:00"),
        (None, &[(12, 14, 61)], "Rain from 12:00 to 14:00"),
    ] {
        let mut weather = weather(7, spells);
        for hour in &mut weather.hours {
            hour.rain_chance = chance;
        }
        assert_eq!(formats("en", false).headline(&weather, now(7)), expected);
    }
}

#[test]
fn without_a_forecast_the_headline_names_the_sky() {
    for (spells, icon, en, ru) in [
        (&[][..], "cloud", "Overcast", "Пасмурно"),
        (&[(7, 8, 73)], "snow", "Snow", "Снег"),
    ] {
        let mut weather = weather(7, spells);
        weather.hours.truncate(1); // the present one
        assert_eq!(formats("en", false).headline(&weather, now(7)), en);
        assert_eq!(formats("ru", false).headline(&weather, now(7)), ru);
        assert_eq!(formats("en", false).icon_today(&weather, now(7)), icon);
    }
}

#[test]
fn wind_and_uv_have_the_word_of_their_scale() {
    let en = formats("en", false);
    for (kmh, word) in [
        (0.4, "Calm"),
        (19.4, "Light wind"),
        (19.5, "Moderate wind"),
        (200.0, "Storm"),
    ] {
        assert_eq!(en.wind_word(kmh), word);
    }
    for (uv, word) in [(0.0, "low"), (2.6, "moderate"), (11.0, "extreme")] {
        assert_eq!(en.uv_word(uv), word);
    }
}

/// New, full and half, at the times that almanacs give in UTC.
#[test]
fn the_moon_has_its_phase() {
    for (time, lit, grows_before) in [
        ("2026-08-12T17:37:00Z", 0.0, false),
        ("2026-03-03T11:38:00Z", 1.0, true),
        ("2026-01-26T04:47:00Z", 0.5, true),
    ] {
        let time: Timestamp = time.parse().unwrap();
        assert!(
            (moon(time).0 - lit).abs() < 0.01,
            "{time}: {:?}",
            moon(time)
        );
        let (_, grows) = moon(time - SignedDuration::from_hours(12));
        assert_eq!(grows, grows_before, "{time}");
    }
}

#[test]
fn an_unknown_code_is_a_cloud() {
    assert_eq!(
        (sky_icon(42, true), sky_icon(42, false)),
        ("cloud", "cloud")
    );
    assert_eq!(formats("ru", false).sky(42), "Неизвестно");
}
