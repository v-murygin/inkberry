use inkberry_core::data::Place;
use inkberry_core::i18n::Locale;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{
    Calendar, Document, Fingerprint, Hours, Link, Margins, Role, Screen, Secret, Settings, Source,
    Turn, Weekday, look,
};
use jiff::civil::{date, time};
use serde_json::json;
use toml::Table;

const THEMES: [&str; 2] = ["plain", "loud"];
const EVERYTHING: &str = r#"
lang = "ru"
imperial = true
twelve_hours = true
change_every_minutes = 30
by_hand_minutes = 5
fast = false
labels = false
rotation = 90
region = "DE"
time_zone = "Europe/Paris"
light = false

[margins]
top = 3
right = 99
left = 10

[place]
name = "Berlin"
latitude = 52.52
longitude = 13.41
time_zone = "Europe/Berlin"

[buttons]
B = "nothing"
C = { action = 1 }

[[calendars]]
name = "Family"
link = "https://calendar.example/family.ics"

[[screens]]
id = "morning"
plugin = "card"
when = { days = ["fri"], from = "06:00", to = "09:30" }
theme = "plain"
name = "Early"
view = "hours"
place = { name = "Tokyo", latitude = 35.69, longitude = 139.69, time_zone = "Asia/Tokyo" }
imperial = false
rests_on = "2026-12-29"
out = true
settings = { text = "Hello", large = true }
"#;

#[test]
fn new_settings_are_written_and_read() {
    let settings = Settings::parse(EVERYTHING, &THEMES).unwrap();
    let expected = Settings {
        lang: Some("ru".to_owned()),
        imperial: true,
        twelve_hours: true,
        region: Some("DE".to_owned()),
        time_zone: Some("Europe/Paris".to_owned()),
        place: Some(Place {
            name: "Berlin".to_owned(),
            latitude: 52.52,
            longitude: 13.41,
            time_zone: "Europe/Berlin".to_owned(),
        }),
        change_every_minutes: 30,
        by_hand_minutes: 5,
        fast: false,
        light: false,
        labels: false,
        rotation: Turn::Right,
        margins: Margins {
            top: 3,
            right: 99, // more than a panel uses
            bottom: 0,
            left: 10,
        },
        buttons: [
            ("B".to_owned(), Role::Nothing),
            ("C".to_owned(), Role::Action(1)),
        ]
        .into(),
        accounts: Vec::new(),
        calendars: vec![Calendar {
            name: "Family".to_owned(),
            source: Source::Link(Link::new("https://calendar.example/family.ics").unwrap()),
        }],
        screens: vec![Screen {
            id: "morning".to_owned(),
            plugin: "card".to_owned(),
            when: Some(Hours {
                days: vec![Weekday::Fri],
                from: time(6, 0, 0, 0),
                to: time(9, 30, 0, 0),
            }),
            theme: Some("plain".to_owned()),
            name: Some("Early".to_owned()),
            view: Some("hours".to_owned()),
            place: Some(Place {
                name: "Tokyo".to_owned(),
                latitude: 35.69,
                longitude: 139.69,
                time_zone: "Asia/Tokyo".to_owned(),
            }),
            imperial: Some(false),
            rests_on: Some(date(2026, 12, 29)),
            out: true,
            secrets: Default::default(),
            trusted: Default::default(),
            settings: serde_json::from_value(json!({ "text": "Hello", "large": true })).unwrap(),
        }],
    };
    assert_eq!(settings, expected);
    let written = toml::to_string(&settings).unwrap();
    assert_eq!(Settings::parse(&written, &THEMES), Ok(expected));

    let locale = Locale {
        lang: "ru".to_owned(),
        region: Some("DE".to_owned()),
        time_zone: "Europe/Berlin".to_owned(),
        imperial: true,
        twelve_hours: true,
        place: settings.place.clone(),
    };
    assert_eq!(settings.locale(), locale);
}

#[test]
fn the_clock_has_24_hours_until_somebody_chooses() {
    // As a hand has written it, and a file without it.
    for text in ["twelve_hours = false", "lang = \"en\"\nregion = \"US\""] {
        let mut read = document(text);
        assert_eq!(read.unknown(), [""; 0]);
        assert!(!read.settings.locale().twelve_hours, "{text}");
        read.settings.twelve_hours = true;
        let again = document(&read.text().unwrap());
        assert!(again.settings.locale().twelve_hours, "{text}");
    }
}

