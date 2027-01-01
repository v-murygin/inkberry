//! `inkberry catalog`: from the folders of the plugins to a list that a board installs from.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use hosts::{Files, Hosts};
use inkberry::others::catalog::{File, Line, kept, read, update};
use inkberry::others::publish::{Report, check, make, picture, take};
use inkberry::others::{self, Around, From, News, Wanted};
use inkberry::release::own_version;
use inkberry_core::app::Now;
use inkberry_core::rights::{Asks, Key, Rights};
use serde_json::{Value, json};

const STORE: &str = "github.com/example/plugins";
const PAGE_OF_ALL: &str = "https://github.com/example/plugins/tree/main/plugins";
const REPO: &str = "github.com/mila-example/rates";
const LINK: &str = "https://github.com/mila-example/rates";
const MAIN: &[&str] = &["refs/heads/main"];
const PAGE: &str = "<!doctype html><html><head><style>html { background: var(--paper); } \
                    .n { font-size: 8rem; margin: 3rem }</style></head>\
                    <body><p class=\"n\">{{ title }}</p></body></html>";

/// Everything that the list wants, and only a few pictures to draw. `more` stands in the manifest.
fn rates(version: &str, more: &str) -> Files {
    let manifest = format!(
        "id = \"rates\"\napi = 1\nversion = \"{version}\"\nname = \"t:name\"\nabout = \"t:about\"
author = \"Mila Brandt\"\nlicence = \"MIT\"\ncategory = \"finance\"\nlooks = [\"calendar\"]
update = \"1h\"\n{more}"
    );
    let sample = json!({
        "now": "2026-12-28T08:00:00Z", "time_zone": "Europe/Berlin", "data": {},
    });
    [
        ("plugin.toml", manifest),
        ("template.html", PAGE.to_owned()),
        (
            "locales/en.json",
            json!({ "name": "Rates", "about": "What a euro is worth." }).to_string(),
        ),
        (
            "locales/de.json",
            json!({ "name": "Kurse", "about": "Was ein Euro wert ist." }).to_string(),
        ),
        ("samples/day.json", sample.to_string()),
        ("LICENSE", "MIT".to_owned()),
    ]
    .map(|(path, text)| (path.to_owned(), text.into_bytes()))
    .into()
}

/// A source with its credit.
fn asks(host: &str) -> String {
    format!(
        "[credit]\nname = \"Example\"\nurl = \"https://example.com/\"\n[[sources]]\nname = \"rates\"
url = \"https://{host}/rates\"\nformat = \"json\"\nevery = \"1h\"\n"
    )
}

fn with_source(files: &mut Files) {
    let sample = files
        .iter_mut()
        .find(|(path, _)| path == "samples/day.json")
        .unwrap();
    let mut json: Value = serde_json::from_slice(&sample.1).unwrap();
    json["data"]["rates"] = json!({ "USD": 1.07 });
    sample.1 = json.to_string().into_bytes();
}

