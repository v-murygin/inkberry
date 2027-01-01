//! The list of what is wrong now, and its words.

#[path = "common/site.rs"]
mod common;
#[path = "common/server.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod server;
#[path = "common/supply.rs"]
mod supply;

use std::sync::Arc;
use std::time::Duration;

use inkberry::fetch::{ErrorKind, FetchError, Live, Reach};
use inkberry::languages::LOCALES;
use inkberry::plugins::Refused;
use inkberry::problems::{Cause, Kind, Problem, Remedy, Topic, is_offline, note, remedy, touches};
use inkberry::web::pages::words::{Trouble, problem};
use inkberry::web::site::State;
use inkberry_core::app::{Feed, Setup};
use inkberry_core::data::Place;
use inkberry_core::job::JobError;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{Calendar, Link, Screen, Secret, Source};
use jiff::Timestamp;
use serde_json::{Value, json};

use common::{World, setup};
use server::{reply, serve};

fn time(time: &str) -> Option<Timestamp> {
    Some(time.parse().unwrap())
}

#[test]
fn a_problem_keeps_its_first_time() {
    let (first, later) = (time("2026-12-29T07:00:00Z"), time("2026-12-29T08:00:00Z"));
    let mut problems = Vec::new();
    let mut note = |topic: Topic, cause: Option<(Kind, &str)>, now| {
        let cause = cause.map(|(kind, text)| Cause::new(kind, text));
        note(&mut problems, topic, cause, None, now);
        let problems = problems.iter();
        let problems = problems.map(|its| (its.topic.clone(), its.cause.text.clone(), its.since));
        problems.collect::<Vec<_>>()
    };
    let bus = || Topic::Screen("bus".to_owned());
    note(bus(), Some((Kind::TookTooLong, "too slow")), first);
    note(Topic::Panel, Some((Kind::Plain, "not ready")), None);
    let found = note(bus(), Some((Kind::TooMuchMemory, "too much memory")), later);
    let expected = [
        (bus(), "too much memory".to_owned(), first),
        (Topic::Panel, "not ready".to_owned(), None),
    ];
    assert_eq!(found, expected);
    assert_eq!(note(bus(), None, later), expected[1..]);
    assert_eq!(note(bus(), None, later), expected[1..]);
    let again = Some((Kind::Mistake, "again"));
    assert_eq!(note(bus(), again, later)[1].2, later);
}

#[test]
fn every_error_has_its_kind() {
    for (error, kind) in [
        (JobError::TimedOut, Kind::TookTooLong),
        (JobError::TooMuchMemory, Kind::TooMuchMemory),
        (JobError::Crashed, Kind::Stopped),
        (JobError::Failed("line 3".to_owned()), Kind::Mistake),
        (JobError::NotConfined, Kind::NotConfined),
        (JobError::NotStarted("no memory".to_owned()), Kind::Stopped),
    ] {
        assert_eq!(Cause::from(&error), Cause::new(kind, error.to_string()));
    }
    for (error, kind) in [
        (ErrorKind::Status(404), Kind::Gone),
        (ErrorKind::Status(410), Kind::Gone),
        (ErrorKind::Status(401), Kind::Forbidden),
        (ErrorKind::Status(403), Kind::Forbidden),
        (ErrorKind::Status(500), Kind::NoAnswer),
        (ErrorKind::OtherType, Kind::Unreadable),
        (ErrorKind::OtherSite, Kind::Unreadable),
        (ErrorKind::Refused, Kind::Mistake),
        (ErrorKind::TooLarge, Kind::Unreadable),
        (ErrorKind::BeforeTheEnd, Kind::NoAnswer),
        (ErrorKind::TooSlow, Kind::NoAnswer),
        (ErrorKind::NoAnswer, Kind::NoAnswer),
    ] {
        let text = "a.example: no".to_owned();
        let cause = Cause::new(kind, text.clone());
        assert_eq!(Cause::from(FetchError::new(error, text)), cause);
    }
}