#[test]
fn a_language_that_nobody_chose_is_not_written() {
    let mut read = document("fast = false");
    assert_eq!(read.settings.lang, None);
    assert_eq!(read.settings.language(), "en");
    assert_eq!(read.settings.locale().lang, "en");
    let text = read.text().unwrap();
    assert!(!text.contains("lang"), "{text}");

    read.settings.lang = Some("ru".to_owned());
    assert_eq!(read.settings.language(), "ru");
    assert_eq!(document(&read.text().unwrap()).settings, read.settings);
}

#[test]
fn the_phones_zone_counts_without_a_place() {
    let mut settings = Settings::default();
    assert_eq!(settings.locale().time_zone, "UTC");
    settings.time_zone = Some("Europe/Paris".to_owned());
    assert_eq!(settings.locale().time_zone, "Europe/Paris");
    settings.place = document(EVERYTHING).settings.place;
    assert_eq!(settings.locale().time_zone, "Europe/Berlin");
}

#[test]
fn mistakes_in_settings_name_the_line() {
    let error = |text: &str| Settings::parse(text, &THEMES).expect_err(text);

    let wrong_type = error("lang = 5");
    assert!(wrong_type.starts_with("line 1: "), "{wrong_type}");

    let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
    let unknown = error(&format!("{screen}settigns = {{}}"));
    assert!(unknown.starts_with("line 4: "), "{unknown}");
    assert!(unknown.contains("settigns"), "{unknown}");

    let twice = error(&screen.repeat(2));
    assert_eq!(twice, "two screens are called `a`");
}

/// Keys of a later version in every part of it.
const LATER: &str = r#"lang = "en"
font = "serif"

[place]
name = "Berlin"
latitude = 52.52
altitude = 34
longitude = 13.41
time_zone = "Europe/Berlin"

[network]
proxy = { host = "example.com" }
since = 2026-12-29

[[screens]]
id = "a"
plugin = "card"
colour = "red"
when = { from = "06:00", season = "winter" }

[[screens]]
id = "b"
plugin = "card"
size = 2

[[screens]]
id = "c"
plugin = "card"
colour = "blue"
"#;

fn document(text: &str) -> Document {
    Document::parse(text, &THEMES).expect(text)
}

#[test]
fn unknown_keys_survive() {
    let mut changed = document(LATER);
    changed.settings.lang = Some("ru".to_owned());
    changed.settings.screens.swap(0, 1);
    changed.settings.screens.pop();

    let text = changed.text().unwrap();
    assert!(text.starts_with("# "), "{text}");
    assert_eq!(document(&text).settings, changed.settings);
    let file: Table = text.parse().unwrap();
    let before: Table = LATER.parse().unwrap();
    for key in ["font", "network"] {
        assert_eq!(file[key], before[key]);
    }
    assert_eq!(file["place"]["altitude"].as_integer(), Some(34));
    let screens = &file["screens"];
    assert_eq!(screens[0]["id"].as_str(), Some("b"));
    assert_eq!(screens[0]["size"].as_integer(), Some(2));
    assert_eq!(screens[0].get("colour"), None);
    assert_eq!(screens[1]["colour"].as_str(), Some("red"));
    assert_eq!(screens[1]["when"]["season"].as_str(), Some("winter"));
    assert!(!text.contains("blue"), "{text}");

    changed.settings.place = None;
    changed.settings.screens[1].when = None;
    let text = changed.text().unwrap();
    assert_eq!(document(&text).settings, changed.settings);
    assert!(!text.contains("altitude"), "{text}");
    assert!(!text.contains("season"), "{text}");
}

#[test]
fn unknown_keys_go_with_their_screen() {
    let mut changed = document(LATER);
    let before = changed.settings.clone();
    let mut without = before.clone();
    without.screens.retain(|screen| screen.id != "a");
    changed.replace(without);
    changed.replace(before);
    let text = changed.text().unwrap();
    assert!(!text.contains("red") && !text.contains("winter"), "{text}");
    for stays in ["altitude", "network", "size = 2", "blue"] {
        assert!(text.contains(stays), "{stays}: {text}");
    }
}

