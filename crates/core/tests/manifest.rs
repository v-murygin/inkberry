use std::fs;
use std::path::Path;

use inkberry_core::Map;
use inkberry_core::data::Shared;
use inkberry_core::image::Profile;
use inkberry_core::manifest::{
    Ability, Category, Credit, Format, Head, Input, InputKind, Manifest, Needs, PhotoKeys, Prefill,
    Ready, SettingKind, came_later,
};
use inkberry_core::settings::Screen;
use inkberry_core::version::Version;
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

const CALENDAR: &str = r#"uses = ["calendars"]

[[settings]]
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
    assert_eq!((&setting.label, &setting.needs), (&None, &None));
    assert!(!setting.pictures);
    assert_eq!(setting.options, [""; 0]);

    let [source] = &manifest.sources[..] else {
        panic!("{:?}", manifest.sources);
    };
    assert_eq!(source.name, "rates");
    let address = source.address().unwrap();
    assert_eq!(address.url, "https://api.example.com/latest");
    assert_eq!(address.format, Format::Json);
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
fn api_one_is_read() {
    let manifest = Manifest::parse(&with_line(2, "api = 1")).unwrap();
    assert_eq!(manifest.api, 1);
}

#[test]
fn the_new_keys_are_read() {
    let manifest = Manifest::parse(&with_more(
        r#"version = "1.2.0"
author = "Mila Brandt"
licence = "MIT"
homepage = "https://example.com/rates"
inkberry = "0.2.0""#,
    ))
    .unwrap();
    assert_eq!(manifest.version, "1.2.0".parse().ok());
    assert_eq!(manifest.author.as_deref(), Some("Mila Brandt"));
    assert_eq!(manifest.licence.as_deref(), Some("MIT"));
    let homepage = manifest.homepage.as_deref();
    assert_eq!(homepage, Some("https://example.com/rates"));
    assert_eq!(manifest.inkberry, "0.2.0".parse().ok());
}

#[test]
fn the_head_is_read_before_the_rest() {
    let own = "0.2.0".parse().unwrap();
    let head = |more: &str| Head::read(&with_more(more)).unwrap();
    assert!(!head("inkberry = \"0.2.0\"").is_newer_than(own));
    assert!(!head("later_key = 1").is_newer_than(own));
    assert!(Head::read("name = 1").is_err());
}

#[test]
fn a_newer_plugin_says_so_first() {
    let own = "0.2.0".parse().unwrap();
    let newer = with_more("later_key = 1\ninkberry = \"9.0.0\"");
    let head = Head::read(&newer).unwrap();
    assert_eq!((&*head.id, head.inkberry), ("a", "9.0.0".parse().ok()));
    assert!(head.is_newer_than(own));

    let same = with_more("later_key = 1");
    assert!(!Head::read(&same).unwrap().is_newer_than(own));
    assert!(error(&same).contains("later_key"));
}

#[test]
fn api_above_one_is_newer() {
    let own = "0.2.0".parse().unwrap();
    for api in ["2", "4294967296", "9223372036854775807"] {
        let text = with_line(2, &format!("api = {api}"));
        assert!(Head::read(&text).unwrap().is_newer_than(own), "{api}");
        assert!(Manifest::parse(&text).is_err(), "{api}");
    }
    for api in ["-1", "\"1\"", "1.5"] {
        let text = with_line(2, &format!("api = {api}"));
        assert!(Head::read(&text).is_err(), "{api}");
        assert!(Manifest::parse(&text).is_err(), "{api}");
    }
}

#[test]
fn api_zero_is_api_one() {
    let [zero, one] = [0, 1].map(|api| {
        let text = with_line(2, &format!("api = {api}"));
        assert!(
            !Head::read(&text)
                .unwrap()
                .is_newer_than("0.0.1".parse().unwrap())
        );
        Manifest::parse(&text).unwrap()
    });
    assert_eq!(Manifest { api: 1, ..zero }, one);
}

#[test]
fn every_manifest_of_today_stays_valid() {
    let top = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut folders = vec![
        top.join("crates/inkberry/starter/card"),
        top.join("crates/inkberry/tests/parts"),
    ];
    let built_in = fs::read_dir(top.join("plugins")).unwrap();
    folders.extend(built_in.map(|entry| entry.unwrap().path()));
    assert!(folders.len() > 7);
    for folder in folders {
        let text = fs::read_to_string(folder.join("plugin.toml")).unwrap();
        let manifest = Manifest::parse(&text);
        assert!(manifest.is_ok(), "{}: {manifest:?}", folder.display());
    }
}