/// `card` with a source at this address, which can have the setting `text` in it.
fn with_source(url: &str) -> Setup {
    let mut setup = setup();
    let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
    card.sources = serde_json::from_value(json!([
        { "name": "rates", "url": url, "format": "json", "every": "1h" }
    ]))
    .unwrap();
    setup.settings.screens.truncate(2);
    setup
}

fn rates() -> Feed {
    Feed::Source {
        screen: "one".to_owned(),
        name: "rates".to_owned(),
    }
}

fn write(setup: &mut Setup, screen: usize, key: &str, value: Value) {
    let settings = &mut setup.settings.screens[screen].settings;
    settings.insert(key.to_owned(), value);
}

#[test]
fn every_failure_has_its_kind() {
    let server = serve(|path, _| match path {
        "/gone" => reply("404 Not Found", ""),
        "/closed" => reply("403 Forbidden", ""),
        "/broken" => reply("500 Internal Server Error", ""),
        "/page" => reply("200 OK\r\nContent-Type: text/html", "<html>"),
        "/words" => reply("200 OK\r\nContent-Type: application/json", "words"),
        "/large" => {
            let large = " ".repeat(6 << 20);
            reply("200 OK\r\nContent-Type: application/json", &large)
        }
        _ => reply("200 OK\r\nContent-Type: application/json", "{}"),
    });
    let fetch = Live::new(Reach::ThisComputerToo, Duration::from_secs(10));
    let supply = supply::live(Arc::new(fetch));
    let ask = |setup: &Setup| {
        let delivery = supply(&rates(), setup, None);
        let mut problems = delivery.problems.into_iter();
        let kind = problems.next().map(|(topic, cause)| {
            assert_eq!(topic, Topic::Data(rates()));
            cause.kind
        });
        assert_eq!(
            (problems.next(), delivery.value.is_none()),
            (None, kind.is_some())
        );
        kind
    };
    for (path, kind) in [
        ("/gone", Some(Kind::Gone)),
        ("/closed", Some(Kind::Forbidden)),
        ("/broken", Some(Kind::NoAnswer)),
        ("/page", Some(Kind::Unreadable)),
        ("/words", Some(Kind::Unreadable)),
        ("/large", Some(Kind::Unreadable)),
        ("/good", None),
    ] {
        let setup = with_source(&format!("{}{path}", server.url));
        assert_eq!(ask(&setup), kind, "{path}");
    }
    assert_eq!(
        ask(&with_source("http://127.0.0.1:9/")),
        Some(Kind::NoAnswer)
    );
    for url in ["http://127.0.0.1:9/?key={{text}}", "http://{{text}}/"] {
        let mut setup = with_source(url);
        write(&mut setup, 1, "text", json!(""));
        assert_eq!(ask(&setup), Some(Kind::Setting), "{url}");
    }

    let mut setup = setup();
    setup.settings.place = None;
    let delivery = supply(&Feed::Weather(None), &setup, None);
    assert_eq!(delivery.problems[0].1.kind, Kind::Setting);
}

/// Two calendars, a second weather in Hamburg, and what shows one, two or all calendars.
fn full() -> Setup {
    let mut setup = with_source("https://rates.example/latest?key={{text}}");
    let calendar = |name: &str| Calendar {
        name: name.to_owned(),
        source: Source::Link(Link::new("https://calendars.example/secret/basic.ics").unwrap()),
    };
    setup.settings.calendars = vec![calendar("Work"), calendar("Family")];
    let agenda = Manifest::parse(
        "id = \"agenda\"\napi = 0\nname = \"Agenda\"\nupdate = \"1h\"\nuses = [\"calendars\"]\n\
         [[settings]]\nkey = \"of\"\ntype = \"calendar\"\ndefault = []\n",
    );
    setup
        .plugins
        .insert("agenda".to_owned(), Arc::new(agenda.unwrap()));
    let screen = |id: &str, plugin: &str| Screen {
        id: id.to_owned(),
        plugin: plugin.to_owned(),
        ..Screen::default()
    };
    let mut hamburg = screen("elsewhere", "weather");
    hamburg.place = Some(Place {
        name: "Hamburg".to_owned(),
        latitude: 53.55,
        longitude: 9.99,
        time_zone: "Europe/Berlin".to_owned(),
    });
    setup.settings.screens.push(hamburg);
    for (id, of) in [
        ("all", json!([])),
        ("work", json!(["Work"])),
        ("family", json!(["Family"])),
        ("both", json!(["Family", "Work"])),
    ] {
        let mut screen = screen(id, "agenda");
        screen.settings.insert("of".to_owned(), of);
        setup.settings.screens.push(screen);
    }
    setup
}

