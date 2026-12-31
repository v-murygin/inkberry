//! Tasks in every theme, and what its buttons do. Every task here is invented.
#![cfg(feature = "scripts")]

#[path = "common/events.rs"]
#[expect(dead_code, reason = "a task has no events")]
mod events;
#[path = "common/pages.rs"]
mod pages;

use std::path::Path;
use std::time::{Duration, Instant};

use events::words;
use inkberry::job::run_job;
use inkberry::plugins::SIZES;
use inkberry_core::data::Sample;
use inkberry_core::input::{LONGEST_TASK, Line, MOST_DONE, MOST_OPEN};
use inkberry_core::job::{JobReply, JobRequest, PluginEvent};
use jiff::{SignedDuration, Timestamp};
use pages::{assert_it_fits, html, samples, summary};
use serde_json::{Value, json};

fn now() -> Timestamp {
    "2026-12-29T07:10:00Z".parse().unwrap()
}

fn sample(tasks: &[Line]) -> Sample {
    let sample = json!({
        "now": now(), "time_zone": "Europe/Berlin", "data": {}, "state": { "tasks": tasks }
    });
    serde_json::from_value(sample).unwrap()
}

/// Open tasks with these texts, numbered from 1.
fn open(texts: &[&str]) -> Vec<Line> {
    let texts = texts.iter().zip(1..);
    let line = |(text, id): (&&str, u64)| Line {
        id: 1_798_480_800_000 + id,
        text: (*text).to_owned(),
        done: None,
    };
    texts.map(line).collect()
}

fn done(task: &Line) -> Line {
    let done = Some(now() - SignedDuration::from_hours(1));
    Line {
        done,
        ..task.clone()
    }
}

fn everywhere(sample: &Sample) -> Vec<JobRequest> {
    pages::everywhere("tasks", sample)
}

/// A text of the plugin in the language of the request.
fn text(request: &JobRequest, key: &str, count: usize) -> String {
    let (_, texts) = &request.plugin.texts[0];
    let texts: Value = serde_json::from_str(texts).unwrap();
    let text = texts[key].as_str().unwrap();
    text.replace("{{count}}", &count.to_string())
}

fn draw(tasks: &[Line], event: PluginEvent) -> JobReply {
    let mut request = everywhere(&sample(tasks)).swap_remove(0);
    request.event = event;
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    run_job(program, &request).unwrap().0
}

fn lines(reply: &JobReply) -> Vec<Line> {
    serde_json::from_value(reply.state["tasks"].clone()).unwrap()
}

/// Presses the button for the item that it had before.
fn press(tasks: &[Line], button: &str) -> Vec<Line> {
    let item = draw(tasks, PluginEvent::Draw).items[button].clone();
    lines(&draw(tasks, action(button, item)))
}

fn action(button: &str, item: Value) -> PluginEvent {
    PluginEvent::Action {
        id: button.to_owned(),
        item: Some(item),
    }
}

#[test]
fn a_second_list_has_its_name() {
    for mut request in everywhere(&sample(&open(&["Bulbs"]))) {
        let name = text(&request, "name", 0);
        assert!(html(&request).contains(&format!("<b>{name}</b>")), "{name}");
        request.title = "W ".repeat(20).trim_end().to_owned();
        assert!(html(&request).contains(&format!("<b>{}</b>", request.title)));
        assert_it_fits(&request, "a long name");
    }
}

#[test]
fn done_and_later() {
    let [a, b, c] = &open(&["Bulbs", "Plumber", "Cake"])[..] else {
        unreachable!()
    };
    let ticked = |task: &Line| Line {
        done: Some(now()),
        ..task.clone()
    };
    let all = [a, b, c].map(Clone::clone);

    let once = press(&all, "done");
    assert_eq!(once, [ticked(a), b.clone(), c.clone()]);
    assert_eq!(press(&once, "done"), [ticked(a), ticked(b), c.clone()]);

    let once = press(&all, "later");
    assert_eq!(once, [b, c, a].map(Clone::clone));
    assert_eq!(press(&once, "later"), [c, a, b].map(Clone::clone));

    // Behind the last open one, not behind those that are done.
    let mixed = [done(a), b.clone(), c.clone(), done(a)];
    let expected = [done(a), c.clone(), b.clone(), done(a)];
    assert_eq!(press(&mixed, "later"), expected);
}

