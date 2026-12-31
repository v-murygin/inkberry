use inkberry_core::Map;
use inkberry_core::data::Shared;
use inkberry_core::image::Profile;
use inkberry_core::manifest::{
    Ability, Credit, Format, Input, InputKind, Manifest, PhotoKeys, Ready, SettingKind,
};
use inkberry_core::settings::Screen;
use jiff::civil::time;
use serde_json::{Value, json};

/// An example with most of the parts that a manifest can have.
const SPEC: &str = r#"id = "tasks"
api = 0                   # the format can still change
name = "t:name"           # from locales/
about = "t:about"         # one sentence: what it shows
another = "t:another"     # proposed name of a further copy, like "Shopping"
looks = ["calendar", "board"]   # the themes that it is made for
script = "main.js"        # absent in a plugin without code
update = "1h"
uses = []                 # shared data: weather, calendars, photos, place

[[settings]]
key = "large"
type = "bool"
default = false

[[sources]]               # what the core fetches for it
name = "rates"
url = "https://api.example.com/latest"
format = "json"
every = "6h"

[credit]                  # whom the licence of these data wants to be named
name = "Example"
url = "https://example.com/"
licence = "CC BY 4.0"
licence_url = "https://creativecommons.org/licenses/by/4.0/"

[[action]]
id = "done"
label = "t:done"
repeat = false            # safe to accept while the panel is drawing
"#;

const SETTING: &str = r#"[[settings]]
key = "large"
type = "bool"
default = false"#;

const CHOICE: &str = r#"[[settings]]
key = "color"
label = "t:label.color"
type = "choice"
options = ["red", "blue"]
default = "red"
needs = "color""#;

const CALENDAR: &str = r#"[[settings]]
key = "calendar"
type = "calendar"
default = []"#;

const TEXT: &str = r#"[[input]]
key = "message"
type = "text"
label = "t:message""#;

const USES: &str = r#"uses = ["photos"]"#;

/// Those of the built-in plugins with inputs and photos, as far as they are special.
const NOTE: &str = r#"id = "note"
api = 0
name = "t:name"
update = "1d"

[[input]]
key = "message"
type = "text"
label = "t:message"
takes_over = "at_once"

[[settings]]
key = "at_once"
type = "bool"
default = true

[[action]]
id = "got-it"
label = "t:got_it"
does = "clear"
repeat = false
"#;

const TASKS: &str = r#"id = "tasks"
api = 0
name = "t:name"
script = "main.js"
update = "1d"

[[input]]
key = "tasks"
type = "list"
label = "t:tasks"

[[action]]
id = "done"
label = "t:done"
repeat = false
"#;

const PHOTOS: &str = r#"id = "photos"
api = 0
name = "t:name"
looks = []
update = "1d"
uses = ["photos"]
labels = false
photos = { every = "every", profile = "profile" }

[[settings]]
key = "every"
type = "choice"
options = ["never", "1h", "3h", "1d"]
default = "1d"

[[settings]]
key = "profile"
type = "choice"
options = ["smooth", "grainy", "pale", "natural"]
pictures = true
default = "smooth"
needs = "color"

[[action]]
id = "next"
label = "t:next"
does = "next-page"
repeat = true
"#;

const ACTION: &str = r#"[[action]]
id = "done"
label = "Done"
repeat = false"#;

const BASE: [&str; 4] = [
    r#"id = "a""#,
    "api = 0",
    r#"name = "A""#,
    r#"update = "1h""#,
];

const SOURCE: &str = r#"[[sources]]
name = "rates"
url = "https://example.com"
format = "json"
every = "6h""#;

/// `BASE` with one of its lines, counted from 1, replaced.
fn with_line(number: usize, line: &str) -> String {
    let mut lines = BASE;
    lines[number - 1] = line;
    lines.join("\n")
}

/// `BASE` with more text from line 5 on.
fn with_more(text: &str) -> String {
    format!("{}\n{text}\n", BASE.join("\n"))
}

fn error(text: &str) -> String {
    Manifest::parse(text).expect_err(text)
}