fn about(topic: Topic, kind: Kind) -> Problem {
    Problem {
        topic,
        cause: Cause::new(kind, "rates.example: a reason"),
        since: time("2026-12-28T20:40:00Z"),
        kept: None,
    }
}

fn every_topic() -> Vec<Topic> {
    vec![
        Topic::Screen("one".to_owned()),
        Topic::Data(Feed::Weather(None)),
        Topic::Data(Feed::Weather(Some("elsewhere".to_owned()))),
        Topic::Data(rates()),
        Topic::Data(Feed::Calendars),
        Topic::Calendar("Work".to_owned()),
        Topic::Plugin("rates".to_owned()),
        Topic::Panel,
        Topic::Clock,
        Topic::PhoneClock,
        Topic::Network,
        Topic::Saving,
        Topic::Settings,
        Topic::States,
    ]
}

const EVERY_KIND: [Kind; 18] = [
    Kind::TookTooLong,
    Kind::TooMuchMemory,
    Kind::Stopped,
    Kind::Mistake,
    Kind::Setting,
    Kind::Refused,
    Kind::NeedsScripts,
    Kind::NotConfined,
    Kind::Withdrawn,
    Kind::Gone,
    Kind::Forbidden,
    Kind::Unreadable,
    Kind::NoAnswer,
    Kind::Stranger,
    Kind::NotFound,
    Kind::OtherPanel,
    Kind::Taken,
    Kind::Plain,
];

/// Why there is no panel.
const MISSING: [Kind; 3] = [Kind::NotFound, Kind::OtherPanel, Kind::Taken];

#[test]
fn a_problem_marks_what_it_touches() {
    let mut setup = full();
    let marks = |topic: Topic| touches(&about(topic, Kind::Plain), &setup);
    let none: [&str; 0] = [];
    let agendas = ["all", "work", "family", "both"];
    assert_eq!(marks(Topic::Screen("one".to_owned())), ["one"]);
    assert_eq!(marks(Topic::Screen("gone".to_owned())), none);
    assert_eq!(marks(Topic::Data(Feed::Weather(None))), ["weather"]);
    let elsewhere = Feed::Weather(Some("elsewhere".to_owned()));
    assert_eq!(marks(Topic::Data(elsewhere)), ["elsewhere"]);
    assert_eq!(marks(Topic::Data(rates())), ["one"]);
    assert_eq!(marks(Topic::Data(Feed::Calendars)), agendas);
    let work = Topic::Calendar("Work".to_owned());
    assert_eq!(marks(work), ["all", "work", "both"]);
    assert_eq!(marks(Topic::Plugin("rates".to_owned())), none);
    // A copied folder with the name of a built-in plugin, which goes on.
    let folder = Topic::Plugin("weather".to_owned());
    assert_eq!(marks(folder.clone()), none);
    let withdrawn = about(folder.clone(), Kind::Withdrawn);
    assert_eq!(touches(&withdrawn, &setup), ["weather", "elsewhere"]);
    for topic in &every_topic()[7..] {
        assert_eq!(marks(topic.clone()), none, "{topic:?}");
    }
    setup.plugins.remove("weather");
    let marked = touches(&about(folder, Kind::Plain), &setup);
    assert_eq!(marked, ["weather", "elsewhere"]);
}