#[test]
fn unknown_keys_are_named() {
    let expected = [
        "line 2: unknown key `font`",
        "line 7: unknown key `place.altitude`",
        "line 11: unknown key `network`",
        "line 18: unknown key `screens.colour`",
        "line 19: unknown key `screens.when.season`",
        "line 24: unknown key `screens.size`",
        "line 29: unknown key `screens.colour`",
    ];
    assert_eq!(document(LATER).unknown(), expected);
    assert_eq!(Settings::parse(LATER, &THEMES).unwrap_err(), expected[0]);
    assert!(document(EVERYTHING).unknown().is_empty());
}

#[test]
fn what_a_screen_holds_is_its_own() {
    let text = "[[screens]]\nid = \"a\"\nplugin = \"gone\"\n\
        settings = { list = [1, { id = \"x\" }], deep = { colour = \"red\" }, at = 08:00:00 }";
    let mut read = document(text);
    assert!(read.unknown().is_empty(), "{:?}", read.unknown());
    let settings = &read.settings.screens[0].settings;
    assert_eq!(settings["list"], json!([1, { "id": "x" }]));
    assert_eq!(settings["deep"], json!({ "colour": "red" }));
    assert_eq!(
        document(&read.text().unwrap()).settings.screens,
        read.settings.screens
    );

    // What is taken away stays away.
    read.settings.screens[0].settings.remove("deep");
    let text = read.text().unwrap();
    assert!(!text.contains("deep"), "{text}");
}

#[test]
fn settings_are_written_and_read() {
    let mut read = document(EVERYTHING);
    let roles = [
        ("B", Role::Nothing),
        ("C", Role::Action(1)),
        ("D", Role::Screen("morning".to_owned())),
        ("E", Role::Refresh),
    ];
    read.settings.buttons = roles.map(|(button, role)| (button.to_owned(), role)).into();
    let screen = &mut read.settings.screens[0].settings;
    screen.insert("list".to_owned(), json!(["a", 1, { "b": false }]));
    screen.insert("number".to_owned(), json!(-1.5));
    assert_eq!(document(&read.text().unwrap()).settings, read.settings);

    let smallest = document("");
    assert_eq!(
        document(&smallest.text().unwrap()).settings,
        smallest.settings
    );
}

#[test]
fn what_toml_cannot_hold_is_an_error() {
    let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
    let expected = "the settings of a screen hold a value that cannot be written";
    let error = Document::parse(&format!("{screen}settings = {{ a = nan }}"), &THEMES).unwrap_err();
    assert_eq!(error, expected);

    let mut read = document(screen);
    let settings = &mut read.settings.screens[0].settings;
    settings.insert("a".to_owned(), json!(null));
    assert_eq!(read.text().unwrap_err(), expected);
}

