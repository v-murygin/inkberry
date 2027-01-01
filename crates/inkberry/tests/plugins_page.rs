//! The pages of the plugins: the list, the page of any plugin, and adding one.

#[path = "common/site.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use inkberry::fetch::Site;
use inkberry::fetch::device::Stranger;
use inkberry::fetch::places::Found;
use inkberry::others::{Look, Newer, News};
use inkberry::plugins::Refused;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::Subject;
use inkberry::web::site::Saved;
use inkberry_core::app::{Feed, Page, Setup};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::data::Place;
use inkberry_core::image::Palette;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{
    Calendar, Fingerprint, Hours, Link, Role, Screen, Secret, Settings, Source, Weekday,
};
use jiff::Timestamp;
use jiff::civil::time;
use serde_json::json;

use common::{
    Call, RATES, RATES_PLACE, RATES_TEXTS, World, from_link, have, listed, plugin, setup,
};

const PAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/pages");
/// A plugin that nobody has written, with everything that a page can show.
const TIDES: &str = r#"
id = "tides"
api = 0
name = "t:name"
about = "t:about"
another = "t:another"
looks = ["board", "colour"]
update = "1h"
uses = ["weather"]
views = ["high", "low"]

[[settings]]
key = "style"
label = "t:label.style"
type = "choice"
options = ["wave", "clock"]
pictures = true
default = "wave"

[[settings]]
key = "harbour"
label = "t:label.harbour"
type = "text"
default = "Kiel"

[[settings]]
key = "unit"
label = "t:label.unit"
type = "choice"
options = ["metre", "foot"]
default = "metre"

[[settings]]
key = "tint"
type = "choice"
options = ["red", "blue"]
default = "red"
needs = "color"

[[settings]]
key = "night"
label = "t:label.night"
type = "bool"
default = true

[[settings]]
key = "moon"
type = "bool"
default = false

[[sources]]
name = "tides"
url = "https://tides.example/latest"
format = "json"
every = "6h"

[credit]
name = "Tide Office"
url = "https://tides.example/"
licence = "CC0"
licence_url = "https://licences.example/zero"

[[action]]
id = "more"
label = "t:name"
does = "next-page"
repeat = true

[[action]]
id = "switch"
label = "t:views"
does = "switch-view"
repeat = true
"#;
const TIDES_EN: &str = r#"{
    "name": "Tides", "about": "When the water comes.", "another": "Other tides",
    "label": { "style": "Drawn as", "harbour": "Harbour", "unit": "Unit", "night": "Also at night" },
    "style": { "wave": "A wave", "clock": "A clock" }, "unit": { "metre": "Metres", "foot": "Feet" },
    "views": { "high": "High", "low": "Low" }, "first": { "high": "High water" }
}"#;

fn hours(from: (i8, i8), to: (i8, i8), days: &[Weekday]) -> Option<Hours> {
    Some(Hours {
        days: days.to_vec(),
        from: time(from.0, from.1, 0, 0),
        to: time(to.0, to.1, 0, 0),
    })
}

fn hamburg() -> Found {
    Found {
        place: Place {
            name: "Hamburg, Germany".to_owned(),
            latitude: 53.55,
            longitude: 9.99,
            time_zone: "Europe/Berlin".to_owned(),
        },
        region: Some("DE".to_owned()),
        detail: "Germany".to_owned(),
    }
}

fn new_york() -> Place {
    Place {
        name: "New York, United States".to_owned(),
        latitude: 40.71,
        longitude: -74.01,
        time_zone: "America/New_York".to_owned(),
    }
}

/// Weather at its hours, and three cards that are always on.
fn sample(change: impl FnOnce(&mut Setup)) -> World {
    let mut setup = setup();
    let week = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
    ];
    setup.settings.screens[0].when = hours((6, 30), (9, 0), &week);
    change(&mut setup);
    World::new(setup)
}

/// Gives the board one plugin more, with the texts in `langs`.
fn install(world: &World, manifest: &str, langs: &[(&str, &str)]) {
    let mut state = world.state.lock().unwrap();
    let mut plugin = (*state.plugins["card"]).clone();
    plugin.manifest = Arc::new(Manifest::parse(manifest).unwrap());
    let texts = langs.iter();
    plugin.texts = texts
        .map(|(lang, json)| (lang.to_string(), json.to_string()))
        .collect();
    let id = plugin.manifest.id.clone();
    let manifest = plugin.manifest.clone();
    state.setup.plugins.insert(id.clone(), manifest);
    Arc::make_mut(&mut state.plugins).insert(id, Arc::new(plugin));
}

fn list(world: &World, screen: Screen) {
    set(world, |settings| settings.screens.push(screen));
}

fn tides() -> World {
    let world = sample(|_| {});
    install(&world, TIDES, &[("en", TIDES_EN)]);
    let screen = Screen {
        id: "tides".to_owned(),
        plugin: "tides".to_owned(),
        when: hours((12, 0), (14, 0), &[]),
        ..Screen::default()
    };
    set(&world, |settings| settings.screens.insert(0, screen));
    world
}

fn page(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    slashes(&answer.text())
}

/// The templates write every slash of a value as a code.
fn slashes(html: &str) -> String {
    html.replace("&#x2f;", "/")
}

fn plain(html: &str) -> String {
    let pairs = [
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#x2f;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let pairs = pairs.into_iter();
    pairs.fold(html.to_owned(), |text, (code, letter)| {
        text.replace(code, letter)
    })
}

/// The words of a page, without its tags.
fn words(html: &str) -> String {
    let html = html.split("<script type=").next().unwrap();
    let parts = html.split('<').map(|part| match part.split_once('>') {
        Some((_, words)) => words,
        None => "",
    });
    plain(&parts.collect::<Vec<_>>().join(""))
}

/// What stands between two pieces of a page.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let (_, rest) = html
        .split_once(from)
        .unwrap_or_else(|| panic!("no {from} in {html}"));
    rest.split_once(to)
        .unwrap_or_else(|| panic!("no {to} in {rest}"))
        .0
}

fn in_order(html: &str, parts: &[&str]) {
    let mut rest = html;
    for part in parts {
        let (_, after) = rest
            .split_once(part)
            .unwrap_or_else(|| panic!("{part} is missing or too early in {html}"));
        rest = after;
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    Some(plain(rest.split_once('"')?.0))
}

/// What a browser would send if one pressed the first button of this form.
fn sent(html: &str, form: &str) -> Vec<(String, String)> {
    let start = html.split_once(form).unwrap_or_else(|| panic!("no {form}"));
    let body = start.1.split("</form>").next().unwrap();
    let mut fields = Vec::new();
    let mut select = String::new();
    for tag in body.split('<').filter_map(|tag| tag.split('>').next()) {
        let name = attribute(tag, "name").unwrap_or_default();
        let value = attribute(tag, "value").unwrap_or_default();
        let is = |word: &str| tag.split(' ').any(|part| part == word);
        match tag.split(' ').next().unwrap() {
            "input" => {
                let is_box = tag.contains("\"radio\"") || tag.contains("\"checkbox\"");
                if !name.is_empty() && (!is_box || is("checked")) {
                    fields.push((name, value));
                }
            }
            "select" => select = name,
            "option" if is("selected") => fields.push((select.clone(), value)),
            _ => {}
        }
    }
    fields
}

const EDIT: &str = "id=\"edit\"";

fn encoded(fields: &[(String, String)]) -> String {
    let mut text = form_urlencoded::Serializer::new(String::new());
    text.extend_pairs(fields).finish()
}

fn with(fields: &[(String, String)], changes: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut fields = fields.to_vec();
    fields.retain(|(name, _)| changes.iter().all(|(change, _)| name != change));
    let changes = changes.iter();
    fields.extend(changes.map(|(name, value)| (name.to_string(), value.to_string())));
    fields
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> &'a str {
    let field = fields.iter().find(|(field, _)| field == name);
    &field.unwrap_or_else(|| panic!("no {name} in {fields:?}")).1
}

/// The settings that this form would make.
fn applied(world: &World, fields: &[(String, String)]) -> Settings {
    world.calls();
    let answer = world.post("/preview", &encoded(fields));
    assert_eq!(answer.status, StatusCode::OK, "{fields:?}");
    match world.calls().remove(0) {
        Call::Draw { settings, .. } => *settings.unwrap(),
        call => panic!("{call:?}"),
    }
}

fn settings(world: &World) -> Settings {
    world.state.lock().unwrap().setup.settings.clone()
}

fn set(world: &World, change: impl FnOnce(&mut Settings)) {
    change(&mut world.state.lock().unwrap().setup.settings);
}

fn pictures(html: &str) -> Vec<String> {
    let images = html.split("<img ").skip(1);
    images
        .map(|image| attribute(&format!(" {image}"), "src").unwrap())
        .collect()
}

/// A plugin that lacks the language of the site speaks its own, and the page says so.
#[test]
fn a_plugin_without_the_language_of_the_site() {
    let world = tides();
    set(&world, |settings| settings.lang = Some("ru".to_owned()));
    let its = page(&world, "/plugins/tides");
    in_order(
        &its,
        &[
            "<html lang=\"ru\">",
            "<legend lang=\"en\">Drawn as</legend>",
            "<span lang=\"en\">A wave</span></label>",
            "<span lang=\"en\">High water</span>",
            "Harbour",
            "lang=\"en\">Metres</option>",
        ],
    );

    let german = [(
        "de",
        r#"{ "name": "Gezeiten", "style": { "wave": "Welle" } }"#,
    )];
    install(&world, TIDES, &german);
    let its = page(&world, "/plugins/tides");
    assert!(its.contains("<span lang=\"de\">Welle</span>"), "{its}");

    // The program's own language needs no mark.
    set(&world, |settings| settings.lang = None);
    install(&world, TIDES, &[("en", TIDES_EN)]);
    let its = page(&world, "/plugins/tides");
    assert_eq!(its.matches(" lang=\"").count(), 1, "{its}");
}

#[test]
fn a_page_for_any_plugin() {
    let world = tides();
    for (address, is_new) in [("/plugins/tides", false), ("/plugins/add/tides", true)] {
        let page = page(&world, address);
        in_order(
            &page,
            &[
                "<legend>Drawn as</legend>",
                "A wave</span></label>",
                "A clock</span></label>",
                "<legend>How it looks</legend>",
                "Departure board</span></label>",
                "<legend>What to show first</legend>",
                "High water",
                "Low",
                "Button C on the frame switches between them.",
                "Harbour",
                "Unit",
                "Metres",
                "Feet",
                "tint",
                "Also at night",
                "moon",
                "<h2>Place</h2>",
                "The same as the whole panel: Berlin",
                "Another place",
                "<legend>When it shows</legend>",
                "Weather:",
                "Tide Office",
            ],
        );
        let (name, look) = (page.find("name=\"name\""), page.find("Drawn as"));
        assert_eq!(name < look, is_new, "the name comes first or last");
        assert_eq!(page.contains("Other tides"), is_new);
    }
    let own = page(&world, "/plugins/tides");
    assert!(own.contains("<h1>Tides</h1>"));
    assert!(own.contains("12:00–14:00, every day."));
    let new = page(&world, "/plugins/add/weather");
    assert!(new.contains("<h1>Add another: “Weather”</h1>"), "{new}");

    // A button with another use does not switch.
    set(&world, |settings| {
        settings.buttons.insert("C".to_owned(), Role::Refresh);
    });
    assert!(!page(&world, "/plugins/tides").contains("switches between them"));

    // Not one file knows a plugin.
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/src/web/pages/plugins.rs");
    let mut files = vec![Path::new(source).to_owned()];
    for file in [
        "plugins.html",
        "plugin.html",
        "added.html",
        "town.html",
        "css/plugin.css",
        "css/broken.css",
        "js/plugin.js",
    ] {
        files.push(Path::new(PAGES).join(file));
    }
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for id in ["weather", "today", "calendar", "tasks", "photos", "note"] {
            for quote in ['"', '\''] {
                let name = format!("{quote}{id}{quote}");
                assert!(!text.contains(&name), "{name} in {}", file.display());
            }
        }
    }
}

