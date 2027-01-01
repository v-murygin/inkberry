use inkberry_core::Map;
use inkberry_core::i18n::{
    Formats, Locale, Texts, by_letters, first_weekday, lower, missing_forms, upper,
};
use jiff::Timestamp;
use jiff::civil::{Weekday, date, time};
use serde_json::{Value, json};

const EN: &str = include_str!("../../../locales/en.json");
const RU: &str = include_str!("../../../locales/ru.json");
const EN_CLDR: &str = include_str!("../../../locales/cldr/en.json");
const RU_CLDR: &str = include_str!("../../../locales/cldr/ru.json");

fn layers(texts: &[(&str, &str)]) -> Vec<(String, String)> {
    texts
        .iter()
        .map(|&(lang, json)| (lang.to_owned(), json.to_owned()))
        .collect()
}

fn texts(of: &[(&str, &str)]) -> Texts {
    Texts::new(&layers(of)).unwrap()
}

fn vars(value: Value) -> Map {
    value.as_object().unwrap().clone()
}

fn locale(lang: &str, imperial: bool) -> Locale {
    Locale {
        lang: lang.to_owned(),
        region: None,
        time_zone: "Europe/Berlin".to_owned(),
        imperial,
        twelve_hours: false,
        place: None,
    }
}

fn english(imperial: bool) -> Formats {
    Formats::new(
        &layers(&[("en", EN), ("en", EN_CLDR)]),
        &locale("en", imperial),
    )
    .unwrap()
}

fn russian() -> Formats {
    Formats::new(
        &layers(&[("ru", RU), ("ru", RU_CLDR)]),
        &locale("ru", false),
    )
    .unwrap()
}

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

#[test]
fn russian_plurals() {
    let texts = texts(&[(
        "ru",
        r#"{
            "events_one": "{{count}} событие",
            "events_few": "{{count}} события",
            "events_many": "{{count}} событий",
            "events_other": "{{count}} события"
        }"#,
    )]);
    for (count, expected) in [
        (0, "0 событий"),
        (1, "1 событие"),
        (2, "2 события"),
        (5, "5 событий"),
        (11, "11 событий"),
        (21, "21 событие"),
    ] {
        let text = texts.get("events", &vars(json!({ "count": count })));
        assert_eq!(text.as_deref(), Some(expected));
    }
}

#[test]
fn missing_texts_fall_back_to_english() {
    let texts = texts(&[
        ("ru", r#"{"a": {"b": "да"}}"#),
        (
            "en",
            r#"{
                "a": {"b": "yes", "c": "no"},
                "events_one": "{{count}} event",
                "events_other": "{{count}} events"
            }"#,
        ),
    ]);
    let none = Map::new();
    assert_eq!(texts.get("a.b", &none).as_deref(), Some("да"));
    assert_eq!(texts.get("a.c", &none).as_deref(), Some("no"));
    let events = texts.get("events", &vars(json!({ "count": 21 })));
    assert_eq!(events.as_deref(), Some("21 events"));
    for unknown in ["lost", "a", "a.b.c", ""] {
        assert_eq!(texts.get(unknown, &none), None, "{unknown}");
    }
}

