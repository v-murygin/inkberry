use std::fs;
use std::os::unix::fs::symlink;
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
    let (plugins, refused) = all(folder, "ru");
    for (id, plugin) in &plugins {
        assert_eq!(*id, plugin.manifest.id);
    }
    let refused = refused.into_iter().map(|its| its.cause.text);
    (plugins.into_keys().collect(), refused.collect())
}

/// The ids of the built-in plugins and `more`.
fn ids(more: &[&str]) -> Vec<String> {
    let built_in = built_in()
        .into_iter()
        .map(|plugin| plugin.manifest.id.clone());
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
    let card = &all(&folder, "ru").0["card"];
    assert!(!card.template.is_empty() && !card.texts.is_empty());
    assert_eq!(card.summary, None);

    fs::write(folder.join("card/summary.txt"), "{{ settings.text }}").unwrap();
    let card = &all(&folder, "ru").0["card"];
    assert_eq!(card.summary.as_deref(), Some("{{ settings.text }}"));
}

/// All plugins stay in the memory. The rest of one by somebody else is on the card.
#[test]
fn only_what_the_panel_needs_stays_in_the_memory() {
    let folder = folder("light");
    for id in ["card", "foreign", "refused"] {
        create(&folder.join(id)).unwrap();
        let locales = folder.join(id).join("locales");
        for lang in ["de", "fr", "pt-BR"] {
            fs::copy(
                locales.join("en.json"),
                locales.join(format!("{lang}.json")),
            )
            .unwrap();
        }
    }
    fs::remove_file(folder.join("foreign/locales/en.json")).unwrap();
    fs::write(folder.join("refused/plugin.toml"), "id = 1").unwrap();
    let sample = folder.join("card/samples/example.json");
    let with_photo = fs::read_to_string(&sample).unwrap();
    fs::write(
        &sample,
        with_photo.replacen('{', "{ \"photo\": \"a.png\",", 1),
    )
    .unwrap();
    let photo = include_bytes!("../../../plugins/photos/samples/wide.png");
    fs::write(folder.join("card/samples/a.png"), photo).unwrap();

    let langs = |texts: &[(String, String)]| {
        let langs = texts.iter().map(|(lang, _)| lang.as_str());
        langs.collect::<Vec<_>>().join(" ")
    };
    for (lang, kept) in [("de", "de en"), ("pt", "en pt-BR"), ("ru", "en")] {
        let (plugins, refused) = all(&folder, lang);
        let card = &plugins["card"];
        assert_eq!(langs(&card.texts), kept, "{lang}");
        assert_eq!(langs(&refused[0].texts), kept, "{lang}");
        // Without English any other language may be the one that a page needs.
        assert_eq!(langs(&plugins["foreign"].texts), "de fr pt-BR", "{lang}");
        assert_eq!(card.samples, [("example".to_owned(), String::new())]);
        assert!(card.pictures.is_empty());

        let whole = card.whole().unwrap();
        assert_eq!(langs(&whole.texts), "de en fr pt-BR");
        assert!(whole.samples[0].1.contains("a.png") && whole.pictures.len() == 1);
    }
    let (plugins, _) = all(&folder, "de");
    fs::remove_dir_all(folder.join("card")).unwrap();
    assert!(plugins["card"].whole().is_err());
    assert_eq!(plugins["weather"].whole().unwrap().texts.len(), 11);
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

    let (plugins, refused) = all(&folder, "ru");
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

/// A pipe never ends, and all plugins stay in the memory of a small board.
#[test]
#[cfg(unix)]
fn only_files_of_a_sensible_size_are_read() {
    let folder = folder("sizes");
    for name in [
        "html", "language", "long", "manifest", "many", "photo", "pipe", "summary", "whole",
    ] {
        create(&folder.join(name)).unwrap();
    }
    let fill = |path: &str, bytes| fs::write(folder.join(path), vec![b' '; bytes]).unwrap();
    fill("html/template.html", (256 << 10) + 1);
    fill("language/locales/de.json", (64 << 10) + 1);
    fill("long/plugin.toml", (32 << 10) + 1);
    fill("summary/summary.txt", (4 << 10) + 1);
    // Four files are there. A file that is not read does not count.
    (0..97).for_each(|number| fill(&format!("many/samples/{number}.json"), 1));
    (0..4).for_each(|number| fill(&format!("whole/samples/{number}.json"), 256 << 10));
    fill("whole/README.md", 9 << 20);
    let sample = folder.join("photo/samples/example.json");
    let with_photo = fs::read_to_string(&sample).unwrap();
    let with_photo = with_photo.replacen('{', "{ \"photo\": \"large.png\",", 1);
    fs::write(sample, with_photo).unwrap();
    fill("photo/samples/large.png", (1 << 20) + 1);
    for pipe in ["manifest/plugin.toml", "pipe/template.html"] {
        let pipe = folder.join(pipe);
        fs::remove_file(&pipe).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
    }
    let (send, receive) = std::sync::mpsc::channel();
    let its = folder.clone();
    std::thread::spawn(move || send.send(found(&its)));
    let (plugins, reasons) = receive
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("reading the folders comes to an end");
    assert_eq!(plugins, ids(&[]));
    let expected = [
        "html/template.html: larger than 256 KB",
        "language/locales/de.json: larger than 64 KB",
        "long/plugin.toml: larger than 32 KB",
        "manifest/plugin.toml: not a file",
        "many: more than 100 files",
        "photo/samples/large.png: larger than 1 MB",
        "pipe/template.html: not a file",
        "summary/summary.txt: larger than 4 KB",
        "whole: together larger than 1 MB",
    ];
    assert_eq!(reasons.len(), expected.len(), "{reasons:?}");
    for (reason, text) in reasons.iter().zip(expected) {
        assert!(reason.ends_with(text), "{reason}");
    }

    fs::remove_file(folder.join("many/samples/0.json")).unwrap();
    fill("language/locales/de.json", 64 << 10);
    fill("summary/summary.txt", 4 << 10);
    let (plugins, _) = found(&folder);
    assert_eq!(plugins, ids(&["language", "many", "summary"]));
}

/// It could lead to any file of the board. The folder of a plugin itself may be one.
#[test]
fn a_link_inside_is_refused() {
    let folder = folder("links");
    let elsewhere = folder.join(".elsewhere");
    for name in ["file", "part"] {
        create(&folder.join(name)).unwrap();
    }
    create(&elsewhere.join("whole")).unwrap();
    let link = |from: &str, to: &str| {
        let path = folder.join(to);
        let _ = fs::remove_dir_all(&path); // an error means that there was none
        symlink(elsewhere.join(from), path).unwrap();
    };
    link("whole/locales/en.json", "file/locales/de.json");
    link("whole/locales", "part/locales");
    link("whole", "whole");
    let (plugins, reasons) = found(&folder);
    assert_eq!(plugins, ids(&["whole"]));
    let [file, part] = &reasons[..] else {
        panic!("{reasons:?}")
    };
    assert!(file.ends_with("file/locales/de.json: a link"), "{file}");
    assert!(part.ends_with("part/locales: a link"), "{part}");
}

/// While plugins are installed they lie in folders like these.
#[test]
fn hidden_folders_do_not_matter() {
    let folder = folder("hidden");
    for name in ["card", "new/0", "old", "gone"] {
        create(&folder.join(name)).unwrap();
    }
    for (name, hidden) in [
        ("new", ".new-12ab"),
        ("old", ".old-card"),
        ("gone", ".gone-x"),
    ] {
        fs::rename(folder.join(name), folder.join(hidden)).unwrap();
    }
    assert_eq!(found(&folder), (ids(&["card"]), Vec::new()));
}

/// The hash of a plugin covers the same files as those that are read.
#[test]
fn only_plain_names_are_read() {
    let folder = folder("names");
    for name in ["photo", "sample", "script"] {
        create(&folder.join(name)).unwrap();
    }
    let sample = folder.join("sample/samples/example.json");
    fs::copy(&sample, folder.join("sample/samples/next day.json")).unwrap();
    let with_photo = fs::read_to_string(&sample).unwrap();
    let with_photo = with_photo.replacen('{', "{ \"photo\": \"../x.png\",", 1);
    fs::write(folder.join("photo/samples/example.json"), with_photo).unwrap();
    let manifest = folder.join("script/plugin.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(manifest, format!("script = \"my script.js\"\n{text}")).unwrap();
    fs::write(folder.join("script/my script.js"), "").unwrap();

    let (plugins, refused) = all(&folder, "ru");
    assert_eq!(plugins["sample"].samples.len(), 1);
    let reasons: Vec<_> = refused.iter().map(|its| &its.cause.text).collect();
    let [photo, script] = &reasons[..] else {
        panic!("{reasons:?}")
    };
    assert!(photo.contains("`../x.png`"), "{photo}");
    assert!(script.contains("`script`: `my script.js`"), "{script}");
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
    let (plugins, refused) = all(&folder, "ru");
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

    let refused = all(&folder, "ru").1;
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
    let (plugins, refused) = all(&folder, "ru");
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

#[test]
fn every_built_in_plugin_has_a_category() {
    for plugin in built_in() {
        assert!(plugin.manifest.category.is_some(), "{}", plugin.manifest.id);
    }
}

#[test]
fn calls_it_ours_only_if_it_is() {
    let folder = folder("ours");
    create(&folder.join("card")).unwrap();
    let (plugins, _) = all(&folder, "ru");
    assert_eq!(plugins.len(), built_in().len() + 1);
    for (id, plugin) in &plugins {
        assert_eq!(plugin.is_ours, id != "card", "{id}");
        assert_eq!(plugin.text("en", "colour").is_ours, plugin.is_ours);
    }
}