#[test]
fn a_version_has_three_numbers() {
    for version in [
        "",
        "1.2",
        "1.2.0.0",
        "v1.2.0",
        "1.2.0-beta",
        "01.2.0",
        "1.+2.0",
        "1.2.4294967296",
    ] {
        for key in ["version", "inkberry"] {
            let error = error(&with_more(&format!("{key} = \"{version}\"")));
            assert!(error.contains(&format!("{key}: ")), "{error}");
        }
    }
    let largest = "version = \"0.10.4294967295\"";
    let manifest = Manifest::parse(&with_more(largest)).unwrap();
    let version = manifest.version.unwrap();
    assert_eq!((version.major, version.minor), (0, 10));
}

#[test]
fn an_author_is_a_name() {
    let parse = |line: String| Manifest::parse(&with_more(&line));
    let long = "Mila ".repeat(20);
    for author in ["Mila Brandt", "米拉", &long] {
        let manifest = parse(format!("author = \"{author}\"")).unwrap();
        assert_eq!(manifest.author.as_deref(), Some(author));
    }
    for author in ["", "  ", "Mila\\nBrandt", "Mila\\u001b[31m"] {
        let error = parse(format!("author = \"{author}\"")).unwrap_err();
        assert!(error.starts_with("line 5: author: "), "{error}");
    }
}

#[test]
fn a_licence_is_a_short_name() {
    let parse = |licence: &str| Manifest::parse(&with_more(&format!("licence = \"{licence}\"")));
    let longest = "A".repeat(40);
    for licence in ["MIT", "MIT OR Apache-2.0", "GPL-3.0+", &longest] {
        let manifest = parse(licence).unwrap();
        assert_eq!(manifest.licence.as_deref(), Some(licence));
    }
    for licence in ["", " ", "do what you want!", &format!("{longest}A")] {
        let error = parse(licence).unwrap_err();
        assert!(error.starts_with("line 5: licence: "), "{error}");
    }
}

#[test]
fn a_homepage_is_https() {
    let parse = |url: &str| Manifest::parse(&with_more(&format!("homepage = \"{url}\"")));
    assert!(parse("https://example.com/rates").is_ok());
    for url in [
        "http://example.com",
        "example.com",
        "https://",
        "https://github.com@example.org/",
        "https://{{host}}/",
        "javascript:alert(1)",
    ] {
        let error = parse(url).unwrap_err();
        assert!(error.starts_with("line 5: "), "{url}: {error}");
    }
}

/// `BASE` with the setting `host` and a source with this address.
fn with_host(url: &str, setting: &str) -> Result<Manifest, String> {
    let source = SOURCE.replace("https://example.com", url);
    let setting = format!("[[settings]]\nkey = \"host\"\n{setting}");
    Manifest::parse(&with_more(&format!("{setting}\n{source}")))
}

#[test]
fn a_host_is_typed_by_a_person() {
    let empty = "type = \"text\"\ndefault = \"\"";
    for url in [
        "http://{{host}}",
        "http://{{ host }}:8080/x?a={{host}}",
        "https://{{host}}/x",
    ] {
        with_host(url, empty).expect(url);
    }
    let choice = "type = \"choice\"\noptions = [\"printer\"]\ndefault = \"printer\"";
    for setting in [
        "type = \"text\"\ndefault = \"10.0.0.1\"",
        "type = \"date\"\ndefault = \"\"",
        "type = \"bool\"\ndefault = false",
        choice,
        &format!("{empty}\nneeds = \"color\""),
    ] {
        let error = with_host("http://{{host}}/x", setting).unwrap_err();
        let expected = "source `rates`: the host is a setting, so `host` has to be a text with an \
                        empty default and without `needs`: a person types it";
        assert_eq!(error, expected, "{setting}");
    }
    for url in [
        "http://a{{host}}/x",
        "http://{{host}}.lan/x",
        "http://{{host}}:{{host}}/x",
        "http://{{host}}{{host}}/x",
        "http://{{panel.language}}/x",
        "https://{{panel.units}}/x",
    ] {
        let error = with_host(url, empty).expect_err(url);
        assert!(error.starts_with("source `rates`: "), "{error}");
    }
}

