use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use inkberry::others::disk::sources;
use inkberry::store::{Store, Told};
use inkberry::themes;
use inkberry::web::auth::Phone;
use inkberry_core::Map;
use inkberry_core::settings::{Document, Source};
use serde_json::json;

const OLD: &str =
    "lang = \"en\"\nby_hand_minutes = 5\n\n[[screens]]\nid = \"a\"\nplugin = \"card\"";
const NEW: &str =
    "lang = \"ru\"\nby_hand_minutes = 6\n\n[[screens]]\nid = \"b\"\nplugin = \"card\"";
/// Its second line is wrong.
const DAMAGED: &str = "lang = \"en\"\nfast = \"secret\"";

/// An empty folder for one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("store-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    folder
}

/// A store whose folder holds these files.
fn store(folder: &Path, files: &[(&str, &str)]) -> Store {
    let _ = fs::remove_dir_all(folder);
    let store = Store::open(folder).unwrap();
    for (name, content) in files {
        fs::write(folder.join(name), content).unwrap();
    }
    store
}

fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).expect(name)
}

fn document(text: &str) -> Document {
    Document::parse(text, &themes::names()).unwrap()
}

/// Reads the settings: they are those of `expected`. Gives the problems.
fn problems(store: &Store, expected: &str) -> Vec<String> {
    let (read, problems) = store.settings().unwrap();
    assert_eq!(read.settings, document(expected).settings);
    problems
}

fn states(count: u32) -> BTreeMap<String, Map> {
    let state = |value| serde_json::from_value(json!({ "count": value })).unwrap();
    [("a".to_owned(), state(count)), ("b".to_owned(), state(7))].into()
}

#[test]
fn a_cut_at_any_point_leaves_settings() {
    let folder = folder("cut");
    let half = |text: &'static str| &text[..text.len() / 2];
    let store = |files: &[_]| store(&folder, files);

    let before_the_change = store(&[("settings.toml", OLD), ("settings.toml.new", half(NEW))]);
    assert_eq!(problems(&before_the_change, OLD), [""; 0]);

    let zeros = "\0".repeat(OLD.len());
    for (name, content) in [
        ("settings.toml.new", NEW),
        ("settings.toml", ""),
        ("settings.toml", "# Written by"),
        ("settings.toml", half(OLD)),
        ("settings.toml", &zeros),
    ] {
        let cut = store(&[("settings.toml.old", OLD), (name, content)]);
        let problems = problems(&cut, OLD);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("settings.toml"), "{problems:?}");

        cut.save_settings(&document(NEW)).unwrap();
        assert_eq!(self::problems(&cut, NEW), [""; 0]);
        assert_eq!(read(&folder, "settings.toml.old"), OLD);
    }
}

#[test]
fn a_damaged_file_never_becomes_the_copy() {
    let folder = folder("damaged");
    let files = [("settings.toml", DAMAGED), ("settings.toml.old", OLD)];
    let store = store(&folder, &files);
    let first = problems(&store, OLD);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("line 2: `fast`: expected a boolean"));
    assert!(!first[0].contains("secret"), "{first:?}");

    store.save_settings(&document(NEW)).unwrap();
    fs::write(folder.join("settings.toml"), "lang = ").unwrap();
    assert_eq!(problems(&store, OLD).len(), 1);
    assert_eq!(read(&folder, "settings.toml.bad"), DAMAGED);
}

#[test]
fn an_empty_folder_is_no_damage() {
    let folder = folder("empty");
    let store = store(&folder, &[]);
    assert_eq!(problems(&store, ""), [""; 0]);

    fs::write(folder.join("settings.toml"), "").unwrap();
    let error = store.settings().unwrap_err();
    assert!(error.contains("there are no settings"), "{error}");
}

#[test]
fn the_last_copy_is_kept() {
    let folder = folder("copy");
    let store = store(&folder, &[]);
    for text in [OLD, NEW] {
        store.save_settings(&document(text)).unwrap();
    }
    assert_eq!(problems(&store, NEW), [""; 0]);
    let copy = document(&read(&folder, "settings.toml.old"));
    assert_eq!(copy.settings, document(OLD).settings);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
}

