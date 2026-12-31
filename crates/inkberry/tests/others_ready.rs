//! `inkberry check` with a link, and the examples as others get them.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::fs;
use std::path::Path;

use hosts::{Files, Hosts};
use inkberry::job::confine::CONFINES;
use inkberry::others::Fault;
use inkberry::others::author::{look_at, rights, say};
use inkberry::plugins::{open, read};
use inkberry_core::manifest::Manifest;
use inkberry_core::rights::Rights;

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
const REPO: &str = "github.com/mila-example/plugins";

/// Everything in a folder, below a name.
fn files(folder: &Path, name: &str) -> Files {
    let mut all = Files::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{name}/{}", path.file_name().unwrap().to_str().unwrap());
        match path.is_dir() {
            true => all.extend(files(&path, &name)),
            false => all.push((name, fs::read(path).unwrap())),
        }
    }
    all
}

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_inkberry"))
}

/// The examples go the whole way from a repository, so everything that they need is taken along.
#[test]
fn a_link_is_checked_like_a_folder() {
    let hosts = Hosts::default();
    hosts.push(
        REPO,
        &["refs/heads/main"],
        &files(Path::new(EXAMPLES), "examples"),
    );
    let plugins = look_at(REPO, true, program(), &hosts).unwrap();
    let names: Vec<_> = plugins.iter().map(|its| &*its.verdict.plugin).collect();
    assert_eq!(
        names,
        [
            "countdown",
            "departures",
            "feed",
            "home-assistant",
            "launches",
            "space"
        ]
    );
    for its in &plugins {
        let folder = Path::new(EXAMPLES).join(&its.verdict.plugin);
        let plugin = read(&folder).unwrap();
        // Scripts by others run only where the filter holds them.
        let runs = CONFINES || !plugin.manifest.has_code();
        let verdict = &its.verdict;
        assert_eq!((&verdict.problems, &verdict.hints), (&vec![], &vec![]));
        assert_eq!(verdict.lacks, Some(vec![]));
        assert_eq!(verdict.pictures > 0, runs);
        let of = Rights::of(&plugin.manifest);
        assert_eq!(its.may, rights(&of));
        let about = fs::read_to_string(folder.join("README.md")).unwrap();
        for its in &of.sites {
            assert!(about.contains(&format!("- `{}`", its.whom)), "{}", its.whom);
        }
        assert_eq!(its.is_left_out, !runs);
    }
    let one = look_at(
        &format!("{REPO}/tree/main/examples/launches"),
        false,
        program(),
        &hosts,
    );
    let [launches] = &one.unwrap()[..] else {
        panic!("only that of the folder")
    };
    assert_eq!(launches.verdict.lacks, None);
    assert_eq!(launches.may, ["asks ll.thespacedevs.com every 3 hours"]);
}

#[test]
fn a_mistake_behind_a_link_is_named() {
    let hosts = Hosts::default();
    let manifest = b"id = \"rates\"\napi = 1\nfuture = true\n".to_vec();
    let mut all = vec![("rates/plugin.toml".to_owned(), manifest.clone())];
    all.extend(files(&Path::new(EXAMPLES).join("countdown"), "countdown"));
    hosts.push(REPO, &["refs/heads/main"], &all);
    let plugins = look_at(REPO, false, program(), &hosts).unwrap();
    let [countdown, rates] = &plugins[..] else {
        panic!("{} plugins", plugins.len())
    };
    assert!(countdown.verdict.ok && !rates.verdict.ok);
    assert_eq!(rates.verdict.plugin, format!("{REPO}/rates"));
    assert!(rates.verdict.problems[0].text.starts_with("plugin.toml, "));

    // A single one, a repository without any, and one that is not there.
    hosts.push(
        REPO,
        &["refs/heads/main"],
        &vec![("plugin.toml".to_owned(), manifest)],
    );
    let refused = |link: &str| look_at(link, false, program(), &hosts).err().unwrap();
    assert!(say(&refused(REPO)).starts_with("plugin.toml, "));
    hosts.push(
        REPO,
        &["refs/heads/main"],
        &vec![("README.md".to_owned(), vec![])],
    );
    assert!(say(&refused(REPO)).starts_with("there is no plugin.toml"));
    let private = refused("github.com/mila-example/private");
    assert_eq!(
        private,
        Fault::NoPage {
            host: "github.com".to_owned()
        }
    );
}

/// Nobody has agreed to run it.
#[cfg(feature = "scripts")]
#[test]
fn a_script_draws_only_where_it_is_shut_in() {
    let hosts = Hosts::default();
    let mut all = files(&Path::new(EXAMPLES).join("countdown"), "countdown");
    let manifest = all
        .iter_mut()
        .find(|(path, _)| path.ends_with("plugin.toml"));
    let (_, manifest) = manifest.unwrap();
    let text = String::from_utf8(manifest.clone()).unwrap();
    *manifest = text
        .replacen("api = 1", "api = 1\nscript = \"main.js\"", 1)
        .into_bytes();
    let script = b"export function run() { return {}; }".to_vec();
    all.push(("countdown/main.js".to_owned(), script));
    hosts.push(REPO, &["refs/heads/main"], &all);
    let plugins = look_at(REPO, false, program(), &hosts).unwrap();
    assert_eq!(plugins[0].is_left_out, !CONFINES);
    assert_eq!(plugins[0].verdict.pictures > 0, CONFINES);
    assert!(plugins[0].may.contains(&"has a script".to_owned()));
}

#[test]
fn rights_are_said_on_a_terminal() {
    let of = |text: &str| rights(&Rights::of(&Manifest::parse(text).unwrap()));
    let head = "id = \"rates\"\napi = 1\nname = \"Rates\"\nupdate = \"1h\"\n";
    assert_eq!(of(head), ["only draws, and asks nobody"]);
    let sources = r#"
uses = ["calendars", "place"]
[[settings]]
key = "host"
type = "text"
default = ""
[[settings]]
key = "base"
type = "text"
default = "EUR"
[[sources]]
name = "site"
url = "https://api.example.com/{{base}}?l={{panel.language}}"
format = "json"
every = "6h"
[[sources]]
name = "device"
url = "http://{{host}}/now?base={{base}}"
format = "json"
every = "5m"
[[sources]]
name = "fixed"
url = "http://192.168.1.20/now"
format = "json"
every = "1h"
"#;
    assert_eq!(
        of(&format!("{head}{sources}")),
        [
            "asks api.example.com every 6 hours, with `base`, the language",
            "asks the address that a person enters as `host` every 5 minutes, with `base`",
            "asks a device at home, http://192.168.1.20/now, every hour",
            "reads the calendars",
            "knows the place of the panel",
        ]
    );
    let tasks = rights(&Rights::of(&open("tasks").unwrap().manifest));
    assert_eq!(tasks, ["keeps what people write", "has a script"]);
}