#[test]
fn mistakes_never_show_a_value() {
    let error = |text: &str| Document::parse(text, &THEMES).expect_err(text);
    let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
    let from = format!("{screen}when = {{ from = \"secret\" }}");
    let roles = "line 2: `buttons.B`: expected one of `action`, `screen`, `refresh`, `nothing`";
    for (text, message) in [
        (
            r#"lang = ["https://secret/x"]"#,
            "line 1: `lang`: expected a string",
        ),
        (
            "[place]\nlatitude = \"a, expected secret\"",
            "line 2: `place.latitude`: expected f64",
        ),
        ("[buttons]\nB = \"secret\"", roles),
        ("[buttons]\nB = { secret = 1 }", roles),
        (&from, "line 4: `screens.when.from`: cannot be used"),
        (
            "[[screens]]\nplugin = \"secret\"",
            "line 1: `screens`: missing field `id`",
        ),
        (
            "rotation = 45",
            "line 1: `rotation`: expected 0, 90, 180 or 270",
        ),
        (
            "theme = \"secret\"",
            "line 1: `theme`: expected one of `plain`, `loud`",
        ),
        (
            "[[calendars]]\nname = \"a\"\nlink = \"ftp://secret\"",
            "line 3: `calendars.link`: expected an address that begins with https, http or webcal",
        ),
        ("lang = https://secret", "line 1: not valid TOML"),
        ("lang = \"en\"\nfast = ", "line 2: not valid TOML"),
    ] {
        assert_eq!(error(text), message, "{text}");
    }

    // Texts that look like a part of a message, in every place that takes something else.
    for value in [
        r#""secret""#,
        r#""invalid type: x, expected secret""#,
        r#""x\nin `secret`""#,
        r#"["secret"]"#,
        r#"[["secret"]]"#,
        r#"{ secret = "secret" }"#,
        r#"{ screen = ["secret"] }"#,
    ] {
        for text in [
            format!("imperial = {value}"),
            format!("rotation = {value}"),
            format!("theme = {value}"),
            format!("by_hand_minutes = {value}"),
            format!("place = {value}"),
            format!("[place]\nlongitude = {value}"),
            format!("[buttons]\nB = {value}"),
            format!("screens = {value}"),
            format!("calendars = {value}"),
            format!("[[calendars]]\nname = {value}"),
            format!("[[calendars]]\nname = \"a\"\nlink = {value}"),
            format!("{screen}settings = {value}"),
            format!("{screen}theme = {value}"),
            format!("{screen}when = {value}"),
            format!("{screen}when = {{ days = {value} }}"),
            format!("{screen}when = {{ to = {value} }}"),
        ] {
            let Err(message) = Document::parse(&text, &THEMES) else {
                assert!(value.starts_with('{'), "{text}"); // a table of the screen's own
                continue;
            };
            assert!(!message.contains("secret"), "{message}");
        }
    }
}

#[test]
fn an_unknown_theme_is_a_mistake_in_its_line() {
    let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
    for (text, line, key) in [
        ("lang = \"en\"\ntheme = \"loud!\"\n".to_owned(), 2, "theme"),
        (
            format!("{screen}\n{}theme = \"loud!\"", screen.replace('a', "b")),
            8,
            "screens.theme",
        ),
    ] {
        let error = Settings::parse(&text, &THEMES).unwrap_err();
        let expected = format!("line {line}: `{key}`: expected one of `plain`, `loud`");
        assert_eq!(error, expected);
    }
}

/// In old files there is one theme for all screens, which each could replace.
#[test]
fn an_old_file_goes_on() {
    let screen =
        |id: &str, own: &str| format!("[[screens]]\nid = \"{id}\"\nplugin = \"card\"\n{own}\n");
    let screens = screen("a", "") + &screen("b", "theme = \"loud\"");
    let themes = |settings: &Settings| -> Vec<Option<String>> {
        let screens = settings.screens.iter();
        screens.map(|screen| screen.theme.clone()).collect()
    };
    let [plain, loud] = THEMES.map(|theme| Some(theme.to_owned()));
    let old = document(&format!("theme = \"plain\"\n{screens}"));
    assert_eq!(themes(&old.settings), [plain, loud.clone()]);
    assert_eq!(old.unknown(), [""; 0]);
    let text = old.text().unwrap();
    assert!(!text.parse::<Table>().unwrap().contains_key("theme"));
    let new = Settings::parse(&text, &THEMES);
    assert_eq!(new, Ok(old.settings));

    assert_eq!(themes(&document(&screens).settings), [None, loud]);
}

/// As an early version of the program wrote it.
#[test]
fn a_file_of_an_early_version_keeps_its_looks() {
    let old = "imperial = false\nchange_every_minutes = 0\nby_hand_minutes = 10\nfast = true\n\
        labels = true\nrotation = 90\ntheme = \"loud\"\n\n\
        [place]\nname = \"Berlin\"\nlatitude = 52.52\nlongitude = 13.41\n\
        time_zone = \"Europe/Berlin\"\n\n[buttons]\nD = { screen = \"w\" }\n\n\
        [[screens]]\nid = \"w\"\nplugin = \"weather\"\nsettings = {}\n\n\
        [[screens]]\nid = \"c\"\nplugin = \"card\"\ntheme = \"plain\"\n\
        when = { days = [\"fri\"], from = \"06:00:00\", to = \"09:30:00\" }\n\
        settings = { text = \"One\" }\n";
    let read = document(old);
    let looks = "looks = [\"plain\", \"loud\"]";
    let screens = read.settings.screens.iter();
    let shown: Vec<_> = screens
        .map(|screen| look(screen, &plugin(looks), &THEMES).to_owned())
        .collect();
    assert_eq!(shown, ["loud", "plain"]);

    let text = read.text().unwrap();
    let again = document(&text);
    assert_eq!(again.settings, read.settings);
    assert_eq!(again.unknown(), [""; 0]);
    let mut before: Table = old.parse().unwrap();
    let mut after: Table = text.parse().unwrap();
    before.remove("theme");
    let first = after["screens"][0].as_table_mut().unwrap();
    assert_eq!(first.remove("theme"), Some("loud".into()));
    after.remove("light"); // is newer
    after.remove("margins");
    after.remove("twelve_hours");
    after.remove("calendars");
    assert_eq!(after, before);
}