#[test]
fn what_could_not_be_read_is_not_saved() {
    let store = store(&folder("refused"), &[("settings.toml", OLD)]);
    let mut twice = document(NEW);
    let screen = twice.settings.screens[0].clone();
    twice.settings.screens.push(screen);
    let error = store.save_settings(&twice).unwrap_err();
    assert_eq!(error, "two screens are called `b`");
    assert_eq!(problems(&store, OLD), [""; 0]);
}

#[test]
fn themes_are_saved_and_an_unknown_one_is_refused() {
    let folder = folder("themes");
    let store = store(&folder, &[("settings.toml", OLD)]);
    let (mut changed, _) = store.settings().unwrap();
    changed.settings.screens[0].theme = Some("calendar".to_owned());
    store.save_settings(&changed).unwrap();
    let (saved, problems) = store.settings().unwrap();
    assert_eq!((saved.settings, problems), (changed.settings, Vec::new()));

    let known = "expected one of `calendar`, `colour`, `board`";
    let mut wrong = document(NEW);
    wrong.settings.screens[0].theme = Some("bored".to_owned());
    let error = store.save_settings(&wrong).unwrap_err();
    assert!(error.ends_with(&format!(": `screens.theme`: {known}")));

    let path = folder.join("settings.toml");
    fs::write(&path, format!("theme = \"bored\"\n{OLD}")).unwrap();
    let problem = format!("{}, line 1: `theme`: {known}", path.display());
    let copy = format!("{problem}. The last good copy is used");
    assert_eq!(self::problems(&store, OLD), [copy]);
    fs::remove_file(folder.join("settings.toml.old")).unwrap();
    assert_eq!(store.settings().unwrap_err(), problem);
}

#[test]
fn unknown_keys_are_a_problem_and_stay() {
    let folder = folder("unknown");
    let later = format!("font = \"serif\"\n{OLD}");
    let store = store(&folder, &[("settings.toml", &later)]);
    let (read_document, problems) = store.settings().unwrap();
    let path = folder.join("settings.toml");
    let expected = format!("{}, line 1: unknown key `font`", path.display());
    assert_eq!(problems, [expected]);
    store.save_settings(&read_document).unwrap();
    assert!(read(&folder, "settings.toml").contains("font = \"serif\""));
}

#[test]
fn damaged_settings_have_a_reason() {
    let folder = folder("reason");
    let path = folder.join("settings.toml").display().to_string();
    let error = |files| store(&folder, files).settings().unwrap_err();
    let damaged = error(&[("settings.toml", DAMAGED)]);
    assert_eq!(
        damaged,
        format!("{path}, line 2: `fast`: expected a boolean")
    );
}

#[test]
fn states_are_never_fatal() {
    let folder = folder("states");
    let good = r#"{ "a": { "count": 1 }, "b": { "count": 7 } }"#;
    let damaged = r#"{ "a": "secret" }"#;
    for (files, expected, problems) in [
        (&[][..], BTreeMap::new(), 0),
        (
            &[("states.json", damaged), ("states.json.old", good)],
            states(1),
            1,
        ),
        (&[("states.json.old", good)], states(1), 1),
        (&[("states.json", damaged)], BTreeMap::new(), 1),
        (&[("states.json.old", damaged)], BTreeMap::new(), 1),
    ] {
        let (states, found) = store(&folder, files).states();
        assert_eq!(states, expected, "{files:?}");
        assert_eq!(found.len(), problems, "{found:?}");
        assert!(!found.concat().contains("secret"), "{found:?}");
    }
}

#[test]
fn states_of_removed_screens_stay() {
    let store = store(&folder("removed"), &[]);
    for count in 1..=2 {
        store.save_states(&states(count)).unwrap();
        assert_eq!(store.states(), (states(count), Vec::new()));
    }
}

fn phone(name: &str) -> Phone {
    Phone {
        id: 1,
        hash: "hash".to_owned(),
        name: name.to_owned(),
        since: Some("2026-12-29".parse().unwrap()),
        seen: None,
    }
}

