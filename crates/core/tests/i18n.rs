use std::path::Path;

use inkberry_core::Map;
use inkberry_core::i18n::{Formats, Locale, Texts, first_weekday};
use jiff::Timestamp;
use jiff::civil::{Weekday, date};
use serde_json::{Value, json};

const EN: &str = include_str!("../../../locales/en.json");
const RU: &str = include_str!("../../../locales/ru.json");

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
    }
}

fn english(imperial: bool) -> Formats {
    Formats::new(&layers(&[("en", EN)]), &locale("en", imperial)).unwrap()
}

fn russian() -> Formats {
    Formats::new(&layers(&[("ru", RU), ("en", EN)]), &locale("ru", false)).unwrap()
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
    for (formats, day_month, month_year) in [
        (english(false), "1 May", "May 2026"),
        (russian(), "1 мая", "Май 2026"),
    ] {
        assert_eq!(formats.day_month(may), day_month);
        assert_eq!(formats.month_year(may), month_year);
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

    assert_eq!(en.speed(19.1), "19 km/h");
    assert_eq!(ru.speed(19.1), "19 км/ч");
    assert_eq!(imperial.speed(19.1), "12 mph");

    assert_eq!(en.number(1234.5, 1), "1234.5");
    assert_eq!(ru.number(1234.5, 1), "1234,5");
    assert_eq!(en.number(-0.04, 1), "0.0");

    assert_eq!(en.compass(259.0), "W");
    assert_eq!(en.compass(359.0), "N");
    assert_eq!(en.compass(-10.0), "N");
    assert_eq!(ru.compass(225.0), "ю.-з.");
}

#[test]
fn all_languages_have_the_same_keys() {
    let keys = |json: &str| {
        let mut keys = Vec::new();
        collect_keys("", &serde_json::from_str(json).unwrap(), &mut keys);
        keys.sort();
        keys
    };
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let files = |folder: &Path| {
        let files = std::fs::read_dir(folder).unwrap();
        files.map(|file| file.unwrap().path()).collect::<Vec<_>>()
    };
    let plugins = files(&root.join("plugins"));
    let folders = plugins.iter().map(|plugin| plugin.join("locales"));
    let folders = folders.filter(|folder| folder.is_dir());
    for folder in folders.chain([root.join("locales")]) {
        let english = std::fs::read_to_string(folder.join("en.json")).unwrap();
        for path in files(&folder) {
            let json = std::fs::read_to_string(&path).unwrap();
            assert_eq!(keys(&json), keys(&english), "{}", path.display());
        }
    }
}

fn collect_keys(prefix: &str, value: &Value, keys: &mut Vec<String>) {
    match value.as_object() {
        Some(object) => {
            for (key, value) in object {
                collect_keys(&format!("{prefix}.{key}"), value, keys);
            }
        }
        None => keys.push(prefix.to_owned()),
    }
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
