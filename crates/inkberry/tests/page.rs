mod common;

use std::path::Path;

use common::request;
use inkberry::job::draw::{Picture, draw};
use inkberry::job::run_job;
use inkberry::job::template::{Filled, fill};
use inkberry::themes::THEMES;
use inkberry_core::Map;
use inkberry_core::data::{CalendarEvent, Calendars, MOST_EVENTS};
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Part, Surface};
use jiff::civil::date;
use jiff::{SignedDuration, Span, Timestamp};
use serde_json::{Value, json};

fn map(value: Value) -> Map {
    value.as_object().unwrap().clone()
}

fn fill_error(template: &str) -> String {
    match fill(&request(template), &Value::Null) {
        Ok(filled) => panic!("filled: {}", filled.html),
        Err(error) => error,
    }
}

fn page(html: &str, width: u32, height: u32, check: bool) -> Picture {
    let surface = Surface {
        width,
        height,
        palette: Palette::Spectra6,
    };
    draw(html, &surface, "en", check).unwrap()
}

#[test]
fn templates_format_values() {
    for (template, expected) in [
        ("{{ -5|degrees }}", "−5°"),
        ("{{ 19.1|speed }}", "19 km&#x2f;h"),
        ("{{ 19.1|speed(none) }}", "19 km&#x2f;h"),
        ("{{ 19.1|speed('ms') }}", "5 m&#x2f;s"),
        ("{{ 259|compass }}", "W"),
        ("{{ data.nothing|degrees }}", "–"),
        ("{{ data.unknown|degrees }}", "–"),
        ("{{ data.nothing|time }}", "–"),
        ("{{ data.nothing|date('full') }}", "–"),
        ("{{ data.nothing|number(1) }}", "–"),
        ("{{ now|time }}", "06:15"),
        ("{{ now|date('full') }}", "Tuesday 29 December"),
        ("{{ '2026-12-30'|date('weekday') }}", "Wed"),
        ("{{ now|date('weekday_long') }}", "Tuesday"),
        ("{{ now|date('day') }}", "29"),
        ("{{ now|date('month') }}", "December"),
        ("{{ now|date('day_month') }}", "29 Dec"),
        ("{{ now|date('month_year') }}", "December 2026"),
        ("{{ '2026-12-29T23:30:00Z'|date('iso') }}", "2026-12-30"),
        ("{{ data.nothing|date('iso') }}", "–"),
        ("{{ 1.5|number(1) }}", "1.5"),
        ("{{ panel.width }}", "200"),
        ("{{ theme }}", "colour"),
        // MiniJinja writes a boolean in Python's way.
        ("{{ panel.color }}", "True"),
        ("[{{ data.unknown }}]", "[]"),
        ("{{ settings.a }}{{ state.b }}{{ result.c }}", "123"),
    ] {
        let mut request = request(template);
        request.data = map(json!({ "nothing": null }));
        request.settings = map(json!({ "a": 1 }));
        request.state = map(json!({ "b": 2 }));
        let filled = fill(&request, &json!({ "c": 3 })).unwrap();
        assert_eq!(filled.html, expected, "{template}");
        assert_eq!(filled.problems, [""; 0], "{template}");
    }
}

#[test]
fn templates_say_when_an_event_is() {
    let mut request = request(
        "{% for event in data.calendars.events %}{{ event|event_day }}, {{ event|event_time }}; {% endfor %}",
    );
    let event = |first: &str, last: &str, start: Option<&str>, end: Option<&str>| {
        json!({
            "calendar": "Home", "title": "", "location": null, "first": first, "last": last,
            "start": start, "end": end
        })
    };
    let (start, end) = ("2026-12-29T23:00:00Z", "2026-12-30T00:30:00Z");
    request.now = "2026-12-28T23:30:00Z".parse().unwrap(); // it is the 29th in Berlin
    request.data = map(
        json!({ "calendars": { "names": ["Home"], "missing": [], "events": [
        event("2026-12-27", "2027-01-02", None, None),
        event("2026-12-30", "2026-12-30", Some(start), Some(end)),
    ] } }),
    );
    assert_eq!(
        filled(&request).0,
        "Today, until 2\u{a0}Jan; Tomorrow, 00:00–01:30; "
    );
    // On a page about the 2nd, the first one lasts all day.
    request.plugin.template = "{{ data.calendars.events[0]|event_time('2027-01-02') }}".to_owned();
    assert_eq!(filled(&request).0, "all day");
    let error = fill_error("\n{{ 'Dentist'|event_day }}");
    assert!(error.starts_with("template.html, line 2: "), "{error}");
}