/// An empty picture of this size. `more` makes it another one.
fn png(width: u32, height: u32, more: &str) -> Vec<u8> {
    let mut file = Vec::new();
    let mut png = ::png::Encoder::new(&mut file, width, height);
    png.add_text_chunk("Title".to_owned(), more.to_owned())
        .unwrap();
    let mut writer = png.write_header().unwrap();
    let pixels = vec![0; (width * height) as usize];
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

/// What lies beside a plugin in the repository of all.
fn beside(mut files: Files) -> Files {
    files.push(("README.md".to_owned(), b"# Rates".to_vec()));
    files.push(("picture.png".to_owned(), png(800, 480, "one")));
    files
}

/// A copy of the repository of all plugins.
struct Store {
    folder: PathBuf,
    hosts: Hosts,
}

impl Store {
    fn new(test: &str) -> Store {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("publish-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        fs::create_dir_all(folder.join("plugins")).unwrap();
        Store {
            folder,
            hosts: Hosts::default(),
        }
    }

    fn plugins(&self) -> PathBuf {
        self.folder.join("plugins")
    }

    fn out(&self) -> PathBuf {
        self.folder.join("list")
    }

    /// Writes the folder of a plugin anew.
    fn put(&self, name: &str, files: &Files) {
        let folder = self.plugins().join(name);
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        for (path, content) in files {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    /// A plugin with all that the list wants, with another id.
    fn put_as(&self, id: &str) {
        let mut files = beside(rates("1.0.0", ""));
        let manifest = String::from_utf8(files[0].1.clone()).unwrap();
        files[0].1 = manifest.replace("\"rates\"", &format!("\"{id}\"")).into();
        self.put(id, &files);
    }

    /// Everything below a folder, as a commit has it.
    fn files(&self, below: &str) -> Files {
        fn walk(top: &Path, folder: &Path, files: &mut Files) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(top, &path, files);
                } else {
                    let name = path.strip_prefix(top).unwrap().to_str().unwrap();
                    files.push((name.to_owned(), fs::read(&path).unwrap()));
                }
            }
        }
        let mut files = Files::new();
        let folder = self.folder.join(below);
        let top = if below == "list" {
            &folder
        } else {
            &self.folder
        };
        walk(top, &folder, &mut files);
        files
    }

    /// The workflow after a push: a commit, and the list of it.
    fn publish(&self) -> Result<Vec<String>, String> {
        let commit = self.hosts.push(STORE, MAIN, &self.files("plugins"));
        make(
            &self.plugins(),
            &self.out(),
            PAGE_OF_ALL,
            &commit,
            None,
            None,
        )
    }

    fn list(&self) -> File {
        serde_json::from_slice(&fs::read(self.out().join("plugins.json")).unwrap()).unwrap()
    }

    fn pictures(&self) -> Vec<String> {
        let pictures = fs::read_dir(self.out().join("pictures")).unwrap();
        let names = pictures.map(|its| its.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    fn check(&self, before: Option<&File>) -> Report {
        let old = self.folder.join("before.json");
        if let Some(before) = before {
            fs::write(&old, serde_json::to_string(before).unwrap()).unwrap();
        }
        check(program(), &self.plugins(), before.map(|_| &*old), None).unwrap()
    }

    fn take(&self, link: &str) -> Result<Vec<String>, String> {
        take(program(), link, &self.plugins(), &self.hosts)
    }
}

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_inkberry"))
}

/// From the folder to the board: what the list says has to fit what comes out of the archive.
#[test]
fn a_board_installs_what_the_list_names() {
    let store = Store::new("whole");
    let device = "[[sources]]\nname = \"meter\"\nurl = \"http://192.168.1.20/now\"\n\
                  format = \"json\"\nevery = \"90m\"\n";
    let key = "[[settings]]\nkey = \"token\"\nlabel = \"Token\"\ntype = \"secret\"\n";
    let more = format!("{key}{}\n{device}", asks("api.example.com"));
    let mut files = beside(rates("1.0.0", &more));
    with_source(&mut files);
    files.push(("themes/board.html".to_owned(), PAGE.into()));
    files.push((".DS_Store".to_owned(), b"from a Mac".to_vec()));
    store.put("rates", &files);
    store.put_as("plants");
    let said = store.publish().unwrap();
    assert_eq!(said[..2], ["new: plants 1.0.0", "new: rates 1.0.0"]);
    let file = store.list();
    let [_, line] = &file.plugins[..] else {
        panic!("two entries")
    };
    let asked = |whom: &str, every_minutes| Asks {
        whom: whom.to_owned(),
        host_from: None,
        settings: Vec::new(),
        language: false,
        units: false,
        by_script: false,
        every_minutes,
    };
    let texts = |de: &str, en: &str| {
        BTreeMap::from([("de", de), ("en", en)].map(|(lang, text)| (lang.into(), text.into())))
    };
    let expected = Line {
        id: "rates".to_owned(),
        link: format!("{PAGE_OF_ALL}/rates"),
        commit: line.commit.clone(),
        sha256: line.sha256.clone(),
        version: "1.0.0".parse().unwrap(),
        inkberry: None,
        author: "Mila Brandt".to_owned(),
        licence: "MIT".to_owned(),
        category: "finance".to_owned(),
        name: texts("Kurse", "Rates"),
        about: texts("Was ein Euro wert ist.", "What a euro is worth."),
        may: Rights {
            sites: vec![asked("api.example.com", 60)],
            home: vec![asked("http://192.168.1.20/now", 90)],
            ..Rights::default()
        },
        key: Some(Key::Needed),
        picture: line.picture.clone(),
    };
    assert_eq!(*line, expected);

    store
        .hosts
        .push(STORE, &["refs/heads/catalog"], &store.files("list"));
    let board = store.folder.join("board");
    let end = Instant::now() + Duration::from_secs(60);
    let page = format!("https://{STORE}");
    assert!(update(&board, &page, own_version(), &store.hosts, end));
    let news = News {
        list: kept(&board, own_version(), "en"),
        ..News::default()
    };
    assert_eq!(news.list.entries.len(), 2);
    let around = Around {
        plugins: &board.join("plugins"),
        installed: &BTreeMap::new(),
        news: &news,
        program: own_version(),
        lang: "en",
        now: Now {
            steady: Duration::ZERO,
            wall: Some("2026-12-30T09:00:00Z".parse().unwrap()),
        },
        fetch: &store.hosts,
        draw: &|_| Ok(None),
    };
    for (entry, line) in news.list.entries.iter().zip(&file.plugins) {
        let staged = others::check(Wanted::Listed(entry.id.clone()), &around).unwrap();
        let [offer] = &staged.offers[..] else {
            panic!("one plugin")
        };
        assert!(offer.source.listed);
        assert_eq!(offer.source.sha256, line.sha256);
        let manifest = &offer.plugin.as_ref().unwrap().manifest;
        assert_eq!(Rights::of(manifest), entry.may);
        let From::Link { place, commit } = &offer.source.from else {
            panic!("a file")
        };
        assert_eq!(
            (&place.folder, commit),
            (&format!("plugins/{}", entry.id), &line.commit)
        );
    }
}

#[test]
fn only_what_has_changed_gets_the_new_commit() {
    let store = Store::new("commit");
    for id in ["clock", "gone", "plants"] {
        store.put_as(id);
    }
    store.publish().unwrap();
    let first = store.list();
    fs::write(store.out().join("pictures/left.png"), "").unwrap();
    fs::remove_dir_all(store.plugins().join("gone")).unwrap();
    fs::write(
        store.plugins().join("clock/template.html"),
        format!("{PAGE}<!-- -->"),
    )
    .unwrap();
    // Neither a README nor a picture is part of a plugin.
    fs::write(store.plugins().join("plants/README.md"), "# Another").unwrap();
    let picture = png(800, 480, "another");
    fs::write(store.plugins().join("plants/picture.png"), picture).unwrap();
    let said = store.publish().unwrap();
    assert_eq!(said[..2], ["changed: clock 1.0.0, was 1.0.0", "gone: gone"]);
    let second = store.list();
    let ids: Vec<_> = second.plugins.iter().map(|line| &*line.id).collect();
    assert_eq!(ids, ["clock", "plants"]);
    let [clock, plants] = &second.plugins[..] else {
        panic!("two entries")
    };
    assert_ne!(clock.commit, first.plugins[0].commit);
    assert_eq!(plants.commit, first.plugins[2].commit);
    assert_ne!(plants.picture, first.plugins[2].picture);
    let named = [&clock.picture, &plants.picture].map(String::clone);
    assert_eq!(store.pictures(), named);
    // The same again changes nothing.
    let before = fs::read(store.out().join("plugins.json")).unwrap();
    store.publish().unwrap();
    assert_eq!(fs::read(store.out().join("plugins.json")).unwrap(), before);
    // A list that nobody can read is made anew.
    fs::write(store.out().join("plugins.json"), "[]").unwrap();
    assert!(store.publish().unwrap()[0].contains("every entry is made anew"));
    assert_eq!(store.list().plugins.len(), 2);
}

#[test]
fn a_list_that_is_wrong_is_not_written() {
    let store = Store::new("wrong");
    let commit = "ab".repeat(20);
    let of = |link: &str, commit: &str, withdrawn: Option<&Value>| {
        let path = store.folder.join("withdrawn.json");
        if let Some(withdrawn) = withdrawn {
            fs::write(&path, withdrawn.to_string()).unwrap();
        }
        make(
            &store.plugins(),
            &store.out(),
            link,
            commit,
            withdrawn.map(|_| &*path),
            None,
        )
    };
    let nothing = of(PAGE_OF_ALL, &commit, None).unwrap_err();
    assert!(nothing.contains("there is no plugin"), "{nothing}");
    store.put_as("plants");
    let place = format!("{PAGE_OF_ALL}/plants");
    let other = "ab".repeat(32);
    for (link, commit, withdrawn, expected) in [
        (PAGE_OF_ALL, "main", json!([]), "no whole name of a commit"),
        (
            "https://example.com/",
            &*commit,
            json!([]),
            "plants: no board could read",
        ),
        (PAGE_OF_ALL, &commit, json!({}), "withdrawn.json: "),
        (
            PAGE_OF_ALL,
            &commit,
            json!([{ "why": "harmful" }]),
            "a link or a hash",
        ),
        (
            PAGE_OF_ALL,
            &commit,
            json!([{ "sha256": other, "why": "bored" }]),
            "no word of ours",
        ),
        (
            PAGE_OF_ALL,
            &commit,
            json!([{ "sha256": other, "link": "https://example.com/", "why": "broken" }]),
            "cannot be read",
        ),
        (
            PAGE_OF_ALL,
            &commit,
            json!([{ "link": place, "why": "broken" }]),
            "plants: it is withdrawn as well",
        ),
    ] {
        let wrong = of(link, commit, Some(&withdrawn)).unwrap_err();
        assert!(wrong.contains(expected), "{expected}: {wrong}");
    }
    store.put("half", &rates("1.0.0", ""));
    let wrong = of(PAGE_OF_ALL, &commit, None).unwrap_err();
    assert!(
        wrong.contains("half: its `id` is `rates`") && wrong.contains("picture.png"),
        "{wrong}"
    );
    assert!(!store.out().exists());

    fs::remove_dir_all(store.plugins().join("half")).unwrap();
    let withdrawn = json!([{ "sha256": other, "why": "rights" }]);
    of(&format!("{PAGE_OF_ALL}/"), &commit, Some(&withdrawn)).unwrap();
    let file = store.list();
    assert_eq!(serde_json::to_value(&file.withdrawn).unwrap(), withdrawn);
    assert_eq!(file.plugins[0].link, place);
}

#[test]
fn a_check_names_all_that_is_wrong() {
    let store = Store::new("check");
    store.put("rates", &beside(rates("1.0.0", "")));
    let good = store.check(None);
    let lines = ["rates 1.0.0:", "  only draws, and asks nobody"].map(str::to_owned);
    assert_eq!((&good.lines[..], &good.wrong[..]), (&lines[..], &[][..]));

    let wrong_with = |change: &dyn Fn(&mut Files)| {
        let mut files = beside(rates("1.0.0", ""));
        change(&mut files);
        store.put("rates", &files);
        store.check(None).wrong
    };
    fn of<'a>(files: &'a mut Files, name: &str) -> &'a mut Vec<u8> {
        &mut files.iter_mut().find(|(path, _)| path == name).unwrap().1
    }
    let manifest = |from: &'static str, to: &'static str| {
        move |files: &mut Files| {
            let text = String::from_utf8(files[0].1.clone()).unwrap();
            files[0].1 = text.replace(from, to).into();
        }
    };
    type Change<'a> = &'a dyn Fn(&mut Files);
    let cases: [(Change, &str); 13] = [
        (&manifest("\"rates\"", "\"other\""), "its `id` is `other`"),
        (
            &manifest("\"rates\"", "\"weather\""),
            "the name of a built-in plugin",
        ),
        (
            &manifest("api = 1", "api = 1\ninkberry = \"99.0.0\""),
            "it needs Inkberry 99.0.0",
        ),
        (&manifest("author = \"Mila Brandt\"", ""), "no `author`"),
        (&manifest("id = ", "id "), "plugin.toml, line 1"),
        (
            &|files| files.retain(|(path, _)| path != "LICENSE"),
            "no file LICENSE",
        ),
        (
            &|files| files.retain(|(path, _)| path != "picture.png"),
            "no picture.png",
        ),
        (
            &|files| *of(files, "picture.png") = png(480, 800, ""),
            "no picture.png of 800x480",
        ),
        (
            &|files| of(files, "picture.png").truncate(60),
            "no picture.png",
        ),
        (
            &|files| of(files, "picture.png").extend([0; 100 << 10]),
            "at most 100 KB",
        ),
        (
            &|files| of(files, "template.html").extend("\n<!-- \u{202e}b -->".bytes()),
            "template.html, line 2: nobody sees U+202E",
        ),
        (
            &|files| *of(files, "template.html") = b"{{ oh(".to_vec(),
            "rates-day-calendar-",
        ),
        (
            &|files| {
                let forged = "<img src=\"x\nclock: no problems\">";
                of(files, "template.html").extend(forged.bytes());
            },
            "x\\u{a}clock: no problems",
        ),
    ];
    for (change, expected) in cases {
        let wrong = wrong_with(change);
        assert!(
            wrong.iter().any(|line| line.contains(expected)),
            "{expected}: {wrong:?}"
        );
        assert!(
            wrong.iter().all(|line| line.starts_with("rates: ")),
            "{wrong:?}"
        );
        assert!(
            !wrong.concat().contains(['\n', '\u{1b}', '\u{202e}']),
            "{wrong:?}"
        );
    }
}