#[test]
fn new_keys_are_written_only_if_used() {
    let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
    let file = |more: &str| {
        let read = document(&format!("{screen}{more}\ncolour = \"red\"\n"));
        let text = read.text().unwrap();
        assert_eq!(document(&text).settings, read.settings, "{more}");
        text
    };
    let without = file("");
    let written = "[[screens]]\ncolour = \"red\"\nid = \"a\"\nplugin = \"card\"\n\n\
        [screens.settings]\n";
    assert!(without.ends_with(written), "{without}");

    let place = "{ name = \"X\", latitude = 1.0, longitude = 2.0, time_zone = \"UTC\" }";
    for (key, value) in [
        ("name", "\"Mine\""),
        ("view", "\"hours\""),
        ("place", place),
        ("rests_on", "\"2026-12-29\""),
        ("out", "true"),
    ] {
        let mut file: Table = file(&format!("{key} = {value}")).parse().unwrap();
        let screen = file["screens"][0].as_table_mut().unwrap();
        let expected = format!("value = {value}").parse::<Table>().unwrap();
        assert_eq!(screen.remove(key).as_ref(), expected.get("value"));
        let without: Table = without.parse().unwrap();
        assert_eq!(file, without, "{key}");
    }
}

/// A plugin with this line in its manifest.
fn plugin(line: &str) -> Manifest {
    let text = format!("id = \"a\"\napi = 0\nname = \"A\"\nupdate = \"1h\"\n{line}\n");
    Manifest::parse(&text).unwrap()
}

#[test]
fn a_look_the_plugin_has() {
    const KNOWN: [&str; 3] = ["calendar", "colour", "board"];
    let all = r#"looks = ["colour", "calendar", "board"]"#;
    let without = r#"looks = ["glass", "board", "colour"]"#;
    for (looks, chosen, expected) in [
        (all, Some("board"), "board"),
        (all, None, "calendar"),
        (all, Some("glass"), "calendar"),
        (without, Some("colour"), "colour"),
        (without, Some("calendar"), "board"),
        (without, Some("glass"), "board"), // of a newer program
        (without, None, "board"),
        ("looks = []", Some("board"), "calendar"),
        ("", Some("board"), "calendar"),
    ] {
        let screen = Screen {
            theme: chosen.map(str::to_owned),
            ..Screen::default()
        };
        let found = look(&screen, &plugin(looks), &KNOWN).to_owned();
        assert_eq!(found, expected, "{looks} {chosen:?}");
    }
}

#[test]
fn a_screen_may_have_a_place_of_its_own() {
    let settings = document(EVERYTHING).settings;
    let there = &settings.screens[0];
    let here = &Screen::default();
    let place = |screen| settings.place_of(screen).map(|place| place.name.as_str());
    assert_eq!((place(there), place(here)), (Some("Tokyo"), Some("Berlin")));

    let zone = |screen, uses| settings.locale_of(screen, &plugin(uses)).time_zone;
    let weather = r#"uses = ["weather"]"#;
    assert_eq!(zone(there, weather), "Asia/Tokyo");
    assert_eq!(zone(here, weather), "Europe/Berlin");
    // Or an appointment at ten would stand there at another hour.
    let both = r#"uses = ["weather", "calendars"]"#;
    assert_eq!(zone(there, both), "Europe/Berlin");
}

