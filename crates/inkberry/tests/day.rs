//! A day of the schedule in words, as sheets and as a strip, and the same from the scripts of the pages.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;

use inkberry::plugins::open_beside;
use inkberry::web::pages::Visit;
use inkberry_core::settings::{Hours, Screen, Weekday};
use jiff::civil::{Date, date, time};
use serde_json::json;

use common::{World, setup};

/// A Tuesday, the day of the tests' board.
const TODAY: Date = date(2026, 12, 29);

fn screen(id: &str, when: Option<Hours>) -> Screen {
    let mut screen = setup().settings.screens[1].clone();
    screen.id = id.to_owned();
    screen.name = Some(id.to_uppercase());
    screen.when = when;
    screen
}

fn hours(days: &[Weekday], from: i8, to: i8) -> Option<Hours> {
    Some(Hours {
        days: days.to_vec(),
        from: time(from, 0, 0, 0),
        to: time(to, 30, 0, 0),
    })
}

fn visit(screens: &[Screen]) -> Visit {
    let mut visit = World::new(setup()).visit("schedule");
    visit.state.setup.settings.screens = screens.to_vec();
    let note = open_beside(Path::new(""), "note").unwrap();
    let plugins = &mut visit.state.setup.plugins;
    plugins.insert("note".to_owned(), note.manifest.clone());
    Arc::make_mut(&mut visit.state.plugins).insert("note".to_owned(), Arc::new(note));
    visit
}

#[test]
fn a_day_in_a_sentence() {
    let all = &[][..];
    let day = |screens: &[Screen], lang: &str, turns| {
        let mut visit = visit(screens);
        visit.lang = lang.to_owned();
        visit.state.setup.settings.change_every_minutes = turns;
        visit.day(TODAY, "day.on.tue")
    };
    let night = [screen("a", hours(all, 22, 6))];
    let filled = [night[0].clone(), screen("b", None)];
    let both = [
        screen("a", hours(all, 0, 12)),
        screen("b", hours(&[Weekday::Tue], 10, 14)),
        screen("c", None),
    ];
    for (screens, turns, en, ru) in [
        (
            &[][..],
            0,
            "On Tuesdays the panel changes nothing by itself.",
            "По вторникам сама панель ничего не меняет.",
        ),
        (
            &both[2..],
            0,
            "On Tuesdays “C” all day.",
            "По вторникам весь день «C».",
        ),
        (
            &night,
            0,
            "On Tuesdays “A” from 22:00 to 06:30. The rest of the time the last picture stays.",
            "По вторникам с 22:00 до 06:30 «A». В остальное время остаётся последняя картинка.",
        ),
        (
            &filled,
            0,
            "On Tuesdays “A” from 22:00 to 06:30, the rest of the time “B”.",
            "По вторникам с 22:00 до 06:30 «A», в остальное время «B».",
        ),
        (
            &both,
            0,
            "On Tuesdays “A” until 12:30, “B” from 12:30 to 14:30, the rest of the time “C”.",
            "По вторникам до 12:30 «A», с 12:30 до 14:30 «B», в остальное время «C».",
        ),
        (
            &both,
            30,
            "On Tuesdays the plugins take turns every 30 min.: “A”, “B”, “C”. \
             Those with hours of their own join only then.",
            "По вторникам плагины сменяют друг друга каждые 30 мин.: «A», «B», «C». \
             Со своими часами только в эти часы.",
        ),
    ] {
        assert_eq!(day(screens, "en", turns), en);
        assert_eq!(day(screens, "ru", turns), ru);
    }
}

#[test]
fn when_a_plugin_comes() {
    let work = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
    ];
    let mut screens = [
        screen("a", hours(&work, 6, 9)),
        screen("b", hours(&[Weekday::Sat, Weekday::Mon], 22, 6)),
        screen("c", None),
        screen("d", None),
        screen("e", hours(&[], 6, 9)),
    ];
    let mut same = screen("f", hours(&[], 0, 0));
    same.when.as_mut().unwrap().to = time(0, 0, 0, 0);
    let when = |screens: &[Screen], turns| {
        let mut visit = visit(screens);
        visit.state.setup.settings.change_every_minutes = turns;
        let words = screens.iter().map(|its| visit.when(its));
        words.collect::<Vec<_>>()
    };
    let words = [
        "06:00–09:30, on weekdays",
        "22:00–06:30, Mon, Sat",
        "Whenever nothing else is scheduled",
        "Not in the schedule",
        "Not in the schedule",
    ];
    assert_eq!(when(&screens, 0), words);
    assert_eq!(when(&[same], 0), ["All day and night, every day"]);
    let mut waits = visit(&[Screen {
        plugin: "weather".to_owned(),
        rests_on: Some(TODAY),
        ..screens[0].clone()
    }]);
    waits.state.setup.settings.place = None;
    let its = &waits.state.setup.settings.screens[0];
    assert_eq!(waits.when(its), "No place chosen");
    waits.lang = "ru".to_owned();
    assert_eq!(waits.when(its), "Место не выбрано");

    screens[1].out = true;
    screens[2].rests_on = Some(TODAY);
    let words = [
        "06:00–09:30, on weekdays",
        "Not in the schedule",
        "Not shown today",
        "Takes turns with the others",
        "06:00–09:30, every day",
    ];
    assert_eq!(when(&screens, 30), words);
}