/// Git keeps links, and an archive for a board has none.
#[cfg(unix)]
#[test]
fn a_folder_cannot_be_a_link() {
    let store = Store::new("link");
    store.put_as("plants");
    let files = beside(rates("1.0.0", ""));
    store.put("../elsewhere/rates", &files);
    let link = store.plugins().join("rates");
    std::os::unix::fs::symlink("../elsewhere/rates", link).unwrap();
    assert_eq!(store.check(None).wrong, ["rates: a link"]);
    assert_eq!(store.publish().unwrap_err(), "rates: a link");
}

#[test]
fn with_the_list_before_only_changes_are_checked() {
    let store = Store::new("before");
    let mut files = beside(rates("1.0.0", &asks("api.example.com")));
    with_source(&mut files);
    store.put("rates", &files);
    store.put_as("plants");
    store.publish().unwrap();
    let before = store.list();
    assert_eq!(store.check(Some(&before)), Report::default());

    let more = format!("uses = [\"place\"]\n{}", asks("api.example.com"));
    files[0].1 = rates("1.0.0", &more)[0].1.clone();
    store.put("rates", &files);
    let same = store.check(Some(&before));
    let lines = [
        "rates 1.0.0, was 1.0.0:",
        "  asks api.example.com every hour",
        "  new: knows the place of the panel",
    ];
    assert_eq!(same.lines, lines);
    let version = "rates: its files have changed, but its version is not higher than 1.0.0";
    assert_eq!(same.wrong, [version]);
    files[0].1 = rates("1.0.1", &more)[0].1.clone();
    store.put("rates", &files);
    assert!(store.check(Some(&before)).wrong.is_empty());

    // No hash covers the picture, and it stands on the card.
    let picture = store.plugins().join("plants/picture.png");
    fs::write(picture, png(800, 480, "another")).unwrap();
    let report = store.check(Some(&before));
    let line = "plants 1.0.0: only its picture.png is another one. Look at it";
    assert_eq!((&*report.lines[0], report.wrong.len()), (line, 0));

    store.put_as("clock");
    fs::remove_dir_all(store.plugins().join("plants")).unwrap();
    let lines = store.check(Some(&before)).lines;
    assert_eq!(lines[0], "clock 1.0.0, not in the list yet:");
    assert_eq!(lines.last().unwrap(), "plants 1.0.0 is gone");
    // Without a list to compare with, all are looked at.
    let all = check(
        program(),
        &store.plugins(),
        Some(Path::new("not-there.json")),
        None,
    )
    .unwrap();
    assert!(all.lines[0].contains("everything is checked"), "{all:?}");
    assert!(all.lines.contains(&"rates 1.0.1:".to_owned()), "{all:?}");
}