#[test]
fn each_problem_has_one_remedy() {
    let setup = full();
    let does = |topic: Topic, kind| remedy(&about(topic, kind), &setup);
    let one = || "one".to_owned();
    let screen = || Topic::Screen(one());
    for kind in [
        Kind::TookTooLong,
        Kind::TooMuchMemory,
        Kind::Stopped,
        Kind::Mistake,
    ] {
        assert_eq!(does(screen(), kind), Some(Remedy::Show(one())));
    }
    assert_eq!(does(screen(), Kind::Setting), Some(Remedy::Settings(one())));
    for feed in [rates(), Feed::Weather(None), Feed::Calendars] {
        let data = Topic::Data(feed);
        assert_eq!(does(data, Kind::NoAnswer), Some(Remedy::CheckAgain));
    }
    for kind in [Kind::Setting, Kind::Stranger] {
        let rates = Topic::Data(rates());
        assert_eq!(does(rates, kind), Some(Remedy::Settings(one())));
    }
    let place = does(Topic::Data(Feed::Weather(None)), Kind::Setting);
    assert_eq!(place, Some(Remedy::Settings("weather".to_owned())));
    let work = "Work".to_owned();
    let calendar = does(Topic::Calendar(work.clone()), Kind::Gone);
    assert_eq!(calendar, Some(Remedy::Calendar(work)));
    let folder = || Topic::Plugin("rates".to_owned());
    assert_eq!(does(folder(), Kind::Refused), Some(Remedy::ReadAgain));
    assert_eq!(does(folder(), Kind::NeedsScripts), None);
    let origin = Remedy::Origin("rates".to_owned());
    assert_eq!(does(folder(), Kind::Withdrawn), Some(origin));
    assert_eq!(does(screen(), Kind::NotConfined), None);
    for (topic, expected) in [
        (Topic::Panel, Some(Remedy::DrawAgain)),
        (Topic::Clock, Some(Remedy::TakeTime)),
        (Topic::PhoneClock, Some(Remedy::TakeTime)),
        (Topic::Network, Some(Remedy::CheckAgain)),
        (Topic::Saving, Some(Remedy::CheckAgain)),
        (Topic::Settings, None),
        (Topic::States, None),
    ] {
        assert_eq!(does(topic.clone(), Kind::Plain), expected, "{topic:?}");
    }
    for kind in MISSING {
        assert_eq!(does(Topic::Panel, kind), None, "{kind:?}");
    }
}

/// `answers`: the feeds, or calendars by their names, and what came of each.
fn offline(setup: &Setup, answers: &[(Topic, Kind)]) -> bool {
    let answers = answers.iter();
    let problems: Vec<_> = answers
        .map(|(topic, kind)| about(topic.clone(), *kind))
        .collect();
    is_offline(&problems, setup)
}

#[test]
fn no_internet_is_when_nobody_answers() {
    use Kind::{Gone, NoAnswer, Setting};
    let weather = || Topic::Data(Feed::Weather(None));
    let air = || Topic::Data(Feed::Air(None));
    let rates = || Topic::Data(rates());
    let far = with_source("https://rates.example/latest");
    for (answers, expected) in [
        (&[][..], false),
        (&[(weather(), NoAnswer)], false), // of the rates nothing is known yet, or they came
        (&[(weather(), NoAnswer), (rates(), Gone)], false),
        (&[(weather(), NoAnswer), (rates(), NoAnswer)], false), // the air came
        (
            &[
                (weather(), NoAnswer),
                (air(), NoAnswer),
                (rates(), NoAnswer),
            ],
            true,
        ),
    ] {
        assert_eq!(offline(&far, answers), expected, "{answers:?}");
    }

    let at_home = with_source("http://192.168.1.7/latest");
    assert!(offline(
        &at_home,
        &[(weather(), NoAnswer), (air(), NoAnswer)]
    ));
    let mut nowhere = with_source("http://192.168.1.7/latest");
    nowhere.settings.place = None;
    assert!(!offline(
        &nowhere,
        &[(weather(), Setting), (rates(), NoAnswer)]
    ));

    let calendars = full();
    let names = calendars.settings.calendars.iter();
    let mut topics: Vec<_> = names.map(|its| Topic::Calendar(its.name.clone())).collect();
    let screens = calendars.settings.screens.iter();
    let screens = screens.filter_map(|its| calendars.screen(&its.id));
    let feeds = screens
        .flat_map(|(its, manifest)| inkberry_core::app::feeds(&calendars.settings, its, manifest));
    topics.extend(feeds.map(|(feed, _)| Topic::Data(feed)));
    let silent: Vec<_> = topics.into_iter().map(|topic| (topic, NoAnswer)).collect();
    assert!(offline(&calendars, &silent));
    assert!(
        !offline(&calendars, &silent[1..]),
        "one calendar has opened"
    );
}