#[test]
fn a_host_has_only_plain_letters() {
    for host in [
        "a.example\\\\b.example",
        "a@b.example",
        "a%2eexample",
        "a example",
        "bücher.example",
        "a.example?x",
        "a.example#x",
        "",
    ] {
        let url = format!("https://{host}/x");
        let error = with_host(&url, "type = \"text\"\ndefault = \"\"").expect_err(host);
        let is_named = ["source `rates`: the host ", "the address has "];
        assert!(is_named.iter().any(|its| error.contains(its)), "{error}");
    }
}

#[test]
fn http_stays_at_home() {
    let parse = |url: &str| {
        let source = SOURCE.replace("https://example.com", url);
        Manifest::parse(&with_more(&source))
    };
    for url in [
        "http://192.168.1.20/rates.json",
        "http://[fd12::7]:8080",
        "http://printer/status",
        "http://box.lan",
        "https://box.lan",
        "https://example.com",
    ] {
        let manifest = parse(url).expect(url);
        assert_eq!(manifest.sources[0].address().unwrap().url, url);
    }
    for url in [
        "http://example.com",
        "http://8.8.8.8/x",
        "http://box.lan.example.com",
        "http://0x08080808/x",
    ] {
        let expected = "source `rates`: with http:// only a device in the home network can be \
                        asked, other sites need https://";
        assert_eq!(parse(url).unwrap_err(), expected, "{url}");
    }
}

#[test]
fn no_calendar_in_an_address() {
    for url in ["https://example.com/{{calendar}}", "http://{{calendar}}/x"] {
        let source = SOURCE.replace("https://example.com", url);
        let expected = "source `rates`: `calendar` has names of calendars, which go to nobody";
        let text = with_more(&format!("{CALENDAR}\n{source}"));
        assert_eq!(error(&text), expected);
    }
}

/// The source would be asked all the same, and would wait for a field that the page hides.
#[test]
fn a_url_has_only_what_always_applies() {
    let source = SOURCE.replace("https://example.com", "https://example.com/?a={{station}}");
    for kind in ["type = \"text\"\ndefault = \"\"", "type = \"secret\""] {
        let setting = format!("[[settings]]\nkey = \"station\"\n{kind}");
        let with = |more: &str| with_more(&format!("{SETTING}\n{setting}\n{more}\n{source}"));
        Manifest::parse(&with("")).expect(kind);
        let expected = "source `rates`: `station` needs another setting, so only a script can ask \
                        with it, see `load`";
        assert_eq!(error(&with("needs = { large = [true] }")), expected);
    }
}

#[test]
fn a_calendar_setting_needs_calendars() {
    let without = CALENDAR.replace("\"calendars\"", "");
    let expected = "setting `calendar`: `uses` does not name `calendars`";
    assert_eq!(error(&with_more(&without)), expected);
}

#[test]
fn the_air_comes_only_with_the_weather() {
    let alone = with_more("uses = [\"air\"]");
    assert_eq!(error(&alone), "`uses`: `air` comes only with `weather`");
}

#[test]
fn at_most_eight_sources() {
    let sources = |count: usize| {
        let sources = (0..count).map(|n| SOURCE.replace("rates", &format!("rates{n}")));
        with_more(&sources.collect::<Vec<_>>().join("\n"))
    };
    assert_eq!(Manifest::parse(&sources(8)).unwrap().sources.len(), 8);
    assert_eq!(error(&sources(9)), "9 sources, at most 8 are possible");
}

#[test]
fn settings_and_options_have_a_limit() {
    let settings = |count: usize| {
        let all = (0..count)
            .map(|n| format!("[[settings]]\nkey = \"a{n}\"\ntype = \"bool\"\ndefault = true\n"));
        with_more(&all.collect::<String>())
    };
    assert!(Manifest::parse(&settings(50)).is_ok());
    assert_eq!(error(&settings(51)), "51 settings, at most 50 are possible");
    let options = |count: usize| {
        let options: Vec<_> = (0..count).map(|n| format!("\"a{n}\"")).collect();
        let options = options.join(", ");
        with_more(&format!(
            "[[settings]]\nkey = \"a\"\ntype = \"choice\"\noptions = [{options}]\ndefault = \"a0\""
        ))
    };
    assert!(Manifest::parse(&options(100)).is_ok());
    let expected = "setting `a`: 101 options, at most 100 are possible";
    assert_eq!(error(&options(101)), expected);
}

