use std::fs;
use std::path::{Path, PathBuf};

use inkberry::new::create;
use inkberry::plugins::{all, built_in, read};
use inkberry::problems::Kind;
use serde_json::json;

/// A folder for the plugins of one test, which does not exist yet.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("copied-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    folder
}

/// The ids of all plugins, and why others were refused.
fn found(folder: &Path) -> (Vec<String>, Vec<String>) {
    let (plugins, refused) = all(folder);
    for (id, plugin) in &plugins {
        assert_eq!(*id, plugin.manifest.id);
    }
    let refused = refused.into_iter().map(|its| its.cause.text);
    (plugins.into_keys().collect(), refused.collect())
}

/// The ids of the built-in plugins and `more`.
fn ids(more: &[&str]) -> Vec<String> {
    let built_in = built_in().into_iter().map(|plugin| plugin.manifest.id);
    let more = more.iter().map(|&id| id.to_owned());
    let mut ids: Vec<_> = built_in.chain(more).collect();
    ids.sort();
    ids
}

#[test]
fn a_copied_plugin_is_found() {
    let folder = folder("found");
    create(&folder.join("card")).unwrap();
    assert_eq!(found(&folder), (ids(&["card"]), Vec::new()));
    let card = &all(&folder).0["card"];
    assert!(!card.template.is_empty() && !card.texts.is_empty());
    assert_eq!(card.summary, None);

    fs::write(folder.join("card/summary.txt"), "{{ settings.text }}").unwrap();
    let card = &all(&folder).0["card"];
    assert_eq!(card.summary.as_deref(), Some("{{ settings.text }}"));
}

#[test]
fn others_are_refused_with_a_reason() {
    let folder = folder("refused");
    for name in ["broken", "card", "empty", "half", "x", "zebra"] {
        create(&folder.join(name)).unwrap();
    }
    let manifest = |name: &str| folder.join(name).join("plugin.toml");
    let zebra = fs::read_to_string(manifest("zebra")).unwrap();
    fs::write(manifest("x"), zebra.replace("\"zebra\"", "\"y\"")).unwrap();
    fs::write(manifest("broken"), "id = 5").unwrap();
    fs::remove_file(manifest("empty")).unwrap();
    fs::remove_file(folder.join("half/template.html")).unwrap();
    fs::create_dir(folder.join("weather")).unwrap();
    fs::write(
        manifest("weather"),
        zebra.replace("\"zebra\"", "\"weather\""),
    )
    .unwrap();
    fs::write(folder.join("weather/template.html"), "not the real one").unwrap();

    let (plugins, refused) = all(&folder);
    let found: Vec<_> = plugins.keys().cloned().collect();
    assert_eq!(found, ids(&["card", "zebra"]));
    assert_ne!(plugins["weather"].template, "not the real one");
    let expected = [
        ("broken", "plugin.toml, line 1: "),
        ("empty", "plugin.toml: "),
        ("half", "template.html: "),
        ("weather", "the name of a built-in plugin"),
        ("x", "`y`"),
    ];
    assert_eq!(refused.len(), expected.len(), "{refused:?}");
    for (its, (name, text)) in refused.iter().zip(expected) {
        assert_eq!((&*its.id, its.cause.kind), (name, Kind::Refused));
        let reason = &its.cause.text;
        let path = folder.join(name).display().to_string();
        assert!(reason.starts_with(&path), "{reason}");
        assert!(reason.contains(text), "{reason}");
    }
}

/// A pipe never ends, and what is very large would fill the memory of a small board.
#[test]
#[cfg(unix)]
fn only_files_of_a_sensible_size_are_read() {
    let folder = folder("sizes");
    for name in ["large", "manifest", "pipe"] {
        create(&folder.join(name)).unwrap();
    }
    fs::write(folder.join("large/samples/more.json"), vec![b' '; 5 << 20]).unwrap();
    for pipe in ["manifest/plugin.toml", "pipe/template.html"] {
        let pipe = folder.join(pipe);
        fs::remove_file(&pipe).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
    }
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(found(&folder)));
    let (plugins, reasons) = receive
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("reading the folders comes to an end");
    assert_eq!(plugins, ids(&[]));
    for (reason, text) in reasons.iter().zip([
        "more.json: larger than 4 MB",
        "plugin.toml: not a file",
        "template.html: not a file",
    ]) {
        assert!(reason.ends_with(text), "{reason}");
    }
    assert_eq!(reasons.len(), 3);
}