#[test]
fn a_plugin_is_taken_from_its_author() {
    let store = Store::new("take");
    let mut files = beside(rates("1.0.0", ""));
    files.push(("NOTES.txt".to_owned(), b"not a part".to_vec()));
    let commit = store.hosts.push(REPO, MAIN, &files);
    let lines = store.take(&format!("Please add {LINK}.")).unwrap();
    assert_eq!(lines[0], format!("rates 1.0.0 from {REPO} at {commit}"));
    assert_eq!(lines[1], "only draws, and asks nobody");
    let taken = |name: &str| fs::read(store.plugins().join("rates").join(name)).ok();
    for (path, content) in &files {
        let expected = (path != "NOTES.txt").then_some(content.clone());
        assert_eq!(taken(path), expected, "{path}");
    }
    assert_eq!(taken(".source.json"), None);
    assert_eq!(store.check(None).wrong, Vec::<String>::new());

    let again = store.take(LINK).unwrap_err();
    assert!(again.contains("has version 1.0.0 already"), "{again}");
    // A new version without the files beside it.
    let mut files = rates("1.1.0", &asks("api.example.com"));
    with_source(&mut files);
    store.hosts.push(REPO, MAIN, &files);
    let lines = store.take(LINK).unwrap();
    for expected in [
        "It takes the place of rates 1.0.0. Is it from the same author?",
        "new: asks api.example.com every hour",
        "it has no README.md",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}: {lines:?}"
        );
    }
    assert!(
        lines
            .iter()
            .any(|line| line.contains("inkberry catalog picture")),
        "{lines:?}"
    );
    assert_eq!((taken("README.md"), taken("picture.png")), (None, None));
}