fn state(setup: Setup) -> State {
    let refused = Refused {
        id: "rates".to_owned(),
        cause: Cause::new(
            Kind::Refused,
            "/home/me/plugins/rates/plugin.toml, line 12: no",
        ),
        name: Some("t:name".to_owned()),
        about: None,
        texts: vec![
            ("en".to_owned(), r#"{ "name": "Rates" }"#.to_owned()),
            ("ru".to_owned(), r#"{ "name": "Курсы" }"#.to_owned()),
        ],
    };
    let state = World::new(setup).state.lock().unwrap().clone();
    State {
        refused: vec![refused],
        ..state
    }
}

/// All that it says, on lines.
fn all(trouble: &Trouble) -> String {
    let Trouble {
        title,
        what,
        since,
        meanwhile,
        remedy: _,
        author,
    } = trouble;
    let more = [since, author].map(|part| part.clone().unwrap_or_default());
    [title, what, meanwhile, &more[0], &more[1]]
        .map(|part| part.replace('\n', " "))
        .join("\n")
}

#[test]
fn problems_are_for_every_plugin() {
    let state = state(full());
    let say = |topic: Topic, kind| problem(&about(topic, kind), &state, "en");
    let screen = |id: &str| Topic::Screen(id.to_owned());
    for kind in [
        Kind::TookTooLong,
        Kind::TooMuchMemory,
        Kind::Stopped,
        Kind::Mistake,
    ] {
        let without_name = |id: &str, name: &str| {
            let trouble = say(screen(id), kind);
            let title = trouble.title.strip_prefix(&format!("“{name}”: "));
            (title.unwrap().to_owned(), trouble.what, trouble.meanwhile)
        };
        let weather = without_name("weather", "Weather");
        assert_eq!(weather, without_name("one", "Card"));
    }
    let weather = say(Topic::Data(Feed::Weather(None)), Kind::NoAnswer);
    let rates = say(Topic::Data(rates()), Kind::NoAnswer);
    assert_eq!(weather.title, "“Weather”: no answer from the source");
    assert_eq!(rates.title, "“Card”: no answer from the source");
    assert_eq!(weather.what, "api.open-meteo.com does not answer.");
    assert_eq!(rates.what, "rates.example does not answer.");
    assert_eq!(weather.meanwhile, rates.meanwhile);
    assert_eq!(rates.since.unwrap(), "Since 28 December, 21:40.");

    let calendar = say(Topic::Calendar("Work".to_owned()), Kind::Gone);
    assert_eq!(calendar.title, "The calendar “Work” does not open");
    let gone = "calendars.example says that there is nothing at this address any more.";
    assert_eq!(calendar.what, gone);
    assert!(
        calendar
            .meanwhile
            .ends_with("It tries again within 1 hour.")
    );

    let folder = Topic::Plugin("rates".to_owned());
    let mut refused = about(folder.clone(), Kind::Refused);
    refused.cause = state.refused[0].cause.clone();
    let refused = |lang| problem(&refused, &state, lang);
    assert_eq!(refused("en").title, "“Rates”: an error in the plugin");
    assert_eq!(refused("ru").title, "«Курсы»: ошибка в плагине");
    let author = refused("en").author;
    assert_eq!(author.unwrap(), "rates: plugin.toml, line 12: no");
    let old = say(folder, Kind::NeedsScripts);
    assert!(old.meanwhile.contains("Raspberry Pi Zero 2 W, 3, 4 or 5"));

    // Every topic has words for every kind, and none of them belongs to one plugin.
    for topic in every_topic() {
        for kind in EVERY_KIND {
            for (lang, _) in LOCALES {
                let said = all(&problem(&about(topic.clone(), kind), &state, lang));
                let parts: Vec<_> = said.lines().collect();
                let is_whole = parts[..4].iter().all(|part| !part.is_empty());
                assert!(
                    is_whole && !said.contains("{{"),
                    "{topic:?} {kind:?}: {said}"
                );
            }
        }
    }
    let code = include_str!("../src/problems.rs");
    let texts = [
        include_str!("../pages/locales/shared/en.json"),
        include_str!("../pages/locales/shared/ru.json"),
    ];
    for (id, names) in [
        ("weather", ["Weather", "Погода"]),
        ("calendar", ["“Calendar”", "«Календарь»"]),
        ("today", ["Today", "Сегодня"]),
        ("tasks", ["Tasks", "Задачи"]),
        ("photos", ["Photos", "Фото"]),
        ("note", ["“Note”", "«Записка»"]),
    ] {
        assert!(!code.contains(&format!("\"{id}\"")), "{id}");
        for json in texts {
            let texts: Value = serde_json::from_str(json).unwrap();
            let texts = texts["problems"].to_string();
            assert!(!names.iter().any(|name| texts.contains(name)), "{names:?}");
        }
    }
}

#[test]
fn a_missing_panel_says_what_to_do() {
    let mut state = state(full());
    let say = |kind, lang| problem(&about(Topic::Panel, kind), &state, lang);
    for (kind, title, to_do) in [
        (Kind::NotFound, "The panel is not found", "push the panel"),
        (Kind::OtherPanel, "This is another panel", "--panel ask"),
        (Kind::Taken, "The panel cannot be reached", "InkyPi"),
    ] {
        let words = say(kind, "en");
        assert_eq!(words.title, title);
        assert!(words.meanwhile.contains(to_do), "{}", words.meanwhile);
        assert_eq!(words.author.unwrap(), "rates.example: a reason");
        for (lang, _) in LOCALES {
            let words = say(kind, lang);
            assert_ne!(words.title, say(Kind::Plain, lang).title, "{lang}");
            let has_command = words.meanwhile.contains("--panel ask");
            assert_eq!(has_command, kind == Kind::OtherPanel, "{lang}");
        }
    }
    assert_eq!(say(Kind::Plain, "en").title, "The panel does not draw");
    assert_eq!(say(Kind::Plain, "en").author, None);

    // A plugin that fails cannot be tried now.
    let broken = about(Topic::Screen("one".to_owned()), Kind::Mistake);
    assert!(problem(&broken, &state, "en").remedy.is_some());
    state.problems = vec![about(Topic::Panel, Kind::Plain)];
    assert!(problem(&broken, &state, "en").remedy.is_some());
    state.problems = vec![about(Topic::Panel, Kind::Taken)];
    assert_eq!(problem(&broken, &state, "en").remedy, None);
}

#[test]
fn the_line_for_the_author_is_short_and_names_no_folder() {
    let state = state(full());
    let say = |topic: Topic, kind, text: &str| {
        let problem = Problem {
            cause: Cause::new(kind, text),
            ..about(topic, kind)
        };
        self::problem(&problem, &state, "en").author.unwrap()
    };
    let folder = |id: &str| Topic::Plugin(id.to_owned());
    for (id, text, expected) in [
        (
            "in",
            "/var/lib/inkberry/plugins/in/plugin.toml, line 1: no",
            "in: plugin.toml, line 1: no",
        ),
        (
            "me",
            "/home/me/plugins/me: `me` is the name of a built-in plugin",
            "me: `me` is the name of a built-in plugin",
        ),
    ] {
        assert_eq!(say(folder(id), Kind::Refused, text), expected);
    }
    let text = "https://rates.example/card/latest is no address";
    let screen = Topic::Screen("one".to_owned());
    assert_eq!(
        say(screen.clone(), Kind::Mistake, text),
        format!("card: {text}")
    );
    let long = say(screen, Kind::Mistake, &"é".repeat(1 << 20));
    assert!(long.chars().count() < 600 && long.ends_with("é…"));
}

#[test]
fn a_setting_is_named_by_its_label() {
    let mut setup = full();
    write(&mut setup, 1, "color", json!("pink"));
    write(&mut setup, 1, "text", json!(""));
    let state = state(setup);
    let say = |topic: Topic, lang| problem(&about(topic, Kind::Setting), &state, lang);
    let wrong = say(Topic::Screen("one".to_owned()), "en");
    assert_eq!(wrong.title, "“Card”: a setting does not fit");
    assert_eq!(wrong.what, "“Colour” has a value that it cannot have.");
    let empty = say(Topic::Data(rates()), "en");
    assert_eq!(
        empty.what,
        "Not filled in, or not in the right way: “Text”."
    );
    let place = say(Topic::Data(Feed::Weather(None)), "ru");
    assert_eq!(place.what, "Не заполнено или заполнено неверно: «Место».");
}

#[test]
fn old_data_have_their_time() {
    let state = state(full());
    let mut silent = about(Topic::Data(rates()), Kind::NoAnswer);
    let nothing = problem(&silent, &state, "en").meanwhile;
    assert!(nothing.contains("the schedule skips it"), "{nothing}");
    silent.kept = time("2026-12-29T04:30:00Z");
    let kept = problem(&silent, &state, "en").meanwhile;
    assert!(
        kept.starts_with("The panel keeps the data from 29 December, 05:30."),
        "{kept}"
    );

    let mut setup = full();
    setup.settings.twelve_hours = true;
    silent.since = silent.kept;
    let words = problem(&silent, &self::state(setup), "es");
    let time = "5:30\u{202f}a.\u{202f}m.";
    assert_eq!(
        words.since.unwrap(),
        format!("Desde el 29 de diciembre, {time}")
    );
    let kept = format!("El panel conserva los datos del 29 de diciembre, {time} El plugin");
    assert!(words.meanwhile.starts_with(&kept), "{}", words.meanwhile);
}

#[test]
fn nothing_secret_in_a_problem() {
    let mut setup = full();
    write(&mut setup, 1, "text", json!("secret"));
    let state = state(setup);
    for topic in every_topic() {
        for kind in EVERY_KIND {
            for (lang, _) in LOCALES {
                let said = all(&problem(&about(topic.clone(), kind), &state, lang));
                assert!(!said.contains("secret"), "{topic:?} {kind:?}: {said}");
                assert!(!said.contains("/latest"), "{topic:?} {kind:?}: {said}");
            }
        }
    }
}

/// `card` with a script that asks these sites, and with the secrets `token` and `spare`.
fn with_script(sites: Value) -> Setup {
    let mut setup = setup();
    let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
    *card = Manifest::parse(&format!(
        "id = \"card\"\napi = 1\nname = \"Card\"\nupdate = \"1h\"\nsites = {sites}\n
         [[settings]]\nkey = \"token\"\nlabel = \"Token\"\ntype = \"secret\"\n
         [[settings]]\nkey = \"spare\"\nlabel = \"Spare\"\ntype = \"secret\"\n
         [[sources]]\nname = \"rates\"\nload = \"load.js\"\nevery = \"1h\"\n"
    ))
    .unwrap();
    setup.settings.screens.truncate(2);
    setup.settings.screens[1].settings.clear();
    setup
}

fn give(setup: &mut Setup, key: &str) {
    let secret = Secret::new("k3y").unwrap();
    let secrets = &mut setup.settings.screens[1].secrets;
    secrets.insert(key.to_owned(), secret);
}

/// The board with the labels of this `card`.
fn labelled(setup: Setup) -> State {
    let manifest = setup.plugins["card"].clone();
    let mut state = state(setup);
    let card = Arc::make_mut(&mut state.plugins).get_mut("card").unwrap();
    Arc::make_mut(card).manifest = manifest;
    state
}

#[test]
fn a_script_without_its_data_has_words() {
    let state = state(with_script(json!(["api.example.com"])));
    let say = |kind| problem(&about(Topic::Data(rates()), kind), &state, "en");
    for (kind, title, what) in [
        (
            Kind::Mistake,
            "an error in the plugin",
            "There is a mistake in the plugin. Its author can correct it.",
        ),
        (
            Kind::TookTooLong,
            "takes too long to load",
            "Its data were not ready in time.",
        ),
        (
            Kind::Stopped,
            "loading broke off",
            "Something stopped before its data were there.",
        ),
        (
            Kind::NoAnswer,
            "no answer from the source",
            "api.example.com does not answer.",
        ),
    ] {
        let said = say(kind);
        assert_eq!(said.title, format!("“Card”: {title}"));
        assert_eq!(said.what, what);
    }
    let shut = say(Kind::NotConfined);
    assert!(shut.remedy.is_none(), "it does not go away by asking again");
    assert!(!shut.meanwhile.is_empty());

    // Of several sites nobody knows which one it was.
    for sites in [
        json!(["a.example.com", "b.example.com"]),
        json!(["*.example.com"]),
    ] {
        let state = self::state(with_script(sites));
        let silent = about(Topic::Data(rates()), Kind::NoAnswer);
        let said = problem(&silent, &state, "en");
        assert_eq!(said.what, "The source does not answer.");
    }
}

#[test]
fn a_closed_source_names_its_key() {
    let mut setup = with_script(json!(["api.example.com"]));
    let closed = about(Topic::Data(rates()), Kind::Forbidden);
    let what = |setup: &Setup| problem(&closed, &labelled(setup.clone()), "en").what;
    let host = "api.example.com does not give the panel access.";
    let nothing = format!("{host} Nothing is entered under");
    assert_eq!(what(&setup), format!("{nothing} “Token” and “Spare”."));
    give(&mut setup, "token");
    assert_eq!(what(&setup), format!("{nothing} “Spare”."));
    give(&mut setup, "spare");
    assert_eq!(what(&setup), format!("{host} Check “Token” and “Spare”."));
    let settings = Some(Remedy::Settings("one".to_owned()));
    assert_eq!(remedy(&closed, &setup), settings);
    let state = labelled(setup);
    for kind in EVERY_KIND {
        for (lang, _) in LOCALES {
            let said = all(&problem(&about(Topic::Data(rates()), kind), &state, lang));
            assert!(!said.contains("k3y") && !said.contains("{{"), "{said}");
            let has_label = said.contains("Token");
            assert_eq!(
                has_label,
                kind == Kind::Forbidden,
                "{lang} {kind:?}: {said}"
            );
        }
    }

    // One that the plugin works without is no reason.
    let mut setup = with_script(json!(["api.example.com"]));
    let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
    let mut settings = card.settings.iter_mut();
    settings.find(|its| its.key == "spare").unwrap().optional = true;
    assert_eq!(what(&setup), format!("{nothing} “Token”."));
    give(&mut setup, "token");
    assert_eq!(what(&setup), format!("{host} Check “Token”."));

    // One without a secret says what it said before.
    let closed = problem(&closed, &self::state(full()), "en");
    assert_eq!(closed.what, "rates.example does not give the panel access.");
}
