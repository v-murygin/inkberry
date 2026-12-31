//! The list of the project: reading it, and keeping it and its pictures on the card.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hosts::{Files, Hosts};
use inkberry::others::catalog::{File, kept, picture, read, update};
use inkberry::others::{Follow, Host, List, Place, Repo, Why};
use inkberry_core::manifest::Category;
use inkberry_core::version::Version;
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};

const PROJECT: &str = "https://github.com/example/inkberry";
const MAIN: &[&str] = &["refs/heads/main"];

fn program() -> Version {
    "0.3.0".parse().unwrap()
}

fn entry(id: &str) -> Value {
    json!({
        "id": id,
        "link": "https://github.com/mila-example/plugins/tree/main/more/rates",
        "commit": "0123456789".repeat(4), "sha256": "ab".repeat(32),
        "version": "1.2.0", "inkberry": "0.2.0",
        "author": "Mila Brandt", "licence": "MIT", "category": "finance",
        "name": { "en": "Rates" }, "about": { "en": "What a euro is worth." },
        "sites": ["example.com"], "script": false,
        "picture": format!("{id}-1a2b3c4d.png"),
    })
}

fn list(value: &Value) -> List {
    read(value.to_string().as_bytes(), program(), "en").unwrap()
}

/// The ids in a list with these entries.
fn ids(entries: &[Value]) -> Vec<String> {
    let list = list(&json!({ "format": 1, "plugins": entries }));
    list.entries.into_iter().map(|entry| entry.id).collect()
}

/// An entry with another value.
fn with(key: &str, value: impl Into<Value>) -> Value {
    let mut entry = entry("rates");
    entry[key] = value.into();
    entry
}

/// Without the internet. The workflow for the list looks at the plugins themselves.
#[test]
fn the_list_of_this_repository_is_good() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let json = fs::read(folder.join("plugins.json")).unwrap();
    assert_eq!(
        inkberry::others::publish::form(&folder),
        Vec::<String>::new()
    );
    let file: File = serde_json::from_slice(&json).unwrap();
    let list = read(&json, inkberry::release::own_version(), "en").unwrap();
    assert_eq!(list.entries.len(), file.plugins.len());
}

#[test]
fn unknown_keys_and_broken_entries_do_not_matter() {
    let mut newer = with("stars", 5);
    newer["name"]["xx"] = json!("Rates");
    let entries = [
        newer,
        json!("no entry"),
        json!({ "id": "half" }),
        entry("last"),
    ];
    assert_eq!(ids(&entries), ["rates", "last"]);
    let all = json!({ "format": 1, "plugins": [entry("rates")], "later": [1] });
    let [rates] = &list(&all).entries[..] else {
        panic!("one entry")
    };
    let path = "mila-example/plugins".to_owned();
    let place = Place {
        repo: Repo {
            host: Host::GitHub,
            path,
        },
        follow: Follow::Branch("main".to_owned()),
        folder: "more/rates".to_owned(),
    };
    assert_eq!((&rates.place, rates.category), (&place, Category::Finance));
    assert_eq!(rates.name["en"], "Rates");
    for broken in ["", "[]", "{}", "{ \"format\": \"1\" }", "<html>"] {
        assert!(
            read(broken.as_bytes(), program(), "en").is_err(),
            "{broken}"
        );
    }
}

/// The whole list stays in the memory, and no page needs more.
#[test]
fn only_the_language_of_the_panel_and_english_stay() {
    let texts = json!({ "en": "A", "de": "B", "pt": "C", "ru": "D" });
    let mut entry = with("name", texts);
    entry["about"] = json!({ "ru": "D", "de": "B" });
    let list = json!({ "format": 1, "plugins": [entry] }).to_string();
    for (lang, name, about) in [
        ("en", &["en"][..], &["de", "ru"][..]),
        ("de", &["de", "en"], &["de"]),
        ("pt-BR", &["en", "pt"], &["de", "ru"]),
        ("fr", &["en"], &["de", "ru"]),
    ] {
        let list = read(list.as_bytes(), program(), lang).unwrap();
        let [entry] = &list.entries[..] else {
            panic!("one entry")
        };
        assert_eq!(entry.name.keys().collect::<Vec<_>>(), name, "{lang}");
        assert_eq!(entry.about.keys().collect::<Vec<_>>(), about, "{lang}");
    }
}