#[test]
fn an_unknown_task_ticks_nothing() {
    let tasks = open(&["Bulbs", "Plumber", "Cake"]);
    let tasks = [done(&tasks[0]), tasks[1].clone(), tasks[2].clone()];
    for item in [json!(7), json!(tasks[0].id), Value::Null, json!("x")] {
        for button in ["done", "later"] {
            let reply = draw(&tasks, action(button, item.clone()));
            assert_eq!(lines(&reply), tasks, "{button} {item}");
        }
    }
}

#[test]
fn items_name_the_first_open_task() {
    let tasks = open(&["Bulbs", "Plumber", "Cake"]);
    let items = |tasks: &[Line]| {
        let items = draw(tasks, PluginEvent::Draw).items;
        ["done", "later"].map(|button| items[button].as_u64())
    };
    assert_eq!(items(&tasks), [Some(tasks[0].id); 2]);
    assert_eq!(items(&tasks[..1]), [Some(tasks[0].id), None]);
    assert_eq!(items(&[done(&tasks[0])]), [None; 2]);
    assert_eq!(items(&[]), [None; 2]);
    let rest = [done(&tasks[0]), tasks[1].clone(), tasks[2].clone()];
    assert_eq!(items(&rest), [Some(tasks[1].id); 2]);
}

#[test]
fn the_list_in_words() {
    let home = &samples("tasks")[0];
    // The languages whose words this test knows.
    let is_known = |request: &JobRequest| matches!(&*request.locale.lang, "en" | "ru");
    for request in everywhere(home).into_iter().filter(is_known) {
        let words = words(&html(&request).replace("<span>", " "));
        let expected = match request.locale.lang.as_str() {
            "en" => {
                "| Tasks 5 left | Buy light bulbs | Call the plumber | Water the lemon tree | \
                 Return the books | Order a cake |"
            }
            _ => {
                "| Задачи Осталось 5 | Купить лампочки | Позвонить сантехнику | Полить лимон | \
                 Вернуть книги | Заказать торт |"
            }
        };
        assert!(words.contains(expected), "{words}");
        assert!(!words.contains("bottles"), "it is done");
    }
    let texts: Vec<_> = (1..=10).map(|n| format!("Task {n}.")).collect();
    let texts: Vec<_> = texts.iter().map(String::as_str).collect();
    for request in everywhere(&sample(&open(&texts))) {
        let html = html(&request);
        let shown = texts.iter().filter(|text| html.contains(**text)).count();
        let size = (request.surface.width, request.surface.height);
        let expected = if size == SIZES[0] { 5 } else { 9 };
        if size != SIZES[2] {
            assert_eq!(shown, expected, "{size:?}");
        }
        let more = format!(">+{}<", 10 - shown);
        assert_eq!(html.contains(&more), shown < 10, "{more} {size:?}");
        assert!(html.contains(&text(&request, "left", 10)));
    }
    for count in [1, 2, 5] {
        let sample = sample(&open(&texts[..count]));
        let expected = format!("Осталось {count}");
        assert!(
            everywhere(&sample)
                .iter()
                .any(|r| html(r).contains(&expected))
        );
    }
}

#[test]
fn an_empty_list() {
    let texts = open(&["Bulbs"]);
    for tasks in [vec![], vec![done(&texts[0])]] {
        for request in everywhere(&sample(&tasks)) {
            let html = html(&request);
            assert!(html.contains(&text(&request, "all_done", 0)));
            assert!(html.contains(&text(&request, "left", 0)));
        }
    }
    let mut never = sample(&[]);
    never.state.clear();
    for request in everywhere(&never) {
        assert_eq!(html(&request).trim(), "");
    }
}

