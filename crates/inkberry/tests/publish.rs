//! Keeping the list: adding a plugin, and finding what is wrong with an entry.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::slice;

use flate2::read::GzDecoder;
use hosts::{Files, Hosts};
use inkberry::others::catalog::{File, Line};
use inkberry::others::publish::{Clone as Copied, Git, add, check, form, newer};
use inkberry::others::{Host, Repo};
use serde_json::{Value, json};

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

struct Keeper {
    folder: PathBuf,
    hosts: Hosts,
}

/// Says the same about every commit.
struct Says(Result<bool, String>);

impl Git for Says {
    fn holds(&self, _: &Repo, _: &str) -> Result<bool, String> {
        self.0.clone()
    }
}

fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("publish-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

impl Keeper {
    fn new(test: &str) -> Keeper {
        let keeper = Keeper {
            folder: folder(test),
            hosts: Hosts::default(),
        };
        fs::create_dir_all(keeper.catalog().join("pictures")).unwrap();
        keeper.write(&File {
            format: 1,
            plugins: Vec::new(),
            withdrawn: Vec::new(),
        });
        keeper
    }

    fn catalog(&self) -> PathBuf {
        self.folder.join("catalog")
    }

    fn taken(&self) -> PathBuf {
        self.folder.join("taken")
    }

    fn list(&self) -> PathBuf {
        self.catalog().join("plugins.json")
    }

    fn write(&self, file: &File) {
        fs::write(
            self.list(),
            serde_json::to_string_pretty(file).unwrap() + "\n",
        )
        .unwrap();
    }

    fn read(&self) -> File {
        serde_json::from_slice(&fs::read(self.list()).unwrap()).unwrap()
    }

    fn add(&self, link: &str) -> Result<Vec<String>, String> {
        let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
        add(program, link, &self.catalog(), &self.taken(), &self.hosts)
    }

    fn check(&self, before: Option<&File>, git: &dyn Git) -> Vec<String> {
        let old = self.folder.join("old.json");
        if let Some(before) = before {
            fs::write(&old, serde_json::to_string(before).unwrap()).unwrap();
        }
        let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
        let before = before.map(|_| &*old);
        check(program, &self.catalog(), before, &self.hosts, git)
    }

    fn pictures(&self) -> Vec<String> {
        let pictures = fs::read_dir(self.catalog().join("pictures")).unwrap();
        pictures
            .map(|its| its.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

const GOOD: &Says = &Says(Ok(true));

#[test]
fn from_a_link_alone() {
    let keeper = Keeper::new("link");
    let device = "[[sources]]\nname = \"meter\"\nurl = \"http://192.168.1.20/now\"\n\
                  format = \"json\"\nevery = \"90m\"\n";
    let more = format!("{}\n{device}", asks("api.example.com"));
    let mut files = rates("1.0.0", &more);
    with_source(&mut files);
    let commit = keeper.hosts.push(REPO, MAIN, &files);
    let lines = keeper.add(&format!("Please add {LINK}.")).unwrap();
    assert_eq!(lines[0], format!("rates 1.0.0 from {REPO}"));
    assert_eq!(lines[1], "asks api.example.com every hour");
    let meter = "asks a device at home, http://192.168.1.20/now, every 90 minutes";
    assert_eq!(lines[2], meter);
    let file = keeper.read();
    let [line] = &file.plugins[..] else {
        panic!("one entry")
    };
    let expected = Line {
        id: "rates".to_owned(),
        link: LINK.to_owned(),
        commit,
        sha256: line.sha256.clone(),
        version: "1.0.0".parse().unwrap(),
        inkberry: None,
        author: "Mila Brandt".to_owned(),
        licence: "MIT".to_owned(),
        category: "finance".to_owned(),
        name: [("de", "Kurse"), ("en", "Rates")]
            .map(|(lang, name)| (lang.to_owned(), name.to_owned()))
            .into(),
        about: [
            ("de", "Was ein Euro wert ist."),
            ("en", "What a euro is worth."),
        ]
        .map(|(lang, about)| (lang.to_owned(), about.to_owned()))
        .into(),
        sites: ["api.example.com", "http://192.168.1.20/now"]
            .map(str::to_owned)
            .into(),
        script: false,
        picture: line.picture.clone(),
    };
    assert_eq!(*line, expected);
    assert_eq!(keeper.pictures(), slice::from_ref(&line.picture));
    assert_eq!(keeper.check(None, GOOD), Vec::<String>::new());
    let known = fs::read_to_string(keeper.taken().join("rates/now/plugin.toml")).unwrap();
    assert!(known.contains("1.0.0"));
    assert!(!keeper.taken().join("rates/now/.source.json").exists());
    assert!(
        keeper
            .add(LINK)
            .unwrap_err()
            .contains("version 1.0.0 already")
    );
}

#[test]
fn the_same_link_makes_a_new_version() {
    let keeper = Keeper::new("version");
    keeper.hosts.push(REPO, MAIN, &rates("1.0.0", ""));
    keeper.add(LINK).unwrap();
    let before = keeper.read();
    let mut files = rates("1.1.0", &asks("api.example.com"));
    with_source(&mut files);
    files[1].1 = PAGE.replace("title", "data.rates.USD").into_bytes();
    keeper.hosts.push(REPO, MAIN, &files);
    let link = format!("{LINK}/tree/main");
    let lines = keeper.add(&link).unwrap();
    assert!(
        lines.contains(&"new: asks api.example.com every hour".to_owned()),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.starts_with("diff -ru ")),
        "{lines:?}"
    );
    let after = keeper.read();
    assert_eq!(after.plugins.len(), 1);
    assert_eq!(after.plugins[0].link, link);
    assert_ne!(after.plugins[0].picture, before.plugins[0].picture);
    assert_eq!(
        keeper.pictures(),
        slice::from_ref(&after.plugins[0].picture)
    );
    for (folder, version) in [("before", "1.0.0"), ("now", "1.1.0")] {
        let path = keeper
            .taken()
            .join("rates")
            .join(folder)
            .join("plugin.toml");
        assert!(fs::read_to_string(path).unwrap().contains(version));
    }
    assert_eq!(keeper.check(Some(&before), GOOD), Vec::<String>::new());
    // The same name from somewhere else.
    keeper
        .hosts
        .push("codeberg.org/jo-example/rates", MAIN, &rates("2.0.0", ""));
    let other = keeper
        .add("https://codeberg.org/jo-example/rates")
        .unwrap_err();
    assert!(other.contains("in the list already"), "{other}");
}

#[test]
fn a_link_must_say_which_plugin() {
    let keeper = Keeper::new("which");
    let below = |folder: &'static str| {
        let files = rates("1.0.0", "").into_iter();
        files.map(move |(path, content)| (format!("{folder}/{path}"), content))
    };
    let both = below("one").chain(below("two")).collect();
    keeper
        .hosts
        .push(REPO, &["refs/heads/main", "refs/heads/new/rates"], &both);
    let several = keeper.add(LINK).unwrap_err();
    assert!(
        several.contains(&format!("- {REPO}/one\n- {REPO}/two")),
        "{several}"
    );
    let slash = keeper
        .add(&format!("{LINK}/tree/new/rates/one"))
        .unwrap_err();
    assert!(slash.contains("without a `/`"), "{slash}");
    keeper.hosts.push(REPO, MAIN, &below("one").collect());
    assert!(keeper.add(LINK).unwrap_err().contains("link of the folder"));
    keeper.add(&format!("{LINK}/tree/main/one")).unwrap();
    assert_eq!(
        keeper.read().plugins[0].link,
        format!("{LINK}/tree/main/one")
    );
}

/// Runs git in a folder, with an author of its own.
fn git(folder: &Path, args: &[&str]) -> Vec<u8> {
    let mut git = Command::new("git");
    git.current_dir(folder).args([
        "-c",
        "user.name=Mila Brandt",
        "-c",
        "user.email=mila@example.com",
    ]);
    let done = git
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    done.stdout
}

/// A new commit with a file. Gives its name.
fn commit(folder: &Path, file: &str, message: &str) -> String {
    fs::write(folder.join(file), message).unwrap();
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", message]);
    let name = String::from_utf8(git(folder, &["rev-parse", "HEAD"])).unwrap();
    name.trim().to_owned()
}

/// The page of a repository shows its files, and `git archive` can change them.
#[test]
fn the_taken_files_are_left_to_read() {
    let keeper = Keeper::new("archive");
    let repo = keeper.folder.join("repo");
    for (path, content) in rates("1.0.0", "") {
        let path = repo.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fs::write(
        repo.join("template.html"),
        format!("{{# $Format:%B$ #}}{PAGE}"),
    )
    .unwrap();
    fs::write(repo.join(".gitattributes"), "template.html export-subst\n").unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&repo, "NEWS", "#}<b>nobody saw this</b>{#");
    let archive = git(&repo, &["archive", "--format=tar.gz", "HEAD"]);
    let mut archive = tar::Archive::new(GzDecoder::new(&*archive));
    let mut files = Files::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().display().to_string();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        if entry.header().entry_type().is_file() {
            files.push((path, content));
        }
    }
    keeper.hosts.push(REPO, MAIN, &files);
    keeper.add(LINK).unwrap();
    let taken = fs::read_to_string(keeper.taken().join("rates/now/template.html")).unwrap();
    assert!(taken.contains("<b>nobody saw this</b>"), "{taken}");
}

#[test]
fn invisible_letters_are_named() {
    let keeper = Keeper::new("invisible");
    let mut files = rates("1.0.0", "");
    files[1].1 = format!("{PAGE}\n<!-- a\u{202e}b\u{200b} -->\r\n").into_bytes();
    files[5].1 = "MIT\n\u{feff}".as_bytes().to_vec();
    keeper.hosts.push(REPO, MAIN, &files);
    let lines = keeper.add(LINK).unwrap();
    let named: Vec<_> = lines
        .iter()
        .filter(|line| line.contains("nobody sees"))
        .collect();
    assert_eq!(
        named,
        [
            "LICENSE, line 2: nobody sees U+FEFF",
            "template.html, line 2: nobody sees U+202E",
            "template.html, line 2: nobody sees U+200B",
        ]
    );
}

#[test]
fn a_plugin_cannot_forge_a_line() {
    let keeper = Keeper::new("forged");
    let picture = "<img src=\"x\u{202e}y\u{1b}[2K\nrates 1.0.0\">";
    let mut files = rates("1.0.0", "");
    files[1].1.extend(picture.bytes());
    keeper.hosts.push(REPO, MAIN, &files);
    let error = keeper.add(LINK).unwrap_err();
    assert!(error.contains("\\u{202e}y\\u{1b}[2K"), "{error}");
    assert!(!error.contains(['\u{202e}', '\u{1b}']), "{error}");
    assert!(!error.contains("\nrates 1.0.0"), "{error}");
}

#[test]
fn what_is_missing_is_named_and_nothing_is_written() {
    let keeper = Keeper::new("missing");
    let before = fs::read(keeper.list()).unwrap();
    let mut files = rates("1.0.0", "");
    files.retain(|(path, _)| path != "LICENSE");
    let manifest = String::from_utf8(files[0].1.clone()).unwrap();
    files[0].1 = manifest
        .replace("author = \"Mila Brandt\"\n", "")
        .into_bytes();
    keeper.hosts.push(REPO, MAIN, &files);
    let missing = keeper.add(LINK).unwrap_err();
    for part in ["\n- no `author`", "\n- no file LICENSE"] {
        assert!(missing.contains(part), "{missing}");
    }
    files[0].1 = b"id = ".to_vec();
    keeper.hosts.push(REPO, MAIN, &files);
    assert!(
        keeper
            .add(LINK)
            .unwrap_err()
            .starts_with("plugin.toml, line 1: ")
    );
    assert!(
        keeper
            .add("github.com/mila-example/private")
            .unwrap_err()
            .contains("private")
    );
    let hash = json!([{ "link": LINK, "why": "harmful" }]);
    keeper.hosts.push(REPO, MAIN, &rates("1.0.0", ""));
    assert_eq!(fs::read(keeper.list()).unwrap(), before);
    let mut file = keeper.read();
    file.withdrawn = serde_json::from_value(hash).unwrap();
    keeper.write(&file);
    assert!(keeper.add(LINK).unwrap_err().contains("withdrawn"));
    assert_eq!(keeper.read(), file);
    assert!(keeper.pictures().is_empty() && !keeper.taken().exists());
}

#[test]
fn check_finds_every_forgery() {
    let keeper = Keeper::new("forgery");
    keeper.hosts.push(REPO, MAIN, &rates("1.0.0", ""));
    keeper.add(LINK).unwrap();
    let good = keeper.read();
    let line = &good.plugins[0];
    let value = serde_json::to_value(line).unwrap();
    let other = "ab".repeat(32);
    let forged = |key: &str, to: Value| {
        let mut value = value.clone();
        value[key] = to;
        let mut file = good.clone();
        file.plugins = vec![serde_json::from_value(value).unwrap()];
        file
    };
    for (key, to, expected) in [
        (
            "commit",
            json!("0".repeat(40)),
            "github.com has no such page",
        ),
        ("commit", json!("main"), "no board can read it"),
        (
            "sha256",
            json!(other),
            "the files are not those of the entry",
        ),
        (
            "name",
            json!({ "en": "Free money" }),
            "`name` is not as in the plugin",
        ),
        ("about", json!({ "en": "Nothing" }), "`about` is not"),
        ("version", json!("1.0.1"), "`version` is not"),
        ("inkberry", json!("0.0.1"), "`inkberry` is not"),
        ("author", json!("Jo"), "`author` is not"),
        ("licence", json!("GPL-3.0"), "`licence` is not"),
        ("category", json!("news"), "`category` is not"),
        ("category", json!("gardening"), "there is no such category"),
        ("sites", json!(["example.com"]), "`sites` is not"),
        ("script", json!(true), "`script` is not"),
        ("picture", json!("rates-00000000.png"), "the picture: "),
        (
            "id",
            json!("weather"),
            "this is the name of a built-in plugin",
        ),
    ] {
        keeper.write(&forged(key, to));
        let wrong = keeper.check(None, GOOD);
        assert!(
            wrong.iter().any(|line| line.contains(expected)),
            "{key}: {wrong:?}"
        );
    }

    let mut twice = good.clone();
    twice.plugins.push(line.clone());
    let mut first = line.clone();
    first.id = "zebra".to_owned();
    let mut order = good.clone();
    order.plugins.insert(0, first);
    for file in [twice, order] {
        keeper.write(&file);
        let wrong = form(&keeper.catalog());
        assert!(
            wrong.iter().any(|line| line.contains("not in its place")),
            "{wrong:?}"
        );
    }
    for withdrawn in [
        json!({ "why": "harmful" }),
        json!({ "sha256": other, "why": "bored" }),
        json!({ "sha256": other, "link": "https://example.com/", "why": "broken" }),
    ] {
        let mut file = good.clone();
        file.withdrawn = vec![serde_json::from_value(withdrawn).unwrap()];
        keeper.write(&file);
        assert!(form(&keeper.catalog())[0].starts_with("`withdrawn`"));
    }

    keeper.write(&good);
    let pictures = keeper.catalog().join("pictures");
    let name = pictures.join(&line.picture);
    let picture = fs::read(&name).unwrap();
    fs::write(&name, "another").unwrap();
    assert!(form(&keeper.catalog())[0].contains("letters of another one"));
    fs::write(&name, picture).unwrap();
    fs::write(pictures.join("more.png"), "").unwrap();
    assert_eq!(
        form(&keeper.catalog()),
        ["pictures/more.png: no entry has it"]
    );
    fs::remove_file(pictures.join("more.png")).unwrap();
    let spaces = serde_json::to_string(&good).unwrap();
    fs::write(keeper.list(), spaces).unwrap();
    assert!(form(&keeper.catalog())[0].contains("the tool does not write"));

    keeper.write(&good);
    let mut higher = good.clone();
    higher.plugins[0].version = "1.0.0".parse().unwrap();
    higher.plugins[0].sha256 = other;
    let wrong = keeper.check(Some(&higher), GOOD);
    assert_eq!(wrong, ["rates: the version is not higher than 1.0.0"]);
    let fork = keeper.check(None, &Says(Ok(false)));
    assert_eq!(
        fork,
        ["rates: no branch and no tag of this repository has the commit"]
    );
    let silent = keeper.check(None, &Says(Err("git: not there".to_owned())));
    assert_eq!(silent, ["rates: git: not there"]);
}

#[test]
fn with_before_only_changes_are_fetched() {
    let keeper = Keeper::new("before");
    keeper.hosts.push(REPO, MAIN, &rates("1.0.0", ""));
    keeper.add(LINK).unwrap();
    let file = keeper.read();
    keeper.hosts.remove(REPO);
    keeper.hosts.asked();
    let nobody = &Says(Err("nobody is asked".to_owned()));
    assert_eq!(keeper.check(Some(&file), nobody), Vec::<String>::new());
    assert!(keeper.hosts.asked().is_empty());
    let all = keeper.check(None, GOOD);
    assert!(all[0].contains("has no such page"), "{all:?}");
}

/// Repositories on this computer.
fn holds(name: &str, commit: &str) -> Result<bool, String> {
    let git = Copied(|repo| format!("{}/{}", env!("CARGO_TARGET_TMPDIR"), repo.path));
    let repo = Repo {
        host: Host::GitHub,
        path: name.to_owned(),
    };
    git.holds(&repo, commit)
}

#[test]
fn an_author_may_go_on_pushing() {
    let repo = folder("pushing");
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    let first = commit(&repo, "a", "one");
    commit(&repo, "a", "two");
    assert_eq!(holds("publish-pushing", &first), Ok(true));
    git(&repo, &["checkout", "--quiet", "--orphan", "new"]);
    let released = commit(&repo, "a", "three");
    git(&repo, &["tag", "v1"]);
    git(&repo, &["checkout", "--quiet", "main"]);
    git(&repo, &["branch", "--quiet", "-D", "new"]);
    assert_eq!(
        holds("publish-pushing", &released),
        Ok(true),
        "a tag has it"
    );
    assert!(holds("publish-not-there", &first).is_err());
}

#[test]
fn a_commit_of_a_fork_is_noticed() {
    let repo = folder("fork");
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&repo, "a", "one");
    // It lies in the repository, as those of a fork do on GitHub, but nothing leads to it.
    git(&repo, &["checkout", "--quiet", "-b", "theirs"]);
    let theirs = commit(&repo, "a", "from a fork");
    git(&repo, &["update-ref", "refs/pull/1/head", &theirs]);
    git(&repo, &["checkout", "--quiet", "main"]);
    git(&repo, &["branch", "--quiet", "-D", "theirs"]);
    assert_eq!(holds("publish-fork", &theirs), Ok(false));
    assert_eq!(holds("publish-fork", &"0".repeat(40)), Ok(false));
}

#[test]
fn a_newer_version_is_named() {
    let keeper = Keeper::new("newer");
    keeper.hosts.push(REPO, MAIN, &rates("1.0.0", ""));
    keeper.add(LINK).unwrap();
    let look = || newer(&keeper.catalog(), &keeper.hosts).unwrap();
    assert!(look().is_empty());
    keeper.hosts.push(REPO, MAIN, &rates("0.9.0", ""));
    assert!(look().is_empty());
    keeper.hosts.push(REPO, MAIN, &rates("1.1.0", ""));
    assert_eq!(
        look(),
        [format!("rates 1.1.0, was 1.0.0: tools/catalog add {LINK}")]
    );
    keeper.hosts.silence(&["github.com"]);
    assert_eq!(look(), ["rates: github.com does not answer"]);
}