/// The pages show an address as it is written, so nothing in it may hide or turn around the rest.
#[test]
fn an_address_can_be_seen_whole() {
    let source = |url: &str| with_more(&SOURCE.replace("https://example.com", url));
    let long = |length: usize| {
        let start = "https://example.com/";
        format!("{start}{}", "a".repeat(length - start.len()))
    };
    let parse = |url: &str| Manifest::parse(&source(url));
    assert!(parse(&long(300)).is_ok());
    assert!(parse("https://example.com/%D0%BA?a={{ panel.language }}&b").is_ok());
    for url in [
        "http://192.168.1.20/rpc?a=\\u202Eeslaf=no",
        "http://192.168.1.20/on\\u001b[2K\\rrates: only draws",
        "https://example.com/\u{200b}",
        "https://example.com/курс",
        "https://example.com/a. It asks nobody",
        &long(301),
    ] {
        let error = parse(url).unwrap_err();
        assert!(error.contains("the address"), "{url}: {error}");
        let page = Manifest::parse(&with_more(&format!("homepage = \"{url}\"")));
        assert!(page.is_err(), "{url}");
    }
}

#[test]
fn a_later_key_needs_its_version() {
    let version = |text: &str| text.parse::<Version>().unwrap();
    let later = [
        ("mood", version("0.3.0")),
        ("sources.method", version("0.4.0")),
        ("later.until", version("0.4.0")),
        ("/fonts", version("0.5.0")),
        ("/extra.css", version("0.6.0")),
    ];
    let has = |file: &str| file == "fonts";
    let names = |more: &str| -> Vec<_> {
        let found = came_later(&with_more(more), has, &later);
        found.iter().map(|(name, _)| *name).collect()
    };
    let method = "[[sources]]\nname = \"a\"\n[[sources]]\nmethod = \"x\"";
    assert_eq!(names(""), ["/fonts"]);
    assert_eq!(names("mood = 1"), ["mood", "/fonts"]);
    assert_eq!(names(method), ["sources.method", "/fonts"]);
    let table = "inkberry = \"0.3.9\"\nmood = 1\nlater = { until = 1 }";
    assert_eq!(names(table), ["later.until", "/fonts"]);
    let all = format!("inkberry = \"0.5.0\"\nmood = 1\n{method}");
    assert_eq!(names(&all), [""; 0]);
}

#[test]
fn a_category_is_one_of_ours() {
    let words = Category::ALL.map(Category::word);
    let order = [
        "calendar",
        "weather",
        "news",
        "work",
        "finance",
        "travel",
        "sport",
        "entertainment",
        "photos",
        "home",
        "other",
    ];
    assert_eq!(words, order);
    for category in Category::ALL {
        let line = format!("category = \"{}\"", category.word());
        let manifest = Manifest::parse(&with_more(&line)).unwrap();
        assert_eq!(manifest.category(), category);
        assert_eq!(Category::of(category.word()), Some(category));
    }
    assert_eq!(Category::of("games"), None);
}