#[test]
fn what_cannot_be_taken_is_named() {
    let store = Store::new("not-taken");
    let below = |folder: &'static str| {
        let files = rates("1.0.0", "").into_iter();
        files.map(move |(path, content)| (format!("{folder}/{path}"), content))
    };
    store
        .hosts
        .push(REPO, MAIN, &below("one").chain(below("two")).collect());
    let several = store.take(LINK).unwrap_err();
    assert!(
        several.contains(&format!("- {REPO}/one\n- {REPO}/two")),
        "{several}"
    );
    store.take(&format!("{LINK}/tree/main/one")).unwrap();
    fs::remove_dir_all(store.plugins().join("rates")).unwrap();

    let mut files = rates("1.0.0", "");
    files.retain(|(path, _)| path != "LICENSE");
    files[1].1.extend("<!-- \u{200b} -->".bytes());
    store.hosts.push(REPO, MAIN, &files);
    let missing = store.take(LINK).unwrap_err();
    for part in [
        "\n- no file LICENSE",
        "\n- template.html, line 1: nobody sees U+200B",
    ] {
        assert!(missing.contains(part), "{missing}");
    }
    files[0].1 = b"id = ".to_vec();
    store.hosts.push(REPO, MAIN, &files);
    let broken = store.take(LINK).unwrap_err();
    assert!(broken.starts_with("plugin.toml, line 1: "), "{broken}");
    let private = store.take("github.com/mila-example/private").unwrap_err();
    assert!(private.contains("private"), "{private}");
    assert_eq!(fs::read_dir(store.plugins()).unwrap().count(), 0);
}