#[test]
fn a_missing_form_uses_other() {
    let texts = texts(&[("en", r#"{"mail_other": "{{ count }} letters"}"#)]);
    let text = texts.get("mail", &vars(json!({ "count": 1 })));
    assert_eq!(text.as_deref(), Some("1 letters"));
}

#[test]
fn forms_that_a_language_lacks() {
    let english = r#"{"a": {"mail_one": "", "mail_other": ""}, "day_other": "", "too_many": ""}"#;
    let russian = r#"{"a": {"mail_one": "", "mail_other": ""}}"#;
    for (lang, json, lacking) in [
        ("en", english, vec![("day", vec!["one"])]),
        ("ru", russian, vec![("a.mail", vec!["few", "many"])]),
        ("zh-Hans", r#"{"mail_other": ""}"#, vec![]),
    ] {
        let expected: Vec<_> = lacking
            .into_iter()
            .map(|(key, forms)| (key.to_owned(), forms))
            .collect();
        assert_eq!(missing_forms(lang, json).unwrap(), expected, "{lang}");
    }
}

#[test]
fn values_are_put_in_once() {
    let texts = texts(&[("en", r#"{"hello": "{{a}}, {{ b }} and {{c}} {{"}"#)]);
    let text = texts.get("hello", &vars(json!({ "a": "{{b}}", "b": "B" })));
    assert_eq!(text.as_deref(), Some("{{b}}, B and {{c}} {{"));
}

#[test]
fn dates_and_times() {
    let (en, ru) = (english(false), russian());
    let now = at("2026-12-29T05:15:00Z");
    assert_eq!(en.time(now), "06:15");
    let date = en.local_date(now);
    assert_eq!(en.full_date(date), "Tuesday 29 December");
    assert_eq!(ru.full_date(date), "Вторник, 29 декабря");
    assert_eq!(en.short_date(date), "Tue 29 December");
    assert_eq!(ru.short_date(date), "Вт, 29 декабря");
    assert_eq!(en.long_date(date), "29 December");
    assert_eq!(en.weekday_day(date), "Tue 29");
    assert_eq!(ru.weekday_day(date), "Вт, 29");
    assert_eq!(en.weekday(date), "Tue");
    assert_eq!(ru.weekday(date), "Вт");
    assert_eq!(ru.weekday_long(date), "Вторник");
    assert_eq!(ru.month(date), "декабря");

    let after_midnight = en.local_date(at("2026-12-29T23:30:00Z"));
    assert_eq!(en.full_date(after_midnight), "Wednesday 30 December");
}

#[test]
fn dates_in_both_languages() {
    let may = date(2026, 5, 1);
    for (formats, day_month, month_year, with_year) in [
        (english(false), "1 May", "May 2026", "1 May 2026"),
        (
            russian(),
            "1 мая",
            "Май 2026\u{202f}г.",
            "1 мая 2026\u{202f}г.",
        ),
    ] {
        assert_eq!(formats.day_month(may), day_month);
        assert_eq!(formats.month_year(may), month_year);
        assert_eq!(formats.date_with_year(may), with_year);
    }
}

/// 30 December 2026 as CLDR writes it. Its data for all languages are there before the texts.
#[test]
fn dates_and_lists_in_every_language() {
    let day = date(2026, 12, 30);
    let words = ["1", "2", "3"].map(str::to_owned);
    for (lang, full, short, near, month, list, speed) in [
        (
            "en",
            "Wednesday 30 December",
            "Wed 30 Dec",
            "Wed 30",
            "December 2026",
            "1, 2 and 3",
            "19 mph",
        ),
        (
            "de",
            "Mittwoch, 30. Dezember",
            "Mi., 30. Dez.",
            "Mi., 30.",
            "Dezember 2026",
            "1, 2 und 3",
            "19 mi/h",
        ),
        (
            "es",
            "Miércoles, 30 de diciembre",
            "Mié, 30 dic",
            "Mié 30",
            "Diciembre de 2026",
            "1, 2 y 3",
            "19 mi/h",
        ),
        (
            "fr",
            "Mercredi 30 décembre",
            "Mer. 30 déc.",
            "Mer. 30",
            "Décembre 2026",
            "1, 2 et 3",
            "19\u{202f}mi/h",
        ),
        (
            "it",
            "Mercoledì 30 dicembre",
            "Mer 30 dic",
            "Mer 30",
            "Dicembre 2026",
            "1, 2 e 3",
            "19 mi/h",
        ),
        (
            "nl",
            "Woensdag 30 december",
            "Wo 30 dec",
            "Wo 30",
            "December 2026",
            "1, 2 en 3",
            "19 mi/h",
        ),
        (
            "pl",
            "Środa, 30 grudnia",
            "Śr., 30 gru",
            "Śr., 30",
            "Grudzień 2026",
            "1, 2 i 3",
            "19 mil/h",
        ),
        (
            "pt-BR",
            "Quarta-feira, 30 de dezembro",
            "Qua., 30 de dez.",
            "Qua., 30",
            "Dezembro de 2026",
            "1, 2 e 3",
            "19 mph",
        ),
        (
            "ru",
            "Среда, 30 декабря",
            "Ср, 30 дек.",
            "Ср, 30",
            "Декабрь 2026\u{202f}г.",
            "1, 2 и 3",
            "19 ми/ч",
        ),
        (
            "tr",
            "30 Aralık Çarşamba",
            "30 Ara Çar",
            "30 Çar",
            "Aralık 2026",
            "1, 2 ve 3",
            "19 mil/sa",
        ),
        (
            "zh-Hans",
            "12月30日星期三",
            "12月30日周三",
            "30日周三",
            "2026年12月",
            "1、2和3",
            "19 mi/h",
        ),
    ] {
        let path = format!(
            "{}/../../locales/cldr/{lang}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let json = std::fs::read_to_string(path).unwrap();
        let formats = Formats::new(&layers(&[(lang, &json)]), &locale(lang, true)).unwrap();
        assert_eq!(formats.full_date(day), full);
        assert_eq!(formats.weekday_day_month(day), short);
        assert_eq!(formats.weekday_day(day), near);
        assert_eq!(formats.month_year(day), month);
        assert_eq!(formats.list_with_and(&words), list);
        assert_eq!(formats.list_with_and(&words[..1]), "1");
        assert_eq!(formats.speed(30.6, "units").unwrap(), speed);
    }
}

#[test]
fn a_clock_counts_to_12_or_to_24() {
    let times = [
        (0, 0),
        (0, 5),
        (6, 0),
        (12, 0),
        (12, 30),
        (18, 30),
        (23, 59),
    ];
    let times = times.map(|(hour, minute)| time(hour, minute, 0, 0));
    let am_pm = "12 AM|12:05 AM|6 AM|12 PM|12:30 PM|6:30 PM|11:59 PM";
    for (lang, expected) in [
        ("en", am_pm),
        ("de", am_pm),
        (
            "es",
            "12 a. m.|12:05 a. m.|6 a. m.|12 p. m.|12:30 p. m.|6:30 p. m.|11:59 p. m.",
        ),
        ("fr", am_pm),
        ("it", am_pm),
        (
            "nl",
            "12 a.m.|12:05 a.m.|6 a.m.|12 p.m.|12:30 p.m.|6:30 p.m.|11:59 p.m.",
        ),
        ("pl", am_pm),
        ("pt-BR", am_pm),
        ("ru", am_pm),
        ("tr", "ÖÖ 12|ÖÖ 12:05|ÖÖ 6|ÖS 12|ÖS 12:30|ÖS 6:30|ÖS 11:59"),
        (
            "zh-Hans",
            "上午12时|上午12:05|上午6时|下午12时|下午12:30|下午6:30|下午11:59",
        ),
    ] {
        let path = format!(
            "{}/../../locales/cldr/{lang}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let json = std::fs::read_to_string(path).unwrap();
        let written = |twelve_hours| {
            let locale = Locale {
                twelve_hours,
                ..locale(lang, false)
            };
            let formats = Formats::new(&layers(&[(lang, &json)]), &locale).unwrap();
            times.map(|time| formats.clock(time)).join("|")
        };
        assert_eq!(
            written(false),
            "00:00|00:05|06:00|12:00|12:30|18:30|23:59",
            "{lang}"
        );
        let twelve = written(true);
        assert!(!twelve.contains(' '), "a line would break in {twelve}");
        assert_eq!(twelve.replace('\u{202f}', " "), expected, "{lang}");
    }
}

#[test]
fn the_repeated_hour_is_shown_twice() {
    let en = english(false);
    assert_eq!(en.time(at("2026-10-25T00:30:00Z")), "02:30");
    assert_eq!(en.time(at("2026-10-25T01:30:00Z")), "02:30");
}

#[test]
fn numbers_and_units() {
    let (en, imperial, ru) = (english(false), english(true), russian());

    for (celsius, expected) in [
        (6.3, "6°"),
        (-5.0, "\u{2212}5°"),
        (-0.4, "0°"),
        (2.5, "3°"),
        (-2.5, "\u{2212}3°"),
    ] {
        assert_eq!(en.degrees(celsius), expected);
    }
    assert_eq!(imperial.degrees(6.3), "43°");
    assert_eq!(imperial.degrees(-38.0), "\u{2212}36°");

    for (formats, unit, expected) in [
        (&en, "units", "19 km/h"),
        (&ru, "units", "19 км/ч"),
        (&imperial, "units", "12 mph"),
        (&en, "mph", "12 mph"),
        (&imperial, "kmh", "19 km/h"),
        (&en, "ms", "5 m/s"),
        (&imperial, "ms", "5 m/s"),
        (&ru, "ms", "5 м/с"),
    ] {
        assert_eq!(formats.speed(19.1, unit).as_deref(), Some(expected));
    }
    assert_eq!(en.speed(19.1, "knots"), None);
    for (formats, rain, distance, pressure) in [
        (&en, ["0.3 mm", "3 mm"], ["0.3 km", "14 km"], "1009 hPa"),
        (&ru, ["0,3 мм", "3 мм"], ["0,3 км", "14 км"], "1009 гПа"),
        (
            &imperial,
            ["0.01″", "0.13″"],
            ["0.2 mi", "8.7 mi"],
            "29.80 inHg",
        ),
    ] {
        assert_eq!([0.3, 3.2].map(|mm| formats.rain(mm)), rain);
        assert_eq!([0.3, 14.0].map(|km| formats.distance(km)), distance);
        assert_eq!(formats.pressure(1009.2), pressure);
    }

    assert_eq!(en.number(1234.5, 1), "1234.5");
    assert_eq!(ru.number(1234.5, 1), "1234,5");
    assert_eq!(en.number(-0.04, 1), "0.0");

    assert_eq!(en.compass(259.0), "W");
    assert_eq!(en.compass(359.0), "N");
    assert_eq!(en.compass(-10.0), "N");
    assert_eq!(ru.compass(225.0), "ю.-з.");
}

#[test]
fn turkish_keeps_the_dot_of_an_i() {
    assert_eq!(upper("ılık diş", "tr"), "ILIK DİŞ");
    assert_eq!(lower("ILIK DİŞ", "tr"), "ılık diş");
    assert_eq!(upper("dish, straße", "de"), "DISH, STRASSE");
    assert_eq!(lower("DISH", "en"), "dish");
}

#[test]
fn weeks_begin_by_region() {
    for (regions, expected) in [
        (&["DE", "GB", "xx", ""][..], Weekday::Monday),
        (&["US", "CA", "JP", "BR", "IL", "IN"], Weekday::Sunday),
        (&["EG", "IR"], Weekday::Saturday),
        (&["MV"], Weekday::Friday),
    ] {
        for region in regions {
            assert_eq!(first_weekday(Some(region)), expected, "{region}");
        }
    }
    assert_eq!(first_weekday(None), Weekday::Monday);
}

#[test]
fn mistakes_are_named() {
    let error = Texts::new(&layers(&[("not a tag", "{}")])).err().unwrap();
    assert!(error.contains("not a tag"), "{error}");

    let broken = layers(&[("ru", "{}"), ("en", "{\n\"a\": oops}")]);
    let error = Texts::new(&broken).err().unwrap();
    assert!(error.contains("en") && error.contains("line 2"), "{error}");

    let nowhere = Locale {
        time_zone: "Europe/Nowhere".to_owned(),
        ..locale("en", false)
    };
    let error = Formats::new(&layers(&[("en", EN)]), &nowhere)
        .err()
        .unwrap();
    assert!(error.contains("Europe/Nowhere"), "{error}");
}

#[test]
fn an_accent_does_not_move_a_name_away() {
    let sorted = |names: &[&str], lang| {
        let mut names = names.to_vec();
        names.sort_by_key(|name| by_letters(name, lang));
        names.join(" ")
    };
    for (lang, names, expected) in [
        (
            "de",
            &["Zug", "Öl", "ostern", "Ofen"][..],
            "Ofen Öl ostern Zug",
        ),
        ("fr", &["été", "Fer", "Eau", "etat"], "Eau etat été Fer"),
        ("pl", &["mapa", "Łódź", "las", "Żaba"], "las Łódź mapa Żaba"),
        ("ru", &["Жук", "Ёлка", "Елка", "Еда"], "Еда Елка Ёлка Жук"),
        (
            "tr",
            &["Jale", "Işık", "Irmak", "Hava"],
            "Hava Irmak Işık Jale",
        ),
        ("zh-Hans", &["天气", "Weather", "日历"], "Weather 天气 日历"),
    ] {
        assert_eq!(sorted(names, lang), expected, "{lang}");
    }
}