#[test]
fn without_a_category_it_is_other() {
    let manifest = Manifest::parse(&with_more("")).unwrap();
    assert_eq!(manifest.category(), Category::Other);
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
        (with_line(2, "api = 2"), 2, "api"),
        (with_more("category = \"games\""), 5, "games"),
        (with_more("version = \"1.2\""), 5, "version"),
        (with_more("inkberry = \"v1.2.3\""), 5, "inkberry"),
        (with_more("homepage = \"http://a.example\""), 5, "https"),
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
    assert_eq!(setting.needs, Some(Needs::Panel(Ability::Color)));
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

/// A plugin that asks one of two services.
const SERVICES: &str = r#"[[settings]]
key = "service"
type = "choice"
options = ["near", "far"]
default = "near"

[[settings]]
key = "loud"
type = "bool"
default = false

[[settings]]
key = "key"
type = "secret"
needs = { service = ["far"] }

[[settings]]
key = "tone"
type = "text"
default = "a"
needs = { loud = [true] }"#;

#[test]
fn a_setting_can_need_a_choice() {
    let manifest = Manifest::parse(&with_more(SERVICES)).unwrap();
    let applying = |chosen: Value| -> Vec<&str> {
        let values = manifest.settings_with(&keep(chosen));
        let settings = manifest.settings.iter();
        let settings = settings.filter(|its| its.applies(&values));
        settings.map(|its| &*its.key).collect()
    };
    assert_eq!(applying(json!({})), ["service", "loud"]);
    let far = json!({ "service": "far", "loud": true });
    assert_eq!(applying(far), ["service", "loud", "key", "tone"]);
}

#[test]
fn a_key_can_have_help() {
    let help = |its: &str| {
        let needs = r#"needs = { service = ["far"] }"#;
        let first = SERVICES.replacen(needs, &format!("{needs}\nhelp = {{ {its} }}"), 1);
        with_more(&first)
    };
    let text = help(r#"cost = "Free", link = "https://far.example/keys", steps = ["Sign in"]"#);
    let manifest = Manifest::parse(&text).unwrap();
    let key = manifest.settings.iter().find(|its| its.key == "key");
    let found = key.unwrap().help.as_ref().unwrap();
    assert_eq!(found.host(), Some("far.example"));
    assert_eq!(found.texts().collect::<Vec<_>>(), ["Free", "Sign in"]);
    for (its, problem) in [
        (
            r#"link = "http://far.example/""#,
            "does not start with https://",
        ),
        (
            r#"link = "javascript:alert(1)""#,
            "does not start with https://",
        ),
        (r#"link = "https://{{town}}/""#, "link: "),
        (r#"link = "https://bank.example@far.example/""#, "link: "),
        (r#"steps = ["1", "2", "3", "4", "5"]"#, "at most 4 steps"),
    ] {
        let error = error(&help(its));
        assert!(error.contains(problem), "{its}: {error}");
    }
    let elsewhere = SERVICES.replacen("type = \"bool\"", "type = \"bool\"\nhelp = {}", 1);
    let error = error(&with_more(&elsewhere));
    assert!(error.contains("only a secret or an address"), "{error}");
}

#[test]
fn what_is_needed_is_there() {
    let needs = r#"needs = { service = ["far"] }"#;
    for (other, problem) in [
        (r#"needs = { town = ["far"] }"#, "a choice or a box `town`"),
        (r#"needs = { tone = ["a"] }"#, "a choice or a box `tone`"),
        (r#"needs = { service = ["gone"] }"#, "never \"gone\""),
        ("needs = { loud = [\"on\"] }", "never \"on\""),
        ("needs = { service = [] }", "at least one value"),
        (
            r#"needs = { service = ["far"], loud = [true] }"#,
            "names one setting",
        ),
        (
            r#"needs = "buttons""#,
            "`needs` is \"color\", or one setting",
        ),
        (r#"needs = "color""#, "cannot have `needs = \"color\"`"),
    ] {
        let error = error(&with_more(&SERVICES.replace(needs, other)));
        assert!(error.contains(problem), "{other}: {error}");
    }
    let chain = SERVICES.replace(
        "type = \"bool\"",
        "type = \"bool\"\nneeds = { service = [\"far\"] }",
    );
    let error = error(&with_more(&chain));
    assert!(
        error.contains("`loud`, which has `needs` itself"),
        "{error}"
    );
}

#[test]
fn only_an_empty_text_can_be_filled_in() {
    let setting = |lines: &str| {
        with_more(&format!(
            "[[settings]]\nkey = \"town\"\nprefill = \"place\"\n{lines}"
        ))
    };
    let manifest = Manifest::parse(&setting("type = \"text\"\ndefault = \"\"")).unwrap();
    assert_eq!(manifest.settings[0].prefill, Some(Prefill::Place));
    for lines in [
        "type = \"text\"\ndefault = \"Berlin\"",
        "type = \"text\"\ndefault = \"\"\nneeds = \"color\"",
        "type = \"date\"\ndefault = \"\"",
        "type = \"secret\"",
    ] {
        let error = error(&setting(lines));
        assert!(error.contains("`town`: `prefill` is for a text"), "{error}");
    }
}

#[test]
fn an_address_may_contain_settings() {
    let address = "https://example.com/{{large}}?large={{ large }}";
    let source = SOURCE.replace("https://example.com", address);
    let manifest = Manifest::parse(&with_more(&format!("{SETTING}\n{source}"))).unwrap();
    assert_eq!(manifest.sources[0].address().unwrap().url, address);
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
    let text = with_more(&SOURCE.replace("https://example.com", "http://192.168.1.20"));
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(
        manifest.sources[0].address().unwrap().url,
        "http://192.168.1.20"
    );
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
    for name in ["weather", "air", "calendars", "photos", "place"] {
        assert_eq!(
            error(&with_more(&SOURCE.replace("rates", name))),
            format!("source `{name}`: shared data has this name")
        );
    }
}

/// A source that asks by its script, with everything that belongs to it.
const LOAD: &str = r#"sites = ["api.example.com", "*.example.org", "api.example.net:8443"]

[[settings]]
key = "key"
type = "secret"

[[settings]]
key = "feed"
type = "address"
optional = true

[[sources]]
name = "news"
load = "load.js"
every = "1h""#;

#[test]
fn a_source_can_be_a_script() {
    let manifest = Manifest::parse(&with_more(LOAD)).unwrap();
    let source = manifest.sources.last().unwrap();
    assert_eq!(source.load().unwrap().file, "load.js");
    assert_eq!((source.address(), source.is_calendar()), (None, false));
    assert_eq!(manifest.code_files(), ["load.js"]);
    assert!(manifest.script.is_none() && manifest.has_code());

    let sites: Vec<_> = manifest.sites.iter().map(ToString::to_string).collect();
    let expected = ["api.example.com", "*.example.org", "api.example.net:8443"];
    assert_eq!(sites, expected);
    let secrets: Vec<_> = manifest.secrets().map(|its| &*its.key).collect();
    assert_eq!(secrets, ["key"]);
}

#[test]
fn a_site_covers_exact_hosts() {
    let covers = |site: &str, host: &str, port| {
        let site: inkberry_core::sites::SiteName = site.parse().unwrap();
        site.covers(host, port)
    };
    assert!(covers("API.example.com", "api.example.com", 443));
    assert!(!covers("example.com", "api.example.com", 443));
    assert!(!covers("example.com", "example.com", 8443));
    assert!(covers("example.com:8443", "example.com", 8443));
    assert!(covers("*.example.com", "a.b.example.com", 443));
    assert!(!covers("*.example.com", "example.com", 443));
    assert!(!covers("*.example.com", "notexample.com", 443));
    assert!(!covers("*.example.com", ".example.com", 443));
}

#[test]
fn a_site_is_a_public_host() {
    for wrong in [
        "",
        "*",
        "*.com",
        "com",
        "localhost",
        "nas.local",
        "*.lan",
        "192.168.1.5",
        "8.8.8.8",
        "[::1]",
        "134744072",
        "1.0x7f",
        "https://example.com",
        "example.com/x",
        "a.*.example.com",
        "example..com",
        "example.com.",
        "user@example.com",
        "example.com:0",
        "example.com:99999",
        "exämple.com",
    ] {
        let sites = LOAD.replacen("api.example.com", wrong, 1);
        let error = Manifest::parse(&with_more(&sites)).unwrap_err().to_string();
        let is_at_home = ["localhost", "nas.local", "*.lan", "192.168.1.5"].contains(&wrong);
        assert!(!is_at_home || error.contains("at home"), "{wrong}: {error}");
        assert!(wrong != "*.com" || !error.contains("at home"), "{error}");
    }
}

#[test]
fn what_belongs_to_a_load_is_checked() {
    let changed = |from: &str, to: &str| {
        assert!(LOAD.contains(from), "{from}");
        let text = with_more(&LOAD.replacen(from, to, 1));
        Manifest::parse(&text).unwrap_err()
    };
    let load = "load = \"load.js\"";
    let url = "url = \"https://api.example.com/\"\nformat = \"json\"";
    for (from, to, expected) in [
        (load, "", "it needs a `url` and a `format`, or a `load`"),
        (
            load,
            "url = \"https://api.example.com/\"",
            "it needs a `format`",
        ),
        (
            load,
            "load = \"load.rb\"",
            "ends neither with .js nor with .py",
        ),
        (load, "load = \"../load.js\"", ""),
        (
            load,
            &format!("{load}\n{url}"),
            "neither `url` nor `format`",
        ),
        (load, url, "`sites` are for a source with `load`"),
        (
            "type = \"secret\"",
            "type = \"secret\"\ndefault = \"x\"",
            "no default",
        ),
        (
            "type = \"address\"",
            "type = \"address\"\ndefault = \"\"",
            "no default",
        ),
        ("type = \"secret\"", "type = \"text\"", "it needs a default"),
        (
            "type = \"secret\"",
            "type = \"text\"\ndefault = \"\"\noptional = true",
            "only a secret or an address is optional",
        ),
    ] {
        let error = changed(from, to);
        assert!(error.contains(expected), "{to}: {error}");
    }
    let only_address = "[[settings]]\nkey = \"feed\"\ntype = \"address\"";
    let error = Manifest::parse(&with_more(only_address)).unwrap_err();
    assert!(
        error.contains("an address is for a source with `load`"),
        "{error}"
    );
}

fn keep(value: Value) -> Map {
    serde_json::from_value(value).unwrap()
}

/// Everything that draws or shows takes its settings from here.
#[test]
fn a_secret_is_never_a_setting() {
    let manifest = Manifest::parse(&with_more(LOAD)).unwrap();
    let chosen: Map = keep(json!({ "key": "abc", "feed": "https://a.example/x" }));
    let settings = manifest.settings_with(&chosen);
    assert_eq!(settings.get("key"), None);
    assert_eq!(settings["feed"], "https://a.example/x");
    assert_eq!(manifest.settings_with(&Map::new())["feed"], "");
    let misfits = manifest.misfits(&chosen);
    assert!(
        misfits.len() == 1 && misfits[0].contains("`secrets`"),
        "{misfits:?}"
    );
    for wrong in [
        "example.com",
        "ftp://a.example",
        "https://a b",
        "https://{{key}}/",
    ] {
        let chosen = keep(json!({ "feed": wrong }));
        assert_eq!(manifest.misfits(&chosen).len(), 1, "{wrong}");
    }
}

/// A secret can stand in an ordinary address, but never be its host.
#[test]
fn a_secret_in_an_address() {
    let with = |url: &str| {
        let setting = "[[settings]]\nkey = \"key\"\ntype = \"secret\"";
        let source = format!("name = \"a\"\nurl = \"{url}\"\nformat = \"json\"\nevery = \"1h\"");
        Manifest::parse(&with_more(&format!("{setting}\n[[sources]]\n{source}")))
    };
    assert!(with("https://api.example.com/?key={{key}}").is_ok());
    assert!(with("https://{{key}}/").is_err());
}

#[test]
fn an_older_program_names_what_it_lacks() {
    let needs: Vec<_> = came_later(&with_more(LOAD), |_| false, inkberry_core::manifest::LATER)
        .into_iter()
        .map(|(name, version)| format!("{name} {version}"))
        .collect();
    let expected = [
        "sites 0.2.0",
        "sources.load 0.2.0",
        "settings.type=address 0.2.0",
        "settings.type=secret 0.2.0",
    ];
    assert_eq!(needs, expected);
    let script = |file: &str, more: &str| {
        let text = with_more(&format!("script = \"{file}\"\n{more}"));
        assert!(Manifest::parse(&text).is_ok(), "{file}");
        let later = came_later(&text, |_| false, inkberry_core::manifest::LATER);
        later.into_iter().map(|(name, _)| *name).collect::<Vec<_>>()
    };
    assert_eq!(script("main.py", ""), ["script=*.py"]);
    assert_eq!(script("main.py", "inkberry = \"0.2.0\""), [""; 0]);
    let town = "[[settings]]\nkey = \"town\"\ntype = \"text\"\ndefault = \"\"\nprefill = \"place\"";
    assert_eq!(script("main.js", town), ["settings.prefill"]);
    let needs = SERVICES.replace("\"secret\"", "\"text\"\ndefault = \"\"");
    assert_eq!(script("main.js", &needs), ["settings.needs.*"]);
    assert_eq!(script("main.js", CHOICE), [""; 0]);
    let uses = |more: &str| {
        let text = with_more(&format!("uses = [\"weather\"{more}]"));
        let later = came_later(&text, |_| false, inkberry_core::manifest::LATER);
        later
            .iter()
            .map(|its| format!("{} {}", its.0, its.1))
            .collect::<Vec<_>>()
    };
    assert_eq!(uses(", \"air\""), ["uses=air 0.2.1"]);
    assert_eq!(uses(""), [""; 0]);
    let none = came_later(SPEC, |_| false, inkberry_core::manifest::LATER);
    assert!(none.is_empty());
}
