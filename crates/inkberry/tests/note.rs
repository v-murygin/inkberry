//! Note in every theme. Every message here is invented.

#[path = "common/events.rs"]
#[expect(dead_code, reason = "a note has no events")]
mod events;
#[path = "common/pages.rs"]
mod pages;

use events::words;
use inkberry::plugins::SIZES;
use inkberry_core::data::Sample;
use inkberry_core::input::{LONGEST_NOTE, Note};
use inkberry_core::job::JobRequest;
use jiff::SignedDuration;
use pages::{assert_it_fits, html, picture, samples, summary};
use serde_json::json;

/// A sample with this message, sent on 23 December, a Wednesday, at 23:40 in Berlin.
fn sample(text: &str) -> Sample {
    let message = Note {
        text: text.to_owned(),
        sent: "2026-12-23T22:40:00Z".parse().unwrap(),
        until: None,
    };
    let sample = json!({
        "now": "2026-12-29T07:10:00Z", "time_zone": "Europe/Berlin", "data": {},
        "state": { "message": message }
    });
    serde_json::from_value(sample).unwrap()
}

fn everywhere(sample: &Sample) -> Vec<JobRequest> {
    pages::everywhere("note", sample)
}

/// The height of a line of the message in pixels.
fn line(request: &JobRequest) -> f64 {
    let html = html(request);
    let (_, style) = html.split_once(".message {").unwrap();
    let value = |name: &str| {
        let (_, value) = style.split_once(name).unwrap();
        let digits = value
            .trim_start()
            .split(|c: char| c != '.' && !c.is_ascii_digit());
        digits.into_iter().next().unwrap().parse::<f64>().unwrap()
    };
    let (width, height) = (request.surface.width, request.surface.height);
    let rem = if height > width {
        width / 48
    } else {
        (width / 80).min(height / 48)
    };
    value("font-size:") * value("line-height:") * f64::from(rem)
}

#[test]
fn a_message_in_words() {
    for sample in samples("note") {
        let message: Note = serde_json::from_value(sample.state["message"].clone()).unwrap();
        assert!(sample.words.contains_key("ru"));
        for request in everywhere(&sample) {
            let words = words(&html(&request));
            let text = sample.words.get(&request.locale.lang);
            let text = text.map_or(&message.text, |words| &words[&message.text]);
            let text = text.replace('\n', " | ").replace('\u{a0}', " ");
            assert!(words.contains(&format!("| {text} |")), "{words}");
        }
    }
    let message = sample("Soup is <b>&\nin the fridge");
    // The languages whose words this test knows.
    let is_known = |request: &JobRequest| matches!(&*request.locale.lang, "en" | "ru");
    for request in everywhere(&message).into_iter().filter(is_known) {
        let title = match request.locale.lang.as_str() {
            "en" => "| Note Wed 23 December 23:40 |",
            _ => "| Записка Ср, 23 декабря 23:40 |",
        };
        let words = words(&html(&request).replace("<span>", " "));
        for text in [title, "| Soup is <b>& | in the fridge |"] {
            assert!(words.contains(text), "{text}\n{words}");
        }
    }
}

#[test]
fn the_shorter_the_larger() {
    let text = "Bring the blue box from the cellar, please. ".repeat(4);
    let lines = [5, 40, LONGEST_NOTE].map(|letters| {
        let text: String = text.chars().take(letters).collect();
        let requests = everywhere(&sample(&text)).into_iter();
        requests.map(|request| line(&request)).collect::<Vec<_>>()
    });
    for (n, request) in everywhere(&sample(&text)).iter().enumerate() {
        let [short, middle, long] = [0, 1, 2].map(|length| lines[length][n]);
        let what = format!("{} {:?}", request.theme, request.surface);
        assert!(short > middle && middle > long, "{what}");
        assert!(long >= 40.0, "{what}: {long}");
        if (request.surface.width, request.surface.height) == SIZES[0] {
            assert!(middle >= 70.0, "{what}: {middle}");
        }
    }
}

/// Chinese has no spaces, but a line can end after each of its signs.
#[test]
fn chinese_letters_are_as_large_as_others() {
    let text = "汤在冰箱里，晚上八点回来。";
    for request in everywhere(&sample(text)) {
        let what = format!("{} {:?}", request.theme, request.surface);
        assert_it_fits(&request, text);
        if (request.surface.width, request.surface.height) == SIZES[0] {
            assert!(line(&request) >= 70.0, "{what}: {}", line(&request));
        }
    }
}

#[test]
fn nothing_runs_off_the_page() {
    let word: String = "Donaudampfschifffahrt".chars().cycle().take(160).collect();
    let some = |text: &str| text.chars().cycle().take(LONGEST_NOTE).collect::<String>();
    for text in [
        "W".repeat(LONGEST_NOTE),
        "Щ".repeat(LONGEST_NOTE),
        word,
        some("W "),
        some("Кратковременная командировка "),
        some("ЖЮЩ ШЫМ, "),
        some("mmmmmmmm "),
        some("汤在冰箱里，晚上八点回来。"),
        some("国"),
        format!("{0}\n{0}\n{0}\n{0}", "W".repeat(39)),
        "Bread\nMilk\nCoffee\nLight bulbs for the cellar".to_owned(),
    ] {
        for request in everywhere(&sample(&text)) {
            assert_it_fits(&request, &text);
        }
    }
}

#[test]
fn emoji_are_left_out() {
    for (text, drawn) in [("Soup 🍲 is ready", "Soup is ready"), ("생일 7", "… 7")] {
        for request in everywhere(&sample(text)) {
            let html = html(&request);
            assert!(html.contains(text));
            let plain = picture(&request, &html.replace(text, drawn));
            assert!(
                picture(&request, &html) == plain,
                "{} {text}",
                request.theme
            );
        }
    }
}

#[test]
fn without_a_message_there_is_nothing_to_show() {
    let mut empty = sample("Gone");
    empty.state.clear();
    for request in everywhere(&empty) {
        assert_eq!(html(&request).trim(), "");
    }
}

#[test]
fn the_page_does_not_age() {
    let sample = sample("Back at eight!");
    let at = |hours| {
        let sample = Sample {
            now: sample.now + SignedDuration::from_hours(hours),
            ..sample.clone()
        };
        let pages: Vec<_> = everywhere(&sample).iter().map(html).collect();
        pages
    };
    let first = at(0);
    for hours in [1, 24, 24 * 30] {
        assert!(at(hours) == first, "{hours}");
    }
}

#[test]
fn home_shows_when_and_how_it_begins() {
    let mut sample = sample("Soup is ready\nin the fridge");
    for (lang, day) in [("en", "23 Dec"), ("ru", "23 дек.")] {
        let expected = [day, "Soup is ready in the fridge"];
        assert_eq!(summary("note", &sample, lang), expected);
    }
    sample.now = "2026-12-23T22:50:00Z".parse().unwrap();
    assert_eq!(summary("note", &sample, "en")[0], "23:40");
    sample.state.clear();
    assert_eq!(summary("note", &sample, "en"), ["", ""]);
}