#[test]
fn a_strip_of_a_day() {
    let screens = [
        screen("a", hours(&[], 6, 12)),
        screen("b", hours(&[], 13, 13)),
        screen("c", None),
    ];
    let strip = visit(&screens).strip(TODAY, 720).to_string();
    let part = |from: &str, width: &str| {
        let part = format!("<svg x=\"{from}\" width=\"{width}\"");
        assert!(strip.contains(&part), "no {part} in {strip}");
    };
    part("0%", "25%"); // C until 06:00
    part("25%", "27.08%");
    part("54.17%", "2.08%");
    part("56.25%", "43.75%");
    assert!(strip.contains("<line class=\"stay\" x1=\"50%\" x2=\"50%\""));
    // Pictures only where they have the room, and C's only in its longest part.
    let pictures: Vec<_> = strip.split("href=\"").skip(1).collect();
    assert_eq!(pictures.len(), 2, "{strip}");
    let is_there = |name| strip.contains(&format!(">{name}</text>"));
    assert_eq!(["A", "B", "C"].map(is_there), [true, true, true], "{strip}");
    assert_eq!(strip.matches(">C</text>").count(), 1);
}

#[test]
fn one_that_waits_is_not_in_the_day() {
    let mut waits = screen("a", None);
    waits.plugin = "weather".to_owned();
    let mut visit = visit(&[waits, screen("b", None)]);
    visit.state.setup.settings.place = None;
    assert_eq!(visit.day(TODAY, "day.today"), "Today “B” all day.");
    let strip = visit.strip(TODAY, 720).to_string();
    assert!(strip.contains(">B</text>") && !strip.contains(">A</text>"));
    assert!(
        !visit
            .sheets(TODAY, None)
            .to_string()
            .contains("data-id=\"a\"")
    );
}

#[test]
fn a_blank_one_leaves_its_time_to_the_next() {
    let mut note = screen("a", None);
    note.plugin = "note".to_owned();
    let mut visit = visit(&[note, screen("b", None)]);
    let when = |visit: &Visit| {
        let screens = visit.state.setup.settings.screens.iter();
        screens.map(|its| visit.when(its)).collect::<Vec<_>>()
    };
    assert_eq!(visit.day(TODAY, "day.today"), "Today “B” all day.");
    assert_eq!(
        when(&visit),
        ["Nothing in it yet", "Whenever nothing else is scheduled"]
    );

    let message = json!({ "message": { "text": "Soup", "sent": "2026-12-29T06:00:00Z" } });
    let message = message.as_object().unwrap().clone();
    visit.state.states.insert("a".to_owned(), message);
    assert_eq!(visit.day(TODAY, "day.today"), "Today “A” all day.");
    assert_eq!(
        when(&visit),
        ["Whenever nothing else is scheduled", "Not in the schedule"]
    );
}

#[cfg(feature = "scripts")]
mod with_scripts {
    use std::fs;

    use inkberry::languages::LOCALES;
    use inkberry::web::pages::form::{self, Form};
    use inkberry_core::change::Change;
    use jiff::ToSpan;
    use rquickjs::{CatchResultExt, Context, Runtime};
    use serde::Deserialize;

    use super::*;