/// Whatever plugin it is, by us or by others.
#[test]
fn templates_follow_the_clock_of_the_user() {
    let template =
        "{{ now|time }}, {{ data.at|time }}, {{ data.event|event_time }}, {{ panel.clock }}";
    let mut request = request(template);
    request.data = map(json!({ "at": "2026-12-29T17:00:00Z", "event": {
        "calendar": "Home", "title": "", "location": null, "first": "2026-12-29", "last": "2026-12-29",
        "start": "2026-12-29T08:00:00Z", "end": "2026-12-29T09:30:00Z"
    } }));
    assert_eq!(filled(&request).0, "06:15, 18:00, 09:00–10:30, 24");
    request.locale.twelve_hours = true;
    let page = filled(&request).0.replace('\u{202f}', " ");
    assert_eq!(page, "6:15 AM, 6 PM, 9 AM–10:30 AM, 12");
}

/// What the template gives, and the page and the pages of the reply.
fn filled(request: &JobRequest) -> (String, (usize, usize)) {
    let filled = fill(request, &Value::Null).unwrap();
    (filled.html, (filled.page, filled.pages))
}

const LIST: &str = "{% set list = paged(data.list, 8) -%}
    {{ list.rows|join(' ') }}, {{ list.page }}/{{ list.pages }}";

#[test]
fn a_list_is_divided() {
    let mut paged = request(LIST);
    paged.data = map(json!({ "list": (1..=17).collect::<Vec<_>>() }));
    for (page, expected) in [
        (0, "1 2 3 4 5 6 7 8, 1/3"),
        (1, "9 10 11 12 13 14 15 16, 2/3"),
        (2, "17, 3/3"),
    ] {
        paged.page = page;
        assert_eq!(filled(&paged), (expected.to_owned(), (page, 3)));
    }

    let mut without = request("Page");
    without.page = 2;
    assert_eq!(filled(&without), ("Page".to_owned(), (0, 1)));
}

#[test]
fn a_page_that_is_gone_is_the_last_one() {
    let mut request = request(LIST);
    request.page = 5;
    for (rows, expected, page) in [
        (17, "17, 3/3", (2, 3)),
        (16, "9 10 11 12 13 14 15 16, 2/2", (1, 2)),
        (0, ", 1/1", (0, 1)),
    ] {
        request.data = map(json!({ "list": (1..=rows).collect::<Vec<_>>() }));
        assert_eq!(filled(&request), (expected.to_owned(), page), "{rows}");
    }
}