#[test]
fn a_removed_phone_never_comes_back() {
    let folder = folder("phones");
    let store = store(&folder, &[]);
    assert_eq!(store.phones(), (Vec::new(), Vec::new()));
    for phones in [&[phone("Mac"), phone("secret")][..], &[phone("Mac")]] {
        store.save_phones(phones).unwrap();
        assert_eq!(store.phones(), (phones.to_vec(), Vec::new()));
    }
    let path = folder.join("phones.json");
    for damaged in ["", "[{ \"id\": \"secret\" }]"] {
        fs::write(&path, damaged).unwrap();
        let (phones, problems) = store.phones();
        assert_eq!(phones, []);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(&path.display().to_string()));
        assert!(!problems[0].contains("secret"), "{problems:?}");
    }
    store.save_phones(&[phone("Mac")]).unwrap();
    assert_eq!(store.phones(), (vec![phone("Mac")], Vec::new()));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn what_was_told_may_be_lost() {
    let folder = folder("told");
    let store = store(&folder, &[]);
    assert_eq!(store.told(), None);
    let told = |boot: &str| Told {
        address: "192.0.2.10:8080".to_owned(),
        boot: boot.to_owned(),
    };
    for boot in ["first", "second"] {
        store.save_told(&told(boot)).unwrap();
        assert_eq!(store.told(), Some(told(boot)));
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::write(folder.join("told.json"), "{ \"address\":").unwrap();
    assert_eq!(store.told(), None);
    store.save_told(&told("third")).unwrap();
    assert_eq!(store.told(), Some(told("third")));
}

#[test]
fn the_last_panel_is_remembered() {
    let folder = folder("panel");
    let store = store(&folder, &[]);
    assert_eq!(store.panel(), None);
    for id in ["inky-what-red", "waveshare-7.5-v2"] {
        store.save_panel(id).unwrap();
        assert_eq!(store.panel().as_deref(), Some(id));
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    for damaged in ["", "\"inky", "{}"] {
        fs::write(folder.join("panel.json"), damaged).unwrap();
        assert_eq!(store.panel(), None, "{damaged}");
    }
}

/// An update that does not keep running gives its files back to the version before, and every update
/// takes them over. The files are made by the program of the last release, see docs/release.md.
#[test]
fn the_files_of_the_last_release_are_understood() {
    let last = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/last-release");
    let text = |name: &str| fs::read_to_string(last.join(name)).unwrap();
    let names = ["settings.toml", "states.json", "phones.json", "newest.json"];
    let files = names.map(|name| (name, text(name)));
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    let store = store(&folder("last-release"), &files);

    let (read, problems) = store.settings().unwrap();
    assert_eq!(problems, [""; 0]);
    let settings = read.settings;
    assert_eq!(settings.lang.as_deref(), Some("de"));
    assert!(settings.imperial && !settings.fast);
    assert_eq!(settings.place.unwrap().name, "Berlin");
    assert_eq!(settings.accounts.len(), 1);
    let sources_of_events = settings.calendars.iter().map(|its| &its.source);
    assert!(matches!(
        sources_of_events.collect::<Vec<_>>()[..],
        [
            Source::Link(_),
            Source::Account(_),
            Source::File(_),
            Source::Holidays(_)
        ]
    ));
    assert_eq!(settings.buttons.len(), 1);
    let plugins = settings.screens.iter().map(|screen| screen.plugin.as_str());
    assert_eq!(
        plugins.collect::<Vec<_>>(),
        ["tasks", "calendar", "note", "card"]
    );
    assert_eq!(settings.screens[0].when.as_ref().unwrap().days.len(), 2);

    let (states, problems) = store.states();
    assert_eq!(problems, [""; 0]);
    assert_eq!(states.into_keys().collect::<Vec<_>>(), ["note", "tasks"]);
    let (phones, problems) = store.phones();
    assert_eq!(problems, [""; 0]);
    let names = phones.iter().map(|phone| phone.name.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["Mac", "Study (AI)"]);
    assert!(text("phones.json").contains(&phones[0].hash));
    assert!(store.asked().unwrap().newest.is_some());
    let sources = sources(&last.join("plugins"));
    assert!(sources["countdown"].is_some());
}

#[test]
fn only_the_owner_can_read_it() {
    let folder = folder("owner").join("data");
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    // A file left over from a cut may have other rights.
    let store = store(&folder, &[("settings.toml.new", "")]);
    let left_over = folder.join("settings.toml.new");
    fs::set_permissions(&left_over, fs::Permissions::from_mode(0o644)).unwrap();
    store.save_settings(&document(OLD)).unwrap();
    store.save_states(&states(1)).unwrap();
    store.save_phones(&[phone("Mac")]).unwrap();
    assert_eq!(mode(&folder), 0o700);
    for name in ["settings.toml", "states.json", "phones.json"] {
        assert_eq!(mode(&folder.join(name)), 0o600, "{name}");
    }
}