#[test]
fn nothing_runs_off_the_page() {
    let some = |text: &str| text.chars().cycle().take(LONGEST_TASK).collect::<String>();
    for text in [
        some("Water the lemon tree and "),
        some("Электрификация всей страны и "),
        some("W"),
        some("Щ"),
        some("WWWWWWWWW "),
        some("Donaudampfschifffahrt"),
        some("给柠檬树浇水，"),
        some("国"),
    ] {
        for count in [1, 2, 5, MOST_OPEN] {
            for request in everywhere(&sample(&open(&vec![text.as_str(); count]))) {
                assert_it_fits(&request, &format!("{count} times {text}"));
            }
        }
    }
}

/// Chinese has no spaces, but a line can end after each of its signs, which are as wide as high.
#[test]
fn a_chinese_task_is_not_cut() {
    for count in [5, 13, 30] {
        let text: String = "给柠檬树浇水并买灯泡".chars().cycle().take(count).collect();
        for request in everywhere(&sample(&open(&[&text]))) {
            let html = html(&request);
            let (_, style) = html.split_once(".first div {").unwrap();
            let value = |name: &str| {
                let (_, value) = style.split_once(name).unwrap();
                let end = value.find(|c: char| c != '.' && !c.is_ascii_digit());
                value[..end.unwrap()].parse::<f64>().unwrap()
            };
            let (width, height) = (request.surface.width, request.surface.height);
            let rem = if height > width {
                width / 48
            } else {
                (width / 80).min(height / 45)
            };
            let room = f64::from(width) / f64::from(rem) - 4.8;
            let in_line = (room / value("font-size: ")).floor();
            let lines = (f64::from(u32::try_from(count).unwrap()) / in_line).ceil();
            let what = format!("{count} {} {:?}", request.theme, request.surface);
            assert!(lines <= value("line-clamp: "), "{what}");
        }
    }
}

#[test]
fn emoji_are_left_out() {
    let odd = open(&["Buy 🍞 bread", "Feed 🐈 the cat"]);
    let plain = open(&["Buy bread", "Feed the cat"]);
    for request in everywhere(&sample(&odd)) {
        let html = html(&request);
        let mut without = html.clone();
        for (odd, plain) in odd.iter().zip(&plain) {
            assert!(html.contains(&odd.text));
            without = without.replace(&odd.text, &plain.text);
        }
        let same = pages::picture(&request, &html) == pages::picture(&request, &without);
        assert!(same, "{}", request.theme);
    }
}

#[test]
fn a_full_list_is_cheap() {
    let long = "Water the lemon tree and all the others in the flat before we leave on Friday, ok";
    let mut tasks = open(&vec![&long[..LONGEST_TASK]; MOST_OPEN + MOST_DONE]);
    for task in &mut tasks[MOST_OPEN..] {
        *task = done(task);
    }
    let started = Instant::now();
    let reply = draw(&tasks, action("done", json!(tasks[0].id)));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(lines(&reply)[0].done, Some(now()));
}

#[test]
fn the_page_does_not_age() {
    let home = &samples("tasks")[0];
    let pages = |hours| {
        let now = home.now + SignedDuration::from_hours(hours);
        let sample = Sample {
            now,
            ..home.clone()
        };
        everywhere(&sample).iter().map(html).collect::<Vec<_>>()
    };
    assert!(pages(0) == pages(24 * 30));
}

#[test]
fn home_counts_them() {
    let mut home = samples("tasks").swap_remove(0);
    assert_eq!(summary("tasks", &home, "en"), ["5 left", "Buy light bulbs"]);
    let expected = ["Осталось 5", "Купить лампочки"];
    assert_eq!(summary("tasks", &home, "ru"), expected);
    let empty = &samples("tasks")[1];
    assert_eq!(summary("tasks", empty, "en"), ["All done", ""]);
    home.state.clear();
    assert_eq!(summary("tasks", &home, "en"), ["", ""]);
}