#[test]
fn the_manifest_of_the_spec() {
    let manifest = Manifest::parse(SPEC).unwrap();
    assert_eq!(manifest.id, "tasks");
    assert_eq!(manifest.api, 0);
    assert_eq!(manifest.name, "t:name");
    assert_eq!(manifest.about.as_deref(), Some("t:about"));
    assert_eq!(manifest.another.as_deref(), Some("t:another"));
    let looks = ["calendar", "board"].map(str::to_owned);
    assert_eq!(manifest.looks, Some(looks.to_vec()));
    let credit = Credit {
        name: "Example".to_owned(),
        url: "https://example.com/".to_owned(),
        licence: Some("CC BY 4.0".to_owned()),
        licence_url: Some("https://creativecommons.org/licenses/by/4.0/".to_owned()),
    };
    assert_eq!(manifest.credit, Some(credit));
    assert_eq!(manifest.script.as_deref(), Some("main.js"));
    assert_eq!(manifest.update_minutes, 60);
    assert_eq!(manifest.uses, []);

    let [setting] = &manifest.settings[..] else {
        panic!("{:?}", manifest.settings);
    };
    assert_eq!(setting.key, "large");
    assert_eq!(setting.kind, SettingKind::Bool);
    assert_eq!(setting.default, Value::Bool(false));
    assert_eq!((&setting.label, setting.needs), (&None, None));
    assert!(!setting.pictures);
    assert_eq!(setting.options, [""; 0]);

    let [source] = &manifest.sources[..] else {
        panic!("{:?}", manifest.sources);
    };
    assert_eq!(source.name, "rates");
    assert_eq!(source.url, "https://api.example.com/latest");
    assert_eq!(source.format, Format::Json);
    assert_eq!(source.every_minutes, 360);

    let [action] = &manifest.actions[..] else {
        panic!("{:?}", manifest.actions);
    };
    assert_eq!(action.id, "done");
    assert_eq!(action.label, "t:done");
    assert!(!action.repeat);
}

#[test]
fn inputs_are_read() {
    let note = Manifest::parse(NOTE).unwrap();
    let message = Input {
        key: "message".to_owned(),
        kind: InputKind::Text,
        label: "t:message".to_owned(),
        takes_over: Some("at_once".to_owned()),
    };
    assert_eq!(note.inputs, [message]);
    assert_eq!(note.actions[0].does, Some(Ready::Clear));
    assert!(note.labels);
    assert_eq!(note.photos, None);

    let tasks = Manifest::parse(TASKS).unwrap();
    let list = Input {
        key: "tasks".to_owned(),
        kind: InputKind::List,
        label: "t:tasks".to_owned(),
        takes_over: None,
    };
    assert_eq!(tasks.inputs, [list]);

    let photos = Manifest::parse(PHOTOS).unwrap();
    assert_eq!(photos.inputs, []);
    assert_eq!(photos.looks, Some(Vec::new()));
    assert!(!photos.labels);
    let keys = PhotoKeys {
        every: Some("every".to_owned()),
        profile: Some("profile".to_owned()),
    };
    assert_eq!(photos.photos, Some(keys));
}

#[test]
fn photos_have_a_profile() {
    let photos = Manifest::parse(PHOTOS).unwrap();
    let keys = photos.photos.as_ref().unwrap();
    // The first settings files had `colors`: calm, normal or vivid.
    for (chosen, profile) in [
        (json!({ "profile": "smooth" }), Profile::Smooth),
        (json!({ "profile": "grainy" }), Profile::Grainy),
        (json!({ "profile": "pale" }), Profile::Pale),
        (json!({ "profile": "natural" }), Profile::Natural),
        (json!({ "profile": "loud" }), Profile::Smooth),
        (json!({ "colors": "vivid" }), Profile::Smooth),
    ] {
        let settings = photos.settings_with(chosen.as_object().unwrap());
        assert_eq!(keys.profile(&settings), profile, "{chosen}");
    }
    let none = PhotoKeys {
        every: None,
        profile: None,
    };
    assert_eq!(none.profile(&Map::new()), Profile::Smooth);
}