#[test]
fn a_page_is_divided_once() {
    for (template, expected) in [
        ("<p>\n{{ paged([1], 1) }}{{ paged([1], 1) }}", "once"),
        ("<p>\n{{ paged([1], 0) }}", "at least one"),
    ] {
        let error = fill_error(template);
        assert!(error.starts_with("template.html, line 2: "), "{error}");
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn days_follow_the_clock_of_the_place() {
    let days = "{{ day(-1) }} {{ day(0) }} {{ day(1) }} {{ day(2) }}";
    let mut request = request(days);
    for (now, expected) in [
        (
            "2026-12-29T23:30:00Z",
            "2026-12-29 2026-12-30 2026-12-31 2027-01-01",
        ),
        (
            "2026-12-31T23:30:00Z",
            "2026-12-31 2027-01-01 2027-01-02 2027-01-03",
        ),
    ] {
        request.now = now.parse().unwrap();
        assert_eq!(filled(&request).0, expected);
    }
    for template in [
        "\n{{ day(9000000) }}",
        "\n{{ month(200000) }}",
        "\n{{ 'soon'|days_until }}",
    ] {
        let error = fill_error(template);
        assert!(error.starts_with("template.html, line 2: "), "{error}");
    }
}

#[test]
fn days_until_a_date() {
    // It is the 30th in Berlin.
    let now = "2026-12-29T23:30:00Z";
    for (date, expected) in [
        ("'2026-12-30'", "0"),
        ("'2027-01-01'", "2"),
        ("'2026-12-28'", "-2"),
        ("'2028-02-29'", "426"),
        ("'2026-12-30T23:30:00Z'", "1"),
        ("''", "None"),
        ("none", "None"),
        ("data.day", "None"),
    ] {
        let mut request = request(&format!("{{{{ {date}|days_until }}}}"));
        request.now = now.parse().unwrap();
        assert_eq!(filled(&request).0, expected, "{date}");
    }
    let year = request("{{ '2027-06-19'|date('long_year') }}");
    assert_eq!(filled(&year).0, "19 June 2027");
}

#[test]
fn a_summary_counts_days_but_has_no_pages() {
    let mut request = request("{{ tiles[0].fact }}");
    let mut fact = |summary: &str| {
        request.parts = vec![Part {
            title: "Calendar".to_owned(),
            button: None,
            presses: 1,
            summary: Some(summary.to_owned()),
            texts: Vec::new(),
            settings: Map::new(),
            state: Map::new(),
            data: Map::new(),
            place: None,
            time_zone: None,
            imperial: None,
        }];
        let filled = fill(&request, &Value::Null).unwrap();
        (filled.html, filled.problems)
    };
    assert_eq!(fact("{{ day(1) }}"), ("2026-12-30".to_owned(), vec![]));
    let days = fact("{{ '2027-01-01'|days_until }}");
    assert_eq!(days, ("3".to_owned(), vec![]));
    let (html, problems) = fact("{{ paged([1], 1).page }}");
    assert_eq!((html.as_str(), problems.len()), ("", 1));
    assert!(problems[0].contains("unknown function"), "{problems:?}");
}

#[test]
fn months_are_whole_weeks() {
    let months = |region: &str, now: &str, month: i32| {
        let mut request = request(&format!(
            "{{% set month = month({month}) %}}{{{{ month.first }}}}: \
             {{% for week in month.weeks %}}{{{{ week|length }}}} {{% endfor %}}\
             {{{{ month.weeks[0][0] }}}} {{{{ month.weeks[-1][-1] }}}}",
        ));
        request.locale.region = Some(region.to_owned());
        request.now = now.parse().unwrap();
        filled(&request).0
    };
    let now = "2026-12-29T05:15:00Z";
    for (region, now, month, expected) in [
        ("DE", now, 0, "2026-12-01: 7 7 7 7 7 2026-11-30 2027-01-03"),
        ("US", now, 0, "2026-12-01: 7 7 7 7 7 2026-11-29 2027-01-02"),
        ("DE", now, 2, "2027-02-01: 7 7 7 7 2027-02-01 2027-02-28"),
        (
            "DE",
            "2027-01-31T12:00:00Z",
            1,
            "2027-02-01: 7 7 7 7 2027-02-01 2027-02-28",
        ),
    ] {
        assert_eq!(months(region, now, month), expected);
    }
}

/// As many events as there can be, over the 90 days that are fetched.
fn a_thousand_events(from: Timestamp) -> Calendars {
    let events = (0..MOST_EVENTS as i64).map(|n| {
        let first = date(2026, 8, 1) + Span::new().days(n * 90 / MOST_EVENTS as i64);
        CalendarEvent {
            calendar: "Work".to_owned(),
            title: format!("A meeting with number {n}"),
            location: Some("The large room".to_owned()),
            first,
            last: first,
            start: Some(from + SignedDuration::from_hours(n)),
            end: None,
        }
    });
    Calendars::new(vec![("Work".to_owned(), Some(events.collect()))])
}

/// Ten times the work of the page fits into the limit of one.
#[test]
fn a_thousand_events_are_cheap() {
    let mut request = request(
        "{% set list = paged(data.calendars.events, 8) %}
        {% for _ in range(settings.times) %}
        {% for event in list.rows %}
        <p>{{ event.first|date('weekday') }} {{ event.start|time }} {{ event.title }}</p>
        {% endfor %}
        {% for week in month(0).weeks %}
        {% set events = data.calendars.events|selectattr('first', 'le', week[6])
            |selectattr('last', 'ge', week[0]) %}
        {% for day in week %}
        <p>{{ day|date('day') }}
        {% for event in events|selectattr('first', 'le', day)
            |selectattr('last', 'ge', day) %}{{ event.title }}{% endfor %}</p>
        {% endfor %}
        {% endfor %}
        {% endfor %}",
    );
    request.now = "2026-08-01T05:00:00Z".parse().unwrap(); // six weeks for a week from Monday on
    let calendars = a_thousand_events(request.now);
    request.data = map(json!({ "calendars": calendars }));
    request.settings = map(json!({ "times": 10 }));
    let (html, _) = filled(&request);
    assert_eq!(html.matches("<p>").count(), 10 * (8 + 42));
    assert!(html.contains("A meeting with number 400"));

    request.settings = map(json!({ "times": 1 }));
    let (reply, _) = run_job(Path::new(env!("CARGO_BIN_EXE_inkberry")), &request).unwrap();
    assert_eq!((reply.width, reply.pages), (200, MOST_EVENTS.div_ceil(8)));
}

#[test]
fn templates_and_scripts_see_the_view() {
    let mut request = request("[{{ view }}]");
    for (view, expected) in [(Some("hours"), "[hours]"), (None, "[]")] {
        request.view = view.map(str::to_owned);
        let filled = fill(&request, &Value::Null).unwrap();
        assert_eq!(filled.html, expected);
    }
}

#[test]
fn texts_are_escaped_and_missing_ones_reported() {
    let template = "{{ data.name }} {{ t('events', count=2) }} {{ t('lost') }}";
    let mut request = request(template);
    request.data = map(json!({ "name": "<b>A & B</b>" }));
    let texts = json!({ "events_one": "{{count}} event", "events_other": "{{count}} events" });
    request.plugin.texts = vec![("en".to_owned(), texts.to_string())];
    let Filled { html, problems, .. } = fill(&request, &Value::Null).unwrap();
    assert_eq!(html, "&lt;b&gt;A &amp; B&lt;&#x2f;b&gt; 2 events lost");
    assert_eq!(problems, ["missing text: lost"]);
}

#[test]
fn the_chosen_language_is_used() {
    let mut request = request("{{ now|date('full') }}");
    request.locale.lang = "ru".to_owned();
    let filled = fill(&request, &Value::Null).unwrap();
    assert_eq!(filled.html, "Вторник, 29 декабря");
}

#[test]
fn template_mistakes_name_the_line() {
    for template in [
        "<p>\n{{ 1|shine }}",
        "<p>\n{% if %}",
        "<p>\n{{ 'cold'|degrees }}",
        "<p>\n{{ 'today'|date('full') }}",
        "<p>\n{{ now|date('wide') }}",
    ] {
        let error = fill_error(template);
        assert!(error.starts_with("template.html, line 2: "), "{error}");
    }
    let unknown_filter = fill_error("{{ 1|shine }}");
    assert!(unknown_filter.contains("shine"), "{unknown_filter}");
}

#[test]
fn too_many_digits_are_refused() {
    let error = fill_error("{{ 1.5|number(10) }}");
    assert!(
        error.contains("line 1") && error.contains("digits"),
        "{error}"
    );
}

#[test]
fn endless_work_is_refused() {
    let error = fill_error(
        "{% for a in range(10000) %}{% for b in range(10000) %}{% endfor %}{% endfor %}",
    );
    assert_eq!(error, "the template does too much work");
}

#[test]
fn a_page_starts_white_without_margins() {
    let html = r#"<div style="width:10px;height:10px;background:red"></div>"#;
    let picture = page(html, 20, 20, true);
    assert_eq!(picture.rgba.len(), 20 * 20 * 4);
    assert_eq!(picture.rgba[..4], [255, 0, 0, 255]);
    assert_eq!(picture.rgba[20 * 20 * 4 - 4..], [255; 4]);
    assert_eq!(picture.problems, [""; 0]);
}

/// Without the empty rows, because the first font decides how high the text stands.
#[test]
fn a_font_that_lacks_a_character_gives_way_to_inter() {
    let draw = |font: &str, text: &str| {
        let html = format!(r#"<div style="font: 40px '{font}'">{text}</div>"#);
        let picture = page(&html, 300, 100, true);
        assert_eq!(picture.problems, [""; 0], "{font}");
        let rows = picture.rgba.chunks(300 * 4).map(<[u8]>::to_vec);
        rows.filter(|row| row.iter().any(|&shade| shade < 255))
            .collect::<Vec<_>>()
    };
    for theme in THEMES {
        let is_inters = |text| draw(theme.font, text) == draw("Inter", text);
        for (text, is_missing) in [
            ("Погода", false),
            ("Їжак", false),
            ("Weather", false),
            ("Αθήνα", theme.name != "board"),
        ] {
            assert_eq!(is_inters(text), is_missing, "{} {text}", theme.font);
        }
    }
}

#[test]
fn both_alphabets_and_the_signs_are_in_the_font() {
    let html = "<p>AZaz АЯаяЁё ІіЇїЄєҐґ ΑΩαω 0123456789 −–—…°%/·←→↑↓№€</p>";
    assert_eq!(page(html, 800, 100, true).problems, [""; 0]);
}

#[test]
fn missing_characters_never_become_boxes() {
    for (html, same_as) in [
        ("<p>Hi 😀</p>", "<p>Hi </p>"),
        ("<p>일본 1</p>", "<p>… 1</p>"),
        ("<p>1️⃣ 10</p>", "<p>1 10</p>"),
        ("<p>Room\u{fffc} 5</p>", "<p>Room 5</p>"),
        ("<p>a\u{b}b\u{85}c\u{1680}d</p>", "<p>a b c d</p>"),
        (
            "<p>a\u{115f}\u{1160}\u{3164}\u{ffa0}\u{1bca0}\u{1bca1}\u{1bca2}\u{1bca3}b</p>",
            "<p>ab</p>",
        ),
        (
            r#"<svg viewBox="0 0 90 9"><text y="8">Hi 일본</text></svg>"#,
            r#"<svg viewBox="0 0 90 9"><text y="8">Hi …</text></svg>"#,
        ),
    ] {
        let picture = page(html, 200, 100, false);
        assert!(
            picture.rgba == page(same_as, 200, 100, false).rgba,
            "{html}"
        );
        assert_eq!(picture.problems, [""; 0]);
    }
}

#[test]
fn an_escaped_missing_character_is_refused() {
    let surface = request("").surface;
    for html in [
        "<p>Hi &#128512;</p>",
        r#"<style>p::after { content: "\1F600" }</style><p>Hi</p>"#,
    ] {
        let error = draw(html, &surface, "en", false).err();
        let expected = "an escape names what the font lacks: 😀";
        assert_eq!(error.as_deref(), Some(expected), "{html}");
    }
}

#[test]
fn silent_failures_are_reported() {
    for (html, expected) in [
        ("<p>Hi 😀</p>", "no character in the font: 😀"),
        ("<p>일 1️⃣</p>", r"no character in the font: 일 \u{20e3}"),
        (r#"<img src="photo">"#, "missing picture: photo"),
        (
            "<style>p { colr: red }</style><p>a</p>",
            "ignored CSS: colr",
        ),
        (
            r#"<p style="font-family: Papyrus">a</p>"#,
            "missing font: Papyrus",
        ),
        (
            r#"<div style="margin-left:150px;width:80px;height:9px"></div>"#,
            "runs off the page by 30 px on the right",
        ),
        (
            r#"<div style="margin-top:95px;height:10px"></div>"#,
            "runs off the page by 5 px at the bottom",
        ),
        (
            r#"<div style="margin-left:-20px;height:10px"></div>"#,
            "runs off the page by 20 px on the left",
        ),
        (
            r#"<div style="width:20px;white-space:nowrap">———————————————</div>"#,
            "runs off the page by 40 px on the right",
        ),
    ] {
        assert_eq!(page(html, 200, 100, true).problems, [expected], "{html}");
    }
}

#[test]
fn turned_and_scaled_boxes_are_measured_as_drawn() {
    for (style, expected) in [
        (
            "width:300px;height:9px;transform:scale(.5);transform-origin:0 0",
            None,
        ),
        (
            "width:150px;height:9px;transform:scale(2);transform-origin:0 0",
            Some("100 px on the right"),
        ),
        (
            "width:150px;height:9px;transform:rotate(90deg);transform-origin:9px 0",
            Some("41 px at the bottom"),
        ),
    ] {
        let html = format!(r#"<div style="{style}"></div>"#);
        let expected = expected.map(|by| format!("runs off the page by {by}"));
        let problems = page(&html, 200, 100, true).problems;
        assert_eq!(problems, Vec::from_iter(expected), "{style}");
    }
}

#[test]
fn a_pixel_over_the_edge_is_forgiven() {
    let problems = |width: u32| {
        let html = format!(r#"<div style="width:{width}px;height:9px"></div>"#);
        page(&html, 200, 100, true).problems
    };
    assert_eq!(problems(201), [""; 0]);
    assert_eq!(problems(202), ["runs off the page by 2 px on the right"]);
}

#[test]
fn a_text_counts_where_it_stands_in_its_box() {
    for (html, expected) in [
        (
            r#"<div style="text-indent:190px;white-space:nowrap">———</div>"#,
            "runs off the page by 38 px on the right",
        ),
        (
            r#"<div style="height:90px;line-height:30px">1<br>2<br>3<br>4<br>5</div>"#,
            "runs off the page by 45 px at the bottom",
        ),
    ] {
        assert_eq!(page(html, 200, 100, true).problems, [expected], "{html}");
    }
}