/// Runs the program itself.
fn run(args: &[&str], folder: &Path) -> (Option<i32>, String, String) {
    let done = Command::new(program())
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (done.status.code(), text(done.stdout), text(done.stderr))
}

#[test]
fn the_picture_is_that_of_render() {
    let store = Store::new("picture");
    let mut files = rates("1.0.0", "");
    let manifest = String::from_utf8(files[0].1.clone()).unwrap();
    let looks = manifest.replace("[\"calendar\"]", "[\"board\", \"calendar\"]");
    files[0].1 = looks.into();
    store.put("rates", &files);
    let folder = store.plugins().join("rates");
    picture(program(), &folder).unwrap();
    let out = store.folder.join("pictures");
    let (code, ..) = run(
        &["render", "rates", "--out", out.to_str().unwrap()],
        &store.plugins(),
    );
    assert_eq!(code, Some(0));
    let drawn = fs::read(out.join("rates-day-calendar-800x480-color-en.png")).unwrap();
    assert!(fs::read(folder.join("picture.png")).unwrap() == drawn);
    fs::remove_dir_all(folder.join("samples")).unwrap();
    assert!(
        picture(program(), &folder)
            .unwrap_err()
            .contains("no samples")
    );
}

#[test]
fn the_first_ones_are_plugins_of_the_store() {
    let store = Store::new("first");
    store.put_as("plants");
    store.put_as("rates");
    let path = store.folder.join("first.json");
    let list = store.out().join("plugins.json");
    let made = |first: Value| {
        fs::write(&path, first.to_string()).unwrap();
        let (plugins, out, commit) = (store.plugins(), store.out(), "ab".repeat(20));
        let made = make(&plugins, &out, PAGE_OF_ALL, &commit, None, Some(&path));
        let checked = check(program(), &plugins, None, Some(&path)).unwrap();
        assert_eq!(made.is_err(), !checked.wrong.is_empty());
        made
    };
    for wrong in [json!(["rates", "tides"]), json!(["rates", "rates"])] {
        let error = made(wrong).unwrap_err();
        assert!(error.contains("first.json: there is no plugin"), "{error}");
        assert!(!list.exists());
    }
    made(json!(["rates", "plants"])).unwrap();
    let list = read(&fs::read(list).unwrap(), own_version(), "en").unwrap();
    assert_eq!(list.first, ["rates", "plants"]);
}