/// A sign that turns the direction would turn the rest of a sentence on a page as well.
#[test]
fn a_name_is_only_letters() {
    let folder = folder("letters");
    for (id, name) in [
        ("signs", "A\u{202e}B\u{0}\n C\u{2067}"),
        ("empty", "\u{202e} \u{7}"),
    ] {
        create(&folder.join(id)).unwrap();
        let texts = json!({ "name": name }).to_string();
        fs::write(folder.join(id).join("locales/en.json"), texts).unwrap();
    }
    let (plugins, refused) = all(&folder);
    assert_eq!(plugins["signs"].name("en"), "A B C");
    assert!(refused[0].cause.text.contains("no name"), "{refused:?}");
}

#[test]
fn other_things_do_not_matter() {
    let folder = folder("other");
    assert_eq!(found(&folder), (ids(&[]), Vec::new()));
    for name in [".git", "__MACOSX"] {
        fs::create_dir_all(folder.join(name)).unwrap();
    }
    fs::write(folder.join("card.zip"), "").unwrap();
    assert_eq!(found(&folder), (ids(&[]), Vec::new()));
}

#[test]
fn refusals_have_a_reason() {
    let folder = folder("reasons");
    let write = |name: &str, end: &str, change: &dyn Fn(String) -> String| {
        let path = folder.join(name).join(end);
        fs::write(&path, change(fs::read_to_string(&path).unwrap())).unwrap();
    };
    for name in ["damaged", "torn", "nameless"] {
        create(&folder.join(name)).unwrap();
    }
    write("damaged", "plugin.toml", &|text| {
        text.replace("update = \"1h\"", "update = 1")
            .replace("name = \"t:name\"", "name = 'Rates'")
    });
    write("torn", "plugin.toml", &|text| text + "[[settings");
    write("nameless", "locales/en.json", &|text| {
        text.replace("\"Card\"", "\" \"")
    });
    let russian = r#"{ "name": "Карточка", "about": "Один текст" }"#;
    for name in ["damaged", "torn"] {
        fs::write(folder.join(name).join("locales/ru.json"), russian).unwrap();
    }

    let refused = all(&folder).1;
    let [damaged, nameless, torn] = &refused[..] else {
        panic!("{refused:?}")
    };
    assert!(damaged.cause.text.contains("line "), "{damaged:?}");
    assert_eq!(damaged.title("en"), "Rates");
    let sentence = "One text on a card of the colour you like.";
    assert_eq!(damaged.sentence("en").as_deref(), Some(sentence));
    assert_eq!(damaged.sentence("ru").as_deref(), Some("Один текст"));
    assert_eq!(torn.title("ru"), "Карточка");
    assert!(nameless.cause.text.ends_with("no name in any language"));
    assert_eq!(nameless.title("en"), "nameless");

    write("torn", "plugin.toml", &|text| {
        text.strip_suffix("[[settings").unwrap().to_owned()
    });
    let (plugins, refused) = all(&folder);
    assert!(plugins.contains_key("torn") && refused.len() == 2);
}

#[test]
fn texts_of_any_length() {
    let folder = folder("lengths");
    create(&folder.join("card")).unwrap();
    let mut card = read(&folder.join("card")).unwrap();
    let long = |letters: usize| "éé ".repeat(letters / 3);
    let texts = |name: &str, about: &str| {
        let json = json!({ "name": name, "about": about, "another": name }).to_string();
        vec![("en".to_owned(), json)]
    };
    card.texts = texts(&long(5000), &long(5000));
    let name = card.name("en");
    assert!(name.chars().count() <= 40 && name.ends_with("é…"), "{name}");
    assert_eq!(card.another("en"), Some(name));
    let about = card.about("en").unwrap();
    assert!(
        about.chars().count() <= 160 && about.ends_with("é…"),
        "{about}"
    );
    card.texts = texts(&"x".repeat(40), "\n \t");
    assert_eq!(card.name("en"), "x".repeat(40));
    assert_eq!(card.about("en"), None);

    // English takes the place of a missing text, and any other language that of a missing English.
    card.texts = texts("Shopping", "What to buy");
    let russian = json!({ "name": " ", "about": "Что купить" }).to_string();
    card.texts.push(("ru".to_owned(), russian));
    assert_eq!(card.name("ru"), "Shopping");
    assert_eq!(card.about("ru").as_deref(), Some("Что купить"));
    card.texts.remove(0);
    assert_eq!(card.about("en").as_deref(), Some("Что купить"));
    assert_eq!((&*card.name("en"), card.another("en")), ("card", None));
}