#[test]
fn the_smallest_manifest() {
    let manifest = Manifest::parse(
        "id = \"a\"\napi = 0\nname = \"A\"\nupdate = \"30m\"\nuses = [\"weather\"]",
    )
    .unwrap();
    assert_eq!(manifest.update_minutes, 30);
    assert_eq!(manifest.uses, [Shared::Weather]);
    assert_eq!(manifest.script, None);
    assert_eq!((&manifest.about, &manifest.another), (&None, &None));
    assert_eq!((&manifest.looks, &manifest.credit), (&None, &None));
}

#[test]
fn mistakes_name_the_line() {
    let ftp = SOURCE.replace("https:", "ftp:");
    let more = |part: &str| with_more(&format!("{part}\nevrey = 1"));
    let renamed = |part: &str, name: &str| with_more(&part.replace(name, "A b"));
    // Counting characters or up to the end of the value would give a later line.
    let cyrillic =
        with_line(3, r#"name = "Погода на сегодня""#) + "\noops = 1\nuses = []\n\n\n\n\n";
    let two_lines = with_more("script = \"\"\"\n../x\"\"\"");
    for (text, line, word) in [
        (with_more(r#"scirpt = "main.js""#), 5, "scirpt"),
        (with_line(1, r#"id = "../a""#), 1, "id"),
        (with_line(2, "api = 1"), 2, "api"),
        (with_line(4, r#"update = "1 hour""#), 4, "1 hour"),
        (with_more(r#"script = "../main.js""#), 5, "script"),
        (with_more(&ftp), 7, "https"),
        (with_more("oops"), 5, ""),
        (more(SETTING), 9, "evrey"),
        (more(SOURCE), 10, "evrey"),
        (more(ACTION), 9, "evrey"),
        (renamed(SETTING, "large"), 6, "A b"),
        (renamed(SOURCE, "rates"), 6, "A b"),
        (renamed(ACTION, "done"), 6, "A b"),
        (cyrillic, 5, "oops"),
        (two_lines, 5, "script"),
        (with_more(r#"uses = ["wether"]"#), 5, "wether"),
        (with_more(r#"views = ["days", "A b"]"#), 5, "A b"),
        (with_more(r#"looks = ["A b"]"#), 5, "A b"),
        (
            with_more("[credit]\nname = \"X\"\nurl = \"http://example.com\""),
            7,
            "https",
        ),
        (
            with_more("[credit]\nname = \"X\"\nurl = \"https://a.example\"\nlicence_url = \"x\""),
            8,
            "https",
        ),
        (
            with_more(&format!("{ACTION}\ndoes = \"explode\"")),
            9,
            "explode",
        ),
    ] {
        let error = error(&text);
        assert!(error.starts_with(&format!("line {line}: ")), "{error}");
        assert!(error.contains(word), "{error}");
        assert_eq!(error.lines().count(), 1, "{error}");
    }
}

#[test]
fn views_and_ready_actions_are_read() {
    let manifest = Manifest::parse(&with_more(
        r#"views = ["days", "hours"]

[[settings]]
key = "color"
type = "text"
default = "red"

[[action]]
id = "switch"
label = "t:switch"
does = "switch-view"
repeat = true"#,
    ))
    .unwrap();
    assert_eq!(manifest.views, ["days", "hours"]);
    assert_eq!(manifest.settings[0].kind, SettingKind::Text);
    assert_eq!(manifest.settings[0].default, "red");
    assert_eq!(manifest.actions[0].does, Some(Ready::SwitchView));
    assert!(manifest.actions[0].repeat);
}

#[test]
fn pages_and_calendars_are_read() {
    let turn = ACTION.replace("done", "next") + "\ndoes = \"next-page\"\n";
    let back = ACTION.replace("done", "back") + "\ndoes = \"previous-page\"\n";
    let manifest = Manifest::parse(&with_more(&format!("{CALENDAR}\n{turn}{back}"))).unwrap();
    let does: Vec<_> = manifest.actions.iter().map(|action| action.does).collect();
    assert_eq!(does, [Some(Ready::NextPage), Some(Ready::PreviousPage)]);
}

#[test]
fn calendars_are_a_list() {
    let old = CALENDAR.replace("[]", "\"\"");
    let manifests = [CALENDAR, &old].map(|text| Manifest::parse(&with_more(text)).unwrap());
    for manifest in manifests {
        assert_eq!(manifest.settings[0].kind, SettingKind::Calendar);
        assert_eq!(manifest.settings_with(&Map::new())["calendar"], json!([]));
        for (value, names) in [
            (json!([]), Some(json!([]))),
            (json!(["Work", "Family"]), Some(json!(["Work", "Family"]))),
            // As before there could be several.
            (json!("Work"), Some(json!(["Work"]))),
            (json!(""), Some(json!([]))),
            (json!(5), None),
            (json!(["Work", 5]), None),
        ] {
            let chosen = Map::from_iter([("calendar".to_owned(), value)]);
            let misfit = "the setting `calendar` is not a list of calendars";
            let misfits: &[&str] = if names.is_some() { &[] } else { &[misfit] };
            assert_eq!(manifest.misfits(&chosen), misfits, "{chosen:?}");
            let names = names.unwrap_or(json!([]));
            assert_eq!(manifest.settings_with(&chosen)["calendar"], names);
        }
    }
}

#[test]
fn a_date_is_a_day_or_nothing() {
    let setting = |default: &str| {
        let lines = "[[settings]]\nkey = \"day\"\ntype = \"date\"\ndefault = ";
        Manifest::parse(&with_more(&format!("{lines}\"{default}\"")))
    };
    let manifest = setting("2027-06-19").unwrap();
    assert_eq!(manifest.settings[0].kind, SettingKind::Date);
    let misfit = "the setting `day` is not a date like `2027-06-19`";
    for (value, fits) in [
        (json!("2028-02-29"), true),
        (json!(""), true),
        (json!("2027-02-29"), false),
        (json!("2027-6-19"), false),
        (json!("2027-06-19T10:00:00"), false),
        (json!("soon"), false),
        (json!(5), false),
    ] {
        let chosen = Map::from_iter([("day".to_owned(), value.clone())]);
        let misfits: &[&str] = if fits { &[] } else { &[misfit] };
        assert_eq!(manifest.misfits(&chosen), misfits, "{chosen:?}");
        let kept = if fits { value } else { json!("2027-06-19") };
        assert_eq!(manifest.settings_with(&chosen)["day"], kept);
    }
    assert!(setting("").is_ok());
    let wrong = "setting `day`: the default does not fit its type";
    assert_eq!(setting("soon").unwrap_err(), wrong);
}

#[test]
fn another_view_from_an_hour_on() {
    let views = "views = [\"today\", \"tomorrow\"]";
    let later = "later = { view = \"tomorrow\", from = \"18:00\" }";
    let manifest = Manifest::parse(&with_more(&format!("{views}\n{later}"))).unwrap();
    let always = Manifest::parse(&with_more(views)).unwrap();
    for (hour, minute, view) in [
        (17, 59, "today"),
        (18, 0, "tomorrow"),
        (23, 59, "tomorrow"),
        (0, 0, "today"),
    ] {
        let local = time(hour, minute, 0, 0);
        let screen = Screen::default();
        assert_eq!(manifest.first_view(&screen, local), Some(view));
        assert_eq!(always.first_view(&screen, local), Some("today"));
    }
    let none = Manifest::parse(&BASE.join("\n")).unwrap();
    let evening = time(18, 0, 0, 0);
    assert_eq!(none.first_view(&Screen::default(), evening), None);
}

#[test]
fn a_view_of_its_own_comes_first() {
    let text = "views = [\"today\", \"tomorrow\", \"week\"]\n\
        later = { view = \"tomorrow\", from = \"18:00\", setting = \"evening\" }\n";
    let evening = SETTING.replace("large", "evening").replace("false", "true");
    let manifest = Manifest::parse(&with_more(&format!("{text}{evening}"))).unwrap();
    let at = |view: Option<&str>, settings: Value, hour: i8| {
        let screen = Screen {
            view: view.map(str::to_owned),
            settings: serde_json::from_value(settings).unwrap(),
            ..Screen::default()
        };
        let first = manifest.first_view(&screen, time(hour, 0, 0, 0));
        first.map(str::to_owned).unwrap()
    };
    assert_eq!(at(None, json!({}), 12), "today");
    assert_eq!(at(Some("week"), json!({}), 12), "week");
    assert_eq!(at(Some("gone"), json!({}), 12), "today");
    assert_eq!(at(Some("week"), json!({}), 18), "tomorrow");
    assert_eq!(at(Some("week"), json!({ "evening": false }), 18), "week");
    assert_eq!(at(None, json!({ "evening": false }), 18), "today");
    // What does not fit counts as the default.
    assert_eq!(at(None, json!({ "evening": 5 }), 18), "tomorrow");
}

#[test]
fn options_may_be_pictures() {
    let manifest = Manifest::parse(&with_more(&format!("{CHOICE}\npictures = true"))).unwrap();
    assert!(manifest.settings[0].pictures);
}

#[test]
fn needs_is_read() {
    let manifest = Manifest::parse(&with_more(CHOICE)).unwrap();
    let setting = &manifest.settings[0];
    assert_eq!(setting.needs, Some(Ability::Color));
    assert_eq!(setting.kind, SettingKind::Choice);
    assert_eq!(setting.options, ["red", "blue"]);
    assert_eq!(setting.label.as_deref(), Some("t:label.color"));

    let unknown = error(&with_more(
        &CHOICE.replace("needs = \"color\"", "needs = \"sound\""),
    ));
    assert!(unknown.starts_with("line 11: "), "{unknown}");
}

#[test]
fn a_choice_needs_its_options() {
    let changed = |from: &str, to: &str| error(&with_more(&CHOICE.replace(from, to)));
    let options = r#"options = ["red", "blue"]"#;
    let without = "setting `color`: a choice needs options";
    assert_eq!(changed(options, ""), without);
    assert_eq!(changed(options, "options = []"), without);
    assert_eq!(
        changed(r#"default = "red""#, r#"default = "green""#),
        "setting `color`: the default does not fit its type"
    );
    assert_eq!(
        changed(r#""choice""#, r#""text""#),
        "setting `color`: only a choice has options"
    );
    assert_eq!(
        changed(options, r#"options = ["red", "red"]"#),
        "two options are called `red`"
    );
    // The key of a text is made of it.
    let name = changed(options, r#"options = ["red", "A b"]"#);
    assert!(name.starts_with("line 9: "), "{name}");
}

#[test]
fn an_address_may_contain_settings() {
    let address = "https://{{large}}.example.com/{{ large }}";
    let source = SOURCE.replace("https://example.com", address);
    let manifest = Manifest::parse(&with_more(&format!("{SETTING}\n{source}"))).unwrap();
    assert_eq!(manifest.sources[0].url, address);
}

#[test]
fn a_missing_key_is_named() {
    let error = error(&BASE[..3].join("\n"));
    assert!(error.contains("update"), "{error}");
}

#[test]
fn a_mistake_does_not_quote_its_line() {
    let error = error(&with_more(r#"name = "secret""#));
    assert!(!error.contains("secret"), "{error}");
}

#[test]
fn control_characters_stay_out_of_messages() {
    let error = error(&with_line(1, r#"id = "a\u001b[31m\r""#));
    assert!(error.contains("a[31m"), "{error}");
    assert!(!error.contains(char::is_control), "{error}");
}

#[test]
fn an_action_needs_something_to_do() {
    let without = |more: &str| Manifest::parse(&with_more(&format!("{ACTION}\n{more}")));
    assert_eq!(without("").unwrap_err(), "action `done` needs a script");
    let manifest = without("does = \"refresh\"").unwrap();
    assert_eq!(manifest.actions[0].does, Some(Ready::Refresh));

    let second = without(&format!(
        "does = \"switch-view\"\n{}",
        ACTION.replace("done", "b")
    ));
    assert_eq!(second.unwrap_err(), "action `b` needs a script");
}

#[test]
fn settings_with_fills_the_gaps() {
    let text = "[[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"Hello\"";
    let manifest = Manifest::parse(&with_more(&format!("{SETTING}\n{text}\n{CHOICE}"))).unwrap();
    let object = |value: Value| -> Map { serde_json::from_value(value).unwrap() };
    for (chosen, complete) in [
        (
            json!({}),
            json!({ "large": false, "text": "Hello", "color": "red" }),
        ),
        (
            json!({ "large": true, "text": "", "color": "blue" }),
            json!({ "large": true, "text": "", "color": "blue" }),
        ),
        (
            json!({ "large": "yes", "text": 5, "color": "green" }),
            json!({ "large": false, "text": "Hello", "color": "red" }),
        ),
        (
            json!({ "lagre": true }),
            json!({ "large": false, "text": "Hello", "color": "red" }),
        ),
    ] {
        assert_eq!(manifest.settings_with(&object(chosen)), object(complete));
    }
}

#[test]
fn settings_that_do_not_fit_are_explained() {
    let text = "[[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"Hello\"";
    let manifest = Manifest::parse(&with_more(&format!("{SETTING}\n{text}\n{CHOICE}"))).unwrap();
    let object = |value: Value| -> Map { serde_json::from_value(value).unwrap() };
    let good = object(json!({ "large": true, "text": "", "color": "blue" }));
    assert_eq!(manifest.misfits(&good), [""; 0]);
    let bad = object(json!({ "lagre": true, "large": "yes", "text": 5, "color": "green" }));
    let expected = [
        "the setting `color` is not one of `red`, `blue`",
        "there is no setting `lagre`",
        "the setting `large` is not true or false",
        "the setting `text` is not a text",
    ];
    assert_eq!(manifest.misfits(&bad), expected);
}

#[test]
fn a_source_may_use_plain_http() {
    let text = with_more(&SOURCE.replace("https:", "http:"));
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(manifest.sources[0].url, "http://example.com");
}

#[test]
fn times_and_names_have_limits() {
    let update = |time: &str| Manifest::parse(&with_line(4, &format!("update = \"{time}\"")));
    for (time, minutes) in [("1m", 1), ("7d", 10080), ("168h", 10080)] {
        assert_eq!(update(time).unwrap().update_minutes, minutes, "{time}");
    }
    for time in ["", "m", "30", "0m", "-1m", "1.5h", "8d", "9999999d", "5€"] {
        assert!(update(time).is_err(), "{time}");
    }

    let id = |id: &str| Manifest::parse(&with_line(1, &format!("id = \"{id}\"")));
    let longest = "a".repeat(32);
    for good in ["a", "my-plugin_2", &longest] {
        assert_eq!(id(good).unwrap().id, good);
    }
    for bad in ["", "A", "a b", "é", &format!("{longest}a")] {
        assert!(id(bad).is_err(), "{bad}");
    }

    let script = |name: &str| Manifest::parse(&with_more(&format!("script = \"{name}\"")));
    for bad in ["", ".", "..", "/main.js", "lib/main.js", "main.js/"] {
        assert!(script(bad).is_err(), "{bad}");
    }
}

#[test]
fn parts_that_do_not_fit_together_are_refused() {
    let default = |value: &str| with_more(&SETTING.replace("false", value));
    let twice = |part: &str| with_more(&format!("script = \"main.js\"\n{part}\n{part}"));
    let switch = |views: &str| with_more(&format!("{views}\n{ACTION}\ndoes = \"switch-view\""));
    let later = |view: &str| {
        let views = "views = [\"days\", \"hours\"]";
        with_more(&format!(
            "{views}\nlater = {{ view = \"{view}\", from = \"18:00\" }}"
        ))
    };
    let takes_over = |kind: &str, setting: &str| {
        let input = TEXT.replace("\"text\"", &format!("\"{kind}\""));
        with_more(&format!("{input}\ntakes_over = \"large\"\n{setting}"))
    };
    let clear = |input: &str, repeat: bool| {
        let action = ACTION.replace("repeat = false", &format!("repeat = {repeat}"));
        with_more(&format!("{input}\n{action}\ndoes = \"clear\""))
    };
    let photos = |key: &str, options: &str| {
        let choice = CHOICE.replace("[\"red\", \"blue\"]", options);
        let first = options.split('"').nth(1).unwrap();
        let choice = choice.replace("\"red\"", &format!("\"{first}\""));
        with_more(&format!(
            "{USES}\nphotos = {{ {key} = \"color\" }}\n{choice}"
        ))
    };
    let address = |address: &str| {
        let source = SOURCE.replace("https://example.com", address);
        with_more(&format!("{SETTING}\n{source}"))
    };
    for (text, message) in [
        (with_more(ACTION), "action `done` needs a script"),
        (
            default("\"no\""),
            "setting `large`: the default does not fit its type",
        ),
        (
            default("false").replace("bool", "text"),
            "setting `large`: the default does not fit its type",
        ),
        (
            default("2020-01-01"),
            "setting `large`: the default does not fit its type",
        ),
        (twice(ACTION), "two actions are called `done`"),
        (twice(SETTING), "two settings are called `large`"),
        (twice(SOURCE), "two sources are called `rates`"),
        (switch(""), "action `done` needs two views to switch"),
        (
            switch("views = [\"days\"]"),
            "action `done` needs two views to switch",
        ),
        (
            with_more("views = [\"days\", \"hours\", \"days\"]"),
            "two views are called `days`",
        ),
        (
            with_more("looks = [\"board\", \"calendar\", \"board\"]"),
            "two looks are called `board`",
        ),
        (later("weeks"), "later: there is no view `weeks`"),
        (later("days"), "later: `days` is the first view anyway"),
        (
            with_more(&CALENDAR.replace("[]", "[\"Work\"]")),
            "setting `calendar`: the default of a calendar has to be empty",
        ),
        (
            with_more(&format!("{SETTING}\npictures = true")),
            "setting `large`: only a choice has pictures",
        ),
        (
            later("hours").replace(" }", ", setting = \"large\" }"),
            "later: there is no box `large`",
        ),
        (
            later("hours").replace(" }", ", setting = \"color\" }") + CHOICE,
            "later: there is no box `color`",
        ),
        (
            address("https://example.com/{{large}}/{{city}}"),
            "source `rates`: its address needs a setting `city`",
        ),
        (
            address("https://example.com/{{large"),
            "source `rates`: its address has `{{` without `}}`",
        ),
        (
            with_more(&format!("{TEXT}\n{TEXT}")),
            "input `message`: there can be only one",
        ),
        (
            with_more(&TEXT.replace("message", "fits")),
            "input `fits`: the choices for photos have this name",
        ),
        (
            takes_over("list", SETTING),
            "input `message`: only a text takes over",
        ),
        (
            takes_over("text", ""),
            "input `message`: there is no box `large`",
        ),
        (
            takes_over(
                "text",
                &CHOICE.replace("\"color\"\nlabel", "\"large\"\nlabel"),
            ),
            "input `message`: there is no box `large`",
        ),
        (
            clear("", false),
            "action `done` needs an input of the type text",
        ),
        (
            clear(&TEXT.replace("\"text\"", "\"list\""), false),
            "action `done` needs an input of the type text",
        ),
        (clear(TEXT, true), "action `done` clears and cannot repeat"),
        (
            with_more("photos = {}"),
            "photos: `uses` does not name them",
        ),
        (
            photos("every", "[\"1h\", \"2h\"]"),
            "photos: `color` is no choice out of `never`, `1h`, `3h`, `1d`",
        ),
        (
            photos("profile", "[\"pale\", \"loud\"]"),
            "photos: `color` is no choice out of `smooth`, `grainy`, `pale`, `natural`",
        ),
        (
            with_more(&format!(
                "{USES}\nphotos = {{ profile = \"large\" }}\n{SETTING}"
            )),
            "photos: `large` is no choice out of `smooth`, `grainy`, `pale`, `natural`",
        ),
        (
            with_more(&format!("{USES}\nphotos = {{ every = \"often\" }}")),
            "photos: `often` is no choice out of `never`, `1h`, `3h`, `1d`",
        ),
    ] {
        assert_eq!(error(&text), message);
    }
    for name in ["weather", "calendars", "photos", "place"] {
        assert_eq!(
            error(&with_more(&SOURCE.replace("rates", name))),
            format!("source `{name}`: shared data has this name")
        );
    }
}