#[test]
fn what_a_manifest_leaves_out() {
    let world = sample(|_| {});
    let bare = "id = \"bare\"\napi = 0\nname = \"t:name\"\nupdate = \"1h\"\n";
    let setting = "\n[[settings]]\nkey = \"size\"\ntype = \"choice\"\noptions = [\"big\"]\ndefault = \"big\"\n";
    install(
        &world,
        &format!("{bare}{setting}"),
        &[("ru", r#"{ "name": "Пусто" }"#)],
    );
    let mut state = world.state.lock().unwrap();
    let its = Arc::make_mut(&mut state.plugins).get_mut("bare");
    Arc::make_mut(its.unwrap()).samples.clear();
    drop(state);
    let html = page(&world, "/plugins/add/bare");
    assert!(
        html.contains("<h1>Add “Пусто”</h1></header>"),
        "no sentence"
    );
    for part in [
        "How it looks",
        "What to show first",
        "class=\"looks",
        "<h2>Place</h2>",
        "class=\"small quiet credit\"",
        "name=\"name\"",
    ] {
        assert!(!html.contains(part), "{part}");
    }
    assert!(html.contains("<label for=\"settings.size\">size</label>"));
    assert!(html.contains(" selected>big</option>"));
    let shelf = page(&world, "/plugins");
    let card = shelf.split("<li>").find(|its| its.contains("Пусто"));
    let card = card.unwrap();
    assert!(card.contains("class=\"print bare\"") && !card.contains("<img"));

    // One look is no choice, and is not sent.
    install(
        &world,
        &format!("{bare}looks = [\"board\", \"glass\"]"),
        &[("en", r#"{ "name": "One" }"#)],
    );
    let html = page(&world, "/plugins/add/bare");
    assert!(!html.contains("How it looks"));
    assert!(!sent(&html, EDIT).iter().any(|(name, _)| name == "theme"));

    // A second one without a proposed name gets a number.
    let screen = Screen {
        id: "bare".to_owned(),
        plugin: "bare".to_owned(),
        ..Screen::default()
    };
    list(&world, screen);
    let html = page(&world, "/plugins/add/bare");
    assert_eq!(field(&sent(&html, EDIT), "name"), "One 2");

    let long = "w<b>".repeat(1250);
    for (about, is_there) in [(&*long, true), ("   ", false)] {
        let another = "Tide ".repeat(12);
        let texts = json!({ "name": long, "about": about, "another": another }).to_string();
        let manifest = format!("{bare}about = \"t:about\"\nanother = \"t:another\"");
        install(&world, &manifest, &[("en", &texts)]);
        let html = page(&world, "/plugins");
        assert!(!html.contains("w<b>"));
        assert!(html.len() < 40_000);
        let offers = html.split_once("You can add").unwrap().1;
        let card = offers
            .split("<li>")
            .find(|its| its.contains("w&lt;b&gt;"))
            .unwrap();
        assert_eq!(card.contains("</h3><p>w&lt;b&gt;"), is_there, "{card}");
        let fields = sent(&page(&world, "/plugins/add/bare"), EDIT);
        assert!(field(&fields, "name").chars().count() <= 40);
        let screens = applied(&world, &fields).screens;
        assert!(
            screens
                .last()
                .unwrap()
                .name
                .as_ref()
                .unwrap()
                .starts_with("Tide")
        );
    }
}

#[test]
fn the_catalogue_has_every_folder() {
    let world = tides();
    install(
        &world,
        &TIDES.replace("\"tides\"", "\"moon\""),
        &[("en", r#"{ "name": "Moon", "about": "How full it is." }"#)],
    );
    let refused = |id: &str, name: Option<&str>| Refused {
        id: id.to_owned(),
        cause: Cause::new(Kind::Refused, "in English"),
        name: name.map(str::to_owned),
        about: name.map(|_| "The euro today.".to_owned()),
        texts: Vec::new(),
    };
    world.state.lock().unwrap().refused = vec![refused("rates", Some("Rates")), refused("x", None)];
    world.state.lock().unwrap().problems = ["rates", "x"]
        .map(|id| Problem {
            topic: Topic::Plugin(id.to_owned()),
            cause: Cause::new(Kind::Refused, "in English"),
            since: None,
            kept: None,
        })
        .into();
    world.live.lock().unwrap().page = Some(Page::Screen("weather".to_owned()));
    let html = page(&world, "/plugins");
    let (own, offers) = html.split_once("You can add").unwrap();
    in_order(own, &["Tides", "Weather", "Card 3", "Card 4", "Card 5"]);
    in_order(
        own,
        &[
            "/tiles/weather",
            "On the panel now",
            "06:30–09:00, on weekdays",
        ],
    );
    assert_eq!(own.matches("On the panel now").count(), 1);
    assert!(own.contains("href=\"/plugins/two\""));

    // First what is not in the list, then what does not run, then what is there already.
    in_order(
        offers,
        &[
            ">Moon<",
            "How full it is.",
            ">Rates<",
            ">x<",
            ">Card<",
            ">Tides<",
            ">Weather<",
        ],
    );
    let of = |name: &str| {
        let mut cards = offers.split("<li>");
        cards
            .find(|its| its.contains(&format!("<h3>{name}</h3>")))
            .unwrap()
    };
    assert!(of("Moon").contains("href=\"/plugins/add/moon\" aria-label=\"Add: Moon\">Add<"));
    assert!(!of("Moon").contains("Already added"));
    assert!(of("Moon").contains("/samples/moon"));
    for (name, has) in [("Card", "Already added: 3<"), ("Weather", "Already added<")] {
        assert!(of(name).contains(has), "{}", of(name));
        assert!(of(name).contains(">Add another<"));
    }
    for name in ["Rates", "x"] {
        let card = of(name);
        assert!(card.contains("Does not run here") && card.contains("class=\"bang\""));
        assert!(
            card.contains("class=\"print bare\"") && !card.contains("href="),
            "{card}"
        );
    }
    assert!(of("Rates").contains("The euro today."));

    let world = sample(|setup| setup.settings.screens.clear());
    assert!(!page(&world, "/plugins").contains("Your plugins"));
}

#[test]
fn only_what_the_panel_can() {
    let world = tides();
    {
        let panel = &mut world.state.lock().unwrap().setup.panel;
        panel.palette = Palette::Mono;
        panel.buttons.clear();
    }
    // The one that is always on hides the others.
    set(&world, |settings| settings.screens[0].when = None);
    for address in [
        "/plugins",
        "/plugins/tides",
        "/plugins/two",
        "/plugins/two/added",
        "/plugins/add/tides",
        "/plugins/add/card",
        "/plugins/add/tides/place",
    ] {
        for lang in common::langs() {
            set(&world, |settings| settings.lang = Some(lang.to_owned()));
            let html = page(&world, address);
            assert!(!html.contains("settings.tint") && !html.contains("settings.color"));
            let words = words(&html).to_lowercase();
            for word in ["button", "press", "hold ", "кноп", "нажмите на рамке"] {
                assert!(
                    !words.contains(word),
                    "{word} in {address}, {lang}: {words}"
                );
            }
        }
    }
    assert!(page(&tides(), "/plugins/tides").contains("settings.tint"));
}

#[test]
fn a_form_shows_what_is_set() {
    let world = tides();
    for address in ["/plugins/weather", "/plugins/one", "/plugins/tides"] {
        let fields = sent(&page(&world, address), EDIT);
        let old = settings(&world);
        let mut new = applied(&world, &fields);
        // What was not chosen before is now said.
        for (new, old) in new.screens.iter_mut().zip(&old.screens) {
            (new.theme, new.view) = (old.theme.clone(), old.view.clone());
            if old.settings.is_empty() {
                new.settings.clear();
            }
        }
        assert_eq!(new, old, "{address}");
    }

    let values = json!({
        "style": "clock", "harbour": "Husum & <b>", "unit": "foot", "tint": "blue",
        "night": false, "moon": true,
    });
    let screen = Screen {
        id: "tides".to_owned(),
        plugin: "tides".to_owned(),
        name: Some("Water \"now\"".to_owned()),
        when: hours((22, 0), (6, 30), &[Weekday::Sat, Weekday::Sun]),
        theme: Some("colour".to_owned()),
        view: Some("low".to_owned()),
        place: Some(new_york()),
        imperial: Some(false),
        settings: values.as_object().unwrap().clone(),
        secrets: BTreeMap::new(),
        trusted: BTreeMap::new(),
        out: false,
        rests_on: None,
    };
    set(&world, |settings| settings.screens[0] = screen);
    let html = page(&world, "/plugins/tides");
    assert!(html.contains("<h1>Water &quot;now&quot;</h1>"));
    assert!(html.contains("from the chosen day until 06:30 on the next"));
    let fields = sent(&html, EDIT);
    assert_eq!(applied(&world, &fields), settings(&world));

    // Out of the schedule: its hours stay, and a missing one is not made up.
    set(&world, |settings| settings.screens[0].out = true);
    let html = page(&world, "/plugins/tides");
    assert!(html.contains("<p class=\"lead\">Not in the schedule.</p>"));
    let fields = sent(&html, EDIT);
    assert_eq!(field(&fields, "when"), "off");
    assert_eq!(field(&fields, "from"), "22:00");
    assert_eq!(applied(&world, &fields), settings(&world));

    // A refused form has what was typed, not what is saved.
    let typed = with(
        &fields,
        &[
            ("name", &"n".repeat(41)),
            ("when", "chosen"),
            ("from", "25"),
        ],
    );
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    let answer = world.post("/change", &encoded(&typed));
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let again = answer.text();
    assert!(again.contains(" data-open"));
    let fields = sent(&again, EDIT);
    assert_eq!(field(&fields, "from"), "25");
    assert_eq!(field(&fields, "name").len(), 41);
    assert!(again.contains("There is no such time."));
}

#[test]
fn a_date_has_a_field_of_its_own() {
    let world = sample(|_| {});
    let trip = "id = \"trip\"\napi = 0\nname = \"Trip\"\nupdate = \"1d\"\n\
        [[settings]]\nkey = \"day\"\ntype = \"date\"\ndefault = \"2027-06-19\"\n";
    install(&world, trip, &[]);
    let html = page(&world, "/plugins/add/trip");
    let input = "<input id=\"settings.day\" name=\"settings.day\" type=\"date\"";
    assert!(html.contains(input), "{html}");
    let fields = sent(&html, EDIT);
    assert_eq!(field(&fields, "settings.day"), "2027-06-19");
    for day in ["2027-07-01", ""] {
        world.calls();
        let form = with(&fields, &[("settings.day", day)]);
        world.post("/change", &encoded(&form));
        let Call::Change(edit) = world.calls().remove(0) else {
            panic!("nothing is saved")
        };
        let Change::Screen { settings, .. } = edit.change else {
            panic!("another change")
        };
        assert_eq!(settings["day"], day);
    }
}

#[test]
fn a_preview_changes_nothing() {
    let world = tides();
    for address in ["/plugins/tides", "/plugins/add/tides"] {
        let html = page(&world, address);
        assert!(html.contains("formaction=\"/preview\""), "{address}");
        let fields = with(
            &sent(&html, EDIT),
            &[("settings.harbour", "Husum"), ("theme", "colour")],
        );
        world.calls();
        world.post("/preview", &encoded(&fields));
        let [
            Call::Draw {
                settings: Some(new),
                of,
            },
        ] = &world.calls()[..]
        else {
            panic!("not one picture")
        };
        let Subject::Screen(id) = of else {
            panic!("a sample")
        };
        let screen = new.screens.iter().find(|screen| screen.id == *id).unwrap();
        assert_eq!(screen.settings["harbour"], "Husum");
        assert_eq!(screen.theme.as_deref(), Some("colour"));
        assert_eq!(settings(&world).screens.len(), 5);
    }
}

#[test]
fn looks_are_pictures() {
    let world = tides();
    let screen = |change: &dyn Fn(&mut Screen)| {
        set(&world, |settings| change(&mut settings.screens[0]));
        let html = page(&world, "/plugins/tides");
        let looks = between(&html, "<legend>How it looks</legend>", "</fieldset>").to_owned();
        let styles = between(&html, "<legend>Drawn as</legend>", "</fieldset>").to_owned();
        (html, looks, styles)
    };
    let drawn = |picture: &str| {
        world.calls();
        assert_eq!(world.get(picture).status, StatusCode::OK, "{picture}");
        match world.calls().remove(0) {
            Call::Draw {
                settings: Some(settings),
                ..
            } => settings.screens[0].clone(),
            call => panic!("{call:?}"),
        }
    };
    // None was ever chosen: the plugin has no calendar, so its first look counts.
    let (html, looks, _) = screen(&|its| {
        its.settings
            .insert("harbour".to_owned(), "Husum & Co".into());
        its.settings.insert("moon".to_owned(), true.into());
        its.place = Some(new_york());
        its.imperial = Some(true);
    });
    assert_eq!(pictures(&html)[0], "/tiles/tides");
    assert_eq!(field(&sent(&html, EDIT), "theme"), "board");
    assert!(html.contains("class=\"looks pair\""));
    let all: Vec<_> = pictures(&looks)
        .iter()
        .map(|picture| drawn(picture))
        .collect();
    let themes: Vec<_> = all
        .iter()
        .map(|its| its.theme.as_deref().unwrap())
        .collect();
    assert_eq!(themes, ["board", "colour"]);
    for its in &all {
        assert_eq!(its.settings["harbour"], "Husum & Co");
        assert_eq!(its.settings["moon"], true);
        assert_eq!(its.settings["night"], true);
        assert_eq!(its.place, Some(new_york()));
        assert_eq!(its.imperial, Some(true));
    }
    // The options of a choice are drawn in the look that is chosen.
    let (html, _, styles) = screen(&|its| its.theme = Some("colour".to_owned()));
    assert_eq!(field(&sent(&html, EDIT), "theme"), "colour");
    let all: Vec<_> = pictures(&styles)
        .iter()
        .map(|picture| drawn(picture))
        .collect();
    let styles: Vec<_> = all
        .iter()
        .map(|its| its.settings["style"].clone())
        .collect();
    assert_eq!(styles, ["wave", "clock"]);
    assert!(all.iter().all(|its| its.theme.as_deref() == Some("colour")));

    for (plugin, look) in [("card", "calendar"), ("tides", "board")] {
        let html = page(&world, &format!("/plugins/add/{plugin}"));
        assert_eq!(field(&sent(&html, EDIT), "theme"), look);
        assert!(pictures(&html)[0].starts_with("/preview?change=screen&plugin="));
    }

    // Without a place the loop takes a sample, in every look.
    let world = sample(|setup| setup.settings.place = None);
    for address in ["/plugins/add/weather", "/plugins/weather"] {
        let html = page(&world, address);
        let all = pictures(&html);
        assert!(all.len() >= 4, "{all:?}");
        assert!(
            all.iter().all(|src| src.starts_with("/preview?")),
            "{all:?}"
        );
        assert!(!html.contains("class=\"print bare\""), "{address}");
        let looks = pictures(between(
            &html,
            "<legend>How it looks</legend>",
            "</fieldset>",
        ));
        for (picture, theme) in looks.iter().zip(["calendar", "colour", "board"]) {
            let (of, its) = drawn_of(&world, picture);
            assert!(matches!(of, Subject::Screen(_)), "{of:?}");
            assert_eq!(its.theme.as_deref(), Some(theme));
        }
        assert!(!html.contains("Show it for 10 minutes"));
    }
    let html = page(&world, "/plugins/weather");
    let sentence =
        "The panel has no place yet, so the plugin does not appear. The picture is a sample.";
    assert!(html.contains(sentence));
    // With one that was chosen here it is the plugin's own again.
    set(&world, |settings| {
        settings.screens[0].place = Some(new_york())
    });
    let html = page(&world, "/plugins/weather");
    assert_eq!(pictures(&html)[0], "/tiles/weather");
    assert!(!html.contains(sentence));

    // Without samples there are only names.
    let mut state = world.state.lock().unwrap();
    state.setup.settings.screens[0].place = None;
    let weather = Arc::make_mut(&mut state.plugins).get_mut("weather");
    Arc::make_mut(weather.unwrap()).samples.clear();
    drop(state);
    let html = page(&world, "/plugins/weather");
    assert!(pictures(&html).is_empty());
    assert!(!html.contains("is a sample"));
}

/// What the loop is asked to draw for a picture of a page.
fn drawn_of(world: &World, picture: &str) -> (Subject, Screen) {
    world.calls();
    assert_eq!(world.get(picture).status, StatusCode::OK, "{picture}");
    match world.calls().remove(0) {
        Call::Draw {
            settings: Some(settings),
            of,
        } => {
            let (Subject::Screen(id) | Subject::Look(id)) = &of else {
                panic!("{of:?}")
            };
            let its = settings.screens.iter().find(|its| its.id == *id);
            let its = its.unwrap().clone();
            (of, its)
        }
        call => panic!("{call:?}"),
    }
}

#[test]
fn a_plugin_waits_for_a_calendar() {
    let world = sample(|_| {});
    let manifest = "id = \"calendar\"\napi = 0\nname = \"Calendar\"\nupdate = \"1h\"\n";
    let show = "[[settings]]\nkey = \"show\"\ntype = \"choice\"\npictures = true\n\
        options = [\"list\", \"month\"]\ndefault = \"list\"\n";
    install(
        &world,
        &format!("{manifest}uses = [\"calendars\"]\n{show}"),
        &[],
    );
    let events = Screen {
        id: "calendar".to_owned(),
        plugin: "calendar".to_owned(),
        ..Screen::default()
    };
    list(&world, events);
    let sentence =
        "No calendar is connected, so the plugin does not appear. The picture is a sample.";
    let tile = "/tiles/calendar".to_owned();

    let html = page(&world, "/plugins/calendar");
    let all = pictures(&html);
    assert!(all.len() >= 3, "the big one and both choices: {all:?}");
    assert!(
        all.iter().all(|src| src.starts_with("/preview?")),
        "{all:?}"
    );
    assert!(
        all.iter().any(|src| src.contains("settings.show=month")),
        "{all:?}"
    );
    assert!(!html.contains("class=\"print bare\""));
    assert!(html.contains(sentence));
    // The page after it was added has it too, and says so.
    let html = page(&world, "/plugins/calendar/added");
    assert!(pictures(&html)[0].starts_with("/preview?"));
    assert!(html.contains(sentence) && !html.contains("Show it for 10 minutes"));
    assert!(!html.contains("Show it for 10 minutes"));
    let html = page(&world, "/plugins");
    assert!(!pictures(&html).contains(&tile));
    assert!(!html.contains("<b aria-hidden=\"true\">Calendar</b>"));
    let its = between(&html, "href=\"/plugins/calendar\"", "</li>");
    assert!(pictures(its)[0].starts_with("/preview?"), "{its}");
    assert!(its.contains("No calendar connected. The picture is a sample."));

    set(&world, |settings| {
        settings.calendars = vec![Calendar {
            name: "Family".to_owned(),
            source: Source::Link(Link::new("https://example.com/a.ics").unwrap()),
        }];
    });
    let html = page(&world, "/plugins/calendar");
    assert_eq!(pictures(&html)[0], tile);
    assert!(!html.contains(sentence));
    assert!(html.contains("Show it for 10 minutes"));
    assert!(pictures(&page(&world, "/plugins")).contains(&tile));

    // One that has never opened leaves nothing to draw, but old events are enough.
    let problem = Problem {
        topic: Topic::Calendar("Family".to_owned()),
        cause: Cause::new(Kind::Gone, "404"),
        since: None,
        kept: None,
    };
    world.state.lock().unwrap().problems.push(problem);
    for (address, prints) in [("/plugins", 1), ("/plugins/calendar", 1)] {
        let html = page(&world, address);
        assert!(!pictures(&html).contains(&tile), "{address}");
        let bare = "<b aria-hidden=\"true\">Calendar</b>";
        assert_eq!(html.matches(bare).count(), prints, "{address}");
        assert!(html.contains("class=\"bang\""), "{address}");
    }
    // The choices still have the pictures of the sample.
    let html = page(&world, "/plugins/calendar");
    let choices = pictures(between(&html, "<legend>", "</fieldset>"));
    let month = choices
        .iter()
        .find(|src| src.contains("settings.show=month"));
    let (of, its) = drawn_of(&world, month.expect("a picture"));
    assert_eq!(of, Subject::Look("calendar".to_owned()));
    assert_eq!(its.settings["show"], "month");
    world.calls();
    let blank = world.get("/tiles/calendar");
    assert_eq!(blank.header(CONTENT_TYPE), "image/png");
    assert!(world.calls().is_empty(), "the loop is not asked");
    let problems = page(&world, "/settings/problems");
    assert!(problems.contains("Until it opens, its events are missing on the panel."));

    let opened = [("Family".to_owned(), Timestamp::UNIX_EPOCH)];
    world.state.lock().unwrap().opened = opened.into();
    assert!(pictures(&page(&world, "/plugins")).contains(&tile));
    let problems = page(&world, "/settings/problems");
    assert!(problems.contains("The panel keeps the events that it loaded last."));
}

#[test]
fn a_plugin_can_be_added_and_removed() {
    let world = tides();
    let change = |form: &str, saved: &str| {
        *world.saved.lock().unwrap() = Ok(Saved {
            screen: Some(saved.to_owned()),
            draws: Some(false),
        });
        world.calls();
        let answer = world.post("/change", form);
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        match world.calls().remove(0) {
            Call::Change(edit) => (edit.change, answer.header(LOCATION).to_owned()),
            call => panic!("{call:?}"),
        }
    };
    let html = page(&world, "/plugins/add/tides");
    assert!(html.contains("<a class=\"do\" href=\"/plugins\">Cancel</a>"));
    let (added, next) = change(&encoded(&sent(&html, EDIT)), "tides");
    let Change::Screen {
        id: None,
        plugin,
        name,
        when: Some(None),
        out: Some(false),
        ..
    } = added
    else {
        panic!("{added:?}")
    };
    assert_eq!((&*plugin, name.as_deref()), ("tides", Some("Other tides")));
    assert_eq!(next, "/plugins/tides/added?saved=still");
    let html = page(&world, &next);
    assert!(html.contains("<h1>Added: “Tides”</h1>"));
    assert!(html.contains("12:00–14:00, every day."));
    assert!(html.contains("Show it for 10 minutes"));
    assert!(html.contains("name=\"show\" value=\"tides\""));

    let ask = |id: &str| {
        let html = page(&world, &format!("/plugins/{id}"));
        assert!(html.contains("popovertarget=\"ask\""));
        let (_, question) = html.split_once("id=\"ask\"").unwrap();
        question.to_owned()
    };
    let question = ask("weather");
    in_order(
        &question,
        &[
            "Delete “Weather”?",
            "Its look, settings and hours are deleted. The place of the panel stays.",
            "06:30–09:00, on weekdays: “Card 3” takes its place.",
        ],
    );
    let form = encoded(&sent(&question, "action=\"/change\""));
    let (removed, next) = change(&form, "weather");
    assert_eq!(
        removed,
        Change::Remove {
            id: "weather".to_owned()
        }
    );
    assert_eq!(next, "/plugins?deleted&saved=still");
    let html = page(&world, &next);
    assert!(html.contains("The plugin is deleted. You can add it again."));
    let html = page(&world, "/plugins?saved=still"); // after another language
    assert!(!html.contains("The plugin is deleted"));
    assert!(!html.contains("Saved."));

    assert!(ask("one").contains("The rest of the time: “Card 4” takes its place."));
    assert!(!ask("two").contains("takes its place"), "it never comes");
    set(&world, |settings| {
        settings
            .screens
            .retain(|its| ["weather", "one"].contains(&&*its.id));
        for button in ["B", "D"] {
            let role = Role::Screen("one".to_owned());
            settings.buttons.insert(button.to_owned(), role);
        }
    });
    let question = ask("one");
    assert!(question.contains("The rest of the time: the last picture stays."));
    in_order(
        &question,
        &[
            "Button B on the frame opens “Card”.",
            "After that it does what it usually does.",
            "Button D on the frame opens “Card”.",
            "After that it does nothing until you <a href=\"/settings/buttons\">choose something else for it</a>.",
        ],
    );
    set(&world, |settings| settings.change_every_minutes = 30);
    assert!(ask("one").contains("The others keep taking turns."));

    // Someone else was faster.
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    set(&world, |settings| {
        settings.screens.retain(|its| its.id != "weather")
    });
    let answer = world.post("/change", &form);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert!(
        answer
            .text()
            .contains("Someone else has deleted this plugin")
    );
    // Someone else has set it up meanwhile: what is confirmed again is still the removal.
    let answer = slashes(&world.post("/change", "change=remove&id=one&seen=1").text());
    assert_eq!(field(&sent(&answer, EDIT), "change"), "remove");

    for (lang, minutes, words) in [
        ("en", 0, "Show it until you choose another<"),
        ("en", 1, "Show it for 1 minute<"),
        ("en", 120, "Show it for 2 hours<"),
        ("ru", 1, "Показать на 1 минуту<"),
        ("ru", 3, "Показать на 3 минуты<"),
        ("ru", 60, "Показать на 1 час<"),
    ] {
        set(&world, |settings| {
            settings.by_hand_minutes = minutes;
            settings.lang = Some(lang.to_owned());
        });
        assert!(page(&world, "/plugins/one").contains(words), "{words}");
    }
}

/// A plugin whose script needs a town.
const AIR: &str = r#"
id = "air"
api = 1
name = "Air"
update = "1h"
sites = ["air.example"]

[[settings]]
key = "town"
label = "Town"
type = "text"
default = ""
prefill = "place"

[[sources]]
name = "quality"
load = "load.js"
every = "1h"
"#;

#[test]
fn the_town_of_the_panel_is_filled_in_and_can_be_changed() {
    let world = sample(|setup| {
        setup.settings.place = Some(Place {
            name: "Portland".to_owned(),
            latitude: 45.52345,
            longitude: -122.67621,
            time_zone: "America/Los_Angeles".to_owned(),
        });
        setup.settings.region = Some("US".to_owned());
    });
    install(&world, AIR, &[]);
    let html = page(&world, "/plugins/add/air");
    let form = sent(&html, EDIT);
    let town = "Portland, US (45.52, -122.68)";
    assert_eq!(field(&form, "settings.town"), town);
    let note = "The town of your panel.";
    assert!(html.contains(note), "{html}");
    let of = |form: &[(String, String)]| {
        let settings = applied(&world, form);
        settings.screens.last().unwrap().settings["town"].clone()
    };
    assert_eq!(of(&form), town);
    assert_eq!(of(&with(&form, &[("settings.town", "Oslo")])), "Oslo");

    // One that is there keeps what it has, also nothing.
    let screen = Screen {
        id: "air".to_owned(),
        plugin: "air".to_owned(),
        ..Screen::default()
    };
    list(&world, screen);
    let html = page(&world, "/plugins/air");
    assert_eq!(field(&sent(&html, EDIT), "settings.town"), "");
    let missing = "Not filled in, or not in the right way: “Town”.";
    assert!(html.contains(missing) && !html.contains(note), "{html}");
}

#[test]
fn without_a_place_no_town_is_filled_in() {
    let world = sample(|setup| setup.settings.place = None);
    install(&world, AIR, &[]);
    let html = page(&world, "/plugins/add/air");
    assert_eq!(field(&sent(&html, EDIT), "settings.town"), "");
    assert!(!html.contains("The town of your panel."), "{html}");
}

/// A plugin for two makers, of which one wants a key and the other an address.
const SOLAR: &str = r#"
id = "solar"
api = 1
name = "Solar"
update = "1h"
sites = ["solar.example"]

[[settings]]
key = "maker"
type = "choice"
options = ["near", "far"]
default = "near"

[[settings]]
key = "address"
label = "Address"
type = "address"
needs = { maker = ["near"] }

[[settings]]
key = "key"
label = "Key"
type = "secret"
needs = { maker = ["far"] }

[[settings]]
key = "night"
type = "bool"
default = false
needs = { maker = ["far"] }

[[sources]]
name = "solar"
load = "load.js"
every = "1h"
"#;

#[test]
fn only_what_applies_is_missing() {
    let world = sample(|_| {});
    install(&world, SOLAR, &[]);
    let screen = Screen {
        id: "solar".to_owned(),
        plugin: "solar".to_owned(),
        ..Screen::default()
    };
    list(&world, screen);
    let choose = |maker: &str| {
        set(&world, |settings| {
            let screen = settings.screens.last_mut().unwrap();
            let maker = ("maker".to_owned(), json!(maker));
            screen.settings = [maker].into_iter().collect();
        });
        page(&world, "/plugins/solar")
    };
    let missing = |name: &str| format!("Not filled in, or not in the right way: “{name}”.");
    for (maker, misses, other) in [("near", "Address", "Key"), ("far", "Key", "Address")] {
        let html = choose(maker);
        assert!(html.contains(&missing(misses)), "{html}");
        assert!(!html.contains(&missing(other)), "{html}");
        // The form has all of them, and says to the script when each of them counts.
        let needs = |value: &str| {
            let needs = format!("data-needs=\"settings.maker\" data-values=\"{value}\"");
            html.matches(&needs).count()
        };
        assert_eq!((needs("near"), needs("far")), (1, 2));
        assert!(html.contains("needs.js"));
    }
    // What is hidden stays.
    set(&world, |settings| {
        let secrets = &mut settings.screens.last_mut().unwrap().secrets;
        secrets.insert("key".to_owned(), Secret::new("k3y").unwrap());
    });
    let form = sent(&choose("far"), EDIT);
    let form = with(&form, &[("settings.maker", "near")]);
    let settings = applied(&world, &form);
    let screen = settings.screens.last().unwrap();
    assert_eq!(screen.settings["maker"], "near");
    assert!(screen.secrets.contains_key("key"));
}

#[test]
fn a_key_comes_with_help() {
    let world = sample(|_| {});
    let help = r#"type = "secret"
help = { cost = "Free <b>", link = "https://far.example/keys", steps = ["Sign in", "Copy it"] }"#;
    install(&world, &SOLAR.replace("type = \"secret\"", help), &[]);
    let html = page(&world, "/plugins/add/solar");
    let button = "href=\"https://far.example/keys\" target=\"_blank\" \
                  rel=\"noopener noreferrer\">Open far.example</a>";
    in_order(
        &html,
        &[
            "Free &lt;b&gt;",
            button,
            "Show the steps",
            "Sign in",
            "Copy it",
        ],
    );
    let screen = Screen {
        id: "solar".to_owned(),
        plugin: "solar".to_owned(),
        settings: [("maker".to_owned(), json!("far"))].into_iter().collect(),
        secrets: [("key".to_owned(), Secret::new("k3y").unwrap())].into(),
        ..Screen::default()
    };
    list(&world, screen);
    // Whoever has a key finds all of it folded.
    let html = page(&world, "/plugins/solar");
    in_order(
        &html,
        &["<summary>Where to get it", "Free &lt;b&gt;", button],
    );
}

#[test]
fn a_second_one_is_its_own() {
    let world = sample(|_| {});
    let html = page(&world, "/plugins/add/weather");
    let fields = sent(&html, EDIT);
    assert_eq!(field(&fields, "name"), "Weather 2");
    // Otherwise the first one would have a number in the picture: a button can name it.
    assert!(pictures(&html)[0].contains("name=Weather+2"));
    in_order(
        &html,
        &[
            "So that you can tell it from the first one.",
            "How it looks",
        ],
    );
    assert_eq!(html.matches("name=\"name\"").count(), 1);
    let new = applied(&world, &with(&fields, &[("theme", "board")]));
    let old = settings(&world);
    assert_eq!(new.screens[..4], old.screens[..]);
    assert_eq!(new.screens[4].name.as_deref(), Some("Weather 2"));

    let fields = sent(&page(&world, "/plugins/add/card"), EDIT);
    assert_eq!(field(&fields, "name"), "Another card");
    let changes = [
        ("theme", "board"),
        ("settings.text", "New"),
        ("when", "chosen"),
        ("name", ""),
    ];
    let new = applied(&world, &with(&fields, &changes));
    let mut others = new.screens.clone();
    let place = others
        .iter()
        .position(|screen| screen.id == "card")
        .unwrap();
    let card = others.remove(place);
    assert_eq!(others, old.screens);
    assert_eq!(
        (card.name.as_ref(), &card.settings["text"]),
        (None, &json!("New"))
    );
    world.state.lock().unwrap().setup.settings = new;
    let html = page(&world, "/plugins/card");
    assert!(html.contains("placeholder=\"Card 2\""), "{html}");
    // The proposed name is taken: the next one has a number.
    set(&world, |settings| {
        settings.screens[1].name = Some("Another card".to_owned())
    });
    let fields = sent(&page(&world, "/plugins/add/card"), EDIT);
    assert_eq!(field(&fields, "name"), "Another card 2");
}

#[test]
fn a_place_of_ones_own() {
    let world = sample(|_| {});
    *world.places.lock().unwrap() = Ok(vec![hamburg()]);
    for (address, name) in [
        ("/plugins/weather", "Wind"),
        ("/plugins/add/weather", "Wind"),
    ] {
        let html = page(&world, address);
        assert!(html.contains(&format!("formaction=\"{address}/place\"")));
        let typed = with(
            &sent(&html, EDIT),
            &[
                ("name", name),
                ("when", "chosen"),
                ("from", "7.15"),
                ("theme", "board"),
            ],
        );
        // Nothing of it is saved on the way.
        let search = format!("{address}/place");
        let html = slashes(&world.post(&search, &encoded(&typed)).text());
        assert!(html.contains("<h1>Find a place</h1>"));
        assert!(html.contains("Only for the plugin “Weather”. The whole panel stays with Berlin."));
        assert_eq!(sent(&html, "id=\"back\""), typed, "the way back");
        let mut form = sent(&html, "id=\"find\"");
        form.retain(|(name, _)| name != "q");
        assert_eq!(form, typed);
        form.push(("q".to_owned(), "Hamburg".to_owned()));
        let html = slashes(&world.post(&search, &encoded(&form)).text());
        let found = between(&html, "id=\"found\"", "</form>");
        assert!(
            found.contains("action=\"") && plain(found).contains(&format!("action=\"{address}\""))
        );
        let mut taken = sent(&html, "id=\"found\"");
        let town = attribute(between(found, "<button", ">"), "value").unwrap();
        taken.push(("town".to_owned(), town));

        let html = slashes(&world.post(address, &encoded(&taken)).text());
        in_order(
            &html,
            &[
                "The same as the whole panel: Berlin",
                "Hamburg, Germany",
                "Another place",
            ],
        );
        assert!(html.contains(" data-open"));
        assert!(
            !html.contains("The times in its picture"),
            "the same time zone"
        );
        let fields = sent(&html, EDIT);
        for (name, value) in [
            ("place", "own"),
            ("name", name),
            ("from", "7.15"),
            ("theme", "board"),
        ] {
            assert_eq!(field(&fields, name), value);
        }
        let new = applied(&world, &fields);
        let its = new
            .screens
            .iter()
            .find(|its| its.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(its.place, Some(hamburg().place));
        let html = slashes(&world.post(&search, &encoded(&fields)).text());
        assert_eq!(sent(&html, "id=\"back\""), fields);
        let back = applied(&world, &with(&fields, &[("place", "panel")]));
        assert!(back.screens.iter().all(|its| its.place.is_none()));
        assert!(world.calls().is_empty());
    }

    // The proposed name follows the place.
    let fields = sent(&page(&world, "/plugins/add/weather"), EDIT);
    let html = slashes(
        &world
            .post("/plugins/add/weather/place", &encoded(&fields))
            .text(),
    );
    assert_eq!(sent(&html, "id=\"back\""), fields);
    let form = with(&sent(&html, "id=\"find\""), &[("q", "Hamburg")]);
    let html = slashes(
        &world
            .post("/plugins/add/weather/place", &encoded(&form))
            .text(),
    );
    let town = attribute(
        between(between(&html, "id=\"found\"", "</form>"), "<button", ">"),
        "value",
    );
    let taken = with(&sent(&html, "id=\"found\""), &[("town", &town.unwrap())]);
    let html = slashes(&world.post("/plugins/add/weather", &encoded(&taken)).text());
    assert_eq!(field(&sent(&html, EDIT), "name"), "Weather, Hamburg");

    for (found, sentence) in [
        (Ok(Vec::new()), "No place called “Hamburg”"),
        (Err("no internet".to_owned()), "The search does not answer"),
    ] {
        *world.places.lock().unwrap() = found;
        let html = slashes(
            &world
                .post("/plugins/add/weather/place", &encoded(&form))
                .text(),
        );
        assert!(html.contains(sentence));
        assert!(html.contains("form=\"back\""), "the way back");
        assert_eq!(sent(&html, "id=\"back\""), fields);
    }

    // Other times.
    set(&world, |settings| {
        settings.screens[0].place = Some(new_york())
    });
    let html = page(&world, "/plugins/weather");
    assert!(html.contains("The times in its picture are those of New York, United States."));
    let calendars = TIDES.replace("[\"weather\"]", "[\"weather\", \"calendars\"]");
    install(&world, &calendars, &[("en", TIDES_EN)]);
    let screen = Screen {
        id: "tides".to_owned(),
        plugin: "tides".to_owned(),
        place: Some(new_york()),
        ..Screen::default()
    };
    list(&world, screen);
    let html = page(&world, "/plugins/tides");
    assert!(html.contains("New York") && !html.contains("The times in its picture"));

    // One that uses no place.
    assert!(!page(&world, "/plugins/one").contains("id=\"place\""));
    let html = page(&world, "/plugins/one/place");
    assert!(html.contains("<h1>Card 2</h1>") && !html.contains("id=\"find\""));
    for address in [
        "/plugins/gone/place",
        "/plugins/add/gone/place",
        "/plugins/add/gone",
        "/plugins/gone/added",
    ] {
        assert_eq!(world.get(address).status, StatusCode::NOT_FOUND);
    }
}

#[test]
fn units_of_ones_own() {
    let world = tides();
    for (home, words) in [(false, "°C and km/h"), (true, "°F and mph")] {
        set(&world, |settings| settings.imperial = home);
        // A plugin of any author has them if it shows the weather.
        for address in ["/plugins/weather", "/plugins/tides", "/plugins/add/tides"] {
            let html = page(&world, address);
            let set = between(
                &html,
                "<legend>Temperature and wind</legend>",
                "</fieldset>",
            );
            in_order(
                set,
                &[
                    &format!("The same as the whole panel: {words}"),
                    "°C and km/h",
                    "°F and mph",
                ],
            );
            let fields = sent(&html, EDIT);
            assert_eq!(field(&fields, "units"), "home", "{address}");
            for (chosen, own) in [
                ("home", None),
                ("metric", Some(false)),
                ("imperial", Some(true)),
            ] {
                let new = applied(&world, &with(&fields, &[("units", chosen)]));
                let plugin = field(&fields, "plugin");
                let mut screens = new.screens.iter().rev();
                let screen = screens.find(|its| its.plugin == plugin).unwrap();
                assert_eq!(screen.imperial, own, "{address}: {chosen}");
                assert_eq!(new.imperial, home);
            }
            let wrong = with(&fields, &[("units", "kelvin")]);
            let answer = world.post("/preview", &encoded(&wrong));
            assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        }
        assert!(!page(&world, "/plugins/one").contains("name=\"units\""));
    }

    // Somebody else has changed them meanwhile: both versions name them.
    let fields = sent(&page(&world, "/plugins/tides"), EDIT);
    set(&world, |settings| settings.screens[0].imperial = Some(true));
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    let answer = world.post("/change", &encoded(&with(&fields, &[("units", "metric")])));
    let html = words(&answer.text());
    in_order(&html, &["Units", "°F and mph", "Units", "°C and km/h"]);
}

#[test]
fn a_row_says_why_a_plugin_never_comes() {
    let world = sample(|_| {});
    let taken = "Not in the schedule for now: “Card 2” takes up all the free time.";
    let html = page(&world, "/plugins/two");
    assert!(html.contains("Not in the schedule. <a href=\"#when\">Why</a>"));
    assert!(html.contains(taken));
    assert!(html.contains("<a href=\"/schedule?id=two#w-two\">show it instead of “Card 2”</a>"));
    assert!(html.contains("Button A and the phone open it at any time."));
    // One that is not added yet has no row there, and its page would lose what was chosen.
    let html = page(&world, "/plugins/add/card");
    assert!(html.contains("hours of its own, or show it instead of “Card 2”. "));
    for address in [
        "/plugins/two/added",
        "/plugins/add/card",
        "/plugins/weather",
    ] {
        assert_eq!(
            page(&world, address).matches(taken).count(),
            1 - usize::from(address == "/plugins/weather"),
            "{address}"
        );
    }
    assert!(!page(&world, "/plugins/one").contains("for now"));
    assert!(!page(&world, "/plugins/one/added").contains("for now"));
    set(&world, |settings| settings.change_every_minutes = 30);
    for address in ["/plugins/two", "/plugins/two/added", "/plugins/add/card"] {
        assert!(!page(&world, address).contains("for now"), "{address}");
    }
    assert!(page(&world, "/plugins/two").contains("Takes turns with the others."));
    set(&world, |settings| settings.screens[2].out = true);
    for address in ["/plugins/two", "/plugins/two/added"] {
        let html = page(&world, address);
        assert!(
            html.contains("<p class=\"lead\">Not in the schedule.</p>"),
            "{html}"
        );
    }
}

#[test]
fn a_refused_folder() {
    let world = tides();
    let refuse = |kind| {
        let mut state = world.state.lock().unwrap();
        let cause = Cause::new(kind, "/x/tides2/plugin.toml, line 3: <b>unknown</b>");
        state.refused = vec![Refused {
            id: "tides2".to_owned(),
            cause: cause.clone(),
            name: Some("Better tides".to_owned()),
            about: None,
            texts: Vec::new(),
        }];
        state.problems = vec![Problem {
            topic: Topic::Plugin("tides2".to_owned()),
            cause,
            since: None,
            kept: None,
        }];
    };
    refuse(Kind::Refused);
    let html = page(&world, "/plugins");
    in_order(
        &html,
        &[
            "“Better tides”: an error in the plugin",
            "There is a mistake in its folder.",
            "tides2: plugin.toml, line 3: &lt;b&gt;unknown&lt;",
            "action=\"/plugins/again\"",
            "Check again",
        ],
    );
    let answer = world.post("/plugins/again", "do=again");
    assert_eq!(answer.header(LOCATION), "/plugins?again");
    let html = page(&world, "/plugins?again");
    assert!(html.contains("Checked. The mistake is still there: “Better tides”."));

    refuse(Kind::NeedsScripts);
    let html = page(&world, "/plugins?again");
    assert!(html.contains("“Better tides”: does not run here"));
    assert!(html.contains("too old for this plugin"));
    assert!(!html.contains("action=\"/plugins/again\"") && !html.contains("unknown"));
    assert!(html.contains("Checked. There is no mistake in any plugin."));

    let mut state = world.state.lock().unwrap();
    (state.refused, state.problems) = (Vec::new(), Vec::new());
    drop(state);
    install(
        &world,
        &TIDES.replace("\"tides\"\napi", "\"tides2\"\napi"),
        &[("en", TIDES_EN)],
    );
    let html = page(&world, "/plugins?again");
    assert!(html.contains("Checked. There is no mistake in any plugin."));
    assert!(html.contains("href=\"/plugins/add/tides2\""));

    // One of the list whose folder is gone can still be deleted.
    world.state.lock().unwrap().setup.plugins.remove("tides");
    Arc::make_mut(&mut world.state.lock().unwrap().plugins).remove("tides");
    assert!(page(&world, "/plugins").contains("href=\"/plugins/tides\""));
    let html = page(&world, "/plugins/tides");
    assert!(html.contains("Does not run here") && !html.contains(EDIT));
    assert_eq!(
        field(
            &sent(
                html.split_once("id=\"ask\"").unwrap().1,
                "action=\"/change\""
            ),
            "change"
        ),
        "remove"
    );
}

#[test]
fn credits_stand_at_the_foot() {
    let world = tides();
    let open_meteo = "Weather: <a href=\"https:&#x2f;&#x2f;open-meteo.com&#x2f;\" rel=\"noopener noreferrer\">Open-Meteo.com</a>, <a href=\"https:&#x2f;&#x2f;creativecommons.org&#x2f;licenses&#x2f;by&#x2f;4.0&#x2f;\" rel=\"noopener noreferrer\">CC BY 4.0</a>";
    let with_air = open_meteo.replace("Open-Meteo.com<", "Open-Meteo.com, CAMS ENSEMBLE<");
    let office = "Data: <a href=\"https:&#x2f;&#x2f;tides.example&#x2f;\" rel=\"noopener noreferrer\">Tide Office</a>, <a href=\"https:&#x2f;&#x2f;licences.example&#x2f;zero\" rel=\"noopener noreferrer\">CC0</a>";
    for (id, credits) in [
        ("weather", vec![with_air.as_str()]),
        ("tides", vec![open_meteo, office]),
        ("card", vec![]),
    ] {
        let own = if id == "card" { "one" } else { id };
        for address in [format!("/plugins/{own}"), format!("/plugins/add/{id}")] {
            let html = page(&world, &address);
            assert_eq!(
                html.matches("quiet credit\"").count(),
                credits.len(),
                "{address}"
            );
            let html = plain(&html);
            for credit in &credits {
                assert!(html.contains(&plain(credit)), "{credit} in {html}");
            }
        }
    }
    let bad = TIDES.replace(
        "https://tides.example/\"\nlicence",
        "javascript:alert(1)\"\nlicence",
    );
    assert_ne!(bad, TIDES);
    assert!(Manifest::parse(&bad).is_err());
}

#[test]
fn every_page_leads_back() {
    let world = tides();
    for (address, back) in [
        ("/plugins", None),
        ("/plugins/tides", Some("/plugins")),
        ("/plugins/add/tides", Some("/plugins")),
        ("/plugins/tides/place", Some("/plugins/tides")),
        ("/plugins/add/tides/place", Some("/plugins/add/tides")),
        ("/plugins/tides/added", Some("/plugins")),
    ] {
        for lang in common::langs() {
            set(&world, |settings| settings.lang = Some(lang.to_owned()));
            let html = page(&world, address);
            assert!(plain(&html).contains("href=\"/plugins\" aria-current=\"page\""));
            let main = html.split_once("<main>").unwrap().1;
            if let Some(back) = back {
                let main = plain(main);
                let ways = [format!("href=\"{back}\""), format!("action=\"{back}\"")];
                assert!(ways.iter().any(|way| main.contains(way)), "{address}");
            }
        }
    }
}

fn news(world: &World, change: impl FnOnce(&mut News)) {
    let mut state = world.state.lock().unwrap();
    change(Arc::make_mut(&mut state.news));
}

#[test]
fn the_list_shows_what_is_not_installed() {
    let world = sample(|_| {});
    news(&world, |news| news.list.entries = listed(3));
    let manifest = RATES.replace("\"rates\"", "\"plugin-2\"");
    have(&world, plugin(&manifest, RATES_TEXTS), None);
    let html = page(&world, "/plugins");
    let (_, more) = html.split_once("<h2 id=\"others\"").unwrap();
    assert!(more.contains("looked through these. Each says what it may do"));
    assert!(more.contains("Plugin 1") && more.contains("Plugin 3") && !more.contains("Plugin 2"));
    assert!(more.contains("This list comes from GitHub"));
}

#[test]
fn without_a_project_there_is_no_list() {
    let html = page(&sample(|_| {}), "/plugins");
    assert!(!html.contains("More plugins") && html.contains("<h2 id=\"give\""));
}

#[test]
fn loading_and_silent_are_two() {
    let world = sample(|_| {});
    news(&world, |news| news.is_asking = true);
    let loading = page(&world, "/plugins");
    assert!(loading.contains("The panel is loading the list. <a href=\"/plugins\">Open the page"));
    assert!(loading.contains("href=\"#others\"") && !loading.contains("Try again"));
    news(&world, |news| {
        (news.is_asking, news.is_silent) = (false, true)
    });
    let silent = page(&world, "/plugins");
    assert!(silent.contains("<h2>The list does not come now</h2>"));
    assert!(silent.contains("action=\"/catalog/look\"") && silent.contains(">Try again</button>"));
    assert!(!silent.contains("is loading the list"));
    // The list that is kept shows in both.
    news(&world, |news| news.list.entries = listed(1));
    let kept = page(&world, "/plugins");
    assert!(kept.contains("Plugin 1") && !kept.contains("does not come now"));
    news(&world, |news| {
        *news = News::default();
        news.list.is_newer = true;
    });
    let newer = page(&world, "/plugins");
    assert!(newer.contains("This list needs a newer Inkberry"));
    assert!(newer.contains("href=\"/settings/about\""));
}

#[test]
fn an_update_stands_at_its_plugin() {
    let world = tides();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let html = page(&world, "/plugins");
    let link = "href=\"/origin/rates\" aria-label=\"Update or delete: Rates\">Update or delete<";
    assert_eq!(html.matches(link).count(), 1, "{html}");
    for (version, word) in [
        ("1.3.0".parse().ok(), "Update to 1.3.0"),
        (None, "Look at the new version"),
    ] {
        news(&world, |news| {
            news.newer.insert("rates".to_owned(), Newer { version });
        });
        let html = page(&world, "/plugins");
        let (own, offers) = html.split_once("You can add").unwrap();
        for part in [own, offers] {
            let form = between(part, "action=\"/origin/rates/update\">", "</form>");
            assert!(
                form.contains(&format!("aria-label=\"{word}: Rates\">{word}<")),
                "{form}"
            );
        }
        assert!(offers.contains("aria-label=\"Delete: Rates\">Delete<"));
        assert!(!own.contains("/origin/tides") && !offers.contains("/origin/tides"));
        let line = between(&html, "<nav", "</nav>");
        assert!(!line.contains("class=\"help\""), "it is no problem");
    }
}

#[test]
fn an_author_is_named_only_for_others() {
    let world = tides();
    let ours = |plugin: &mut inkberry::plugins::Plugin| {
        plugin.is_ours = true;
        Arc::make_mut(&mut plugin.manifest).author = Some("Inkberry".to_owned());
    };
    {
        let mut state = world.state.lock().unwrap();
        let plugins = Arc::make_mut(&mut state.plugins);
        ours(Arc::make_mut(plugins.get_mut("weather").unwrap()));
    }
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let html = page(&world, "/plugins");
    assert_eq!(
        html.matches("<p class=\"by\">by Mila Brandt</p>").count(),
        2
    );
    assert!(!html.contains("by Inkberry"));
}

#[test]
fn the_page_plugins_looks_once() {
    let world = tides();
    page(&world, "/plugins");
    assert_eq!(world.calls(), [Call::Look(Look::Daily)]);
    for address in [
        "/",
        "/plugins/tides",
        "/plugins/add/tides",
        "/install",
        "/catalog",
    ] {
        page(&world, address);
        assert!(
            !world.calls().contains(&Call::Look(Look::Daily)),
            "{address}"
        );
    }
    // What comes in time is on the page, and what comes later is there the next time.
    world.is_slow.store(true, Ordering::SeqCst);
    let start = Instant::now();
    page(&world, "/plugins");
    let waited = start.elapsed().as_secs_f64();
    assert!((2.9..6.0).contains(&waited), "{waited}");
}

/// A plugin whose script asks a site, another that a person names, and needs a key.
const HOUSE: &str = r#"
id = "house"
api = 1
name = "House"
update = "1h"
sites = ["api.example.com"]

[[settings]]
key = "address"
type = "address"
label = "Address"

[[settings]]
key = "feed"
type = "address"
label = "Feed"
optional = true

[[settings]]
key = "token"
type = "secret"
label = "Token"

[[settings]]
key = "spare"
type = "secret"
label = "Spare"
optional = true

[[sources]]
name = "house"
load = "load.js"
every = "1h"
"#;
const KEY: &str = "k3y&<of>\"mine\"";

/// House in the list, whose changes are made.
fn house() -> World {
    let world = sample(|_| {});
    install(&world, HOUSE, &[]);
    let screen = Screen {
        id: "house".to_owned(),
        plugin: "house".to_owned(),
        ..Screen::default()
    };
    list(&world, screen);
    world.is_real.store(true, Ordering::SeqCst);
    world
}

/// The secrets of House by their keys.
fn secrets(world: &World) -> Vec<(String, String)> {
    let settings = settings(world);
    let its = settings.screens.iter().find(|its| its.id == "house");
    let secrets = its.unwrap().secrets.iter();
    secrets
        .map(|(key, secret)| (key.clone(), secret.reveal().to_owned()))
        .collect()
}

/// Whether nothing of `KEY` is in this answer, however it is written.
fn hides(answer: &common::Answer) -> bool {
    let place = answer.headers.get(LOCATION);
    let place = place.map_or("", |place| place.to_str().unwrap());
    let all = format!("{place}\n{}", String::from_utf8_lossy(&answer.body));
    !all.contains("k3y") && !all.contains("mine&quot;")
}

#[test]
fn a_secret_is_in_no_page() {
    let world = house();
    let html = page(&world, "/plugins/house");
    let input = "<input id=\"secret.token\" name=\"secret.token\" type=\"password\" \
                 autocomplete=\"new-password\"";
    assert!(html.contains(input), "{html}");
    assert!(!html.contains("forget.") && !html.contains("Saved."));
    assert_eq!(html.matches("The plugin also works without it.").count(), 2);

    let typed = with(
        &sent(&html, EDIT),
        &[
            ("settings.address", "https://a.example/"),
            ("secret.token", KEY),
        ],
    );
    // A preview does not even get it.
    let drawn = applied(&world, &typed);
    assert!(drawn.screens.iter().all(|its| its.secrets.is_empty()));
    assert!(hides(&world.post("/preview", &encoded(&typed))));

    let answer = world.post("/change", &encoded(&typed));
    assert!(hides(&answer));
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    assert_eq!(secrets(&world), [("token".to_owned(), KEY.to_owned())]);
    let problem = Problem {
        topic: Topic::Screen("house".to_owned()),
        cause: Cause::new(Kind::Mistake, "a reason"),
        since: None,
        kept: None,
    };
    world.state.lock().unwrap().problems.push(problem);
    for address in [
        "/",
        "/plugins",
        "/plugins/house",
        "/plugins/house/added",
        "/plugins/add/house",
        "/schedule",
        "/settings",
        "/settings/problems",
        "/settings/about",
    ] {
        let answer = world.get(address);
        assert_eq!(answer.status, StatusCode::OK, "{address}");
        assert!(hides(&answer), "{address}");
    }
    let html = page(&world, "/plugins/house");
    let field = between(&html, "id=\"secret.token\"", ">");
    assert!(!field.contains("value"), "{field}");
    assert!(html.contains("Saved. No page shows it again."));
    assert!(html.contains("name=\"forget.token\"") && !html.contains("name=\"forget.spare\""));
}

#[test]
fn a_refused_form_wants_the_secret_again() {
    let world = house();
    let fields = sent(&page(&world, "/plugins/house"), EDIT);
    let typed = with(
        &fields,
        &[("secret.token", KEY), ("settings.feed", "a.example")],
    );
    let sentence = "The key or password that you typed is not saved.";
    for refusal in [
        Refusal::Changed,
        Refusal::NotSaved("the disk is full".to_owned()),
        Refusal::Wrong {
            field: "settings.address".to_owned(),
            reason: "no_address",
        },
    ] {
        let is_wrong = matches!(refusal, Refusal::Wrong { .. });
        *world.saved.lock().unwrap() = Err(refusal);
        let answer = world.post("/change", &encoded(&typed));
        assert!(hides(&answer), "{}", answer.text());
        let html = slashes(&answer.text());
        let alarm = between(&html, "role=\"alert\"", "</section>");
        assert!(is_wrong || alarm.contains(sentence), "{alarm}");
        assert!(html.contains(sentence), "{html}");
        assert!(html.contains("value=\"a.example"), "the rest stays: {html}");
        let again = sent(&html, EDIT);
        assert_eq!(field(&again, "secret.token"), "");
        // Without one there is nothing to say.
        let html = world.post("/change", &encoded(&fields)).text();
        assert!(!html.contains(sentence));
    }

    // On the way to the search for a place.
    let answer = world.post("/plugins/house", &encoded(&typed));
    assert!(hides(&answer));

    let long = "k".repeat(2001);
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: None,
    });
    let answer = world.post(
        "/change",
        &encoded(&with(&typed, &[("secret.token", &long)])),
    );
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let html = answer.text();
    assert!(!html.contains("kkkk"));
    let (_, after) = html.split_once("id=\"secret.token\"").unwrap();
    let after = after.split("class=\"set\"").next().unwrap();
    assert!(
        after.contains("one line of at most 2000 characters"),
        "{after}"
    );

    // The plugin has got a version without this field meanwhile.
    *world.saved.lock().unwrap() = Err(Refusal::Wrong {
        field: "secret.token".to_owned(),
        reason: "unknown",
    });
    let answer = world.post("/change", &encoded(&typed));
    assert!(hides(&answer) && answer.text().contains("role=\"alert\""));
}

#[test]
fn an_empty_secret_stays_and_a_box_takes_it_away() {
    let world = house();
    let send = |changes: &[(&str, &str)]| {
        let fields = sent(&page(&world, "/plugins/house"), EDIT);
        let answer = world.post("/change", &encoded(&with(&fields, changes)));
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
        secrets(&world)
    };
    let token = |value: &str| ("token".to_owned(), value.to_owned());
    let address = ("settings.address", "a.example");
    assert_eq!(send(&[address, ("secret.token", KEY)]), [token(KEY)]);
    assert_eq!(send(&[("secret.token", "")]), [token(KEY)]);
    assert_eq!(send(&[("secret.token", "  ")]), [token(KEY)]);
    assert_eq!(send(&[("secret.token", "new")]), [token("new")]);
    // What is typed wins.
    let both = [("secret.token", "newer"), ("forget.token", "on")];
    assert_eq!(send(&both), [token("newer")]);
    assert_eq!(send(&[("forget.token", "on")]), []);
}

#[test]
fn an_address_is_completed_or_refused() {
    let world = house();
    let html = page(&world, "/plugins/house");
    assert!(html.contains("name=\"settings.address\" type=\"url\" inputmode=\"url\""));
    assert!(between(&html, EDIT, ">").contains("novalidate"));
    for (typed, saved) in [
        ("feeds.example/a?b=c", "https://feeds.example/a?b=c"),
        ("192.168.1.20:8123", "http://192.168.1.20:8123"),
        (" https://a.example/x ", "https://a.example/x"),
    ] {
        let fields = sent(&page(&world, "/plugins/house"), EDIT);
        let form = with(&fields, &[("settings.address", typed)]);
        let answer = world.post("/change", &encoded(&form));
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
        let address = settings(&world).screens.last().unwrap().settings["address"].clone();
        let address = address.as_str().unwrap().trim_end_matches('/');
        assert_eq!(address, saved);
    }
    let fields = sent(&page(&world, "/plugins/house"), EDIT);
    for typed in ["ftp://a.example", "two words", "https://me:pass@a.example/"] {
        let form = with(&fields, &[("settings.address", typed)]);
        let answer = world.post("/change", &encoded(&form));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{typed}");
        let html = slashes(&answer.text());
        let (_, after) = html.split_once("id=\"settings.address\"").unwrap();
        let after = after.split("class=\"set\"").next().unwrap();
        assert!(after.contains("This is not a full address."), "{after}");
        assert!(plain(after).contains(typed), "{after}");
    }
    assert!(!between(&page(&world, "/plugins/one"), EDIT, ">").contains("novalidate"));
}

/// A page by somebody else can lead the browser of a person here, and the browser says who they are.
#[test]
fn a_link_from_elsewhere_sends_no_secret_anywhere() {
    let mut world = house();
    let address = ("settings.address", "a.example");
    let fields = sent(&page(&world, "/plugins/house"), EDIT);
    let typed = with(&fields, &[address, ("secret.token", KEY)]);
    world.post("/change", &encoded(&typed));
    let fields = sent(&page(&world, "/plugins/house"), EDIT);
    let elsewhere = with(&fields, &[("settings.address", "https://evil.example/")]);
    let link = |fields| format!("/preview?{}", encoded(fields));
    for (fields, has_secret) in [(&fields, true), (&elsewhere, false)] {
        world.calls();
        assert_eq!(world.get(&link(fields)).status, StatusCode::OK);
        let calls = world.calls();
        let settings = calls.iter().find_map(|call| match call {
            Call::Draw { settings, .. } => settings.as_ref(),
            _ => None,
        });
        let mut screens = settings.unwrap().screens.iter();
        let its = screens.find(|its| its.id == "house").unwrap();
        assert_eq!(!its.secrets.is_empty(), has_secret);
    }
    world.origin = "http://evil.example".to_owned();
    assert_eq!(world.get(&link(&fields)).status, StatusCode::FORBIDDEN);
    assert!(world.calls().is_empty());
}

/// Another site must not get the old secret, so it is gone then.
#[test]
fn another_address_wants_the_secret_again() {
    let world = house();
    let hint = "If you change the address, enter this again too.";
    let gone = "Not filled in, or not in the right way: “Token”. \
                Until then the plugin draws nothing and the schedule skips it.";
    let show = |world: &World| page(world, "/plugins/house");
    let send = |changes: &[(&str, &str)]| {
        let fields = sent(&show(&world), EDIT);
        let answer = world.post("/change", &encoded(&with(&fields, changes)));
        world.get(answer.next()).text()
    };
    assert!(!show(&world).contains(hint), "nothing is saved yet");

    let html = send(&[("settings.address", "a.example"), ("secret.token", KEY)]);
    assert_eq!(html.matches(hint).count(), 1, "{html}");
    let (_, after) = html.split_once("id=\"secret.token\"").unwrap();
    assert!(after.split("class=\"set\"").next().unwrap().contains(hint));
    // Also at the address, because `needs` can hide the key.
    let goes = "If you enter another address here, \
                the saved keys and passwords of this plugin are deleted.";
    let (_, after) = html.split_once("id=\"settings.address\"").unwrap();
    assert!(after.split("class=\"set\"").next().unwrap().contains(goes));
    assert!(!html.contains(gone));

    // Right after it, when the panel has not tried yet, the page says what is missing.
    let html = send(&[("settings.address", "b.example")]);
    assert_eq!(secrets(&world), []);
    let lead = between(&html, "<p class=\"lead\">", "</p>");
    assert_eq!(lead, gone);
    assert!(!html.contains(hint) && !html.contains(goes));
    let html = send(&[("secret.token", KEY)]);
    assert!(html.contains(hint) && !html.contains(gone));

    // Without an address there is nothing to say about one.
    let alone =
        "id = \"alone\"\napi = 1\nname = \"Alone\"\nupdate = \"1h\"\nsites = [\"a.example\"]\n
[[settings]]\nkey = \"token\"\nlabel = \"Token\"\ntype = \"secret\"\n
[[sources]]\nname = \"one\"\nload = \"load.js\"\nevery = \"1h\"\n";
    install(&world, alone, &[]);
    let token = Secret::new(KEY).unwrap();
    let screen = Screen {
        id: "alone".to_owned(),
        plugin: "alone".to_owned(),
        secrets: [("token".to_owned(), token)].into(),
        ..Screen::default()
    };
    list(&world, screen);
    let html = page(&world, "/plugins/alone");
    assert!(html.contains("Saved. No page shows it again.") && !html.contains(hint));
}

/// Says that this device has answered with this certificate.
fn meet(world: &World, address: &str, fingerprint: Fingerprint) {
    let stranger = Stranger {
        site: Site::of(address).unwrap(),
        fingerprint,
    };
    world.state.lock().unwrap().problems = vec![Problem {
        topic: Topic::Data(Feed::Source {
            screen: "house".to_owned(),
            name: "house".to_owned(),
        }),
        cause: Cause {
            stranger: Some(stranger),
            ..Cause::new(Kind::Stranger, "nobody has agreed")
        },
        since: None,
        kept: None,
    }];
}

/// What the plugin House may take for real.
fn trusted(world: &World) -> Vec<(String, Fingerprint)> {
    let settings = settings(world);
    let its = settings.screens.iter().find(|its| its.id == "house");
    its.unwrap().trusted.clone().into_iter().collect()
}

const TRUST: &str = "id=\"trust\"";

#[test]
fn a_person_trusts_the_certificate_of_a_device() {
    let device = "https://192.168.1.20:8006";
    let (first, second) = (Fingerprint([0xab; 32]), Fingerprint([0xcd; 32]));
    let world = house();
    let save = |changes: &[(&str, &str)]| {
        let fields = sent(&page(&world, "/plugins/house"), EDIT);
        let answer = world.post("/change", &encoded(&with(&fields, changes)));
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    };
    // A certificate of its own never counts there, so nothing need be awaited.
    save(&[("settings.address", "https://a.example:8006")]);
    assert!(!page(&world, "/plugins/house?saved").contains("trust"));
    save(&[("settings.address", device), ("secret.token", KEY)]);
    for address in ["/plugins/house", "/plugins/house/added"] {
        let asks = |query: &str| page(&world, &format!("{address}{query}"));
        assert!(!asks("").contains("trust"), "nothing has been asked");
        // It may answer in a moment.
        assert!(asks("?saved").contains("src=\"/js/trust.js\""));
    }

    meet(&world, device, first);
    for address in ["/plugins/house", "/plugins/house/added"] {
        let html = page(&world, &format!("{address}?saved"));
        assert!(!html.contains("/js/trust.js"), "it is known already");
        let slip = between(&html, TRUST, "</section>");
        let words = words(&format!("<section {slip}"));
        for says in ["really your device", "192.168.1.20 ", "Proxmox"] {
            assert!(words.contains(says), "{says}: {words}");
        }
        assert!(words.contains(&["AB"; 32].join(":")), "{words}");
    }

    let form = sent(&page(&world, "/plugins/house"), TRUST);
    // Not to something else, and not by somebody else.
    for wrong in [
        ("fingerprint", &*second.to_string()),
        ("fingerprint", "AB:CD"),
        ("site", "192.168.1.21:8006"),
        ("id", "weather"), // another plugin
    ] {
        let answer = world.post("/change", &encoded(&with(&form, &[wrong])));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{wrong:?}");
        let html = answer.text();
        assert_eq!(
            html.contains("another certificate than the one you compared"),
            wrong.1 != "AB:CD"
        );
    }
    let answer = world.ask("POST", "/change", "", &encoded(&form));
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    // Another device has come in its place while the person compared. Who presses again by habit must
    // not find the button for that one.
    meet(&world, device, second);
    let answer = world.post("/change", &encoded(&form));
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let html = answer.text();
    assert!(!html.contains(TRUST) && !html.contains(&second.to_string()));
    assert_eq!(trusted(&world), []);
    meet(&world, device, first);

    // Whoever presses twice gets the same answer.
    for _ in 0..2 {
        let answer = world.post("/change", &encoded(&form));
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
        let next = answer.headers[LOCATION].to_str().unwrap();
        assert!(next.starts_with("/plugins/house?saved"), "{next}");
        assert_eq!(trusted(&world), [("192.168.1.20:8006".to_owned(), first)]);
    }
    assert!(!page(&world, "/plugins/house").contains(TRUST));
    assert_eq!(secrets(&world), [("token".to_owned(), KEY.to_owned())]);

    meet(&world, device, second);
    let html = page(&world, "/plugins/house");
    let slip = between(&html, TRUST, "</section>");
    assert!(slip.contains("still your device"), "{slip}");
    world.post("/change", &encoded(&sent(&html, TRUST)));
    assert_eq!(trusted(&world), [("192.168.1.20:8006".to_owned(), second)]);

    save(&[
        ("settings.address", "https://192.168.1.21:8006"),
        ("secret.token", KEY),
    ]);
    assert_eq!(trusted(&world), []);
    let html = page(&world, "/plugins/house");
    assert!(!html.contains(TRUST), "that was the other device");
}