    /// What a browser has, as far as the three scripts ask for it at their start.
    const BROWSER: &str = "const room = {}, addEventListener = () => {};
        const document = {
            body: { dataset: {} }, addEventListener, querySelectorAll: () => [],
            querySelector: q => ({
                '#data': { textContent: DATA }, 'meta[name=clock]': { content: DIAL },
                '#silent': { querySelector: () => ({ addEventListener }) },
            })[q],
        };";
    const ASK: &str = "JSON.stringify([...DAYS].map((day, n) => ({
            cut: stretches(data, day).map(x => [x.from, x.to, x.who.map(i => i.id)]),
            words: dayWords(data, day, n ? texts.day.on[day] : texts.day.today),
            sheets: daySheets(data, day, data.on),
        })).concat({ when: data.list.map(i => when(i, data)) }))";

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Answer {
        Day {
            cut: Vec<(u32, u32, Vec<String>)>,
            words: String,
            sheets: String,
        },
        When {
            when: Vec<String>,
        },
    }

    /// Numbers that are the same in every run.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % end
        }

        fn one_in(&mut self, times: u64) -> bool {
            self.below(times) == 0
        }

        fn time(&mut self) -> jiff::civil::Time {
            let minute = match self.below(3) {
                0 => 0,
                1 => 5 * self.below(12),
                _ => self.below(60),
            };
            let hour = [0, self.below(24)][usize::from(!self.one_in(6))];
            time(hour as i8, minute as i8, 0, 0)
        }

        fn screen(&mut self, place: u64) -> Screen {
            let week = [
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
                Weekday::Sat,
                Weekday::Sun,
            ];
            let days = week[..]
                .iter()
                .filter(|_| self.one_in(2))
                .copied()
                .collect();
            let days = [days, Vec::new(), week.to_vec(), week[..5].to_vec()];
            let days = days[self.below(4) as usize].clone();
            let from = self.time();
            let to = match self.one_in(8) {
                true => from,
                false => self.time(),
            };
            let when = (!self.one_in(4)).then_some(Hours { days, from, to });
            let names = [
                "Weather",
                "A & \"B\"",
                "</script><script>",
                "Погода",
                "'{{ x }}'",
            ];
            let mut screen = screen(&format!("s-{place}"), when);
            screen.name = Some(names[self.below(5) as usize].to_owned());
            screen.out = self.one_in(6);
            screen.rests_on = self.one_in(5).then_some(TODAY);
            screen.plugin = match self.below(10) {
                0 => "gone",
                1..5 => "weather",
                5 => "note", // a blank one
                _ => "card",
            }
            .to_owned();
            screen
        }
    }

    /// Both write HTML, but escape other signs.
    fn plain(html: &str) -> String {
        let signs = [
            ("&#x2f;", "/"),
            ("&#x27;", "'"),
            ("&#34;", "\""),
            ("&quot;", "\""),
            ("&#60;", "<"),
            ("&lt;", "<"),
            ("&#62;", ">"),
            ("&gt;", ">"),
            ("&#38;", "&"),
            ("&amp;", "&"),
        ];
        let plain = |html: String, (from, to): &(&str, &str)| html.replace(from, to);
        signs.iter().fold(html.to_owned(), plain)
    }

    fn scripts(names: &[&str]) -> String {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("pages/js");
        let files = names.iter();
        let files = files.map(|file| fs::read_to_string(folder.join(file)).unwrap());
        files.collect::<Vec<_>>().join("\n")
    }

    /// What every page tells its scripts about the clock, for `BROWSER`.
    fn clock(visit: &Visit) -> String {
        let page = visit.fill("{% extends 'layout.html' %}", minijinja::context! {});
        let page = page.unwrap();
        let (_, rest) = page.split_once("<meta name=\"clock\" content=\"").unwrap();
        rest.split_once('"').unwrap().0.to_owned()
    }

    #[test]
    fn page_and_script_agree() {
        let files = scripts(&["site.js", "day.js", "sheets.js"]);
        let week = ["tue", "wed", "thu", "fri", "sat", "sun", "mon"];
        let runtime = Runtime::new().unwrap();
        let mut random = Random(20_261_229);
        let mut visit = visit(&[]);
        let place = visit.state.setup.settings.place.clone();
        for round in 0..300 {
            let count = random.below(7);
            let screens = (0..count).map(|place| random.screen(place)).collect();
            let settings = &mut visit.state.setup.settings;
            settings.screens = screens;
            // Without a place those with weather wait.
            settings.place = place.clone().filter(|_| !random.one_in(3));
            settings.change_every_minutes = [0, 0, 30][random.below(3) as usize];
            settings.twelve_hours = random.one_in(2);
            for (lang, _) in LOCALES {
                visit.lang = (*lang).to_owned();
                let on = visit.state.setup.settings.screens.first();
                let on = on.map(|its| its.id.clone());
                let data = visit.data(&[], serde_json::json!({ "on": on })).to_string();
                assert!(!data.contains('<'));
                let source = format!(
                    "(() => {{ const DATA = {}, DAYS = {}, DIAL = {};\n{BROWSER}\n{files}\n\
                     return {ASK}; }})()",
                    json!(data),
                    json!(week),
                    json!(clock(&visit)),
                );
                let context = Context::full(&runtime).unwrap();
                let answer: String = context.with(|context| {
                    let answer = context.eval(source).catch(&context);
                    answer.unwrap_or_else(|error| panic!("{error}\n{data}"))
                });
                let answers: Vec<Answer> = serde_json::from_str(&answer).unwrap();
                assert_eq!(answers.len(), 8);
                for (n, answer) in answers.into_iter().enumerate() {
                    let told = format!("{lang}, list {round}, day {n}: {data}");
                    let (cut, words, sheets) = match answer {
                        Answer::Day { cut, words, sheets } => (cut, words, sheets),
                        Answer::When { when } => {
                            let screens = visit.state.setup.settings.screens.iter();
                            // A plugin that has gone has no row of its own.
                            let screens = screens.zip(when).filter(|(its, _)| its.plugin != "gone");
                            for (screen, when) in screens {
                                assert_eq!(visit.when(screen), when, "{told}");
                            }
                            continue;
                        }
                    };
                    let day = TODAY + (n as i64).days();
                    let ours = visit.stretches(day).into_iter();
                    let ours: Vec<_> = ours.map(|its| (its.from, its.to, its.screens)).collect();
                    assert_eq!(ours, cut, "{told}");
                    let begin = match n {
                        0 => "day.today".to_owned(),
                        n => format!("day.on.{}", week[n]),
                    };
                    assert_eq!(visit.day(day, &begin), words, "{told}");
                    let ours = visit.sheets(day, on.as_deref()).to_string();
                    assert_eq!(plain(&ours), plain(&sheets), "{told}");
                }
            }
        }
    }

    /// Runs `ask` where the scripts read what is typed, with `GIVEN`.
    fn ask<T: serde::de::DeserializeOwned>(
        visit: &Visit,
        given: serde_json::Value,
        ask: &str,
    ) -> T {
        let source = format!(
            "(() => {{ const DATA = '{{}}', DIAL = {}, GIVEN = {given};\n{BROWSER}
             class ResizeObserver {{}} let onpageshow, onsubmit, onbeforeunload, onclick;\n{}
             return JSON.stringify({ask}); }})()",
            json!(clock(visit)),
            scripts(&["site.js", "form.js"])
        );
        let context = Context::full(&Runtime::new().unwrap()).unwrap();
        let answer: String = context.with(|context| {
            let answer = context.eval(source).catch(&context);
            answer.unwrap_or_else(|error| panic!("{error}"))
        });
        serde_json::from_str(&answer).unwrap()
    }

    /// What the program reads from a form with these hours.
    fn read(visit: &Visit, from: &str, to: &str) -> Option<[u32; 2]> {
        let mut form = form_urlencoded::Serializer::new(String::new());
        let fields = [("change", "screen"), ("id", "a"), ("plugin", "card")];
        form.extend_pairs(fields);
        form.extend_pairs([("when", "chosen"), ("from", from), ("to", to)]);
        let form = Form::parse(form.finish().as_bytes());
        let edit = form::read(&form, &visit.state, Some(TODAY)).ok()?;
        let Change::Screen { when, .. } = edit.change else {
            panic!("{edit:?}")
        };
        let hours = when.unwrap().unwrap();
        let minute = |time: jiff::civil::Time| time.hour() as u32 * 60 + time.minute() as u32;
        Some([hours.from, hours.to].map(minute))
    }

    fn with_clock(lang: &str, twelve_hours: bool) -> Visit {
        let mut visit = visit(&[screen("a", None)]);
        visit.lang = lang.to_owned();
        visit.state.setup.settings.lang = Some(lang.to_owned());
        visit.state.setup.settings.twelve_hours = twelve_hours;
        visit
    }

    /// A time that nobody has changed comes back as it was, whoever wrote it and whoever reads it.
    #[test]
    fn every_minute_comes_back() {
        for (lang, _) in LOCALES {
            for twelve_hours in [false, true] {
                let visit = with_clock(lang, twelve_hours);
                let field = |its: &minijinja::Value, name| its.get_attr(name).unwrap().to_string();
                let ours: Vec<[String; 2]> = (0..720)
                    .map(|minute| {
                        let time =
                            |minute: i16| time((minute / 60) as i8, (minute % 60) as i8, 0, 0);
                        let hours = Hours {
                            days: Vec::new(),
                            from: time(minute),
                            to: time(minute + 720),
                        };
                        let its = visit.fields(Some(&screen("a", Some(hours))));
                        [field(&its, "from"), field(&its, "to")]
                    })
                    .collect();
                for (minute, [from, to]) in (0..).zip(&ours) {
                    let read = read(&visit, from, to);
                    assert_eq!(read, Some([minute, minute + 720]), "{lang}: {from}, {to}");
                    let longest = if twelve_hours { 12 } else { 5 };
                    assert!(from.chars().count() <= longest, "{lang}: {from}");
                    assert!(to.chars().count() <= longest, "{lang}: {to}");
                }
                let day = "GIVEN.map(([from, to], m) => [
                    [hm(m), hm(m + 720)], [from, to].map(minutes), [hm(m), hm(m + 720)].map(minutes),
                ])";
                type Minute = ([String; 2], [Option<u32>; 2], [Option<u32>; 2]);
                let theirs: Vec<Minute> = ask(&visit, json!(ours), day);
                for ((minute, ours), (theirs, read, again)) in (0..).zip(ours).zip(theirs) {
                    assert_eq!(theirs, ours, "{lang}");
                    let both = [Some(minute), Some(minute + 720)];
                    assert_eq!((read, again), (both, both), "{lang}: {ours:?}");
                }
            }
        }
    }

    #[test]
    fn page_and_script_read_the_same() {
        const HALF: Option<u32> = Some(18 * 60 + 30);
        for (lang, typed) in [
            (
                "en",
                &[
                    ("6:30 PM", HALF),
                    ("6.30pm", HALF),
                    ("630 PM", HALF),
                    ("0630p", HALF),
                    ("6:30 p. m.", HALF),
                    ("pm 6,30", HALF),
                    ("18:30", HALF),
                    ("18.30", HALF),
                    ("1830", HALF),
                    ("6p", Some(18 * 60)),
                    ("6", Some(6 * 60)),
                    ("6:30", Some(6 * 60 + 30)),
                    ("6 a.m.", Some(6 * 60)),
                    ("12 AM", Some(0)),
                    ("12:05a", Some(5)),
                    ("12 PM", Some(12 * 60)),
                    ("12", Some(12 * 60)),
                    ("0", Some(0)),
                    ("24:00", Some(0)),
                    ("13 PM", None),
                    ("18:30 PM", None),
                    ("0 AM", None),
                    ("00:30 am", None),
                    ("24 PM", None),
                    ("25:00", None),
                    ("24:01", None),
                    ("6:75 PM", None),
                    ("6:3", None),
                    ("6:+5", None),
                    ("1+5", None),
                    ("6:", None),
                    ("6:30 XM", None),
                    ("6 PM 30", None),
                    ("+6", None),
                    ("half six", None),
                    ("PM", None),
                    ("", None),
                ][..],
            ),
            (
                "es",
                &[
                    ("6:30 p. m.", HALF),
                    ("6.30 P.M.", HALF),
                    ("12 a.m.", Some(0)),
                ],
            ),
            (
                "tr",
                &[
                    ("ÖS 6:30", HALF),
                    ("6.30 ös", HALF),
                    ("öö 12", Some(0)),
                    ("6:30 PM", HALF),
                ],
            ),
            (
                "zh-Hans",
                &[
                    ("下午6:30", HALF),
                    ("下午 6：30", HALF),
                    ("下午6时", Some(18 * 60)),
                    ("6时", Some(6 * 60)),
                    ("上午12时", Some(0)),
                    ("下午13时", None),
                ],
            ),
        ] {
            for twelve_hours in [false, true] {
                let visit = with_clock(lang, twelve_hours);
                let given: Vec<_> = typed.iter().map(|(typed, _)| *typed).collect();
                let theirs: Vec<Option<u32>> = ask(&visit, json!(given), "GIVEN.map(minutes)");
                for (&(typed, meant), theirs) in typed.iter().zip(theirs) {
                    assert_eq!(theirs, meant, "script, {lang}: {typed:?}");
                    let ours = read(&visit, typed, "0").map(|[from, _]| from);
                    assert_eq!(ours, meant, "program, {lang}: {typed:?}");
                }
            }
        }
    }
}