#[test]
fn a_link_leads_to_its_place() {
    for (link, follow, folder) in [
        ("github.com/mila-example/rates", Follow::Head, ""),
        (
            "github.com/mila-example/rates/releases/latest",
            Follow::Latest,
            "",
        ),
        (
            "gitlab.com/mila-example/rates/-/releases/v1",
            Follow::Tag("v1".to_owned()),
            "",
        ),
        (
            "codeberg.org/mila-example/rates/src/tag/v1/a/b",
            Follow::Tag("v1".to_owned()),
            "a/b",
        ),
        (
            "codeberg.org/mila-example/rates/src/branch/dev",
            Follow::Branch("dev".to_owned()),
            "",
        ),
    ] {
        let list =
            list(&json!({ "format": 1, "plugins": [with("link", format!("https://{link}"))] }));
        let place = &list.entries[0].place;
        assert_eq!((&place.follow, &*place.folder), (&follow, folder), "{link}");
        assert_eq!(
            place.link().unwrap(),
            match folder {
                "a/b" => "https://codeberg.org/mila-example/rates/src/tag/v1/a/b".to_owned(),
                _ => format!("https://{link}"),
            }
        );
    }
}

#[test]
fn an_entry_for_a_newer_program_is_hidden() {
    for (needs, is_shown) in [
        ("0.2.9", true),
        ("0.3.0", true),
        ("0.3.1", false),
        ("much", false),
    ] {
        assert_eq!(
            !ids(&[with("inkberry", needs)]).is_empty(),
            is_shown,
            "{needs}"
        );
    }
    let mut any = entry("rates");
    any.as_object_mut().unwrap().remove("inkberry");
    assert_eq!(ids(&[any]), ["rates"]);
}

#[test]
fn an_unknown_category_is_other() {
    let entries = json!({ "format": 1, "plugins": [with("category", "gardening")] });
    assert_eq!(list(&entries).entries[0].category, Category::Other);
}

#[test]
fn a_newer_format_says_so() {
    let withdrawn = json!([{ "sha256": "ab".repeat(32), "why": "harmful" }]);
    let newer = list(&json!({ "format": 2, "plugins": { "rates": 1 }, "withdrawn": withdrawn }));
    assert!(newer.is_newer && newer.entries.is_empty());
    assert_eq!(
        newer.withdrawn.len(),
        1,
        "a warning is for old boards as well"
    );
}

#[test]
fn an_entry_cannot_point_anywhere() {
    for wrong in [
        with("link", "https://example.com/mila-example/rates"),
        with("link", "https://github.com/mila-example/rates/commit/abc"),
        with(
            "link",
            "https://github.com/mila-example/rates/tree/main/../..",
        ),
        with("picture", "../x.png"),
        with("picture", "rates/1a2b3c4d.png"),
        with("picture", "rates-1a2b3c.png"),
        with("picture", "rates-1A2B3C4D.png"),
        with("picture", "other-1a2b3c4d.png"),
        with("commit", "main"),
        with("commit", ""),
        with("sha256", "ab"),
        with("sha256", "AB".repeat(32)),
        with("id", "../rates"),
        with("version", "1"),
        with("name", json!({ "de": "Kurse" })),
    ] {
        assert!(ids(std::slice::from_ref(&wrong)).is_empty(), "{wrong}");
    }
}

#[test]
fn more_than_512_kb_is_refused() {
    let list = json!({ "format": 1, "plugins": [] }).to_string();
    let spaces = |size: usize| " ".repeat(size - list.len());
    let of = |size: usize| read((list.clone() + &spaces(size)).as_bytes(), program(), "en");
    assert!(of(512 << 10).is_ok());
    assert!(of((512 << 10) + 1).is_err());
}

#[test]
fn every_reason_is_read() {
    let hash = "ab".repeat(32);
    let link = "https://github.com/jo-example/free-clock";
    let withdrawn = json!([
        { "link": link, "why": "harmful" },
        { "sha256": hash, "why": "broken" },
        { "link": link, "sha256": hash, "why": "rights" },
        { "sha256": hash, "why": "bored", "since": 2027 },
        { "why": "harmful" },
        { "link": "https://example.com/", "sha256": "no hash", "why": "harmful" },
        { "link": "https://example.com/", "sha256": hash, "why": "harmful" },
    ]);
    let list = list(&json!({ "format": 1, "plugins": [], "withdrawn": withdrawn }));
    let found: Vec<_> = list
        .withdrawn
        .iter()
        .map(|its| (its.place.is_some(), its.sha256.is_some(), its.why))
        .collect();
    assert_eq!(
        found,
        [
            (true, false, Why::Harmful),
            (false, true, Why::Broken),
            (true, true, Why::Rights),
            (false, true, Why::Other),
            (false, true, Why::Harmful),
        ]
    );
}

fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("catalog-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn name_of(id: &str, picture: &[u8]) -> String {
    let hash = digest(&SHA256, picture);
    let hash: String = hash.as_ref()[..4]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{id}-{hash}.png")
}

/// The project with a list and its pictures.
fn publish(hosts: &Hosts, entries: &[Value], pictures: &[(&str, &[u8])]) {
    let list = json!({ "format": 1, "plugins": entries }).to_string();
    let mut files: Files = vec![("catalog/plugins.json".to_owned(), list.into_bytes())];
    for (name, picture) in pictures {
        files.push((format!("catalog/pictures/{name}"), picture.to_vec()));
    }
    hosts.push("github.com/example/inkberry", MAIN, &files);
}

fn end() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

#[test]
fn a_picture_is_fetched_once() {
    let (folder, hosts) = (folder("picture"), Hosts::default());
    let good = name_of("rates", b"a picture");
    let large = vec![b'x'; (100 << 10) + 1];
    let too_large = name_of("large", &large);
    let pictures: [(&str, &[u8]); 3] = [
        (&good, b"a picture"),
        ("rates-00000000.png", b"another"),
        (&too_large, &large),
    ];
    publish(&hosts, &[], &pictures);
    let get = |name: &str| picture(name, &folder, PROJECT, &hosts);
    assert_eq!(get(&good).as_deref(), Some(&b"a picture"[..]));
    let address =
        format!("raw.githubusercontent.com/example/inkberry/HEAD/catalog/pictures/{good}");
    assert_eq!(hosts.asked(), [address]);
    assert!(get(&good).is_some() && hosts.asked().is_empty());
    for wrong in ["rates-00000000.png", &too_large, "gone-00000000.png"] {
        assert_eq!(get(wrong), None, "{wrong}");
        assert!(!folder.join("catalog/pictures").join(wrong).exists());
    }
    // What the card has spoilt is fetched again.
    fs::write(folder.join("catalog/pictures").join(&good), "half").unwrap();
    assert_eq!(get(&good).as_deref(), Some(&b"a picture"[..]));
}

#[test]
fn the_list_is_written_only_if_it_changed() {
    let (folder, hosts) = (folder("written"), Hosts::default());
    let file = folder.join("catalog/plugins.json");
    assert_eq!(kept(&folder, program(), "en"), List::default());
    assert!(
        !update(&folder, PROJECT, program(), &hosts, end()),
        "there is no such project"
    );
    assert!(!file.exists());

    publish(&hosts, &[entry("rates")], &[]);
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    assert_eq!(kept(&folder, program(), "en").entries.len(), 1);
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    fs::File::open(&file).unwrap().set_modified(old).unwrap();
    let written = || fs::metadata(&file).unwrap().modified().unwrap();
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    assert_eq!(written(), old);

    // What nobody can read takes the place of nothing.
    let page = b"<html>".to_vec();
    hosts.push(
        "github.com/example/inkberry",
        MAIN,
        &vec![("catalog/plugins.json".to_owned(), page)],
    );
    assert!(!update(&folder, PROJECT, program(), &hosts, end()));
    assert_eq!(written(), old);
    publish(&hosts, &[], &[]);
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    assert_ne!(written(), old);
}

#[test]
fn pictures_that_nobody_names_go() {
    let (folder, hosts) = (folder("pictures"), Hosts::default());
    let (old, new) = (name_of("rates", b"old"), name_of("rates", b"new"));
    let mut rates = entry("rates");
    rates["picture"] = json!(old);
    publish(&hosts, &[rates.clone()], &[(&old, b"old"), (&new, b"new")]);
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    assert!(picture(&old, &folder, PROJECT, &hosts).is_some());
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    let is_there = |name: &str| folder.join("catalog/pictures").join(name).exists();
    assert!(is_there(&old));
    rates["picture"] = json!(new);
    publish(&hosts, &[rates], &[(&new, b"new")]);
    assert!(update(&folder, PROJECT, program(), &hosts, end()));
    assert!(!is_there(&old));
}