#[test]
fn the_commands_end_with_a_code() {
    let store = Store::new("commands");
    store.put("rates", &beside(rates("1.0.0", "")));
    let commit = "ab".repeat(20);
    let make = [
        "catalog",
        "make",
        "plugins",
        "list",
        "--link",
        PAGE_OF_ALL,
        "--commit",
        &commit,
    ];
    for (args, code, out, error) in [
        (&["catalog", "check", "plugins"][..], 0, "no problems", ""),
        (&make, 0, "1 plugins in list/plugins.json", ""),
        (
            &[
                "catalog",
                "check",
                "plugins",
                "--before",
                "list/plugins.json",
            ],
            0,
            "nothing has changed",
            "",
        ),
        (
            &["catalog", "picture", "plugins/rates"],
            0,
            "plugins/rates/picture.png",
            "",
        ),
        (
            &["catalog", "check", "not-there"],
            1,
            "",
            "not-there: there is no plugin",
        ),
        (
            &["catalog", "make", "plugins", "list"],
            2,
            "",
            "usage: inkberry",
        ),
        (&["catalog", "look"], 2, "", "usage: inkberry"),
        (&["catalog", "--help"], 0, "--withdrawn FILE", ""),
    ] {
        let (its, said, wrong) = run(args, &store.folder);
        assert_eq!(its, Some(code), "{args:?}: {said}{wrong}");
        assert!(
            said.contains(out) && wrong.contains(error),
            "{args:?}: {said}{wrong}"
        );
    }
    fs::remove_file(store.plugins().join("rates/LICENSE")).unwrap();
    let (code, _, wrong) = run(&["catalog", "check", "plugins"], &store.folder);
    assert_eq!(
        (code, &*wrong),
        (
            Some(1),
            "rates: no file LICENSE: it has the text of the licence\n"
        )
    );
}