#[test]
fn a_screen_may_have_units_of_its_own() {
    for home in [false, true] {
        for own in [None, Some(false), Some(true)] {
            let own_line = own.map_or(String::new(), |own| format!("imperial = {own}\n"));
            let text = format!(
                "imperial = {home}\n[[screens]]\nid = \"a\"\nplugin = \"weather\"\n{own_line}"
            );
            let settings = document(&text).settings;
            let screen = &settings.screens[0];
            assert_eq!(screen.imperial, own, "{text}");
            let locale = settings.locale_of(screen, &plugin(r#"uses = ["weather"]"#));
            assert_eq!(locale.imperial, own.unwrap_or(home), "{text}");
            assert_eq!(settings.locale().imperial, home);
        }
    }
}

#[test]
fn calendars_are_read() {
    let calendar =
        |name: &str| format!("[[calendars]]\nname = \"{name}\"\nlink = \"https://a.example/x\"\n");
    let error = |text: &str| Document::parse(text, &THEMES).expect_err(text);
    let longest = "ж".repeat(40);
    let read = document(&(calendar("Work") + &calendar(&longest))).settings;
    let names: Vec<_> = read.calendars.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Work", &longest]);
    assert_eq!(
        read.calendars[0].source.link().unwrap().url(),
        "https://a.example/x"
    );

    assert_eq!(
        error(&calendar("Work").repeat(2)),
        "two calendars are called `Work`"
    );
    for wrong in ["", &"x".repeat(41)] {
        assert_eq!(
            error(&(calendar("Work") + &calendar(wrong))),
            "line 5: `calendars.name`: expected 1 to 40 letters"
        );
    }
}

#[test]
fn unknown_keys_stay_with_their_calendar() {
    let calendar = |name: &str, color: &str| {
        format!(
            "[[calendars]]\nname = \"{name}\"\nlink = \"https://a.example/x\"\ncolor = \"{color}\"\n"
        )
    };
    let mut read = document(&(calendar("Work", "red") + &calendar("Home", "blue")));
    assert_eq!(read.unknown()[1], "line 8: unknown key `calendars.color`");
    read.settings.calendars.remove(0);
    let file: Table = read.text().unwrap().parse().unwrap();
    let calendars = file["calendars"].as_array().unwrap();
    assert_eq!(calendars.len(), 1);
    assert_eq!(calendars[0]["color"].as_str(), Some("blue"));
}

#[test]
fn a_link_is_never_printed() {
    let link = Link::new("https://a.example/secret").unwrap();
    let settings = Settings {
        calendars: vec![Calendar {
            name: "Work".to_owned(),
            source: Source::Link(link.clone()),
        }],
        ..Settings::default()
    };
    for text in [format!("{link:?}"), format!("{settings:?}")] {
        assert!(text.contains('…') && !text.contains("secret"), "{text}");
    }
    for wrong in ["ftp://host/secret", "secret", "secret://https://x", ""] {
        let error = Link::new(wrong).unwrap_err();
        assert!(!error.contains("secret"), "{error}");
    }

    for text in ["webcal://a.example/x", " WEBCAL://a.example/x "] {
        assert_eq!(Link::new(text).unwrap().url(), "https://a.example/x");
    }
    let at_home = Link::new("HTTP://192.168.1.5/X").unwrap();
    assert_eq!(at_home.url(), "http://192.168.1.5/X");

    let written = toml::to_string(&settings).unwrap();
    assert_eq!(document(&written).settings, settings);
}

#[test]
fn a_secret_never_prints_itself() {
    let text = "[[screens]]\nid = \"a\"\nplugin = \"a\"\n[screens.secrets]\nkey = \" abc-123 \"\n";
    let settings: Settings = toml::from_str(text).unwrap();
    let secret = &settings.screens[0].secrets["key"];
    assert_eq!(secret.reveal(), "abc-123");
    assert!(!format!("{settings:?}").contains("abc"));
    let written = toml::to_string(&settings).unwrap();
    assert!(written.contains("key = \"abc-123\""), "{written}");
    for wrong in ["", "  ", "a\nb"] {
        let error = Secret::new(wrong).unwrap_err();
        assert!(error.contains("one line"), "{error}");
    }
    let wrong = text.replace("\" abc-123 \"", "[\"abc\"]");
    let error = toml::from_str::<Settings>(&wrong).unwrap_err();
    assert!(!error.message().contains("abc"), "{error}");
}

/// As the pages of a device show it, so that people can compare the two.
#[test]
fn a_fingerprint_is_written_in_pairs() {
    let mut bytes = [0xAB; 32];
    bytes[1] = 0x0C;
    let text = format!("AB:0C{}", ":AB".repeat(30));
    assert_eq!(Fingerprint(bytes).to_string(), text);
    assert_eq!(text.parse(), Ok(Fingerprint(bytes)));
    assert_eq!(text.to_lowercase().parse(), Ok(Fingerprint(bytes)));
    for wrong in [
        "",
        "AB:0C",
        &text[3..],
        &format!("{text}:AB"),
        &text.replace("0C", "+C"),
    ] {
        assert!(wrong.parse::<Fingerprint>().is_err(), "{wrong}");
    }
    let screen = "[[screens]]\nid = \"a\"\nplugin = \"a\"\n[screens.trusted]\n";
    let settings: Settings =
        toml::from_str(&format!("{screen}\"nas.lan:8006\" = \"{text}\"\n")).unwrap();
    assert_eq!(
        settings.screens[0].trusted["nas.lan:8006"],
        Fingerprint(bytes)
    );
    let written = toml::to_string(&settings).unwrap();
    assert_eq!(toml::from_str(&written), Ok(settings));
}

const SOURCES: &str = r#"[[accounts]]
id = "1"
address = "https://cloud.example/dav"
user = "mila"
password = "s3cret"
color = "red"

[[calendars]]
name = "Choir"
account = { id = "1", address = "https://cloud.example/dav/choir/" }

[[calendars]]
name = "Club"
file = "0f3a.ics"

[[calendars]]
name = "Holidays"
holidays = { country = "DE", region = "DE-BY", school = true }
"#;

#[test]
fn calendars_have_one_source_each() {
    let mut read = document(SOURCES);
    assert_eq!(read.unknown(), ["line 6: unknown key `accounts.color`"]);
    let calendars = &read.settings.calendars;
    assert!(matches!(&calendars[0].source, Source::Account(its) if its.id == "1"));
    assert_eq!(calendars[1].source, Source::File("0f3a.ics".to_owned()));
    assert!(matches!(&calendars[2].source, Source::Holidays(its) if its.school));
    let text = read.text().unwrap();
    assert_eq!(document(&text).settings, read.settings);
    assert!(text.contains("color = \"red\""), "{text}");
    assert!(!format!("{:?}", read.settings).contains("s3cret"));
    read.settings.accounts[0].user = "rosa".to_owned();
    assert!(read.text().unwrap().contains("color = \"red\""));

    let error = |text: &str| Document::parse(text, &THEMES).expect_err(text);
    let calendar = |source: &str| format!("[[calendars]]\nname = \"x\"\n{source}\n");
    for wrong in [
        "",
        "file = \"a.ics\"\nlink = \"https://a.example/x\"",
        "file = \"../settings.toml\"",
        "file = \"../a.ics\"",
        "file = \".ics\"",
        "account = { id = \"1\", address = \"https://cloud.example/s3cret\" }",
    ] {
        let error = error(&calendar(wrong));
        assert!(
            !error.contains("s3cret") && !error.contains(".."),
            "{error}"
        );
    }
}

#[test]
fn the_town_is_told_from_others_of_its_name() {
    let place = |name: &str, latitude, longitude| {
        Some(Place {
            name: name.to_owned(),
            latitude,
            longitude,
            time_zone: "America/New_York".to_owned(),
        })
    };
    let mut settings = Settings::default();
    assert_eq!(settings.town(), None);
    settings.place = place("Portland", 45.52345, -122.67621);
    assert_eq!(settings.town().unwrap(), "Portland (45.52, -122.68)");
    settings.region = Some("US".to_owned());
    assert_eq!(settings.town().unwrap(), "Portland, US (45.52, -122.68)");
    settings.place = place("Portland", 43.66147, -70.25533);
    assert_eq!(settings.town().unwrap(), "Portland, US (43.66, -70.26)");
}
